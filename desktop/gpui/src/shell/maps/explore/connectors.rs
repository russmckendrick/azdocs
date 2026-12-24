use super::*;

pub(super) struct Connector {
    pub points: Vec<Point<Pixels>>,
    pub color: Hsla,
    pub hot: bool,
}

impl Connector {
    // Keep the shared router's ports and hit targets. Round only the turns,
    // bounded by both adjacent runs so short approaches never double back.
    pub fn paint(&self, origin: Point<Pixels>, win: &mut Window) {
        if self.points.len() < 2 {
            return;
        }
        let path: Vec<Point<Pixels>> = self.points.iter().map(|&p| p + origin).collect();
        let start = path[0];
        let end = *path.last().expect("path has >= 2 points");
        let Some(&tail) = path[..path.len() - 1].iter().rev().find(|&&p| p != end) else {
            return;
        };
        let mut stroke = PathBuilder::stroke(px(if self.hot { 2.5 } else { 1.5 }));
        stroke.move_to(start);
        for corner in path.windows(3) {
            let p = corner[1];
            let a = corner[0] - p;
            let b = corner[2] - p;
            let before = a.x.abs() + a.y.abs();
            let after = b.x.abs() + b.y.abs();
            let radius = px(8.).min(before * 0.5).min(after * 0.5);
            if radius > px(0.) {
                stroke.line_to(p + a * (radius / before));
                stroke.curve_to(p + b * (radius / after), p);
            }
        }
        stroke.line_to(end);
        if let Ok(path) = stroke.build() {
            win.paint_path(path, self.color);
        }

        let last = end - tail;
        let length = last.x.abs() + last.y.abs();
        let arrow = px(if self.hot { 9. } else { 7. }).min(length);
        let axis = last * (arrow / length);
        let wing = point(-axis.y, axis.x) * 0.55;
        let mut tip = PathBuilder::fill();
        tip.add_polygon(&[end, end - axis + wing, end - axis - wing], true);
        if let Ok(path) = tip.build() {
            win.paint_path(path, self.color);
        }
        let r = px(if self.hot { 3.5 } else { 2.5 });
        win.paint_quad(
            gpui_kit::fill(
                Bounds::new(start - point(r, r), size(r * 2., r * 2.)),
                self.color,
            )
            .corner_radii(r),
        );
    }
}
