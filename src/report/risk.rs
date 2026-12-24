//! What the Findings report ranks and draws: which checks to act on first,
//! where the findings are, and how Microsoft's own services score the estate.
//! Worked out once from a snapshot, like [`super::insight`], and under the
//! same two rules: nothing here is wording, and an absent answer stays absent.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;

use crate::model::{Finding, Resource, Severity, normalize_arm_id, short_name};

use super::analysis::{Issue, ReportAnalysis};
use super::details::group_key;

/// Checks that pass on another service's verdicts. Each covers many separate
/// problems, so neither is a single thing to fix.
const DEFENDER: &str = "defender_unhealthy_high";
const POLICY: &str = "policy_non_compliant";

/// How many checks the report leads with.
const FIRST: usize = 3;

#[derive(Debug, Default)]
pub struct Risk {
    /// High, medium, low, info.
    pub severities: [usize; 4],
    /// Distinct resources, identities and scopes with a finding.
    pub affected: usize,
    pub updates: Option<Updates>,
    pub first: Vec<Action>,
    /// Where the findings are, worst first, leaving out [`Risk::updates`].
    pub places: Vec<Place>,
    pub score: Option<Score>,
    /// Defender plans by name. Empty when none were recorded.
    pub plans: Vec<Plan>,
    pub benchmark: Option<Benchmark>,
    /// Policy evaluations by subscription id: met, not met, anything else.
    pub policy: Vec<(String, [usize; 3])>,
    pub assignments: Vec<Assignment>,
    /// The best offer Advisor makes for each thing it would reserve.
    pub savings: Vec<Saving>,
    /// How many offers those were chosen from.
    pub offers: usize,
    /// What Advisor suggests without putting a price on it.
    pub advice: Vec<Advice>,
    /// By date, the undated last.
    pub notices: Vec<Notice>,
}

/// Missing operating system and package updates. Defender raises one finding
/// for each package on each machine, so they bury everything else.
#[derive(Debug)]
pub struct Updates {
    pub findings: usize,
    /// Distinct packages.
    pub packages: usize,
    /// The resource with the most, and how many it has.
    pub busiest: Option<(String, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    InstallUpdates,
    /// By index into [`ReportAnalysis::issues`].
    Check(usize),
}

#[derive(Debug)]
pub struct Place {
    /// `None` for findings about a subscription, a tenant or an identity.
    pub group: Option<PlaceGroup>,
    pub severities: [usize; 4],
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlaceGroup {
    pub subscription_id: String,
    pub name: String,
}

#[derive(Debug)]
pub struct Score {
    pub current: f64,
    pub max: f64,
    /// The subscriptions it was worked out for, by id.
    pub subscriptions: BTreeSet<String>,
    /// Most points left first.
    pub controls: Vec<Control>,
}

#[derive(Debug)]
pub struct Control {
    pub name: String,
    pub current: f64,
    pub max: f64,
    pub unhealthy: usize,
}

impl Control {
    pub fn left(&self) -> f64 {
        (self.max - self.current).max(0.0)
    }
}

/// One Defender plan, with the subscriptions it is on and off in, by id.
#[derive(Debug, Default)]
pub struct Plan {
    pub name: String,
    pub on: BTreeSet<String>,
    pub off: BTreeSet<String>,
}

#[derive(Debug)]
pub struct Benchmark {
    pub standard: String,
    /// Controls by subscription id: passed, failed, not assessed.
    pub subscriptions: Vec<(String, [usize; 3])>,
}

/// Who holds a role, and over what.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Assignment {
    pub role: String,
    pub scope: String,
    /// The resource whose identity it is, or `None` when the snapshot does
    /// not hold one.
    pub holder: Option<String>,
    pub principal: String,
    /// As Azure writes it, such as `ServicePrincipal`.
    pub kind: String,
    pub since: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Saving {
    /// The kind of reservation as Azure names it, lowercased.
    pub kind: String,
    pub sku: String,
    pub problem: String,
    pub subscription_id: String,
    pub years: Option<u32>,
    pub yearly: f64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Advice {
    pub problem: String,
    pub impact: Option<String>,
    pub resource_id: String,
}

/// Something Microsoft is changing, once however many subscriptions it is
/// sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub tracking_id: String,
    pub title: String,
    pub service: Option<String>,
    pub kind: NoticeKind,
    /// The date in the title, or else the day the notice ends.
    pub date: Option<NaiveDate>,
    pub subscriptions: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Retirement,
    Maintenance,
    Security,
    Outage,
    Advisory,
}

/// One thing a check that passes on verdicts asks for, over everything it
/// asks it of.
#[derive(Debug)]
pub struct Recommendation {
    pub name: String,
    /// Whether it is one of [`Risk::updates`].
    pub update: bool,
    pub findings: usize,
    /// Findings by resource id.
    pub resources: BTreeMap<String, usize>,
}

pub fn passes_on_verdicts(issue: &Issue) -> bool {
    matches!(issue.query_name.as_str(), DEFENDER | POLICY)
}

pub(super) fn field<'v>(row: &'v Value, name: &str) -> Option<&'v str> {
    row.get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

/// Text with one ordinary space between words: Microsoft's own has doubled
/// ones, and narrow ones that a font may have no shape for.
pub(super) fn spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn detail<'f>(finding: &'f Finding, name: &str) -> Option<&'f str> {
    field(finding.detail.as_ref()?, name)
}

/// Defender names these after the package: `Update openssl`.
pub fn missing_update(finding: &Finding) -> Option<&str> {
    if finding.query_name != DEFENDER {
        return None;
    }
    package(detail(finding, "displayName").unwrap_or(&finding.title))
}

/// The package a recommendation to update one is about.
pub fn package(recommendation: &str) -> Option<&str> {
    recommendation.strip_prefix("Update ")
}

pub(super) fn slot(severity: Severity) -> usize {
    match severity {
        Severity::High => 0,
        Severity::Medium => 1,
        Severity::Low => 2,
        Severity::Info => 3,
    }
}

pub(super) fn rows<'a>(analysis: &'a ReportAnalysis, query: &str) -> &'a [Value] {
    analysis
        .recorded_queries
        .get(query)
        .map_or(&[], Vec::as_slice)
}

/// The part of an id after its last slash. Roles and policies are defined
/// once but referred to from many scopes.
pub(super) fn last_part(id: &str) -> String {
    short_name(id).to_lowercase()
}

/// The subscription an id is in, normalized.
pub fn subscription_of(id: &str) -> Option<&str> {
    let rest = id.strip_prefix("/subscriptions/")?;
    Some(rest.split('/').next().unwrap_or(rest))
}

/// The group an id is in, named as Azure writes it where that is recorded.
pub fn place(analysis: &ReportAnalysis, id: &str) -> Option<PlaceGroup> {
    let mut place = group_of(id)?;
    let key = group_key(&place.subscription_id, &place.name);
    if let Some(name) = analysis
        .groups
        .iter()
        .find(|group| group.key == key)
        .and_then(|group| group.name.clone())
    {
        place.name = name;
    }
    Some(place)
}

fn group_of(id: &str) -> Option<PlaceGroup> {
    let mut parts = id.strip_prefix("/subscriptions/")?.split('/');
    let subscription = parts.next()?;
    (parts.next()? == "resourcegroups").then_some(())?;
    Some(PlaceGroup {
        subscription_id: subscription.to_owned(),
        name: parts.next()?.to_owned(),
    })
}

/// The nearest recorded resource an id sits in, itself included.
pub fn holder<'a>(analysis: &'a ReportAnalysis, id: &str) -> Option<&'a Resource> {
    let mut at = id;
    loop {
        if let Some(resource) = analysis.resources.get(at) {
            return Some(resource);
        }
        at = at.rsplit_once('/').map(|(parent, _)| parent)?;
        if at.is_empty() {
            return None;
        }
    }
}

/// A container Defender looked at: its name and its namespace. It has no
/// resource of its own, only an id that spells out where it runs.
pub fn container(id: &str) -> Option<(&str, &str)> {
    let rest = short_name(id).strip_prefix("namespace-")?;
    let (namespace, rest) = rest.split_once("-toplevelworkloadkind-")?;
    let (_, container) = rest.rsplit_once("-container-")?;
    Some((container, namespace))
}

/// The identity behind an id Defender made for one, as its principal id.
pub fn identity(id: &str) -> Option<&str> {
    let (scope, principal) = id.split_once("/securityentitydata/")?;
    scope
        .ends_with("/pricings/cloudposture")
        .then_some(principal)
}

impl Risk {
    pub fn build(analysis: &ReportAnalysis) -> Self {
        let mut severities = [0; 4];
        let mut affected = BTreeSet::new();
        for issue in &analysis.issues {
            for (total, count) in severities.iter_mut().zip(issue.severities) {
                *total += count;
            }
            affected.extend(issue.resource_ids.iter());
        }
        let updates = updates(analysis);
        let first = first(analysis, updates.as_ref(), severities[0]);
        let (savings, offers) = savings(analysis);
        Self {
            severities,
            affected: affected.len(),
            updates,
            first,
            places: places(analysis),
            score: score(analysis),
            plans: plans(analysis),
            benchmark: benchmark(analysis),
            policy: policy(analysis),
            assignments: assignments(analysis),
            savings,
            offers,
            advice: advice(analysis),
            notices: notices(analysis),
        }
    }

    pub fn findings(&self) -> usize {
        self.severities.iter().sum()
    }

    /// Plans that are on, of all recorded.
    pub fn plans_on(&self) -> (usize, usize) {
        let on = self.plans.iter().map(|plan| plan.on.len()).sum();
        let off: usize = self.plans.iter().map(|plan| plan.off.len()).sum();
        (on, on + off)
    }

    /// Policy evaluations met, of those that were either met or not.
    pub fn policy_met(&self) -> (usize, usize) {
        let met = self.policy.iter().map(|(_, n)| n[0]).sum();
        let not: usize = self.policy.iter().map(|(_, n)| n[1]).sum();
        (met, met + not)
    }
}

fn updates(analysis: &ReportAnalysis) -> Option<Updates> {
    let mut packages = BTreeSet::new();
    let mut by_resource: BTreeMap<String, usize> = BTreeMap::new();
    let mut findings = 0;
    for finding in analysis.issues.iter().flat_map(|i| &i.occurrences) {
        let Some(package) = missing_update(finding) else {
            continue;
        };
        findings += 1;
        packages.insert(package);
        if let Some(resource) = finding
            .resource_id
            .as_deref()
            .and_then(|id| holder(analysis, id))
        {
            *by_resource.entry(resource.id.clone()).or_default() += 1;
        }
    }
    (findings > 0).then(|| Updates {
        findings,
        packages: packages.len(),
        // The first of equals, so a tie never changes between exports.
        busiest: by_resource
            .into_iter()
            .rev()
            .max_by_key(|(_, count)| *count),
    })
}

/// Updates lead when they are most of what is high; then the checks in the
/// order they are already in, worst severity and most resources first.
fn first(analysis: &ReportAnalysis, updates: Option<&Updates>, high: usize) -> Vec<Action> {
    let mut actions = Vec::new();
    if updates.is_some_and(|updates| updates.findings * 2 > high) {
        actions.push(Action::InstallUpdates);
    }
    let single = |index: &usize| !passes_on_verdicts(&analysis.issues[*index]);
    let (direct, passed_on): (Vec<usize>, Vec<usize>) =
        (0..analysis.issues.len()).partition(single);
    // With nothing of its own to point at, the report points at those.
    let checks = if direct.is_empty() { passed_on } else { direct };
    actions.extend(checks.into_iter().map(Action::Check));
    actions.truncate(FIRST);
    actions
}

fn places(analysis: &ReportAnalysis) -> Vec<Place> {
    let mut found: BTreeMap<Option<PlaceGroup>, [usize; 4]> = BTreeMap::new();
    for finding in analysis.issues.iter().flat_map(|i| &i.occurrences) {
        if missing_update(finding).is_some() {
            continue;
        }
        let group = finding
            .resource_id
            .as_deref()
            .and_then(|id| place(analysis, id));
        found.entry(group).or_default()[slot(finding.severity)] += 1;
    }
    let mut places: Vec<_> = found
        .into_iter()
        .map(|(group, severities)| Place { group, severities })
        .collect();
    places.sort_by(|a, b| (b.severities.cmp(&a.severities)).then_with(|| a.group.cmp(&b.group)));
    places
}

/// What policies are called, by the last part of their id.
pub struct PolicyNames<'a>(BTreeMap<String, &'a str>);

impl<'a> PolicyNames<'a> {
    pub fn read(analysis: &'a ReportAnalysis) -> Self {
        Self(
            rows(analysis, "policy_definitions")
                .iter()
                .filter_map(|row| Some((last_part(field(row, "id")?), field(row, "displayName")?)))
                .collect(),
        )
    }

    pub fn get(&self, id: &str) -> Option<&'a str> {
        self.0.get(&last_part(id)).copied()
    }

    /// What a passed-on verdict asks for, in the other service's words.
    pub fn asked<'f>(&self, finding: &'f Finding) -> &'f str
    where
        'a: 'f,
    {
        detail(finding, "policyDefinitionId")
            .and_then(|id| self.get(id))
            .or_else(|| detail(finding, "displayName"))
            .unwrap_or(&finding.title)
    }
}

/// Everything a check that passes on verdicts asks for, widest first.
pub fn recommendations(analysis: &ReportAnalysis, issue: &Issue) -> Vec<Recommendation> {
    let policies = PolicyNames::read(analysis);
    let mut found: BTreeMap<String, Recommendation> = BTreeMap::new();
    for finding in &issue.occurrences {
        let name = policies.asked(finding);
        let entry = found
            .entry(name.to_owned())
            .or_insert_with(|| Recommendation {
                name: name.to_owned(),
                update: missing_update(finding).is_some(),
                findings: 0,
                resources: BTreeMap::new(),
            });
        entry.findings += 1;
        if let Some(id) = &finding.resource_id {
            *entry.resources.entry(id.clone()).or_default() += 1;
        }
    }
    let mut found: Vec<_> = found.into_values().collect();
    found.sort_by(|a, b| {
        (b.resources.len().cmp(&a.resources.len()))
            .then_with(|| b.findings.cmp(&a.findings))
            .then_with(|| a.name.cmp(&b.name))
    });
    found
}

pub(super) fn number(row: &Value, name: &str) -> f64 {
    row.get(name).and_then(Value::as_f64).unwrap_or(0.0)
}

fn score(analysis: &ReportAnalysis) -> Option<Score> {
    let mut controls: BTreeMap<&str, Control> = BTreeMap::new();
    let mut subscriptions = BTreeSet::new();
    for row in rows(analysis, "defender_secure_score_controls") {
        let Some(name) = field(row, "displayName") else {
            continue;
        };
        if let Some(id) = field(row, "subscriptionId") {
            subscriptions.insert(normalize_arm_id(id));
        }
        let control = controls.entry(name).or_insert_with(|| Control {
            name: name.to_owned(),
            current: 0.0,
            max: 0.0,
            unhealthy: 0,
        });
        control.current += number(row, "currentScore");
        control.max += number(row, "maxScore");
        control.unhealthy += number(row, "unhealthyResources") as usize;
    }
    let mut controls: Vec<_> = controls.into_values().collect();
    controls.sort_by(|a, b| {
        b.left()
            .total_cmp(&a.left())
            .then_with(|| a.name.cmp(&b.name))
    });
    let max: f64 = controls.iter().map(|control| control.max).sum();
    (max > 0.0).then(|| Score {
        current: controls.iter().map(|control| control.current).sum(),
        max,
        subscriptions,
        controls,
    })
}

fn plans(analysis: &ReportAnalysis) -> Vec<Plan> {
    let mut plans: BTreeMap<&str, Plan> = BTreeMap::new();
    for row in rows(analysis, "defender_pricings") {
        let (Some(name), Some(id)) = (field(row, "name"), field(row, "subscriptionId")) else {
            continue;
        };
        let plan = plans.entry(name).or_insert_with(|| Plan {
            name: name.to_owned(),
            ..Plan::default()
        });
        let id = normalize_arm_id(id);
        match field(row, "pricingTier") {
            Some(tier) if tier.eq_ignore_ascii_case("free") => plan.off.insert(id),
            Some(_) => plan.on.insert(id),
            None => false,
        };
    }
    plans.into_values().collect()
}

/// Outcomes by subscription, the ones with most to answer for first.
fn outcomes<'a>(found: impl Iterator<Item = (&'a str, usize)>) -> Vec<(String, [usize; 3])> {
    let mut counts: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    for (subscription, outcome) in found {
        counts.entry(normalize_arm_id(subscription)).or_default()[outcome] += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|(ida, a), (idb, b)| b[1].cmp(&a[1]).then_with(|| ida.cmp(idb)));
    counts
}

fn benchmark(analysis: &ReportAnalysis) -> Option<Benchmark> {
    let rows = rows(analysis, "defender_compliance_controls");
    let mut sizes: BTreeMap<&str, usize> = BTreeMap::new();
    for row in rows {
        if let Some(standard) = field(row, "complianceStandard") {
            *sizes.entry(standard).or_default() += 1;
        }
    }
    let standard = sizes.into_iter().rev().max_by_key(|(_, count)| *count)?.0;
    let subscriptions = outcomes(
        rows.iter()
            .filter(|row| field(row, "complianceStandard") == Some(standard))
            .filter_map(|row| {
                let outcome = match field(row, "state")? {
                    "Passed" => 0,
                    "Failed" => 1,
                    _ => 2,
                };
                Some((field(row, "subscriptionId")?, outcome))
            }),
    );
    Some(Benchmark {
        standard: standard.to_owned(),
        subscriptions,
    })
}

fn policy(analysis: &ReportAnalysis) -> Vec<(String, [usize; 3])> {
    outcomes(rows(analysis, "policy_states").iter().filter_map(|row| {
        let outcome = match field(row, "complianceState")? {
            "Compliant" => 0,
            "NonCompliant" => 1,
            _ => 2,
        };
        Some((field(row, "subscriptionId")?, outcome))
    }))
}

/// The resource each identity belongs to, by principal id.
fn principals(analysis: &ReportAnalysis) -> BTreeMap<String, &str> {
    analysis
        .resources
        .values()
        .flat_map(|resource| {
            let own = resource
                .identity
                .as_ref()
                .and_then(|identity| field(identity, "principalId"));
            let managed = (resource.azure_type
                == "microsoft.managedidentity/userassignedidentities")
                .then(|| field(resource.properties.as_ref()?, "principalId"))
                .flatten();
            own.into_iter()
                .chain(managed)
                .map(|principal| (principal.to_lowercase(), resource.id.as_str()))
        })
        .collect()
}

fn assignments(analysis: &ReportAnalysis) -> Vec<Assignment> {
    assigned(analysis, rows(analysis, "role_assignments").iter())
}

/// Role assignments as rows of a query, or as the evidence of a finding.
pub fn assigned<'a>(
    analysis: &ReportAnalysis,
    rows_of: impl Iterator<Item = &'a Value>,
) -> Vec<Assignment> {
    let roles: BTreeMap<String, &str> = rows(analysis, "role_definitions")
        .iter()
        .filter_map(|row| Some((last_part(field(row, "id")?), field(row, "roleName")?)))
        .collect();
    let principals = principals(analysis);
    let mut found: Vec<_> = rows_of
        .filter_map(|row| {
            let principal = field(row, "principalId")?;
            let role = last_part(field(row, "roleDefinitionId")?);
            Some(Assignment {
                role: roles
                    .get(&role)
                    .map_or_else(|| role.clone(), |name| (*name).to_owned()),
                scope: normalize_arm_id(field(row, "scope").unwrap_or_default()),
                holder: principals
                    .get(&principal.to_lowercase())
                    .map(|id| (*id).to_owned()),
                principal: principal.to_owned(),
                kind: field(row, "principalType").unwrap_or_default().to_owned(),
                since: field(row, "createdOn").map(str::to_owned),
            })
        })
        .collect();
    found.sort();
    found
}

/// Advisor makes several offers for one thing, over different terms and
/// periods of past use. They replace each other, so only the best counts.
fn savings(analysis: &ReportAnalysis) -> (Vec<Saving>, usize) {
    let mut best: BTreeMap<(String, String, String, String), Saving> = BTreeMap::new();
    let mut offers = 0;
    for row in rows(analysis, "advisor_cost_recommendations") {
        let yearly = number(row, "annualSavingsAmount");
        if yearly <= 0.0 {
            continue;
        }
        offers += 1;
        let more = row.get("extendedProperties");
        let read = |name: &str| {
            more.and_then(|more| field(more, name))
                .unwrap_or_default()
                .to_owned()
        };
        let sku = Some(read("displaySKU"))
            .filter(|sku| !sku.is_empty())
            .unwrap_or_else(|| read("sku"));
        let saving = Saving {
            kind: read("reservedResourceType").to_lowercase(),
            sku,
            problem: field(row, "problem").unwrap_or_default().to_owned(),
            subscription_id: normalize_arm_id(field(row, "subscriptionId").unwrap_or_default()),
            years: read("term")
                .strip_prefix('P')
                .and_then(|term| term.strip_suffix('Y'))
                .and_then(|years| years.parse().ok()),
            yearly,
            currency: field(row, "currency").unwrap_or_default().to_owned(),
        };
        // An offer that names nothing to reserve stands for its own resource.
        let subject = if saving.kind.is_empty() {
            normalize_arm_id(field(row, "resourceId").unwrap_or_default())
        } else {
            format!("{} {} {}", saving.kind, saving.sku, read("region"))
        };
        let key = (
            saving.currency.clone(),
            saving.subscription_id.clone(),
            field(row, "recommendationTypeId")
                .unwrap_or_default()
                .to_owned(),
            subject,
        );
        match best.get_mut(&key) {
            Some(held) if held.yearly >= saving.yearly => {}
            Some(held) => *held = saving,
            None => {
                best.insert(key, saving);
            }
        }
    }
    let mut savings: Vec<_> = best.into_values().collect();
    savings.sort_by(|a, b| {
        (a.currency.cmp(&b.currency))
            .then_with(|| b.yearly.total_cmp(&a.yearly))
            .then_with(|| (&a.kind, &a.sku).cmp(&(&b.kind, &b.sku)))
            .then_with(|| a.subscription_id.cmp(&b.subscription_id))
    });
    (savings, offers)
}

fn advice(analysis: &ReportAnalysis) -> Vec<Advice> {
    let mut found: Vec<_> = rows(analysis, "advisor_cost_recommendations")
        .iter()
        .filter(|row| number(row, "annualSavingsAmount") <= 0.0)
        .filter_map(|row| {
            Some(Advice {
                problem: field(row, "problem")?.to_owned(),
                impact: field(row, "impact").map(str::to_owned),
                resource_id: normalize_arm_id(field(row, "resourceId").unwrap_or_default()),
            })
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

fn notices(analysis: &ReportAnalysis) -> Vec<Notice> {
    let mut found: BTreeMap<String, Notice> = BTreeMap::new();
    for row in rows(analysis, "service_health_events") {
        let Some(title) = field(row, "title") else {
            continue;
        };
        let tracking = field(row, "trackingId").or_else(|| field(row, "name"));
        let notice = found
            .entry(tracking.unwrap_or(title).to_owned())
            .or_insert_with(|| Notice {
                tracking_id: tracking.unwrap_or_default().to_owned(),
                title: spaced(title),
                service: row
                    .pointer("/impact/0/ImpactedService")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                kind: notice_kind(row),
                date: date_in(title)
                    .or_else(|| moment(row.get("endedAt")?).map(|at| at.date_naive())),
                subscriptions: BTreeSet::new(),
            });
        if let Some(id) = field(row, "subscriptionId") {
            notice.subscriptions.insert(normalize_arm_id(id));
        }
    }
    let mut found: Vec<_> = found.into_values().collect();
    found.sort_by(|a, b| {
        (a.date.is_none(), a.date, &a.title, &a.tracking_id).cmp(&(
            b.date.is_none(),
            b.date,
            &b.title,
            &b.tracking_id,
        ))
    });
    found
}

fn notice_kind(row: &Value) -> NoticeKind {
    let part = row
        .pointer("/properties/EventSubType")
        .and_then(Value::as_str);
    match (part, field(row, "eventType")) {
        (Some("Retirement"), _) => NoticeKind::Retirement,
        (_, Some("PlannedMaintenance")) => NoticeKind::Maintenance,
        (_, Some("SecurityAdvisory")) => NoticeKind::Security,
        (_, Some("ServiceIssue")) => NoticeKind::Outage,
        _ => NoticeKind::Advisory,
    }
}

/// Service Health counts time in ticks: tenths of a microsecond since the
/// first day of year one. Other services write it out.
pub(super) fn moment(value: &Value) -> Option<DateTime<Utc>> {
    const EPOCH: i64 = 621_355_968_000_000_000;
    const PER_SECOND: i64 = 10_000_000;
    if let Some(ticks) = value.as_i64() {
        return DateTime::from_timestamp(ticks.checked_sub(EPOCH)? / PER_SECOND, 0);
    }
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|at| at.to_utc())
}

/// The last date written out in a title, such as `by 31 January 2027`: that
/// is the deadline, where a notice names one.
fn date_in(title: &str) -> Option<NaiveDate> {
    let words: Vec<&str> = title
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .collect();
    words
        .windows(3)
        .rev()
        .find_map(|three| NaiveDate::parse_from_str(&three.join(" "), "%d %B %Y").ok())
}

#[cfg(test)]
mod tests;
