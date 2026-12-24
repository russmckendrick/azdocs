//! Finds a way for each connector round the boxes, on a lane of its own.
//!
//! Lines run on a grid. Every link takes the cheapest path over it, where going
//! through a box, sharing a lane, crossing another line and turning all cost
//! something, so a line does the least bad thing when there is no clean way.
//! The order of the work depends only on the plan, so a map is always the same.
use super::layout::{Rect, Side};
use super::*;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Between two lanes. Positions on a lane are whole multiples of this.
pub(super) const PITCH: f32 = 8.;
/// Between a line and a box it passes.
const CLEAR: f32 = 7.;
/// Room for a line that has to go round everything.
const VERGE: i32 = 10;

const WALL: f32 = 300.;
const BEND: f32 = 7.;
const CROSS: f32 = 6.;
const SHARE: f32 = 45.;
const NEAR: f32 = 1.4;
/// Along a frame's edge, where a line would hide it.
const EDGE: f32 = 2.5;
/// Over the name of a frame.
const NAME: f32 = 12.;

/// A box as the router sees it.
pub(super) struct Item {
    /// Where ports sit.
    pub bounds: Rect,
    /// What lines go round: an icon and its name are two boxes. None for a frame.
    pub solid: Vec<Tile>,
    /// A frame can be entered, at a price for a line with no business there.
    pub toll: Option<f32>,
    /// The names drawn on a frame.
    pub names: Vec<Tile>,
    /// The frames around it, from the inside out.
    pub inside: Vec<usize>,
    /// The subscription it is in. A line between two things there stays there.
    pub home: Option<usize>,
    /// An icon has one port in its middle; a card may use its whole side.
    pub icon: bool,
}

#[derive(Clone, Copy)]
struct Step {
    total: f32,
    cost: f32,
    state: u32,
}
impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Step {
    // The heap gives the largest first; the state breaks ties the same way each time.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .total
            .total_cmp(&self.total)
            .then_with(|| self.cost.total_cmp(&other.cost))
            .then_with(|| other.state.cmp(&self.state))
    }
}

/// An end of a line: the port, and the first point of the grid outside it.
#[derive(Clone, Copy)]
struct Gate {
    port: Coord,
    cell: usize,
    side: Side,
    bias: f32,
}

/// Where a line comes from along the side, which line, and whether it ends here.
type Port = (f32, usize, bool);
/// The line ends on one side, in order, and the position of this one among them.
type Place = (Vec<(usize, bool)>, usize);

/// How much company counts. The first look only picks sides.
#[derive(Clone, Copy)]
struct Rates {
    share: f32,
    near: f32,
    cross: f32,
}

struct Grid {
    left: i32,
    top: i32,
    wide: usize,
    high: usize,
    solid: Vec<u32>,
    frame: Vec<u32>,
    /// What it costs to be at a point, and to run along it either way.
    names: Vec<f32>,
    edges: [Vec<f32>; 2],
    /// Lines on the step after a point, across then down.
    taken: [Vec<u16>; 2],
    /// Lines through a point, across then down.
    passed: [Vec<u16>; 2],
    cost: Vec<f32>,
    from: Vec<u32>,
    seen: Vec<u32>,
    round: u32,
}

impl Side {
    const ALL: [Self; 4] = [Self::Right, Self::Left, Self::Bottom, Self::Top];
    fn upright(self) -> usize {
        usize::from(matches!(self, Self::Top | Self::Bottom))
    }
    fn outward(self) -> (i32, i32) {
        match self {
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
            Self::Top => (0, -1),
            Self::Bottom => (0, 1),
        }
    }
}

impl Grid {
    fn new(items: &[Item]) -> Self {
        let mut area = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for b in items.iter().map(|i| i.bounds) {
            area[0] = area[0].min(b.x1);
            area[1] = area[1].min(b.y1);
            area[2] = area[2].max(b.x2);
            area[3] = area[3].max(b.y2.max(b.bottom_exit.unwrap_or(b.y2)));
        }
        if !area[0].is_finite() {
            area = [0.; 4];
        }
        let left = (area[0] / PITCH).floor() as i32 - VERGE;
        let top = (area[1] / PITCH).floor() as i32 - VERGE;
        let wide = ((area[2] / PITCH).ceil() as i32 + VERGE - left + 1) as usize;
        let high = ((area[3] / PITCH).ceil() as i32 + VERGE - top + 1) as usize;
        let n = wide * high;
        let mut grid = Self {
            left,
            top,
            wide,
            high,
            solid: vec![0; n],
            frame: vec![0; n],
            names: vec![0.; n],
            edges: [vec![0.; n], vec![0.; n]],
            taken: [vec![0; n], vec![0; n]],
            passed: [vec![0; n], vec![0; n]],
            cost: vec![0.; n * 2],
            from: vec![0; n * 2],
            seen: vec![0; n * 2],
            round: 0,
        };
        // Outer frames first, so a point belongs to the innermost one.
        let mut frames: Vec<usize> = (0..items.len())
            .filter(|&i| items[i].toll.is_some())
            .collect();
        frames.sort_by_key(|&i| (items[i].inside.len(), i));
        for i in frames {
            let b = items[i].bounds;
            grid.each(b.x1, b.y1, b.x2, b.y2, |g, at| g.frame[at] = i as u32 + 1);
            for x in [b.x1, b.x2] {
                grid.each(x - 5., b.y1, x + 5., b.y2, |g, at| g.edges[1][at] = EDGE);
            }
            for y in [b.y1, b.y2] {
                grid.each(b.x1, y - 5., b.x2, y + 5., |g, at| g.edges[0][at] = EDGE);
            }
        }
        for (i, item) in items.iter().enumerate() {
            for t in &item.names {
                grid.each(t.x, t.y, t.x + t.w, t.y + t.h, |g, at| g.names[at] = NAME);
            }
            for t in &item.solid {
                grid.each(
                    t.x - CLEAR,
                    t.y - CLEAR,
                    t.x + t.w + CLEAR,
                    t.y + t.h + CLEAR,
                    |g, at| g.solid[at] = i as u32 + 1,
                );
            }
        }
        grid
    }

    /// Every point strictly inside an area.
    fn each(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, mut f: impl FnMut(&mut Self, usize)) {
        let low = |v: f32, base: i32| ((v / PITCH).floor() as i32 + 1 - base).max(0) as usize;
        let high = |v: f32, base: i32, n: usize| {
            ((v / PITCH).ceil() as i32 - base).clamp(0, n as i32) as usize
        };
        for y in low(y1, self.top)..high(y2, self.top, self.high) {
            for x in low(x1, self.left)..high(x2, self.left, self.wide) {
                f(self, y * self.wide + x);
            }
        }
    }

    fn cell(&self, at: Coord) -> usize {
        let x = ((at.x / PITCH).round() as i32 - self.left).clamp(0, self.wide as i32 - 1);
        let y = ((at.y / PITCH).round() as i32 - self.top).clamp(0, self.high as i32 - 1);
        y as usize * self.wide + x as usize
    }

    fn point(&self, cell: usize) -> Coord {
        Coord {
            x: (self.left + (cell % self.wide) as i32) as f32 * PITCH,
            y: (self.top + (cell / self.wide) as i32) as f32 * PITCH,
        }
    }

    /// A port at `along` on a side. The grid point beside it is clear of the box.
    fn gate(&self, items: &[Item], node: usize, side: Side, along: f32, bias: f32) -> Gate {
        let b = items[node].bounds;
        let port = match side {
            Side::Left => Coord { x: b.x1, y: along },
            Side::Right => Coord { x: b.x2, y: along },
            Side::Top => Coord { x: along, y: b.y1 },
            Side::Bottom => Coord {
                x: along,
                y: b.bottom_exit.unwrap_or(b.y2),
            },
        };
        let (dx, dy) = side.outward();
        // The nearest lane may be a hair inside a frame's own edge.
        let mut cell = self.cell(Coord {
            x: port.x + dx as f32 * (CLEAR + PITCH / 2.),
            y: port.y + dy as f32 * (CLEAR + PITCH / 2.),
        });
        for _ in 0..4 {
            if self.solid[cell] != node as u32 + 1 {
                break;
            }
            cell = self.step(cell, dx, dy).unwrap_or(cell);
        }
        // A turn right at the box would sit under the arrow.
        if let Some(next) = self.step(cell, dx, dy)
            && self.solid[next] == 0
            && self.solid[cell] == 0
        {
            cell = next;
        }
        Gate {
            port,
            cell,
            side,
            bias,
        }
    }

    fn step(&self, cell: usize, dx: i32, dy: i32) -> Option<usize> {
        let x = (cell % self.wide) as i32 + dx;
        let y = (cell / self.wide) as i32 + dy;
        (x >= 0 && y >= 0 && x < self.wide as i32 && y < self.high as i32)
            .then(|| y as usize * self.wide + x as usize)
    }

    /// The cheapest way from one of `starts` to one of `ends`, as points of the grid.
    fn find(
        &mut self,
        starts: &[Gate],
        ends: &[Gate],
        tolls: &[f32],
        rates: Rates,
    ) -> Option<(usize, usize, Vec<usize>)> {
        self.round += 1;
        let round = self.round;
        let wide = self.wide;
        let goal: Vec<(i32, i32, f32)> = ends
            .iter()
            .map(|g| ((g.cell % wide) as i32, (g.cell / wide) as i32, g.bias))
            .collect();
        let left = |cell: usize| {
            let (x, y) = ((cell % wide) as i32, (cell / wide) as i32);
            goal.iter()
                .map(|&(gx, gy, bias)| {
                    let (dx, dy) = ((gx - x).abs(), (gy - y).abs());
                    (dx + dy) as f32 + bias + if dx > 0 && dy > 0 { BEND } else { 0. }
                })
                .fold(f32::INFINITY, f32::min)
        };
        // A line leaves its box straight and arrives the same way, never from inside.
        let shut: Vec<usize> = starts
            .iter()
            .chain(ends)
            .flat_map(|g| {
                let (dx, dy) = g.side.outward();
                [1, 2].map(|n| self.step(g.cell, -dx * n, -dy * n))
            })
            .flatten()
            .collect();
        const START: u32 = u32::MAX;
        // Arriving at an end is a state of its own, after all the grid's.
        let last = (wide * self.high * 2) as u32;
        let mut open = BinaryHeap::new();
        for s in starts {
            let state = s.cell * 2 + s.side.upright();
            if self.seen[state] == round && self.cost[state] <= s.bias {
                continue;
            }
            self.seen[state] = round;
            self.cost[state] = s.bias;
            self.from[state] = START;
            open.push(Step {
                total: s.bias + left(s.cell),
                cost: s.bias,
                state: state as u32,
            });
        }
        let mut arrival = vec![(f32::INFINITY, 0usize); ends.len()];
        while let Some(Step { cost, state, .. }) = open.pop() {
            if state >= last {
                let end = (state - last) as usize;
                let mut cells = vec![];
                let mut at = arrival[end].1;
                loop {
                    if cells.last() != Some(&(at / 2)) {
                        cells.push(at / 2);
                    }
                    if self.from[at] == START {
                        break;
                    }
                    at = self.from[at] as usize;
                }
                cells.reverse();
                let start = starts
                    .iter()
                    .position(|s| s.cell * 2 + s.side.upright() == at)?;
                return Some((start, end, cells));
            }
            let state = state as usize;
            if cost > self.cost[state] {
                continue;
            }
            let (cell, way) = (state / 2, state % 2);
            for (i, end) in ends.iter().enumerate().filter(|(_, e)| e.cell == cell) {
                let total = cost + end.bias + if end.side.upright() == way { 0. } else { BEND };
                if total < arrival[i].0 {
                    arrival[i] = (total, state);
                    open.push(Step {
                        total,
                        cost: total,
                        state: last + i as u32,
                    });
                }
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let Some(next) = self.step(cell, dx, dy) else {
                    continue;
                };
                let turn = usize::from(dy != 0);
                let edge = cell.min(next);
                let mut price = 1. + self.names[next] + self.edges[turn][next];
                if self.solid[next] != 0 || shut.contains(&next) {
                    price += WALL;
                }
                price += tolls[self.frame[next] as usize];
                price += rates.share * f32::from(self.taken[turn][edge]);
                let beside = if turn == 0 { (0, 1) } else { (1, 0) };
                for sign in [-1, 1] {
                    if let Some(near) = self.step(edge, beside.0 * sign, beside.1 * sign)
                        && self.taken[turn][near] > 0
                    {
                        price += rates.near;
                    }
                }
                if turn == way {
                    price += rates.cross * f32::from(self.passed[1 - way][cell]);
                } else {
                    price +=
                        BEND + rates.cross * f32::from(self.passed[0][cell] + self.passed[1][cell]);
                }
                let total = cost + price;
                let state = next * 2 + turn;
                if self.seen[state] == round && self.cost[state] <= total {
                    continue;
                }
                self.seen[state] = round;
                self.cost[state] = total;
                self.from[state] = (cell * 2 + way) as u32;
                open.push(Step {
                    total: total + left(next),
                    cost: total,
                    state: state as u32,
                });
            }
        }
        None
    }

    /// Books a line's lanes, or gives them back.
    fn book(&mut self, cells: &[usize], add: bool) {
        let count = |v: &mut u16| {
            *v = if add {
                v.saturating_add(1)
            } else {
                v.saturating_sub(1)
            }
        };
        for pair in cells.windows(2) {
            let way = usize::from(pair[0] % self.wide == pair[1] % self.wide);
            count(&mut self.taken[way][pair[0].min(pair[1])]);
            count(&mut self.passed[way][pair[0]]);
            count(&mut self.passed[way][pair[1]]);
        }
    }

    /// The corners of a line, from port to port.
    fn corners(&self, start: Gate, end: Gate, cells: &[usize]) -> Vec<Coord> {
        let mut points = vec![start.port];
        points.extend(cells.iter().map(|&c| self.point(c)));
        points.push(end.port);
        let mut kept: Vec<Coord> = Vec::with_capacity(points.len());
        for p in points {
            if kept.last().is_some_and(|l| l.x == p.x && l.y == p.y) {
                continue;
            }
            if let [.., a, b] = kept.as_slice()
                && ((a.x == b.x && b.x == p.x) || (a.y == b.y && b.y == p.y))
            {
                kept.pop();
            }
            kept.push(p);
        }
        if kept.len() == 1 {
            kept.push(end.port);
        }
        kept
    }
}

/// Along a side, the stretch ports may use: clear of the corners.
fn stretch(b: Rect, side: Side) -> (f32, f32) {
    let (a, z) = if side.upright() == 0 {
        (b.y1, b.y2)
    } else {
        (b.x1, b.x2)
    };
    let keep = ((z - a) * 0.14).min(24.);
    (a + keep, z - keep)
}

/// Lanes for the ports of one side, near where each would like to be. They are
/// two apart while there is room, and only share when a side is full.
fn spread(wanted: &[f32], (low, high): (f32, f32)) -> Vec<f32> {
    let first = (low / PITCH).ceil() as i32;
    let last = ((high / PITCH).floor() as i32).max(first);
    let (n, room) = (wanted.len() as i32, last - first + 1);
    if n > room {
        return (0..n)
            .map(|i| (first + i * room / n) as f32 * PITCH)
            .collect();
    }
    let gap = if (n - 1) * 2 < room { 2 } else { 1 };
    let ideal: Vec<i32> = wanted
        .iter()
        .map(|v| ((v / PITCH).round() as i32).clamp(first, last))
        .collect();
    let mut lanes = ideal.clone();
    for i in 1..lanes.len() {
        lanes[i] = lanes[i].max(lanes[i - 1] + gap);
    }
    // Pushing only one way leans; share the push between both ends.
    let lean = lanes.iter().zip(&ideal).map(|(a, b)| a - b).sum::<i32>() / n;
    let shift = lean
        .max(lanes[lanes.len() - 1] - last)
        .min(lanes[0] - first);
    lanes
        .into_iter()
        .map(|lane| (lane - shift) as f32 * PITCH)
        .collect()
}

/// The corners of every link, in order. Each starts and ends on a boundary.
pub(super) fn connect(items: &[Item], links: &[(usize, usize)]) -> Vec<Vec<Coord>> {
    if links.is_empty() {
        return vec![];
    }
    let mut grid = Grid::new(items);
    let middle = |i: usize| {
        let b = items[i].bounds;
        ((b.x1 + b.x2) / 2., (b.y1 + b.y2) / 2.)
    };
    // What each frame costs a link: nothing around its ends, more for the rest.
    let tolls: Vec<Vec<f32>> = links
        .iter()
        .map(|&(a, b)| {
            let home = |f: usize| items[a].inside.contains(&f) || items[b].inside.contains(&f);
            let own = |f: usize| {
                if home(f) {
                    0.
                } else {
                    items[f].toll.unwrap_or(0.)
                }
            };
            let astray = if items[a].home.is_some() && items[a].home == items[b].home {
                1.5
            } else {
                0.
            };
            // The first is for the open ground outside every frame.
            std::iter::once(astray)
                .chain((0..items.len()).map(|f| {
                    if items[f].toll.is_none() {
                        return 0.;
                    }
                    own(f) + items[f].inside.iter().map(|&up| own(up)).sum::<f32>()
                }))
                .collect()
        })
        .collect();
    // Short links have the fewest ways to go, so they choose first.
    let mut order: Vec<usize> = (0..links.len()).collect();
    let span = |i: usize| {
        let (a, b) = (middle(links[i].0), middle(links[i].1));
        (a.0 - b.0).abs() + (a.1 - b.1).abs()
    };
    order.sort_by(|&a, &b| span(a).total_cmp(&span(b)).then_with(|| a.cmp(&b)));

    // First look: which sides, with every side open.
    let glance = Rates {
        share: 2.,
        near: 0.,
        cross: 2.,
    };
    let mut load = vec![[0usize; 4]; items.len()];
    let mut sides = vec![(Side::Right, Side::Left); links.len()];
    for &i in &order {
        let (a, b) = links[i];
        let gates = |from: usize, to: usize| {
            Side::ALL.map(|side| {
                let (low, high) = stretch(items[from].bounds, side);
                let (x, y) = middle(to);
                let along = if items[from].icon {
                    (low + high) / 2.
                } else if side.upright() == 0 {
                    y.clamp(low, high)
                } else {
                    x.clamp(low, high)
                };
                let along = (along / PITCH).round() * PITCH;
                let fits = (((high - low) / PITCH / 2.) as usize).max(1);
                let full = load[from][side as usize] / fits;
                // Under a name is a poor place for the end of a line.
                let taste = match side {
                    Side::Bottom if items[from].icon => 7.,
                    Side::Top if items[from].icon => 2.,
                    _ => 0.,
                };
                grid.gate(items, from, side, along, taste + full as f32 * 9.)
            })
        };
        let (starts, ends) = (gates(a, b), gates(b, a));
        if let Some((s, e, cells)) = grid.find(&starts, &ends, &tolls[i], glance) {
            grid.book(&cells, true);
            sides[i] = (starts[s].side, ends[e].side);
        }
        load[a][sides[i].0 as usize] += 1;
        load[b][sides[i].1 as usize] += 1;
    }
    for list in grid.taken.iter_mut().chain(&mut grid.passed) {
        list.fill(0);
    }

    // Then a port for each end, in the order of where the lines come from.
    let mut ports: BTreeMap<(usize, Side), Vec<Port>> = BTreeMap::new();
    for (i, &(a, b)) in links.iter().enumerate() {
        for (node, side, other, last) in [(a, sides[i].0, b, false), (b, sides[i].1, a, true)] {
            let (x, y) = middle(other);
            let far = if side.upright() == 0 { y } else { x };
            ports.entry((node, side)).or_default().push((far, i, last));
        }
    }
    let mut gates: Vec<[Option<Gate>; 2]> = vec![[None; 2]; links.len()];
    // Who else is on the same side, in order, to slide a port without passing them.
    let mut queue: Vec<[Place; 2]> = vec![Default::default(); links.len()];
    for ((node, side), mut ends) in ports {
        ends.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| (a.1, a.2).cmp(&(b.1, b.2)))
        });
        let (low, high) = stretch(items[node].bounds, side);
        let wanted: Vec<f32> = ends
            .iter()
            .map(|e| {
                if items[node].icon {
                    (low + high) / 2.
                } else {
                    e.0.clamp(low, high)
                }
            })
            .collect();
        let row: Vec<_> = ends.iter().map(|e| (e.1, e.2)).collect();
        let lanes = spread(&wanted, (low, high));
        for (at, (&(i, last), along)) in row.iter().zip(lanes).enumerate() {
            gates[i][usize::from(last)] = Some(grid.gate(items, node, side, along, 0.));
            queue[i][usize::from(last)] = (row.clone(), at);
        }
    }

    let rates = Rates {
        share: SHARE,
        near: NEAR,
        cross: CROSS,
    };
    let mut ways: Vec<Vec<usize>> = vec![vec![]; links.len()];
    // The first lines were laid before the others were there; look again.
    for round in 0..3 {
        for &i in &order {
            let [Some(start), Some(end)] = gates[i] else {
                continue;
            };
            grid.book(&ways[i], false);
            let (starts, ends) = if round == 0 {
                (vec![start], vec![end])
            } else {
                let slide = |last: bool, node: usize, gate: Gate| {
                    let (row, at) = &queue[i][usize::from(last)];
                    let along = |at: Option<usize>| {
                        let &(link, last) = row.get(at?)?;
                        let port = gates[link][usize::from(last)]?.port;
                        Some(if gate.side.upright() == 0 {
                            port.y
                        } else {
                            port.x
                        })
                    };
                    let here = along(Some(*at)).unwrap_or_default();
                    let (low, high) = stretch(items[node].bounds, gate.side);
                    let low = along(at.checked_sub(1)).map_or(low, |v| v + PITCH * 2.);
                    let high = along(Some(at + 1)).map_or(high, |v| v - PITCH * 2.);
                    // The middle of an icon looks best, so it takes more to leave it.
                    let dear = if items[node].icon { 2.5 } else { 0.8 };
                    (-6i32..=6)
                        .filter_map(|n| {
                            let to = here + n as f32 * PITCH;
                            (n == 0 || (to >= low && to <= high)).then(|| {
                                let bias = n.unsigned_abs() as f32 * dear;
                                grid.gate(items, node, gate.side, to, bias)
                            })
                        })
                        .collect()
                };
                (
                    slide(false, links[i].0, start),
                    slide(true, links[i].1, end),
                )
            };
            if let Some((s, e, cells)) = grid.find(&starts, &ends, &tolls[i], rates) {
                ways[i] = cells;
                gates[i] = [Some(starts[s]), Some(ends[e])];
            }
            grid.book(&ways[i], true);
        }
    }
    gates
        .iter()
        .zip(&ways)
        .map(|(gate, cells)| match gate {
            [Some(start), Some(end)] => grid.corners(*start, *end, cells),
            _ => vec![],
        })
        .collect()
}

#[cfg(test)]
pub(in crate::shell::maps) mod tests {
    use super::*;

    /// How many lines go through a box, and how many steps two lines share.
    pub(in crate::shell::maps) fn faults(scene: &Scene) -> (usize, usize) {
        let g = &scene.graph;
        let boxes: Vec<Tile> = g
            .nodes
            .iter()
            .enumerate()
            .filter(|(i, n)| {
                !scene.children.contains_key(i) && !matches!(n.kind.as_str(), "vnet" | "subnet")
            })
            .filter_map(|(i, n)| {
                let t = scene.layout.nodes[i]?;
                Some(if matches!(n.kind.as_str(), "resource" | "external") {
                    // The icon; its name is narrower than the tile.
                    Tile {
                        x: t.x + t.w / 2. - 33.,
                        y: t.y + 3.,
                        w: 66.,
                        h: 66.,
                        entry: false,
                    }
                } else {
                    t
                })
            })
            .collect();
        let mut through = 0;
        let mut used = std::collections::BTreeMap::<_, usize>::new();
        for line in &scene.layout.lines {
            let hit = line.windows(2).any(|s| {
                let (x1, x2) = (s[0].x.min(s[1].x), s[0].x.max(s[1].x));
                let (y1, y2) = (s[0].y.min(s[1].y), s[0].y.max(s[1].y));
                boxes.iter().any(|b| {
                    x2 > b.x + 1. && x1 < b.x + b.w - 1. && y2 > b.y + 1. && y1 < b.y + b.h - 1.
                })
            });
            through += usize::from(hit);
            for s in line.windows(2) {
                let flat = s[0].y == s[1].y;
                let (a, b, lane) = if flat {
                    (s[0].x, s[1].x, s[0].y)
                } else {
                    (s[0].y, s[1].y, s[0].x)
                };
                let (low, high) = ((a.min(b) / PITCH).ceil(), (a.max(b) / PITCH).floor());
                for at in low as i32..high as i32 {
                    *used.entry((flat, (lane * 10.) as i32, at)).or_default() += 1;
                }
            }
        }
        (through, used.values().filter(|n| **n > 1).count())
    }

    fn card(x: f32, y: f32) -> Item {
        let t = Tile {
            x,
            y,
            w: 160.,
            h: 80.,
            entry: true,
        };
        Item {
            bounds: Rect {
                x1: t.x,
                y1: t.y,
                x2: t.x + t.w,
                y2: t.y + t.h,
                bottom_exit: None,
            },
            solid: vec![t],
            toll: None,
            names: vec![],
            inside: vec![],
            home: None,
            icon: false,
        }
    }

    #[::core::prelude::v1::test]
    fn unit_line_goes_round_a_card_in_its_way() {
        let items = [card(0., 0.), card(240., 0.), card(480., 0.)];
        let lines = connect(&items, &[(0, 2), (0, 1)]);
        assert_eq!(lines[1].len(), 2, "a neighbour is a straight line away");
        assert!(
            lines[0]
                .windows(2)
                .all(|s| s[0].y.max(s[1].y) < 0. || s[0].y.min(s[1].y) > 80. || s[0].x == s[1].x)
        );
        assert!(
            lines[0]
                .windows(2)
                .all(|s| s[0].x == s[1].x || s[0].y == s[1].y)
        );
    }

    #[::core::prelude::v1::test]
    fn unit_ports_keep_apart_until_a_side_is_full() {
        assert_eq!(spread(&[40., 40., 40.], (8., 72.)), [24., 40., 56.]);
        let full = spread(&[40.; 9], (8., 72.));
        assert!(full.windows(2).all(|p| p[1] - p[0] == PITCH));
        let over = spread(&[40.; 40], (8., 72.));
        assert!(over.iter().all(|v| (8. ..=72.).contains(v)));
    }

    #[::core::prelude::v1::test]
    fn unit_lines_keep_clear_of_boxes_and_each_other_in_the_sample() {
        let labels = Labels::builtin().unwrap();
        let estate = Estate::load(Source::default(), &labels).unwrap();
        let request = TopologyRequest {
            mode: TopologyMode::Estate {
                expanded_subscriptions: estate.subscriptions.iter().map(|s| s.id.clone()).collect(),
            },
            scope: Default::default(),
            snapshot_id: None,
        };
        let open = (0..estate.groups.len()).collect();
        let draw = || layout_open(&estate, request.clone(), &labels, 1100., 700., &open).unwrap();
        let scene = draw();
        assert_eq!(faults(&scene), (0, 0));
        let again = draw();
        for (a, b) in scene.layout.lines.iter().zip(&again.layout.lines) {
            assert!(a.iter().zip(b).all(|(a, b)| a.x == b.x && a.y == b.y));
        }
    }
}
