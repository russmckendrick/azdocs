//! The first sheet of the Excel workbook, and the names its other sheets use.

use super::findings::{self, check_name, guidance, severity_color, severity_index, severity_name};
use super::infrastructure::{self, group_name, percent, whole_percent};
use super::*;
use crate::report::dashboard::{
    Amount, Check, Dashboard, Form, Measure, Part, Plot, Section, Series,
};
use crate::report::insight::Mix;

/// Rows that stay readable in a chart a third of the sheet wide.
const MOST_SUBSCRIPTIONS: usize = 8;
const MOST_ROWS: usize = 10;

pub(super) fn compose(report: &ReportContext, branding: &BrandingContext) -> Dashboard {
    let labels = &branding.labels.report;
    let pages = Pages::new(
        report,
        branding,
        ReportKind::Full,
        ReportDepth::Overview,
        &[],
    );
    let subtitle = if branding.subtitle.is_empty() {
        &labels.slides.whole_subtitle
    } else {
        &branding.subtitle
    };
    Dashboard {
        dated: dated(&report.created_at, &labels.document.dated),
        subtitle: subtitle.clone(),
        measures: measures(&pages),
        sections: [estate(&pages), attention(&pages)]
            .into_iter()
            .flatten()
            .collect(),
        checks: checks(&pages),
        subjects: subjects(&pages),
    }
}

fn measures(pages: &Pages<'_>) -> Vec<Measure> {
    let labels = &pages.branding.labels;
    let columns = &labels.common.columns;
    let totals = &pages.report.totals;
    let coverage = &pages.report.tag_coverage;
    let high = pages.report.risk.severities[0];
    let count = |count: usize, label: &str| Measure {
        value: Amount::Count(count),
        label: label.to_owned(),
        alarming: false,
    };
    vec![
        count(totals.resources, &columns.resources),
        count(totals.resource_groups, &columns.resource_groups),
        count(totals.subscriptions, &columns.subscriptions),
        count(totals.findings, &columns.findings),
        Measure {
            alarming: high > 0,
            ..count(high, &labels.report.xlsx.high_findings)
        },
        Measure {
            value: Amount::Share(f64::from(coverage.percent) / 100.0),
            label: labels.report.infrastructure.tags.clone(),
            alarming: false,
        },
    ]
}

/// The strong words of a sentence are only marked in print.
fn plain(sentences: &[String]) -> String {
    sentences.join(" ").replace("**", "")
}

fn plot(title: &str, form: Form) -> Plot {
    Plot {
        title: title.to_owned(),
        form,
    }
}

fn estate(pages: &Pages<'_>) -> Option<Section> {
    let report = pages.report;
    if report.totals.resources == 0 {
        return None;
    }
    let insight = &report.insight;
    let labels = &pages.branding.labels.report;
    let words = &labels.infrastructure;
    let bar = &pages.branding.tokens.palette.bar;
    let families = Form::Parts(
        pages
            .family_parts(&insight.mix)
            .into_iter()
            .filter(|part| part.count > 0)
            .map(|part| Part {
                name: part.label,
                count: part.count,
                color: part.color,
            })
            .collect(),
    );
    let subscriptions = split(
        pages,
        insight
            .subscriptions
            .iter()
            .take(MOST_SUBSCRIPTIONS)
            .map(|s| (s.name.as_str(), &s.mix)),
    );
    let groups = split(
        pages,
        insight
            .groups
            .iter()
            .take(MOST_ROWS)
            .map(|g| (group_name(pages, g), &g.mix)),
    );
    let bars = |rows: &mut dyn Iterator<Item = (&str, usize)>| {
        Form::Bars(
            rows.map(|(name, count)| Part {
                name: name.to_owned(),
                count,
                color: bar.clone(),
            })
            .collect(),
        )
    };
    let regions = bars(
        &mut report
            .location_counts
            .iter()
            .take(MOST_SUBSCRIPTIONS)
            .map(|location| (location.display.as_str(), location.count)),
    );
    let services = bars(
        &mut report
            .type_counts
            .iter()
            .take(MOST_ROWS)
            .map(|service| (service.display.as_str(), service.count)),
    );
    let mut lead = Vec::new();
    if let Some(group) = insight.groups.first() {
        lead.push(fill(
            &words.glance_group,
            &[
                ("group", &group_name(pages, group)),
                ("count", &group.resources),
            ],
        ));
    }
    let (mapped, _) = infrastructure::on_map(pages);
    if let Some(region) = mapped.iter().max_by_key(|location| location.count) {
        lead.push(fill(
            &words.glance_region,
            &[
                ("share", &percent(region.count, report.totals.resources)),
                ("region", &region.display),
            ],
        ));
    }
    Some(Section {
        title: words.section.clone(),
        lead: plain(&lead),
        rows: vec![
            vec![
                (2, plot(&words.composition, families)),
                (2, plot(&words.by_subscription, subscriptions)),
                (2, plot(&words.regions, regions)),
            ],
            vec![
                (3, plot(&words.largest_groups, groups)),
                (3, plot(&labels.xlsx.most_used, services)),
            ],
        ],
    })
}

/// Rows split by service family, without the families none of them has.
fn split<'m>(pages: &Pages<'_>, rows: impl Iterator<Item = (&'m str, &'m Mix)>) -> Form {
    let rows: Vec<_> = rows.collect();
    let words = &pages.branding.labels.report.families;
    Form::Stacks {
        names: rows.iter().map(|(name, _)| (*name).to_owned()).collect(),
        series: Family::ALL
            .into_iter()
            .map(|family| Series {
                name: words.name(family).to_owned(),
                color: pages.family_color(family),
                counts: rows.iter().map(|(_, mix)| mix[family.index()]).collect(),
            })
            .filter(|series| series.counts.iter().any(|count| *count > 0))
            .collect(),
    }
}

fn attention(pages: &Pages<'_>) -> Option<Section> {
    let labels = &pages.branding.labels.report;
    let words = &labels.risk;
    let risk = &pages.report.risk;
    let mut rows = Vec::new();
    if pages.report.totals.findings > 0 {
        let severities = Form::Parts(
            (0..4)
                .map(|index| Part {
                    name: severity_name(pages, index).to_owned(),
                    count: risk.severities[index],
                    color: severity_color(pages, index).to_owned(),
                })
                .filter(|part| part.count > 0)
                .collect(),
        );
        let mut row = vec![(2, plot(&words.by_severity, severities))];
        let affected: Vec<Part> = pages
            .report
            .analysis
            .issues
            .iter()
            .filter(|issue| !issue.resource_ids.is_empty())
            .take(MOST_ROWS)
            .map(|issue| Part {
                name: check_name(pages, issue),
                count: issue.resource_ids.len(),
                color: severity_color(pages, severity_index(issue)).to_owned(),
            })
            .collect();
        if !affected.is_empty() {
            row.push((4, plot(&words.by_check, Form::Bars(affected))));
        }
        rows.push(row);
    }
    let gauge = |title: &str, part: f64, total: f64, detail: String| {
        (total > 0.0).then(|| {
            let share = whole_percent((part / total).clamp(0.0, 1.0)) as f64 / 100.0;
            (2, plot(title, Form::Gauge { share, detail }))
        })
    };
    let of = |(part, total): (usize, usize)| {
        fill(
            &words.of,
            &[("part", &thousands(part)), ("total", &thousands(total))],
        )
    };
    let (met, policy) = risk.policy_met();
    let (on, plans) = risk.plans_on();
    let gauges: Vec<_> = [
        risk.score.as_ref().and_then(|score| {
            let detail = fill(
                &words.points,
                &[
                    ("current", &format!("{:.0}", score.current)),
                    ("max", &format!("{:.0}", score.max)),
                ],
            );
            gauge(&words.secure_score, score.current, score.max, detail)
        }),
        gauge(
            &words.policy_met,
            met as f64,
            policy as f64,
            of((met, policy)),
        ),
        gauge(&words.plans_on, on as f64, plans as f64, of((on, plans))),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !gauges.is_empty() {
        rows.push(gauges);
    }
    (!rows.is_empty()).then(|| Section {
        title: words.section.clone(),
        lead: if pages.report.totals.findings > 0 {
            {
                let checks = pages.report.analysis.issues.len();
                fill(
                    labels.xlsx.found_by.pick(pages.report.totals.findings),
                    &[
                        ("count", &thousands(pages.report.totals.findings)),
                        ("checks", &counted(&words.checks, checks)),
                    ],
                )
            }
        } else {
            words.none_lead.clone()
        },
        rows,
    })
}

fn checks(pages: &Pages<'_>) -> Vec<Check> {
    pages
        .report
        .analysis
        .issues
        .iter()
        .map(|issue| {
            let (advice, _) = guidance(pages, issue);
            let words = |read: fn(&crate::labels::AdviceLabels) -> &String| {
                advice.map(read).cloned().unwrap_or_default()
            };
            Check {
                query: issue.query_name.clone(),
                name: check_name(pages, issue),
                severity: severity_index(issue),
                findings: issue.occurrences.len(),
                affected: (!issue.resource_ids.is_empty()).then_some(issue.resource_ids.len()),
                why: words(|advice| &advice.why),
                fix: words(|advice| &advice.fix),
                source: words(|advice| &advice.source),
            }
        })
        .collect()
}

fn subjects(pages: &Pages<'_>) -> BTreeMap<String, (String, String)> {
    let mut subjects = BTreeMap::new();
    for finding in &pages.report.findings {
        if let Some(id) = &finding.resource_id
            && !subjects.contains_key(id)
        {
            let subject = findings::subject(pages, id);
            subjects.insert(id.clone(), (subject.name, subject.place));
        }
    }
    subjects
}
