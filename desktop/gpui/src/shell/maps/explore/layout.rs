//! Native deterministic layout and orthogonal boundary-port routing for GPUI
//! topology maps. Mirrors the desktop layout/presentation geometry without a JS VM.
use super::*;
use std::collections::{HashMap, HashSet};

const RESOURCE_W: f32 = 164.;
const RESOURCE_H: f32 = 116.;
const GROUP_W: f32 = 244.;
const GROUP_H: f32 = 118.;
const AGGREGATE_W: f32 = 188.;
const AGGREGATE_H: f32 = 60.;
const LANE_BAR_W: f32 = 320.;
const LANE_BAR_H: f32 = 58.;
const SERVICE_SIZE: f32 = 68.;
const SERVICE_TOP: f32 = 2.;
/// Between two rows of groups.
const ROW_GAP: f32 = 64.;
/// Around the groups of an open subscription: its name above, and room on every
/// side for the lines between them.
pub(super) const LANE_TOP: f32 = 78.;
pub(super) const LANE_SIDE: f32 = 26.;
pub(super) const LANE_FOOT: f32 = 34.;

/// The frame of an open subscription round what is in it.
pub(in crate::shell::maps) fn lane_frame(t: Tile) -> Tile {
    let w = (t.w + LANE_SIDE * 2.).max(LANE_BAR_W);
    Tile {
        x: t.x + (t.w - w) / 2.,
        y: t.y - LANE_TOP,
        w,
        h: t.h + LANE_TOP + LANE_FOOT,
        entry: true,
    }
}

type Measured = (
    HashMap<String, Coord>,
    HashMap<String, (f32, f32)>,
    Vec<String>,
);

#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub bottom_exit: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

fn service_boundary(center: Coord, n: &TopologyNodeDto) -> Rect {
    let y1 = center.y - RESOURCE_H / 2. + SERVICE_TOP;
    Rect {
        x1: center.x - SERVICE_SIZE / 2.,
        x2: center.x + SERVICE_SIZE / 2.,
        y1,
        y2: y1 + SERVICE_SIZE,
        bottom_exit: Some(y1 + SERVICE_SIZE + label_box(n).1),
    }
}

fn column_count(available: f32, item_w: f32, gap: f32, max: usize) -> usize {
    let raw = ((available + gap) / (item_w + gap)).floor() as isize;
    raw.clamp(1, max as isize) as usize
}

fn grid_pos(
    count: usize,
    columns: usize,
    index: usize,
    w: f32,
    h: f32,
    gap_x: f32,
    gap_y: f32,
) -> (f32, f32, usize) {
    let col = index % columns;
    let row = index / columns;
    let rows = count.div_ceil(columns);
    (col as f32 * (w + gap_x), row as f32 * (h + gap_y), rows)
}

fn neighbours_by_id<'a>(links: &[&'a TopologyLinkDto]) -> HashMap<&'a str, Vec<&'a str>> {
    let mut map: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
    for l in links {
        map.entry(l.source_id.as_str())
            .or_default()
            .push(l.target_id.as_str());
        if l.source_id != l.target_id {
            map.entry(l.target_id.as_str())
                .or_default()
                .push(l.source_id.as_str());
        }
    }
    map
}

fn child_map<'a>(nodes: &'a [TopologyNodeDto]) -> HashMap<&'a str, Vec<&'a TopologyNodeDto>> {
    let mut map: HashMap<&'a str, Vec<&'a TopologyNodeDto>> = HashMap::new();
    for n in nodes {
        if let Some(parent) = n.parent_id.as_deref() {
            map.entry(parent).or_default().push(n);
        }
    }
    map
}

fn with_container_anchors(
    nodes: &[TopologyNodeDto],
    positions: &HashMap<String, Coord>,
) -> HashMap<String, Coord> {
    let mut anchors = positions.clone();
    let children = child_map(nodes);
    for kind in ["subnet", "vnet"] {
        for node in nodes.iter().filter(|n| n.kind == kind) {
            if anchors.contains_key(&node.id) {
                continue;
            }
            let Some(kids) = children.get(node.id.as_str()) else {
                continue;
            };
            let pts: Vec<Coord> = kids
                .iter()
                .filter_map(|c| anchors.get(&c.id).copied())
                .collect();
            if pts.is_empty() {
                continue;
            }
            let n = pts.len() as f32;
            anchors.insert(
                node.id.clone(),
                Coord {
                    x: pts.iter().map(|p| p.x).sum::<f32>() / n,
                    y: pts.iter().map(|p| p.y).sum::<f32>() / n,
                },
            );
        }
    }
    anchors
}

fn neighbour_avg_y(
    peers: &HashMap<&str, Vec<&str>>,
    positions: &HashMap<String, Coord>,
    id: &str,
) -> f32 {
    let Some(list) = peers.get(id) else {
        return f32::INFINITY;
    };
    let mut sum = 0.;
    let mut count = 0usize;
    for peer in list {
        if let Some(p) = positions.get(*peer) {
            sum += p.y;
            count += 1;
        }
    }
    if count == 0 {
        f32::INFINITY
    } else {
        sum / count as f32
    }
}

fn packed_rail_ys(desired_values: &[f32]) -> Vec<f32> {
    let step = RESOURCE_H + 40.;
    let desired: Vec<f32> = desired_values
        .iter()
        .map(|&v| if v.is_finite() { v } else { 0. })
        .collect();
    let mut packed = Vec::with_capacity(desired.len());
    for &v in &desired {
        let prev = packed.last().copied().unwrap_or(f32::NEG_INFINITY);
        packed.push(v.max(prev + step));
    }
    if packed.is_empty() {
        return packed;
    }
    let n = packed.len() as f32;
    let desired_center = desired.iter().sum::<f32>() / n;
    let packed_center = packed.iter().sum::<f32>() / n;
    let shift = (-packed[0]).max(desired_center - packed_center);
    packed.into_iter().map(|v| v + shift).collect()
}

fn layout_group(
    nodes: &[TopologyNodeDto],
    links: &[&TopologyLinkDto],
    viewport_w: f32,
) -> (HashMap<String, Coord>, Vec<String>) {
    let mut positions: HashMap<String, Coord> = HashMap::new();
    let children = child_map(nodes);
    let mut core_ids = Vec::new();
    let mut secondary_ids = Vec::new();
    let core_width = (viewport_w - 144.).clamp(620., 1320.);
    let services: HashSet<&str> = nodes
        .iter()
        .filter(|n| {
            n.kind == "resource" && n.parent_id.is_none() && n.zone.as_deref() == Some("core")
        })
        .map(|n| n.id.as_str())
        .collect();
    let peers = neighbours_by_id(links);

    let mut vnet_y = 0.0f32;
    let mut vnet_col_w = 0.0f32;
    let mut vnets: Vec<&TopologyNodeDto> = nodes.iter().filter(|n| n.kind == "vnet").collect();
    vnets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    for vnet in &vnets {
        core_ids.push(vnet.id.clone());
        let mut subnet_y = vnet_y + 60.;
        let mut direct_children = children.get(vnet.id.as_str()).cloned().unwrap_or_default();
        direct_children.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        let subnets: Vec<&TopologyNodeDto> = direct_children
            .iter()
            .copied()
            .filter(|n| n.kind == "subnet")
            .collect();
        // Pack multiple subnets side-by-side in landscape rows (up to 3 per row)
        // instead of stacking every subnet into one tall vertical tower.
        let max_subnet_row_w = (core_width * 0.68).clamp(620., 960.);
        let mut row_x = 0.0f32;
        let mut row_h = 0.0f32;
        for subnet in &subnets {
            core_ids.push(subnet.id.clone());
            let mut members = children
                .get(subnet.id.as_str())
                .cloned()
                .unwrap_or_default();
            members.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
            if members.is_empty() {
                let sw = 242.0f32;
                let sh = 78.0f32;
                if row_x > 0. && row_x + 48. + sw > max_subnet_row_w {
                    subnet_y += row_h + 64.;
                    row_x = 0.;
                    row_h = 0.;
                }
                positions.insert(
                    subnet.id.clone(),
                    Coord {
                        x: 58. + row_x + sw / 2.,
                        y: subnet_y + 20.,
                    },
                );
                row_x += sw + 48.;
                row_h = row_h.max(sh);
                vnet_col_w = vnet_col_w.max(58. + row_x);
                continue;
            }
            let connects_right = members.len() <= 3
                && members.iter().any(|m| {
                    peers
                        .get(m.id.as_str())
                        .is_some_and(|list| list.iter().any(|id| services.contains(id)))
                });
            let columns = if connects_right {
                1
            } else {
                members.len().min(column_count(
                    (core_width * 0.58).min(720.),
                    RESOURCE_W,
                    34.,
                    if services.is_empty() { 3 } else { 2 },
                ))
            };
            let rows = members.len().div_ceil(columns);
            let sw = columns as f32 * RESOURCE_W + columns.saturating_sub(1) as f32 * 34. + 36.;
            let sh = rows as f32 * (RESOURCE_H + 40.) + 48.;
            if row_x > 0. && row_x + 48. + sw > max_subnet_row_w {
                subnet_y += row_h + 64.;
                row_x = 0.;
                row_h = 0.;
            }
            for (index, member) in members.iter().enumerate() {
                let (cx, cy, _) = grid_pos(
                    members.len(),
                    columns,
                    index,
                    RESOURCE_W,
                    RESOURCE_H,
                    34.,
                    40.,
                );
                positions.insert(
                    member.id.clone(),
                    Coord {
                        x: 58. + row_x + cx,
                        y: subnet_y + 42. + cy,
                    },
                );
                core_ids.push(member.id.clone());
            }
            let right_edge = 58. + row_x + sw + 4.;
            vnet_col_w = vnet_col_w.max(right_edge);
            row_x += sw + 48.;
            row_h = row_h.max(sh);
        }
        if row_h > 0. {
            subnet_y += row_h + 64.;
        }
        let direct_resources: Vec<&TopologyNodeDto> = direct_children
            .iter()
            .copied()
            .filter(|n| n.kind == "resource")
            .collect();
        for (index, res) in direct_resources.iter().enumerate() {
            positions.insert(
                res.id.clone(),
                Coord {
                    x: 58. + index as f32 * (RESOURCE_W + 34.),
                    y: subnet_y + 36.,
                },
            );
            core_ids.push(res.id.clone());
        }
        if !direct_resources.is_empty() {
            subnet_y += RESOURCE_H + 82.;
        }
        vnet_y = subnet_y + 82.;
    }
    if !vnets.is_empty() && vnet_col_w == 0. {
        vnet_col_w = 440.;
    }

    let free_x = if vnet_col_w > 0. {
        vnet_col_w + 154.
    } else {
        0.
    };
    let core_anchors = with_container_anchors(nodes, &positions);
    let mut free: Vec<&TopologyNodeDto> = nodes
        .iter()
        .filter(|n| {
            n.kind == "resource" && n.parent_id.is_none() && n.zone.as_deref() == Some("core")
        })
        .collect();
    free.sort_by(|a, b| {
        let va = neighbour_avg_y(&peers, &core_anchors, &a.id);
        let vb = neighbour_avg_y(&peers, &core_anchors, &b.id);
        va.total_cmp(&vb)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    let free_w = (core_width - free_x).max(RESOURCE_W);
    let avail_cols = column_count(free_w, RESOURCE_W, 44., 2);
    let free_cols = if free.len() <= 6 {
        1
    } else {
        free.len().max(1).min(avail_cols)
    };
    if free_cols == 1 {
        let desired: Vec<f32> = free
            .iter()
            .map(|n| neighbour_avg_y(&peers, &core_anchors, &n.id))
            .collect();
        let ys = packed_rail_ys(&desired);
        for (node, y) in free.iter().zip(ys) {
            positions.insert(node.id.clone(), Coord { x: free_x, y });
            core_ids.push(node.id.clone());
        }
    } else {
        let mut bottoms = vec![f32::NEG_INFINITY; free_cols];
        for node in &free {
            let desired_y = neighbour_avg_y(&peers, &core_anchors, &node.id);
            let mut best_col = 0;
            let mut best_y = f32::INFINITY;
            for (cand, &bot) in bottoms.iter().enumerate() {
                let next_y = if desired_y.is_finite() {
                    desired_y.max(bot + 40.)
                } else {
                    0.0f32.max(bot + 40.)
                };
                if next_y < best_y {
                    best_col = cand;
                    best_y = next_y;
                }
            }
            positions.insert(
                node.id.clone(),
                Coord {
                    x: free_x + best_col as f32 * (RESOURCE_W + 44.),
                    y: best_y,
                },
            );
            bottoms[best_col] = best_y + RESOURCE_H;
            core_ids.push(node.id.clone());
        }
    }

    // External rail
    let mut external: Vec<&TopologyNodeDto> = nodes
        .iter()
        .filter(|n| n.zone.as_deref() == Some("external"))
        .collect();
    external.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let ext_anchors = with_container_anchors(nodes, &positions);
    let mut desired_ext: Vec<(&TopologyNodeDto, f32)> = external
        .iter()
        .map(|&n| {
            let y = neighbour_avg_y(&peers, &ext_anchors, &n.id);
            (n, if y.is_finite() { y } else { 0. })
        })
        .collect();
    desired_ext.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));
    let mut next_y = 0.0f32;
    for (node, dy) in desired_ext {
        let y = dy.max(next_y);
        positions.insert(
            node.id.clone(),
            Coord {
                x: -(RESOURCE_W + 144.),
                y,
            },
        );
        next_y = y + RESOURCE_H + 30.;
        core_ids.push(node.id.clone());
    }

    // Unconnected shelf
    let mut core_bottom = vnet_y.max(0.);
    for n in nodes {
        if n.zone.as_deref() != Some("unconnected")
            && let Some(p) = positions.get(&n.id)
        {
            core_bottom = core_bottom.max(p.y + RESOURCE_H);
        }
    }
    let mut shelf: Vec<&TopologyNodeDto> = nodes
        .iter()
        .filter(|n| n.zone.as_deref() == Some("unconnected"))
        .collect();
    shelf.sort_by(|a, b| {
        let ka = a.azure_type.as_deref().unwrap_or(&a.name);
        let kb = b.azure_type.as_deref().unwrap_or(&b.name);
        ka.cmp(kb).then_with(|| a.id.cmp(&b.id))
    });
    let shelf_h = if shelf.iter().any(|n| n.kind == "resource") {
        RESOURCE_H
    } else {
        AGGREGATE_H
    };
    let shelf_cols = shelf
        .len()
        .max(1)
        .min(column_count(core_width, AGGREGATE_W, 34., 5));
    for (index, node) in shelf.iter().enumerate() {
        let (cx, cy, _) = grid_pos(
            shelf.len(),
            shelf_cols,
            index,
            AGGREGATE_W,
            shelf_h,
            34.,
            24.,
        );
        positions.insert(
            node.id.clone(),
            Coord {
                x: cx,
                y: core_bottom + 320. + cy,
            },
        );
        secondary_ids.push(node.id.clone());
    }

    if core_ids.is_empty() {
        core_ids = secondary_ids;
    }
    (positions, core_ids)
}

fn layout_neighbourhood(
    nodes: &[TopologyNodeDto],
    links: &[&TopologyLinkDto],
    viewport_w: f32,
) -> (HashMap<String, Coord>, Vec<String>) {
    let mut positions = HashMap::new();
    let mut core_ids = Vec::new();
    let Some(subject) = nodes.iter().find(|n| n.hop == Some(0)) else {
        return (positions, core_ids);
    };
    positions.insert(subject.id.clone(), Coord { x: 0., y: 0. });
    core_ids.push(subject.id.clone());

    let peers = neighbours_by_id(links);
    let mut scores: HashMap<&str, isize> = HashMap::new();
    for l in links {
        if l.source_id == subject.id {
            *scores.entry(l.target_id.as_str()).or_default() += l.count as isize;
        }
        if l.target_id == subject.id {
            *scores.entry(l.source_id.as_str()).or_default() -= l.count as isize;
        }
    }
    let mut sides: HashMap<&str, i32> = HashMap::new();
    for n in nodes.iter().filter(|n| n.hop == Some(1)) {
        let score = scores.get(n.id.as_str()).copied().unwrap_or(0);
        let side = if score > 0 {
            1
        } else if score < 0 || n.id < subject.id {
            -1
        } else {
            1
        };
        sides.insert(n.id.as_str(), side);
    }
    for n in nodes.iter().filter(|n| n.hop.unwrap_or(0) > 1) {
        let score: i32 = peers
            .get(n.id.as_str())
            .into_iter()
            .flatten()
            .filter_map(|p| sides.get(*p))
            .sum();
        let side = if score > 0 {
            1
        } else if score < 0 || n.id < subject.id {
            -1
        } else {
            1
        };
        sides.insert(n.id.as_str(), side);
    }

    let col_gap = (viewport_w / 3.2).clamp(300., 410.);
    for hop in [1u32, 2u32] {
        for side in [-1i32, 1i32] {
            let mut members: Vec<&TopologyNodeDto> = nodes
                .iter()
                .filter(|n| n.hop == Some(hop) && sides.get(n.id.as_str()) == Some(&side))
                .collect();
            // The second step follows the first, so their lines do not cross.
            let near: HashMap<&str, f32> = members
                .iter()
                .map(|n| (n.id.as_str(), neighbour_avg_y(&peers, &positions, &n.id)))
                .collect();
            members.sort_by(|a, b| {
                let by_name = a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id));
                if hop == 1 {
                    return by_name;
                }
                near[a.id.as_str()]
                    .total_cmp(&near[b.id.as_str()])
                    .then(by_name)
            });
            let len = members.len() as f32;
            for (index, node) in members.iter().enumerate() {
                positions.insert(
                    node.id.clone(),
                    Coord {
                        x: side as f32 * hop as f32 * col_gap,
                        y: (index as f32 - (len - 1.) / 2.) * (RESOURCE_H + 38.),
                    },
                );
                if hop == 1 {
                    core_ids.push(node.id.clone());
                }
            }
        }
    }
    (positions, core_ids)
}

fn measure(
    nodes: &[TopologyNodeDto],
    links: &[&TopologyLinkDto],
    level: &str,
    viewport_w: f32,
) -> Measured {
    let (mut positions, entry_ids) = if level == "group" {
        layout_group(nodes, links, viewport_w)
    } else {
        layout_neighbourhood(nodes, links, viewport_w)
    };
    let mut frames: HashMap<String, (f32, f32)> = HashMap::new();
    for kind in ["subnet", "vnet"] {
        let matching: Vec<&TopologyNodeDto> = nodes.iter().filter(|n| n.kind == kind).collect();
        for (index, n) in matching.iter().enumerate() {
            let child_boxes: Vec<(f32, f32, f32, f32)> = nodes
                .iter()
                .filter(|c| c.parent_id.as_deref() == Some(n.id.as_str()))
                .filter_map(|c| {
                    let p = positions.get(&c.id)?;
                    let (w, h) = frames
                        .get(&c.id)
                        .copied()
                        .unwrap_or((RESOURCE_W, RESOURCE_H));
                    Some((p.x - w / 2., p.y - h / 2., p.x + w / 2., p.y + h / 2.))
                })
                .collect();
            if child_boxes.is_empty() {
                positions.entry(n.id.clone()).or_insert(Coord {
                    x: 168.,
                    y: index as f32 * 142. + 65.,
                });
                frames.insert(
                    n.id.clone(),
                    if kind == "subnet" {
                        (242., 52.)
                    } else {
                        (242., 98.)
                    },
                );
                continue;
            }
            let min_x = child_boxes
                .iter()
                .map(|c| c.0)
                .fold(f32::INFINITY, f32::min)
                - 18.;
            let min_y = child_boxes
                .iter()
                .map(|c| c.1)
                .fold(f32::INFINITY, f32::min)
                - 40.;
            let max_x = child_boxes
                .iter()
                .map(|c| c.2)
                .fold(f32::NEG_INFINITY, f32::max)
                + 18.;
            let max_y = child_boxes
                .iter()
                .map(|c| c.3)
                .fold(f32::NEG_INFINITY, f32::max)
                + 18.;
            positions.insert(
                n.id.clone(),
                Coord {
                    x: (min_x + max_x) / 2.,
                    y: (min_y + max_y) / 2.,
                },
            );
            frames.insert(n.id.clone(), (max_x - min_x, max_y - min_y));
        }
    }
    (positions, frames, entry_ids)
}

struct GroupBox {
    w: f32,
    h: f32,
    local: HashMap<String, Coord>,
    frames: HashMap<String, (f32, f32)>,
}

fn group_box(
    nodes: &[TopologyNodeDto],
    links: &[&TopologyLinkDto],
    viewport_w: f32,
    mirror: bool,
) -> GroupBox {
    let (positions, frames, _) = measure(nodes, links, "group", viewport_w);
    let mut local: HashMap<String, Coord> = HashMap::new();
    let networks: Vec<&TopologyNodeDto> = nodes.iter().filter(|n| n.kind == "vnet").collect();
    let mut rail: Vec<&TopologyNodeDto> = nodes
        .iter()
        .filter(|n| {
            n.kind == "resource" && n.parent_id.is_none() && n.zone.as_deref() == Some("core")
        })
        .collect();
    let shelf: Vec<&TopologyNodeDto> = nodes
        .iter()
        .filter(|n| n.zone.as_deref() == Some("unconnected"))
        .collect();

    let mut nw = 0.0f32;
    let mut nh = 0.0f32;
    for network in &networks {
        let (w, h) = frames[&network.id];
        let p = positions[&network.id];
        let mut ids = HashSet::new();
        ids.insert(network.id.as_str());
        for c in nodes {
            if c.parent_id.as_deref() == Some(network.id.as_str()) {
                ids.insert(c.id.as_str());
            }
        }
        for c in nodes {
            if !ids.contains(c.id.as_str())
                && !c.parent_id.as_deref().is_some_and(|pid| ids.contains(pid))
            {
                continue;
            }
            let q = positions[&c.id];
            local.insert(
                c.id.clone(),
                Coord {
                    x: q.x - p.x + w / 2.,
                    y: q.y - p.y + nh + h / 2.,
                },
            );
        }
        nw = nw.max(w);
        nh += h + 44.;
    }
    if nh > 0. {
        nh -= 44.;
    }

    rail.sort_by(|a, b| positions[&a.id].y.total_cmp(&positions[&b.id].y));
    // Scale rail columns to match the VNet height (up to 5 columns) so large
    // service counts spread horizontally across widescreen displays instead of
    // forming a tall 2-column skyscraper.
    let cols = if rail.is_empty() {
        0
    } else if nw > 0. && rail.len() <= 3 {
        1
    } else {
        let target_rows = ((nh / 156.).ceil() as usize).clamp(2, 4);
        rail.len().div_ceil(target_rows).clamp(2, 5).min(rail.len())
    };
    if cols > 1 {
        let index: HashMap<&str, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let peers = both_ways(links.iter().filter_map(|l| {
            Some((
                *index.get(l.source_id.as_str())?,
                *index.get(l.target_id.as_str())?,
            ))
        }));
        let mut order: Vec<usize> = rail.iter().map(|n| index[n.id.as_str()]).collect();
        draw_together(
            &mut order,
            &peers,
            // Straight across or down is one line; anything else has to turn.
            |a, b| {
                let (x, y) = (a.0.abs_diff(b.0) as f32, a.1.abs_diff(b.1) as f32);
                x + y + if x > 0. && y > 0. { 0.5 } else { 0. }
            },
            |at| (at % cols, at / cols),
        );
        rail = order.into_iter().map(|i| &nodes[i]).collect();
    }
    let rw = if cols > 0 {
        cols as f32 * 208. - 44.
    } else {
        0.
    };
    let rh = if cols > 0 {
        rail.len().div_ceil(cols) as f32 * 156. - 40.
    } else {
        0.
    };
    let core_w = nw + rw + if nw > 0. && rw > 0. { 64. } else { 0. };
    let core_h = nh.max(rh);
    let shelf_cols = shelf
        .len()
        .min((((core_w + 24.) / 212.).floor() as usize).clamp(3, 6))
        .max(1);
    let shelf_w = if shelf.is_empty() {
        0.
    } else {
        shelf_cols as f32 * 212. - 24.
    };
    let width = 244.0f32.max(core_w).max(shelf_w);
    let height = core_h
        + if shelf.is_empty() {
            0.
        } else {
            (if core_h > 0. { 40. } else { 0. }) + shelf.len().div_ceil(shelf_cols) as f32 * 136.
                - 20.
        };
    let left = (width - core_w) / 2.;
    for p in local.values_mut() {
        p.x += left + if mirror { core_w - nw } else { 0. };
        p.y += (core_h - nh) / 2.;
    }

    let mut targets: HashMap<&str, Vec<f32>> = HashMap::new();
    if nw > 0. && cols == 1 {
        let mut record = |id: &'static str, peer: &str| {
            let _ = (id, peer);
        };
        let _ = &mut record;
        for link in links {
            for (id, peer) in [
                (link.source_id.as_str(), link.target_id.as_str()),
                (link.target_id.as_str(), link.source_id.as_str()),
            ] {
                if let Some(&point) = local.get(peer) {
                    let y = if let Some(&(_, fh)) = frames.get(peer) {
                        point.y - 0.22 * fh + RESOURCE_H / 2. - SERVICE_TOP - SERVICE_SIZE / 2.
                    } else {
                        point.y
                    };
                    targets.entry(id).or_default().push(y);
                }
            }
        }
    }

    let mut previous = f32::NEG_INFINITY;
    for (i, n) in rail.iter().enumerate() {
        let mut y = (core_h - rh) / 2. + (i / cols) as f32 * 156. + RESOURCE_H / 2.;
        if !targets.is_empty() {
            let ideal = targets
                .get(n.id.as_str())
                .map_or(y, |list| list.iter().sum::<f32>() / list.len() as f32);
            let start = (RESOURCE_H / 2.).max(previous + 136.);
            let end = core_h - RESOURCE_H / 2. - (rail.len() - i - 1) as f32 * 136.;
            y = ideal.max(start).min(end);
            previous = y;
        }
        local.insert(
            n.id.clone(),
            Coord {
                x: left
                    + if mirror { 0. } else { core_w - rw }
                    + (i % cols) as f32 * 208.
                    + RESOURCE_W / 2.,
                y,
            },
        );
    }

    for (i, n) in shelf.iter().enumerate() {
        local.insert(
            n.id.clone(),
            Coord {
                x: width / 2. + ((i % shelf_cols) as f32 - (shelf_cols as f32 - 1.) / 2.) * 212.,
                y: core_h
                    + if core_h > 0. { 40. } else { 0. }
                    + (i / shelf_cols) as f32 * 136.
                    + RESOURCE_H / 2.,
            },
        );
    }

    GroupBox {
        w: width + 40.,
        h: height + 88.,
        local,
        frames,
    }
}

/// Which cards have a line between them, whether they are open or not.
fn group_pairs(
    graph: &TopologyGraphDto,
    children: &nested::Children,
) -> HashMap<usize, Vec<usize>> {
    let mut card: HashMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    for (&group, span) in children {
        for n in &graph.nodes[span.clone()] {
            card.insert(n.id.as_str(), group);
        }
    }
    let pairs: std::collections::BTreeSet<(usize, usize)> = graph
        .links
        .iter()
        .filter_map(|l| {
            let a = *card.get(l.source_id.as_str())?;
            let b = *card.get(l.target_id.as_str())?;
            (a != b).then_some((a.min(b), a.max(b)))
        })
        .collect();
    both_ways(pairs)
}

fn both_ways(pairs: impl IntoIterator<Item = (usize, usize)>) -> HashMap<usize, Vec<usize>> {
    let mut map: HashMap<usize, Vec<usize>> = HashMap::new();
    for (a, b) in pairs {
        map.entry(a).or_default().push(b);
        map.entry(b).or_default().push(a);
    }
    map
}

/// Swaps things in a row or a grid while that brings linked ones closer, so
/// their lines are short. What has no links keeps its order, by name, at the end.
fn draw_together(
    items: &mut [usize],
    peers: &HashMap<usize, Vec<usize>>,
    distance: impl Fn((usize, usize), (usize, usize)) -> f32,
    place: impl Fn(usize) -> (usize, usize),
) {
    items.sort_by_key(|i| !peers.contains_key(i));
    let linked = items.iter().take_while(|i| peers.contains_key(i)).count();
    // Past this the search takes longer than it is worth.
    if !(3..=80).contains(&linked) {
        return;
    }
    let mut spot: HashMap<usize, usize> =
        items.iter().enumerate().map(|(at, &i)| (i, at)).collect();
    let pull = |i: usize, spot: &HashMap<usize, usize>| -> f32 {
        peers[&i]
            .iter()
            .filter_map(|p| spot.get(p))
            .map(|&at| distance(place(spot[&i]), place(at)))
            .sum()
    };
    for _ in 0..12 {
        let mut moved = false;
        for a in 0..linked {
            for b in a + 1..linked {
                let (i, j) = (items[a], items[b]);
                let before = pull(i, &spot) + pull(j, &spot);
                spot.insert(i, b);
                spot.insert(j, a);
                if pull(i, &spot) + pull(j, &spot) < before - 0.01 {
                    items.swap(a, b);
                    moved = true;
                } else {
                    spot.insert(i, a);
                    spot.insert(j, b);
                }
            }
        }
        if !moved {
            break;
        }
    }
}

fn estate_plan(graph: &TopologyGraphDto, children: &nested::Children, viewport_w: f32) -> Measured {
    let mut positions = HashMap::new();
    let mut frames = HashMap::new();
    let mut lane_items: HashMap<&str, Vec<usize>> = graph
        .lanes
        .iter()
        .map(|l| (l.subscription_id.as_str(), Vec::new()))
        .collect();
    let outer = children
        .values()
        .map(|r| r.start)
        .min()
        .unwrap_or(graph.nodes.len());
    for (i, node) in graph.nodes.iter().enumerate().take(outer) {
        if let Some(lane) = node.lane.as_deref()
            && let Some(bucket) = lane_items.get_mut(lane)
        {
            bucket.push(i);
        }
    }

    struct Cell<'a> {
        n: &'a TopologyNodeDto,
        w: f32,
        h: f32,
        inner: Option<GroupBox>,
    }
    struct Row<'a> {
        w: f32,
        h: f32,
        items: Vec<Cell<'a>>,
    }
    struct LaneBlock<'a> {
        w: f32,
        main_w: f32,
        rows: Vec<Row<'a>>,
        side_stack: Vec<Cell<'a>>,
        expanded: bool,
    }
    struct Band<'a> {
        w: f32,
        h: f32,
        lanes: Vec<LaneBlock<'a>>,
    }

    let pairs = group_pairs(graph, children);
    for items in lane_items.values_mut() {
        draw_together(
            items,
            &pairs,
            |a, b| (a.0 as f32 - b.0 as f32).abs(),
            |at| (at, 0),
        );
    }

    let available = (viewport_w * 1.75).max(1320.);
    let mut bands: Vec<Band<'_>> = Vec::new();
    for lane in &graph.lanes {
        let Some(items) = lane_items.get(lane.subscription_id.as_str()) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        // The first open group turns its network to the ones after it.
        let first = items.iter().find(|i| children.contains_key(i));
        let cells: Vec<Cell<'_>> = items
            .iter()
            .map(|i| {
                let mirror = Some(i) == first && items.len() > 1;
                let &i = i;
                let n = &graph.nodes[i];
                if let Some(span) = children.get(&i) {
                    let members = &graph.nodes[span.clone()];
                    let ids: HashSet<&str> = members.iter().map(|m| m.id.as_str()).collect();
                    let links: Vec<&TopologyLinkDto> = graph
                        .links
                        .iter()
                        .filter(|l| {
                            ids.contains(l.source_id.as_str()) && ids.contains(l.target_id.as_str())
                        })
                        .collect();
                    let gb = group_box(members, &links, viewport_w, mirror);
                    Cell {
                        n,
                        w: gb.w,
                        h: gb.h,
                        inner: Some(gb),
                    }
                } else {
                    let bar = n.kind == "subscription";
                    Cell {
                        n,
                        w: if bar { LANE_BAR_W } else { GROUP_W },
                        h: if bar { LANE_BAR_H } else { 76. },
                        inner: None,
                    }
                }
            })
            .collect();

        // Separate expanded groups from collapsed group cards when both exist in
        // an expanded subscription lane: place expanded groups side-by-side first,
        // and stack collapsed cards neatly in a compact vertical column beside them
        // so small cards never create 1,000px of empty whitespace underneath.
        let has_expanded = lane.expanded && cells.iter().any(|c| c.inner.is_some());
        let has_collapsed = lane.expanded && cells.iter().any(|c| c.inner.is_none());
        let mut rows: Vec<Row<'_>> = Vec::new();
        let mut side_stack: Vec<Cell<'_>> = Vec::new();
        for c in cells {
            if has_expanded && has_collapsed && c.inner.is_none() {
                side_stack.push(c);
                continue;
            }
            let fits = rows.last().is_some_and(|r| r.w + 56. + c.w <= available);
            if !fits {
                rows.push(Row {
                    w: 0.,
                    h: 0.,
                    items: Vec::new(),
                });
            }
            let row = rows.last_mut().expect("row just pushed");
            row.w += if row.w > 0. { 56. } else { 0. } + c.w;
            row.h = row.h.max(c.h);
            row.items.push(c);
        }
        let side_w = if side_stack.is_empty() {
            0.
        } else {
            side_stack.iter().map(|c| c.w).fold(0.0f32, f32::max) + 40.
        };
        let side_h = if side_stack.is_empty() {
            0.
        } else {
            side_stack.iter().map(|c| c.h + 16.).sum::<f32>() - 16.
        };
        let pad_w = if lane.expanded { LANE_SIDE * 2. } else { 0. };
        let main_w = rows.iter().map(|r| r.w).fold(0.0f32, f32::max);
        let w = (main_w + side_w + pad_w).max(LANE_BAR_W);
        let main_h = if rows.is_empty() {
            0.
        } else {
            rows.iter().map(|r| r.h + ROW_GAP).sum::<f32>() - ROW_GAP
        };
        let h = main_h.max(side_h)
            + if lane.expanded {
                LANE_TOP + LANE_FOOT
            } else {
                0.
            };
        let fits_band = bands.last().is_some_and(|b| b.w + 44. + w <= available);
        if !fits_band {
            bands.push(Band {
                w: 0.,
                h: 0.,
                lanes: Vec::new(),
            });
        }
        let band = bands.last_mut().expect("band just pushed");
        band.w += if band.w > 0. { 44. } else { 0. } + w;
        band.h = band.h.max(h);
        band.lanes.push(LaneBlock {
            w,
            main_w,
            rows,
            side_stack,
            expanded: lane.expanded,
        });
    }

    let mut top = 0.0f32;
    for band in bands {
        let mut left = -band.w / 2.;
        for lane in band.lanes {
            let content_top = top + if lane.expanded { LANE_TOP } else { 0. };
            let mut y = content_top;
            let main_origin_x = if lane.side_stack.is_empty() {
                left
            } else {
                left + LANE_SIDE
            };
            for row in lane.rows {
                let mut x = if lane.side_stack.is_empty() {
                    left + (lane.w - row.w) / 2.
                } else {
                    main_origin_x + (lane.main_w - row.w) / 2.
                };
                for cell in row.items {
                    let top_y = if cell.inner.is_some() {
                        y + (row.h - cell.h) / 2.
                    } else {
                        y
                    };
                    positions.insert(
                        cell.n.id.clone(),
                        Coord {
                            x: x + cell.w / 2.,
                            y: top_y + cell.h / 2.,
                        },
                    );
                    frames.insert(cell.n.id.clone(), (cell.w, cell.h));
                    if let Some(gb) = cell.inner {
                        for (id, p) in gb.local {
                            positions.insert(
                                id,
                                Coord {
                                    x: x + 20. + p.x,
                                    y: top_y + 64. + p.y,
                                },
                            );
                        }
                        for (id, b) in gb.frames {
                            frames.insert(id, b);
                        }
                    }
                    x += cell.w + 56.;
                }
                y += row.h + ROW_GAP;
            }
            if !lane.side_stack.is_empty() {
                let side_x = main_origin_x + lane.main_w + 40.;
                let mut sy = content_top;
                for cell in lane.side_stack {
                    positions.insert(
                        cell.n.id.clone(),
                        Coord {
                            x: side_x + cell.w / 2.,
                            y: sy + cell.h / 2.,
                        },
                    );
                    frames.insert(cell.n.id.clone(), (cell.w, cell.h));
                    sy += cell.h + 16.;
                }
            }
            left += lane.w + 44.;
        }
        top += band.h + 32.;
    }

    let entry_ids = graph.nodes[..outer].iter().map(|n| n.id.clone()).collect();
    (positions, frames, entry_ids)
}

pub(in crate::shell::maps) fn plan(
    graph: &TopologyGraphDto,
    children: &nested::Children,
    viewport_w: f32,
) -> Layout {
    let (mut positions, frames, entry_ids) = if graph.level == "estate" {
        estate_plan(graph, children, viewport_w)
    } else {
        let all_links: Vec<&TopologyLinkDto> = graph.links.iter().collect();
        measure(&graph.nodes, &all_links, &graph.level, viewport_w)
    };
    // Lines run on lanes, so the middle of everything they can meet sits on one.
    for (i, n) in graph.nodes.iter().enumerate() {
        if matches!(n.kind.as_str(), "vnet" | "subnet") || children.contains_key(&i) {
            continue;
        }
        let icon = matches!(n.kind.as_str(), "resource" | "external");
        let rise = if icon {
            RESOURCE_H / 2. - SERVICE_TOP - SERVICE_SIZE / 2.
        } else {
            0.
        };
        if let Some(p) = positions.get_mut(&n.id) {
            p.x = (p.x / route::PITCH).round() * route::PITCH;
            p.y = ((p.y - rise) / route::PITCH).round() * route::PITCH + rise;
        }
    }
    let entry_set: HashSet<&str> = entry_ids.iter().map(String::as_str).collect();
    let mut bounds: HashMap<&str, Rect> = HashMap::with_capacity(graph.nodes.len());
    let nodes: Vec<Option<Tile>> = graph
        .nodes
        .iter()
        .map(|n| {
            let p = *positions.get(&n.id)?;
            let (w, h) = frames.get(&n.id).copied().unwrap_or(match n.kind.as_str() {
                "subscription" => (LANE_BAR_W, LANE_BAR_H),
                "resource-group" => (GROUP_W, GROUP_H),
                "aggregate" => (AGGREGATE_W, AGGREGATE_H),
                _ => (RESOURCE_W, RESOURCE_H),
            });
            let rect = Rect {
                x1: p.x - w / 2.,
                x2: p.x + w / 2.,
                y1: p.y - h / 2.,
                y2: p.y + h / 2.,
                bottom_exit: None,
            };
            bounds.insert(
                n.id.as_str(),
                if matches!(n.kind.as_str(), "resource" | "external") {
                    service_boundary(p, n)
                } else {
                    rect
                },
            );
            Some(Tile {
                x: rect.x1,
                y: rect.y1,
                w,
                h,
                entry: entry_set.contains(n.id.as_str()),
            })
        })
        .collect();

    let lines = connectors(graph, children, &nodes, &bounds);
    Layout { nodes, lines }
}

/// The box round two others.
pub(super) fn around(a: Tile, b: Tile) -> Tile {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Tile {
        x,
        y,
        w: (a.x + a.w).max(b.x + b.w) - x,
        h: (a.y + a.h).max(b.y + b.h) - y,
        entry: a.entry,
    }
}

/// What the router needs to know about every box, and the lines it makes.
fn connectors(
    graph: &TopologyGraphDto,
    children: &nested::Children,
    tiles: &[Option<Tile>],
    bounds: &HashMap<&str, Rect>,
) -> Vec<Vec<Coord>> {
    let index: HashMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let mut owner = vec![None; graph.nodes.len()];
    for (&group, span) in children {
        owner[span.clone()].fill(Some(group));
    }
    // The frame of each open subscription comes after the nodes.
    let mut lanes: HashMap<&str, usize> = HashMap::new();
    let mut frames: Vec<route::Item> = vec![];
    for lane in graph.lanes.iter().filter(|l| l.expanded) {
        let Some(t) = graph
            .nodes
            .iter()
            .zip(tiles)
            .filter(|(n, _)| n.lane.as_deref() == Some(&lane.subscription_id))
            .filter_map(|(_, t)| *t)
            .reduce(around)
        else {
            continue;
        };
        let t = lane_frame(t);
        lanes.insert(&lane.subscription_id, graph.nodes.len() + frames.len());
        frames.push(route::Item {
            bounds: Rect {
                x1: t.x,
                y1: t.y,
                x2: t.x + t.w,
                y2: t.y + t.h,
                bottom_exit: None,
            },
            solid: vec![],
            toll: Some(2.),
            names: vec![Tile { h: 46., ..t }],
            inside: vec![],
            home: None,
            icon: false,
        });
    }
    let mut items: Vec<route::Item> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let tile = tiles[i].unwrap_or(Tile {
                x: 0.,
                y: 0.,
                w: 0.,
                h: 0.,
                entry: false,
            });
            let home = n.lane.as_deref().and_then(|id| lanes.get(id)).copied();
            let mut inside = vec![];
            let mut at = n;
            while let Some(&up) = at.parent_id.as_deref().and_then(|id| index.get(id)) {
                inside.push(up);
                at = &graph.nodes[up];
            }
            inside.extend(owner[i]);
            inside.extend(home);
            let icon = matches!(n.kind.as_str(), "resource" | "external");
            let strip = |x: f32, y: f32, w: f32, h: f32| Tile {
                x,
                y,
                w,
                h,
                entry: false,
            };
            let (toll, names) = match n.kind.as_str() {
                "vnet" => (
                    Some(4.),
                    vec![strip(tile.x, tile.y - 14., name_width(n), 28.)],
                ),
                "subnet" => (
                    Some(2.),
                    vec![strip(tile.x, tile.y - 14., name_width(n), 28.)],
                ),
                _ if children.contains_key(&i) => {
                    (Some(3.), vec![strip(tile.x, tile.y, tile.w, 42.)])
                }
                _ => (None, vec![]),
            };
            let solid = if toll.is_some() {
                vec![]
            } else if icon {
                let mid = tile.x + tile.w / 2.;
                let label = label_box(n);
                let mut solid = vec![
                    strip(
                        mid - SERVICE_SIZE / 2.,
                        tile.y + SERVICE_TOP,
                        SERVICE_SIZE,
                        SERVICE_SIZE,
                    ),
                    strip(
                        mid - label.0 / 2.,
                        tile.y + SERVICE_TOP + SERVICE_SIZE,
                        label.0,
                        label.1,
                    ),
                ];
                if n.finding_count > 0 {
                    solid.push(strip(mid - 54., tile.y - 6., 34., 18.));
                }
                solid
            } else {
                vec![tile]
            };
            route::Item {
                bounds: bounds.get(n.id.as_str()).copied().unwrap_or(Rect {
                    x1: tile.x,
                    y1: tile.y,
                    x2: tile.x + tile.w,
                    y2: tile.y + tile.h,
                    bottom_exit: None,
                }),
                solid,
                toll,
                names,
                inside,
                home,
                icon,
            }
        })
        .collect();
    items.extend(frames);
    let links: Vec<(usize, usize)> = graph
        .links
        .iter()
        .map(|l| (index[l.source_id.as_str()], index[l.target_id.as_str()]))
        .collect();
    route::connect(&items, &links)
}

/// The width of a frame's name with the address beside it.
fn name_width(n: &TopologyNodeDto) -> f32 {
    (n.name.chars().count() + n.subtitle.chars().count()) as f32 * 6.4 + 48.
}

/// The room a service's name and second line take under its icon.
fn label_box(n: &TopologyNodeDto) -> (f32, f32) {
    let name = n.name.chars().count() as f32 * 6.6;
    let detail = n.subtitle.chars().count() as f32 * 6.2;
    let limit = RESOURCE_W - 8.;
    let lines = if name > limit { 2. } else { 1. };
    let lines = lines + if n.subtitle.is_empty() { 0. } else { 1. };
    (
        name.max(detail).min(limit) + 6.,
        (4f32 + lines * 14.25).min(RESOURCE_H - SERVICE_TOP - SERVICE_SIZE),
    )
}
