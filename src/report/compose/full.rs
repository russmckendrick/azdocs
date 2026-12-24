//! Both reports in one document: a summary, each report behind a sheet in its
//! own colour, and an appendix for looking things up.

use std::collections::BTreeMap;

use super::*;
use super::{evidence, findings, infrastructure};
use crate::model::azure_types::display_name;
use crate::report::risk;

pub(super) fn compose(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels.report;
    let words = &labels.document;
    summary(pages);
    pages.part(
        Tone::Infrastructure,
        &labels.infrastructure.section,
        &words.infrastructure_subtitle,
    );
    infrastructure::front(pages);
    pages.part(
        Tone::Findings,
        &labels.risk.section,
        &words.findings_subtitle,
    );
    findings::front(pages);
    pages.part(Tone::Appendix, &words.appendix, &words.appendix_subtitle);
    if pages.everything {
        infrastructure::back(pages);
        findings::back(pages);
    } else {
        resources(pages);
        found(pages);
        evidence::collected(pages);
    }
}

fn summary(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels.report;
    let words = &labels.document;
    let report = pages.report;
    let total = report.risk.findings();
    let lead = fill(
        if total == 0 {
            &words.one_page_clear
        } else {
            &words.one_page_lead
        },
        &[
            (
                "resources",
                &counted(&labels.risk.resources, report.totals.resources),
            ),
            (
                "subscriptions",
                &counted(&words.scope_subscriptions, report.totals.subscriptions),
            ),
            ("findings", &counted(&labels.risk.findings, total)),
            ("high", &thousands(report.risk.severities[0])),
        ],
    );
    pages.page("summary", &words.summary, &words.one_page, &[lead]);
    pages.about(&words.about_one_page);

    let nouns = &labels.infrastructure;
    pages.statistics(
        [
            (report.totals.resources, &nouns.resources),
            (report.totals.resource_groups, &nouns.groups),
            (report.analysis.relationships.len(), &nouns.connections),
            (total, &nouns.findings),
        ]
        .into_iter()
        .map(|(count, noun)| (thousands(count), noun.pick(count)))
        .collect(),
    );
    pages.figure(&[infrastructure::composition(pages)]);
    if total > 0 {
        pages.figure(&[findings::by_severity(pages)]);
    }
    pages.figure(&findings::rings(pages));
    if !report.risk.first.is_empty() {
        pages.heading(&labels.risk.first);
        findings::actions(pages);
    }
}

/// One line for each resource, for finding where something is.
fn resources(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.document;
    let report = pages.report;
    let analysis = &report.analysis;
    if analysis.resources.is_empty() {
        return;
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for issue in &analysis.issues {
        for id in issue
            .occurrences
            .iter()
            .filter_map(|f| f.resource_id.as_deref())
        {
            // What runs on a cluster counts towards the cluster.
            if let Some(holder) = risk::holder(analysis, id) {
                *counts.entry(&holder.id).or_default() += 1;
            }
        }
    }
    pages.page(
        "resources",
        &words.appendix,
        &words.register,
        std::slice::from_ref(&words.register_lead),
    );
    pages.about(counted(
        &pages.branding.labels.report.risk.resources,
        analysis.resources.len(),
    ));
    for subscription in &report.insight.subscriptions {
        let groups: Vec<_> = report
            .insight
            .groups
            .iter()
            .filter(|group| group.subscription_id == subscription.id && group.resources > 0)
            .filter_map(|group| {
                let profile = analysis.groups.iter().find(|p| p.key == group.key)?;
                Some((infrastructure::group_name(pages, group), profile))
            })
            .collect();
        if groups.is_empty() {
            continue;
        }
        pages.heading(&subscription.name);
        let mut groups = groups;
        groups.sort_by_key(|(name, _)| name.to_lowercase());
        for (name, profile) in groups {
            let mut members: Vec<_> = analysis.group_resources(profile).collect();
            members.sort_by_key(|resource| (resource.name.to_lowercase(), &resource.id));
            let rows = members.into_iter().map(|resource| {
                vec![
                    Field::icon(&resource.azure_type, resource.name.as_str()),
                    Field::text(display_name(&resource.azure_type)),
                    Field::text(region(report, resource.location.as_deref())),
                    match counts.get(resource.id.as_str()) {
                        Some(count) => Field::number(*count),
                        None => Field::text("–"),
                    },
                ]
            });
            pages.table(
                Grid::new(
                    name,
                    &[
                        (&words.register_table_resource, false),
                        (&words.register_table_type, false),
                        (&words.register_table_region, false),
                        (&words.register_table_findings, true),
                    ],
                )
                .complete()
                .shares(&[50, 24, 14, 12])
                .rows(rows),
            );
        }
    }
}

/// A location as people write it, when the snapshot counted it.
fn region<'a>(report: &'a ReportContext, location: Option<&'a str>) -> &'a str {
    let Some(location) = location else {
        return "–";
    };
    report
        .location_counts
        .iter()
        .find(|known| known.name.eq_ignore_ascii_case(location))
        .map_or(location, |known| known.display.as_str())
}

/// Every check that found something, with everything it was found on.
fn found(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels.report;
    let words = &labels.document;
    let analysis = &pages.report.analysis;
    if analysis.issues.is_empty() {
        return;
    }
    let mut rows = Vec::new();
    for (index, issue) in analysis.issues.iter().enumerate() {
        let color = findings::severity_color(pages, findings::severity_index(issue)).to_owned();
        let check = findings::check_name(pages, issue);
        let target = Some(findings::check_anchor(index));
        if risk::passes_on_verdicts(issue) {
            let asked = risk::recommendations(analysis, issue);
            for (name, count, asked) in findings::together(&labels.risk.asks_together, &asked) {
                rows.push(vec![
                    Field::dot(&color, name)
                        .over(check.clone())
                        .to(target.clone()),
                    Field::number(count),
                    Field::text(subjects(pages, asked.resources.iter())),
                ]);
            }
            continue;
        }
        let mut on: BTreeMap<String, usize> = BTreeMap::new();
        for id in issue
            .occurrences
            .iter()
            .filter_map(|f| f.resource_id.as_ref())
        {
            *on.entry(id.clone()).or_default() += 1;
        }
        let on = if on.is_empty() {
            // About no resource, so each finding says what it is about.
            if issue.query_name == findings::PLANS_OFF {
                let plans = pages.report.risk.plans.iter().filter(|p| !p.off.is_empty());
                let plans: Vec<String> = plans
                    .map(|p| {
                        findings::times(pages, findings::plan_name(pages, &p.name), p.off.len())
                    })
                    .collect();
                rows.push(vec![
                    Field::dot(&color, check).to(target),
                    Field::number(issue.occurrences.len()),
                    Field::text(plans.join(", ")),
                ]);
                continue;
            }
            let titles: std::collections::BTreeSet<&str> = issue
                .occurrences
                .iter()
                .map(|finding| finding.title.as_str())
                .collect();
            titles.into_iter().collect::<Vec<_>>().join(", ")
        } else {
            subjects(pages, on.iter())
        };
        rows.push(vec![
            Field::dot(&color, check).to(target),
            Field::number(issue.occurrences.len()),
            Field::text(on),
        ]);
    }
    pages.page(
        "found",
        &words.appendix,
        &words.found,
        std::slice::from_ref(&words.found_lead),
    );
    pages.about(counted(&labels.risk.findings, pages.report.risk.findings()));
    pages.table(
        Grid::new(
            "",
            &[
                (&words.found_table, false),
                (&words.register_table_findings, true),
                (&labels.risk.column_on, false),
            ],
        )
        .complete()
        .rows(rows),
    );
}

/// What a finding is on, by name, with how often where that is not once.
fn subjects<'i>(pages: &Pages<'_>, ids: impl Iterator<Item = (&'i String, &'i usize)>) -> String {
    let mut names: Vec<(String, usize)> = ids
        .map(|(id, count)| (findings::subject(pages, id).name, *count))
        .collect();
    names.sort();
    names
        .iter()
        .map(|(name, count)| findings::times(pages, name, *count))
        .collect::<Vec<_>>()
        .join(", ")
}
