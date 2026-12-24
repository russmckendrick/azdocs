//! The back of a full report: every network, connection and resource, with
//! nothing cut. The pages in front of it are the overview.

use std::borrow::Cow;

use super::infrastructure::{drawing, group_name, sentence, study_lead};
use super::*;
use crate::labels::edge_label;
use crate::model::azure_types::display_name;
use crate::model::network::{security_rules, vnet_peerings, vnet_subnets};
use crate::model::{Resource, normalize_arm_id, short_name};
use crate::report::fonts::{Weight, text_width};
use crate::report::insight::GroupInsight;
use crate::report::settings::{self, Setting};

const NSG: &str = "microsoft.network/networksecuritygroups";
const PUBLIC_ADDRESS: &str = "microsoft.network/publicipaddresses";
const ENDPOINT: &str = "microsoft.network/privateendpoints";
const VNET: &str = "microsoft.network/virtualnetworks";

/// A value wider than this gets the whole width rather than half of it: about
/// two lines of its column, in points.
const WIDEST: f64 = 250.0;

/// Where a full report describes a group; nowhere in an overview.
pub(super) fn group_anchor(pages: &Pages<'_>, group: &GroupInsight) -> Option<String> {
    if !pages.everything {
        return None;
    }
    pages
        .report
        .insight
        .groups
        .iter()
        .position(|other| other.key == group.key)
        .map(|index| format!("group-{index}"))
}

/// Resources of one type, by name.
fn of_type<'a>(pages: &Pages<'a>, azure_type: &str) -> Vec<&'a Resource> {
    let mut found: Vec<&'a Resource> = pages
        .report
        .analysis
        .resources
        .values()
        .filter(|resource| resource.azure_type == azure_type)
        .collect();
    found.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    found
}

pub(super) fn networks(pages: &mut Pages<'_>) {
    let words = &pages.branding.labels.report.infrastructure;
    let settings = &pages.branding.labels.report.settings;
    let palette = &pages.branding.tokens.palette;
    let insight = &pages.report.insight;
    let analysis = &pages.report.analysis;
    let networks: Vec<&Resource> = insight
        .networks
        .iter()
        .filter_map(|network| analysis.resources.get(&network.id))
        .collect();
    let groups = of_type(pages, NSG);
    let addresses = of_type(pages, PUBLIC_ADDRESS);
    let endpoints = of_type(pages, ENDPOINT);
    if networks.is_empty() && groups.is_empty() && addresses.is_empty() && endpoints.is_empty() {
        return;
    }
    pages.page(
        "every-network",
        pages.back(&words.detail_section),
        &words.detail_networks,
        std::slice::from_ref(&words.detail_networks_lead),
    );
    let subnets: usize = insight.networks.iter().map(|n| n.subnets).sum();
    pages.about(counted(&words.detail_networks_about, subnets));

    // A name, linked to its record when this report has one.
    let named = |pages: &Pages<'_>, id: &str| {
        let id_key = normalize_arm_id(id);
        Field::text(analysis.resources.get(&id_key).map_or_else(
            || short_name(id).to_owned(),
            |resource| resource.name.clone(),
        ))
        .to(pages.record(&id_key))
    };
    let answer = |value: Option<bool>| {
        Field::text(match value {
            Some(true) => settings.yes.as_str(),
            Some(false) => settings.no.as_str(),
            None => words.unknown.as_str(),
        })
    };

    let rows: Vec<_> = networks
        .iter()
        .flat_map(|network| {
            vnet_subnets(network)
                .into_iter()
                .map(move |subnet| (network, subnet))
        })
        .map(|(network, subnet)| {
            vec![
                Field::icon(VNET, subnet.name).over(network.name.as_str()),
                Field::text(subnet.address_prefixes.join(", ")),
                Field::number(subnet.in_use),
                match &subnet.security_group {
                    Some(id) => named(pages, id),
                    None => Field::text(words.no_overlaps.as_str()),
                },
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.subnet_table,
            &[
                (&words.column_subnet, false),
                (&words.column_range, false),
                (&words.column_in_use, true),
                (&words.column_security, false),
            ],
        )
        .note(words.subnet_table_note.as_str())
        .rows(rows),
    );

    let rows: Vec<_> = networks
        .iter()
        .flat_map(|network| {
            vnet_peerings(network)
                .into_iter()
                .map(move |peering| (network, peering))
        })
        .map(|(network, peering)| {
            vec![
                Field::icon(VNET, network.name.as_str()).to(pages.record(&network.id)),
                named(pages, &peering.remote),
                Field::text(peering.state.unwrap_or_else(|| words.unknown.clone())),
                answer(peering.forwarded_traffic),
                answer(peering.remote_gateway),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.peering_table,
            &[
                (&words.column_network, false),
                (&words.column_peer, false),
                (&words.column_state, false),
                (&words.column_forwarded, false),
                (&words.column_gateway, false),
            ],
        )
        .rows(rows),
    );

    let rows: Vec<_> = insight
        .overlaps
        .iter()
        .map(|(a, b)| {
            let side = |index: usize| {
                let network = &insight.networks[index];
                Field::icon(VNET, network.name.as_str())
                    .over(network.prefixes.join(", "))
                    .to(pages.record(&network.id))
            };
            vec![side(*a), side(*b)]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.overlap_table,
            &[
                (&words.column_network, false),
                (&words.column_overlaps_with, false),
            ],
        )
        .rows(rows),
    );

    let list = |values: Vec<String>| {
        Field::text(if values.is_empty() {
            words.any.clone()
        } else {
            values.join(", ")
        })
    };
    let rows: Vec<_> = groups
        .iter()
        .flat_map(|group| {
            security_rules(group)
                .into_iter()
                .map(move |rule| (group, rule))
        })
        .map(|(group, rule)| {
            let direction = match rule.inbound {
                Some(true) => words.inbound.as_str(),
                Some(false) => words.outbound.as_str(),
                None => words.unknown.as_str(),
            };
            let mut ports = Vec::from_iter(rule.protocol);
            ports.push(if rule.ports.is_empty() {
                words.any.clone()
            } else {
                rule.ports.join(", ")
            });
            vec![
                Field::text(rule.name)
                    .over(group.name.as_str())
                    .to(pages.record(&group.id)),
                match rule.allow {
                    Some(true) => Field::dot(&palette.status.pass, words.allow.as_str()),
                    Some(false) => Field::dot(&palette.severity.high.mark, words.deny.as_str()),
                    None => Field::dot(&palette.status.unknown, words.unknown.as_str()),
                }
                .over(match rule.priority {
                    Some(priority) => format!("{direction} · {priority}"),
                    None => direction.to_owned(),
                }),
                list(rule.from),
                list(rule.to),
                Field::text(ports.join(" ")),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.rule_table,
            &[
                (&words.column_rule, false),
                (&words.column_access, false),
                (&words.column_from, false),
                (&words.column_to, false),
                (&words.column_ports, false),
            ],
        )
        .note(words.rule_table_note.as_str())
        .rows(rows),
    );

    let rows: Vec<_> = addresses
        .iter()
        .map(|address| {
            let read = |path: &str| {
                address
                    .properties
                    .as_ref()
                    .and_then(|p| p.pointer(path))
                    .and_then(serde_json::Value::as_str)
            };
            let holder = read("/ipConfiguration/id").map(|id| owner(pages, id));
            vec![
                Field::icon(PUBLIC_ADDRESS, address.name.as_str()).to(pages.record(&address.id)),
                Field::text(read("/ipAddress").unwrap_or(&words.unknown).to_owned()),
                match holder {
                    Some(id) => named(pages, &id),
                    None => Field::text(words.not_attached.as_str()),
                },
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.address_table,
            &[
                (&words.column_name_only, false),
                (&words.column_ip, false),
                (&words.column_attached, false),
            ],
        )
        .rows(rows),
    );

    let rows: Vec<_> = endpoints
        .iter()
        .flat_map(|endpoint| {
            [
                "privateLinkServiceConnections",
                "manualPrivateLinkServiceConnections",
            ]
            .into_iter()
            .filter_map(|list| endpoint.properties.as_ref()?.get(list)?.as_array())
            .flatten()
            .filter_map(|link| link.get("properties"))
            .map(move |link| (endpoint, link))
        })
        .map(|(endpoint, link)| {
            let read = |path: &str| link.pointer(path).and_then(serde_json::Value::as_str);
            let parts: Vec<&str> = link
                .get("groupIds")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            let reaches = match read("/privateLinkServiceId") {
                Some(id) => named(pages, id),
                None => Field::text(words.unknown.as_str()),
            };
            vec![
                Field::icon(ENDPOINT, endpoint.name.as_str()).to(pages.record(&endpoint.id)),
                if parts.is_empty() {
                    reaches
                } else {
                    reaches.over(parts.join(", "))
                },
                Field::text(
                    read("/privateLinkServiceConnectionState/status")
                        .unwrap_or(&words.unknown)
                        .to_owned(),
                ),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.endpoint_table,
            &[
                (&words.column_endpoint, false),
                (&words.column_reaches, false),
                (&words.column_approval, false),
            ],
        )
        .rows(rows),
    );
}

/// The nearest resource an id sits in: a load balancer for one of its front
/// ends. The id itself when none is recorded.
fn owner(pages: &Pages<'_>, id: &str) -> String {
    let id = normalize_arm_id(id);
    let mut at = id.as_str();
    loop {
        if pages.report.analysis.resources.contains_key(at) {
            return at.to_owned();
        }
        match at.rsplit_once('/') {
            Some((parent, _)) if !parent.is_empty() => at = parent,
            _ => return id,
        }
    }
}

pub(super) fn connections(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let analysis = &pages.report.analysis;
    if analysis.relationships.is_empty() {
        return;
    }
    pages.page(
        "every-connection",
        pages.back(&words.detail_section),
        &words.detail_connections,
        std::slice::from_ref(&words.detail_connections_lead),
    );
    pages.about(counted(
        &words.detail_connections_about,
        analysis.relationships.len(),
    ));
    let rows: Vec<_> = analysis
        .relationships
        .iter()
        .map(|relation| {
            vec![
                end(pages, &relation.source),
                Field::text(sentence(edge_label(relation.kind, labels))),
                end(pages, &relation.target),
            ]
        })
        .collect();
    pages.table(
        Grid::new(
            &words.connection_table,
            &[
                (&words.column_from, false),
                (&words.column_relation, false),
                (&words.column_to, false),
            ],
        )
        .rows(rows),
    );
}

/// One end of a connection, over the group it is in.
fn end<'a>(pages: &Pages<'a>, id: &'a str) -> Field<'a> {
    let words = &pages.branding.labels.report.infrastructure;
    let resources = &pages.report.analysis.resources;
    let owner = owner(pages, id);
    let Some(resource) = resources.get(&owner) else {
        return Field::text(short_name(id)).over(words.elsewhere.as_str());
    };
    let name = if owner == id {
        resource.name.clone()
    } else {
        // A subnet is part of its network, so it is named with it.
        format!("{} / {}", resource.name, short_name(id))
    };
    Field::icon(&resource.azure_type, name)
        .over(
            resource
                .resource_group
                .as_deref()
                .unwrap_or(&words.no_group),
        )
        .to(pages.record(&owner))
}

pub(super) fn resources(pages: &mut Pages<'_>) {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let report = pages.report;
    let mut first = true;
    for (index, subscription) in report.insight.subscriptions.iter().enumerate() {
        if subscription.resources == 0 {
            continue;
        }
        // Said once: the same line over every subscription would be noise.
        let lead: &[String] = if first {
            std::slice::from_ref(&words.resources_lead)
        } else {
            &[]
        };
        first = false;
        pages.page(
            format!("resources-{index}"),
            pages.back(&words.resources_section),
            &subscription.name,
            lead,
        );
        pages.about(counted(&words.resources_about, subscription.resources));
        let groups = report
            .insight
            .groups
            .iter()
            .filter(|group| group.subscription_id == subscription.id);
        for group in groups {
            let Some(profile) = report.analysis.groups.iter().find(|p| p.key == group.key) else {
                continue;
            };
            let mut members: Vec<&Resource> = report.analysis.group_resources(profile).collect();
            members.sort_by(|a, b| {
                (display_name(&a.azure_type), &a.name, &a.id).cmp(&(
                    display_name(&b.azure_type),
                    &b.name,
                    &b.id,
                ))
            });
            let prefix = members
                .iter()
                .find_map(|resource| split_group(&resource.display_id))
                .map_or_else(String::new, |(prefix, _)| prefix.to_owned());
            pages.blocks.push(Block::Picture {
                id: group_anchor(pages, group).unwrap_or_default(),
                title: Cow::Owned(group_name(pages, group).to_owned()),
                lead: Cow::Owned(study_lead(pages, group)),
                note: prefix,
                slug: drawing(pages, group),
            });
            for resource in members {
                let record = record(pages, resource);
                pages.blocks.push(record);
            }
        }
    }
}

fn record<'a>(pages: &Pages<'a>, resource: &'a Resource) -> Block<'a> {
    let labels = &pages.branding.labels;
    let words = &labels.report.infrastructure;
    let names = &labels.report.settings;
    let analysis = &pages.report.analysis;
    let findings = analysis
        .issues
        .iter()
        .flat_map(|issue| &issue.occurrences)
        .filter(|finding| finding.resource_id.as_deref() == Some(&resource.id))
        .count();
    let mut detail = display_name(&resource.azure_type).to_owned();
    if findings > 0 {
        detail = format!(
            "{detail} · {} {}",
            thousands(findings),
            words.findings.pick(findings)
        );
    }
    let (minor, settings): (Vec<_>, Vec<_>) = settings::all(resource, labels)
        .into_iter()
        .partition(|setting| setting.minor.is_some());
    let (wide, settings): (Vec<_>, Vec<_>) = settings
        .into_iter()
        .partition(|setting| text_width(&setting.value, 8.0, Weight::Regular) > WIDEST);
    let value = |setting: Setting| {
        // A subscription is known by its name rather than its number.
        let subscription = setting
            .target
            .as_deref()
            .and_then(|id| id.strip_prefix("/subscriptions/"))
            .and_then(|id| analysis.subscriptions.get(id));
        RecordValue {
            label: setting.label,
            values: vec![RecordText {
                text: subscription.cloned().unwrap_or(setting.value),
                target: setting
                    .target
                    .and_then(|id| pages.record(&owner(pages, &id))),
            }],
        }
    };
    let mut wide: Vec<RecordValue> = wide.into_iter().map(value).collect();
    let plain = |label: &str, texts: Vec<String>| {
        (!texts.is_empty()).then(|| RecordValue {
            label: label.to_owned(),
            values: texts
                .into_iter()
                .map(|text| RecordText { text, target: None })
                .collect(),
        })
    };
    for (label, answer) in [(&names.yes, true), (&names.no, false)] {
        let settings = minor
            .iter()
            .filter(|setting| setting.minor == Some(answer))
            .map(|setting| setting.label.clone())
            .collect();
        wide.extend(plain(label, settings));
    }
    wide.extend(plain(&names.tags, settings::tags(resource)));
    let connected = neighbours(pages, &resource.id);
    if !connected.is_empty() {
        wide.push(RecordValue {
            label: names.connected.clone(),
            values: connected,
        });
    }
    wide.extend(plain(
        &names.resource_id,
        vec![within_group(&resource.display_id).to_owned()],
    ));
    Block::Record {
        id: pages.record(&resource.id).unwrap_or_default(),
        icon: resource.azure_type.clone(),
        name: Cow::Borrowed(&resource.name),
        detail,
        settings: settings.into_iter().map(value).collect(),
        wide,
    }
}

/// An id without its subscription and group, which the group's heading gives
/// once for everything in it.
fn within_group(id: &str) -> &str {
    split_group(id).map_or(id, |(_, rest)| rest)
}

/// An id cut where its group ends, or `None` for one that is in no group.
fn split_group(id: &str) -> Option<(&str, &str)> {
    let lower = id.to_ascii_lowercase();
    if !lower.contains("/resourcegroups/") {
        return None;
    }
    lower.find("/providers/").map(|at| (&id[..at], &id[at..]))
}

/// What a resource is connected to, by name. Which way each connection runs
/// is in the list of connections.
fn neighbours(pages: &Pages<'_>, id: &str) -> Vec<RecordText> {
    let mut found: Vec<(String, String)> = pages
        .report
        .analysis
        .relationships
        .iter()
        .filter_map(|relation| {
            let (source, target) = (
                owner(pages, &relation.source),
                owner(pages, &relation.target),
            );
            let other = match (source == id, target == id) {
                (true, false) => target,
                (false, true) => source,
                _ => return None,
            };
            Some((pages.report.analysis.display_name(&other).to_owned(), other))
        })
        .collect();
    found.sort();
    found.dedup();
    let namesakes = |name: &str| found.iter().filter(|(other, _)| other == name).count() > 1;
    found
        .iter()
        .map(|(name, id)| RecordText {
            // A workspace and the server it made often share a name.
            text: match pages.report.analysis.resources.get(id) {
                Some(resource) if namesakes(name) => {
                    format!("{name} ({})", display_name(&resource.azure_type))
                }
                _ => name.clone(),
            },
            target: pages.record(id),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_split_group_cuts_an_id_where_its_group_ends() {
        let id = "/subscriptions/S/resourceGroups/Rg/providers/Microsoft.Web/sites/A";

        assert_eq!(
            split_group(id),
            Some((
                "/subscriptions/S/resourceGroups/Rg",
                "/providers/Microsoft.Web/sites/A"
            ))
        );
        assert_eq!(
            within_group("/subscriptions/S/providers/X/y/z"),
            "/subscriptions/S/providers/X/y/z"
        );
    }
}
