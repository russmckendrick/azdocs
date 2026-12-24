//! The back of a full Findings report: every finding by resource, then what
//! the findings and scores in front of it were worked out from.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::findings::{
    check_anchor, check_name, found_on, money, named, offer_name, plan_name, readable,
    severity_name, subject, subscription_name, subscriptions, times,
};
use super::*;
use crate::labels::RiskLabels;
use crate::model::azure_types::display_name;
use crate::model::{normalize_arm_id, short_name};
use crate::report::risk::{self, Assignment, PlaceGroup, PolicyNames, field, rows};

/// Lists too long for paper that say little about this estate: what
/// Microsoft defines, and the results its control scores already sum up.
const TOO_LONG: [&str; 4] = [
    "policy_definitions",
    "policy_initiatives",
    "role_definitions",
    "defender_compliance_assessments",
];

/// Everything found on each resource, grouped as the estate is.
pub(super) fn by_resource(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    let mut places: BTreeMap<Option<PlaceGroup>, Vec<&str>> = BTreeMap::new();
    for id in pages.found.keys() {
        places
            .entry(risk::place(analysis, id))
            .or_default()
            .push(id);
    }
    if places.is_empty() {
        return;
    }
    pages.page(
        "by-resource",
        pages.back(&words.detail_section),
        &words.by_resource,
        std::slice::from_ref(&words.by_resource_lead),
    );
    pages.about(&words.about_by_resource);
    let policies = PolicyNames::read(analysis);
    for (place, ids) in places {
        let mut subjects: Vec<_> = ids.into_iter().map(|id| (subject(pages, id), id)).collect();
        subjects.sort_by(|(a, ia), (b, ib)| (&a.name, ia).cmp(&(&b.name, ib)));
        pages.blocks.push(Block::Picture {
            id: String::new(),
            title: Cow::Owned(match &place {
                Some(place) => place.name.clone(),
                None => words.no_group.clone(),
            }),
            lead: match &place {
                Some(place) => {
                    Cow::Owned(subscription_name(pages, &place.subscription_id).to_owned())
                }
                None => Cow::Borrowed(""),
            },
            note: String::new(),
            slug: None,
        });
        for (subject, id) in subjects {
            let mut found = 0;
            let mut updates: BTreeMap<&str, usize> = BTreeMap::new();
            // Verdicts by severity: what is asked, how often and by which
            // check.
            let mut asked: [BTreeMap<String, (usize, Option<usize>)>; 4] = Default::default();
            for (index, issue) in analysis.issues.iter().enumerate() {
                if !issue.resource_ids.contains(id) {
                    continue;
                }
                let passed_on = risk::passes_on_verdicts(issue);
                for finding in issue
                    .occurrences
                    .iter()
                    .filter(|finding| finding.resource_id.as_deref() == Some(id))
                {
                    found += 1;
                    if let Some(package) = risk::missing_update(finding) {
                        *updates.entry(package).or_default() += 1;
                        continue;
                    }
                    let (text, check) = if passed_on {
                        (policies.asked(finding).to_owned(), None)
                    } else {
                        (check_name(pages, issue), Some(index))
                    };
                    asked[risk::slot(finding.severity)]
                        .entry(text)
                        .or_insert((0, check))
                        .0 += 1;
                }
            }
            let mut wide: Vec<RecordValue> = asked
                .into_iter()
                .enumerate()
                .filter(|(_, asked)| !asked.is_empty())
                .map(|(severity, asked)| RecordValue {
                    label: severity_name(pages, severity).to_owned(),
                    values: asked
                        .into_iter()
                        .map(|(text, (count, check))| RecordText {
                            text: times(pages, &text, count),
                            target: check.map(check_anchor),
                        })
                        .collect(),
                })
                .collect();
            if !updates.is_empty() {
                wide.push(RecordValue {
                    label: words.missing_updates.clone(),
                    values: updates
                        .into_iter()
                        .map(|(package, count)| RecordText {
                            text: times(pages, package, count),
                            target: None,
                        })
                        .collect(),
                });
            }
            // A name alone could be taken for a stored resource that shares it.
            if id.contains("/resourcegroups/")
                && id.contains("/providers/")
                && risk::holder(analysis, id).is_none()
            {
                wide.push(RecordValue {
                    label: pages
                        .branding
                        .labels
                        .report
                        .infrastructure
                        .elsewhere
                        .clone(),
                    values: vec![RecordText {
                        text: id.to_owned(),
                        target: None,
                    }],
                });
            }
            let mut detail = Vec::new();
            // The heading over it names the group already.
            let group = place.as_ref().map_or("", |place| place.name.as_str());
            if !subject.place.is_empty() && !subject.place.eq_ignore_ascii_case(group) {
                detail.push(subject.place);
            } else if let Some(resource) = analysis.resources.get(id) {
                detail.push(display_name(&resource.azure_type).to_owned());
            }
            detail.push(counted(&words.findings, found));
            pages.blocks.push(Block::Record {
                id: found_on(pages, id).unwrap_or_default(),
                icon: subject.icon,
                name: Cow::Owned(subject.name),
                detail: detail.join(" · "),
                settings: Vec::new(),
                wide,
            });
        }
    }
}

/// Names of the subscriptions in `ids`, or a dash.
fn within(pages: &Pages<'_>, ids: &BTreeSet<String>) -> String {
    if ids.is_empty() {
        "–".to_owned()
    } else {
        subscriptions(pages, ids)
    }
}

fn two_decimals(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(super) fn defender(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    let controls = rows(analysis, "defender_secure_score_controls");
    let assessments = rows(analysis, "defender_assessments");
    let plans = &pages.report.risk.plans;
    if controls.is_empty() && assessments.is_empty() && plans.is_empty() {
        return;
    }
    pages.page(
        "defender",
        pages.back(&words.detail_section),
        &words.score_page,
        std::slice::from_ref(&words.score_page_lead),
    );
    pages.about(&words.about_score_page);

    let mut scored: Vec<_> = controls
        .iter()
        .map(|row| {
            (
                field(row, "displayName").unwrap_or("–"),
                normalize_arm_id(field(row, "subscriptionId").unwrap_or_default()),
                row,
            )
        })
        .collect();
    scored.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let scored: Vec<_> = scored
        .into_iter()
        .map(|(name, subscription, row)| {
            vec![
                Field::text(name),
                Field::text(subscription_name(pages, &subscription).to_owned()),
                Field::text(two_decimals(risk::number(row, "currentScore"))),
                Field::text(two_decimals(risk::number(row, "maxScore"))),
                Field::number(risk::number(row, "unhealthyResources") as usize),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.control_table,
            &[
                (&words.column_control, false),
                (&words.column_subscription, false),
                (&words.column_score, true),
                (&words.column_max, true),
                (&words.column_unhealthy, true),
            ],
        )
        .rows(scored),
    );

    let covered: Vec<_> = plans
        .iter()
        .map(|plan| {
            vec![
                Field::text(plan_name(pages, &plan.name)),
                Field::text(within(pages, &plan.on)),
                Field::text(within(pages, &plan.off)),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.plan_table_full,
            &[
                (&words.column_plan, false),
                (&words.column_on_in, false),
                (&words.column_off_in, false),
            ],
        )
        .rows(covered),
    );

    // Unhealthy, healthy, not applicable.
    let mut asked: BTreeMap<(&str, &str), [usize; 3]> = BTreeMap::new();
    for row in assessments {
        let Some(name) = field(row, "displayName") else {
            continue;
        };
        let state = match field(row, "state") {
            Some("Unhealthy") => 0,
            Some("Healthy") => 1,
            _ => 2,
        };
        asked
            .entry((name, field(row, "severity").unwrap_or_default()))
            .or_default()[state] += 1;
    }
    let rank = |severity: &str| match severity {
        "High" => 0,
        "Medium" => 1,
        "Low" => 2,
        _ => 3,
    };
    let mut asked: Vec<_> = asked.into_iter().collect();
    asked.sort_by(|((na, sa), a), ((nb, sb), b)| {
        (a[0] == 0, rank(sa), std::cmp::Reverse(a[0]), na).cmp(&(
            b[0] == 0,
            rank(sb),
            std::cmp::Reverse(b[0]),
            nb,
        ))
    });
    let asked: Vec<_> = asked
        .into_iter()
        .map(|((name, severity), [unhealthy, healthy, other])| {
            vec![
                Field::dot(super::findings::severity_color(pages, rank(severity)), name),
                Field::text(severity_name(pages, rank(severity))),
                Field::number(unhealthy),
                Field::number(healthy),
                Field::number(other),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.defender_table,
            &[
                (&words.column_ask, false),
                (&words.column_severity, false),
                (&words.column_unhealthy, true),
                (&words.column_healthy, true),
                (&words.column_not_applicable, true),
            ],
        )
        .note(words.defender_table_note.as_str())
        .rows(asked),
    );
}

pub(super) fn benchmarks(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    #[derive(Default)]
    struct Control {
        description: String,
        /// Subscriptions: passed, failed, not assessed.
        results: [BTreeSet<String>; 3],
    }
    let mut standards: BTreeMap<&str, BTreeMap<Vec<Part>, Control>> = BTreeMap::new();
    for row in rows(&pages.report.analysis, "defender_compliance_controls") {
        let (Some(standard), Some(name)) = (
            field(row, "complianceStandard"),
            field(row, "complianceControl"),
        ) else {
            continue;
        };
        let control = standards
            .entry(standard)
            .or_default()
            .entry(in_order(name))
            .or_default();
        control.description = risk::spaced(field(row, "description").unwrap_or_default());
        let result = match field(row, "state") {
            Some("Passed") => 0,
            Some("Failed") => 1,
            _ => 2,
        };
        control.results[result].insert(normalize_arm_id(
            field(row, "subscriptionId").unwrap_or_default(),
        ));
    }
    if standards.is_empty() {
        return;
    }
    pages.page(
        "benchmarks",
        pages.back(&words.detail_section),
        &words.benchmark_page,
        std::slice::from_ref(&words.benchmark_page_lead),
    );
    pages.about(&words.about_benchmark_page);
    for (standard, controls) in standards {
        pages.blocks.push(Block::Picture {
            id: String::new(),
            title: Cow::Owned(readable(words, standard)),
            lead: Cow::Borrowed(""),
            note: String::new(),
            slug: None,
        });
        let rows: Vec<_> = controls
            .into_iter()
            .map(|(name, control)| {
                let mut row = vec![
                    Field::text(name.into_iter().map(Part::into_text).collect::<String>())
                        .over(control.description),
                ];
                row.extend(
                    control
                        .results
                        .iter()
                        .map(|ids| Field::text(within(pages, ids))),
                );
                row
            })
            .collect();
        pages.table(
            Grid::new(
                "",
                &[
                    (&words.column_control, false),
                    (&words.column_passed_in, false),
                    (&words.column_failed_in, false),
                    (&words.column_not_in, false),
                ],
            )
            .rows(rows),
        );
    }
}

/// A piece of a control's number, so `NS.10` comes after `NS.2`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Text(String),
}

impl Part {
    fn into_text(self) -> String {
        match self {
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text,
        }
    }
}

fn in_order(name: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let (piece, after) = rest.split_at(end);
        rest = after;
        // A leading zero is part of the name, so it stays as text.
        let number = (digits && !(piece.len() > 1 && piece.starts_with('0')))
            .then(|| piece.parse().ok())
            .flatten();
        parts.push(number.map_or_else(|| Part::Text(piece.to_owned()), Part::Number));
    }
    parts
}

pub(super) fn policy(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let document = &pages.branding.labels.report.document;
    let analysis = &pages.report.analysis;
    let states = rows(analysis, "policy_states");
    let assignments = rows(analysis, "policy_assignments");
    let exemptions = rows(analysis, "policy_exemptions");
    if states.is_empty() && assignments.is_empty() && exemptions.is_empty() {
        return;
    }
    let names = &pages.branding.labels.report.checks;
    let check = names
        .get("policy_non_compliant")
        .map_or("", |check| check.title.as_str());
    pages.page(
        "policy",
        pages.back(&words.detail_section),
        &words.policy_page,
        &[fill(&words.policy_page_lead, &[("check", &check)])],
    );
    pages.about(&words.about_policy_page);

    let policies = PolicyNames::read(analysis);
    let mut checked: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    for row in states {
        let Some(id) = field(row, "policyDefinitionId") else {
            continue;
        };
        let state = match field(row, "complianceState") {
            Some("Compliant") => 0,
            Some("NonCompliant") => 1,
            _ => 2,
        };
        checked
            .entry(policies.get(id).unwrap_or_else(|| short_name(id)))
            .or_default()[state] += 1;
    }
    let mut checked: Vec<_> = checked.into_iter().collect();
    checked.sort_by(|(na, a), (nb, b)| b[1].cmp(&a[1]).then_with(|| na.cmp(nb)));
    pages.table(
        Grid::new(
            &words.policy_table,
            &[
                (&words.column_policy, false),
                (&words.column_not_met, true),
                (&words.column_met, true),
                (&words.column_exempt, true),
            ],
        )
        .rows(checked.into_iter().map(|(name, [met, not, other])| {
            vec![
                Field::text(name),
                Field::number(not),
                Field::number(met),
                Field::number(other),
            ]
        })),
    );

    let mut assigned: Vec<_> = assignments
        .iter()
        .map(|row| {
            let scope = normalize_arm_id(field(row, "scope").unwrap_or_default());
            let name = field(row, "displayName").or_else(|| field(row, "name"));
            (name.unwrap_or("–"), scope, field(row, "enforcementMode"))
        })
        .collect();
    assigned.sort();
    let assigned: Vec<_> = assigned
        .into_iter()
        .map(|(name, scope, mode)| {
            vec![
                Field::text(name),
                named(pages, &scope),
                Field::text(match mode {
                    Some(mode) if mode.eq_ignore_ascii_case("donotenforce") => {
                        words.not_enforced.as_str()
                    }
                    Some(_) => words.enforced.as_str(),
                    None => "–",
                }),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.assignment_table,
            &[
                (&words.column_assignment, false),
                (&words.column_scope, false),
                (&words.column_enforced, false),
            ],
        )
        .rows(assigned),
    );

    let mut exempt: Vec<_> = exemptions
        .iter()
        .map(|row| {
            let id = normalize_arm_id(field(row, "id").unwrap_or_default());
            let scope = id
                .rsplit_once("/providers/microsoft.authorization/")
                .map_or(id.as_str(), |(scope, _)| scope)
                .to_owned();
            let name = field(row, "displayName").or_else(|| field(row, "name"));
            (name.unwrap_or("–"), scope, row)
        })
        .collect();
    exempt.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let exempt: Vec<_> = exempt
        .into_iter()
        .map(|(name, scope, row)| {
            let reason = field(row, "description").map(risk::spaced);
            let exemption = Field::text(name);
            vec![
                match reason {
                    Some(reason) => exemption.over(reason),
                    None => exemption,
                },
                named(pages, &scope),
                Field::text(field(row, "exemptionCategory").unwrap_or("–")),
                Field::text(
                    field(row, "expiresOn")
                        .map_or_else(|| words.never.clone(), |stamp| dated(stamp, &document.date)),
                ),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.exemption_table,
            &[
                (&words.column_exemption, false),
                (&words.column_resource, false),
                (&words.column_category, false),
                (&words.column_expires, false),
            ],
        )
        .rows(exempt),
    );
}

pub(super) fn role_columns(words: &RiskLabels) -> [(&str, bool); 4] {
    [
        (&words.column_holder, false),
        (&words.column_role, false),
        (&words.column_scope, false),
        (&words.column_since, false),
    ]
}

pub(super) fn role_row<'a>(pages: &Pages<'a>, held: &Assignment) -> Vec<Field<'a>> {
    let words = &pages.branding.labels.report.risk;
    let date = &pages.branding.labels.report.document.date;
    let kind = words
        .holder_kind
        .get(&held.kind)
        .map_or(held.kind.as_str(), String::as_str)
        .to_owned();
    vec![
        match &held.holder {
            Some(id) => {
                let subject = subject(pages, id);
                Field::icon(&subject.icon, subject.name)
                    .over(kind)
                    .to(found_on(pages, id))
            }
            None => Field::text(held.principal.clone()).over(kind),
        },
        Field::text(held.role.clone()),
        named(pages, &held.scope),
        Field::text(
            held.since
                .as_deref()
                .map_or_else(|| "–".to_owned(), |stamp| dated(stamp, date)),
        ),
    ]
}

pub(super) fn roles(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let assignments = &pages.report.risk.assignments;
    if assignments.is_empty() {
        return;
    }
    pages.page(
        "roles",
        pages.back(&words.detail_section),
        &words.roles_page,
        std::slice::from_ref(&words.roles_page_lead),
    );
    pages.about(counted(&words.about_roles_page, assignments.len()));
    let rows: Vec<_> = assignments
        .iter()
        .map(|held| role_row(pages, held))
        .collect();
    pages.table(Grid::new("", &role_columns(words)).rows(rows));
}

pub(super) fn offers(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let mut offers: Vec<_> = rows(&pages.report.analysis, "advisor_cost_recommendations")
        .iter()
        .filter(|row| risk::number(row, "annualSavingsAmount") > 0.0)
        .map(|row| {
            let more = row.get("extendedProperties");
            let read = |name: &str| more.and_then(|more| field(more, name)).unwrap_or_default();
            let sku = if read("displaySKU").is_empty() {
                read("sku")
            } else {
                read("displaySKU")
            };
            let name = offer_name(
                pages,
                &read("reservedResourceType").to_lowercase(),
                sku,
                field(row, "problem").unwrap_or_default(),
            );
            let count = |text: &str, words: &Plural| {
                text.parse()
                    .map_or_else(|_| "–".to_owned(), |number| counted(words, number))
            };
            let term = read("term");
            let years = term.strip_prefix('P').and_then(|t| t.strip_suffix('Y'));
            (
                name,
                normalize_arm_id(field(row, "subscriptionId").unwrap_or_default()),
                count(years.unwrap_or_default(), &words.years),
                count(read("lookbackPeriod"), &words.days),
                risk::number(row, "annualSavingsAmount"),
                field(row, "currency").unwrap_or_default(),
            )
        })
        .collect();
    if offers.is_empty() && pages.report.risk.advice.is_empty() {
        return;
    }
    offers.sort_by(|a, b| {
        (&a.0, &a.1)
            .cmp(&(&b.0, &b.1))
            .then_with(|| b.4.total_cmp(&a.4))
            .then_with(|| (&a.2, &a.3).cmp(&(&b.2, &b.3)))
    });
    pages.page(
        "offers",
        pages.back(&words.detail_section),
        &words.cost_page,
        std::slice::from_ref(&words.cost_page_lead),
    );
    pages.about(&words.about_cost_page);
    let offers: Vec<_> = offers
        .into_iter()
        .map(|(name, subscription, term, period, yearly, currency)| {
            vec![
                Field::text(name).over(subscription_name(pages, &subscription).to_owned()),
                Field::text(term),
                Field::text(period),
                Field::text(money(currency, yearly)),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.offer_table,
            &[
                (&words.column_offer, false),
                (&words.column_term, false),
                (&words.column_period, false),
                (&words.column_yearly, true),
            ],
        )
        .rows(offers),
    );
}

pub(super) fn running(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    let stamp = |text: Option<&str>| {
        text.map_or_else(
            || "–".to_owned(),
            |text| dated(text, &pages.branding.labels.report.settings.moment),
        )
    };
    let about = |row: &serde_json::Value| {
        normalize_arm_id(
            field(row, "resourceId")
                .or_else(|| field(row, "id"))
                .unwrap_or_default(),
        )
    };
    let items = rows(analysis, "backup_protected_items");
    let jobs = rows(analysis, "backup_jobs");
    let health = rows(analysis, "resource_health");
    let recent = rows(analysis, "resource_changes");
    if [items, jobs, health, recent]
        .iter()
        .all(|rows| rows.is_empty())
    {
        return;
    }

    let mut protected: Vec<_> = items.iter().map(|row| (about(row), row)).collect();
    protected.sort_by(|a, b| a.0.cmp(&b.0));
    let protected: Vec<_> = protected
        .into_iter()
        .map(|(id, row)| {
            let state: Vec<&str> = [
                field(row, "protectionState"),
                field(row, "protectionStatus"),
            ]
            .into_iter()
            .flatten()
            .collect();
            vec![
                named(pages, &id),
                Field::text(if state.is_empty() {
                    "–".to_owned()
                } else {
                    state.join(", ")
                }),
                Field::text(stamp(field(row, "lastBackupTime")))
                    .over(field(row, "lastBackupStatus").unwrap_or("–")),
            ]
        })
        .collect();

    let mut counted_jobs: BTreeMap<(String, &str, &str), (usize, &str)> = BTreeMap::new();
    for row in jobs {
        let key = (
            about(row),
            field(row, "operation").unwrap_or("–"),
            field(row, "status").unwrap_or("–"),
        );
        let started = field(row, "startedAt").unwrap_or_default();
        let entry = counted_jobs.entry(key).or_default();
        entry.0 += 1;
        entry.1 = entry.1.max(started);
    }
    let done: Vec<_> = counted_jobs
        .into_iter()
        .map(|((id, operation, status), (count, latest))| {
            vec![
                named(pages, &id),
                Field::text(operation),
                Field::text(status),
                Field::number(count),
                Field::text(stamp(Some(latest).filter(|latest| !latest.is_empty()))),
            ]
        })
        .collect();

    let mut states: Vec<_> = health.iter().map(|row| (about(row), row)).collect();
    states.sort_by(|a, b| a.0.cmp(&b.0));
    let states: Vec<_> = states
        .into_iter()
        .map(|(id, row)| {
            vec![
                named(pages, &id),
                Field::text(field(row, "state").unwrap_or("–")),
                Field::text(stamp(field(row, "occurredAt"))),
            ]
        })
        .collect();

    let mut latest: Vec<_> = recent
        .iter()
        .map(|row| (field(row, "changedAt").unwrap_or_default(), about(row), row))
        .collect();
    latest.sort_by(|a, b| b.0.cmp(a.0).then_with(|| a.1.cmp(&b.1)));
    let latest: Vec<_> = latest
        .into_iter()
        .map(|(when, id, row)| {
            let settings = row
                .get("changes")
                .and_then(serde_json::Value::as_object)
                .map(|changes| {
                    changes
                        .keys()
                        .map(|path| setting(path))
                        .collect::<BTreeSet<_>>()
                })
                .unwrap_or_default();
            let change = Field::text(field(row, "changeType").unwrap_or("–"));
            vec![
                Field::text(stamp(Some(when).filter(|when| !when.is_empty()))),
                named(pages, &id),
                if settings.is_empty() {
                    change
                } else {
                    change.over(settings.into_iter().collect::<Vec<_>>().join(", "))
                },
                Field::text(field(row, "changedBy").unwrap_or("–")),
            ]
        })
        .collect();

    pages.page(
        "running",
        pages.back(&words.detail_section),
        &words.running_page,
        std::slice::from_ref(&words.running_page_lead),
    );
    pages.about(&words.about_running_page);
    pages.table(
        Grid::new(
            &words.backup_table,
            &[
                (&words.column_item, false),
                (&words.column_state, false),
                (&words.column_last_backup, false),
            ],
        )
        .rows(protected),
    );
    pages.table(
        Grid::new(
            &words.job_table,
            &[
                (&words.column_item, false),
                (&words.column_operation, false),
                (&words.column_result, false),
                (&words.column_jobs, true),
                (&words.column_latest, false),
            ],
        )
        .note(words.job_note.as_str())
        .rows(done),
    );
    pages.table(
        Grid::new(
            &words.health_table,
            &[
                (&words.column_resource, false),
                (&words.column_state, false),
                (&words.column_since, false),
            ],
        )
        .rows(states),
    );
    pages.table(
        Grid::new(
            &words.change_table,
            &[
                (&words.column_when, false),
                (&words.column_resource, false),
                (&words.column_what, false),
                (&words.column_by, false),
            ],
        )
        .rows(latest),
    );
}

/// The path of a changed setting without the `properties` that Azure wraps
/// every level in.
fn setting(path: &str) -> String {
    path.split('.')
        .filter(|part| *part != "properties")
        .collect::<Vec<_>>()
        .join(".")
}

pub(super) fn collected(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.risk;
    let analysis = &pages.report.analysis;
    let runs = &analysis.query_runs;
    if runs.is_empty() {
        return;
    }
    pages.page(
        "collected",
        pages.back(&words.detail_section),
        &words.collected,
        &[fill(
            &words.collected_lead,
            &[("queries", &counted(&words.queries, runs.len()))],
        )],
    );
    pages.about(&words.about_collected);
    let returned: u64 = runs.iter().filter_map(|run| run.row_count).sum();
    let failed = runs.iter().filter(|run| run.error.is_some()).count();
    pages.statistics(vec![
        (thousands(runs.len()), words.query_count.pick(runs.len())),
        (
            thousands(usize::try_from(returned).unwrap_or(usize::MAX)),
            &words.row_count,
        ),
        (thousands(failed), &words.query_failed),
    ]);
    let left_out: Vec<String> = TOO_LONG
        .iter()
        .filter_map(|name| {
            let count = rows(analysis, name).len();
            (count > 0).then(|| {
                fill(
                    &words.action_kind,
                    &[
                        ("count", &thousands(count)),
                        ("kind", &name.replace('_', " ")),
                    ],
                )
            })
        })
        .collect();
    let mut runs: Vec<_> = runs.iter().collect();
    runs.sort_by(|a, b| (&a.category, &a.query_name).cmp(&(&b.category, &b.query_name)));
    let palette = &pages.branding.tokens.palette;
    let rows: Vec<_> = runs
        .into_iter()
        .map(|run| {
            let query = Field::text(readable(words, &run.query_name));
            vec![
                match &run.error {
                    Some(error) => query.over(error.clone()),
                    None => query,
                },
                Field::text(readable(words, &run.category)),
                match (&run.error, run.row_count) {
                    (Some(_), _) => Field::dot(&palette.status.fail, words.query_error.as_str()),
                    (None, Some(0)) => {
                        Field::dot(&palette.status.unknown, words.returned_nothing.as_str())
                    }
                    (None, Some(_)) => Field::dot(&palette.status.pass, words.returned.as_str()),
                    (None, None) => {
                        Field::dot(&palette.status.unknown, words.outcome_unknown.as_str())
                    }
                },
                Field::text(run.row_count.map_or_else(
                    || "–".to_owned(),
                    |count| thousands(usize::try_from(count).unwrap_or(usize::MAX)),
                )),
            ]
        })
        .collect();
    let table = Grid::new(
        &words.query_table,
        &[
            (&words.column_query, false),
            (&words.column_area, false),
            (&words.column_result, false),
            (&words.column_rows, true),
        ],
    )
    .rows(rows);
    // The document with everything in it has them all, and nothing to point to.
    let table = if pages.kind == ReportKind::Full {
        table.complete()
    } else {
        table
    };
    pages.table(if left_out.is_empty() {
        table
    } else {
        let mut note = fill(&words.query_note, &[("lists", &left_out.join(", "))]);
        if pages.kind == ReportKind::Findings {
            note.push(' ');
            note.push_str(&words.query_note_elsewhere);
        }
        table.note(note)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_in_order_sorts_control_numbers_as_numbers() {
        let mut names = ["NS.10", "NS.2", "1.1", "AM.1"].map(in_order).to_vec();
        names.sort();

        let names: Vec<String> = names
            .into_iter()
            .map(|parts| parts.into_iter().map(Part::into_text).collect())
            .collect();
        assert_eq!(names, ["1.1", "AM.1", "NS.2", "NS.10"]);
    }

    #[test]
    fn unit_setting_leaves_out_the_wrapping_of_each_level() {
        assert_eq!(
            setting("properties.securityRules[0].properties.direction"),
            "securityRules[0].direction"
        );
        assert_eq!(setting("sku.name"), "sku.name");
    }

    #[test]
    fn unit_in_order_keeps_a_leading_zero() {
        let name: String = in_order("A.05").into_iter().map(Part::into_text).collect();

        assert_eq!(name, "A.05");
    }
}
