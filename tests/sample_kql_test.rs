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

/// The summaries a check gives for one network security group with this rule.
fn open_rule(check: &str, addresses_and_ports: Value) -> Vec<String> {
    let mut properties = json!({
        "priority": 100, "direction": "Inbound", "access": "Allow", "protocol": "Tcp",
    });
    let (Value::Object(all), Value::Object(given)) = (&mut properties, addresses_and_ports) else {
        unreachable!()
    };
    all.extend(given);
    let Value::Object(group) = json!({
        "id": "/subscriptions/s/resourcegroups/g/providers/microsoft.network/networksecuritygroups/nsg",
        "name": "nsg", "type": "microsoft.network/networksecuritygroups",
        "resourceGroup": "g", "subscriptionId": "s",
        "properties": {"securityRules": [{"name": "rule", "properties": properties}]},
    }) else {
        unreachable!()
    };
    let pack = QueryPack::builtin().unwrap();
    let checks = pack.all();
    let def = checks.iter().find(|def| def.name == check).unwrap();
    let rows = BTreeMap::from([("resources".to_owned(), vec![group])]);
    let now = chrono::Utc::now();
    kql::run(&def.kql, &Tables { rows: &rows, now })
        .unwrap()
        .iter()
        .map(|row| row["summary"].as_str().unwrap().to_owned())
        .collect()
}

const FROM_INTERNET: &str = "nsg_open_to_internet";
const MANAGEMENT: &str = "nsg_management_ports_open";

/// Azure sends the list fields of a one-value rule as `[]`, and an empty list
/// is not "empty" to KQL. Reading it in place of the single value dropped the
/// rule from both checks.
#[test]
fn unit_open_rule_is_found_when_its_lists_are_empty() {
    let rule = json!({
        "sourceAddressPrefix": "*", "sourceAddressPrefixes": [],
        "destinationPortRange": "3389", "destinationPortRanges": [],
    });

    assert_eq!(
        open_rule(FROM_INTERNET, rule.clone()),
        ["nsg: rule rule allows Internet -> Tcp 3389"]
    );
    assert_eq!(
        open_rule(MANAGEMENT, rule),
        ["nsg: rule rule exposes management port 3389 to the Internet"]
    );
}

#[test]
fn unit_open_rule_is_found_when_it_has_no_lists() {
    let rule = json!({"sourceAddressPrefix": "Internet", "destinationPortRange": "22"});

    assert_eq!(
        open_rule(FROM_INTERNET, rule.clone()),
        ["nsg: rule rule allows Internet -> Tcp 22"]
    );
    assert_eq!(
        open_rule(MANAGEMENT, rule),
        ["nsg: rule rule exposes management port 22 to the Internet"]
    );
}

#[test]
fn unit_open_rule_is_found_when_only_its_lists_are_filled() {
    let rule = json!({
        "sourceAddressPrefix": "", "sourceAddressPrefixes": ["10.0.0.0/8", "0.0.0.0/0"],
        "destinationPortRange": "", "destinationPortRanges": ["443", "3380-3390"],
    });

    assert_eq!(
        open_rule(FROM_INTERNET, rule.clone()),
        ["nsg: rule rule allows Internet -> Tcp 443,3380-3390"]
    );
    assert_eq!(
        open_rule(MANAGEMENT, rule),
        ["nsg: rule rule exposes management port 3380-3390 to the Internet"]
    );
}

#[test]
fn unit_open_rule_is_found_when_one_list_is_filled_and_the_other_empty() {
    let sources = json!({
        "sourceAddressPrefix": "", "sourceAddressPrefixes": ["Internet"],
        "destinationPortRange": "*", "destinationPortRanges": [],
    });
    let ports = json!({
        "sourceAddressPrefix": "*", "sourceAddressPrefixes": [],
        "destinationPortRange": "", "destinationPortRanges": ["22"],
    });

    for rule in [sources, ports] {
        assert_eq!(open_rule(FROM_INTERNET, rule.clone()).len(), 1, "{rule}");
        assert_eq!(open_rule(MANAGEMENT, rule.clone()).len(), 1, "{rule}");
    }
}

#[test]
fn unit_rule_is_left_alone_when_it_is_not_open_to_the_internet() {
    let private = json!({
        "sourceAddressPrefix": "10.0.0.0/8", "sourceAddressPrefixes": [],
        "destinationPortRange": "3389", "destinationPortRanges": [],
    });
    // Its source is an application security group, so every address is blank.
    let group = json!({
        "sourceAddressPrefix": "", "sourceAddressPrefixes": [],
        "destinationPortRange": "22", "destinationPortRanges": [],
    });
    let mut denied = json!({
        "sourceAddressPrefix": "*", "sourceAddressPrefixes": [],
        "destinationPortRange": "22", "destinationPortRanges": [],
    });
    let mut outbound = denied.clone();
    denied["access"] = json!("Deny");
    outbound["direction"] = json!("Outbound");

    for rule in [private, group, denied, outbound] {
        for check in [FROM_INTERNET, MANAGEMENT] {
            assert!(open_rule(check, rule.clone()).is_empty(), "{check} {rule}");
        }
    }
}

#[test]
fn unit_open_web_port_is_not_reported_as_a_management_port() {
    let rule = json!({
        "sourceAddressPrefix": "*", "sourceAddressPrefixes": [],
        "destinationPortRange": "443", "destinationPortRanges": [],
    });

    assert_eq!(open_rule(FROM_INTERNET, rule.clone()).len(), 1);
    assert!(open_rule(MANAGEMENT, rule).is_empty());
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
        let table = def
            .kql
            .lines()
            .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with("//"))
            .unwrap_or_default();
        // Tables other than `resources` are not stored as collected.
        if !ran || !table.trim_start().starts_with("resources") || def.kql.contains("servicesres") {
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
