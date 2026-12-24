//! The sample estate, for as long as the app is open.
//!
//! It is an ordinary database, so nothing after `Estate::load` treats it
//! differently, apart from what would act on Azure or on a file of the user's.
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tempfile::TempDir;

#[derive(Clone)]
pub(crate) struct Sample {
    pub database: PathBuf,
    pub company: String,
    pub required_tags: Vec<String>,
}

/// Rendered on first use and shared by every window.
static OPEN: Mutex<Option<(TempDir, Sample)>> = Mutex::new(None);

pub(crate) fn open() -> Result<Sample> {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    // The system empties its temporary folder now and then.
    if let Some((_, sample)) = open.as_ref().filter(|(_, s)| s.database.is_file()) {
        return Ok(sample.clone());
    }
    let folder = tempfile::Builder::new()
        .prefix("azdocs-sample-")
        .tempdir()?;
    let sample = render(&folder.path().join("sample.db"))?;
    *open = Some((folder, sample.clone()));
    Ok(sample)
}

/// Take the file away again. Statics are never dropped, so quitting has to ask.
pub(crate) fn close() {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner).take();
}

/// Contoso as of this morning, so what is about to expire still is.
fn contoso(database: &Path) -> Result<Sample> {
    let estate = azdocs::sample::Sample::builtin()?;
    estate.write(database, azdocs::sample::last_collected(chrono::Utc::now()))?;
    Ok(Sample {
        database: database.to_owned(),
        company: estate.company().to_owned(),
        required_tags: estate.required_tags().to_vec(),
    })
}

#[cfg(not(test))]
use contoso as render;
#[cfg(test)]
use fixture::render;

/// A small estate for the app's own tests, so they do not change with Contoso.
#[cfg(test)]
mod fixture {
    use super::*;
    use azdocs::collect::ingest::{
        resource_from_row, resource_group_from_row, subscription_from_row,
    };
    use azdocs::model::{
        Edge, EdgeKind, Finding, QueryRun, Resource, Severity, Snapshot, SnapshotStatus,
    };
    use azdocs::store::Store;
    use serde_json::{Value, json};

    fn list(value: &Value) -> Vec<Value> {
        value.as_array().unwrap().clone()
    }

    fn findings(value: &Value) -> Vec<Finding> {
        list(value)
            .into_iter()
            .map(|f| Finding {
                query_name: f["queryName"].as_str().unwrap().into(),
                category: f["category"].as_str().unwrap().into(),
                severity: serde_json::from_value::<Severity>(f["severity"].clone()).unwrap(),
                resource_id: f["resourceId"].as_str().map(str::to_owned),
                title: f["title"].as_str().unwrap().into(),
                detail: f.get("detail").cloned(),
            })
            .collect()
    }

    fn edges(value: &Value) -> Vec<Edge> {
        list(value)
            .into_iter()
            .map(|e| Edge {
                source_id: e["sourceId"].as_str().unwrap().into(),
                target_id: e["targetId"].as_str().unwrap().into(),
                kind: EdgeKind::parse(e["kind"].as_str().unwrap()).unwrap(),
                properties: None,
            })
            .collect()
    }

    /// The resources one snapshot earlier, from what changed since.
    fn before(now: &[Value], since: &Value) -> Vec<Value> {
        let mut rows: Vec<_> = now
            .iter()
            .filter(|row| !list(&since["added"]).contains(&row["id"]))
            .cloned()
            .collect();
        for row in &mut rows {
            let Some(fields) = since["fields"].get(row["id"].as_str().unwrap()) else {
                continue;
            };
            for field in list(fields) {
                let mut at = &mut row[field["field"].as_str().unwrap()];
                for step in field["path"].as_str().unwrap().split('.') {
                    at = match step.parse::<usize>() {
                        Ok(index) => &mut at[index],
                        Err(_) => &mut at[step],
                    };
                }
                *at = field["before"].clone();
            }
        }
        for id in list(&since["removed"]) {
            let parts: Vec<_> = id.as_str().unwrap().split('/').collect();
            rows.push(json!({
                "id": id, "name": parts[8], "type": format!("{}/{}", parts[6], parts[7]),
                "subscriptionId": parts[2], "resourceGroup": parts[4],
            }));
        }
        rows
    }

    pub(super) fn render(database: &Path) -> Result<Sample> {
        let estate: Value =
            serde_json::from_str(include_str!("../tests/fixtures/estate.json")).unwrap();
        let since = &estate["comparison"];
        let rows = list(&estate["resources"]);
        let older = before(&rows, since);
        let (new, gone) = (
            findings(&since["findingsAdded"]),
            &since["findingsResolved"],
        );
        let mut old_findings = findings(&estate["findings"]);
        old_findings.retain(|f| {
            !new.iter()
                .any(|n| (&n.query_name, &n.resource_id) == (&f.query_name, &f.resource_id))
        });
        old_findings.extend(findings(gone));
        let mut old_edges = edges(&estate["edges"]);
        old_edges.retain(|edge| !edges(&since["edgesAdded"]).contains(edge));

        let store = Store::open(database)?;
        for (index, entry) in list(&estate["history"]).iter().enumerate() {
            let id = entry["id"].as_str().unwrap();
            let status = match entry["status"].as_str().unwrap() {
                "partial" => SnapshotStatus::Partial,
                _ => SnapshotStatus::Complete,
            };
            store.insert_snapshot(&Snapshot {
                id: id.into(),
                created_at: entry["createdAt"].as_str().unwrap().parse()?,
                tenant_id: entry["tenantId"].as_str().unwrap().into(),
                tool_version: "0.0.0".into(),
                status,
                notes: entry["notes"].as_str().map(str::to_owned),
                heartbeat_at: None,
                interrupted_at: None,
            })?;
            let newest = index == 0;
            let resources: Vec<Resource> = if newest { &rows } else { &older }
                .iter()
                .map(|row| resource_from_row(row).unwrap())
                .collect();
            let subscriptions: Vec<_> = list(&estate["subscriptions"])
                .iter()
                .map(|row| subscription_from_row(row).unwrap())
                .collect();
            let groups: Vec<_> = list(&estate["resourceGroups"])
                .iter()
                .map(|row| resource_group_from_row(row).unwrap())
                .collect();
            store.insert_subscriptions(id, &subscriptions)?;
            store.insert_resource_groups(id, &groups)?;
            store.insert_resources(id, &resources)?;
            if newest {
                store.insert_findings(id, &findings(&estate["findings"]))?;
                store.insert_edges(id, &edges(&estate["edges"]))?;
                for (name, rows) in estate["queries"].as_object().unwrap() {
                    store.insert_query_results(id, name, &list(rows))?;
                }
            } else {
                store.insert_findings(id, &old_findings)?;
                store.insert_edges(id, &old_edges)?;
            }
            for run in list(&estate["queryRuns"]) {
                store.record_query_run(
                    id,
                    &QueryRun {
                        query_name: run["queryName"].as_str().unwrap().into(),
                        category: run["category"].as_str().unwrap().into(),
                        row_count: run["rowCount"].as_u64(),
                        duration_ms: run["durationMs"].as_u64(),
                        error: None,
                        rows_dropped: None,
                        provenance: run
                            .get("provenance")
                            .map(|v| serde_json::from_value(v.clone()).unwrap()),
                    },
                )?;
            }
        }
        Ok(Sample {
            database: database.to_owned(),
            company: estate["tenant"].as_str().unwrap().into(),
            required_tags: list(&estate["required"])
                .iter()
                .map(|tag| tag.as_str().unwrap().into())
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Estate, Source};
    use azdocs::labels::Labels;

    #[test]
    fn unit_contoso_opens_like_any_other_database() {
        let folder = tempfile::tempdir().unwrap();
        // As small a thread as the app has, with the room it makes for this.
        let database = folder.path().join("contoso.db");
        let (sample, estate) = crate::work::tests::on_a_system_thread(move || {
            crate::work::deep(move || {
                let sample = contoso(&database).unwrap();
                let source = Source {
                    path: Some(sample.database.clone()),
                    snapshot: None,
                };
                let estate = Estate::load(source, &Labels::builtin().unwrap()).unwrap();
                (sample, estate)
            })
        });
        assert_eq!(sample.company, "Contoso");
        assert!(!sample.required_tags.is_empty());
        assert_eq!(estate.snapshots.len(), 6);
        assert_eq!(estate.current, 0);
        assert!(estate.rows.iter().any(|row| !row.issues.is_empty()));
        // Everything collected can be read back, one query at a time.
        for name in estate.inventory.values().flatten() {
            estate.query(name).unwrap();
        }
    }

    #[test]
    fn unit_sample_says_its_own_name_and_tags_when_no_database_is_open() {
        let estate = Estate::load(Source::default(), &Labels::builtin().unwrap()).unwrap();
        assert_eq!(estate.path, None);
        assert_eq!(estate.snapshot().name, "Contoso");
        assert_eq!(
            estate.required.as_deref(),
            Some(&["env".to_owned(), "owner".to_owned()][..])
        );
    }

    #[test]
    fn unit_sample_opens_an_older_snapshot_when_one_is_chosen() {
        let labels = Labels::builtin().unwrap();
        let newest = Estate::load(Source::default(), &labels).unwrap();
        let source = Source {
            path: None,
            snapshot: Some(newest.snapshots[1].id.clone()),
        };
        let older = Estate::load(source, &labels).unwrap();
        assert_eq!(older.current, 1);
        assert_ne!(older.rows.len(), newest.rows.len());
    }
}
