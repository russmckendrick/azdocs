//! The Findings report: what to fix first, how Microsoft's own services score
//! the estate, what is about to change, and one entry for each check with why
//! it matters and how to fix it.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};

use super::infrastructure::{bar, sentence, whole_percent};
use super::*;
use crate::labels::{AdviceLabels, RiskLabels};
use crate::model::azure_types::display_name;
use crate::model::short_name;
use crate::report::analysis::Issue;
use crate::report::figure::{Bar, Chart};
use crate::report::risk::{self, Action, Notice, NoticeKind, Recommendation};

const SEVERITIES: [&str; 4] = ["high", "medium", "low", "info"];
const BROAD_ROLES: &str = "broad_privileged_role_assignments";
pub(super) const PLANS_OFF: &str = "defender_plan_off";
/// Anything with an identity of its own is drawn as one.
const IDENTITY: &str = "microsoft.managedidentity/userassignedidentities";
const SUBSCRIPTION: &str = "microsoft.resources/subscriptions";
const DEFENDER: &str = "microsoft.security/pricings";
/// How far ahead a notice counts as soon.
const SOON_DAYS: i64 = 90;

pub(super) fn compose(pages: &mut Pages<'_>) {
    front(pages);
    if pages.everything {
        back(pages);
    }
}

pub(super) fn front(pages: &mut Pages<'_>) {
    first(pages);
    posture(pages);
    access(pages);
    coming(pages);
    every_check(pages);
    checks(pages);
    changes(pages);
}

/// Every finding by resource, and what the scores were worked out from.
pub(super) fn back(pages: &mut Pages<'_>) {
    evidence::by_resource(pages);
    evidence::defender(pages);
    evidence::benchmarks(pages);
    evidence::policy(pages);
    evidence::roles(pages);
    evidence::offers(pages);
    evidence::running(pages);
    evidence::collected(pages);
}

/// What a check means, and whether that comes from the built-in labels
/// rather than standing in for a check they do not know.
pub(super) fn guidance<'a>(pages: &Pages<'a>, issue: &Issue) -> (Option<&'a AdviceLabels>, bool) {
    let checks = &pages.branding.labels.report.checks;
    match checks.get(&issue.query_name) {
        Some(check) => (Some(check), true),
        None => (checks.get("unknown"), false),
    }
}

pub(super) fn check_name(pages: &Pages<'_>, issue: &Issue) -> String {
    let words = &pages.branding.labels.report.risk;
    match guidance(pages, issue) {
        (Some(check), true) => check.title.clone(),
        _ => fill(
            &words.own_check,
            &[("name", &readable(words, &issue.query_name))],
        ),
    }
}

/// The name a query or a benchmark goes by in Azure or in azdocs, as words.
pub(super) fn readable(labels: &RiskLabels, name: &str) -> String {
    let words: Vec<&str> = name
        .split(['_', '-', ' '])
        .map(|word| {
            labels
                .terms
                .get(&word.to_lowercase())
                .map_or(word, String::as_str)
        })
        .collect();
    sentence(&words.join(" "))
}

pub(super) fn check_anchor(index: usize) -> String {
    format!("check-{index}")
}

pub(super) fn severity_index(issue: &Issue) -> usize {
    issue.severities.iter().position(|n| *n > 0).unwrap_or(3)
}

pub(super) fn severity_color<'t>(pages: &'t Pages<'_>, index: usize) -> &'t str {
    let severity = &pages.branding.tokens.palette.severity;
    [
        &severity.high.mark,
        &severity.medium.mark,
        &severity.low.mark,
        &severity.info.mark,
    ][index.min(3)]
}

pub(super) fn severity_name<'a>(pages: &Pages<'a>, index: usize) -> &'a str {
    &pages
        .branding
        .labels
        .common
        .severity
        .get(SEVERITIES[index.min(3)])
        .label
}

pub(super) fn subscription_name<'a>(pages: &Pages<'a>, id: &'a str) -> &'a str {
    pages
        .report
        .analysis
        .subscriptions
        .get(id)
        .map_or(id, String::as_str)
}

/// Something a finding is about, as a table names it.
pub(super) struct Subject {
    pub icon: String,
    pub name: String,
    /// Its resource group, or what it is when it is in none.
    pub place: String,
}

pub(super) fn subject(pages: &Pages<'_>, id: &str) -> Subject {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    let made = |icon: &str, name: &str, place: &str| Subject {
        icon: icon.to_owned(),
        name: name.to_owned(),
        place: place.to_owned(),
    };
    if id.is_empty() || id == "/" {
        return made(SUBSCRIPTION, &words.tenant, "");
    }
    if let Some(principal) = risk::identity(id) {
        let known = pages
            .report
            .risk
            .assignments
            .iter()
            .find(|a| a.principal.eq_ignore_ascii_case(principal))
            .and_then(|a| a.holder.as_deref());
        return match known {
            Some(id) => subject(pages, id),
            None => made(
                IDENTITY,
                &fill(&words.identity, &[("id", &principal)]),
                risk::subscription_of(id).map_or("", |id| {
                    analysis.subscriptions.get(id).map_or("", String::as_str)
                }),
            ),
        };
    }
    let group = |resource: &crate::model::Resource| {
        resource
            .resource_group
            .clone()
            .unwrap_or_else(|| words.no_group.clone())
    };
    if let Some(resource) = risk::holder(analysis, id) {
        if let Some((container, namespace)) = risk::container(id) {
            let place = fill(
                &words.container_place,
                &[("namespace", &namespace), ("cluster", &resource.name)],
            );
            return made(&resource.azure_type, container, &place);
        }
        let place = match id.strip_prefix(resource.id.as_str()) {
            Some(rest) if !rest.is_empty() => {
                format!("{} · {}", rest.trim_start_matches('/'), group(resource))
            }
            _ => group(resource),
        };
        return made(&resource.azure_type, &resource.name, &place);
    }
    if let Some((_, name)) = id.split_once("/managementgroups/")
        && !name.contains('/')
    {
        return made(SUBSCRIPTION, name, &words.management_group);
    }
    if let Some(subscription) = risk::subscription_of(id) {
        let name = subscription_name(pages, subscription);
        if id == format!("/subscriptions/{subscription}") {
            return made(SUBSCRIPTION, name, &words.subscription);
        }
        if let Some((_, plan)) = id.split_once("/providers/microsoft.security/pricings/") {
            return made(DEFENDER, plan_name(pages, plan), &words.defender_plan);
        }
        let place = id
            .split_once("/resourcegroups/")
            .and_then(|(_, rest)| rest.split('/').next())
            .unwrap_or(name);
        return made(&type_of(id), short_name(id), place);
    }
    made(&type_of(id), short_name(id), "")
}

/// The type an id spells out: its provider and every other part after that.
fn type_of(id: &str) -> String {
    let Some((_, rest)) = id.rsplit_once("/providers/") else {
        return String::new();
    };
    let mut parts = rest.split('/');
    let provider = parts.next().unwrap_or_default();
    std::iter::once(provider)
        .chain(parts.step_by(2))
        .collect::<Vec<_>>()
        .join("/")
}

/// A Defender plan as people know it. Azure is not consistent about case.
pub(super) fn plan_name<'a>(pages: &Pages<'a>, name: &'a str) -> &'a str {
    pages
        .branding
        .labels
        .report
        .risk
        .plans
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map_or(name, |(_, words)| words.as_str())
}

/// `name`, or `name ×3` when there is more than one.
pub(super) fn times(pages: &Pages<'_>, name: &str, count: usize) -> String {
    if count > 1 {
        fill(
            &pages.branding.labels.report.risk.times,
            &[("name", &name), ("count", &count)],
        )
    } else {
        name.to_owned()
    }
}

/// Where everything found on a resource is listed, when this report does.
pub(super) fn found_on(pages: &Pages<'_>, id: &str) -> Option<String> {
    pages.found.get(id).map(|index| format!("affected-{index}"))
}

fn first(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let report = pages.report;
    let analysis = &report.analysis;
    let risk = &report.risk;
    let failed = analysis
        .query_runs
        .iter()
        .filter(|run| run.error.is_some())
        .count();
    let total = risk.findings();
    let mut lead = Vec::new();
    if total == 0 {
        lead.push(words.none_lead.clone());
    } else {
        lead.push(first_lead(pages));
    }
    if failed > 0 {
        lead.push(counted(&words.failed, failed));
    }
    if total == 0 {
        pages.page("first", &words.section, &words.none, &lead);
        pages.about(&words.about_first);
        return;
    }
    pages.page("first", &words.section, &words.first, &lead);
    pages.about(&words.about_first);
    actions(pages);
    pages.figure(&[by_severity(pages)]);

    let row: Vec<_> = [places(pages, 9), by_check(pages, 10)]
        .into_iter()
        .flatten()
        .collect();
    pages.figure(&row);
}

/// How much was found, by how many checks.
pub(super) fn first_lead(pages: &Pages<'_>) -> String {
    let words = &pages.branding.labels.report.risk;
    let total = pages.report.risk.findings();
    let checks = counted(&words.checks, pages.report.analysis.issues.len());
    fill(
        words.first_lead.pick(total),
        &[("count", &thousands(total)), ("checks", &checks)],
    )
}

/// How many findings of each severity a group has, worst first.
pub(super) fn places(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let risk = &pages.report.risk;
    if risk.places.is_empty() {
        return None;
    }
    let (places, cut) = pages.first(&risk.places, most);
    let left_out = risk
        .updates
        .as_ref()
        .map(|updates| counted(&words.where_updates, updates.findings));
    let notes: Vec<String> = [Some(cut), left_out]
        .into_iter()
        .flatten()
        .filter(|note| !note.is_empty())
        .collect();
    let panel = Panel::new(
        &words.places,
        Chart::Heat {
            columns: (0..4)
                .map(|index| {
                    (
                        severity_name(pages, index).to_owned(),
                        severity_color(pages, index).to_owned(),
                    )
                })
                .collect(),
            rows: places
                .iter()
                .map(|place| {
                    let name = place
                        .group
                        .as_ref()
                        .map_or(&words.no_group, |group| &group.name);
                    (name.clone(), place.severities.to_vec())
                })
                .collect(),
        },
    );
    Some(panel.note(notes.join(" ")))
}

/// How many resources each check found something on, worst check first.
pub(super) fn by_check(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let reaching: Vec<&Issue> = pages
        .report
        .analysis
        .issues
        .iter()
        .filter(|issue| !issue.resource_ids.is_empty())
        .collect();
    if reaching.is_empty() {
        return None;
    }
    let shown = &reaching[..reaching.len().min(most)];
    let panel = Panel::new(
        &words.by_check,
        Chart::Bars {
            rows: shown
                .iter()
                .map(|issue| {
                    bar(
                        &check_name(pages, issue),
                        "",
                        issue.resource_ids.len(),
                        severity_color(pages, severity_index(issue)),
                    )
                })
                .collect(),
        },
    );
    Some(if reaching.len() > shown.len() {
        panel.note(fill(
            &words.by_check_note,
            &[("shown", &shown.len()), ("total", &reaching.len())],
        ))
    } else {
        panel
    })
}

/// What to do first, each with a link to where this document says more.
pub(super) fn actions(pages: &mut Pages<'_>) {
    let items: Vec<_> = pages
        .report
        .risk
        .first
        .iter()
        .filter_map(|action| action_item(pages, *action))
        .collect();
    if !items.is_empty() {
        pages.blocks.push(Block::Actions { items });
    }
}

pub(super) fn by_severity(pages: &Pages<'_>) -> Panel {
    Panel::new(
        &pages.branding.labels.report.risk.by_severity,
        Chart::Split {
            parts: (0..4)
                .map(|index| Part {
                    label: severity_name(pages, index).to_owned(),
                    count: pages.report.risk.severities[index],
                    color: severity_color(pages, index).to_owned(),
                })
                .collect(),
        },
    )
}

/// The check an action is about, by its place among the issues.
pub(super) fn action_check(pages: &Pages<'_>, action: Action) -> Option<usize> {
    match action {
        Action::InstallUpdates => pages.report.analysis.issues.iter().position(|issue| {
            issue
                .occurrences
                .iter()
                .any(|f| risk::missing_update(f).is_some())
        }),
        Action::Check(index) => Some(index),
    }
}

pub(super) fn action_item<'a>(pages: &Pages<'a>, action: Action) -> Option<ActionItem<'a>> {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    let risk = &pages.report.risk;
    match action {
        Action::InstallUpdates => {
            let updates = risk.updates.as_ref()?;
            let index = action_check(pages, action)?;
            let busiest = updates
                .busiest
                .as_ref()
                .and_then(|(id, count)| Some((analysis.resources.get(id)?, *count)));
            let mostly = busiest.filter(|(_, count)| count * 2 > updates.findings);
            let cluster = mostly.filter(|(resource, _)| {
                resource.azure_type == "microsoft.containerservice/managedclusters"
            });
            Some(ActionItem {
                icon: mostly
                    .map_or("microsoft.compute/virtualmachines", |(resource, _)| {
                        resource.azure_type.as_str()
                    })
                    .to_owned(),
                // A cluster's packages are in its images, so installing them
                // by hand would not last.
                title: match cluster {
                    Some((resource, _)) => {
                        Cow::Owned(fill(&words.rebuild_action, &[("resource", &resource.name)]))
                    }
                    None => Cow::Borrowed(&words.update_action),
                },
                detail: match mostly {
                    Some((resource, count)) => fill(
                        &words.update_detail_busiest,
                        &[
                            ("updates", &thousands(updates.findings)),
                            ("high", &thousands(risk.severities[0])),
                            ("count", &thousands(count)),
                            ("resource", &resource.name),
                        ],
                    ),
                    None => fill(
                        &words.update_detail,
                        &[
                            ("updates", &thousands(updates.findings)),
                            ("high", &thousands(risk.severities[0])),
                        ],
                    ),
                },
                target: check_anchor(index),
            })
        }
        Action::Check(index) => {
            let issue = analysis.issues.get(index)?;
            let title = match guidance(pages, issue) {
                (Some(check), true) => Cow::Borrowed(check.action.as_str()),
                _ => Cow::Owned(check_name(pages, issue)),
            };
            let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
            for id in &issue.resource_ids {
                if let Some(resource) = risk::holder(analysis, id) {
                    *kinds.entry(&resource.azure_type).or_default() += 1;
                }
            }
            let mut kinds: Vec<_> = kinds.into_iter().collect();
            kinds.sort_by(|(ta, a), (tb, b)| b.cmp(a).then_with(|| ta.cmp(tb)));
            let resources = counted(&words.resources, issue.resource_ids.len());
            let spread = issue
                .resource_ids
                .iter()
                .filter_map(|id| risk::subscription_of(id))
                .collect::<BTreeSet<_>>()
                .len();
            Some(ActionItem {
                icon: kinds
                    .first()
                    .map_or(SUBSCRIPTION, |(azure_type, _)| *azure_type)
                    .to_owned(),
                title,
                detail: if kinds.len() > 1 {
                    let list: Vec<String> = kinds
                        .iter()
                        .map(|(azure_type, count)| times(pages, display_name(azure_type), *count))
                        .collect();
                    fill(
                        &words.action_kinds,
                        &[("resources", &resources), ("kinds", &list.join(", "))],
                    )
                } else {
                    fill(
                        &words.action_plain,
                        &[
                            ("resources", &resources),
                            (
                                "subscriptions",
                                &counted(
                                    &pages.branding.labels.report.document.scope_subscriptions,
                                    spread,
                                ),
                            ),
                        ],
                    )
                },
                target: check_anchor(index),
            })
        }
    }
}

/// One decimal at most, and none on a whole number.
pub(super) fn decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").unwrap_or(&text).to_owned()
}

fn ring(share: f64, detail: String, color: &str) -> Chart {
    Chart::Ring {
        share,
        value: format!("{}%", whole_percent(share)),
        detail,
        color: color.to_owned(),
    }
}

/// How far along the estate is by each measure that was collected.
pub(super) fn rings(pages: &Pages<'_>) -> Vec<Panel> {
    [score_ring(pages), policy_ring(pages), plans_ring(pages)]
        .into_iter()
        .flatten()
        .collect()
}

pub(super) fn score_ring(pages: &Pages<'_>) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let score = pages.report.risk.score.as_ref()?;
    let detail = fill(
        &words.points,
        &[
            ("current", &format!("{:.0}", score.current)),
            ("max", &format!("{:.0}", score.max)),
        ],
    );
    let color = &pages.branding.tokens.palette.bar;
    Some(Panel::new(
        &words.secure_score,
        ring(score.current / score.max, detail, color),
    ))
}

/// A ring for one count out of another, or none when there was nothing to
/// count.
fn part_ring(pages: &Pages<'_>, title: &str, (part, total): (usize, usize)) -> Option<Panel> {
    let detail = fill(
        &pages.branding.labels.report.risk.of,
        &[("part", &thousands(part)), ("total", &thousands(total))],
    );
    let color = &pages.branding.tokens.palette.bar;
    (total > 0).then(|| Panel::new(title, ring(part as f64 / total as f64, detail, color)))
}

pub(super) fn policy_ring(pages: &Pages<'_>) -> Option<Panel> {
    let title = &pages.branding.labels.report.risk.policy_met;
    part_ring(pages, title, pages.report.risk.policy_met())
}

pub(super) fn plans_ring(pages: &Pages<'_>) -> Option<Panel> {
    let title = &pages.branding.labels.report.risk.plans_on;
    part_ring(pages, title, pages.report.risk.plans_on())
}

fn posture(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let risk = &pages.report.risk;
    let (_, evaluated) = risk.policy_met();
    let (_, plans) = risk.plans_on();
    let mut missing = Vec::new();
    if risk.score.is_none() {
        missing.push(words.secure_score.as_str());
    }
    if evaluated == 0 {
        missing.push(&words.policy);
    }
    if plans == 0 {
        missing.push(&words.plans_on);
    }
    if risk.benchmark.is_none() {
        missing.push(&words.benchmark_data);
    }
    // Four of four missing is a page about nothing.
    if missing.len() == 4 {
        return;
    }
    let mut lead: Vec<String> = posture_lead(pages).into_iter().collect();
    if !missing.is_empty() {
        lead.push(fill(
            &words.posture_missing,
            &[("what", &missing.join(", ").to_lowercase())],
        ));
    }
    pages.page("posture", &words.section, &words.posture, &lead);
    pages.about(&words.about_posture);

    pages.figure(&rings(pages));
    if let Some(panel) = to_win(pages, 8) {
        pages.figure(&[panel]);
    }
    let row: Vec<_> = [benchmark(pages, 6), policy(pages, 6)]
        .into_iter()
        .flatten()
        .collect();
    pages.figure(&row);
}

/// Which control would raise the secure score most.
pub(super) fn posture_lead(pages: &Pages<'_>) -> Option<String> {
    let words = &pages.branding.labels.report.risk;
    let score = pages.report.risk.score.as_ref()?;
    Some(match score.controls.first().filter(|c| c.left() >= 0.05) {
        Some(control) => fill(
            &words.posture_lead,
            &[
                ("control", &control.name),
                ("points", &decimal(control.left())),
            ],
        ),
        None => words.posture_done.clone(),
    })
}

pub(super) fn to_win(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let palette = &pages.branding.tokens.palette;
    let score = pages.report.risk.score.as_ref()?;
    let open: Vec<_> = score.controls.iter().filter(|c| c.left() >= 0.05).collect();
    if open.is_empty() {
        return None;
    }
    let (shown, cut) = pages.first(&open, most);
    let covered: Vec<&str> = score
        .subscriptions
        .iter()
        .map(|id| subscription_name(pages, id))
        .collect();
    let note = fill(
        &words.to_win_note,
        &[("subscriptions", &covered.join(", "))],
    );
    let panel = Panel::new(
        &words.to_win,
        Chart::Bars {
            rows: shown
                .iter()
                .map(|control| Bar {
                    label: control.name.clone(),
                    detail: counted(&words.unhealthy, control.unhealthy),
                    value: format!("+{}", decimal(control.left())),
                    length: control.current,
                    rest: control.left(),
                    color: palette.bar.clone(),
                })
                .collect(),
        },
    );
    Some(panel.note(format!("{note} {cut}").trim().to_owned()))
}

/// How each subscription divides between three outcomes: good, bad and
/// anything else.
fn shares(
    pages: &Pages<'_>,
    title: String,
    rows: &[(String, [usize; 3])],
    legend: [&String; 3],
) -> Panel {
    let status = &pages.branding.tokens.palette.status;
    let colors = [&status.pass, &status.fail, &status.unknown];
    Panel::new(
        title,
        Chart::Stacks {
            rows: rows
                .iter()
                .map(|(id, counts)| Stack {
                    label: subscription_name(pages, id).to_owned(),
                    value: String::new(),
                    parts: counts
                        .iter()
                        .zip(colors)
                        .map(|(count, color)| (*count, color.clone()))
                        .collect(),
                })
                .collect(),
            thickness: 20.0,
            full: true,
            legend: legend
                .into_iter()
                .zip(colors)
                .map(|(name, color)| (name.clone(), color.clone()))
                .collect(),
        },
    )
}

pub(super) fn benchmark(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let benchmark = pages.report.risk.benchmark.as_ref()?;
    let (rows, cut) = pages.first(&benchmark.subscriptions, most);
    let legend = [&words.passed, &words.not_passed, &words.not_assessed];
    Some(shares(pages, readable(words, &benchmark.standard), rows, legend).note(cut))
}

pub(super) fn policy(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let policy = &pages.report.risk.policy;
    if policy.is_empty() {
        return None;
    }
    let (rows, cut) = pages.first(policy, most);
    let legend = [&words.met, &words.not_met, &words.exempt];
    Some(shares(pages, words.policy.clone(), rows, legend).note(cut))
}

/// Counts by name, busiest first.
fn tally<'n>(names: impl Iterator<Item = &'n str>) -> Vec<(&'n str, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for name in names {
        *counts.entry(name).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|(na, a), (nb, b)| b.cmp(a).then_with(|| na.cmp(nb)));
    counts
}

/// An amount as `USD 1,731`.
pub(super) fn money(currency: &str, amount: f64) -> String {
    format!("{currency} {}", thousands(amount.round().max(0.0) as usize))
        .trim()
        .to_owned()
}

fn access(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let risk = &pages.report.risk;
    if risk.assignments.is_empty() && risk.savings.is_empty() && risk.advice.is_empty() {
        return;
    }
    let mut lead: Vec<String> = access_lead(pages).into_iter().collect();
    let currencies = saved(pages);
    if let [(currency, total)] = currencies[..] {
        lead.push(fill(
            &words.savings_lead,
            &[("amount", &money(currency, total))],
        ));
    }
    pages.page("access", &words.section, &words.access, &lead);
    pages.about(&words.about_access);
    if let Some(holders) = holders(pages) {
        pages.figure(&[holders, roles(pages, 8)]);
    }
    for (currency, _) in currencies {
        pages.figure(&[savings(pages, currency, 8)]);
    }
    let table = advice_table(pages);
    pages.table(table);
}

/// How many assignments reach further than one resource group should need.
pub(super) fn access_lead(pages: &Pages<'_>) -> Option<String> {
    let words = &pages.branding.labels.report.risk;
    let issues = &pages.report.analysis.issues;
    let issue = issues.iter().find(|i| i.query_name == BROAD_ROLES)?;
    Some(counted(&words.access_lead, issue.occurrences.len()))
}

fn tallied(pages: &Pages<'_>, rows: &[(&str, usize)], names: &BTreeMap<String, String>) -> Chart {
    Chart::Bars {
        rows: rows
            .iter()
            .map(|(name, count)| {
                let name = names.get(*name).map_or(*name, String::as_str);
                bar(name, "", *count, &pages.branding.tokens.palette.bar)
            })
            .collect(),
    }
}

pub(super) fn holders(pages: &Pages<'_>) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let kinds = tally(
        pages
            .report
            .risk
            .assignments
            .iter()
            .map(|a| a.kind.as_str()),
    );
    (!kinds.is_empty())
        .then(|| Panel::new(&words.holders, tallied(pages, &kinds, &words.holder_kinds)))
}

pub(super) fn roles(pages: &Pages<'_>, most: usize) -> Panel {
    let words = &pages.branding.labels.report.risk;
    let roles = tally(
        pages
            .report
            .risk
            .assignments
            .iter()
            .map(|a| a.role.as_str()),
    );
    let (roles, cut) = pages.first(&roles, most);
    Panel::new(&words.roles, tallied(pages, roles, &BTreeMap::new())).note(cut)
}

/// What every offer together would save in a year, by currency.
pub(super) fn saved<'a>(pages: &Pages<'a>) -> Vec<(&'a str, f64)> {
    let mut totals: BTreeMap<&str, f64> = BTreeMap::new();
    for saving in &pages.report.risk.savings {
        *totals.entry(&saving.currency).or_default() += saving.yearly;
    }
    totals.into_iter().collect()
}

pub(super) fn savings(pages: &Pages<'_>, currency: &str, most: usize) -> Panel {
    let words = &pages.branding.labels.report.risk;
    let palette = &pages.branding.tokens.palette;
    let risk = &pages.report.risk;
    let offers: Vec<_> = risk
        .savings
        .iter()
        .filter(|s| s.currency == currency)
        .collect();
    let (offers, cut) = pages.first(&offers, most);
    let note = counted(&words.savings_note, risk.offers);
    Panel::new(
        &words.savings,
        Chart::Bars {
            rows: offers
                .iter()
                .map(|saving| {
                    let subscription = subscription_name(pages, &saving.subscription_id);
                    Bar {
                        label: offer_name(pages, &saving.kind, &saving.sku, &saving.problem),
                        detail: match saving.years {
                            Some(years) => fill(
                                &words.saving_detail,
                                &[
                                    ("subscription", &subscription),
                                    ("years", &counted(&words.years, years as usize)),
                                ],
                            ),
                            None => subscription.to_owned(),
                        },
                        value: money(&saving.currency, saving.yearly),
                        length: saving.yearly,
                        rest: 0.0,
                        color: palette.series.data.clone(),
                    }
                })
                .collect(),
        },
    )
    .note(format!("{note} {cut}").trim().to_owned())
}

/// What an offer would reserve, or what it says when that is not recorded.
pub(super) fn offer_name(pages: &Pages<'_>, kind: &str, sku: &str, problem: &str) -> String {
    let words = &pages.branding.labels.report.risk;
    if kind.is_empty() {
        return problem.to_owned();
    }
    let kind = words.reservations.get(kind).map_or(kind, String::as_str);
    if sku.is_empty() {
        return kind.to_owned();
    }
    // Every machine size starts with the same word.
    let sku = sku
        .strip_prefix("Standard_")
        .unwrap_or(sku)
        .replace('_', " ");
    // Some are only named after the kind they are.
    if sku.to_lowercase().starts_with(&kind.to_lowercase()) {
        return kind.to_owned();
    }
    fill(&words.saving_name, &[("kind", &kind), ("sku", &sku)])
}

pub(super) fn advice_table<'a>(pages: &Pages<'a>) -> Grid<'a> {
    let words = &pages.branding.labels.report.risk;
    Grid::new(
        &words.advice,
        &[
            (&words.column_advice, false),
            (&words.column_resource, false),
            (&words.column_impact, false),
        ],
    )
    .rows(pages.report.risk.advice.iter().map(|advice| {
        vec![
            Field::text(advice.problem.as_str()),
            named(pages, &advice.resource_id),
            Field::text(advice.impact.as_deref().unwrap_or("–")),
        ]
    }))
}

/// What a finding is about, over where it is, linked to the rest that was
/// found on it.
pub(super) fn named<'a>(pages: &Pages<'a>, id: &str) -> Field<'a> {
    let subject = subject(pages, id);
    let field = Field::icon(&subject.icon, subject.name).to(found_on(pages, id));
    if subject.place.is_empty() {
        field
    } else {
        field.over(subject.place)
    }
}

/// The day the snapshot was taken, which is what `soon` and `passed` are
/// measured from; never the day of the export.
pub(super) fn snapshot_day(pages: &Pages<'_>) -> Option<NaiveDate> {
    chrono::DateTime::parse_from_rfc3339(&pages.report.created_at)
        .ok()
        .map(|at| at.to_utc().date_naive())
}

fn notice_kind<'a>(pages: &Pages<'a>, kind: NoticeKind) -> &'a str {
    let words = &pages.branding.labels.report.risk;
    match kind {
        NoticeKind::Retirement => &words.retirement,
        NoticeKind::Maintenance => &words.maintenance,
        NoticeKind::Security => &words.security,
        NoticeKind::Outage => &words.outage,
        NoticeKind::Advisory => &words.advisory,
    }
}

/// Whether what a notice warns of had happened by the day of the snapshot.
pub(super) fn has_passed(notice: &Notice, today: NaiveDate) -> bool {
    notice.date.is_some_and(|date| date < today)
}

/// How many notices are open, and how many of them are close.
pub(super) fn coming_lead(pages: &Pages<'_>, today: NaiveDate) -> Vec<String> {
    let words = &pages.branding.labels.report.risk;
    let notices = &pages.report.risk.notices;
    let soon = notices
        .iter()
        .filter_map(|notice| notice.date)
        .filter(|date| (0..=SOON_DAYS).contains(&(*date - today).num_days()))
        .count();
    let mut lead = vec![counted(&words.coming_lead, notices.len())];
    if soon > 0 {
        lead.push(counted(&words.coming_soon, soon));
    }
    lead
}

/// Notices still to come, over the twelve months from the snapshot.
pub(super) fn by_month(pages: &Pages<'_>, today: NaiveDate) -> Option<Panel> {
    let words = &pages.branding.labels.report.risk;
    let month_of = |date: NaiveDate| {
        i64::from(date.year() - today.year()) * 12 + i64::from(date.month())
            - i64::from(today.month())
    };
    let mut months: Vec<(String, usize)> = (0..12_u32)
        .filter_map(|ahead| {
            today
                .with_day(1)?
                .checked_add_months(chrono::Months::new(ahead))
        })
        .map(|month| (month.format(&words.month).to_string(), 0))
        .collect();
    let mut later = 0;
    for date in pages
        .report
        .risk
        .notices
        .iter()
        .filter(|notice| !has_passed(notice, today))
        .filter_map(|notice| notice.date)
    {
        match usize::try_from(month_of(date))
            .ok()
            .and_then(|at| months.get_mut(at))
        {
            Some(month) => month.1 += 1,
            None => later += 1,
        }
    }
    if later > 0 {
        months.push((words.later.clone(), later));
    }
    months.iter().any(|(_, count)| *count > 0).then(|| {
        Panel::new(
            &words.by_month,
            Chart::Columns {
                columns: months,
                color: pages.branding.tokens.palette.bar.clone(),
            },
        )
    })
}

fn coming(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let document = &pages.branding.labels.report.document;
    let notices = &pages.report.risk.notices;
    let Some(today) = snapshot_day(pages) else {
        return;
    };
    if notices.is_empty() {
        return;
    }
    let lead = coming_lead(pages, today);
    pages.page("coming", &words.section, &words.coming, &lead);
    pages.about(&words.about_coming);

    let (passed, open): (Vec<&Notice>, Vec<&Notice>) =
        notices.iter().partition(|n| has_passed(n, today));
    if let Some(panel) = by_month(pages, today) {
        pages.figure(&[panel]);
    }
    let row = |notice: &&'_ Notice| {
        let kind = notice_kind(pages, notice.kind);
        let about: Vec<&str> = [
            notice.service.as_deref().unwrap_or_default(),
            notice.tracking_id.as_str(),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
        vec![
            Field::text(match notice.date {
                Some(date) => date.format(&document.date).to_string(),
                None => words.undated.clone(),
            }),
            Field::text(notice.title.clone()).over(about.join(" · ")),
            Field::text(kind),
        ]
    };
    let columns = [
        (words.column_date.as_str(), false),
        (words.column_change.as_str(), false),
        (words.column_type.as_str(), false),
    ];
    let upcoming = open.iter().map(row).collect::<Vec<_>>();
    let gone = passed.iter().map(row).collect::<Vec<_>>();
    pages.table(
        Grid::new(&words.upcoming, &columns)
            .inventory()
            .rows(upcoming),
    );
    pages.table(
        Grid::new(&words.passed_dates, &columns)
            .inventory()
            .note(words.passed_note.as_str())
            .rows(gone),
    );
}

/// How many checks ran to the end. Snapshots from before provenance do not say
/// which queries were checks.
pub(super) fn checks_ran(pages: &Pages<'_>) -> Option<usize> {
    let analysis = &pages.report.analysis;
    let ran = analysis
        .query_runs
        .iter()
        .filter(|run| {
            run.error.is_none()
                && run
                    .provenance
                    .as_ref()
                    .is_some_and(|provenance| provenance.kind == "finding")
        })
        .count();
    (ran >= analysis.issues.len()).then_some(ran)
}

fn every_check(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    if analysis.issues.is_empty() {
        return;
    }
    let found = analysis.issues.len();
    let lead = if let Some(ran) = checks_ran(pages) {
        fill(
            &words.every_check_lead,
            &[("ran", &counted(&words.checks, ran)), ("found", &found)],
        )
    } else {
        fill(
            &words.every_check_plain,
            &[("found", &counted(&words.checks, found))],
        )
    };
    pages.page("checks", &words.section, &words.every_check, &[lead]);
    pages.about(&words.about_every_check);
    let rows: Vec<_> = analysis
        .issues
        .iter()
        .enumerate()
        .map(|(index, issue)| {
            let severity = severity_index(issue);
            vec![
                Field::dot(severity_color(pages, severity), check_name(pages, issue))
                    .to(Some(check_anchor(index))),
                Field::text(severity_name(pages, severity)),
                Field::number(issue.occurrences.len()),
                // Nothing to name is not the same as nothing affected.
                if issue.resource_ids.is_empty() {
                    Field::text("–")
                } else {
                    Field::number(issue.resource_ids.len())
                },
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            "",
            &[
                (&words.column_check, false),
                (&words.column_severity, false),
                (&words.column_count, true),
                (&words.column_affected, true),
            ],
        )
        .complete()
        .rows(rows),
    );
}

fn checks(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    for (severity, slug) in SEVERITIES.into_iter().enumerate() {
        let here: Vec<(usize, &Issue)> = analysis
            .issues
            .iter()
            .enumerate()
            .filter(|(_, issue)| severity_index(issue) == severity)
            .collect();
        if here.is_empty() {
            continue;
        }
        let findings: usize = here.iter().map(|(_, issue)| issue.occurrences.len()).sum();
        let lead = fill(
            &words.severity_lead,
            &[
                ("findings", &counted(&words.findings, findings)),
                ("checks", &counted(&words.checks, here.len())),
            ],
        );
        let title = fill(
            &words.severity_title,
            &[("severity", &severity_name(pages, severity))],
        );
        pages.page(
            format!("severity-{slug}"),
            &words.section,
            &title,
            std::slice::from_ref(&lead),
        );
        pages.about(lead);
        for (index, issue) in here {
            check(pages, index, issue);
        }
    }
}

/// Steps as the labels write them: one sentence each.
fn steps(text: &str) -> Vec<&str> {
    text.split_inclusive(". ")
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .collect()
}

fn check<'a>(pages: &mut Pages<'a>, index: usize, issue: &'a Issue) {
    let words = &pages.branding.labels.report.risk;
    let (Some(guidance), _) = guidance(pages, issue) else {
        return;
    };
    let severity = severity_index(issue);
    let findings = counted(&words.findings, issue.occurrences.len());
    let lead = if issue.resource_ids.is_empty() {
        fill(
            &words.check_lead_estate,
            &[
                ("severity", &severity_name(pages, severity)),
                ("findings", &findings),
            ],
        )
    } else {
        fill(
            &words.check_lead,
            &[
                ("severity", &severity_name(pages, severity)),
                ("findings", &findings),
                (
                    "affected",
                    &counted(&words.affected, issue.resource_ids.len()),
                ),
            ],
        )
    };
    pages.blocks.push(Block::Check {
        id: check_anchor(index),
        color: severity_color(pages, severity).to_owned(),
        title: Cow::Owned(check_name(pages, issue)),
        lead: emphasised(&lead),
        why_title: Cow::Borrowed(&words.why),
        why: Cow::Borrowed(&guidance.why),
        fix_title: Cow::Borrowed(&words.fix),
        steps: steps(&guidance.fix),
        source: guidance.source.starts_with("https://").then(|| SourceLink {
            title: Cow::Borrowed(&words.guidance),
            url: Cow::Borrowed(&guidance.source),
        }),
    });
    if risk::passes_on_verdicts(issue) {
        asks(pages, issue);
        return;
    }
    let table = match issue.query_name.as_str() {
        PLANS_OFF => plans_off(pages),
        BROAD_ROLES => broad_roles(pages, issue),
        _ => affected(pages, issue),
    };
    pages.table(table);
}

/// Updates missing from exactly the same places, as one entry: an image has
/// many packages, and listing where it runs for each would hide the rest.
pub(super) fn together<'r>(
    words: &str,
    asked: &'r [Recommendation],
) -> Vec<(String, usize, &'r Recommendation)> {
    let mut entries: Vec<(Vec<&str>, usize, &Recommendation)> = Vec::new();
    for asked in asked {
        let same = entries.iter_mut().find(|(_, _, first)| {
            asked.update && first.update && first.resources == asked.resources
        });
        match same {
            Some((names, findings, _)) => {
                names.push(&asked.name);
                *findings += asked.findings;
            }
            None => entries.push((vec![&asked.name], asked.findings, asked)),
        }
    }
    entries
        .into_iter()
        .map(|(names, findings, first)| {
            let name = if first.update {
                let packages: Vec<&str> = names
                    .into_iter()
                    .map(|name| risk::package(name).unwrap_or(name))
                    .collect();
                fill(words, &[("updates", &packages.join(", "))])
            } else {
                first.name.clone()
            };
            (name, findings, first)
        })
        .collect()
}

/// What a check that passes on verdicts asks for, and of what.
fn asks<'a>(pages: &mut Pages<'a>, issue: &'a Issue) {
    let words = &pages.branding.labels.report.risk;
    let color = severity_color(pages, severity_index(issue)).to_owned();
    let asked = risk::recommendations(&pages.report.analysis, issue);
    let (updates, others): (Vec<&Recommendation>, Vec<&Recommendation>) =
        asked.iter().partition(|r| r.update);
    let missing: usize = updates.iter().map(|r| r.findings).sum();
    if !others.is_empty() {
        let (shown, mut cut) = pages.first(&others, 8);
        if pages.everything && !cut.is_empty() {
            cut = fill(
                &words.asks_first,
                &[("shown", &shown.len()), ("total", &others.len())],
            );
        }
        let note = if missing > 0 {
            counted(&words.asks_updates, missing)
        } else {
            String::new()
        };
        pages.figure(&[Panel::new(
            &words.asks_most,
            Chart::Bars {
                rows: shown
                    .iter()
                    .map(|r| bar(&r.name, "", r.resources.len(), &color))
                    .collect(),
            },
        )
        .note(format!("{note} {cut}").trim().to_owned())]);
    }
    if pages.everything {
        let rows: Vec<_> = together(&words.asks_together, &asked)
            .into_iter()
            .map(|(name, findings, asked)| {
                let mut on: Vec<(String, usize)> = asked
                    .resources
                    .iter()
                    .map(|(id, count)| (subject(pages, id).name, *count))
                    .collect();
                on.sort();
                vec![
                    Field::text(name),
                    Field::number(findings),
                    Field::text(
                        on.iter()
                            .map(|(name, count)| times(pages, name, *count))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                ]
            })
            .collect();
        pages.table(
            Grid::new(
                &words.asks_table,
                &[
                    (&words.column_ask, false),
                    (&words.column_count, true),
                    (&words.column_on, false),
                ],
            )
            .rows(rows),
        );
        return;
    }
    let mut busiest: BTreeMap<&str, usize> = BTreeMap::new();
    for id in issue
        .occurrences
        .iter()
        .filter_map(|f| f.resource_id.as_deref())
    {
        // Containers count towards the cluster they run on.
        let id = risk::holder(&pages.report.analysis, id).map_or(id, |r| r.id.as_str());
        *busiest.entry(id).or_default() += 1;
    }
    let mut busiest: Vec<_> = busiest.into_iter().collect();
    busiest.sort_by(|(ia, a), (ib, b)| b.cmp(a).then_with(|| ia.cmp(ib)));
    let rows: Vec<_> = busiest
        .into_iter()
        .map(|(id, count)| {
            vec![
                named(pages, id),
                Field::text(
                    risk::subscription_of(id)
                        .map_or("–", |id| subscription_name(pages, id))
                        .to_owned(),
                ),
                Field::number(count),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.asks_where,
            &[
                (&words.column_resource, false),
                (&words.column_subscription, false),
                (&words.column_count, true),
            ],
        )
        .rows(rows),
    );
}

fn plans_off<'a>(pages: &Pages<'a>) -> Grid<'a> {
    let words = &pages.branding.labels.report.risk;
    Grid::new(
        &words.plan_table,
        &[(&words.column_plan, false), (&words.column_off_in, false)],
    )
    .complete()
    .rows(
        pages
            .report
            .risk
            .plans
            .iter()
            .filter(|plan| !plan.off.is_empty())
            .map(|plan| {
                vec![
                    Field::text(plan_name(pages, &plan.name)),
                    Field::text(subscriptions(pages, &plan.off)),
                ]
            }),
    )
}

pub(super) fn subscriptions(pages: &Pages<'_>, ids: &BTreeSet<String>) -> String {
    let mut names: Vec<&str> = ids.iter().map(|id| subscription_name(pages, id)).collect();
    names.sort_unstable();
    names.join(", ")
}

fn broad_roles<'a>(pages: &Pages<'a>, issue: &Issue) -> Grid<'a> {
    let words = &pages.branding.labels.report.risk;
    let held = risk::assigned(
        &pages.report.analysis,
        issue.occurrences.iter().filter_map(|f| f.detail.as_ref()),
    );
    Grid::new(&words.role_table, &evidence::role_columns(words))
        .rows(held.iter().map(|held| evidence::role_row(pages, held)))
}

/// What a check found and where. The same thing found again on one resource
/// is counted rather than repeated.
fn affected<'a>(pages: &Pages<'a>, issue: &'a Issue) -> Grid<'a> {
    let words = &pages.branding.labels.report.risk;
    // Saying what was found only helps where the check finds several things
    // on one resource, or something that is not a resource at all.
    let explain = issue.occurrences.len() > issue.resource_ids.len();
    let mut columns = vec![
        (words.column_resource.as_str(), false),
        (words.column_subscription.as_str(), false),
    ];
    if explain {
        columns.push((&words.column_found, false));
    }
    let analysis = &pages.report.analysis;
    let mut found: BTreeMap<String, (usize, Vec<Field<'a>>, &'a str)> = BTreeMap::new();
    for finding in &issue.occurrences {
        let id = finding.resource_id.as_deref();
        // A finding about no resource still says which subscription.
        let recorded = finding
            .detail
            .as_ref()
            .and_then(|detail| detail.get("subscriptionId"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_lowercase);
        let subscription = id
            .and_then(risk::subscription_of)
            .map(str::to_owned)
            .or(recorded)
            .and_then(|id| analysis.subscriptions.get(&id));
        let field = match id {
            Some(id) => named(pages, id),
            None => Field::text("–"),
        };
        let order = format!(
            "{}\n{}\n{}",
            field.text.to_lowercase(),
            id.unwrap_or_default(),
            finding.title
        );
        found
            .entry(order)
            .or_insert_with(|| {
                let subscription = subscription.map_or("–", String::as_str);
                (0, vec![field, Field::text(subscription)], &finding.title)
            })
            .0 += 1;
    }
    let rows = found.into_values().map(|(count, mut row, title)| {
        if explain {
            row.push(Field::text(times(pages, title, count)));
        }
        row
    });
    Grid::new(&words.affected_table, &columns).rows(rows.collect::<Vec<_>>())
}

/// What a check is called when only the name of its query is known.
fn query_title(pages: &Pages<'_>, query: &str) -> String {
    let labels = &pages.branding.labels.report;
    labels.checks.get(query).map_or_else(
        || {
            let name = readable(&labels.risk, query);
            fill(&labels.risk.own_check, &[("name", &name)])
        },
        |check| check.title.clone(),
    )
}

/// Findings that are new and that have gone since the snapshot before, by
/// check, most new first.
pub(super) fn changed_checks(pages: &Pages<'_>) -> Vec<(String, usize, usize)> {
    let Some(diff) = &pages.report.changes else {
        return Vec::new();
    };
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for finding in &diff.findings.added {
        counts.entry(&finding.query_name).or_default().0 += 1;
    }
    for finding in &diff.findings.resolved {
        counts.entry(&finding.query_name).or_default().1 += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|(na, a), (nb, b)| b.cmp(a).then_with(|| na.cmp(nb)));
    counts
        .into_iter()
        .map(|(query, (new, gone))| (query_title(pages, query), new, gone))
        .collect()
}

fn changes(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels;
    let words = &labels.report.risk;
    let Some(diff) = &pages.report.changes else {
        return;
    };
    let date = dated(&diff.base.created_at, &labels.report.document.date);
    let (new, gone) = (&diff.findings.added, &diff.findings.resolved);
    let still = new.is_empty() && gone.is_empty();
    pages.page(
        "finding-changes",
        &words.section,
        &words.changes,
        &[fill(
            if still {
                &words.changes_none
            } else {
                &words.changes_lead
            },
            &[("date", &date)],
        )],
    );
    pages.about(&words.about_changes);
    if still {
        return;
    }
    pages.statistics(vec![
        (thousands(new.len()), &words.changes_new),
        (thousands(gone.len()), &words.changes_gone),
    ]);
    let counts = changed_checks(pages);
    pages.table(
        Grid::new(
            &words.changes_table,
            &[
                (&words.column_check, false),
                (&words.column_new, true),
                (&words.column_gone, true),
            ],
        )
        .complete()
        .rows(counts.into_iter().map(|(name, new, gone)| {
            vec![Field::text(name), Field::number(new), Field::number(gone)]
        })),
    );
    if !pages.everything {
        return;
    }
    for (heading, findings) in [(&words.new_table, new), (&words.gone_table, gone)] {
        let rows: Vec<_> = findings
            .iter()
            .map(|finding| {
                vec![
                    match &finding.resource_id {
                        Some(id) => named(pages, id),
                        None => Field::text("–"),
                    },
                    Field::text(query_title(pages, &finding.query_name))
                        .over(finding.title.clone()),
                ]
            })
            .collect();
        pages.table(
            Grid::new(
                heading,
                &[
                    (&words.column_resource, false),
                    (&words.column_found, false),
                ],
            )
            .rows(rows),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_steps_split_at_sentences_and_not_inside_a_version() {
        assert_eq!(
            steps("Set the minimum to TLS 1.2. Test each app."),
            ["Set the minimum to TLS 1.2.", "Test each app."]
        );
    }

    #[test]
    fn unit_type_of_reads_the_type_an_id_spells_out() {
        let id = "/subscriptions/s/resourcegroups/g/providers/microsoft.sql/servers/a/databases/b";

        assert_eq!(type_of(id), "microsoft.sql/servers/databases");
        assert_eq!(type_of("/subscriptions/s"), "");
    }

    #[test]
    fn unit_decimal_drops_a_part_that_is_nothing() {
        assert_eq!(decimal(12.0), "12");
        assert_eq!(decimal(7.33), "7.3");
    }

    #[test]
    fn unit_together_joins_updates_only_where_they_are_on_the_same_things() {
        let asked = |name: &str, update: bool, ids: &[&str]| Recommendation {
            name: name.to_owned(),
            update,
            findings: ids.len(),
            resources: ids.iter().map(|id| ((*id).to_owned(), 1)).collect(),
        };
        let all = [
            asked("Update curl", true, &["a", "b"]),
            asked("Enable logs", false, &["a", "b"]),
            asked("Update zlib", true, &["a", "b"]),
            asked("Update perl", true, &["a"]),
        ];

        let entries: Vec<_> = together("Update {updates}", &all)
            .into_iter()
            .map(|(name, findings, _)| (name, findings))
            .collect();

        assert_eq!(
            entries,
            [
                ("Update curl, zlib".to_owned(), 4),
                ("Enable logs".to_owned(), 2),
                ("Update perl".to_owned(), 1),
            ]
        );
    }

    #[test]
    fn unit_every_check_in_the_query_pack_has_guidance() {
        let checks = crate::labels::Labels::default().report.checks;

        for check in crate::querypack::QueryPack::builtin().unwrap().all() {
            if check.kind == crate::querypack::QueryKind::Finding {
                assert!(checks.contains_key(&check.name), "{}", check.name);
            }
        }
        for (name, check) in &checks {
            assert!(!steps(&check.fix).is_empty(), "{name}");
        }
    }
}
