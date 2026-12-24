//! The Infrastructure report: what is deployed, where it runs and how it
//! connects. It names problems only where they shape the estate, such as
//! ranges that overlap; the Findings report ranks what to fix.

use std::borrow::Cow;

use super::*;
use crate::labels::edge_label;
use crate::model::azure_types::display_name;
use crate::model::azure_values::{display_location, region_catalogue};
use crate::report::NameCount;
use crate::report::figure::{Bar, Chart, Span};
use crate::report::insight::{GroupInsight, SubscriptionInsight};

/// Rows an address-space figure holds before it runs past one page.
const SPANS_PER_FIGURE: usize = 16;
/// Networks a pair chart can name on both sides and still be read.
const MOST_PAIRED: usize = 14;

pub(super) fn compose(pages: &mut Pages<'_>) {
    front(pages);
    if pages.everything {
        back(pages);
    }
}

pub(super) fn front(pages: &mut Pages<'_>) {
    glance(pages);
    networks(pages);
    connections(pages);
    compute(pages);
    services(pages);
    if pages.everything || pages.kind == ReportKind::Full {
        // The subscriptions lead into the lists behind them.
        websites(pages);
        changes(pages);
        subscriptions(pages);
    } else {
        subscriptions(pages);
        websites(pages);
        changes(pages);
    }
}

/// Every network, connection and resource.
pub(super) fn back(pages: &mut Pages<'_>) {
    register::networks(pages);
    register::connections(pages);
    register::resources(pages);
}

/// The whole estate, by service family.
pub(super) fn composition(pages: &Pages<'_>) -> Panel {
    Panel::new(
        &pages.branding.labels.report.infrastructure.composition,
        Chart::Split {
            parts: pages.family_parts(&pages.report.insight.mix),
        },
    )
}

fn glance(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.infrastructure;
    let report = pages.report;
    let insight = &report.insight;
    if report.totals.resources == 0 {
        pages.page("glance", &words.section, &words.glance, &[]);
        pages.blocks.push(Block::EmptyState {
            text: Cow::Borrowed(&pages.branding.labels.report.document.nothing),
        });
        return;
    }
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
    let (mapped, _) = on_map(pages);
    if let Some(region) = mapped.iter().max_by_key(|location| location.count) {
        lead.push(fill(
            &words.glance_region,
            &[
                ("share", &percent(region.count, report.totals.resources)),
                ("region", &region.display),
            ],
        ));
    }
    pages.page("glance", &words.section, &words.glance, &lead);
    pages.about(&words.about_glance);

    let connections = report.analysis.relationships.len();
    pages.statistics(
        [
            (report.totals.resources, &words.resources),
            (report.totals.resource_groups, &words.groups),
            (connections, &words.connections),
            (insight.networks.len(), &words.networks_count),
        ]
        .into_iter()
        .map(|(count, noun)| (thousands(count), noun.pick(count)))
        .collect(),
    );
    pages.figure(&[composition(pages)]);
    pages.figure(&[by_subscription(pages, 6), largest_groups(pages, 6)]);
    if let Some(map) = world(pages) {
        pages.figure(&[map]);
    }
}

/// The recorded places that are on the map, and those that are not.
pub(super) fn on_map<'a>(pages: &Pages<'a>) -> (Vec<&'a NameCount>, Vec<&'a NameCount>) {
    pages
        .report
        .location_counts
        .iter()
        .partition(|location| region_catalogue().contains_key(&location.name.to_ascii_lowercase()))
}

pub(super) fn by_subscription(pages: &Pages<'_>, most: usize) -> Panel {
    let (rows, cut) = pages.first(&pages.report.insight.subscriptions, most);
    Panel::new(
        &pages.branding.labels.report.infrastructure.by_subscription,
        Chart::Stacks {
            rows: rows
                .iter()
                .map(|s| pages.family_stack(&s.name, &s.mix))
                .collect(),
            thickness: 13.0,
            full: false,
            legend: Vec::new(),
        },
    )
    .note(cut)
}

pub(super) fn largest_groups(pages: &Pages<'_>, most: usize) -> Panel {
    let groups: Vec<&GroupInsight> = pages.report.insight.groups.iter().collect();
    groups_of(pages, &groups, most)
}

/// The largest of `groups`, which the title says without a count of the rest.
pub(super) fn groups_of(pages: &Pages<'_>, groups: &[&GroupInsight], most: usize) -> Panel {
    Panel::new(
        &pages.branding.labels.report.infrastructure.largest_groups,
        Chart::Stacks {
            rows: groups
                .iter()
                .take(most)
                .map(|g| pages.family_stack(group_name(pages, g), &g.mix))
                .collect(),
            thickness: 9.0,
            full: false,
            legend: Vec::new(),
        },
    )
    .partial()
}

pub(super) fn world(pages: &Pages<'_>) -> Option<Panel> {
    let words = &pages.branding.labels.report.infrastructure;
    let (mapped, unmapped) = on_map(pages);
    if mapped.is_empty() {
        return None;
    }
    let elsewhere: usize = unmapped.iter().map(|location| location.count).sum();
    let map = Panel::new(
        &words.map,
        Chart::Map {
            locations: mapped.into_iter().cloned().collect(),
        },
    );
    Some(if elsewhere > 0 {
        map.note(counted(&words.map_note, elsewhere))
    } else {
        map
    })
}

fn networks(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.infrastructure;
    if pages.report.insight.networks.is_empty() {
        return;
    }
    let lead = networks_lead(pages);
    pages.page("networks", &words.section, &words.networks, &[lead]);
    pages.about(&words.about_networks);

    let rows = spans(pages);
    let figures = rows.len().div_ceil(SPANS_PER_FIGURE);
    for (index, rows) in rows.chunks(SPANS_PER_FIGURE).enumerate() {
        let panel = address_space(pages, rows.to_vec());
        pages.figure(&[if index + 1 == figures {
            panel.note(&words.address_space_note)
        } else {
            panel
        }]);
    }

    let row: Vec<Panel> = [overlapping(pages), endpoints(pages, 8)]
        .into_iter()
        .flatten()
        .collect();
    pages.figure(&row);
}

pub(super) fn networks_lead(pages: &Pages<'_>) -> String {
    let words = &pages.branding.labels.report.infrastructure;
    let insight = &pages.report.insight;
    match (insight.networks.len(), insight.overlaps.len()) {
        (1, _) => words.networks_single.clone(),
        (_, 0) => words.networks_clear.clone(),
        (_, pairs) => counted(&words.networks_overlap, pairs),
    }
}

/// How much of each network's addresses is taken, in the order they are kept.
pub(super) fn spans(pages: &Pages<'_>) -> Vec<Span> {
    let words = &pages.branding.labels.report.infrastructure;
    let insight = &pages.report.insight;
    insight
        .networks
        .iter()
        .enumerate()
        .map(|(index, network)| {
            let mut detail = Vec::new();
            if let Some(range) = network.prefixes.first() {
                detail.push(if network.prefixes.len() > 1 {
                    fill(
                        &words.more_ranges,
                        &[("range", range), ("count", &(network.prefixes.len() - 1))],
                    )
                } else {
                    range.clone()
                });
            }
            detail.push(counted(&words.subnets, network.subnets));
            if network.peerings > 0 {
                detail.push(counted(&words.peerings, network.peerings));
            }
            let overlaps = insight.overlaps_of(index);
            Span {
                label: network.name.clone(),
                detail: detail.join(" · "),
                pieces: network.taken.clone(),
                value: network
                    .allocated()
                    .map_or_else(|| "0%".to_owned(), crate::model::share_text),
                flag: if overlaps > 0 {
                    overlaps.to_string()
                } else {
                    words.no_overlaps.clone()
                },
                flagged: overlaps > 0,
            }
        })
        .collect()
}

pub(super) fn address_space(pages: &Pages<'_>, rows: Vec<Span>) -> Panel {
    let words = &pages.branding.labels.report.infrastructure;
    let palette = &pages.branding.tokens.palette;
    Panel::new(
        &words.address_space,
        Chart::Spans {
            headings: [
                words.column_network.clone(),
                words.column_allocated.clone(),
                words.column_overlaps.clone(),
            ],
            rows,
            color: palette.bar.clone(),
            flag_color: palette.severity.medium.mark.clone(),
        },
    )
}

/// Which networks overlap. Only those that take part, so a large estate stays
/// readable.
pub(super) fn overlapping(pages: &Pages<'_>) -> Option<Panel> {
    let insight = &pages.report.insight;
    let taking_part: Vec<usize> = (0..insight.networks.len())
        .filter(|index| insight.overlaps_of(*index) > 0)
        .collect();
    let paired = &taking_part[..taking_part.len().min(MOST_PAIRED)];
    if paired.is_empty() {
        return None;
    }
    let at = |network: usize| paired.iter().position(|index| *index == network);
    let panel = Panel::new(
        &pages.branding.labels.report.infrastructure.overlap_pairs,
        Chart::Pairs {
            names: paired
                .iter()
                .map(|index| insight.networks[*index].name.clone())
                .collect(),
            pairs: insight
                .overlaps
                .iter()
                .filter_map(|(a, b)| Some((at(*a)?, at(*b)?)))
                .collect(),
            color: pages.branding.tokens.palette.severity.medium.mark.clone(),
        },
    );
    Some(if taking_part.len() > paired.len() {
        panel.note(pages.showing(paired.len(), taking_part.len()))
    } else {
        panel
    })
}

pub(super) fn endpoints(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.infrastructure;
    let targets = &pages.report.insight.endpoint_targets;
    let color = &pages.branding.tokens.palette.bar;
    (!targets.is_empty()).then(|| {
        Panel::new(
            &words.endpoints,
            Chart::Bars {
                rows: targets
                    .iter()
                    .take(most)
                    .map(|(azure_type, count)| bar(display_name(azure_type), "", *count, color))
                    .collect(),
            },
        )
        .note(&words.endpoints_note)
    })
}

/// How many connections there are, and how many leave their resource group.
pub(super) fn connection_counts(pages: &Pages<'_>) -> (usize, usize) {
    let links = &pages.report.analysis.relationships;
    let cross = links.iter().filter(|r| r.crosses_group()).count();
    (cross, links.len())
}

pub(super) fn links(pages: &Pages<'_>, most: usize) -> Panel {
    let labels = &pages.branding.labels;
    let color = &pages.branding.tokens.palette.bar;
    let (links, cut) = pages.first(&pages.report.insight.links, most);
    Panel::new(
        &labels.report.infrastructure.links,
        Chart::Bars {
            rows: links
                .iter()
                .map(|(kind, count)| bar(&sentence(edge_label(*kind, labels)), "", *count, color))
                .collect(),
        },
    )
    .note(cut)
}

pub(super) fn shared(pages: &Pages<'_>, most: usize) -> Option<Panel> {
    let words = &pages.branding.labels.report.infrastructure;
    let color = &pages.branding.tokens.palette.bar;
    let targets = &pages.report.insight.shared;
    (!targets.is_empty()).then(|| {
        Panel::new(
            &words.shared,
            Chart::Bars {
                rows: targets
                    .iter()
                    .take(most)
                    .map(|target| {
                        bar(
                            pages.report.analysis.display_name(&target.id),
                            &fill(&words.shared_detail, &[("groups", &target.groups)]),
                            target.consumers,
                            color,
                        )
                    })
                    .collect(),
            },
        )
        .note(&words.shared_note)
    })
}

fn connections(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.infrastructure;
    let (cross, total) = connection_counts(pages);
    if total == 0 {
        return;
    }
    pages.page(
        "connections",
        &words.section,
        &words.connected,
        &[fill(
            &words.connected_lead,
            &[("cross", &cross), ("total", &total)],
        )],
    );
    pages.about(&words.about_connected);
    let row: Vec<Panel> = [Some(links(pages, 12)), shared(pages, 6)]
        .into_iter()
        .flatten()
        .collect();
    pages.figure(&row);
    let pictures: Vec<&DiagramAsset> = pages
        .diagrams
        .iter()
        .filter(|asset| asset.slug == "peerings")
        .collect();
    for asset in pictures {
        pages.blocks.push(Block::Picture {
            id: String::new(),
            title: Cow::Borrowed(&words.network_diagram),
            lead: Cow::Borrowed(&words.network_diagram_lead),
            note: String::new(),
            slug: Some(Cow::Borrowed(&asset.slug)),
        });
    }
}

fn compute(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.infrastructure;
    let palette = &pages.branding.tokens.palette;
    let insight = &pages.report.insight;
    let machines = &insight.machines;
    if pages.report.totals.resources == 0 {
        return;
    }
    let lead = backup_lead(pages);
    pages.page("compute", &words.section, &words.compute, &[lead]);
    pages.about(&words.about_compute);
    let known = |value: &Option<String>| match value {
        Some(value) => Cow::Owned(value.clone()),
        None => Cow::Borrowed(words.unknown.as_str()),
    };
    pages.table(
        Grid::new(
            &words.machines,
            &[
                (&words.column_machine, false),
                (&words.column_size, false),
                (&words.column_system, false),
                (&words.column_state, false),
                (&words.column_backup, false),
                (&words.column_findings, true),
            ],
        )
        .inventory()
        .rows(machines.iter().map(|machine| {
            vec![
                Field::icon("microsoft.compute/virtualmachines", machine.name.as_str())
                    .over(
                        machine
                            .group
                            .clone()
                            .unwrap_or_else(|| words.no_group.clone()),
                    )
                    .to(pages.record(&machine.id)),
                Field::text(match &machine.size {
                    // Every size starts with it, so it tells sizes apart by
                    // nothing.
                    Some(size) => {
                        Cow::Owned(size.strip_prefix("Standard_").unwrap_or(size).to_owned())
                    }
                    None => known(&None),
                }),
                Field::text(known(&machine.system)),
                Field::text(match &machine.state {
                    Some(state) => Cow::Owned(sentence(state.strip_prefix("VM ").unwrap_or(state))),
                    None => known(&None),
                }),
                match machine.backed_up {
                    Some(true) => Field::dot(&palette.status.pass, words.backup_seen.as_str()),
                    Some(false) => {
                        Field::dot(&palette.severity.medium.mark, words.backup_none.as_str())
                    }
                    None => Field::dot(&palette.status.unknown, words.backup_not_checked.as_str()),
                },
                Field::number(machine.findings),
            ]
        })),
    );

    let row: Vec<Panel> = [storage(pages), Some(tags(pages, 8))]
        .into_iter()
        .flatten()
        .collect();
    pages.figure(&row);
}

/// Whether the machines are backed up, as far as could be seen.
pub(super) fn backup_lead(pages: &Pages<'_>) -> String {
    let words = &pages.branding.labels.report.infrastructure;
    let machines = &pages.report.insight.machines;
    let missing = machines
        .iter()
        .filter(|m| m.backed_up == Some(false))
        .count();
    if machines.is_empty() {
        words.no_machines.clone()
    } else if machines.iter().any(|m| m.backed_up.is_none()) {
        words.backup_unknown.clone()
    } else if missing == 0 {
        words.backup_all.clone()
    } else {
        fill(
            words.backup_missing.pick(missing),
            &[("count", &missing), ("total", &machines.len())],
        )
    }
}

pub(super) fn storage(pages: &Pages<'_>) -> Option<Panel> {
    let words = &pages.branding.labels.report.infrastructure;
    let copies = &pages.report.insight.storage_copies;
    let color = pages.family_color(Family::Data);
    (!copies.is_empty()).then(|| {
        Panel::new(
            &words.storage,
            Chart::Bars {
                rows: copies
                    .iter()
                    .map(|(sku, count)| {
                        let name = words.storage_copies.get(sku);
                        bar(
                            name.unwrap_or(sku),
                            if name.is_some() { sku } else { "" },
                            *count,
                            &color,
                        )
                    })
                    .collect(),
            },
        )
    })
}

pub(super) fn tags(pages: &Pages<'_>, most: usize) -> Panel {
    let words = &pages.branding.labels.report.infrastructure;
    let color = &pages.branding.tokens.palette.bar;
    let (subscriptions, cut) = pages.first(&pages.report.insight.subscriptions, most);
    let mut tagged: Vec<&SubscriptionInsight> =
        subscriptions.iter().filter(|s| s.resources > 0).collect();
    tagged.sort_by_key(|s| std::cmp::Reverse(percent(s.tagged, s.resources)));
    Panel::new(
        &words.tags,
        Chart::Bars {
            rows: tagged
                .iter()
                .map(|s| {
                    let share = percent(s.tagged, s.resources);
                    Bar {
                        label: s.name.clone(),
                        detail: fill(
                            &words.tags_detail,
                            &[("tagged", &s.tagged), ("total", &s.resources)],
                        ),
                        value: format!("{share}%"),
                        length: share as f64,
                        rest: (100 - share) as f64,
                        color: color.clone(),
                    }
                })
                .collect(),
        },
    )
    .note(cut)
}

/// How many databases anyone may try to reach.
pub(super) fn databases_lead(pages: &Pages<'_>) -> Option<String> {
    let words = &pages.branding.labels.report.infrastructure;
    let databases = &pages.report.insight.databases;
    let open = databases.iter().filter(|d| d.public == Some(true)).count();
    (!databases.is_empty()).then(|| {
        if open > 0 {
            counted(&words.services_open, open)
        } else {
            words.services_closed.clone()
        }
    })
}

fn services(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.infrastructure;
    let palette = &pages.branding.tokens.palette;
    let insight = &pages.report.insight;
    if insight.applications.is_empty() && insight.databases.is_empty() {
        return;
    }
    let lead: Vec<String> = databases_lead(pages).into_iter().collect();
    pages.page("services", &words.section, &words.services, &lead);
    pages.about(&words.about_services);
    let group = |name: &Option<String>| name.clone().unwrap_or_else(|| words.no_group.clone());
    pages.table(
        Grid::new(
            &words.databases,
            &[
                (&words.column_database, false),
                (&words.column_kind, false),
                (&words.column_plan, false),
                (&words.column_public, false),
            ],
        )
        .inventory()
        .rows(insight.databases.iter().map(|d| {
            vec![
                Field::icon(&d.azure_type, d.name.as_str())
                    .over(group(&d.group))
                    .to(pages.record(&d.id)),
                Field::text(d.kind.as_str()),
                Field::text(match d.databases {
                    Some(count) if count > 0 => Cow::Owned(counted(&words.databases_held, count)),
                    _ => Cow::Borrowed(d.plan.as_deref().unwrap_or("–")),
                }),
                match d.public {
                    Some(true) => {
                        Field::dot(&palette.severity.medium.mark, words.public_allowed.as_str())
                    }
                    Some(false) => Field::dot(&palette.status.pass, words.public_blocked.as_str()),
                    None => Field::dot(&palette.status.unknown, words.unknown.as_str()),
                },
            ]
        })),
    );
    pages.table(
        Grid::new(
            &words.applications,
            &[
                (&words.column_application, false),
                (&words.column_kind, false),
                (&words.column_plan, false),
                (&words.column_state, false),
            ],
        )
        .inventory()
        .rows(insight.applications.iter().map(|a| {
            vec![
                Field::icon(&a.azure_type, a.name.as_str())
                    .over(group(&a.group))
                    .to(pages.record(&a.id)),
                Field::text(a.kind.as_str()),
                Field::text(a.plan.as_deref().unwrap_or("–")),
                Field::text(a.state.as_deref().unwrap_or("–")),
            ]
        })),
    );
}

fn subscriptions(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let palette = &pages.branding.tokens.palette;
    let report = pages.report;
    let insight = &report.insight;
    for (index, subscription) in insight.subscriptions.iter().enumerate() {
        if subscription.resources == 0 {
            continue;
        }
        let groups: Vec<&GroupInsight> = insight
            .groups
            .iter()
            .filter(|g| g.subscription_id == subscription.id)
            .collect();
        let lead = groups.first().map(|largest| {
            fill(
                &words.subscription_lead,
                &[
                    (
                        "share",
                        &percent(subscription.resources, report.totals.resources),
                    ),
                    ("group", &group_name(pages, largest)),
                ],
            )
        });
        pages.page(
            format!("subscription-{index}"),
            &words.subscription_section,
            &subscription.name,
            &lead.into_iter().collect::<Vec<_>>(),
        );
        pages.about(counted(&words.about_subscription, subscription.groups));
        let findings: usize = subscription.severities.iter().sum();
        pages.statistics(vec![
            (
                thousands(subscription.resources),
                words.resources.pick(subscription.resources),
            ),
            (
                thousands(subscription.groups),
                words.groups.pick(subscription.groups),
            ),
            (
                format!("{}%", percent(subscription.tagged, subscription.resources)),
                &words.tagged,
            ),
            (thousands(findings), words.findings.pick(findings)),
        ]);
        pages.figure(&[Panel::new(
            &words.composition,
            Chart::Split {
                parts: pages.family_parts(&subscription.mix),
            },
        )]);
        let largest = groups_of(pages, &groups, 5);
        let (regions, regions_cut) = pages.first(&subscription.regions, 6);
        let regions = Panel::new(
            &words.regions,
            Chart::Bars {
                rows: regions
                    .iter()
                    .map(|(region, count)| {
                        let name = region
                            .as_deref()
                            .map_or(Cow::Borrowed(words.unknown.as_str()), display_location);
                        bar(&name, "", *count, &palette.bar)
                    })
                    .collect(),
            },
        )
        .note(regions_cut);
        pages.figure(&[largest, regions]);
        pages.table(
            Grid::new(
                &words.group_table,
                &[
                    (&words.column_name, false),
                    (&words.column_mostly, false),
                    (&words.column_resources, true),
                    (&words.column_connections, true),
                    (&words.column_findings, true),
                ],
            )
            .inventory()
            .note(words.group_table_note.as_str())
            .rows(groups.iter().map(|group| {
                vec![
                    Field::text(group_name(pages, group).to_owned())
                        .to(register::group_anchor(pages, group)),
                    Field::text(mostly(&group.mix, &labels.report.families)),
                    Field::number(group.resources),
                    Field::number(group.connections),
                    Field::number(group.severities.iter().sum()),
                ]
            })),
        );
        // A full report draws each group beside its resources instead.
        if !pages.everything {
            studies(pages, &groups);
        }
    }
}

/// The groups worth a picture of their own.
fn studies<'a>(pages: &mut Pages<'a>, groups: &[&'a GroupInsight]) {
    for group in groups {
        if let Some(slug) = drawing(pages, group) {
            let lead = study_lead(pages, group);
            pages.blocks.push(Block::Picture {
                id: String::new(),
                title: Cow::Owned(group_name(pages, group).to_owned()),
                lead: Cow::Owned(lead),
                note: String::new(),
                slug: Some(slug),
            });
        }
    }
}

/// The diagram of one group, when it has been drawn.
pub(super) fn drawing<'a>(pages: &Pages<'a>, group: &GroupInsight) -> Option<Cow<'a, str>> {
    pages
        .diagrams
        .iter()
        .find(|d| d.slug.starts_with("rg-") && d.group_key.as_deref() == Some(&group.key))
        .map(|asset| Cow::Borrowed(asset.slug.as_str()))
}

/// What a group holds, in a sentence or two.
pub(super) fn study_lead(pages: &Pages<'_>, group: &GroupInsight) -> String {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let mut lead = vec![if group.types > 1 {
        fill(
            &words.study,
            &[
                ("resources", &group.resources),
                ("types", &group.types),
                (
                    "family",
                    &mostly(&group.mix, &labels.report.families).to_lowercase(),
                ),
            ],
        )
    } else {
        counted(&words.group_lead, group.resources)
    }];
    if group.connections > 0 {
        lead.push(counted(&words.study_links, group.connections));
    }
    lead.join(" ")
}

fn websites(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let sites = &pages.report.websites;
    let rows = sites.rows(labels);
    if rows.is_empty() {
        return;
    }
    pages.page(
        "websites",
        &words.section,
        &words.websites,
        &[counted(&words.websites_lead, rows.len())],
    );
    pages.about(&words.about_websites);
    let items: Vec<GalleryItem<'_>> = rows
        .iter()
        .filter_map(|row| {
            let capture = sites.captures.get(&row.target)?;
            (!capture.png.is_empty()).then(|| GalleryItem {
                slug: sites.image_slug(&capture.url),
                png: &capture.png,
                caption: Cow::Owned(address(&capture.url).to_owned()),
                // A refresh that failed leaves the older picture standing.
                detail: Cow::Owned(match &capture.captured_at {
                    Some(taken) => format!(
                        "{} · {}",
                        row.resource_name,
                        dated(taken, &labels.report.document.date)
                    ),
                    None => row.resource_name.clone(),
                }),
            })
        })
        .collect();
    if !items.is_empty() {
        pages.blocks.push(Block::Gallery { items });
    }
    pages.table(
        Grid::new(
            &words.website_table,
            &[
                (&words.column_address, false),
                (&words.column_owner, false),
                (&words.column_picture, false),
            ],
        )
        .rows(rows.into_iter().map(|row| {
            let linked = row.target.starts_with("https://") || row.target.starts_with("http://");
            let field = Field::text(address(&row.target).to_owned());
            vec![
                if linked {
                    field.external(row.target)
                } else {
                    field
                },
                Field::text(row.resource_name),
                Field::text(row.status),
            ]
        })),
    );
}

fn changes(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let Some(diff) = &pages.report.changes else {
        return;
    };
    let date = dated(&diff.base.created_at, &labels.report.document.date);
    let resources = &diff.resources;
    let counts = [
        (resources.added.len(), &words.changes_added),
        (resources.removed.len(), &words.changes_removed),
        (resources.changed.len(), &words.changes_changed),
    ];
    let still = counts.iter().all(|(count, _)| *count == 0);
    pages.page(
        "changes",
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
    pages.statistics(
        counts
            .into_iter()
            .map(|(count, noun)| (thousands(count), noun.as_str()))
            .collect(),
    );
    let columns = [
        (words.column_resource.as_str(), false),
        (words.column_type.as_str(), false),
        (words.column_group.as_str(), false),
    ];
    let cells = |r: &'_ crate::model::diff::ResourceRef| {
        vec![
            Field::icon(&r.azure_type, r.name.clone()),
            Field::text(display_name(&r.azure_type).to_owned()),
            Field::text(
                r.resource_group
                    .clone()
                    .unwrap_or_else(|| words.no_group.clone()),
            ),
        ]
    };
    for (title, rows) in [
        (&words.added, &resources.added),
        (&words.removed, &resources.removed),
    ] {
        pages.table(Grid::new(title, &columns).rows(rows.iter().map(cells)));
    }
    let mut changed: Vec<_> = resources.changed.iter().collect();
    changed.sort_by(|a, b| {
        (b.fields.len().cmp(&a.fields.len()))
            .then_with(|| a.resource.name.cmp(&b.resource.name))
            .then_with(|| a.resource.id.cmp(&b.resource.id))
    });
    let mut wider = columns.to_vec();
    wider.push((&words.column_settings, true));
    pages.table(
        Grid::new(&words.changed, &wider).rows(changed.into_iter().map(|change| {
            let mut row = cells(&change.resource);
            row.push(Field::number(change.fields.len()));
            row
        })),
    );
}

pub(super) fn group_name<'a>(pages: &Pages<'a>, group: &'a GroupInsight) -> &'a str {
    group
        .name
        .as_deref()
        .unwrap_or(&pages.branding.labels.report.infrastructure.no_group)
}

pub(super) fn bar(label: &str, detail: &str, count: usize, color: &str) -> Bar {
    Bar {
        label: label.to_owned(),
        detail: detail.to_owned(),
        value: thousands(count),
        length: count as f64,
        rest: 0.0,
        color: color.to_owned(),
    }
}

/// Whole percent, cut as [`governance::percent`] cuts it so that a report and
/// the app agree, except that a part of something is never nothing.
///
/// [`governance::percent`]: crate::report::governance::percent
pub(in crate::report) fn percent(part: usize, whole: usize) -> usize {
    let cut = crate::report::governance::percent(part, whole) as usize;
    if part > 0 && whole > 0 {
        cut.max(1)
    } else {
        cut
    }
}

/// The same for a share that is not made of counts, such as a score.
pub(super) fn whole_percent(share: f64) -> usize {
    // Enough to undo what a division loses: 0.29 * 100 is under 29.
    (share * 100.0 + 1e-6).floor().max(0.0) as usize
}

/// An address without the parts every address has.
pub(super) fn address(url: &str) -> &str {
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    host.strip_suffix('/').unwrap_or(host)
}

pub(super) fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_percent_never_hides_a_part_or_claims_the_whole() {
        assert_eq!(percent(0, 338), 0);
        assert_eq!(percent(1, 338), 1);
        assert_eq!(percent(337, 338), 99);
        assert_eq!(percent(338, 338), 100);
        assert_eq!(percent(5, 0), 0);
        // 55.9, which the app shows as 55.
        assert_eq!(percent(189, 338), 55);
        assert_eq!(whole_percent(0.29), 29);
        assert_eq!(whole_percent(0.467), 46);
    }

    #[test]
    fn unit_address_drops_the_scheme_and_a_bare_slash() {
        assert_eq!(address("https://a.example.com/"), "a.example.com");
        assert_eq!(address("a.example.com/path"), "a.example.com/path");
    }
}
