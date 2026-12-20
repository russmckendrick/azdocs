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

type Measured = (
    HashMap<String, Coord>,
    HashMap<String, (f32, f32)>,
    Vec<String>,
);

#[derive(Clone, Copy)]
struct Rect {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    bottom_exit: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
enum TaxiDir {
    Horizontal,
    Vertical,
}

fn service_boundary(center: Coord) -> Rect {
    let y1 = center.y - RESOURCE_H / 2. + SERVICE_TOP;
    Rect {
        x1: center.x - SERVICE_SIZE / 2.,
        x2: center.x + SERVICE_SIZE / 2.,
        y1,
        y2: y1 + SERVICE_SIZE,
        bottom_exit: Some(center.y + RESOURCE_H / 2.),
    }
}

fn port_position(bounds: Rect, side: Side, offset: f32) -> Coord {
    match side {
        Side::Left => Coord {
            x: bounds.x1,
            y: bounds.y1 + (bounds.y2 - bounds.y1) * offset,
        },
        Side::Right => Coord {
            x: bounds.x2,
            y: bounds.y1 + (bounds.y2 - bounds.y1) * offset,
        },
        Side::Top => Coord {
            x: bounds.x1 + (bounds.x2 - bounds.x1) * offset,
            y: bounds.y1,
        },
        Side::Bottom => Coord {
            x: bounds.x1 + (bounds.x2 - bounds.x1) * offset,
            y: bounds.bottom_exit.unwrap_or(bounds.y2),
        },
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
            members.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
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

    let available = (viewport_w * 1.75).max(1320.);
    let mut bands: Vec<Band<'_>> = Vec::new();
    for lane in &graph.lanes {
        let Some(items) = lane_items.get(lane.subscription_id.as_str()) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        let cells: Vec<Cell<'_>> = items
            .iter()
            .enumerate()
            .map(|(k, &i)| {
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
                    let gb = group_box(members, &links, viewport_w, k == 0 && items.len() > 1);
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
        let pad_w = if lane.expanded { 36. } else { 0. };
        let main_w = rows.iter().map(|r| r.w).fold(0.0f32, f32::max);
        let w = (main_w + side_w + pad_w).max(LANE_BAR_W);
        let main_h = if rows.is_empty() {
            0.
        } else {
            rows.iter().map(|r| r.h + 48.).sum::<f32>() - 48.
        };
        let h = main_h.max(side_h) + if lane.expanded { 80. } else { 0. };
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
            let content_top = top + if lane.expanded { 62. } else { 0. };
            let mut y = content_top;
            let main_origin_x = if lane.side_stack.is_empty() {
                left
            } else {
                left + 18.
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
                y += row.h + 48.;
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

fn connector_sides(source: Coord, target: Coord) -> (Side, Side, TaxiDir) {
    let dx = target.x - source.x;
    let dy = target.y - source.y;
    if dx.abs() >= dy.abs() {
        if dx >= 0. {
            (Side::Right, Side::Left, TaxiDir::Horizontal)
        } else {
            (Side::Left, Side::Right, TaxiDir::Horizontal)
        }
    } else if dy >= 0. {
        (Side::Bottom, Side::Top, TaxiDir::Vertical)
    } else {
        (Side::Top, Side::Bottom, TaxiDir::Vertical)
    }
}

fn port_offset(position: usize, count: usize) -> f32 {
    0.15 + ((position + 1) as f32 / (count + 1) as f32) * 0.7
}

fn projected_port_offsets(axes: &[f32], axis_start: f32, axis_end: f32) -> Vec<f32> {
    let axis_len = (axis_end - axis_start).max(1.);
    let min = 0.15f32;
    let max = 0.85f32;
    let gap = (14. / axis_len).min((max - min) / axes.len().saturating_sub(1).max(1) as f32);
    let desired: Vec<f32> = axes
        .iter()
        .map(|&v| ((v - axis_start) / axis_len).clamp(min, max))
        .collect();
    let mut offsets = desired.clone();
    for i in 1..offsets.len() {
        offsets[i] = offsets[i].max(offsets[i - 1] + gap);
    }
    let n = offsets.len() as f32;
    let desired_center = desired.iter().sum::<f32>() / n;
    let packed_center = offsets.iter().sum::<f32>() / n;
    let lower_shift = min - offsets[0];
    let upper_shift = max - offsets[offsets.len() - 1];
    let shift = (desired_center - packed_center)
        .max(lower_shift)
        .min(upper_shift);
    offsets.into_iter().map(|v| v + shift).collect()
}

pub(in crate::shell::maps) fn plan(
    graph: &TopologyGraphDto,
    children: &nested::Children,
    viewport_w: f32,
) -> Layout {
    let (positions, frames, entry_ids) = if graph.level == "estate" {
        estate_plan(graph, children, viewport_w)
    } else {
        let all_links: Vec<&TopologyLinkDto> = graph.links.iter().collect();
        measure(&graph.nodes, &all_links, &graph.level, viewport_w)
    };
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
                    service_boundary(p)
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

    // The icon sits above the centre of a service's full label box. Project
    // its actual side port onto the opposite frame to avoid short doglegs.
    let mut anchors: HashMap<&str, Coord> =
        positions.iter().map(|(id, &p)| (id.as_str(), p)).collect();
    for (&id, &rect) in &bounds {
        if rect.bottom_exit.is_some()
            && let Some(p) = positions.get(id)
        {
            anchors.insert(
                id,
                Coord {
                    x: p.x,
                    y: (rect.y1 + rect.y2) / 2.,
                },
            );
        }
    }

    struct Endpoint<'a> {
        index: usize,
        edge_id: String,
        is_target: bool,
        node_id: &'a str,
        side: Side,
        opposite_axis: f32,
    }
    let mut working = Vec::with_capacity(graph.links.len());
    let mut groups: HashMap<(&str, Side), Vec<Endpoint<'_>>> = HashMap::new();
    for (index, l) in graph.links.iter().enumerate() {
        let src = anchors
            .get(l.source_id.as_str())
            .copied()
            .unwrap_or(Coord { x: 0., y: 0. });
        let dst = anchors
            .get(l.target_id.as_str())
            .copied()
            .unwrap_or(Coord { x: 0., y: 0. });
        let (src_side, dst_side, dir) = connector_sides(src, dst);
        working.push((l, src_side, dst_side, dir));
        let edge_id = format!("relationship-{index}");
        groups
            .entry((l.source_id.as_str(), src_side))
            .or_default()
            .push(Endpoint {
                index,
                edge_id: edge_id.clone(),
                is_target: false,
                node_id: l.source_id.as_str(),
                side: src_side,
                opposite_axis: if matches!(src_side, Side::Left | Side::Right) {
                    dst.y
                } else {
                    dst.x
                },
            });
        groups
            .entry((l.target_id.as_str(), dst_side))
            .or_default()
            .push(Endpoint {
                index,
                edge_id,
                is_target: true,
                node_id: l.target_id.as_str(),
                side: dst_side,
                opposite_axis: if matches!(dst_side, Side::Left | Side::Right) {
                    src.y
                } else {
                    src.x
                },
            });
    }

    let mut offsets: HashMap<(usize, bool), f32> = HashMap::with_capacity(graph.links.len() * 2);
    for mut endpoints in groups.into_values() {
        endpoints.sort_by(|a, b| {
            a.opposite_axis
                .total_cmp(&b.opposite_axis)
                .then_with(|| a.edge_id.cmp(&b.edge_id))
                .then_with(|| a.is_target.cmp(&b.is_target))
        });
        let first = &endpoints[0];
        let ep_bounds = bounds.get(first.node_id).copied();
        let vertical = matches!(first.side, Side::Left | Side::Right);
        let single_service =
            endpoints.len() == 1 && ep_bounds.is_some_and(|b| b.bottom_exit.is_some());
        let projected = if let Some(b) = ep_bounds
            && !single_service
        {
            let axes: Vec<f32> = endpoints.iter().map(|e| e.opposite_axis).collect();
            projected_port_offsets(
                &axes,
                if vertical { b.y1 } else { b.x1 },
                if vertical { b.y2 } else { b.x2 },
            )
        } else {
            (0..endpoints.len())
                .map(|pos| port_offset(pos, endpoints.len()))
                .collect()
        };
        for (ep, off) in endpoints.into_iter().zip(projected) {
            offsets.insert((ep.index, ep.is_target), off);
        }
    }

    // Collect expanded resource-group boxes so horizontal cross-group connectors
    // route cleanly around intervening groups instead of slicing through them.
    let mut node_owner_group: HashMap<&str, usize> = HashMap::new();
    for (&group_idx, span) in children {
        node_owner_group.insert(graph.nodes[group_idx].id.as_str(), group_idx);
        for child in &graph.nodes[span.clone()] {
            node_owner_group.insert(child.id.as_str(), group_idx);
        }
    }
    let group_obstacles: Vec<(usize, Rect)> = children
        .keys()
        .filter_map(|&gi| {
            let rect = *bounds.get(graph.nodes[gi].id.as_str())?;
            Some((gi, rect))
        })
        .collect();

    let mut detour_slot = 0usize;
    let lines = working
        .into_iter()
        .enumerate()
        .map(|(index, (l, src_side, dst_side, dir))| {
            let src_off = offsets.get(&(index, false)).copied().unwrap_or(0.5);
            let dst_off = offsets.get(&(index, true)).copied().unwrap_or(0.5);
            let turn = (50. + (dst_off - 0.5) * 32. + (src_off - 0.5) * 18.).clamp(30., 70.);
            let fraction = (turn * 10.).round() / 1000.;
            let fallback = Rect {
                x1: 0.,
                y1: 0.,
                x2: 0.,
                y2: 0.,
                bottom_exit: None,
            };
            let from = port_position(
                bounds
                    .get(l.source_id.as_str())
                    .copied()
                    .unwrap_or(fallback),
                src_side,
                src_off,
            );
            let to = port_position(
                bounds
                    .get(l.target_id.as_str())
                    .copied()
                    .unwrap_or(fallback),
                dst_side,
                dst_off,
            );
            if matches!(dir, TaxiDir::Horizontal) && !group_obstacles.is_empty() {
                let src_g = node_owner_group.get(l.source_id.as_str()).copied();
                let dst_g = node_owner_group.get(l.target_id.as_str()).copied();
                let min_x = from.x.min(to.x);
                let max_x = from.x.max(to.x);
                let min_y = from.y.min(to.y);
                let max_y = from.y.max(to.y);
                let blocking: Vec<Rect> = group_obstacles
                    .iter()
                    .filter(|&&(gi, r)| {
                        Some(gi) != src_g
                            && Some(gi) != dst_g
                            && r.x2 > min_x + 4.
                            && r.x1 < max_x - 4.
                            && r.y2 > min_y - 6.
                            && r.y1 < max_y + 6.
                    })
                    .map(|&(_, r)| r)
                    .collect();
                if !blocking.is_empty() {
                    let obs_top = blocking.iter().map(|r| r.y1).fold(f32::INFINITY, f32::min);
                    let obs_bot = blocking
                        .iter()
                        .map(|r| r.y2)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let obs_left = blocking.iter().map(|r| r.x1).fold(f32::INFINITY, f32::min);
                    let obs_right = blocking
                        .iter()
                        .map(|r| r.x2)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let stagger = (detour_slot as f32) * 8.;
                    detour_slot += 1;
                    let mid_y = (from.y + to.y) / 2.;
                    let above = obs_top - 22. - stagger;
                    let below = obs_bot + 22. + stagger;
                    let detour_y = if (mid_y - above).abs() <= (mid_y - below).abs() {
                        above
                    } else {
                        below
                    };
                    let (out_x, in_x) = if from.x <= to.x {
                        (
                            (obs_left - 20. - stagger * 0.5).max(from.x + 16.),
                            (obs_right + 20. + stagger * 0.5).min(to.x - 16.),
                        )
                    } else {
                        (
                            (obs_right + 20. + stagger * 0.5).min(from.x - 16.),
                            (obs_left - 20. - stagger * 0.5).max(to.x + 16.),
                        )
                    };
                    return vec![
                        from,
                        Coord {
                            x: out_x,
                            y: from.y,
                        },
                        Coord {
                            x: out_x,
                            y: detour_y,
                        },
                        Coord {
                            x: in_x,
                            y: detour_y,
                        },
                        Coord { x: in_x, y: to.y },
                        to,
                    ];
                }
            }
            let x = from.x + (to.x - from.x) * fraction;
            let y = from.y + (to.y - from.y) * fraction;
            match dir {
                TaxiDir::Horizontal => vec![from, Coord { x, y: from.y }, Coord { x, y: to.y }, to],
                TaxiDir::Vertical => vec![from, Coord { x: from.x, y }, Coord { x: to.x, y }, to],
            }
        })
        .collect();

    Layout { nodes, lines }
}
