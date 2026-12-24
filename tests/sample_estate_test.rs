//! The Contoso sample is data, so these tests read it as a customer would:
//! rendered, collected, and out of the database.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::OnceLock;

use azdocs::model::websites::EndpointStatus;
use azdocs::model::{EdgeKind, Resource, Severity, SnapshotStatus};
use azdocs::sample::Sample;
use azdocs::store::Store;
use chrono::{DateTime, Utc};
use serde_json::Value;

fn newest() -> DateTime<Utc> {
    "2026-12-24T07:30:00Z".parse().unwrap()
}

/// Contoso, rendered once for the whole file, with its snapshots oldest first.
fn contoso() -> (Store, Vec<String>) {
    static RENDERED: OnceLock<tempfile::TempDir> = OnceLock::new();
    let folder = RENDERED.get_or_init(|| {
        let folder = tempfile::tempdir().unwrap();
        Sample::builtin()
            .and_then(|sample| sample.write(&folder.path().join("contoso.db"), newest()))
            .unwrap_or_else(|err| panic!("{err}"));
        folder
    });
    let store = Store::open_read_only(&folder.path().join("contoso.db")).unwrap();
    let mut snapshots = store.list_snapshots().unwrap();
    snapshots.sort_by_key(|counts| counts.snapshot.created_at);
    let ids = snapshots.into_iter().map(|c| c.snapshot.id).collect();
    (store, ids)
}

fn latest() -> (Store, String) {
    let (store, ids) = contoso();
    let last = ids.last().unwrap().clone();
    (store, last)
}

/// Every text in a value, wherever it is.
fn texts<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|item| texts(item, found)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, found)),
        _ => {}
    }
}

fn severities(store: &Store, id: &str) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for finding in store.findings(id).unwrap() {
        *counts.entry(finding.severity.as_str()).or_default() += 1;
    }
    counts
}

/// `10.10.0.0/16` as its first and last address.
fn range(prefix: &str) -> (u32, u32) {
    let (address, bits) = prefix.split_once('/').unwrap();
    let first = u32::from(address.parse::<Ipv4Addr>().unwrap());
    let size = 1u32 << (32 - bits.parse::<u32>().unwrap());
    assert_eq!(
        first % size,
        0,
        "{prefix} does not start on its own boundary"
    );
    (first, first + size - 1)
}

#[test]
fn contoso_has_six_dated_snapshots_when_rendered() {
    let (store, ids) = contoso();
    let taken: Vec<_> = ids
        .iter()
        .map(|id| store.get_snapshot(id).unwrap())
        .collect();
    assert_eq!(taken.len(), 6);
    assert_eq!(taken[5].created_at, newest());
    assert!(taken.iter().all(|snapshot| snapshot.notes.is_some()));
    // One query failed in one of them, so the app has a gap to show.
    let status: Vec<_> = taken.iter().map(|snapshot| snapshot.status).collect();
    assert_eq!(
        status
            .iter()
            .filter(|status| **status == SnapshotStatus::Partial)
            .count(),
        1
    );
    assert_eq!(status[5], SnapshotStatus::Complete);
}

#[test]
fn contoso_grows_and_gets_safer_when_read_in_order() {
    let (store, ids) = contoso();
    let sizes: Vec<_> = ids
        .iter()
        .map(|id| store.resources(id).unwrap().len())
        .collect();
    assert!((280..=350).contains(&sizes[5]), "{sizes:?}");
    assert!(sizes[0] * 2 < sizes[5], "{sizes:?}");

    let (first, last) = (severities(&store, &ids[0]), severities(&store, &ids[5]));
    let total = |counts: &BTreeMap<_, usize>| counts.values().sum::<usize>();
    assert!(total(&last) * 2 <= total(&first), "{first:?} {last:?}");
    assert!(last["high"] < first["high"], "{first:?} {last:?}");
    // Still something to look at in every list the app has.
    for severity in [
        Severity::High,
        Severity::Medium,
        Severity::Low,
        Severity::Info,
    ] {
        assert!(last.contains_key(severity.as_str()), "{last:?}");
    }
}

#[test]
fn contoso_spans_the_world_when_grouped_by_region() {
    let (store, last) = latest();
    let subscriptions = store.subscriptions(&last).unwrap();
    assert!(subscriptions.len() >= 9, "{}", subscriptions.len());
    let places: BTreeSet<_> = store
        .resources(&last)
        .unwrap()
        .into_iter()
        .filter_map(|resource| resource.location)
        .collect();
    for place in [
        "uksouth",
        "swedencentral",
        "eastus2",
        "southeastasia",
        "brazilsouth",
        "southafricanorth",
        "uaenorth",
    ] {
        assert!(places.contains(place), "{place} is not in {places:?}");
    }
}

#[test]
fn contoso_runs_ai_and_containers_when_newest() {
    let (store, last) = latest();
    let types: BTreeSet<_> = store
        .resources(&last)
        .unwrap()
        .into_iter()
        .map(|resource| resource.azure_type)
        .collect();
    for wanted in [
        "microsoft.cognitiveservices/accounts",
        "microsoft.cognitiveservices/accounts/projects",
        "microsoft.search/searchservices",
        "microsoft.machinelearningservices/workspaces",
        "microsoft.app/containerapps",
        "microsoft.containerservice/managedclusters",
        "microsoft.fabric/capacities",
        "microsoft.databricks/workspaces",
    ] {
        assert!(types.contains(wanted), "{wanted}");
    }
}

#[test]
fn contoso_shows_every_kind_of_link_when_mapped() {
    let (store, last) = latest();
    let kinds: BTreeSet<_> = store
        .edges(&last)
        .unwrap()
        .into_iter()
        .map(|edge| edge.kind)
        .collect();
    let missing: Vec<_> = [
        EdgeKind::SubnetOf,
        EdgeKind::InVnet,
        EdgeKind::PeeredWith,
        EdgeKind::NsgAttached,
        EdgeKind::NicInSubnet,
        EdgeKind::AttachedTo,
        EdgeKind::PrivateEndpointFor,
        EdgeKind::DnsLinked,
        EdgeKind::DependsOn,
        EdgeKind::RunsOn,
        EdgeKind::UsesIdentity,
        EdgeKind::LogsTo,
        EdgeKind::Monitors,
    ]
    .into_iter()
    .filter(|kind| !kinds.contains(kind))
    .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn contoso_websites_all_have_an_address_when_newest() {
    let (store, last) = latest();
    let sites = store.website_endpoints(&last).unwrap();
    assert!(
        sites
            .iter()
            .any(|site| site.hostname.as_deref() == Some("www.contoso.com")),
        "{sites:#?}"
    );
    assert!(sites.iter().all(|site| site.hostname.is_some()));
}

/// The content file, the pictures and the estate each name the websites, so a
/// renamed app would otherwise lose its picture without a word.
#[test]
fn contoso_websites_each_have_a_page_and_a_picture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/sample/websites");
    let content = std::fs::read_to_string(folder.join("content.toml")).unwrap();
    let content: toml::Table = toml::from_str(&content).unwrap();
    let pages: BTreeSet<String> = content["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| page["host"].as_str().unwrap().to_owned())
        .collect();
    let pictures: BTreeSet<String> = std::fs::read_dir(folder.join("pictures"))
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .map(|name| name.strip_suffix(".png").unwrap_or(&name).to_owned())
        .collect();
    let (store, snapshots) = contoso();
    let mut hosts = BTreeSet::new();
    for id in &snapshots {
        let ready: BTreeSet<_> = store
            .website_endpoints(id)
            .unwrap()
            .into_iter()
            .filter(|site| site.status == EndpointStatus::Ready)
            .map(|site| (site.url.unwrap(), site.hostname.unwrap()))
            .collect();
        let captured: BTreeSet<_> = store
            .website_captures(id, true)
            .unwrap()
            .into_iter()
            .map(|capture| {
                let size = image::load_from_memory(&capture.png).unwrap();
                assert_eq!((size.width(), size.height()), (1440, 900));
                capture.url
            })
            .collect();
        assert_eq!(captured, ready.iter().map(|(url, _)| url.clone()).collect());
        hosts.extend(ready.into_iter().map(|(_, host)| host));
    }

    assert_eq!(pages, hosts);
    assert_eq!(pictures, hosts);
}

#[test]
fn contoso_names_begin_as_the_framework_says() {
    let wrong = Sample::builtin().unwrap().misnamed();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn contoso_names_say_where_a_resource_is() {
    // Azure Backup's codes, which the framework names as one of its two sets.
    let codes = HashMap::from([
        ("uksouth", "uks"),
        ("swedencentral", "sdc"),
        ("eastus2", "eus2"),
        ("southeastasia", "sea"),
        ("brazilsouth", "brs"),
        ("southafricanorth", "san"),
        ("uaenorth", "uan"),
    ]);
    let (store, last) = latest();
    let mut wrong = Vec::new();
    for resource in store.resources(&last).unwrap() {
        let group = resource.resource_group.clone().unwrap_or_default();
        let env = group
            .split('-')
            .find(|part| ["prod", "test", "dev"].contains(part))
            .unwrap_or_default();
        let tag = resource.tags.as_ref().and_then(|tags| tags["env"].as_str());
        // Named by Azure, or, for a project, by the account it is in.
        let exempt = group.starts_with("mc_")
            || resource.azure_type.matches('/').count() > 1
                && resource.azure_type != "microsoft.sql/servers/databases"
            || resource.azure_type.ends_with("dnszones")
            || resource.azure_type == "microsoft.operationsmanagement/solutions";
        if exempt {
            continue;
        }
        let name = &resource.name;
        let code = resource
            .location
            .as_deref()
            .and_then(|location| codes.get(location));
        let elsewhere = codes
            .values()
            .find(|other| Some(*other) != code && name.contains(&format!("-{other}-")));
        if env.is_empty()
            || !name.contains(env)
            || tag.is_some_and(|tag| tag != env)
            || elsewhere.is_some()
        {
            wrong.push(format!("{name} ({env}, {:?})", resource.location));
        }
        // Everything numbered ends in three digits.
        if !name.chars().rev().take(3).all(|c| c.is_ascii_digit()) {
            wrong.push(format!("{name} has no instance number"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn contoso_refers_only_to_what_is_there() {
    let (store, ids) = contoso();
    for id in ids {
        let resources = store.resources(&id).unwrap();
        let known: HashSet<_> = resources.iter().map(|r| r.id.as_str()).collect();
        for resource in &resources {
            let mut found = Vec::new();
            for value in [&resource.properties, &resource.identity]
                .into_iter()
                .flatten()
            {
                texts(value, &mut found);
            }
            for text in found {
                let text = text.to_lowercase();
                if !text.starts_with("/subscriptions/") || !text.contains("/providers/") {
                    continue;
                }
                // A subnet or a front end is part of the resource it is in.
                let whole = text
                    .match_indices('/')
                    .map(|(at, _)| &text[..at])
                    .chain([text.as_str()])
                    .any(|prefix| known.contains(prefix));
                assert!(whole, "{} refers to {text}", resource.id);
            }
        }
    }
}

#[test]
fn contoso_networks_do_not_overlap() {
    let (store, last) = latest();
    let resources = store.resources(&last).unwrap();
    let of = |kind: &str| -> Vec<&Resource> {
        resources
            .iter()
            .filter(|resource| resource.azure_type == kind)
            .collect()
    };
    let mut networks = Vec::new();
    let mut subnets = HashMap::new();
    for network in of("microsoft.network/virtualnetworks") {
        let properties = network.properties.as_ref().unwrap();
        let space = range(
            properties["addressSpace"]["addressPrefixes"][0]
                .as_str()
                .unwrap(),
        );
        networks.push((space, &network.name));
        for subnet in properties["subnets"].as_array().unwrap() {
            let inside = range(subnet["properties"]["addressPrefix"].as_str().unwrap());
            assert!(
                space.0 <= inside.0 && inside.1 <= space.1,
                "{} is outside {}",
                subnet["name"],
                network.name
            );
            subnets.insert(subnet["id"].as_str().unwrap().to_lowercase(), inside);
        }
    }
    networks.sort();
    for pair in networks.windows(2) {
        assert!(pair[0].0.1 < pair[1].0.0, "{pair:?} overlap");
    }

    let mut addresses = HashMap::new();
    for card in of("microsoft.network/networkinterfaces") {
        let settings = &card.properties.as_ref().unwrap()["ipConfigurations"][0]["properties"];
        let address: Ipv4Addr = settings["privateIPAddress"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let subnet = subnets[&settings["subnet"]["id"].as_str().unwrap().to_lowercase()];
        assert!(
            (subnet.0 + 4..subnet.1).contains(&u32::from(address)),
            "{} has {address}, outside its subnet",
            card.name
        );
        if let Some(other) = addresses.insert(address, &card.name) {
            panic!("{other} and {} both have {address}", card.name);
        }
    }
}

#[test]
fn contoso_types_have_a_name_and_an_icon() {
    let table = |source: &str| -> toml::Table { source.parse().unwrap() };
    let names = table(include_str!("../data/display_names.toml"));
    let icons = table(include_str!("../data/icon_mapping.toml"));
    let icons = icons["types"].as_table().unwrap();
    let (store, ids) = contoso();
    let mut missing = BTreeSet::new();
    for id in ids {
        for resource in store.resources(&id).unwrap() {
            let known = |table: &toml::Table| {
                table.contains_key(&resource.azure_type)
                    || table
                        .values()
                        .filter_map(toml::Value::as_table)
                        .any(|section| section.contains_key(&resource.azure_type))
            };
            if !known(&names) || !known(icons) {
                missing.insert(resource.azure_type);
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn contoso_is_the_same_when_rendered_twice() {
    let sample = Sample::builtin().unwrap();
    let render = || {
        let store = Store::open_in_memory().unwrap();
        let ids = sample.render(&store, newest()).unwrap();
        (store, ids)
    };
    let ((one, ids), (two, same)) = (render(), render());
    assert_eq!(ids, same);
    for id in &ids {
        assert_eq!(one.edges(id).unwrap(), two.edges(id).unwrap());
        assert_eq!(one.findings(id).unwrap(), two.findings(id).unwrap());
        assert_eq!(
            format!("{:?}", one.resources(id).unwrap()),
            format!("{:?}", two.resources(id).unwrap())
        );
    }
}

/// The smallest estate that renders, for one mistake at a time.
const SMALL: &str = r#"
[estate]
company = "Fabrikam"
tenant_id = "00000000-0000-0000-0000-000000000001"
required_tags = []
[[subscriptions]]
key = "one"
name = "One"
management_group = "mg-one"
[[groups]]
name = "rg-web-prod-uks-001"
subscription = "one"
location = "uksouth"
[[groups.resources]]
type = "Microsoft.Storage/storageAccounts"
name = "stwebproduks001"
[[snapshots]]
key = "only"
days_ago = 0
notes = "The only one"
"#;

fn mistake(extra: &str) -> String {
    let source = SMALL.replace("[[snapshots]]", &format!("{extra}\n[[snapshots]]"));
    let problem = Sample::parse(&source, "small.toml").and_then(|sample| {
        let store = Store::open_in_memory()?;
        sample.render(&store, newest())
    });
    problem
        .expect_err("the estate has a mistake in it")
        .to_string()
}

#[test]
fn estate_says_which_entry_when_it_refers_to_nothing() {
    let problem = mistake(
        r#"[[groups.resources]]
type = "Microsoft.Network/networkInterfaces"
name = "nic-web-prod-uks-001"
properties = { networkSecurityGroup = { id = "{id:nsg-missing}" } }"#,
    );
    assert!(problem.contains("nic-web-prod-uks-001"), "{problem}");
    assert!(problem.contains("nsg-missing"), "{problem}");
}

#[test]
fn estate_says_which_type_when_services_does_not_have_it() {
    let problem = mistake(
        r#"[[groups.resources]]
type = "Microsoft.Quantum/workspaces"
name = "qw-web-prod-uks-001""#,
    );
    assert!(
        problem.contains("Microsoft.Quantum/workspaces"),
        "{problem}"
    );
}

#[test]
fn estate_is_refused_when_two_resources_share_a_name() {
    let problem = mistake(
        r#"[[groups.resources]]
type = "Microsoft.Storage/storageAccounts"
name = "stwebproduks001"
[[groups.resources]]
type = "Microsoft.Storage/storageAccounts"
name = "stwebproduks001""#,
    );
    assert!(problem.contains("stwebproduks001"), "{problem}");
}

#[test]
fn estate_is_refused_when_history_names_nothing() {
    let source = SMALL.replace(
        "notes = \"The only one\"",
        "notes = \"The only one\"\nadds = [\"vm-*\"]",
    );
    let problem = Sample::parse(&source, "small.toml").err().unwrap();
    assert!(problem.to_string().contains("vm-*"), "{problem}");
}

#[test]
fn misnamed_lists_a_resource_when_its_prefix_is_wrong() {
    let source = SMALL.replace("stwebproduks001", "webproduks001");
    let wrong = Sample::parse(&source, "small.toml").unwrap().misnamed();
    assert_eq!(
        wrong,
        [(
            "webproduks001".to_owned(),
            "microsoft.storage/storageaccounts".to_owned()
        )]
    );
}
