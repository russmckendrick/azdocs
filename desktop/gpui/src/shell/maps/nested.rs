//! Compose the existing group topologies inside the estate. Keep group and
//! resource counts separate and resolve cross-group links once, after folding.
use super::*;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

pub(super) type Children = BTreeMap<usize, Range<usize>>;

pub(super) fn expand(
    graph: &mut TopologyGraphDto,
    input: &TopologyInput<'_>,
    request: &TopologyRequest,
    estate: &Estate,
    open: &BTreeSet<usize>,
) -> Children {
    if graph.level != "estate" || open.is_empty() {
        return Children::new();
    }
    let groups: HashMap<_, _> = estate
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.id.as_str(), i))
        .collect();
    // A subscription can have a single aggregate for many isolated groups.
    // Only take the requested groups out of it, leaving all others reachable.
    let mut extracted = Vec::new();
    for n in &mut graph.nodes {
        if n.group_ids.is_empty() {
            continue;
        }
        let mut removed = BTreeSet::new();
        n.group_ids.retain(|id| {
            let Some(&i) = groups.get(id.as_str()).filter(|i| open.contains(*i)) else {
                return true;
            };
            let group = &estate.groups[i];
            removed.extend(group.members.iter().copied());
            let findings = group
                .members
                .iter()
                .map(|&ix| estate.rows[ix].issues.len())
                .sum();
            extracted.push(TopologyNodeDto {
                id: format!("group:{id}"),
                kind: "resource-group".into(),
                name: group.name.clone(),
                subtitle: String::new(),
                azure_type: None,
                lane: n.lane.clone(),
                parent_id: None,
                zone: n.zone.clone(),
                hop: None,
                member_ids: vec![],
                count: group.members.len(),
                finding_count: findings,
                resource_id: None,
                group_id: Some(id.clone()),
                group_ids: vec![],
            });
            n.finding_count = n.finding_count.saturating_sub(findings);
            false
        });
        n.count = n.group_ids.len();
        n.member_ids
            .retain(|id| estate.row_index(id).is_none_or(|i| !removed.contains(&i)));
        n.subtitle = azdocs::labels::fill(
            &input.labels.desktop.topology.nodes.times_n,
            &[("count", &n.count)],
        );
    }
    graph.nodes.retain(|n| n.kind != "aggregate" || n.count > 0);
    graph.counts.drawn += extracted.len();
    graph.counts.aggregated -= extracted.len();
    graph.nodes.extend(extracted);

    let mut children = Children::new();
    let mut opened = BTreeSet::new();
    let mut endpoints = HashMap::new();
    let mut bars = HashMap::new();
    let mut cards = HashMap::new();
    for i in 0..graph.nodes.len() {
        let n = &graph.nodes[i];
        if n.kind == "subscription" {
            if let Some(lane) = &n.lane {
                bars.insert(lane.clone(), i);
            }
            continue;
        }
        let Some(id) = &n.group_id else { continue };
        let Some(&group) = groups.get(id.as_str()) else {
            continue;
        };
        cards.insert(group, i);
        if !open.contains(&group) {
            continue;
        }
        opened.insert(group);
        let detail = azdocs::topology::build(
            &TopologyRequest {
                mode: TopologyMode::Group {
                    group_id: id.clone(),
                },
                ..request.clone()
            },
            input,
        );
        let lane = n.lane.clone();
        let start = graph.nodes.len();
        let mut local = BTreeSet::new();
        for mut child in detail.nodes {
            if child.zone.as_deref() == Some("external") {
                continue;
            }
            child.lane = lane.clone();
            local.insert(child.id.clone());
            for id in child.resource_id.iter().chain(&child.member_ids) {
                if let Some(ix) = estate.row_index(id) {
                    endpoints.insert(ix, graph.nodes.len());
                }
            }
            graph.nodes.push(child);
        }
        children.insert(i, start..graph.nodes.len());
        graph.links.extend(
            detail
                .links
                .into_iter()
                .filter(|l| local.contains(&l.source_id) && local.contains(&l.target_id)),
        );
    }
    // Internal links above already have the correct VM and VNet endpoints.
    // Replace only bundles that touch an open group. A closed neighbour
    // terminates at its group card or subscription bar until it too is opened.
    let replaced: BTreeSet<_> = children
        .keys()
        .map(|&i| graph.nodes[i].id.as_str())
        .collect();
    graph.links.retain(|l| {
        !replaced.contains(l.source_id.as_str()) && !replaced.contains(l.target_id.as_str())
    });
    let endpoint = |ix: usize, g: usize| {
        endpoints
            .get(&ix)
            .or_else(|| cards.get(&g))
            .or_else(|| bars.get(&estate.groups[g].subscription))
    };
    let mut crossing = BTreeMap::new();
    for edge in input.edges {
        let source = estate.row_index(&edge.source_id);
        let target = estate.row_index(&edge.target_id);
        let (Some(a), Some(b)) = (source, target) else {
            // Subnets have no inventory row. Like the group builder, count
            // relationships touching an open group even without a line.
            if source
                .or(target)
                .is_some_and(|ix| opened.contains(&estate.rows[ix].group))
            {
                graph.counts.total_links += 1;
            }
            continue;
        };
        let (ga, gb) = (estate.rows[a].group, estate.rows[b].group);
        if !opened.contains(&ga) && !opened.contains(&gb) {
            continue;
        }
        if ga == gb {
            graph.counts.total_links += 1;
            continue;
        }
        if matches!(
            edge.kind,
            azdocs::model::EdgeKind::NicInSubnet
                | azdocs::model::EdgeKind::InVnet
                | azdocs::model::EdgeKind::SubnetOf
        ) {
            continue;
        }
        if let (Some(&source), Some(&target)) = (endpoint(a, ga), endpoint(b, gb)) {
            *crossing.entry((source, target, edge.kind)).or_default() += 1usize;
        }
    }
    for ((a, b, kind), count) in crossing {
        graph.links.push(TopologyLinkDto {
            source_id: graph.nodes[a].id.clone(),
            target_id: graph.nodes[b].id.clone(),
            count,
            kind_class: kind_class(kind).into(),
            label: input.labels.desktop.topology.edge_kinds[kind.as_str()].clone(),
        });
    }
    graph.counts.drawn_links = graph.links.len();
    let mut families = BTreeMap::new();
    for link in &graph.links {
        *families.entry(link.kind_class.clone()).or_default() += link.count;
    }
    graph.kind_classes = families
        .into_iter()
        .map(|(class, count)| KindClassCountDto { class, count })
        .collect();
    children
}

#[cfg(test)]
mod tests {
    use super::{Estate, Labels, Source, TopologyMode, TopologyRequest, layout_open};
    use crate::shell::tests::open_map;
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};

    #[test]
    fn unit_production_service_links_align_and_peering_has_a_separate_port() {
        let labels = Labels::builtin().unwrap();
        let e = Estate::load(Source::default(), &labels).unwrap();
        let subscription = e
            .subscriptions
            .iter()
            .find(|s| s.name == "Production")
            .unwrap();
        let ids = vec![subscription.id.clone()];
        let request = TopologyRequest {
            mode: TopologyMode::Estate {
                expanded_subscriptions: ids.clone(),
            },
            scope: azdocs::topology::TopologyScope {
                subscriptions: ids,
                ..Default::default()
            },
            snapshot_id: None,
        };
        let scene = layout_open(
            &e,
            request,
            &labels,
            2800.,
            1500.,
            &subscription.groups.iter().copied().collect(),
        )
        .unwrap();
        let graph = &scene.graph;
        let hub = &graph
            .nodes
            .iter()
            .find(|n| n.name == "vnet-hub")
            .unwrap()
            .id;
        let mut ports = vec![];
        for (link, path) in graph.links.iter().zip(&scene.layout.lines) {
            assert!(
                (path[0].y - path[path.len() - 1].y).abs() < 0.01,
                "unexpected elbow for {}",
                link.label
            );
            if link.source_id == *hub {
                ports.push(path[0].y);
            }
            if link.target_id == *hub {
                ports.push(path[path.len() - 1].y);
            }
        }
        assert_eq!(ports.len(), 2);
        assert!((ports[0] - ports[1]).abs() >= 16.);
    }

    #[test]
    fn unit_nested_groups_retarget_peering_without_duplicate_ghosts() {
        let labels = Labels::builtin().unwrap();
        let e = Estate::load(Source::default(), &labels).unwrap();
        for both in [false, true] {
            let request = TopologyRequest {
                mode: TopologyMode::Estate {
                    expanded_subscriptions: e.subscriptions.iter().map(|s| s.id.clone()).collect(),
                },
                scope: Default::default(),
                snapshot_id: None,
            };
            let expanded = e
                .groups
                .iter()
                .enumerate()
                .filter(|(_, g)| both || g.name != "rg-network")
                .map(|(ix, _)| ix)
                .collect();
            let scene = layout_open(&e, request, &labels, 1084., 650., &expanded).unwrap();
            let g = &scene.graph;
            assert_eq!(scene.children.len(), expanded.len());
            if both {
                assert_eq!(g.counts.total_links, e.edges.len());
                assert_eq!(g.counts.drawn_links, 5);
            }
            assert_eq!(
                g.counts.total,
                g.counts.drawn + g.counts.aggregated + g.counts.folded
            );
            let id = |name: &str| &g.nodes.iter().find(|n| n.name == name).unwrap().id;
            let source = id(if both { "vnet-hub" } else { "rg-network" });
            assert_eq!(
                g.links
                    .iter()
                    .filter(|l| &l.source_id == source && &l.target_id == id("vnet-app"))
                    .count(),
                1
            );
            assert!(g.nodes.iter().all(|n| n.kind != "external"));
            for (&parent, range) in &scene.children {
                let outer = scene.layout.nodes[parent].unwrap();
                for ix in range.clone() {
                    let child = scene.layout.nodes[ix].unwrap();
                    assert_eq!(g.nodes[ix].lane, g.nodes[parent].lane);
                    assert!(child.x >= outer.x && child.x + child.w <= outer.x + outer.w);
                    assert!(child.y >= outer.y + 42. && child.y + child.h <= outer.y + outer.h);
                }
            }
            assert!(scene.layout.lines.iter().all(|path| {
                path.windows(2)
                    .all(|s| s[0].x == s[1].x || s[0].y == s[1].y)
            }));
        }
    }

    #[gpui_kit::test]
    fn unit_map_and_directory_share_expansion_and_back_restores_siblings(cx: &mut TestAppContext) {
        let (window, shell) = open_map(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            crate::theme::Appearance::Light.apply(win, cx);
            cx.set_reduce_motion(true);
        })
        .unwrap();
        for (name, from_tree) in [("rg-dev", false), ("rg-network", true), ("rg-app", false)] {
            cx.update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let m = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
                if from_tree {
                    let ix = m.estate.groups.iter().position(|g| g.name == name).unwrap();
                    win.click(("map-group", ix), cx);
                } else {
                    let i = m
                        .scene
                        .as_ref()
                        .unwrap()
                        .graph
                        .nodes
                        .iter()
                        .position(|n| n.name == name)
                        .unwrap();
                    win.click(("node", i), cx);
                }
            })
            .unwrap();
            cx.run_until_parked();
        }
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let m = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
            let scene = m.scene.as_ref().unwrap();
            assert_eq!(scene.frames.len(), 2);
            assert_eq!(scene.children.len(), 3);
            let ix = m
                .estate
                .rows
                .iter()
                .position(|r| r.resource.name == "web-dev")
                .unwrap();
            assert!(win.find(("map-resource", ix)).visible());
            let dev = scene
                .graph
                .nodes
                .iter()
                .position(|n| n.name == "rg-dev")
                .unwrap();
            // Drill-down may frame just the latest group on narrower canvases.
            win.click("fit", cx);
            win.click(("node", dev), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let m = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
            let scene = m.scene.as_ref().unwrap();
            assert_eq!(scene.children.len(), 2);
            assert!(scene.graph.nodes.iter().any(|n| n.name == "snet-app"));
            assert!(!scene.graph.nodes.iter().any(|n| n.name == "web-dev"));
            win.click("history-back", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(
                shell
                    .read(cx)
                    .workspace
                    .as_ref()
                    .unwrap()
                    .maps
                    .read(cx)
                    .scene
                    .as_ref()
                    .unwrap()
                    .children
                    .len(),
                3
            )
        });
    }
}
