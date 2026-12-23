//! Both sources become the same immutable, snapshot-scoped index. No database
//! connection crosses threads or survives a read.
use anyhow::{Context as _, Result};
use azdocs::topology::{endpoints::resolve_subnet_endpoints, groups::bucket_resources};
use azdocs::{
    collect::ingest::{resource_from_row, resource_group_from_row, subscription_from_row},
    labels::Labels,
    model::{
        Edge, EdgeKind, Finding, Resource, ResourceGroup, Severity, Subscription,
        azure_types::display_name, azure_values::display_location, normalize_arm_id,
    },
    report::posture::{EvidenceTable, PostureReport},
    store::Store,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Default)]
pub(crate) struct Source {
    pub path: Option<PathBuf>,
    pub snapshot: Option<String>,
}

/// The file named on the command line, for every later read of the config.
static CONFIG: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub(crate) fn use_config(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = CONFIG.set(path);
    }
}

pub(crate) fn load_config() -> Result<azdocs::config::ConfigDocument, azdocs::error::ConfigError> {
    azdocs::config::ConfigDocument::load(CONFIG.get().map(PathBuf::as_path))
}

pub(crate) fn startup_database(doc: Option<&azdocs::config::ConfigDocument>) -> Option<PathBuf> {
    let path = if let Some(doc) = doc {
        let path = &doc.values.storage.db_path;
        doc.source
            .as_deref()
            .and_then(|p| p.parent())
            .map_or_else(|| path.clone(), |base| base.join(path))
    } else {
        azdocs::config::default_db_path()
    };
    // A cancelled first collection can leave a valid but empty database behind.
    if !path.is_file() {
        return None;
    }
    if let Ok(snapshots) = Store::open_read_only(&path).and_then(|store| store.list_snapshots())
        && !snapshots.iter().any(|s| s.snapshot.status.is_usable())
    {
        return None;
    }
    Some(path)
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub name: String,
    pub id: String,
    pub tenant: String,
    pub date: String,
    pub status: String,
}

#[derive(Deserialize, Clone)]
pub(crate) struct Observation {
    #[serde(rename = "createdAt")]
    created_at: chrono::DateTime<chrono::Utc>,
    pub id: String,
    pub date: String,
    pub status: String,
    pub notes: Option<String>,
    pub resources: u64,
    pub findings: u64,
    pub subscriptions: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    id: String,
    status: String,
    tenant: String,
    created_at: String,
    subscriptions: Vec<Value>,
    resource_groups: Vec<Value>,
    resources: Vec<Value>,
    findings: Vec<Issue>,
    comparison: Value,
    query_runs: Vec<Run>,
    history: Vec<Observation>,
    required: Vec<String>,
    edges: Vec<SampleEdge>,
    queries: BTreeMap<String, Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SampleEdge {
    source_id: String,
    target_id: String,
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Issue {
    query_name: String,
    category: String,
    resource_id: Option<String>,
    pub title: String,
    pub severity: Severity,
    pub detail: Option<Value>,
}

impl From<Issue> for Finding {
    fn from(i: Issue) -> Self {
        Self {
            query_name: i.query_name,
            category: i.category,
            resource_id: i.resource_id.map(|s| normalize_arm_id(&s)),
            severity: i.severity,
            title: i.title,
            detail: i.detail,
        }
    }
}
struct Inventory {
    subscriptions: Vec<Subscription>,
    groups: Vec<ResourceGroup>,
    resources: Vec<Resource>,
    findings: Vec<Finding>,
    edges: Vec<Edge>,
}

pub(crate) struct Branch {
    pub id: String,
    pub name: String,
    pub groups: Vec<usize>,
    pub count: usize,
}

pub(crate) struct Group {
    pub id: String,
    pub name: String,
    pub subscription: String,
    pub members: Vec<usize>,
}

pub(crate) struct Link {
    pub kind: EdgeKind,
    pub peer: String,
    pub outbound: bool,
}

pub(crate) struct Row {
    pub resource: Resource,
    pub group: usize,
    pub kind: String,
    pub location: String,
    pub issues: Vec<usize>,
    pub links: Vec<Link>,
    pub search: String,
}

impl Row {
    pub fn tagged(&self) -> bool {
        self.resource
            .tags
            .as_ref()
            .and_then(Value::as_object)
            .is_some_and(|tags| !tags.is_empty())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Run {
    pub category: String,
    pub query_name: String,
    pub row_count: Option<u64>,
    pub duration_ms: Option<u64>,
    pub error: Option<String>,
    pub provenance: Option<Value>,
}

pub(crate) struct Estate {
    pub runs: Vec<Run>,
    pub history: Vec<Observation>,
    pub required: Option<Vec<String>>,
    pub path: Option<PathBuf>,
    pub snapshots: Vec<Snapshot>,
    pub current: usize,
    pub subscriptions: Vec<Branch>,
    pub groups: Vec<Group>,
    pub rows: Vec<Row>,
    by_id: HashMap<String, usize>,
    join_columns: BTreeMap<String, String>,
    pack_error: Option<String>,
    pub inventory: BTreeMap<String, Vec<String>>,
    pub descriptions: BTreeMap<String, String>,
    pub governance: azdocs::report::GovernanceAnalysis,
    pub findings: Vec<Finding>,
    pub source_groups: Vec<ResourceGroup>,
    pub source_subs: Vec<Subscription>,
    pub edges: Vec<Edge>,
    pub comparison: Option<Value>,
    sample_queries: BTreeMap<String, Vec<Value>>,
}

impl Estate {
    pub fn load(source: Source, labels: &Labels) -> Result<Arc<Self>> {
        let (
            snapshots,
            current,
            mut inventory,
            queries,
            sample_queries,
            comparison,
            runs,
            history,
            required,
        ) = if let Some(path) = &source.path {
            let store = Store::open_read_only(path)?;
            let entries = store.list_snapshots()?;
            let document = load_config().ok();
            let snapshots: Vec<_> = entries
                .iter()
                .map(|entry| entry.snapshot.clone())
                .filter(|s| s.status.is_usable())
                .map(|s| Snapshot {
                    id: s.id,
                    name: document
                        .as_ref()
                        .and_then(|doc| {
                            doc.values
                                .tenants
                                .values()
                                .find(|p| p.tenant_id.eq_ignore_ascii_case(&s.tenant_id))
                        })
                        .map_or_else(|| s.tenant_id.clone(), |p| p.name.clone()),
                    tenant: s.tenant_id,
                    date: s.created_at.format("%d %b %Y · %H:%M UTC").to_string(),
                    status: s.status.as_str().into(),
                })
                .collect();
            let current = snapshots
                .iter()
                .position(|s| source.snapshot.as_ref().is_none_or(|id| id == &s.id))
                .with_context(|| labels.desktop.shell.empty_title.clone())?;
            let id = &snapshots[current].id;
            let store = store.with_tenant(Some(&snapshots[current].tenant));
            let inventory = Inventory {
                subscriptions: store.subscriptions(id)?,
                groups: store.resource_groups(id)?,
                resources: store.resources(id)?,
                findings: store.findings(id)?,
                edges: store.edges(id)?,
            };
            let queries = store.query_result_names(id)?;
            let runs = store
                .query_runs(id)?
                .into_iter()
                .map(|r| Run {
                    query_name: r.query_name,
                    category: r.category,
                    row_count: r.row_count,
                    duration_ms: r.duration_ms,
                    error: r.error,
                    provenance: r.provenance.and_then(|v| serde_json::to_value(v).ok()),
                })
                .collect();
            let history = entries
                .iter()
                .filter(|v| {
                    v.snapshot.status.is_usable()
                        && v.snapshot.tenant_id == snapshots[current].tenant
                })
                .map(|v| Observation {
                    created_at: v.snapshot.created_at,
                    id: v.snapshot.id.clone(),
                    date: v.snapshot.created_at.format("%d %b %Y · %H:%M").to_string(),
                    status: v.snapshot.status.as_str().to_owned(),
                    notes: v.snapshot.notes.clone(),
                    resources: v.resources,
                    findings: v.findings,
                    subscriptions: v.subscriptions,
                })
                .collect();
            let required = document
                .and_then(|doc| doc.for_snapshot(&snapshots[current].tenant).ok())
                .map(|config| config.audit.required_tags);
            (
                snapshots,
                current,
                inventory,
                queries,
                BTreeMap::new(),
                None,
                runs,
                history,
                required,
            )
        } else {
            let sample: Sample = serde_json::from_str(include_str!("../assets/estate.json"))?;
            let snapshot = Snapshot {
                id: sample.id,
                name: sample.tenant.clone(),
                tenant: sample.tenant,
                date: sample.created_at,
                status: sample.status,
            };
            let inventory = Inventory {
                subscriptions: sample
                    .subscriptions
                    .iter()
                    .map(subscription_from_row)
                    .collect::<Option<_>>()
                    .context("sample subscriptions")?,
                groups: sample
                    .resource_groups
                    .iter()
                    .map(resource_group_from_row)
                    .collect::<Option<_>>()
                    .context("sample groups")?,
                resources: sample
                    .resources
                    .iter()
                    .map(resource_from_row)
                    .collect::<Option<_>>()
                    .context("sample resources")?,
                findings: sample.findings.into_iter().map(Into::into).collect(),
                edges: sample
                    .edges
                    .into_iter()
                    .map(|edge| {
                        Ok(Edge {
                            source_id: normalize_arm_id(&edge.source_id),
                            target_id: normalize_arm_id(&edge.target_id),
                            kind: EdgeKind::parse(&edge.kind).context("sample edge")?,
                            properties: None,
                        })
                    })
                    .collect::<Result<_>>()?,
            };
            (
                vec![snapshot],
                0,
                inventory,
                sample.queries.keys().cloned().collect(),
                sample.queries,
                Some(sample.comparison),
                sample.query_runs,
                sample.history,
                Some(sample.required),
            )
        };
        inventory.findings.sort_by(|a, b| {
            (a.severity, &a.query_name, &a.resource_id).cmp(&(
                b.severity,
                &b.query_name,
                &b.resource_id,
            ))
        });
        let governance = azdocs::report::governance::analyse(
            &inventory.subscriptions,
            &inventory.groups,
            &inventory.resources,
            &inventory.findings,
        );
        let (subscriptions, groups, rows) = inventory.index(labels);

        // Prefer snapshot wording. Older databases only stored the run name and category.
        let pack = azdocs::querypack::QueryPack::load();
        let pack_error = pack.as_ref().err().map(ToString::to_string);
        let pack = pack.ok();
        let mut join_columns = BTreeMap::new();
        let mut directory = BTreeMap::<String, Vec<String>>::new();
        let mut descriptions = BTreeMap::new();
        // Runs with no stored rows still carry failure, provenance and scope.
        let mut names = queries.iter().collect::<std::collections::BTreeSet<_>>();
        names.extend(runs.iter().map(|r| &r.query_name));
        for name in names {
            let run = runs.iter().find(|r| &r.query_name == name);
            let recorded = |key: &str| run?.provenance.as_ref()?.get(key)?.as_str();
            let def = pack.as_ref().and_then(|p| p.get(name));
            if matches!(
                name.as_str(),
                "all_resources" | "subscriptions" | "resource_groups"
            ) || recorded("kind").map_or_else(
                || def.is_some_and(|q| matches!(q.kind, azdocs::querypack::QueryKind::Finding)),
                |k| k == "finding",
            ) {
                continue;
            }
            if queries.contains(name)
                && let Some(column) = recorded("resource_id_field")
                    .or_else(|| recorded("resourceIdField"))
                    .or_else(|| def.and_then(|d| d.resource_column()))
            {
                join_columns.insert(name.clone(), column.to_owned());
            }
            let category = recorded("category")
                .or_else(|| run.map(|r| r.category.as_str()))
                .or_else(|| def.map(|d| d.category.as_str()))
                .unwrap_or(&labels.desktop.nav.inventory);
            directory
                .entry(category.to_owned())
                .or_default()
                .push(name.clone());
            if let Some(description) =
                recorded("description").or_else(|| def.map(|d| d.description.as_str()))
            {
                descriptions.insert(name.clone(), description.to_owned());
            }
        }
        Ok(Arc::new(Self {
            path: source.path,
            runs,
            history,
            required,
            source_groups: inventory.groups,
            source_subs: inventory.subscriptions,
            edges: inventory.edges,
            findings: inventory.findings,
            governance,
            comparison,
            snapshots,
            current,
            subscriptions,
            groups,
            by_id: rows
                .iter()
                .enumerate()
                .map(|(ix, row)| (row.resource.id.clone(), ix))
                .collect(),
            rows,
            join_columns,
            pack_error,
            inventory: directory,
            descriptions,
            sample_queries,
        }))
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshots[self.current]
    }

    pub(crate) fn subscription_scope(&self, id: &str) -> Option<&Branch> {
        let id = id.trim_end_matches('/').strip_prefix("/subscriptions/")?;
        self.subscriptions
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(id))
    }

    pub(crate) fn target_name<'a>(&'a self, id: &'a str) -> &'a str {
        if let Some(row) = self.row_index(id) {
            return &self.rows[row].resource.name;
        }
        self.subscription_scope(id)
            .map_or_else(|| azdocs::model::short_name(id), |sub| &sub.name)
    }

    pub(crate) fn in_subscription(&self, id: &str, sub: usize) -> bool {
        let expected = &self.subscriptions[sub].id;
        self.row_index(id).map_or_else(
            || {
                id.strip_prefix("/subscriptions/")
                    .and_then(|v| v.split('/').next())
                    .is_some_and(|s| s == expected)
            },
            |ix| self.groups[self.rows[ix].group].subscription == *expected,
        )
    }

    pub(crate) fn row_index(&self, normalized_id: &str) -> Option<usize> {
        self.by_id.get(normalized_id).copied()
    }

    pub(crate) fn query_resource(&self, name: &str, row: &Value) -> Option<usize> {
        let column = self.join_columns.get(name).map_or("id", String::as_str);
        let id = row.get(column)?.as_str()?;
        self.row_index(&normalize_arm_id(id))
    }

    pub(crate) fn collected(&self, ix: usize) -> Result<Vec<(String, String, Vec<Value>)>> {
        if let Some(error) = &self.pack_error {
            anyhow::bail!("{error}");
        }
        let snapshot = self.snapshot();
        let store = self
            .path
            .as_deref()
            .map(Store::open_read_only)
            .transpose()?
            .map(|s| s.with_tenant(Some(&snapshot.tenant)));
        let id = &self.rows[ix].resource.id;
        let mut results = vec![];
        for (name, column) in &self.join_columns {
            let rows = if let Some(store) = &store {
                store.query_results_for_resource(&snapshot.id, name, column, id)?
            } else {
                self.sample_queries[name]
                    .iter()
                    .filter(|r| self.query_resource(name, r) == Some(ix))
                    .cloned()
                    .collect()
            };
            if !rows.is_empty() {
                results.push((name.clone(), column.clone(), rows));
            }
        }
        Ok(results)
    }

    pub(crate) fn summaries(&self, labels: &Labels) -> Result<Vec<EvidenceTable>> {
        let snapshot = self.snapshot();
        if let Some(path) = &self.path {
            let store = Store::open_read_only(path)?.with_tenant(Some(&snapshot.tenant));
            let report = azdocs::report::ReportContext::build_for_desktop(&store, &snapshot.id)?;
            return Ok(report.posture.tables(labels));
        }
        let date = self
            .history
            .iter()
            .find(|entry| entry.id == snapshot.id)
            .context("sample snapshot timestamp")?
            .created_at;
        let runs = self
            .runs
            .iter()
            .map(|r| azdocs::model::QueryRun {
                query_name: r.query_name.clone(),
                category: r.category.clone(),
                row_count: r.row_count,
                duration_ms: r.duration_ms,
                error: r.error.clone(),
                rows_dropped: None,
                provenance: None,
            })
            .collect::<Vec<_>>();
        let resources = self
            .rows
            .iter()
            .map(|row| row.resource.clone())
            .collect::<Vec<_>>();
        Ok(PostureReport::build(&self.sample_queries, &runs, date, &resources).tables(labels))
    }

    pub fn query(&self, name: &str) -> Result<Vec<Value>> {
        if let Some(path) = &self.path {
            let snapshot = self.snapshot();
            Ok(Store::open_read_only(path)?
                .with_tenant(Some(&snapshot.tenant))
                .query_results(&snapshot.id, name)?)
        } else {
            Ok(self.sample_queries.get(name).cloned().unwrap_or_default())
        }
    }
}

impl Inventory {
    fn index(&mut self, labels: &Labels) -> (Vec<Branch>, Vec<Group>, Vec<Row>) {
        self.resources
            .sort_by_cached_key(|r| (r.name.to_lowercase(), r.id.clone()));
        let mut branches = BTreeMap::new();
        for sub in &self.subscriptions {
            let id = sub.subscription_id.to_lowercase();
            branches.insert(
                id.clone(),
                Branch {
                    id,
                    name: sub.display_name.clone(),
                    groups: vec![],
                    count: 0,
                },
            );
        }
        let (buckets, by_resource) = bucket_resources(
            &self.groups,
            &self.resources,
            &[],
            &labels.common.subscription_scope,
        );
        let mut groups: Vec<_> = buckets
            .into_iter()
            .enumerate()
            .map(|(ix, b)| {
                let id = b.subscription_id.to_lowercase();
                let branch = branches.entry(id.clone()).or_insert_with(|| Branch {
                    id,
                    name: b.subscription_id,
                    groups: vec![],
                    count: 0,
                });
                branch.groups.push(ix);
                branch.count += b.resources.len();
                Group {
                    id: b.id,
                    name: b.name,
                    subscription: branch.id.clone(),
                    members: Vec::with_capacity(b.resources.len()),
                }
            })
            .collect();
        let known: HashSet<_> = by_resource.keys().cloned().collect();
        let mut links: HashMap<_, Vec<_>> = HashMap::new();
        for edge in resolve_subnet_endpoints(self.edges.clone(), &known) {
            links.entry(edge.source_id.clone()).or_default().push(Link {
                kind: edge.kind,
                peer: edge.target_id.clone(),
                outbound: true,
            });
            links.entry(edge.target_id).or_default().push(Link {
                kind: edge.kind,
                peer: edge.source_id,
                outbound: false,
            });
        }
        let mut issues: HashMap<_, Vec<_>> = HashMap::new();
        for (index, issue) in self.findings.iter().enumerate() {
            if let Some(id) = &issue.resource_id {
                issues.entry(normalize_arm_id(id)).or_default().push(index);
            }
        }
        let rows = std::mem::take(&mut self.resources)
            .into_iter()
            .enumerate()
            .map(|(ix, resource)| {
                let group = by_resource[&resource.id];
                groups[group].members.push(ix);
                let branch = &branches[&groups[group].subscription];
                let kind = display_name(&resource.azure_type).to_owned();
                let location = resource
                    .location
                    .as_deref()
                    .map(|v| display_location(v).into_owned())
                    .unwrap_or_else(|| labels.desktop.estate.location_not_stored.clone());
                let tags = azdocs::model::rows::cell_to_string(resource.tags.as_ref());
                let search = format!(
                    "{} {} {} {} {} {} {} {} {}",
                    resource.name,
                    resource.id,
                    resource.azure_type,
                    kind,
                    location,
                    resource.location.as_deref().unwrap_or_default(),
                    groups[group].name,
                    branch.name,
                    tags
                )
                .to_lowercase();
                Row {
                    group,
                    kind,
                    location,
                    search,
                    issues: issues.remove(&resource.id).unwrap_or_default(),
                    links: links.remove(&resource.id).unwrap_or_default(),
                    resource,
                }
            })
            .collect();
        let mut subscriptions: Vec<_> = branches.into_values().collect();
        subscriptions.sort_by_key(|b| (std::cmp::Reverse(b.count), b.name.to_lowercase()));
        for sub in &mut subscriptions {
            sub.groups
                .sort_by_cached_key(|&ix| groups[ix].name.to_lowercase());
        }
        (subscriptions, groups, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use azdocs::model::SnapshotStatus;
    use serde_json::json;

    #[test]
    fn unit_startup_opens_only_existing_databases_with_usable_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let config = azdocs::config::ConfigDocument::parse(
            "[storage]\ndb_path = 'data.db'",
            Some(dir.path().join("azdocs.toml")),
        )
        .unwrap();
        let path = dir.path().join("data.db");
        assert_eq!(startup_database(Some(&config)), None);
        assert!(!path.exists());
        let store = Store::open(&path).unwrap();
        let snap = store.create_snapshot("fixture", None).unwrap();
        assert_eq!(startup_database(Some(&config)), None);
        store
            .set_snapshot_status(&snap.id, SnapshotStatus::Warnings)
            .unwrap();
        assert_eq!(startup_database(Some(&config)), Some(path));
    }

    #[test]
    fn unit_subscription_targets_are_distinct_from_resources_in_the_same_subscription() {
        let estate = Estate::load(Source::default(), &Labels::builtin().unwrap()).unwrap();
        let sub = &estate.subscriptions[0];
        let id = format!("/subscriptions/{}/", sub.id.to_uppercase());
        assert_eq!(estate.target_name(&id), sub.name);
        assert!(
            estate
                .subscription_scope(&format!("{id}resourcegroups/example"))
                .is_none()
        );
        let resource = &estate.rows[0].resource;
        assert_eq!(estate.target_name(&resource.id), resource.name);
    }

    #[test]
    fn unit_load_reads_usable_snapshot_and_query_rows_without_changing_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let store = Store::open(&path).unwrap();
        let snap = store.create_snapshot("tenant-a", None).unwrap();
        let resource = resource_from_row(&json!({
            "id":"/subscriptions/SubA/resourceGroups/Test/providers/Microsoft.Compute/virtualMachines/VM",
            "name":"VM","subscriptionId":"SubA","resourceGroup":"Test",
            "type":"Microsoft.Compute/virtualMachines","location":"uksouth"
        })).unwrap();
        store.insert_resources(&snap.id, &[resource]).unwrap();
        let rows = vec![json!({"name":"VM"})];
        store
            .insert_query_results(&snap.id, "example", &rows)
            .unwrap();
        store
            .set_snapshot_status(&snap.id, SnapshotStatus::Complete)
            .unwrap();
        store.create_snapshot("tenant-b", None).unwrap();
        drop(store);
        let before = std::fs::read(&path).unwrap();
        let estate = Estate::load(
            Source {
                path: Some(path.clone()),
                snapshot: None,
            },
            &Labels::builtin().unwrap(),
        )
        .unwrap();
        assert_eq!(estate.snapshots.len(), 1);
        assert_eq!(estate.snapshot().id, snap.id);
        assert_eq!(estate.subscriptions[0].id, "suba");
        assert_eq!(estate.groups[estate.rows[0].group].members, [0]);
        assert_eq!(estate.query("example").unwrap(), rows);
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn unit_patch_rows_follow_the_recorded_resource_id_in_the_selected_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("patch.db");
        let labels = Labels::builtin().unwrap();
        let store = Store::open(&path).unwrap();
        let snap = store.create_snapshot("tenant-a", None).unwrap();
        let other = store.create_snapshot("tenant-b", None).unwrap();
        let id = "/subscriptions/SubA/resourceGroups/Test/providers/Microsoft.Compute/virtualMachines/VM";
        let vm = resource_from_row(&json!({
            "id": id, "name":"VM", "subscriptionId":"SubA", "resourceGroup":"Test",
            "type":"Microsoft.Compute/virtualMachines"
        }))
        .unwrap();
        store.insert_resources(&snap.id, &[vm]).unwrap();
        let row = json!({"id": "child", "resourceId": id.to_uppercase(), "securityUpdates": 3});
        let key = "patch_assessments";
        store
            .insert_query_results(&snap.id, key, &[row.clone(), json!({"resourceId":"other"})])
            .unwrap();
        store
            .insert_query_results(
                &other.id,
                key,
                &[json!({"resourceId": id, "securityUpdates": 9})],
            )
            .unwrap();
        for s in [&snap.id, &other.id] {
            store
                .set_snapshot_status(s, SnapshotStatus::Complete)
                .unwrap();
        }
        drop(store);
        let estate = Estate::load(
            Source {
                path: Some(path),
                snapshot: Some(snap.id),
            },
            &labels,
        )
        .unwrap();
        let ix = estate.query_resource(key, &row).unwrap();
        assert_eq!(estate.rows[ix].resource.id, normalize_arm_id(id));
        assert_eq!(
            estate.collected(ix).unwrap(),
            [(key.to_owned(), "resourceId".to_owned(), vec![row])]
        );
    }

    #[test]
    fn unit_summaries_distinguish_absent_empty_and_failed_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("statuses.db");
        let labels = Labels::builtin().unwrap();
        let store = Store::open(&path).unwrap();
        let snap = store.create_snapshot("tenant-a", None).unwrap();
        for (name, error) in [
            ("policy_states", Some("denied")),
            ("policy_exemptions", None),
        ] {
            store
                .record_query_run(
                    &snap.id,
                    &azdocs::model::QueryRun {
                        query_name: name.into(),
                        category: "governance".into(),
                        row_count: Some(0),
                        duration_ms: Some(20),
                        provenance: None,
                        error: error.map(str::to_owned),
                        rows_dropped: None,
                    },
                )
                .unwrap();
        }
        store
            .set_snapshot_status(&snap.id, SnapshotStatus::Complete)
            .unwrap();
        drop(store);
        let estate = Estate::load(
            Source {
                path: Some(path),
                snapshot: Some(snap.id),
            },
            &labels,
        )
        .unwrap();
        assert_eq!(
            estate.inventory["governance"],
            ["policy_exemptions", "policy_states"]
        );
        let tables = estate.summaries(&labels).unwrap();
        for (name, status) in [
            ("policy_states", "failed"),
            ("policy_exemptions", "empty"),
            ("advisor_cost_recommendations", "not_collected"),
        ] {
            let table = tables.iter().find(|t| t.key == name).unwrap();
            assert!(table.status.contains(&labels.report.posture.values[status]));
            assert!(table.rows.is_empty());
        }
    }

    #[test]
    fn unit_load_leaves_missing_database_absent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing.db");
        let source = Source {
            path: Some(path.clone()),
            snapshot: None,
        };
        assert!(Estate::load(source, &Labels::builtin().unwrap()).is_err());
        assert!(!path.exists());
    }
}
