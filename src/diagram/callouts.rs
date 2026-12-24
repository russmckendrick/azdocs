//! Labels beside points without covering another label or point. Shared by the
//! draw.io Regions sheet and the reports' map.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn around(x: f64, y: f64, radius: f64) -> Self {
        Self {
            x: x - radius,
            y: y - radius,
            width: radius * 2.0,
            height: radius * 2.0,
        }
    }

    pub fn overlaps(&self, other: &Rect) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }

    pub fn inside(&self, width: f64, height: f64) -> bool {
        self.x >= 0.0
            && self.y >= 0.0
            && self.x + self.width <= width
            && self.y + self.height <= height
    }
}

/// A point to label: where it is, the space to keep clear around it, and the
/// size its label needs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Callout {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub width: f64,
    pub height: f64,
}

/// A label's box and whether it sits away from its point, needing a leader.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    pub rect: Rect,
    pub leader: bool,
}

/// Place every label right, left, above or below its point; then further out
/// with a leader line, diagonals included. Closed-form candidates in a fixed
/// order keep the output deterministic; a label with nowhere free takes its
/// first in-bounds spot rather than being dropped.
pub(crate) fn place(callouts: &[Callout], gap: f64, bounds: (f64, f64)) -> Vec<Placed> {
    let points: Vec<Rect> = callouts
        .iter()
        .map(|c| Rect::around(c.x, c.y, c.radius))
        .collect();
    let mut taken: Vec<Rect> = Vec::new();
    let mut placed = Vec::new();
    for label in callouts {
        let (w, h) = (label.width, label.height);
        let rect = |x: f64, y: f64| Rect {
            x,
            y,
            width: w,
            height: h,
        };
        let mut candidates = Vec::new();
        for (ring, leader) in [(0.0, false), (26.0, true), (60.0, true)] {
            let near = label.radius + gap + ring;
            candidates.extend(
                [
                    rect(label.x + near, label.y - h / 2.0),
                    rect(label.x - near - w, label.y - h / 2.0),
                    rect(label.x - w / 2.0, label.y - near - h),
                    rect(label.x - w / 2.0, label.y + near),
                ]
                .map(|r| (r, leader)),
            );
            if leader {
                let d = near * std::f64::consts::FRAC_1_SQRT_2;
                candidates.extend(
                    [
                        rect(label.x + d, label.y - d - h),
                        rect(label.x + d, label.y + d),
                        rect(label.x - d - w, label.y - d - h),
                        rect(label.x - d - w, label.y + d),
                    ]
                    .map(|r| (r, true)),
                );
            }
        }
        let fits = |r: &Rect| r.inside(bounds.0, bounds.1);
        let free = |r: &Rect| {
            fits(r)
                && !taken.iter().any(|other| other.overlaps(r))
                && !points.iter().any(|point| point.overlaps(r))
        };
        let (rect, leader) = candidates
            .iter()
            .find(|(r, _)| free(r))
            .or_else(|| candidates.iter().find(|(r, _)| fits(r)))
            .copied()
            .unwrap_or((candidates[0].0, false));
        taken.push(rect);
        placed.push(Placed { rect, leader });
    }
    placed
}
