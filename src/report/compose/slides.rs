//! The summary presentations: the same figures and charts as the reports, one
//! message to a slide, with the message as its title.

use std::borrow::Cow;

use super::findings;
use super::infrastructure::{self, group_name, percent, sentence};
use super::*;
use crate::model::azure_types::display_name;
use crate::model::azure_values::display_location;
use crate::report::deck::{Card, Cell, Deck, Fact, Frame, Row, Shot, Slide};
use crate::report::figure::{Chart, Item};
use crate::report::risk::Action;

/// Subscriptions that fit side by side.
const MOST_SIDE_BY_SIDE: usize = 3;
/// Photographs that are still worth looking at on one slide.
const MOST_SHOTS: usize = 3;

pub(super) fn compose(
    report: &ReportContext,
    kind: ReportKind,
    branding: &BrandingContext,
) -> Deck {
    let labels = &branding.labels.report;
    let words = &labels.document;
    let pages = Pages::new(report, branding, kind, ReportDepth::Overview, &[]);
    let CoverWords {
        tone,
        title,
        subtitle,
        facts,
    } = CoverWords::of_deck(
        branding,
        kind,
        &report.created_at,
        report.totals.subscriptions,
    );
    let mut slides = Slides {
        pages: &pages,
        section: title.to_owned(),
        tone,
        out: Vec::new(),
    };
    let facts = facts
        .into_iter()
        .map(|(label, value)| fact(value, label))
        .collect();
    slides.add(
        "",
        (title.to_owned(), subtitle.to_owned()),
        Frame::Cover { facts },
        Vec::new(),
    );
    match kind {
        ReportKind::Infrastructure => slides.infrastructure(),
        ReportKind::Findings => slides.findings(),
        ReportKind::Full => {
            slides.summary();
            slides.part(
                Tone::Infrastructure,
                &labels.infrastructure.section,
                &words.infrastructure_subtitle,
            );
            slides.infrastructure();
            slides.part(
                Tone::Findings,
                &labels.risk.section,
                &words.findings_subtitle,
            );
            slides.findings();
            title.clone_into(&mut slides.section);
            slides.tone = Tone::Full;
        }
    }
    slides.closing();
    let collected = dated(&report.created_at, &words.dated);
    Deck {
        title: title.to_owned(),
        company: branding.company.clone(),
        created_at: report.created_at.clone(),
        footer: if branding.company.is_empty() {
            collected
        } else {
            format!("{} · {collected}", branding.company)
        },
        slides: slides.out,
    }
}

struct Slides<'p, 'a> {
    pages: &'p Pages<'a>,
    section: String,
    tone: Tone,
    out: Vec<Slide>,
}

impl Slides<'_, '_> {
    fn add(
        &mut self,
        topic: &str,
        (title, lead): (String, String),
        frame: Frame,
        notes: Vec<String>,
    ) {
        self.out.push(Slide {
            section: self.section.clone(),
            tone: self.tone,
            topic: topic.to_owned(),
            title,
            lead,
            frame,
            notes: notes.into_iter().filter(|note| !note.is_empty()).collect(),
        });
    }

    /// The sheet in front of one report's slides, and everything after it.
    fn part(&mut self, tone: Tone, title: &str, subtitle: &str) {
        self.tone = tone;
        title.clone_into(&mut self.section);
        self.add(
            "",
            (title.to_owned(), subtitle.to_owned()),
            Frame::Cover { facts: Vec::new() },
            Vec::new(),
        );
    }

    /// Both reports on one slide.
    fn summary(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let nouns = &labels.infrastructure;
        let report = pages.report;
        let total = report.risk.findings();
        let title = if total == 0 {
            labels.risk.none.clone()
        } else {
            fill(
                &labels.slides.summary_title,
                &[
                    ("high", &thousands(report.risk.severities[0])),
                    ("findings", &counted(&labels.risk.findings, total)),
                ],
            )
        };
        let rest = [
            (report.totals.resource_groups, &nouns.groups),
            (report.analysis.relationships.len(), &nouns.connections),
            (total, &nouns.findings),
        ]
        .into_iter()
        .map(|(count, noun)| fact(thousands(count), noun.pick(count)))
        .collect();
        let rings: Row = findings::rings(pages)
            .into_iter()
            .map(|ring| cell(1.0, vec![ring]))
            .collect();
        let mut rows = Vec::new();
        // The part on infrastructure opens with this one.
        if total == 0 || rings.is_empty() {
            rows.push(vec![cell(1.0, vec![infrastructure::composition(pages)])]);
        }
        if total > 0 {
            rows.push(vec![cell(1.0, vec![findings::by_severity(pages)])]);
        }
        if !rings.is_empty() {
            rows.push(rings);
        }
        self.add(
            &labels.document.one_page,
            (title, String::new()),
            Frame::Headline {
                figure: fact(
                    thousands(report.totals.resources),
                    nouns.resources.pick(report.totals.resources),
                ),
                rest,
                rows,
            },
            Vec::new(),
        );
    }

    fn infrastructure(&mut self) {
        let pages = self.pages;
        if pages.report.totals.resources == 0 {
            let words = &pages.branding.labels.report;
            self.add(
                &words.infrastructure.glance,
                message(&words.document.nothing),
                Frame::Charts { rows: Vec::new() },
                Vec::new(),
            );
            return;
        }
        self.glance();
        self.places();
        self.networks();
        self.connections();
        self.compute();
        self.services();
        self.websites();
        self.subscriptions();
        self.changes();
    }

    fn glance(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.infrastructure;
        let report = pages.report;
        let insight = &report.insight;
        let Some(largest) = insight.groups.first() else {
            return;
        };
        let lead = fill(
            &words.glance_group,
            &[
                ("group", &group_name(pages, largest)),
                ("count", &largest.resources),
            ],
        );
        let rest = [
            (report.totals.resource_groups, &words.groups),
            (report.analysis.relationships.len(), &words.connections),
            (insight.networks.len(), &words.networks_count),
        ]
        .into_iter()
        .map(|(count, noun)| fact(thousands(count), noun.pick(count)))
        .collect();
        let mut beside = Vec::new();
        // One subscription would only repeat the bar above it.
        if insight.subscriptions.len() > 1 {
            beside.push(cell(
                1.0,
                vec![infrastructure::by_subscription(pages, usize::MAX)],
            ));
        }
        beside.push(cell(1.0, vec![infrastructure::largest_groups(pages, 6)]));
        self.add(
            &words.glance,
            message(&lead),
            Frame::Headline {
                figure: fact(
                    thousands(report.totals.resources),
                    words.resources.pick(report.totals.resources),
                ),
                rest,
                rows: vec![
                    vec![cell(1.0, vec![infrastructure::composition(pages)])],
                    beside,
                ],
            },
            Vec::new(),
        );
    }

    fn places(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.infrastructure;
        let (mapped, _) = infrastructure::on_map(pages);
        let (Some(region), Some(mut map)) = (
            mapped.iter().max_by_key(|location| location.count),
            infrastructure::world(pages),
        ) else {
            return;
        };
        let lead = fill(
            &words.glance_region,
            &[
                (
                    "share",
                    &percent(region.count, pages.report.totals.resources),
                ),
                ("region", &region.display),
            ],
        );
        // The title of the slide says it.
        map.title.clear();
        self.add(
            &words.map,
            message(&lead),
            Frame::Charts {
                rows: vec![vec![cell(1.0, vec![map])]],
            },
            Vec::new(),
        );
    }

    fn networks(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.infrastructure;
        if pages.report.insight.networks.is_empty() {
            return;
        }
        let space = infrastructure::address_space(pages, infrastructure::spans(pages));
        let mut row = vec![cell(1.35, vec![space])];
        if let Some(beside) =
            infrastructure::overlapping(pages).or_else(|| infrastructure::endpoints(pages, 8))
        {
            row.push(cell(1.0, vec![beside]));
        }
        self.add(
            &words.networks,
            message(&infrastructure::networks_lead(pages)),
            Frame::Charts { rows: vec![row] },
            vec![words.address_space_note.clone()],
        );
    }

    fn connections(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.infrastructure;
        let (cross, total) = infrastructure::connection_counts(pages);
        if total == 0 {
            return;
        }
        let mut row = vec![cell(1.0, vec![infrastructure::links(pages, usize::MAX)])];
        row.extend(infrastructure::shared(pages, usize::MAX).map(|shared| cell(1.0, vec![shared])));
        self.add(
            &words.connected,
            message(&fill(
                &words.connected_lead,
                &[("cross", &cross), ("total", &total)],
            )),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn compute(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.infrastructure;
        let palette = &pages.branding.tokens.palette;
        let machines = &pages.report.insight.machines;
        let mut row = Vec::new();
        if !machines.is_empty() {
            let states = [
                (
                    Some(false),
                    &words.backup_none,
                    &palette.severity.medium.mark,
                ),
                (None, &words.backup_not_checked, &palette.status.unknown),
                (Some(true), &words.backup_seen, &palette.status.pass),
            ];
            let backups = Panel::new(
                &words.column_backup,
                Chart::Split {
                    parts: states
                        .iter()
                        .map(|(state, label, color)| Part {
                            label: (*label).clone(),
                            count: machines.iter().filter(|m| m.backed_up == *state).count(),
                            color: (*color).clone(),
                        })
                        .collect(),
                },
            );
            // Those without a backup first: they are what the title is about.
            let items = states
                .iter()
                .flat_map(|(state, label, _)| {
                    machines
                        .iter()
                        .filter(|m| m.backed_up == *state)
                        .map(move |machine| {
                            let about: Vec<String> = [
                                machine
                                    .size
                                    .as_deref()
                                    .map(|s| s.strip_prefix("Standard_").unwrap_or(s).to_owned()),
                                machine.system.clone(),
                                machine
                                    .state
                                    .as_deref()
                                    .map(|s| sentence(s.strip_prefix("VM ").unwrap_or(s))),
                            ]
                            .into_iter()
                            .flatten()
                            .collect();
                            Item {
                                icon: "microsoft.compute/virtualmachines".to_owned(),
                                title: machine.name.clone(),
                                detail: about.join(" · "),
                                value: (*label).clone(),
                                ..Item::default()
                            }
                        })
                })
                .collect();
            row.push(cell(
                1.25,
                vec![
                    backups,
                    Panel::new(
                        &words.machines,
                        Chart::List {
                            items,
                            large: false,
                        },
                    ),
                ],
            ));
        }
        let beside: Vec<Card> = [
            infrastructure::storage(pages),
            Some(infrastructure::tags(pages, usize::MAX)),
        ]
        .into_iter()
        .flatten()
        .map(|panel| vec![panel])
        .collect();
        row.push(Cell {
            share: 1.0,
            cards: beside,
        });
        self.add(
            &words.compute,
            message(&infrastructure::backup_lead(pages)),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn services(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.infrastructure;
        let palette = &pages.branding.tokens.palette;
        let insight = &pages.report.insight;
        let mut row = Vec::new();
        if !insight.databases.is_empty() {
            let access = [
                (
                    Some(true),
                    &words.public_allowed,
                    &palette.severity.medium.mark,
                ),
                (Some(false), &words.public_blocked, &palette.status.pass),
                (None, &words.unknown, &palette.status.unknown),
            ];
            let mut kinds: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
            for database in &insight.databases {
                let counts = kinds.entry(&database.kind).or_default();
                for (count, (public, ..)) in counts.iter_mut().zip(&access) {
                    *count += usize::from(database.public == *public);
                }
            }
            let mut kinds: Vec<_> = kinds.into_iter().collect();
            kinds.sort_by_key(|(name, counts)| {
                (std::cmp::Reverse(counts.iter().sum::<usize>()), *name)
            });
            row.push(cell(
                1.0,
                vec![Panel::new(
                    &words.databases,
                    Chart::Stacks {
                        rows: kinds
                            .into_iter()
                            .map(|(name, counts)| Stack {
                                label: name.to_owned(),
                                value: thousands(counts.iter().sum()),
                                parts: counts
                                    .into_iter()
                                    .zip(&access)
                                    .map(|(count, (.., color))| (count, (*color).clone()))
                                    .collect(),
                            })
                            .collect(),
                        thickness: 13.0,
                        full: false,
                        legend: access
                            .iter()
                            .filter(|(public, ..)| {
                                insight.databases.iter().any(|d| d.public == *public)
                            })
                            .map(|(_, label, color)| {
                                (
                                    fill(&labels.slides.public_network, &[("state", label)]),
                                    (*color).clone(),
                                )
                            })
                            .collect(),
                    },
                )],
            ));
        }
        if !insight.applications.is_empty() {
            row.push(cell(
                1.0,
                vec![Panel::new(
                    &words.applications,
                    Chart::List {
                        items: insight
                            .applications
                            .iter()
                            .map(|app| Item {
                                icon: app.azure_type.clone(),
                                title: app.name.clone(),
                                detail: [Some(app.kind.clone()), app.plan.clone()]
                                    .into_iter()
                                    .flatten()
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                                value: app.state.clone().unwrap_or_default(),
                                ..Item::default()
                            })
                            .collect(),
                        large: false,
                    },
                )],
            ));
        }
        if row.is_empty() {
            return;
        }
        let title = infrastructure::databases_lead(pages).map_or_else(
            || (words.services.clone(), String::new()),
            |lead| message(&lead),
        );
        self.add(
            &words.services,
            title,
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn websites(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels;
        let words = &labels.report.infrastructure;
        let sites = &pages.report.websites;
        let rows = sites.rows(labels);
        let mut shots: Vec<Shot> = rows
            .iter()
            .filter_map(|row| {
                let capture = sites.captures.get(&row.target)?;
                (!capture.png.is_empty()).then(|| Shot {
                    png: capture.png.clone(),
                    caption: infrastructure::address(&capture.url).to_owned(),
                    detail: row.resource_name.clone(),
                })
            })
            .collect();
        if shots.is_empty() {
            return;
        }
        let total = shots.len();
        shots.truncate(MOST_SHOTS);
        let (title, mut lead) = message(&counted(&words.websites_lead, rows.len()));
        if total > shots.len() {
            lead = fill(
                &labels.report.slides.pictures,
                &[("shown", &shots.len()), ("total", &total)],
            );
        }
        self.add(
            &words.websites,
            (title, lead),
            Frame::Photographs { shots },
            Vec::new(),
        );
    }

    fn subscriptions(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.infrastructure;
        let insight = &pages.report.insight;
        let used: Vec<_> = insight
            .subscriptions
            .iter()
            .filter(|s| s.resources > 0)
            .collect();
        let [largest, _, ..] = used[..] else { return };
        let shown = &used[..used.len().min(MOST_SIDE_BY_SIDE)];
        let row = shown
            .iter()
            .map(|subscription| {
                let groups: Vec<_> = insight
                    .groups
                    .iter()
                    .filter(|g| g.subscription_id == subscription.id)
                    .collect();
                let mut regions = subscription.regions.iter().map(|(region, _)| {
                    region
                        .as_deref()
                        .map_or(Cow::Borrowed(words.unknown.as_str()), display_location)
                });
                let label = fill(
                    labels.slides.in_groups.pick(subscription.groups),
                    &[("count", &thousands(subscription.groups))],
                );
                cell(
                    1.0,
                    vec![
                        Panel::new(
                            &subscription.name,
                            Chart::Number {
                                value: thousands(subscription.resources),
                                label: match regions.next() {
                                    Some(region) => format!("{label} · {region}"),
                                    None => label,
                                },
                            },
                        ),
                        Panel::new(
                            "",
                            Chart::Split {
                                parts: pages.family_parts(&subscription.mix),
                            },
                        ),
                        infrastructure::groups_of(pages, &groups, 4),
                    ],
                )
            })
            .collect();
        let title = fill(
            &labels.slides.subscriptions_title,
            &[
                ("subscription", &largest.name),
                (
                    "share",
                    &percent(largest.resources, pages.report.totals.resources),
                ),
            ],
        );
        let lead = if used.len() > shown.len() {
            pages.showing(shown.len(), used.len())
        } else {
            String::new()
        };
        self.add(
            &words.by_subscription,
            (title, lead),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn changes(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.infrastructure;
        let Some(diff) = &pages.report.changes else {
            return;
        };
        let resources = &diff.resources;
        let counts = [
            (resources.added.len(), &words.changes_added),
            (resources.removed.len(), &words.changes_removed),
            (resources.changed.len(), &words.changes_changed),
        ];
        if counts.iter().all(|(count, _)| *count == 0) {
            return;
        }
        let figures: Row = counts
            .iter()
            .map(|(count, label)| {
                cell(
                    1.0,
                    vec![Panel::new(
                        "",
                        Chart::Number {
                            value: thousands(*count),
                            label: (*label).clone(),
                        },
                    )],
                )
            })
            .collect();
        let lists: Row = [
            (&words.added, &resources.added),
            (&words.removed, &resources.removed),
        ]
        .into_iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(title, rows)| {
            cell(
                1.0,
                vec![Panel::new(
                    title,
                    Chart::List {
                        items: rows
                            .iter()
                            .map(|r| Item {
                                icon: r.azure_type.clone(),
                                title: r.name.clone(),
                                detail: display_name(&r.azure_type).to_owned(),
                                ..Item::default()
                            })
                            .collect(),
                        large: false,
                    },
                )],
            )
        })
        .collect();
        let date = dated(&diff.base.created_at, &labels.document.date);
        self.add(
            &words.changes,
            message(&fill(&words.changes_lead, &[("date", &date)])),
            Frame::Charts {
                rows: [figures, lists]
                    .into_iter()
                    .filter(|row| !row.is_empty())
                    .collect(),
            },
            Vec::new(),
        );
    }

    fn findings(&mut self) {
        self.first();
        self.affected();
        self.score();
        self.posture();
        self.roles();
        self.savings();
        self.coming();
        self.finding_changes();
    }

    /// How much was found, and what to do about it first.
    fn first(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.risk;
        let report = pages.report;
        let risk = &report.risk;
        let total = risk.findings();
        let found = report.analysis.issues.len();
        let mut rest = Vec::new();
        if total > 0 {
            rest.push(fact(
                thousands(found),
                labels.slides.found_something.pick(found),
            ));
        }
        if let Some(nothing) = findings::checks_ran(pages).map(|ran| ran - found) {
            rest.push(fact(
                thousands(nothing),
                labels.slides.found_nothing.pick(nothing),
            ));
        }
        let failed = report
            .analysis
            .query_runs
            .iter()
            .filter(|run| run.error.is_some())
            .count();
        let failed = if failed > 0 {
            counted(&words.failed, failed)
        } else {
            String::new()
        };
        let figure = fact(thousands(total), labels.infrastructure.findings.pick(total));
        if total == 0 {
            self.add(
                &words.section,
                (
                    words.none.clone(),
                    format!("{} {failed}", words.none_lead).trim().to_owned(),
                ),
                Frame::Headline {
                    figure,
                    rest,
                    rows: Vec::new(),
                },
                Vec::new(),
            );
            return;
        }
        let actions: Vec<Item> = risk
            .first
            .iter()
            .filter_map(|action| findings::action_item(pages, *action))
            .map(|action| Item {
                icon: action.icon,
                title: action.title.into_owned(),
                detail: action.detail,
                ..Item::default()
            })
            .collect();
        // Updates come first only when they are most of what is high.
        let title = match (&risk.updates, risk.first.first()) {
            (Some(updates), Some(Action::InstallUpdates)) => fill(
                &labels.slides.updates_title,
                &[("share", &percent(updates.findings, risk.severities[0]))],
            ),
            _ => message(&findings::first_lead(pages)).0,
        };
        let mut rows = vec![vec![cell(1.0, vec![findings::by_severity(pages)])]];
        if !actions.is_empty() {
            rows.push(vec![cell(
                1.0,
                // The topic over the title names it.
                vec![Panel::new(
                    "",
                    Chart::List {
                        items: actions,
                        large: true,
                    },
                )],
            )]);
        }
        let notes = risk
            .first
            .iter()
            .filter_map(|action| {
                let action = findings::action_item(pages, *action)
                    .zip(findings::action_check(pages, *action));
                let (item, check) = action?;
                let (guidance, _) = findings::guidance(pages, report.analysis.issues.get(check)?);
                Some(format!("{}: {}", item.title, guidance?.fix))
            })
            .collect();
        self.add(
            &words.first,
            (title, failed),
            Frame::Headline { figure, rest, rows },
            notes,
        );
    }

    /// Which groups and which checks the findings are in.
    fn affected(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let affected = pages.report.risk.affected;
        let row: Row = [
            findings::places(pages, usize::MAX),
            findings::by_check(pages, usize::MAX),
        ]
        .into_iter()
        .flatten()
        .map(|panel| cell(1.0, vec![panel]))
        .collect();
        if row.is_empty() || affected == 0 {
            return;
        }
        self.add(
            &labels.risk.affected_table,
            (
                counted(&labels.slides.affected_title, affected),
                String::new(),
            ),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    /// Microsoft's score, and what would raise it.
    fn score(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.risk;
        let mut beside: Vec<Card> = Vec::new();
        beside.extend(findings::score_ring(pages).map(|ring| vec![ring]));
        beside.extend(findings::benchmark(pages, usize::MAX).map(|shares| vec![shares]));
        if beside.is_empty() {
            return;
        }
        let mut row = vec![Cell {
            share: 1.0,
            cards: beside,
        }];
        let mut notes = Vec::new();
        if let Some(mut bars) = findings::to_win(pages, usize::MAX) {
            let note = pages.branding.labels.report.slides.to_win_note.clone();
            notes.push(std::mem::replace(&mut bars.note, note));
            row.push(cell(1.45, vec![bars]));
        }
        let best = pages.report.risk.score.as_ref().and_then(|score| {
            score
                .controls
                .first()
                .filter(|control| control.left() >= 0.05)
        });
        let title = match (best, findings::posture_lead(pages)) {
            (Some(control), _) => (
                fill(
                    &pages.branding.labels.report.slides.score_title,
                    &[
                        ("control", &control.name),
                        ("points", &findings::decimal(control.left())),
                    ],
                ),
                String::new(),
            ),
            (None, Some(done)) => message(&done),
            (None, None) => (words.benchmark_page.clone(), String::new()),
        };
        self.add(
            &words.posture,
            title,
            Frame::Charts { rows: vec![row] },
            notes,
        );
    }

    /// What policy asks for, and what Defender watches.
    fn posture(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.slides;
        let status = &pages.branding.tokens.palette.status;
        let risk = &pages.report.risk;
        let (met, evaluated) = risk.policy_met();
        let (on, total) = risk.plans_on();
        let title = match (evaluated > 0, total > 0) {
            (true, true) => fill(
                &words.policy_and_plans_title,
                &[
                    ("share", &percent(met, evaluated)),
                    ("percent", &percent(on, total)),
                ],
            ),
            (true, false) => fill(&words.policy_title, &[("share", &percent(met, evaluated))]),
            (false, true) => fill(&words.plans_title, &[("share", &percent(on, total))]),
            (false, false) => return,
        };
        let rings: Vec<Card> = [findings::policy_ring(pages), findings::plans_ring(pages)]
            .into_iter()
            .flatten()
            .map(|ring| vec![ring])
            .collect();
        let mut row = vec![Cell {
            share: 0.75,
            cards: rings,
        }];
        row.extend(findings::policy(pages, usize::MAX).map(|shares| cell(1.0, vec![shares])));
        if total > 0 {
            // Off in most places first: that is where there is something to do.
            let mut plans: Vec<_> = risk.plans.iter().collect();
            plans.sort_by_key(|plan| (std::cmp::Reverse(plan.off.len()), &plan.name));
            let plans = Panel::new(
                &words.plans,
                Chart::Stacks {
                    rows: plans
                        .iter()
                        .map(|plan| Stack {
                            label: findings::plan_name(pages, &plan.name).to_owned(),
                            value: fill(
                                &labels.risk.of,
                                &[
                                    ("part", &plan.on.len()),
                                    ("total", &(plan.on.len() + plan.off.len())),
                                ],
                            ),
                            parts: vec![
                                (plan.on.len(), status.pass.clone()),
                                (plan.off.len(), status.fail.clone()),
                            ],
                        })
                        .collect(),
                    thickness: 7.0,
                    full: true,
                    legend: vec![
                        (words.plan_on.clone(), status.pass.clone()),
                        (words.plan_off.clone(), status.fail.clone()),
                    ],
                },
            );
            row.push(cell(1.0, vec![plans]));
        }
        self.add(
            &words.policy_and_plans,
            (title, String::new()),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn roles(&mut self) {
        let pages = self.pages;
        let words = &pages.branding.labels.report.risk;
        let Some(holders) = findings::holders(pages) else {
            return;
        };
        let count = pages.report.risk.assignments.len();
        let title = findings::access_lead(pages).map_or_else(
            || (counted(&words.about_roles_page, count), String::new()),
            |lead| message(&lead),
        );
        self.add(
            &words.roles_page,
            title,
            Frame::Charts {
                rows: vec![vec![
                    cell(1.0, vec![holders]),
                    cell(1.35, vec![findings::roles(pages, usize::MAX)]),
                ]],
            },
            Vec::new(),
        );
    }

    fn savings(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.risk;
        let risk = &pages.report.risk;
        // The same suggestion for several resources is one thing to read.
        let mut suggested: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for advice in &risk.advice {
            suggested
                .entry(&advice.problem)
                .or_default()
                .push(&advice.resource_id);
        }
        let advice = (!suggested.is_empty()).then(|| {
            Panel::new(
                &words.advice,
                Chart::List {
                    items: suggested
                        .iter()
                        .map(|(problem, ids)| {
                            let subject = findings::subject(pages, ids[0]);
                            Item {
                                icon: subject.icon,
                                title: (*problem).to_owned(),
                                // One can be named; more can only be counted.
                                detail: if ids.len() == 1 {
                                    [subject.name, subject.place]
                                        .into_iter()
                                        .filter(|text| !text.is_empty())
                                        .collect::<Vec<_>>()
                                        .join(" · ")
                                } else {
                                    counted(&words.resources, ids.len())
                                },
                                ..Item::default()
                            }
                        })
                        .collect(),
                    large: false,
                },
            )
        });
        let saved = findings::saved(pages);
        // Amounts in two currencies do not add up to one figure.
        if let [(currency, total)] = saved[..]
            && let Some(best) = risk.savings.first()
        {
            let offer = findings::offer_name(pages, &best.kind, &best.sku, &best.problem);
            let mut offers = findings::savings(pages, currency, usize::MAX);
            // Where the estimates come from is for the speaker to say.
            let note = std::mem::take(&mut offers.note);
            let mut rows = vec![vec![cell(1.0, vec![offers])]];
            rows.extend(advice.map(|panel| vec![cell(1.0, vec![panel])]));
            self.add(
                &words.cost_page,
                (
                    fill(&labels.slides.best_offer, &[("name", &offer)]),
                    String::new(),
                ),
                Frame::Headline {
                    figure: fact(
                        thousands(total.round().max(0.0) as usize),
                        fill(&labels.slides.a_year, &[("name", &currency)])
                            .trim()
                            .to_owned(),
                    ),
                    rest: Vec::new(),
                    rows,
                },
                vec![note],
            );
            return;
        }
        let mut row: Row = saved
            .iter()
            .map(|(currency, _)| cell(1.0, vec![findings::savings(pages, currency, usize::MAX)]))
            .collect();
        row.extend(advice.map(|panel| cell(1.0, vec![panel])));
        if row.is_empty() {
            return;
        }
        self.add(
            &words.cost_page,
            (words.advice.clone(), String::new()),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn coming(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.risk;
        let Some(today) = findings::snapshot_day(pages) else {
            return;
        };
        let notices = &pages.report.risk.notices;
        if notices.is_empty() {
            return;
        }
        // Most titles name the service and the kind of change already.
        let items: Vec<Item> = notices
            .iter()
            .filter(|notice| !findings::has_passed(notice, today))
            .map(|notice| Item {
                title: notice.title.clone(),
                value: notice.date.map_or_else(
                    || words.undated.clone(),
                    |date| date.format(&labels.slides.day).to_string(),
                ),
                ..Item::default()
            })
            .collect();
        let mut row: Row = findings::by_month(pages, today)
            .map(|panel| cell(1.0, vec![panel]))
            .into_iter()
            .collect();
        if !items.is_empty() {
            row.push(cell(
                1.3,
                vec![Panel::new(
                    &words.upcoming,
                    Chart::List {
                        items,
                        large: false,
                    },
                )],
            ));
        }
        self.add(
            &words.coming,
            message(&findings::coming_lead(pages, today).join(" ")),
            Frame::Charts { rows: vec![row] },
            Vec::new(),
        );
    }

    fn finding_changes(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.risk;
        let palette = &pages.branding.tokens.palette;
        let Some(diff) = &pages.report.changes else {
            return;
        };
        let (new, gone) = (diff.findings.added.len(), diff.findings.resolved.len());
        if new + gone == 0 {
            return;
        }
        let figures: Row = [(new, &words.changes_new), (gone, &words.changes_gone)]
            .into_iter()
            .map(|(count, label)| {
                cell(
                    1.0,
                    vec![Panel::new(
                        "",
                        Chart::Number {
                            value: thousands(count),
                            label: label.clone(),
                        },
                    )],
                )
            })
            .collect();
        let legend = vec![
            (words.column_new.clone(), palette.status.fail.clone()),
            (words.column_gone.clone(), palette.status.pass.clone()),
        ];
        let checks = Panel::new(
            &words.changes_table,
            Chart::Stacks {
                rows: findings::changed_checks(pages)
                    .into_iter()
                    .map(|(name, new, gone)| Stack {
                        label: name,
                        value: thousands(new + gone),
                        parts: vec![
                            (new, palette.status.fail.clone()),
                            (gone, palette.status.pass.clone()),
                        ],
                    })
                    .collect(),
                thickness: 11.0,
                full: false,
                legend,
            },
        );
        let date = dated(&diff.base.created_at, &labels.document.date);
        self.add(
            &words.changes,
            message(&fill(&words.changes_lead, &[("date", &date)])),
            Frame::Charts {
                rows: vec![figures, vec![cell(1.0, vec![checks])]],
            },
            Vec::new(),
        );
    }

    /// What the figures rest on.
    fn closing(&mut self) {
        let pages = self.pages;
        let labels = &pages.branding.labels.report;
        let words = &labels.slides;
        let runs = &pages.report.analysis.query_runs;
        if runs.is_empty() {
            return;
        }
        let failed = runs.iter().filter(|run| run.error.is_some()).count();
        let date = dated(&pages.report.created_at, &labels.document.date);
        let lead = if failed == 0 {
            fill(&words.closing_whole, &[("date", &date)])
        } else {
            fill(
                words.closing_failed.pick(failed),
                &[("date", &date), ("count", &failed)],
            )
        };
        let read: u64 = runs.iter().filter_map(|run| run.row_count).sum();
        self.add(
            "",
            (counted(&words.closing, runs.len()), lead),
            Frame::Cover {
                facts: vec![
                    fact(
                        thousands(usize::try_from(read).unwrap_or(usize::MAX)),
                        &words.rows_read,
                    ),
                    fact(words.detail_in.clone(), &words.detail),
                ],
            },
            Vec::new(),
        );
    }
}

fn fact(value: impl Into<String>, label: impl Into<String>) -> Fact {
    Fact {
        value: value.into(),
        label: label.into(),
    }
}

fn cell(share: f64, panels: Vec<Panel>) -> Cell {
    Cell {
        share,
        cards: vec![panels],
    }
}

/// A lead as a title and what follows it. The first sentence is the message.
fn message(lead: &str) -> (String, String) {
    let lead = lead.replace("**", "");
    let (title, rest) = lead.split_once(". ").unwrap_or((&lead, ""));
    (
        title.trim_end_matches('.').to_owned(),
        rest.trim().to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_message_takes_the_first_sentence_as_the_title() {
        assert_eq!(
            message("**8 pairs** overlap. They cannot be peered."),
            (
                "8 pairs overlap".to_owned(),
                "They cannot be peered.".to_owned()
            )
        );
        assert_eq!(
            message("Runs v1.2 today."),
            ("Runs v1.2 today".to_owned(), String::new())
        );
    }
}
