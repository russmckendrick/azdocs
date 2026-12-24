//! The draw.io workbook: which sheets it has, what each is called, and the
//! index that leads to them. [`super::drawio`] draws them.

use std::collections::{BTreeMap, BTreeSet};

use super::drawio::{
    Body, Book, Fact, GroupCard, GroupRow, Heading, ImageLabel, ImageSheet, Index, LabelColors,
    Look, Sheet, Start, render_book,
};
use super::graph::{EdgeStyle, scoped_resources};
use super::page::DiagramDetail;
use super::{DiagramScope, EstateGraph};
use crate::error::StoreError;
use crate::labels::{Labels, fill};
use crate::model::{Resource, azure_values};
use crate::report::details::group_key;
use crate::report::theme::{ThemeTokens, Tone};
use crate::report::world_map;
use crate::store::Store;

/// Wide enough that a label beside each marker still leaves the coastline
/// readable.
const MAP_WIDTH: f64 = 1280.0;

/// A tab is a handle, not a heading: the sheet gives the whole name.
const LONGEST_TAB: usize = 40;

/// More lines than this across one group's sheet cannot be followed. They are
/// on the sheets for private links and security groups, a row each.
const MOST_LINKS: usize = 3;

/// A sheet that is drawn from a graph, and its words.
pub struct Picture {
    pub tab: String,
    /// File name for the formats that hold one picture each.
    pub slug: String,
    eyebrow: String,
    title: String,
    detail: String,
    portal: Option<String>,
    pub graph: EstateGraph,
}

struct Map {
    figure: world_map::MapFigure,
    labels: Vec<ImageLabel>,
    caption: Option<String>,
    locations: usize,
}

struct Group {
    name: String,
    resources: usize,
    /// Which of the group pictures is its own.
    picture: Option<usize>,
}

struct Subscription {
    name: String,
    resources: usize,
    groups: Vec<Group>,
}

/// Everything in the workbook, before it is written.
pub struct Workbook<'a> {
    /// About the whole estate: its networks, private links, security groups.
    estate: Vec<(Picture, String, &'static str)>,
    map: Option<Map>,
    /// One for each resource group with something in it, in the index's order.
    groups: Vec<Picture>,
    subscriptions: Vec<Subscription>,
    resources: usize,
    networks: usize,
    note: String,
    labels: &'a Labels,
    tokens: &'a ThemeTokens,
}

impl<'a> Workbook<'a> {
    pub fn build(
        store: &Store,
        snapshot_id: &str,
        scope: &DiagramScope,
        labels: &'a Labels,
        tokens: &'a ThemeTokens,
    ) -> Result<Self, StoreError> {
        let snapshot = store.get_snapshot(snapshot_id)?;
        let resources = scoped_resources(store, snapshot_id, scope)?;
        let words = &labels.diagram.workbook;
        let of_type = |wanted: &str| {
            resources
                .iter()
                .filter(|resource| resource.azure_type == wanted)
                .count()
        };
        let networks = of_type(NETWORK);
        let mut estate = Vec::new();
        for (graph, slug, detail, note, count, azure_type) in [
            (
                EstateGraph::networks(store, snapshot_id, scope, &labels.diagram)?,
                "network",
                &words.network_detail,
                &words.network_note,
                networks,
                NETWORK,
            ),
            (
                EstateGraph::private_links(store, snapshot_id, scope, &labels.diagram)?,
                "private-links",
                &words.private_detail,
                &words.private_note,
                of_type(ENDPOINT),
                ENDPOINT,
            ),
            (
                EstateGraph::security_groups(store, snapshot_id, scope, &labels.diagram)?,
                "security-groups",
                &words.security_detail,
                &words.security_note,
                of_type(SECURITY_GROUP),
                SECURITY_GROUP,
            ),
        ] {
            if graph.nodes.is_empty() {
                continue;
            }
            let picture = Picture {
                tab: graph.title.clone(),
                slug: slug.to_owned(),
                eyebrow: words.estate.clone(),
                title: graph.title.clone(),
                detail: detail.clone(),
                portal: None,
                graph,
            };
            let note = fill(note.pick(count), &[("count", &count)]);
            estate.push((picture, note, azure_type));
        }

        let (groups, subscriptions) = groups(
            store,
            snapshot_id,
            scope,
            labels,
            &snapshot.tenant_id,
            &resources,
        )?;
        Ok(Self {
            estate,
            map: map(&resources, labels, tokens),
            groups,
            subscriptions,
            resources: resources.len(),
            networks,
            note: snapshot
                .created_at
                .format(&labels.report.document.dated)
                .to_string(),
            labels,
            tokens,
        })
    }

    /// Every picture drawn from a graph, for the formats with no sheets.
    pub fn pictures(&self) -> impl Iterator<Item = &Picture> {
        self.estate
            .iter()
            .map(|(picture, ..)| picture)
            .chain(&self.groups)
    }

    /// The world map, when a location has a place on it.
    pub fn map_svg(&self) -> Option<&str> {
        self.map.as_ref().map(|map| map.figure.svg.as_str())
    }

    /// How many tabs the draw.io file has: these and the index.
    pub fn sheets(&self) -> usize {
        1 + self.pictures().count() + usize::from(self.map.is_some())
    }

    pub fn render(&self) -> String {
        let words = &self.labels.diagram.workbook;
        let palette = &self.tokens.palette;
        let mut sheets = vec![Sheet {
            tab: &words.index,
            body: Body::Index(self.index()),
        }];
        sheets.extend(self.estate.iter().map(|(picture, ..)| picture.sheet()));
        if let Some(map) = &self.map {
            sheets.push(Sheet {
                tab: &words.regions,
                body: Body::Image(
                    Heading {
                        eyebrow: Some(&words.estate),
                        title: &words.regions,
                        detail: Some(&words.regions_detail),
                        portal: None,
                    },
                    ImageSheet {
                        svg: &map.figure.svg,
                        width: map.figure.width,
                        height: map.figure.height,
                        labels: &map.labels,
                        caption: map.caption.as_deref(),
                        colors: LabelColors {
                            fill: &palette.surface,
                            stroke: &palette.rule,
                            text: &palette.ink,
                            muted: &palette.muted,
                        },
                    },
                ),
            });
        }
        sheets.extend(self.groups.iter().map(Picture::sheet));
        let book = Book {
            sheets,
            note: Some(&self.note),
        };
        render_book(&book, DiagramDetail::Full, &self.labels.diagram)
    }

    fn index(&self) -> Index<'_> {
        let words = &self.labels.diagram.workbook;
        let palette = &self.tokens.palette;
        let mut start: Vec<Start<'_>> = self
            .estate
            .iter()
            .enumerate()
            .map(|(index, (picture, note, azure_type))| Start {
                title: &picture.title,
                note: note.clone(),
                azure_type,
                sheet: 1 + index,
            })
            .collect();
        let mut first_group = 1 + self.estate.len();
        if let Some(map) = &self.map {
            start.push(Start {
                title: &words.regions,
                note: fill(
                    words.regions_note.pick(map.locations),
                    &[("count", &map.locations)],
                ),
                azure_type: "microsoft.network/trafficmanagerprofiles",
                sheet: first_group,
            });
            first_group += 1;
        }
        let total = self.subscriptions.iter().map(|sub| sub.groups.len()).sum();
        let facts = [
            (self.resources, &words.resources),
            (total, &words.resource_groups),
            (self.subscriptions.len(), &words.subscriptions),
            (self.networks, &words.networks),
        ]
        .map(|(value, label)| Fact {
            value: crate::model::thousands(value),
            label,
        });
        Index {
            title: &words.title,
            subtitle: &words.subtitle,
            facts: facts.into(),
            start_heading: &words.estate,
            start,
            groups_heading: &words.resource_groups,
            groups: self
                .subscriptions
                .iter()
                .map(|subscription| GroupCard {
                    title: &subscription.name,
                    count: subscription.resources,
                    rows: subscription
                        .groups
                        .iter()
                        .map(|group| GroupRow {
                            name: &group.name,
                            count: group.resources,
                            sheet: group.picture.map(|picture| first_group + picture),
                        })
                        .collect(),
                })
                .collect(),
            look: Look {
                art: self
                    .tokens
                    .slide_art
                    .get(&Tone::Infrastructure)
                    .map(String::as_str),
                band: &palette.covers.tone(Tone::Infrastructure).top,
                surface: &palette.surface,
                rule: &palette.rule,
                ink: &palette.ink,
                muted: &palette.muted,
                accent: &palette.accent,
                bar: &palette.bar,
                track: &palette.bar_track,
            },
        }
    }
}

impl Picture {
    fn sheet(&self) -> Sheet<'_> {
        Sheet {
            tab: &self.tab,
            body: Body::Graph(
                Heading {
                    eyebrow: Some(&self.eyebrow),
                    title: &self.title,
                    detail: Some(&self.detail),
                    portal: self.portal.as_deref(),
                },
                &self.graph,
            ),
        }
    }
}

const NETWORK: &str = "microsoft.network/virtualnetworks";
const ENDPOINT: &str = "microsoft.network/privateendpoints";
const SECURITY_GROUP: &str = "microsoft.network/networksecuritygroups";

/// Every group in scope by subscription, and a picture of each that holds
/// something.
fn groups(
    store: &Store,
    snapshot_id: &str,
    scope: &DiagramScope,
    labels: &Labels,
    tenant: &str,
    resources: &[Resource],
) -> Result<(Vec<Picture>, Vec<Subscription>), StoreError> {
    let words = &labels.diagram.workbook;
    let mut members: BTreeMap<String, Vec<&Resource>> = BTreeMap::new();
    for resource in resources {
        if let Some(group) = &resource.resource_group {
            members
                .entry(group_key(&resource.subscription_id, group))
                .or_default()
                .push(resource);
        }
    }
    let mut drawn: BTreeMap<String, (String, EstateGraph)> = EstateGraph::per_resource_group(
        store,
        snapshot_id,
        scope,
        DiagramDetail::Full,
        &labels.diagram,
    )?
    .into_iter()
    .filter_map(|named| Some((named.group_key?, (named.slug, named.graph))))
    .collect();

    let mut listed = store.subscriptions(snapshot_id)?;
    listed.retain(|sub| {
        scope
            .subscription
            .as_ref()
            .is_none_or(|wanted| wanted == &sub.subscription_id)
    });
    listed.sort_by_key(|sub| (sub.display_name.to_lowercase(), sub.subscription_id.clone()));
    let mut every = store.resource_groups(snapshot_id)?;
    every.retain(|group| {
        scope
            .resource_group
            .as_ref()
            .is_none_or(|wanted| wanted.eq_ignore_ascii_case(&group.name))
    });
    every.sort_by_key(|group| group.name.to_lowercase());

    let names: Vec<&str> = listed.iter().map(|sub| sub.display_name.as_str()).collect();
    let every_name: Vec<&str> = every.iter().map(|group| group.name.as_str()).collect();
    let common = common_words(&every_name);
    let mut pictures: Vec<Picture> = Vec::new();
    let mut subscriptions = Vec::new();
    for (subscription, short) in listed.iter().zip(short_subscriptions(&names)) {
        let own: Vec<&str> = every
            .iter()
            .filter(|group| group.subscription_id == subscription.subscription_id)
            .map(|group| group.name.as_str())
            .collect();
        let tabs = short_groups(&own, &common, &short);
        let mut rows = Vec::new();
        for (name, tab) in own.into_iter().zip(tabs) {
            let key = group_key(&subscription.subscription_id, name);
            let inside = members.get(&key).map_or(&[][..], Vec::as_slice);
            let picture = drawn.remove(&key).map(|(slug, mut graph)| {
                let mut detail = fill(
                    words.group_detail.pick(inside.len()),
                    &[("count", &inside.len()), ("locations", &places(inside))],
                );
                let link = |edge: &super::graph::DiagEdge| edge.style == EdgeStyle::Association;
                let links = graph.edges.iter().filter(|edge| link(edge)).count();
                if links > MOST_LINKS {
                    graph.edges.retain(|edge| !link(edge));
                    detail = fill(
                        words.group_links.pick(links),
                        &[
                            ("detail", &detail),
                            ("count", &links),
                            ("private", &words.private_links),
                            ("security", &words.security_groups),
                        ],
                    );
                }
                let whole = if listed.len() > 1 {
                    format!("{short} · {tab}")
                } else {
                    tab
                };
                let id = format!(
                    "/subscriptions/{}/resourceGroups/{name}",
                    subscription.subscription_id
                );
                pictures.push(Picture {
                    tab: distinct(shortened(&whole, LONGEST_TAB), &pictures),
                    slug: format!("resource-group-{slug}"),
                    eyebrow: format!("{} · {}", words.group, subscription.display_name),
                    title: name.to_owned(),
                    detail,
                    portal: crate::model::azure_portal_url(tenant, &id),
                    graph,
                });
                pictures.len() - 1
            });
            rows.push(Group {
                name: name.to_owned(),
                resources: inside.len(),
                picture,
            });
        }
        if rows.is_empty() {
            continue;
        }
        subscriptions.push(Subscription {
            name: subscription.display_name.clone(),
            resources: rows.iter().map(|group| group.resources).sum(),
            groups: rows,
        });
    }
    Ok((pictures, subscriptions))
}

/// A long name with its middle left out: generated names differ at the end.
fn shortened(name: &str, longest: usize) -> String {
    let letters: Vec<char> = name.chars().collect();
    if letters.len() <= longest {
        return name.to_owned();
    }
    let tail = longest / 4;
    let head = longest - tail - 1;
    let (start, end) = (&letters[..head], &letters[letters.len() - tail..]);
    start.iter().chain(&['…']).chain(end).collect()
}

/// Two names that differ only in the middle would share a tab.
fn distinct(tab: String, taken: &[Picture]) -> String {
    let mut candidate = tab.clone();
    let mut copy = 1;
    while taken.iter().any(|picture| picture.tab == candidate) {
        copy += 1;
        candidate = format!("{tab} ({copy})");
    }
    candidate
}

/// The locations a group's resources are in, busiest first.
fn places(resources: &[&Resource]) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for resource in resources {
        let place = resource.location.as_deref().unwrap_or("global");
        *counts
            .entry(azure_values::display_location(place).into_owned())
            .or_default() += 1;
    }
    let mut places: Vec<_> = counts.into_iter().collect();
    places.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let names: Vec<String> = places.into_iter().map(|(name, _)| name).collect();
    names.join(", ")
}

/// Subscription names without the words they all start with.
fn short_subscriptions(names: &[&str]) -> Vec<String> {
    let whole = || names.iter().map(|name| (*name).to_owned()).collect();
    let [first, rest @ ..] = names else {
        return Vec::new();
    };
    if rest.is_empty() {
        return whole();
    }
    let shared = rest.iter().fold(first.len(), |shared, name| {
        first
            .char_indices()
            .zip(name.chars())
            .find(|((_, a), b)| a != b)
            .map_or(first.len().min(name.len()), |((at, _), _)| at)
            .min(shared)
    });
    let cut = first
        .get(..shared)
        .and_then(|shared| shared.rfind(['-', '_', ' ', '/', '.']))
        .map_or(0, |at| at + 1);
    let short: Vec<String> = names
        .iter()
        .map(|name| name.get(cut..).unwrap_or(name).to_owned())
        .collect();
    if short.iter().any(String::is_empty) {
        return whole();
    }
    short
}

fn parts(name: &str) -> impl Iterator<Item = &str> {
    name.split('-').filter(|part| !part.is_empty())
}

/// The parts of a name that more than half the groups share, such as `rg` and
/// a region. They say nothing about which group it is.
fn common_words(names: &[&str]) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for name in names {
        let distinct: BTreeSet<String> = parts(name).map(str::to_lowercase).collect();
        for part in distinct {
            *seen.entry(part).or_default() += 1;
        }
    }
    seen.into_iter()
        .filter(|(_, count)| *count > 1 && count * 2 > names.len())
        .map(|(part, _)| part)
        .collect()
}

/// Group names for the tabs of one subscription: without the common parts and
/// the subscription's own, unless that leaves nothing or two the same.
fn short_groups(names: &[&str], common: &BTreeSet<String>, subscription: &str) -> Vec<String> {
    let own = subscription.to_lowercase();
    let short: Vec<String> = names
        .iter()
        .map(|name| {
            parts(name)
                .filter(|part| {
                    let part = part.to_lowercase();
                    !common.contains(&part) && part != own
                })
                .collect::<Vec<_>>()
                .join("-")
        })
        .collect();
    names
        .iter()
        .zip(&short)
        .map(|(name, candidate)| {
            let unique = short.iter().filter(|other| *other == candidate).count() == 1;
            if unique && !candidate.is_empty() {
                candidate.clone()
            } else {
                (*name).to_owned()
            }
        })
        .collect()
}

/// The resource-locations map, drawn by the report's renderer in the theme's
/// colours: the whole globe rather than the print crop, with an editable label
/// beside every marker. Absent when nothing can be placed.
fn map(resources: &[Resource], labels: &Labels, tokens: &ThemeTokens) -> Option<Map> {
    let words = &labels.diagram.workbook;
    let locations = crate::report::location_counts(resources);
    let figure = world_map::figure(
        &locations,
        &tokens.palette,
        world_map::View::Globe,
        MAP_WIDTH,
    )?;
    let note = |location: &crate::report::NameCount| {
        fill(
            &words.region_note,
            &[("region", &location.display), ("count", &location.count)],
        )
    };
    let labels = figure
        .markers
        .iter()
        .map(|marker| ImageLabel {
            text: note(&locations[marker.location]),
            x: marker.x,
            y: marker.y,
            radius: marker.radius,
        })
        .collect();
    let placed: BTreeSet<usize> = figure.markers.iter().map(|m| m.location).collect();
    let unplaced: Vec<String> = locations
        .iter()
        .enumerate()
        .filter(|(index, _)| !placed.contains(index))
        .map(|(_, location)| note(location))
        .collect();
    let caption = (!unplaced.is_empty())
        .then(|| fill(&words.unplaced_note, &[("locations", &unplaced.join(", "))]));
    Some(Map {
        figure,
        labels,
        caption,
        locations: locations.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_subscriptions_lose_the_words_they_share_when_there_are_several() {
        assert_eq!(
            short_subscriptions(&["acme-prod", "acme-dev", "acme-data"]),
            ["prod", "dev", "data"]
        );
        assert_eq!(short_subscriptions(&["acme-prod"]), ["acme-prod"]);
        assert_eq!(
            short_subscriptions(&["Production", "Protected"]),
            ["Production", "Protected"],
            "a shared start is not a shared word"
        );
        assert_eq!(short_subscriptions(&["a-", "a-b"]), ["a-", "a-b"]);
    }

    #[test]
    fn unit_a_long_tab_keeps_both_ends() {
        assert_eq!(shortened("short", 10), "short");
        assert_eq!(shortened("workspace-managed-0f37", 13), "workspace…f37");
    }

    #[test]
    fn unit_group_tabs_drop_what_most_groups_share() {
        let names = [
            "rg-web-data-uks",
            "rg-hub-uks",
            "rg-vms-uks",
            "NetworkWatcherRG",
        ];

        let short = short_groups(&names, &common_words(&names), "data");

        assert_eq!(short, ["web", "hub", "vms", "NetworkWatcherRG"]);
    }

    #[test]
    fn unit_group_tabs_keep_the_whole_name_when_short_ones_would_clash() {
        let names = ["rg-web-uks", "rg-web", "rg-uks", "rg-hub-uks"];

        let short = short_groups(&names, &common_words(&names), "prod");

        assert_eq!(short, ["rg-web-uks", "rg-web", "rg-uks", "hub"]);
    }
}
