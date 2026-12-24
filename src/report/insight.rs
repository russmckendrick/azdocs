//! The comparisons the reports draw: what the estate is made of, how its
//! networks share out their addresses, which machines have a backup. Worked
//! out once from a snapshot, so every chart, table and sentence that uses a
//! figure uses the same one.
//!
//! Nothing here is wording. A renderer names what these figures mean from the
//! labels, and an absent answer stays absent: `None` is never a pass.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::azure_types::Family;
use crate::model::network::{AddressRange, vnet_address_prefixes, vnet_subnets};
use crate::model::{EdgeKind, Resource, azure_types, azure_values};

use super::analysis::ReportAnalysis;
use super::governance::tag_keys;

/// Resources by service family, in [`Family::ALL`] order.
pub type Mix = [usize; Family::ALL.len()];

const VNET: &str = "microsoft.network/virtualnetworks";
const VM: &str = "microsoft.compute/virtualmachines";

#[derive(Debug, Default)]
pub struct Insight {
    pub mix: Mix,
    /// Largest first.
    pub subscriptions: Vec<SubscriptionInsight>,
    /// Groups that hold something, largest first.
    pub groups: Vec<GroupInsight>,
    /// By address, so neighbouring ranges sit together.
    pub networks: Vec<NetworkInsight>,
    /// Pairs of [`Insight::networks`] whose ranges overlap, by index.
    pub overlaps: Vec<(usize, usize)>,
    /// What private endpoints lead to, by Azure type, busiest first.
    pub endpoint_targets: Vec<(String, usize)>,
    pub machines: Vec<MachineInsight>,
    pub applications: Vec<ServiceInsight>,
    pub databases: Vec<ServiceInsight>,
    /// Storage accounts by the replication part of their SKU, busiest first.
    pub storage_copies: Vec<(String, usize)>,
    /// Resources used from more than one resource group, busiest first.
    pub shared: Vec<SharedInsight>,
    /// Recorded connections by kind, busiest first.
    pub links: Vec<(EdgeKind, usize)>,
}

#[derive(Debug)]
pub struct SubscriptionInsight {
    pub id: String,
    pub name: String,
    pub mix: Mix,
    pub resources: usize,
    pub groups: usize,
    pub tagged: usize,
    /// High, medium, low, info.
    pub severities: [usize; 4],
    /// Azure's region names with counts, busiest first; `None` when the
    /// resource records no location.
    pub regions: Vec<(Option<String>, usize)>,
}

#[derive(Debug)]
pub struct GroupInsight {
    pub key: String,
    pub subscription_id: String,
    /// `None` for resources that sit in no group.
    pub name: Option<String>,
    pub mix: Mix,
    pub resources: usize,
    pub severities: [usize; 4],
    pub connections: usize,
    /// Distinct Azure types in it.
    pub types: usize,
    /// Whether it earns a picture of its own.
    pub drawn: bool,
}

#[derive(Debug)]
pub struct NetworkInsight {
    pub id: String,
    pub name: String,
    pub prefixes: Vec<String>,
    pub subnets: usize,
    pub peerings: usize,
    /// Where each IPv4 subnet starts within the network's IPv4 space and how
    /// much of it that takes, both from 0 to 1.
    pub taken: Vec<(f64, f64)>,
}

impl NetworkInsight {
    /// Share of the IPv4 space given to subnets, or `None` without any.
    pub fn allocated(&self) -> Option<f64> {
        (!self.taken.is_empty()).then(|| self.taken.iter().map(|(_, n)| n).sum::<f64>().min(1.0))
    }
}

#[derive(Debug)]
pub struct MachineInsight {
    pub id: String,
    pub name: String,
    pub group: Option<String>,
    pub size: Option<String>,
    pub system: Option<String>,
    pub state: Option<String>,
    /// Whether the backup check saw a backup, or `None` when it did not run.
    pub backed_up: Option<bool>,
    pub findings: usize,
}

/// An application or a database server, as its own settings describe it.
#[derive(Debug)]
pub struct ServiceInsight {
    pub id: String,
    pub name: String,
    pub azure_type: String,
    /// In the reader's words, such as `Function app (Linux)`.
    pub kind: String,
    /// The version it runs or the plan it is on, whichever is recorded.
    pub plan: Option<String>,
    /// How many databases a SQL server holds, leaving out the system one.
    pub databases: Option<usize>,
    pub state: Option<String>,
    /// Whether it accepts public networks, or `None` when it does not say.
    pub public: Option<bool>,
    pub group: Option<String>,
}

#[derive(Debug)]
pub struct SharedInsight {
    pub id: String,
    pub consumers: usize,
    pub groups: usize,
}

const APPLICATIONS: [&str; 6] = [
    "microsoft.containerservice/managedclusters",
    "microsoft.app/containerapps",
    "microsoft.web/sites",
    "microsoft.web/staticsites",
    "microsoft.logic/workflows",
    "microsoft.datafactory/factories",
];

/// Servers and accounts rather than the databases in them: network access is
/// set there.
const DATABASES: [&str; 8] = [
    "microsoft.sql/servers",
    "microsoft.sql/managedinstances",
    "microsoft.dbforpostgresql/flexibleservers",
    "microsoft.dbformysql/flexibleservers",
    "microsoft.documentdb/databaseaccounts",
    "microsoft.cache/redis",
    "microsoft.synapse/workspaces",
    "microsoft.kusto/clusters",
];

/// The check whose findings say which machines have no backup.
const BACKUP_CHECK: &str = "vms_without_azure_backup";

impl Insight {
    pub fn build(analysis: &ReportAnalysis) -> Self {
        let (networks, overlaps) = networks(analysis);
        Self {
            mix: mix(analysis.resources.values()),
            subscriptions: subscriptions(analysis),
            groups: groups(analysis),
            networks,
            overlaps,
            endpoint_targets: ranked(
                analysis
                    .relationships
                    .iter()
                    .filter(|r| r.kind == EdgeKind::PrivateEndpointFor)
                    .filter_map(|r| target_type(analysis, &r.target)),
            ),
            machines: machines(analysis),
            applications: services(analysis, &APPLICATIONS),
            databases: services(analysis, &DATABASES),
            storage_copies: ranked(
                analysis
                    .resources
                    .values()
                    .filter(|r| r.azure_type == "microsoft.storage/storageaccounts")
                    .filter_map(|r| r.sku.as_ref()?.get("name")?.as_str())
                    .filter_map(|sku| Some(sku.rsplit_once('_')?.1.to_uppercase())),
            ),
            shared: shared(analysis),
            links: ranked(analysis.relationships.iter().map(|r| r.kind)),
        }
    }

    /// How many other networks each network's ranges overlap.
    pub fn overlaps_of(&self, network: usize) -> usize {
        self.overlaps
            .iter()
            .filter(|(a, b)| *a == network || *b == network)
            .count()
    }
}

/// Count and order: most first, then by the value itself.
pub(super) fn ranked<T: Ord + Clone>(values: impl Iterator<Item = T>) -> Vec<(T, usize)> {
    let mut counts: BTreeMap<T, usize> = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    // Stable, so ties keep the map's order.
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    counts
}

fn mix<'a>(resources: impl Iterator<Item = &'a Resource>) -> Mix {
    let mut mix = Mix::default();
    for resource in resources {
        mix[Family::of(&resource.azure_type).index()] += 1;
    }
    mix
}

/// The target's Azure type. A private endpoint can point at a resource outside
/// the snapshot, whose type its ARM id still spells out.
fn target_type(analysis: &ReportAnalysis, id: &str) -> Option<String> {
    if let Some(resource) = analysis.resources.get(id) {
        return Some(resource.azure_type.clone());
    }
    let (_, tail) = id.rsplit_once("/providers/")?;
    let mut parts = tail.split('/');
    Some(format!("{}/{}", parts.next()?, parts.next()?))
}

fn subscriptions(analysis: &ReportAnalysis) -> Vec<SubscriptionInsight> {
    let mut all: Vec<_> = analysis
        .subscriptions
        .iter()
        .map(|(id, name)| {
            let resources: Vec<&Resource> = analysis
                .resources
                .values()
                .filter(|r| &r.subscription_id == id)
                .collect();
            let groups: Vec<_> = analysis
                .groups
                .iter()
                .filter(|g| &g.subscription_id == id && !g.resource_ids.is_empty())
                .collect();
            let mut severities = [0; 4];
            for group in &groups {
                for (sum, count) in severities.iter_mut().zip(group.severities) {
                    *sum += count;
                }
            }
            SubscriptionInsight {
                id: id.clone(),
                name: name.clone(),
                mix: mix(resources.iter().copied()),
                resources: resources.len(),
                groups: groups.len(),
                tagged: resources
                    .iter()
                    .filter(|r| tag_keys(r).next().is_some())
                    .count(),
                severities,
                regions: ranked(resources.iter().map(|r| r.location.clone())),
            }
        })
        .collect();
    all.sort_by(|a, b| {
        (b.resources.cmp(&a.resources))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    all
}

fn groups(analysis: &ReportAnalysis) -> Vec<GroupInsight> {
    let mut all: Vec<_> = analysis
        .groups
        .iter()
        .filter(|g| !g.resource_ids.is_empty())
        .map(|g| GroupInsight {
            key: g.key.clone(),
            subscription_id: g.subscription_id.clone(),
            name: g.name.clone(),
            mix: mix(analysis.group_resources(g)),
            resources: g.resource_ids.len(),
            severities: g.severities,
            connections: g.cross_group_connections,
            types: analysis
                .group_resources(g)
                .map(|r| r.azure_type.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            drawn: false,
        })
        .collect();
    all.sort_by(|a, b| {
        (b.resources.cmp(&a.resources))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.key.cmp(&b.key))
    });
    choose_drawn(&mut all);
    all
}

/// Mark the groups to picture: in each subscription the two largest, and the
/// best connected when it is a third. A handful of resources needs no picture;
/// the group table already says as much.
fn choose_drawn(groups: &mut [GroupInsight]) {
    const LARGEST: usize = 2;
    const WORTH_DRAWING: usize = 5;
    let subscriptions: BTreeSet<String> =
        groups.iter().map(|g| g.subscription_id.clone()).collect();
    for subscription in subscriptions {
        let mut candidates: Vec<&mut GroupInsight> = groups
            .iter_mut()
            .filter(|g| g.subscription_id == subscription && g.resources >= WORTH_DRAWING)
            .collect();
        for group in candidates.iter_mut().take(LARGEST) {
            group.drawn = true;
        }
        // Largest first already, so the first of equals is the larger.
        let best = candidates.iter().map(|g| g.connections).max().unwrap_or(0);
        if let Some(group) = candidates
            .iter_mut()
            .find(|g| best > 0 && g.connections == best)
        {
            group.drawn = true;
        }
    }
}

fn networks(analysis: &ReportAnalysis) -> (Vec<NetworkInsight>, Vec<(usize, usize)>) {
    let mut found: Vec<(Vec<AddressRange>, NetworkInsight)> = analysis
        .resources
        .values()
        .filter(|r| r.azure_type == VNET)
        .map(|vnet| {
            let prefixes = vnet_address_prefixes(vnet);
            let ranges: Vec<_> = prefixes
                .iter()
                .filter_map(|p| AddressRange::parse(p))
                .collect();
            let subnets = vnet_subnets(vnet);
            let space: Vec<_> = ranges.iter().filter(|r| r.is_v4()).collect();
            let total: f64 = space.iter().map(|r| r.size()).sum();
            let mut taken = Vec::new();
            let mut before = 0.0;
            for range in &space {
                for subnet in subnets
                    .iter()
                    .flat_map(|s| &s.address_prefixes)
                    .filter_map(|p| AddressRange::parse(p))
                {
                    if let Some((start, share)) = range.share(&subnet) {
                        taken.push((
                            (before + start * range.size()) / total,
                            share * range.size() / total,
                        ));
                    }
                }
                before += range.size();
            }
            taken.sort_by(|a, b| a.0.total_cmp(&b.0));
            let peerings = analysis
                .relationships
                .iter()
                .filter(|r| r.kind == EdgeKind::PeeredWith)
                .filter(|r| r.source == vnet.id || r.target == vnet.id)
                .count();
            (
                ranges,
                NetworkInsight {
                    id: vnet.id.clone(),
                    name: vnet.name.clone(),
                    prefixes,
                    subnets: subnets.len(),
                    peerings,
                    taken,
                },
            )
        })
        .collect();
    found.sort_by(|(a, na), (b, nb)| {
        (a.first().cmp(&b.first()))
            .then_with(|| na.name.cmp(&nb.name))
            .then_with(|| na.id.cmp(&nb.id))
    });
    let mut overlaps = Vec::new();
    for (first, (a, _)) in found.iter().enumerate() {
        for (second, (b, _)) in found.iter().enumerate().skip(first + 1) {
            if a.iter().any(|x| b.iter().any(|y| x.overlaps(y))) {
                overlaps.push((first, second));
            }
        }
    }
    (found.into_iter().map(|(_, n)| n).collect(), overlaps)
}

fn machines(analysis: &ReportAnalysis) -> Vec<MachineInsight> {
    let backup_ran = analysis
        .query_runs
        .iter()
        .any(|run| run.query_name == BACKUP_CHECK && run.error.is_none());
    let without_backup = analysis
        .issues
        .iter()
        .find(|issue| issue.query_name == BACKUP_CHECK)
        .map(|issue| &issue.resource_ids);
    let mut findings: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in analysis.issues.iter().flat_map(|i| &i.occurrences) {
        if let Some(id) = finding.resource_id.as_deref() {
            *findings.entry(id).or_default() += 1;
        }
    }
    let states: BTreeMap<String, &str> = analysis
        .recorded_queries
        .get("virtual_machines")
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some((
                row.get("id")?.as_str()?.to_lowercase(),
                row.get("powerState")?.as_str()?,
            ))
        })
        .collect();
    let mut machines: Vec<_> = analysis
        .resources
        .values()
        .filter(|r| r.azure_type == VM)
        .map(|vm| {
            let read = |pointer: &str| {
                vm.properties
                    .as_ref()
                    .and_then(|p| p.pointer(pointer))
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            };
            MachineInsight {
                id: vm.id.clone(),
                name: vm.name.clone(),
                group: vm.resource_group.clone(),
                size: read("/hardwareProfile/vmSize"),
                system: read("/storageProfile/osDisk/osType"),
                state: states
                    .get(vm.id.as_str())
                    .filter(|state| !state.is_empty())
                    .map(|state| (*state).to_owned()),
                backed_up: match without_backup {
                    Some(ids) => Some(!ids.contains(&vm.id)),
                    None if backup_ran => Some(true),
                    None => None,
                },
                findings: findings.get(vm.id.as_str()).copied().unwrap_or(0),
            }
        })
        .collect();
    machines.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    machines
}

/// Resources of `types`, in that order and then by name.
fn services(analysis: &ReportAnalysis, types: &[&str]) -> Vec<ServiceInsight> {
    let mut found: Vec<(usize, ServiceInsight)> = analysis
        .resources
        .values()
        .filter_map(|r| {
            let rank = types.iter().position(|t| *t == r.azure_type)?;
            let read = |pointers: &[&str]| {
                pointers.iter().find_map(|pointer| {
                    r.properties
                        .as_ref()?
                        .pointer(pointer)?
                        .as_str()
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                })
            };
            let sku = || {
                let name = r.sku.as_ref()?.get("name")?.as_str()?;
                (!name.is_empty()).then(|| name.to_owned())
            };
            let version = match r.azure_type.as_str() {
                "microsoft.containerservice/managedclusters" => read(&["/kubernetesVersion"]),
                "microsoft.dbforpostgresql/flexibleservers"
                | "microsoft.dbformysql/flexibleservers" => read(&["/version"]),
                "microsoft.cache/redis" => read(&["/redisVersion"]),
                _ => None,
            };
            let databases = (r.azure_type == "microsoft.sql/servers").then(|| {
                let within = format!("{}/databases/", r.id);
                analysis
                    .resources
                    .keys()
                    .filter_map(|id| id.strip_prefix(&within))
                    .filter(|name| *name != "master")
                    .count()
            });
            let public = read(&["/publicNetworkAccess", "/network/publicNetworkAccess"]);
            Some((
                rank,
                ServiceInsight {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    azure_type: r.azure_type.clone(),
                    kind: match r.kind.as_deref().filter(|kind| !kind.is_empty()) {
                        Some(kind) if r.azure_type == "microsoft.web/sites" => {
                            azure_values::display_kind(&r.azure_type, kind).into_owned()
                        }
                        _ => azure_types::display_name(&r.azure_type).to_owned(),
                    },
                    plan: version.or_else(sku),
                    databases,
                    state: read(&["/state", "/powerState/code", "/runningStatus"]),
                    public: match public.map(|value| value.to_lowercase()).as_deref() {
                        Some("enabled") => Some(true),
                        Some("disabled") => Some(false),
                        _ => None,
                    },
                    group: r.resource_group.clone(),
                },
            ))
        })
        .collect();
    found.sort_by(|(ra, a), (rb, b)| {
        (ra.cmp(rb))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    found.into_iter().map(|(_, service)| service).collect()
}

fn shared(analysis: &ReportAnalysis) -> Vec<SharedInsight> {
    let mut targets: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
    for relation in &analysis.relationships {
        if matches!(relation.kind, EdgeKind::AttachedTo | EdgeKind::PeeredWith) {
            continue;
        }
        if let Some(group) = &relation.source_group {
            let target = targets.entry(&relation.target).or_default();
            target.0.insert(&relation.source);
            target.1.insert(group);
        }
    }
    let mut shared: Vec<_> = targets
        .into_iter()
        .filter(|(_, (_, groups))| groups.len() > 1)
        .map(|(id, (consumers, groups))| SharedInsight {
            id: id.to_owned(),
            consumers: consumers.len(),
            groups: groups.len(),
        })
        .collect();
    shared.sort_by(|a, b| b.consumers.cmp(&a.consumers).then_with(|| a.id.cmp(&b.id)));
    shared
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Edge, Finding, Severity, Subscription};
    use serde_json::{Value, json};

    fn resource(group: &str, azure_type: &str, name: &str, properties: Value) -> Resource {
        let id = format!("/subscriptions/s/resourcegroups/{group}/providers/{azure_type}/{name}");
        Resource {
            display_id: id.clone(),
            id,
            name: name.to_owned(),
            azure_type: azure_type.to_owned(),
            kind: None,
            location: Some("uksouth".to_owned()),
            resource_group: Some(group.to_owned()),
            subscription_id: "s".to_owned(),
            tags: None,
            sku: None,
            identity: None,
            properties: Some(properties),
        }
    }

    fn vnet(name: &str, prefix: &str, subnets: &[&str]) -> Resource {
        resource(
            "rg",
            VNET,
            name,
            json!({
                "addressSpace": { "addressPrefixes": [prefix] },
                "subnets": subnets.iter().enumerate().map(|(i, cidr)| json!({
                    "id": format!("/{name}/subnets/{i}"),
                    "properties": { "addressPrefix": cidr }
                })).collect::<Vec<_>>(),
            }),
        )
    }

    fn analysis(resources: &[Resource], findings: &[Finding], edges: &[Edge]) -> ReportAnalysis {
        let subscription = Subscription {
            subscription_id: "s".to_owned(),
            display_name: "Production".to_owned(),
            state: None,
            tags: None,
        };
        ReportAnalysis::build(resources, &[subscription], &[], findings, edges, Vec::new())
    }

    #[test]
    fn unit_networks_report_shared_ranges_and_the_share_in_subnets() {
        let resources = [
            vnet("b", "10.0.0.0/16", &["10.0.0.0/17"]),
            vnet("a", "10.0.0.0/22", &["10.0.0.0/24", "10.0.1.0/24"]),
            vnet("c", "172.16.0.0/12", &[]),
        ];

        let insight = Insight::build(&analysis(&resources, &[], &[]));

        let names: Vec<_> = insight.networks.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"], "by address, narrow range first");
        assert_eq!(insight.overlaps, [(0, 1)]);
        assert_eq!(insight.overlaps_of(0), 1);
        assert_eq!(insight.overlaps_of(2), 0);
        assert_eq!(insight.networks[0].allocated(), Some(0.5));
        assert_eq!(insight.networks[0].taken[1], (0.25, 0.25));
        assert_eq!(insight.networks[2].allocated(), None);
    }

    #[test]
    fn unit_machine_backup_is_unknown_when_the_check_never_ran() {
        let resources = [resource("rg", VM, "vm-1", json!({}))];

        let insight = Insight::build(&analysis(&resources, &[], &[]));

        assert_eq!(insight.machines[0].backed_up, None);
        assert_eq!(insight.machines[0].size, None);
    }

    #[test]
    fn unit_machine_without_backup_is_the_one_the_check_names() {
        let resources = [
            resource("rg", VM, "vm-1", json!({})),
            resource("rg", VM, "vm-2", json!({})),
        ];
        let finding = Finding {
            query_name: BACKUP_CHECK.to_owned(),
            category: "resilience".to_owned(),
            severity: Severity::Low,
            resource_id: Some(resources[1].id.clone()),
            title: "vm-2 has no backup".to_owned(),
            detail: None,
        };

        let insight = Insight::build(&analysis(&resources, &[finding], &[]));

        let backed: Vec<_> = insight.machines.iter().map(|m| m.backed_up).collect();
        assert_eq!(backed, [Some(true), Some(false)]);
        assert_eq!(insight.machines[1].findings, 1);
    }

    #[test]
    fn unit_services_read_public_access_without_guessing() {
        let sql = "microsoft.sql/servers";
        let resources = [
            resource(
                "rg",
                sql,
                "b-open",
                json!({"publicNetworkAccess": "Enabled"}),
            ),
            resource("rg", sql, "a-silent", json!({"version": "12.0"})),
            resource(
                "rg",
                "microsoft.dbforpostgresql/flexibleservers",
                "pg",
                json!({"network": {"publicNetworkAccess": "Disabled"}}),
            ),
        ];

        let insight = Insight::build(&analysis(&resources, &[], &[]));

        let seen: Vec<_> = insight
            .databases
            .iter()
            .map(|d| (d.name.as_str(), d.public))
            .collect();
        assert_eq!(
            seen,
            [
                ("a-silent", None),
                ("b-open", Some(true)),
                ("pg", Some(false))
            ]
        );
        assert_eq!(insight.databases[0].databases, Some(0));
        assert_eq!(insight.databases[2].databases, None);
        assert!(insight.applications.is_empty());
    }

    #[test]
    fn unit_mixes_add_up_to_every_resource() {
        let resources = [
            resource("a", VM, "vm-1", json!({})),
            resource("a", "contoso.widgets/things", "w", json!({})),
            resource("b", "microsoft.storage/storageaccounts", "st", json!({})),
        ];

        let insight = Insight::build(&analysis(&resources, &[], &[]));

        assert_eq!(insight.mix.iter().sum::<usize>(), resources.len());
        assert_eq!(insight.groups[0].name.as_deref(), Some("a"));
        for part in insight
            .subscriptions
            .iter()
            .map(|s| (s.mix, s.resources))
            .chain(insight.groups.iter().map(|g| (g.mix, g.resources)))
        {
            assert_eq!(part.0.iter().sum::<usize>(), part.1);
        }
    }

    #[test]
    fn unit_drawn_groups_are_the_two_largest_and_the_best_connected() {
        let group = |name: &str, resources: usize, connections: usize| GroupInsight {
            key: name.to_owned(),
            subscription_id: "s".to_owned(),
            name: Some(name.to_owned()),
            mix: Mix::default(),
            resources,
            severities: [0; 4],
            connections,
            types: 1,
            drawn: false,
        };
        let mut groups = [
            group("a", 50, 0),
            group("b", 40, 1),
            group("c", 30, 1),
            group("d", 20, 6),
            group("tiny", 2, 9),
        ];

        choose_drawn(&mut groups);

        let drawn: Vec<_> = groups.iter().filter(|g| g.drawn).map(|g| &g.key).collect();
        assert_eq!(drawn, ["a", "b", "d"]);
    }

    #[test]
    fn unit_shared_lists_only_targets_used_from_several_groups() {
        let law = "microsoft.operationalinsights/workspaces";
        let resources = [
            resource("a", VM, "vm-1", json!({})),
            resource("b", VM, "vm-2", json!({})),
            resource("c", law, "shared", json!({})),
            resource("c", law, "private", json!({})),
        ];
        let logs = |from: usize, to: usize| Edge {
            source_id: resources[from].id.clone(),
            target_id: resources[to].id.clone(),
            kind: EdgeKind::LogsTo,
            properties: None,
        };
        let edges = [logs(0, 2), logs(1, 2), logs(0, 3)];

        let insight = Insight::build(&analysis(&resources, &[], &edges));

        assert_eq!(insight.shared.len(), 1);
        assert_eq!(insight.shared[0].id, resources[2].id);
        assert_eq!(
            (insight.shared[0].consumers, insight.shared[0].groups),
            (2, 2)
        );
        assert_eq!(insight.links, [(EdgeKind::LogsTo, 3)]);
    }
}
