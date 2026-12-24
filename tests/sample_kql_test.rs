//! The sample's query engine against the query pack it has to answer.

use std::collections::{BTreeMap, BTreeSet};

use azdocs::querypack::{QueryKind, QueryPack};
use azdocs::sample::kql::{self, Row, Tables};
use azdocs::store::Store;
use serde_json::{Value, json};

/// A query the engine cannot run would leave a hole in the sample, so a new
/// one that needs more of the language fails here first.
#[test]
fn unit_every_builtin_query_runs() {
    let empty = json!({
        "id": "/subscriptions/s/resourceGroups/g/providers/p/t/n", "name": "n",
        "type": "p/t", "properties": {},
    });
    let Value::Object(row) = empty else {
        unreachable!()
    };
    let pack = QueryPack::builtin().unwrap();
    // One row of the type each query asks for would need every type spelled
    // out; one row everywhere is enough to reach each operator's parser.
    let rows: BTreeMap<String, Vec<Row>> = pack
        .all()
        .iter()
        .flat_map(|def| def.kql.split_whitespace())
        .filter(|word| word.ends_with("resources") || *word == "resourcechanges")
        .map(|table| (table.to_owned(), vec![row.clone()]))
        .collect();

    for def in pack.all() {
        let answer = kql::run(
            &def.kql,
            &Tables {
                rows: &rows,
                now: chrono::Utc::now(),
            },
        );
        assert!(answer.is_ok(), "{}: {}", def.name, answer.unwrap_err());
    }
}

/// Developer affordance: replays the pack over a real collection and compares
/// the engine's answers with the ones Azure gave. Prints names and counts,
/// never what a row says.
///
/// ```sh
/// AZDOCS_COMPARE_DB=path/to/azdocs.db cargo test --test sample_kql_test -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs a database collected from a real tenant"]
fn compares_with_a_real_collection() {
    let path = std::env::var("AZDOCS_COMPARE_DB").expect("AZDOCS_COMPARE_DB names a database");
    let store = Store::open_read_only(path.as_ref()).unwrap();
    let snapshot = store
        .list_snapshots()
        .unwrap()
        .into_iter()
        .map(|entry| entry.snapshot)
        .find(|snapshot| snapshot.status.is_usable())
        .unwrap();
    let resources: Vec<Row> = store
        .resources(&snapshot.id)
        .unwrap()
        .into_iter()
        .map(|r| {
            let Value::Object(row) = json!({
                "id": r.display_id, "name": r.name, "type": r.azure_type, "kind": r.kind,
                "location": r.location, "resourceGroup": r.resource_group,
                "subscriptionId": r.subscription_id, "tags": r.tags, "sku": r.sku,
                "identity": r.identity, "properties": r.properties,
            }) else {
                unreachable!()
            };
            row
        })
        .collect();
    let tables = BTreeMap::from([("resources".to_owned(), resources)]);
    let runs = store.query_runs(&snapshot.id).unwrap();
    let findings = store.findings(&snapshot.id).unwrap();
    let pack = QueryPack::builtin().unwrap();
    let folded = |value: &Value| value.to_string().to_lowercase();

    let mut agreed = 0;
    for def in pack.all() {
        let ran = runs
            .iter()
            .any(|run| run.query_name == def.name && run.error.is_none());
        // Tables other than `resources` are not stored as collected.
        if !ran || !def.kql.trim_start().starts_with("resources") || def.kql.contains("servicesres")
        {
            continue;
        }
        let ours = kql::run(
            &def.kql,
            &Tables {
                rows: &tables,
                now: snapshot.created_at,
            },
        )
        .unwrap();
        if def.kind == QueryKind::Finding {
            let ours: BTreeSet<_> = ours.iter().map(folded).collect();
            let theirs: BTreeSet<_> = findings
                .iter()
                .filter(|finding| finding.query_name == def.name)
                .filter_map(|finding| finding.detail.as_ref())
                .map(folded)
                .collect();
            if ours == theirs {
                agreed += 1;
            } else {
                println!(
                    "{:<40} finding  ours {} theirs {} shared {}",
                    def.name,
                    ours.len(),
                    theirs.len(),
                    ours.intersection(&theirs).count()
                );
            }
            continue;
        }
        if matches!(def.name.as_str(), "all_resources") {
            continue;
        }
        let theirs = store.query_results(&snapshot.id, &def.name).unwrap();
        let mut columns = BTreeMap::<String, usize>::new();
        if ours.len() == theirs.len() {
            for (a, b) in ours.iter().zip(&theirs) {
                for (name, value) in b.as_object().unwrap() {
                    if folded(a.get(name).unwrap_or(&Value::Null)) != folded(value) {
                        *columns.entry(name.clone()).or_default() += 1;
                    }
                }
            }
        }
        if ours.len() == theirs.len() && columns.is_empty() {
            agreed += 1;
        } else {
            println!(
                "{:<40} rows     ours {} theirs {} columns {columns:?}",
                def.name,
                ours.len(),
                theirs.len()
            );
        }
    }
    println!("{agreed} queries agree exactly");
}
