//! The tools that answer from the store. Each gives JSON with stable ordering,
//! and says the total whenever a list is cut short.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use anyhow::{Context, Result, bail};
use azdocs::config::ConfigDocument;
use azdocs::model::{
    Edge, Finding, Resource, Severity, Snapshot, Subscription, azure_types, normalize_arm_id,
};
use azdocs::store::Store;
use serde_json::{Value, json};

use super::{
    CompareParams, FindingsParams, ListSnapshotsParams, ResourceParams, SearchParams, Session,
    SummaryParams, TraceParams,
};

const LATEST: &str = "latest";
const LIMIT: usize = 50;
const MOST: usize = 200;
/// A trace is for following, not for listing the estate.
const TRACE_NODES: usize = 200;

/// One snapshot, opened read-only and limited to the selected tenant.
struct Estate {
    store: Store,
    snapshot: Snapshot,
}

fn open(session: &Session, implicit: bool) -> Result<Store> {
    let document = ConfigDocument::load(session.config.as_deref())?;
    crate::offline_store(
        &document,
        session.db.as_deref(),
        session.tenant.as_deref(),
        implicit,
        false,
    )
}

impl Estate {
    fn open(session: &Session, reference: Option<&str>) -> Result<Self> {
        let reference = reference.unwrap_or(LATEST);
        let store = open(session, reference == LATEST)?;
        let id = store.resolve_snapshot(reference)?;
        let snapshot = store.get_snapshot(&id)?;
        Ok(Self { store, snapshot })
    }

    fn header(&self) -> Value {
        json!({
            "id": self.snapshot.id,
            "collected": self.snapshot.created_at.to_rfc3339(),
            "status": self.snapshot.status.as_str(),
        })
    }

    fn resources(&self) -> Result<Vec<Resource>> {
        Ok(self.store.resources(&self.snapshot.id)?)
    }

    fn findings(&self) -> Result<Vec<Finding>> {
        Ok(self.store.findings(&self.snapshot.id)?)
    }

    fn edges(&self) -> Result<Vec<Edge>> {
        Ok(self.store.edges(&self.snapshot.id)?)
    }

    fn subscriptions(&self) -> Result<Vec<Subscription>> {
        Ok(self.store.subscriptions(&self.snapshot.id)?)
    }

    /// The id of a subscription given by id or by name.
    fn subscription(&self, reference: Option<&str>) -> Result<Option<String>> {
        let Some(reference) = reference else {
            return Ok(None);
        };
        let subscriptions = self.subscriptions()?;
        let matched: Vec<_> = subscriptions
            .iter()
            .filter(|s| {
                s.subscription_id.eq_ignore_ascii_case(reference)
                    || s.display_name.eq_ignore_ascii_case(reference)
            })
            .collect();
        match matched.as_slice() {
            [one] => Ok(Some(one.subscription_id.clone())),
            [] => bail!("no subscription called {reference} in this snapshot"),
            _ => bail!("more than one subscription is called {reference}: use its id"),
        }
    }
}

fn text(value: &Value) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

fn limit(asked: Option<usize>) -> usize {
    asked.unwrap_or(LIMIT).clamp(1, MOST)
}

fn brief(resource: &Resource) -> Value {
    json!({
        "id": resource.display_id,
        "name": resource.name,
        "type": resource.azure_type,
        "kind": azure_types::display_name(&resource.azure_type),
        "location": resource.location,
        "resource_group": resource.resource_group,
        "subscription_id": resource.subscription_id,
    })
}

/// Largest first, then by name.
fn ranked<'a>(values: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_default() += 1;
    }
    let mut counts: Vec<_> = counts
        .into_iter()
        .map(|(name, count)| (name.to_owned(), count))
        .collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
}

fn severities<'a>(findings: impl Iterator<Item = &'a Finding>) -> Value {
    let mut counts = [
        (Severity::High, 0),
        (Severity::Medium, 0),
        (Severity::Low, 0),
        (Severity::Info, 0),
    ];
    for finding in findings {
        for (severity, count) in &mut counts {
            if *severity == finding.severity {
                *count += 1;
            }
        }
    }
    counts
        .iter()
        .map(|(severity, count)| (severity.as_str().to_owned(), json!(count)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

pub fn list_snapshots(session: &Session, p: ListSnapshotsParams) -> Result<String> {
    let store = open(session, session.tenant.is_some())?;
    let snapshots = store.list_snapshots()?;
    let shown: Vec<_> = snapshots
        .iter()
        .take(p.limit.unwrap_or(20).clamp(1, MOST))
        .map(|entry| {
            json!({
                "id": entry.snapshot.id,
                "collected": entry.snapshot.created_at.to_rfc3339(),
                "status": entry.snapshot.status.as_str(),
                "tenant_id": entry.snapshot.tenant_id,
                "notes": entry.snapshot.notes,
                "subscriptions": entry.subscriptions,
                "resources": entry.resources,
                "findings": entry.findings,
            })
        })
        .collect();
    text(&json!({ "total": snapshots.len(), "snapshots": shown }))
}

pub fn summary(session: &Session, p: SummaryParams) -> Result<String> {
    let estate = Estate::open(session, p.snapshot.as_deref())?;
    let id = &estate.snapshot.id;
    let resources = estate.resources()?;
    let groups = estate.store.resource_groups(id)?;
    let findings = estate.findings()?;
    let runs = estate.store.query_runs(id)?;
    let subscriptions: Vec<_> = estate
        .subscriptions()?
        .into_iter()
        .map(|s| {
            json!({
                "id": s.subscription_id,
                "name": s.display_name,
                "state": s.state,
                "resource_groups": groups.iter()
                    .filter(|g| g.subscription_id == s.subscription_id).count(),
                "resources": resources.iter()
                    .filter(|r| r.subscription_id == s.subscription_id).count(),
            })
        })
        .collect();
    let failed: Vec<_> = runs
        .iter()
        .filter(|run| run.error.is_some())
        .map(|run| json!({ "query": run.query_name, "error": run.error }))
        .collect();
    let types: Vec<_> = ranked(resources.iter().map(|r| r.azure_type.as_str()))
        .into_iter()
        .map(|(name, count)| {
            json!({
                "type": name,
                "kind": azure_types::display_name(&name),
                "resources": count,
            })
        })
        .collect();
    text(&json!({
        "snapshot": estate.header(),
        "tenant_id": estate.snapshot.tenant_id,
        "previous_snapshot": estate.store.previous_snapshot(id)?.map(|s| s.id),
        "subscriptions": subscriptions,
        "resource_groups": groups.len(),
        "resources": resources.len(),
        "resource_types": types,
        "locations": ranked(resources.iter().filter_map(|r| r.location.as_deref()))
            .into_iter()
            .map(|(name, count)| json!({ "location": name, "resources": count }))
            .collect::<Vec<_>>(),
        "connections": estate.edges()?.len(),
        "findings": severities(findings.iter()),
        "failed_queries": failed,
    }))
}

pub fn search(session: &Session, p: SearchParams) -> Result<String> {
    let estate = Estate::open(session, p.snapshot.as_deref())?;
    let subscription = estate.subscription(p.subscription.as_deref())?;
    let words: Vec<_> = p
        .text
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let azure_type = p.azure_type.map(|t| t.to_lowercase());
    let same = |wanted: &Option<String>, value: Option<&str>| {
        wanted
            .as_deref()
            .is_none_or(|wanted| value.is_some_and(|value| value.eq_ignore_ascii_case(wanted)))
    };
    let resources = estate.resources()?;
    let matched: Vec<_> = resources
        .iter()
        .filter(|r| same(&subscription, Some(&r.subscription_id)))
        .filter(|r| same(&p.resource_group, r.resource_group.as_deref()))
        .filter(|r| same(&p.location, r.location.as_deref()))
        .filter(|r| {
            azure_type
                .as_deref()
                .is_none_or(|wanted| r.azure_type.contains(wanted))
        })
        .filter(|r| {
            if words.is_empty() {
                return true;
            }
            let haystack = [
                r.name.as_str(),
                &r.azure_type,
                azure_types::display_name(&r.azure_type),
                r.location.as_deref().unwrap_or_default(),
                r.resource_group.as_deref().unwrap_or_default(),
                &r.tags.as_ref().map(Value::to_string).unwrap_or_default(),
            ]
            .join("\n")
            .to_lowercase();
            words.iter().all(|word| haystack.contains(word.as_str()))
        })
        .collect();
    let offset = p.offset.unwrap_or(0);
    let shown: Vec<_> = matched
        .iter()
        .skip(offset)
        .take(limit(p.limit))
        .map(|r| brief(r))
        .collect();
    text(&json!({
        "snapshot": estate.header(),
        "total": matched.len(),
        "offset": offset,
        "returned": shown.len(),
        "resources": shown,
    }))
}

/// One resource by id or by exact name. A name several resources share is
/// refused with the ids to choose from, never guessed.
fn find<'a>(resources: &'a [Resource], reference: &str) -> Result<&'a Resource> {
    let id = normalize_arm_id(reference);
    if let Some(resource) = resources.iter().find(|r| r.id == id) {
        return Ok(resource);
    }
    let named: Vec<_> = resources
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case(reference))
        .collect();
    match named.as_slice() {
        [one] => Ok(one),
        [] => bail!("no resource has the id or name {reference}: try search_resources"),
        several => bail!(
            "{} resources are called {reference}: use one of these ids\n{}",
            several.len(),
            several
                .iter()
                .take(20)
                .map(|r| r.display_id.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }
}

/// Edges can end on something with no row of its own, such as a subnet or a
/// resource outside the collected scope; those keep their id as the name.
fn end(by_id: &HashMap<&str, &Resource>, id: &str) -> Value {
    by_id.get(id).map_or_else(
        || json!({ "id": id, "collected": false }),
        |resource| brief(resource),
    )
}

pub fn resource(session: &Session, p: ResourceParams) -> Result<String> {
    let estate = Estate::open(session, p.snapshot.as_deref())?;
    let resources = estate.resources()?;
    let resource = find(&resources, &p.resource)?;
    let by_id: HashMap<_, _> = resources.iter().map(|r| (r.id.as_str(), r)).collect();
    let connections: Vec<_> = estate
        .edges()?
        .iter()
        .filter_map(|edge| {
            let other = edge.other_end(&resource.id)?;
            Some(json!({
                "kind": edge.kind.as_str(),
                "direction": if edge.source_id == resource.id { "to" } else { "from" },
                "resource": end(&by_id, other),
            }))
        })
        .collect();
    let findings: Vec<_> = estate
        .findings()?
        .iter()
        .filter(|f| f.resource_id.as_deref() == Some(resource.id.as_str()))
        .map(|f| {
            json!({
                "severity": f.severity.as_str(),
                "check": f.query_name,
                "title": f.title,
                "detail": f.detail,
            })
        })
        .collect();
    let mut answer = brief(resource);
    let fields = answer.as_object_mut().context("a resource is an object")?;
    for (name, value) in [
        ("snapshot", estate.header()),
        ("resource_kind", json!(resource.kind)),
        ("tags", json!(resource.tags)),
        ("sku", json!(resource.sku)),
        ("identity", json!(resource.identity)),
        ("properties", json!(resource.properties)),
        ("findings", json!(findings)),
        ("connections", json!(connections)),
    ] {
        fields.insert(name.into(), value);
    }
    text(&answer)
}

pub fn trace(session: &Session, p: TraceParams) -> Result<String> {
    let estate = Estate::open(session, p.snapshot.as_deref())?;
    let resources = estate.resources()?;
    let start = find(&resources, &p.resource)?;
    let by_id: HashMap<_, _> = resources.iter().map(|r| (r.id.as_str(), r)).collect();
    let edges = estate.edges()?;
    let mut around: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for edge in &edges {
        around.entry(&edge.source_id).or_default().push(edge);
        around.entry(&edge.target_id).or_default().push(edge);
    }

    let depth = p.depth.unwrap_or(2).clamp(1, 4);
    let mut hops: BTreeMap<&str, usize> = BTreeMap::from([(start.id.as_str(), 0)]);
    let mut queue = VecDeque::from([(start.id.as_str(), 0)]);
    let mut cut = false;
    while let Some((id, hop)) = queue.pop_front() {
        if hop == depth {
            continue;
        }
        for edge in around.get(id).into_iter().flatten() {
            let Some(other) = edge.other_end(id) else {
                continue;
            };
            if hops.contains_key(other) {
                continue;
            }
            if hops.len() == TRACE_NODES {
                cut = true;
                continue;
            }
            hops.insert(other, hop + 1);
            queue.push_back((other, hop + 1));
        }
    }
    let mut reached: Vec<_> = hops.iter().map(|(id, hop)| (*hop, *id)).collect();
    reached.sort_unstable();
    let connections: BTreeSet<_> = edges
        .iter()
        .filter(|e| {
            hops.contains_key(e.source_id.as_str()) && hops.contains_key(e.target_id.as_str())
        })
        .map(|e| (e.source_id.as_str(), e.kind.as_str(), e.target_id.as_str()))
        .collect();
    text(&json!({
        "snapshot": estate.header(),
        "depth": depth,
        "complete": !cut,
        "resources": reached.iter().map(|(hop, id)| {
            json!({ "steps_away": hop, "resource": end(&by_id, id) })
        }).collect::<Vec<_>>(),
        "connections": connections.iter().map(|(from, kind, to)| {
            json!({ "from": from, "kind": kind, "to": to })
        }).collect::<Vec<_>>(),
    }))
}

pub fn findings(session: &Session, p: FindingsParams) -> Result<String> {
    let least = p
        .severity
        .map(|name| {
            Severity::parse(&name.to_lowercase())
                .with_context(|| format!("{name} is not high, medium, low or info"))
        })
        .transpose()?;
    let estate = Estate::open(session, p.snapshot.as_deref())?;
    let subscription = estate.subscription(p.subscription.as_deref())?;
    let resources = estate.resources()?;
    let by_id: HashMap<_, _> = resources.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut matched = estate.findings()?;
    matched.retain(|f| {
        let resource = f.resource_id.as_deref().and_then(|id| by_id.get(id));
        least.is_none_or(|least| rank(f.severity) <= rank(least))
            && p.category
                .as_deref()
                .is_none_or(|c| f.category.eq_ignore_ascii_case(c))
            && p.check
                .as_deref()
                .is_none_or(|c| f.query_name.eq_ignore_ascii_case(c))
            && subscription.as_deref().is_none_or(|wanted| {
                resource.is_some_and(|r| r.subscription_id.eq_ignore_ascii_case(wanted))
            })
            && p.resource_group.as_deref().is_none_or(|wanted| {
                resource
                    .and_then(|r| r.resource_group.as_deref())
                    .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
            })
    });
    matched.sort_by(|a, b| {
        (rank(a.severity), &a.query_name, &a.resource_id, &a.title).cmp(&(
            rank(b.severity),
            &b.query_name,
            &b.resource_id,
            &b.title,
        ))
    });
    let mut checks: BTreeMap<(u8, &str), (&Finding, usize)> = BTreeMap::new();
    for finding in &matched {
        checks
            .entry((rank(finding.severity), &finding.query_name))
            .or_insert((finding, 0))
            .1 += 1;
    }
    let offset = p.offset.unwrap_or(0);
    let shown: Vec<_> = matched
        .iter()
        .skip(offset)
        .take(limit(p.limit))
        .map(|f| {
            json!({
                "severity": f.severity.as_str(),
                "check": f.query_name,
                "title": f.title,
                "resource": f.resource_id.as_deref().map(|id| end(&by_id, id)),
            })
        })
        .collect();
    text(&json!({
        "snapshot": estate.header(),
        "total": matched.len(),
        "by_severity": severities(matched.iter()),
        "checks": checks.values().map(|(finding, count)| json!({
            "check": finding.query_name,
            "category": finding.category,
            "severity": finding.severity.as_str(),
            "findings": count,
        })).collect::<Vec<_>>(),
        "offset": offset,
        "returned": shown.len(),
        "findings": shown,
    }))
}

fn rank(severity: Severity) -> u8 {
    match severity {
        Severity::High => 0,
        Severity::Medium => 1,
        Severity::Low => 2,
        Severity::Info => 3,
    }
}

pub fn compare(session: &Session, p: CompareParams) -> Result<String> {
    let estate = Estate::open(session, p.to.as_deref())?;
    let to = &estate.snapshot.id;
    let from = match p.from.as_deref() {
        Some(reference) => estate.store.resolve_snapshot(reference)?,
        None => {
            estate
                .store
                .previous_snapshot(to)?
                .context("there is no earlier snapshot of this tenant to compare with")?
                .id
        }
    };
    let changes = estate.store.snapshot_changes(&from, to)?;
    let most = limit(p.limit);
    fn cut<T: serde::Serialize>(all: &[T], most: usize) -> Value {
        json!({ "total": all.len(), "shown": all.iter().take(most).collect::<Vec<_>>() })
    }
    text(&json!({
        "from": changes.base,
        "to": changes.target,
        "counts": changes.counts,
        "subscriptions": changes.subscriptions,
        "resource_groups": changes.resource_groups,
        "resources_added": cut(&changes.resources.added, most),
        "resources_removed": cut(&changes.resources.removed, most),
        "resources_changed": cut(&changes.resources.changed, most),
        "findings_added": cut(&changes.findings.added, most),
        "findings_resolved": cut(&changes.findings.resolved, most),
        "connections_added": cut(&changes.edges.added, most),
        "connections_removed": cut(&changes.edges.removed, most),
    }))
}
