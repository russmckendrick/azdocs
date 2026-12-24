//! Offline Infrastructure-as-Code (IaC) export from stored SQLite snapshots.
//!
//! Reads only from SQLite (`Store`), never the network. Produces deterministic,
//! well-commented starter templates for Bicep, Terraform, and Azure CLI.

pub mod azcli;
pub mod bicep;
pub mod terraform;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::error::IacError;
use crate::model::{Edge, EdgeKind, Resource, ResourceGroup, Subscription, normalize_arm_id};
use crate::report::ReportScope;
use crate::store::Store;

/// Default Azure location used only when a resource group has no recorded
/// location and none of its resources carry one either.
const FALLBACK_LOCATION: &str = "uksouth";

/// Read-only / computed ARM property keys stripped recursively from exported
/// resource `properties` so starter IaC does not fail validation on immutable
/// server-generated fields. Matched case-insensitively.
const STRIPPED_PROPERTY_KEYS: &[&str] = &[
    "provisioningstate",
    "resourceguid",
    "etag",
    "uniqueid",
    "timecreated",
    "createdat",
    "lastmodifiedat",
    "createdby",
    "createdbytype",
    "lastmodifiedby",
    "lastmodifiedbytype",
    "principalid",
    "tenantid",
    "primaryendpoints",
    "secondaryendpoints",
    "privateendpointconnections",
    "numberofsites",
    "numberofvirtualnetworklinks",
    "numberofrecordsets",
    "virtualnetworklinkstate",
    "peeringstate",
    "connectionstatus",
    "diskstate",
    "clientid",
    "defaulthostname",
    "hostnames",
    "enabledhostnames",
    "outboundipaddresses",
    "possibleoutboundipaddresses",
    "operationalstate",
    "runningstatus",
    "fullyqualifieddomainname",
    "fqdn",
    "privatefqdn",
    "azureportalfqdn",
    "currentkubernetesversion",
    "powerstate",
    "macaddress",
    "tapconfigurations",
    "hostedworkloads",
    "primarylocation",
    "secondarylocation",
    "statusofprimary",
    "statusofsecondary",
    "creationtime",
    "keycreationtime",
    "lastgeofailovertime",
    "vaulturi",
    "hsmpoolresourceid",
    "customerid",
    "ipaddress",
];

/// Reserved keywords in Bicep and/or Terraform HCL that must not be used as
/// bare symbolic resource identifiers.
const RESERVED_IDENTS: &[&str] = &[
    "resource",
    "module",
    "param",
    "var",
    "output",
    "targetscope",
    "type",
    "func",
    "import",
    "provider",
    "data",
    "locals",
    "variable",
    "terraform",
    "true",
    "false",
    "null",
    "for",
    "in",
    "if",
    "else",
    "existing",
    "metadata",
    "using",
];

/// Everything an IaC emitter needs, built once from SQLite and deterministically
/// ordered.
#[derive(Debug, Clone)]
pub struct IacContext {
    pub snapshot_id: String,
    pub created_at: String,
    pub tenant_id: String,
    pub subscriptions: Vec<IacSubscription>,
    pub total_resources: usize,
}

#[derive(Debug, Clone)]
pub struct IacSubscription {
    pub subscription_id: String,
    pub display_name: String,
    pub ident: String,
    pub resource_groups: Vec<IacResourceGroup>,
}

#[derive(Debug, Clone)]
pub struct IacResourceGroup {
    pub name: String,
    pub location: String,
    pub location_inferred: bool,
    pub tags: BTreeMap<String, String>,
    pub subscription_id: String,
    pub display_id: String,
    /// Unique sanitized identifier across the entire export (safe for both
    /// Bicep top-level `main.bicep` and Terraform global resource addresses).
    pub ident: String,
    /// Deterministic filename stem (e.g. `rg_network`, disambiguated when a
    /// group name repeats across subscriptions).
    pub file_slug: String,
    pub resources: Vec<IacResource>,
}

#[derive(Debug, Clone)]
pub struct IacResource {
    pub resource: Resource,
    /// Unique sanitized identifier within its resource group (Bicep) and
    /// globally unique across the export (Terraform).
    pub ident: String,
    /// Intra-group dependency identifiers (already sanitized, sorted).
    pub depends_on: Vec<String>,
    /// Recursively cleaned `properties` JSON object (or `Value::Null` when
    /// absent or empty after stripping).
    pub cleaned_properties: Value,
    /// Sorted string tag map extracted from `resource.tags`.
    pub tags: BTreeMap<String, String>,
}

/// One generated IaC file in memory, keyed by its POSIX-style relative path
/// (e.g. `bicep/main.bicep` or `terraform/rg_app.tf`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    pub path: String,
    pub content: String,
}

/// Complete in-memory output of an IaC emitter, shared by both the CLI/export
/// disk writer and the inline GPUI code workspace.
#[derive(Debug, Clone, Default)]
pub struct GeneratedBundle {
    pub files: Vec<GeneratedFile>,
    pub total_resources: usize,
    pub native_resources: usize,
    pub fallback_resources: usize,
    pub notes: Vec<String>,
}

/// Write a rendered `GeneratedBundle` to `out_root` and return its export summary.
pub fn write_bundle(
    bundle: &GeneratedBundle,
    out_root: &Path,
) -> Result<IacExportSummary, IacError> {
    let mut written_files = Vec::with_capacity(bundle.files.len());
    for file in &bundle.files {
        let path = out_root.join(&file.path);
        write_file(&path, &file.content)?;
        written_files.push(path);
    }
    Ok(IacExportSummary {
        written_files,
        total_resources: bundle.total_resources,
        native_resources: bundle.native_resources,
        fallback_resources: bundle.fallback_resources,
        notes: bundle.notes.clone(),
    })
}

/// Result returned by every IaC emitter.
#[derive(Debug, Clone, Default)]
pub struct IacExportSummary {
    pub written_files: Vec<PathBuf>,
    pub total_resources: usize,
    pub native_resources: usize,
    pub fallback_resources: usize,
    pub notes: Vec<String>,
}

impl IacContext {
    /// Build an `IacContext` from a stored snapshot, applying `scope`
    /// (`--subscription` / `--resource-group`). Reads only from SQLite.
    pub fn build(store: &Store, snapshot_id: &str, scope: &ReportScope) -> Result<Self, IacError> {
        let snapshot = store.get_snapshot(snapshot_id)?;
        let subscriptions = store.subscriptions(snapshot_id)?;
        let resource_groups = store.resource_groups(snapshot_id)?;
        let resources = store.resources(snapshot_id)?;
        let edges = store.edges(snapshot_id)?;
        Ok(Self::from_parts(
            snapshot.id,
            snapshot.created_at.to_rfc3339(),
            snapshot.tenant_id,
            subscriptions,
            resource_groups,
            resources,
            edges,
            scope,
        ))
    }

    /// Build an `IacContext` from in-memory snapshot parts (used by both SQLite
    /// exports and the interactive GPUI IaC workspace).
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        snapshot_id: String,
        created_at: String,
        tenant_id: String,
        mut subscriptions: Vec<Subscription>,
        mut resource_groups: Vec<ResourceGroup>,
        mut resources: Vec<Resource>,
        edges: Vec<Edge>,
        scope: &ReportScope,
    ) -> Self {
        // Filter by subscription / resource group scope.
        subscriptions.retain(|sub| {
            scope
                .subscription
                .as_ref()
                .is_none_or(|wanted| wanted.eq_ignore_ascii_case(&sub.subscription_id))
        });
        resource_groups.retain(|rg| {
            scope
                .subscription
                .as_ref()
                .is_none_or(|wanted| wanted.eq_ignore_ascii_case(&rg.subscription_id))
                && scope
                    .resource_group
                    .as_ref()
                    .is_none_or(|wanted| wanted.eq_ignore_ascii_case(&rg.name))
        });
        resources.retain(|res| {
            scope
                .subscription
                .as_ref()
                .is_none_or(|wanted| wanted.eq_ignore_ascii_case(&res.subscription_id))
                && scope.resource_group.as_ref().is_none_or(|wanted| {
                    res.resource_group
                        .as_deref()
                        .is_some_and(|g| wanted.eq_ignore_ascii_case(g))
                })
        });

        // Index subscriptions by lowercased id; synthesize any subscription
        // referenced by kept groups or resources.
        let mut sub_map: BTreeMap<String, Subscription> = BTreeMap::new();
        for sub in subscriptions {
            sub_map.insert(sub.subscription_id.to_ascii_lowercase(), sub);
        }
        for rg in &resource_groups {
            let key = rg.subscription_id.to_ascii_lowercase();
            sub_map.entry(key).or_insert_with(|| Subscription {
                subscription_id: rg.subscription_id.clone(),
                display_name: rg.subscription_id.clone(),
                state: None,
                tags: None,
            });
        }
        for res in &resources {
            let key = res.subscription_id.to_ascii_lowercase();
            sub_map.entry(key).or_insert_with(|| Subscription {
                subscription_id: res.subscription_id.clone(),
                display_name: res.subscription_id.clone(),
                state: None,
                tags: None,
            });
        }

        // Index resource groups by (sub_lower, rg_lower).
        let mut rg_map: BTreeMap<(String, String), ResourceGroup> = BTreeMap::new();
        for rg in resource_groups {
            let key = (
                rg.subscription_id.to_ascii_lowercase(),
                rg.name.to_ascii_lowercase(),
            );
            rg_map.insert(key, rg);
        }

        // Group resources by (sub_lower, rg_lower).
        let mut grouped_resources: BTreeMap<(String, String), Vec<Resource>> = BTreeMap::new();
        for res in resources {
            let sub_key = res.subscription_id.to_ascii_lowercase();
            let rg_name = res
                .resource_group
                .as_deref()
                .filter(|g| !g.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| "subscription-scope".to_owned());
            let rg_key = rg_name.to_ascii_lowercase();
            rg_map
                .entry((sub_key.clone(), rg_key.clone()))
                .or_insert_with(|| ResourceGroup {
                    id: format!(
                        "/subscriptions/{}/resourcegroups/{}",
                        res.subscription_id, rg_name
                    )
                    .to_ascii_lowercase(),
                    name: rg_name.clone(),
                    subscription_id: res.subscription_id.clone(),
                    location: res.location.clone(),
                    tags: None,
                });
            grouped_resources
                .entry((sub_key, rg_key))
                .or_default()
                .push(res);
        }

        // Count how many subscriptions contain each lowercased RG name so we
        // only prefix file slugs when a group name collides across subs.
        let mut rg_name_counts: BTreeMap<String, usize> = BTreeMap::new();
        for (_, rg_key) in rg_map.keys() {
            *rg_name_counts.entry(rg_key.clone()).or_default() += 1;
        }

        let mut sorted_subs: Vec<Subscription> = sub_map.into_values().collect();
        sorted_subs.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
                .then_with(|| a.subscription_id.cmp(&b.subscription_id))
        });

        let mut sub_idents = UniqueIdentifiers::default();
        let mut rg_idents = UniqueIdentifiers::default();
        let mut file_slugs = UniqueIdentifiers::default();
        let mut global_res_idents = UniqueIdentifiers::default();

        let mut iac_subs = Vec::with_capacity(sorted_subs.len());
        let mut total_resources = 0usize;

        for sub in sorted_subs {
            let sub_key = sub.subscription_id.to_ascii_lowercase();
            let sub_ident = sub_idents.allocate(&sub.display_name);

            let mut sub_rgs: Vec<ResourceGroup> = rg_map
                .iter()
                .filter(|((sk, _), _)| sk == &sub_key)
                .map(|(_, rg)| rg.clone())
                .collect();
            sub_rgs.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            });

            let mut iac_rgs = Vec::with_capacity(sub_rgs.len());
            for rg in sub_rgs {
                let rg_key = rg.name.to_ascii_lowercase();
                let raw_resources = grouped_resources
                    .remove(&(sub_key.clone(), rg_key.clone()))
                    .unwrap_or_default();

                let (ordered_resources, dep_map) = topological_sort_group(raw_resources, &edges);

                let (location, location_inferred) =
                    match rg.location.as_deref().filter(|loc| !loc.is_empty()) {
                        Some(loc) => (loc.to_owned(), false),
                        None => {
                            let inferred = ordered_resources
                                .iter()
                                .find_map(|r| r.location.as_deref().filter(|l| !l.is_empty()))
                                .unwrap_or(FALLBACK_LOCATION)
                                .to_owned();
                            (inferred, true)
                        }
                    };

                let sanitized_rg = sanitize_ident(&rg.name);
                let rg_ident = if sanitized_rg.starts_with("rg_") {
                    rg_idents.allocate(&sanitized_rg)
                } else {
                    rg_idents.allocate(&format!("rg_{sanitized_rg}"))
                };
                let raw_slug = if rg_name_counts.get(&rg_key).copied().unwrap_or(0) > 1 {
                    format!("{}_{}", sub_ident, rg.name)
                } else {
                    rg.name.clone()
                };
                let file_slug = file_slugs.allocate(&raw_slug);

                // First allocate identifiers for all resources in this group so
                // `depends_on` can resolve ARM IDs to sanitized identifiers.
                let mut id_to_ident: BTreeMap<String, String> = BTreeMap::new();
                let mut allocated_idents: Vec<String> = Vec::with_capacity(ordered_resources.len());
                for res in &ordered_resources {
                    let ident = global_res_idents.allocate(&res.name);
                    id_to_ident.insert(res.id.clone(), ident.clone());
                    allocated_idents.push(ident);
                }

                let mut iac_resources = Vec::with_capacity(ordered_resources.len());
                for (res, ident) in ordered_resources.into_iter().zip(allocated_idents) {
                    let mut depends_on: Vec<String> = dep_map
                        .get(&res.id)
                        .into_iter()
                        .flatten()
                        .filter_map(|dep_id| id_to_ident.get(dep_id).cloned())
                        .collect();
                    depends_on.sort();
                    depends_on.dedup();

                    let cleaned_properties = res
                        .properties
                        .as_ref()
                        .map(clean_properties)
                        .unwrap_or(Value::Null);
                    let tags = extract_tags(res.tags.as_ref());

                    iac_resources.push(IacResource {
                        resource: res,
                        ident,
                        depends_on,
                        cleaned_properties,
                        tags,
                    });
                }

                total_resources += iac_resources.len();
                let display_id = format!(
                    "/subscriptions/{}/resourceGroups/{}",
                    rg.subscription_id, rg.name
                );

                iac_rgs.push(IacResourceGroup {
                    name: rg.name,
                    location,
                    location_inferred,
                    tags: extract_tags(rg.tags.as_ref()),
                    subscription_id: rg.subscription_id,
                    display_id,
                    ident: rg_ident,
                    file_slug,
                    resources: iac_resources,
                });
            }

            if !iac_rgs.is_empty() {
                iac_subs.push(IacSubscription {
                    subscription_id: sub.subscription_id,
                    display_name: sub.display_name,
                    ident: sub_ident,
                    resource_groups: iac_rgs,
                });
            }
        }

        Self {
            snapshot_id,
            created_at,
            tenant_id,
            subscriptions: iac_subs,
            total_resources,
        }
    }

    /// Iterate over every resource group across all subscriptions in
    /// deterministic order.
    pub fn all_resource_groups(&self) -> impl Iterator<Item = &IacResourceGroup> {
        self.subscriptions
            .iter()
            .flat_map(|sub| sub.resource_groups.iter())
    }
}

/// Recursively strip read-only / computed ARM metadata keys from a JSON value.
/// Returns `Value::Null` when the cleaned root object is empty.
pub fn clean_properties(value: &Value) -> Value {
    clean_value(value, true).unwrap_or(Value::Null)
}

/// Clean a resource `identity` block, stripping computed `principalId` and
/// `tenantId` fields while preserving `type` and `userAssignedIdentities` keys.
pub fn clean_identity(value: &Value) -> Option<Value> {
    let Value::Object(map) = value else {
        return None;
    };
    let mut out = Map::new();
    for (k, v) in map {
        let lower = k.to_ascii_lowercase();
        if lower == "principalid" || lower == "tenantid" {
            continue;
        }
        if lower == "userassignedidentities"
            && let Value::Object(identities) = v
        {
            let mut cleaned_ids = Map::new();
            for id_key in identities.keys() {
                cleaned_ids.insert(id_key.clone(), Value::Object(Map::new()));
            }
            if !cleaned_ids.is_empty() {
                out.insert(k.clone(), Value::Object(cleaned_ids));
            }
            continue;
        }
        if !v.is_null() {
            out.insert(k.clone(), v.clone());
        }
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

fn clean_value(value: &Value, is_root: bool) -> Option<Value> {
    match value {
        Value::Null => None,
        Value::Bool(_) | Value::Number(_) | Value::String(_) => Some(value.clone()),
        Value::Array(items) => {
            let cleaned: Vec<Value> = items
                .iter()
                .filter_map(|item| clean_value(item, false))
                .collect();
            if cleaned.is_empty() && !is_root {
                None
            } else {
                Some(Value::Array(cleaned))
            }
        }
        Value::Object(map) => {
            let mut out = Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for key in keys {
                let lower = key.to_ascii_lowercase();
                if STRIPPED_PROPERTY_KEYS.contains(&lower.as_str()) {
                    continue;
                }
                if let Some(val) = map.get(key)
                    && let Some(cleaned) = clean_value(val, false)
                {
                    out.insert(key.clone(), cleaned);
                }
            }
            if out.is_empty() {
                None
            } else {
                Some(Value::Object(out))
            }
        }
    }
}

/// Extract sorted `String -> String` tags from a JSON object.
pub fn extract_tags(tags: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(map)) = tags {
        for (k, v) in map {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Null => continue,
                other => other.to_string(),
            };
            out.insert(k.clone(), text);
        }
    }
    out
}

/// Sanitize an arbitrary Azure name into a valid, deterministic identifier for
/// Bicep, Terraform, and Bash.
pub fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    let mut ident = if trimmed.is_empty() {
        "r_unnamed".to_owned()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("r_{trimmed}")
    } else {
        trimmed.to_owned()
    };
    if RESERVED_IDENTS.contains(&ident.as_str()) {
        ident.push_str("_res");
    }
    ident
}

/// Allocates deterministic, collision-free sanitized identifiers using numeric
/// suffixes (`_2`, `_3`, …) when needed.
#[derive(Debug, Default)]
pub struct UniqueIdentifiers {
    used: BTreeSet<String>,
}

impl UniqueIdentifiers {
    pub fn allocate(&mut self, raw: &str) -> String {
        let base = sanitize_ident(raw);
        if self.used.insert(base.clone()) {
            return base;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base}_{suffix}");
            if self.used.insert(candidate.clone()) {
                return candidate;
            }
            suffix += 1;
        }
    }
}

/// Creation tier used as a deterministic tie-breaker in topological ordering so
/// foundational infrastructure precedes dependent workloads even when no edge
/// was recorded.
fn creation_tier(azure_type: &str) -> u8 {
    match azure_type {
        "microsoft.managedidentity/userassignedidentities"
        | "microsoft.operationalinsights/workspaces"
        | "microsoft.keyvault/vaults"
        | "microsoft.network/privatednszones" => 0,
        "microsoft.network/networksecuritygroups"
        | "microsoft.network/routetables"
        | "microsoft.network/applicationsecuritygroups"
        | "microsoft.network/publicipaddresses"
        | "microsoft.network/virtualnetworks"
        | "microsoft.network/firewallpolicies"
        | "microsoft.network/applicationgatewaywebapplicationfirewallpolicies"
        | "microsoft.compute/availabilitysets"
        | "microsoft.compute/diskencryptionsets" => 1,
        "microsoft.network/virtualnetworks/subnets"
        | "microsoft.network/networkinterfaces"
        | "microsoft.network/natgateways"
        | "microsoft.network/localnetworkgateways"
        | "microsoft.network/virtualnetworkgateways"
        | "microsoft.network/privatednszones/virtualnetworklinks"
        | "microsoft.storage/storageaccounts"
        | "microsoft.web/serverfarms"
        | "microsoft.sql/servers"
        | "microsoft.containerregistry/registries"
        | "microsoft.app/managedenvironments"
        | "microsoft.compute/disks" => 2,
        "microsoft.compute/virtualmachines"
        | "microsoft.web/sites"
        | "microsoft.sql/servers/databases"
        | "microsoft.containerservice/managedclusters"
        | "microsoft.network/privateendpoints"
        | "microsoft.network/azurefirewalls"
        | "microsoft.network/applicationgateways"
        | "microsoft.app/containerapps"
        | "microsoft.dbforpostgresql/flexibleservers"
        | "microsoft.dbformysql/flexibleservers" => 3,
        _ => 4,
    }
}

/// Collapse a subnet ARM ID (`/…/virtualnetworks/<v>/subnets/<s>`) onto its
/// owning VNet ARM ID when the subnet itself is not a standalone resource in
/// `member_ids`.
fn resolve_endpoint(arm_id: &str, member_ids: &BTreeSet<String>) -> String {
    if member_ids.contains(arm_id) {
        return arm_id.to_owned();
    }
    if let Some((vnet_id, _)) = arm_id.split_once("/subnets/")
        && member_ids.contains(vnet_id)
    {
        return vnet_id.to_owned();
    }
    arm_id.to_owned()
}

/// Topologically order resources within one resource group using stored `Edge`
/// relationships and ARM parent-child containment.
///
/// Returns `(ordered_resources, dependency_map)` where `dependency_map[id]`
/// lists the intra-group resource IDs that `id` depends on. Ties are broken
/// deterministically by `(creation_tier, id)`, and any cycle is broken safely
/// in the same deterministic order.
pub fn topological_sort_group(
    resources: Vec<Resource>,
    edges: &[Edge],
) -> (Vec<Resource>, BTreeMap<String, Vec<String>>) {
    let mut by_id: BTreeMap<String, Resource> = BTreeMap::new();
    for res in resources {
        by_id.insert(res.id.clone(), res);
    }
    let member_ids: BTreeSet<String> = by_id.keys().cloned().collect();

    // `deps[a]` = set of resources `b` that must be created BEFORE `a`.
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for id in &member_ids {
        deps.insert(id.clone(), BTreeSet::new());
        dependents.insert(id.clone(), BTreeSet::new());
    }

    // 1. ARM parent-child containment: child depends on parent.
    let all_ids: Vec<String> = member_ids.iter().cloned().collect();
    for child in &all_ids {
        for parent in &all_ids {
            if child != parent
                && child.len() > parent.len()
                && child.starts_with(parent.as_str())
                && child.as_bytes().get(parent.len()) == Some(&b'/')
            {
                deps.entry(child.clone())
                    .or_default()
                    .insert(parent.clone());
                dependents
                    .entry(parent.clone())
                    .or_default()
                    .insert(child.clone());
            }
        }
    }

    // 2. Extracted relationship edges.
    for edge in edges {
        if edge.kind == EdgeKind::PeeredWith {
            // Peerings are bidirectional and configured after both VNets exist.
            continue;
        }
        let src = resolve_endpoint(&normalize_arm_id(&edge.source_id), &member_ids);
        let tgt = resolve_endpoint(&normalize_arm_id(&edge.target_id), &member_ids);
        if src == tgt || !member_ids.contains(&src) || !member_ids.contains(&tgt) {
            continue;
        }
        let src_type = by_id
            .get(&src)
            .map(|r| r.azure_type.as_str())
            .unwrap_or_default();
        let tgt_type = by_id
            .get(&tgt)
            .map(|r| r.azure_type.as_str())
            .unwrap_or_default();

        // Determine provisioning direction: `(dependent, dependency)`.
        let (dependent, dependency) = match edge.kind {
            EdgeKind::AttachedTo
                if (src_type == "microsoft.network/publicipaddresses"
                    && tgt_type == "microsoft.network/networkinterfaces")
                    || (src_type == "microsoft.network/networkinterfaces"
                        && tgt_type == "microsoft.compute/virtualmachines")
                    || (src_type == "microsoft.compute/disks"
                        && tgt_type == "microsoft.compute/virtualmachines") =>
            {
                (tgt, src)
            }
            _ => (src, tgt),
        };

        deps.entry(dependent.clone())
            .or_default()
            .insert(dependency.clone());
        dependents.entry(dependency).or_default().insert(dependent);
    }

    // 3. Kahn's algorithm with deterministic `(tier, id)` priority set.
    let mut in_degree: BTreeMap<String, usize> = deps
        .iter()
        .map(|(id, set)| (id.clone(), set.len()))
        .collect();
    let mut ready: BTreeSet<(u8, String)> = BTreeSet::new();
    for (id, &deg) in &in_degree {
        if deg == 0 {
            let tier = by_id
                .get(id)
                .map(|r| creation_tier(&r.azure_type))
                .unwrap_or(4);
            ready.insert((tier, id.clone()));
        }
    }

    let mut order: Vec<String> = Vec::with_capacity(by_id.len());
    let mut emitted: BTreeSet<String> = BTreeSet::new();

    while emitted.len() < by_id.len() {
        let next = if let Some(item) = ready.pop_first() {
            item.1
        } else {
            // Safe cycle breaking: pick the lowest `(tier, id)` among remaining.
            let remaining = by_id
                .iter()
                .filter(|(id, _)| !emitted.contains(*id))
                .map(|(id, r)| (creation_tier(&r.azure_type), id.clone()))
                .min();
            match remaining {
                Some((_, id)) => id,
                None => break,
            }
        };

        if !emitted.insert(next.clone()) {
            continue;
        }
        order.push(next.clone());

        if let Some(children) = dependents.get(&next) {
            for child in children {
                if emitted.contains(child) {
                    continue;
                }
                if let Some(deg) = in_degree.get_mut(child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        let tier = by_id
                            .get(child)
                            .map(|r| creation_tier(&r.azure_type))
                            .unwrap_or(4);
                        ready.insert((tier, child.clone()));
                    }
                }
            }
        }
    }

    // Build dependency map (only keeping dependencies that appear earlier in
    // `order` so cyclic edges never produce circular `dependsOn` references).
    let position: BTreeMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(idx, id)| (id.as_str(), idx))
        .collect();
    let mut dep_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, set) in deps {
        let my_pos = position.get(id.as_str()).copied().unwrap_or(0);
        let earlier: Vec<String> = set
            .into_iter()
            .filter(|d| position.get(d.as_str()).copied().unwrap_or(usize::MAX) < my_pos)
            .collect();
        dep_map.insert(id, earlier);
    }

    let ordered_resources: Vec<Resource> = order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect();
    (ordered_resources, dep_map)
}

/// Curated ARM resource type casing and stable API version table.
///
/// Returns `(canonical_type, api_version, is_curated)`. For types not in the
/// curated map, preserves the provider/type casing from `display_id` where
/// possible and falls back to `"2023-01-01"` with `is_curated = false`.
pub fn curated_api_version(azure_type: &str, display_id: &str) -> (String, &'static str, bool) {
    let curated: Option<(&'static str, &'static str)> = match azure_type {
        "microsoft.resources/resourcegroups" => {
            Some(("Microsoft.Resources/resourceGroups", "2024-03-01"))
        }
        "microsoft.network/virtualnetworks" => {
            Some(("Microsoft.Network/virtualNetworks", "2024-01-01"))
        }
        "microsoft.network/virtualnetworks/subnets" => {
            Some(("Microsoft.Network/virtualNetworks/subnets", "2024-01-01"))
        }
        "microsoft.network/networksecuritygroups" => {
            Some(("Microsoft.Network/networkSecurityGroups", "2024-01-01"))
        }
        "microsoft.network/publicipaddresses" => {
            Some(("Microsoft.Network/publicIPAddresses", "2024-01-01"))
        }
        "microsoft.network/networkinterfaces" => {
            Some(("Microsoft.Network/networkInterfaces", "2024-01-01"))
        }
        "microsoft.network/privateendpoints" => {
            Some(("Microsoft.Network/privateEndpoints", "2024-01-01"))
        }
        "microsoft.network/privatednszones" => {
            Some(("Microsoft.Network/privateDnsZones", "2024-06-01"))
        }
        "microsoft.network/privatednszones/virtualnetworklinks" => Some((
            "Microsoft.Network/privateDnsZones/virtualNetworkLinks",
            "2024-06-01",
        )),
        "microsoft.network/routetables" => Some(("Microsoft.Network/routeTables", "2024-01-01")),
        "microsoft.network/natgateways" => Some(("Microsoft.Network/natGateways", "2024-01-01")),
        "microsoft.network/azurefirewalls" => {
            Some(("Microsoft.Network/azureFirewalls", "2024-01-01"))
        }
        "microsoft.network/firewallpolicies" => {
            Some(("Microsoft.Network/firewallPolicies", "2024-01-01"))
        }
        "microsoft.network/virtualnetworkgateways" => {
            Some(("Microsoft.Network/virtualNetworkGateways", "2024-01-01"))
        }
        "microsoft.network/localnetworkgateways" => {
            Some(("Microsoft.Network/localNetworkGateways", "2024-01-01"))
        }
        "microsoft.network/connections" => Some(("Microsoft.Network/connections", "2024-01-01")),
        "microsoft.network/applicationgateways" => {
            Some(("Microsoft.Network/applicationGateways", "2024-01-01"))
        }
        "microsoft.network/applicationgatewaywebapplicationfirewallpolicies" => Some((
            "Microsoft.Network/ApplicationGatewayWebApplicationFirewallPolicies",
            "2024-01-01",
        )),
        "microsoft.network/applicationsecuritygroups" => {
            Some(("Microsoft.Network/applicationSecurityGroups", "2024-01-01"))
        }
        "microsoft.network/loadbalancers" => {
            Some(("Microsoft.Network/loadBalancers", "2024-01-01"))
        }
        "microsoft.network/bastionhosts" => Some(("Microsoft.Network/bastionHosts", "2024-01-01")),
        "microsoft.compute/virtualmachines" => {
            Some(("Microsoft.Compute/virtualMachines", "2024-07-01"))
        }
        "microsoft.compute/disks" => Some(("Microsoft.Compute/disks", "2024-03-02")),
        "microsoft.compute/availabilitysets" => {
            Some(("Microsoft.Compute/availabilitySets", "2024-07-01"))
        }
        "microsoft.compute/diskencryptionsets" => {
            Some(("Microsoft.Compute/diskEncryptionSets", "2024-03-02"))
        }
        "microsoft.compute/virtualmachinescalesets" => {
            Some(("Microsoft.Compute/virtualMachineScaleSets", "2024-07-01"))
        }
        "microsoft.storage/storageaccounts" => {
            Some(("Microsoft.Storage/storageAccounts", "2023-05-01"))
        }
        "microsoft.keyvault/vaults" => Some(("Microsoft.KeyVault/vaults", "2023-07-01")),
        "microsoft.web/serverfarms" => Some(("Microsoft.Web/serverfarms", "2023-12-01")),
        "microsoft.web/sites" => Some(("Microsoft.Web/sites", "2023-12-01")),
        "microsoft.sql/servers" => Some(("Microsoft.Sql/servers", "2023-08-01-preview")),
        "microsoft.sql/servers/databases" => {
            Some(("Microsoft.Sql/servers/databases", "2023-08-01-preview"))
        }
        "microsoft.dbforpostgresql/flexibleservers" => {
            Some(("Microsoft.DBforPostgreSQL/flexibleServers", "2024-08-01"))
        }
        "microsoft.dbformysql/flexibleservers" => {
            Some(("Microsoft.DBforMySQL/flexibleServers", "2023-12-30"))
        }
        "microsoft.containerservice/managedclusters" => {
            Some(("Microsoft.ContainerService/managedClusters", "2024-05-01"))
        }
        "microsoft.containerregistry/registries" => {
            Some(("Microsoft.ContainerRegistry/registries", "2023-07-01"))
        }
        "microsoft.operationalinsights/workspaces" => {
            Some(("Microsoft.OperationalInsights/workspaces", "2023-09-01"))
        }
        "microsoft.insights/components" => Some(("Microsoft.Insights/components", "2020-02-02")),
        "microsoft.insights/datacollectionrules" => {
            Some(("Microsoft.Insights/dataCollectionRules", "2023-03-11"))
        }
        "microsoft.insights/metricalerts" => {
            Some(("Microsoft.Insights/metricAlerts", "2018-03-01"))
        }
        "microsoft.managedidentity/userassignedidentities" => Some((
            "Microsoft.ManagedIdentity/userAssignedIdentities",
            "2023-01-31",
        )),
        "microsoft.app/managedenvironments" => {
            Some(("Microsoft.App/managedEnvironments", "2024-03-01"))
        }
        "microsoft.app/containerapps" => Some(("Microsoft.App/containerApps", "2024-03-01")),
        "microsoft.recoveryservices/vaults" => {
            Some(("Microsoft.RecoveryServices/vaults", "2024-04-01"))
        }
        "microsoft.desktopvirtualization/hostpools" => {
            Some(("Microsoft.DesktopVirtualization/hostPools", "2024-04-03"))
        }
        "microsoft.cache/redis" => Some(("Microsoft.Cache/Redis", "2024-03-01")),
        "microsoft.cognitiveservices/accounts" => {
            Some(("Microsoft.CognitiveServices/accounts", "2024-06-01-preview"))
        }
        "microsoft.datafactory/factories" => {
            Some(("Microsoft.DataFactory/factories", "2018-06-01"))
        }
        "microsoft.synapse/workspaces" => Some(("Microsoft.Synapse/workspaces", "2021-06-01")),
        "microsoft.search/searchservices" => {
            Some(("Microsoft.Search/searchServices", "2024-06-01-preview"))
        }
        "microsoft.documentdb/databaseaccounts" => {
            Some(("Microsoft.DocumentDB/databaseAccounts", "2024-05-15"))
        }
        "microsoft.servicebus/namespaces" => {
            Some(("Microsoft.ServiceBus/namespaces", "2024-01-01"))
        }
        "microsoft.eventhub/namespaces" => Some(("Microsoft.EventHub/namespaces", "2024-01-01")),
        "microsoft.logic/workflows" => Some(("Microsoft.Logic/workflows", "2019-05-01")),
        "microsoft.automation/automationaccounts" => {
            Some(("Microsoft.Automation/automationAccounts", "2023-11-01"))
        }
        "microsoft.insights/actiongroups" => {
            Some(("Microsoft.Insights/actionGroups", "2023-01-01"))
        }
        "microsoft.insights/scheduledqueryrules" => {
            Some(("Microsoft.Insights/scheduledQueryRules", "2023-12-01"))
        }
        "microsoft.insights/activitylogalerts" => {
            Some(("Microsoft.Insights/activityLogAlerts", "2020-10-01"))
        }
        "microsoft.compute/virtualmachines/extensions" => {
            Some(("Microsoft.Compute/virtualMachines/extensions", "2024-07-01"))
        }
        "microsoft.dataprotection/backupvaults" => {
            Some(("Microsoft.DataProtection/backupVaults", "2024-04-01"))
        }
        _ => None,
    };

    if let Some((canonical, version)) = curated {
        return (canonical.to_owned(), version, true);
    }

    let extracted =
        extract_type_from_display_id(display_id).unwrap_or_else(|| azure_type.to_owned());
    (extracted, "2023-01-01", false)
}

/// Extract the original-casing provider/type path from an ARM `display_id`.
///
/// For example:
/// `/subscriptions/s/resourceGroups/rg/providers/Microsoft.Sql/servers/s1/databases/d1`
/// -> `Some("Microsoft.Sql/servers/databases")`.
pub fn extract_type_from_display_id(display_id: &str) -> Option<String> {
    let lower = display_id.to_ascii_lowercase();
    let idx = lower.rfind("/providers/")?;
    let after = &display_id[idx + "/providers/".len()..];
    let segments: Vec<&str> = after.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() < 3 {
        return None;
    }
    // Format: <Provider>/<type1>/<name1>[/<type2>/<name2>...]
    let mut parts = vec![segments[0]];
    let mut i = 1;
    while i < segments.len() {
        parts.push(segments[i]);
        i += 2;
    }
    Some(parts.join("/"))
}

/// Extract the ARM resource name path for child resources (e.g. `sql-prod/app-db`)
/// from `display_id`. Top-level resources return `resource.name`.
pub fn arm_resource_name(resource: &Resource) -> String {
    let lower = resource.display_id.to_ascii_lowercase();
    if let Some(idx) = lower.rfind("/providers/") {
        let after = &resource.display_id[idx + "/providers/".len()..];
        let segments: Vec<&str> = after.split('/').filter(|s| !s.is_empty()).collect();
        if segments.len() >= 5 {
            // Child resource: collect every name segment (indices 2, 4, 6, ...)
            let names: Vec<&str> = segments.iter().skip(2).step_by(2).copied().collect();
            if !names.is_empty() {
                return names.join("/");
            }
        }
    }
    resource.name.clone()
}

/// Deterministic filename stem prefixed with `rg_` without doubling an
/// existing `rg_` prefix.
pub(crate) fn rg_prefixed_stem(file_slug: &str) -> String {
    if file_slug.starts_with("rg_") {
        file_slug.to_owned()
    } else {
        format!("rg_{file_slug}")
    }
}

/// Write a UTF-8 file, creating parent directories as needed.
pub(crate) fn write_file(path: &Path, content: &str) -> Result<(), IacError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|source| IacError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, content).map_err(|source| IacError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unit_clean_properties_strips_readonly_fields_recursively() {
        let raw = json!({
            "provisioningState": "Succeeded",
            "resourceGuid": "1234",
            "etag": "W/\"abc\"",
            "addressSpace": {
                "addressPrefixes": ["10.0.0.0/16"],
                "etag": "nested-etag"
            },
            "subnets": [
                {
                    "name": "app",
                    "etag": "subnet-etag",
                    "properties": {
                        "addressPrefix": "10.0.1.0/24",
                        "provisioningState": "Succeeded"
                    }
                }
            ],
            "emptyNested": {
                "provisioningState": "Succeeded"
            }
        });

        let cleaned = clean_properties(&raw);
        assert_eq!(
            cleaned,
            json!({
                "addressSpace": {
                    "addressPrefixes": ["10.0.0.0/16"]
                },
                "subnets": [
                    {
                        "name": "app",
                        "properties": {
                            "addressPrefix": "10.0.1.0/24"
                        }
                    }
                ]
            })
        );
    }

    #[test]
    fn unit_sanitize_ident_handles_special_chars_digits_and_keywords() {
        assert_eq!(sanitize_ident("vnet-hub"), "vnet_hub");
        assert_eq!(sanitize_ident("123-vm"), "r_123_vm");
        assert_eq!(sanitize_ident("resource"), "resource_res");
        assert_eq!(
            sanitize_ident("privatelink.blob.core.windows.net"),
            "privatelink_blob_core_windows_net"
        );
        assert_eq!(sanitize_ident("---"), "r_unnamed");
    }

    #[test]
    fn unit_unique_identifiers_appends_numeric_suffix_on_collision() {
        let mut alloc = UniqueIdentifiers::default();
        assert_eq!(alloc.allocate("my-vm"), "my_vm");
        assert_eq!(alloc.allocate("my_vm"), "my_vm_2");
        assert_eq!(alloc.allocate("my.vm"), "my_vm_3");
    }

    #[test]
    fn unit_topological_sort_orders_dependencies_and_breaks_cycles_deterministically() {
        let make = |id: &str, name: &str, ty: &str| Resource {
            id: id.to_owned(),
            display_id: id.to_owned(),
            name: name.to_owned(),
            azure_type: ty.to_owned(),
            kind: None,
            location: Some("uksouth".to_owned()),
            resource_group: Some("rg-app".to_owned()),
            subscription_id: "sub-1".to_owned(),
            tags: None,
            sku: None,
            identity: None,
            properties: None,
        };

        let vm = make(
            "/subscriptions/sub-1/resourcegroups/rg-app/providers/microsoft.compute/virtualmachines/vm1",
            "vm1",
            "microsoft.compute/virtualmachines",
        );
        let nic = make(
            "/subscriptions/sub-1/resourcegroups/rg-app/providers/microsoft.network/networkinterfaces/nic1",
            "nic1",
            "microsoft.network/networkinterfaces",
        );
        let vnet = make(
            "/subscriptions/sub-1/resourcegroups/rg-app/providers/microsoft.network/virtualnetworks/vnet1",
            "vnet1",
            "microsoft.network/virtualnetworks",
        );

        let edges = vec![
            Edge {
                source_id: nic.id.clone(),
                target_id: format!("{}/subnets/app", vnet.id),
                kind: EdgeKind::NicInSubnet,
                properties: None,
            },
            Edge {
                source_id: nic.id.clone(),
                target_id: vm.id.clone(),
                kind: EdgeKind::AttachedTo,
                properties: None,
            },
        ];

        let (ordered, deps) =
            topological_sort_group(vec![vm.clone(), nic.clone(), vnet.clone()], &edges);
        let names: Vec<&str> = ordered.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["vnet1", "nic1", "vm1"]);
        assert_eq!(deps[&nic.id], vec![vnet.id.clone()]);
        assert_eq!(deps[&vm.id], vec![nic.id.clone()]);
    }

    #[test]
    fn unit_topological_sort_handles_cycles_safely() {
        let make = |id: &str, name: &str| Resource {
            id: id.to_owned(),
            display_id: id.to_owned(),
            name: name.to_owned(),
            azure_type: "microsoft.custom/things".to_owned(),
            kind: None,
            location: Some("uksouth".to_owned()),
            resource_group: Some("rg-app".to_owned()),
            subscription_id: "sub-1".to_owned(),
            tags: None,
            sku: None,
            identity: None,
            properties: None,
        };
        let a = make("/a", "a");
        let b = make("/b", "b");
        let edges = vec![
            Edge {
                source_id: "/a".to_owned(),
                target_id: "/b".to_owned(),
                kind: EdgeKind::DependsOn,
                properties: None,
            },
            Edge {
                source_id: "/b".to_owned(),
                target_id: "/a".to_owned(),
                kind: EdgeKind::DependsOn,
                properties: None,
            },
        ];
        let (ordered, deps) = topological_sort_group(vec![b, a], &edges);
        let names: Vec<&str> = ordered.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["a", "b"]);
        // Cycle edge back to `b` must not be emitted on `a`.
        assert!(deps["/a"].is_empty());
        assert_eq!(deps["/b"], vec!["/a".to_owned()]);
    }
}
