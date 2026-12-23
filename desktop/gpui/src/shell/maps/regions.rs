use super::*;
use crate::theme::Palette;
use azdocs::labels::fill as label;
#[derive(Clone, Copy)]
struct Projection {
    globe: bool,
    lon: f32,
    lat: f32,
    scale: f32,
    centre: Point<Pixels>,
}
impl Projection {
    fn at(self, x: f32, y: f32) -> Option<Point<Pixels>> {
        let (x, y) = if self.globe {
            let a = (x - self.lon).to_radians();
            let b = y.to_radians();
            let c = self.lat.to_radians();
            if b.sin() * c.sin() + b.cos() * c.cos() * a.cos() < 0. {
                return None;
            }
            (
                b.cos() * a.sin() * 100.,
                (c.sin() * b.cos() * a.cos() - c.cos() * b.sin()) * 100.,
            )
        } else {
            let (x, y) = azdocs::report::project_location(x.into(), y.into());
            (x as f32 - 200., y as f32 - 82.)
        };
        Some(self.centre + point(px(x * self.scale), px(y * self.scale)))
    }
}

pub(super) fn home(r: Option<&Region>) -> (f32, f32) {
    r.map_or((8., 24.), |r| {
        (r.longitude as f32 + 9., r.latitude as f32 * 0.68)
    })
}
pub(super) struct Flight {
    start: Instant,
    from: (f32, f32),
    to: (f32, f32),
    zoom: (f32, f32),
    offset: (Point<Pixels>, Point<Pixels>),
}

// Interpolating directions on the unit sphere also handles the date line.
fn travel(a: (f32, f32), b: (f32, f32), t: f32) -> (f32, f32) {
    let xyz = |(x, y): (f32, f32)| {
        let (x, y) = (x.to_radians(), y.to_radians());
        [x.cos() * y.cos(), x.sin() * y.cos(), y.sin()]
    };
    let u = xyz(a);
    let v = xyz(b);
    let theta = u
        .iter()
        .zip(v)
        .map(|(l, r)| l * r)
        .sum::<f32>()
        .clamp(-1., 1.)
        .acos();
    if theta.sin().abs() < 1e-4 {
        return (
            a.0 + ((b.0 - a.0 + 180.).rem_euclid(360.) - 180.) * t,
            a.1 + (b.1 - a.1) * t,
        );
    }
    let [x, y, z] =
        std::array::from_fn(|i| u[i] * ((1. - t) * theta).sin() + v[i] * (t * theta).sin());
    (y.atan2(x).to_degrees(), z.atan2(x.hypot(y)).to_degrees())
}

impl Maps {
    pub(super) fn radius(&self) -> f32 {
        (self.view.0.min(self.view.1) * 0.5 - 22.).max(20.) * self.zoom
    }
    fn selected_region(&self) -> Option<(&'static Region, usize)> {
        self.regions
            .iter()
            .copied()
            .find(|(r, _)| self.region.as_deref() == Some(&r.name))
    }
    fn choose_region(&mut self, r: &Region, cx: &mut Context<Self>) {
        self.region = Some(r.name.clone());
        self.recenter(false, cx);
    }
    pub(super) fn recenter(&mut self, reset: bool, cx: &mut Context<Self>) {
        let r = self.selected_region().map(|(r, _)| r);
        let zoom = if reset { 1. } else { self.zoom };
        let mut target = home(r);
        let mut offset = Point::default();
        if let Some(r) = r
            && zoom > 1.
        {
            target = (r.longitude as f32, r.latitude as f32);
            let (x, y) = azdocs::report::project_location(r.longitude, r.latitude);
            let k = (self.view.0 / 420.).min(self.view.1 / 184.) * zoom;
            offset = point(px((200. - x as f32) * k), px((82. - y as f32) * k));
        }
        self.flight = Some(Flight {
            start: Instant::now(),
            from: (self.lon, self.lat),
            to: target,
            zoom: (self.zoom, zoom),
            offset: (self.offset, offset),
        });
        cx.notify();
    }
    pub(super) fn zoom_map(&mut self, m: f32, cx: &mut Context<Self>) {
        let prev = self.flight.as_ref().map_or(self.zoom, |f| f.zoom.1);
        let now = Instant::now();
        if let Some(f) = &self.flight
            && f.from == f.to
        {
            let t = (now.duration_since(f.start).as_secs_f32() / 0.18).min(1.);
            let k = 1. - (1. - t).powi(3);
            self.zoom = f.zoom.0 + (f.zoom.1 - f.zoom.0) * k;
            self.offset = f.offset.0 + (f.offset.1 - f.offset.0) * k;
        }
        let z = (prev * m).clamp(1., if self.globe { 5. } else { 12. });
        if z == prev {
            return;
        }
        let offset = if z == 1. {
            Point::default()
        } else {
            self.offset * (z / self.zoom)
        };
        let at = (self.lon, self.lat);
        self.flight = Some(Flight {
            start: Instant::now(),
            from: at,
            to: at,
            zoom: (self.zoom, z),
            offset: (self.offset, offset),
        });
        cx.notify();
    }
    pub(super) fn advance(&mut self, win: &Window, cx: &App) {
        let Some(f) = &self.flight else { return };
        let duration = if f.from == f.to { 0.18 } else { 0.54 };
        let t = if cx.reduce_motion() || cfg!(test) {
            1.
        } else {
            (f.start.elapsed().as_secs_f32() / duration).min(1.)
        };
        // Wheel events can arrive faster than paint. Restarting an ease-in
        // at t=0 for every tick holds the globe still until the gesture ends.
        let k = if f.from == f.to {
            1. - (1. - t).powi(3)
        } else {
            t * t * (3. - 2. * t)
        };
        (self.lon, self.lat) = travel(f.from, f.to, k);
        self.zoom = f.zoom.0 + (f.zoom.1 - f.zoom.0) * k;
        self.offset = f.offset.0 + (f.offset.1 - f.offset.0) * k;
        if t >= 1. {
            self.flight = None
        } else {
            win.request_animation_frame()
        }
    }
}

pub(super) fn atmosphere(p: Palette, rim: bool) -> Arc<Image> {
    let hex = |c: Hsla| format!("#{:06x}", u32::from(c.to_rgb()) >> 8);
    let sea = hex(p.sea);
    let ink = hex(p.kinds[1]);
    let edge = hex(p.coast);
    let light = hex(p.sea.blend(p.land.opacity(0.4)));
    let gradient = if rim {
        format!(
            r#"<radialGradient id="a"><stop offset=".68" stop-color="{sea}" stop-opacity="0"/><stop offset=".95" stop-color="{sea}" stop-opacity=".4"/><stop offset="1" stop-color="{ink}" stop-opacity=".4"/></radialGradient>"#
        )
    } else {
        format!(
            r#"<radialGradient id="a" cx="42%" cy="32%" r="71%"><stop stop-color="{light}"/><stop offset=".77" stop-color="{sea}"/><stop offset="1" stop-color="{edge}"/></radialGradient>"#
        )
    };
    artwork(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="1280" viewBox="0 0 640 640"><defs>{gradient}</defs><circle cx="320" cy="320" r="319.5" stroke="{edge}" fill="url(#a)"/></svg>"#).into_bytes())
}
impl Projection {
    fn polygon(&self, ring: &[f32]) -> Vec<Point<Pixels>> {
        let pts = ring.as_chunks::<2>().0;
        let Some((start, first)) = pts
            .iter()
            .enumerate()
            .find_map(|(i, pt)| self.at(pt[0], pt[1]).map(|p| (i, p)))
        else {
            return vec![];
        };
        let mut points = vec![first];
        let mut prev = first;
        let mut clipped = false;
        for pt in pts[start + 1..].iter().chain(&pts[..=start]) {
            let Some(at) = self.at(pt[0], pt[1]) else {
                clipped = true;
                continue;
            };
            // A hidden coast rejoins along the horizon, never across the ocean.
            if clipped {
                let angle = |v: Point<Pixels>| {
                    f32::from(v.y - self.centre.y).atan2(f32::from(v.x - self.centre.x))
                };
                let a = angle(prev);
                let delta = angle(at) - a;
                let arc = delta.sin().atan2(delta.cos());
                let steps = (arc.abs() * 65.).ceil().max(1.) as usize;
                for j in 0..=steps {
                    let t = a + arc * j as f32 / steps as f32;
                    points.push(
                        self.centre
                            + point(
                                px(100. * self.scale * t.cos()),
                                px(100. * self.scale * t.sin()),
                            ),
                    );
                }
                clipped = false;
            }
            points.push(at);
            prev = at;
        }
        points
    }
    fn draw(self, b: Bounds<Pixels>, land: &[Vec<f32>], p: Palette, win: &mut Window) {
        let mut terrain = PathBuilder::fill();
        let mut coast = PathBuilder::stroke(px(0.8));
        for ring in land {
            let mut pts = self.polygon(ring);
            if pts.len() < 3 {
                continue;
            }
            for v in &mut pts {
                *v += b.origin
            }
            terrain.add_polygon(&pts, true);
            coast.add_polygon(&pts, true);
        }
        if let Ok(path) = terrain.build() {
            win.paint_path(
                path.clone(),
                linear_gradient(
                    145.,
                    linear_color_stop(p.land.blend(p.kinds[1].opacity(0.32)), 0.),
                    linear_color_stop(p.south, 1.),
                ),
            );
            // The native fill shader clips the texture to the coast. Its cost in
            // scene primitives stays constant even when land fills the viewport.
            win.paint_path(path, pattern_slash(p.kinds[1].opacity(0.31), 1.4, 6.6));
        }
        if let Ok(path) = coast.build() {
            win.paint_path(path, p.coast.blend(p.kinds[1].opacity(0.65)));
        }
        let mut grid = PathBuilder::stroke(px(0.65));
        for i in (-180i32..180).step_by(15) {
            for meridian in [true, false] {
                if !meridian && i.abs() >= 90 {
                    continue;
                }
                let mut drawing = false;
                for j in (-180i32..=180).step_by(2) {
                    if meridian && j.abs() > 90 {
                        continue;
                    }
                    let (lon, lat) = if meridian { (i, j) } else { (j, i) };
                    if let Some(at) = self.at(lon as f32, lat as f32) {
                        if drawing {
                            grid.line_to(b.origin + at)
                        } else {
                            grid.move_to(b.origin + at)
                        }
                        drawing = true;
                    } else {
                        drawing = false
                    }
                }
            }
        }
        if let Ok(path) = grid.build() {
            win.paint_path(path, p.coast.opacity(0.38))
        }
    }
}

impl Maps {
    pub(super) fn world(&self, interactive: bool, cx: &Context<Self>) -> Stateful<Div> {
        let p = palette(cx);
        let (width, height) = self.view;
        let globe = interactive && self.globe;
        let radius = self.radius();
        let scale = if globe {
            radius / 100.
        } else {
            (width / 420.).min(height / 184.) * if interactive { self.zoom } else { 1. }
        };
        let proj = Projection {
            globe,
            scale,
            lon: self.lon,
            lat: self.lat,
            centre: point(px(width / 2.), px(height / 2.))
                + if globe || !interactive {
                    Point::default()
                } else {
                    self.offset
                },
        };
        let layer = |rim| {
            img(self.sky[usize::from(rim)].clone())
                .absolute()
                .left(px(width / 2. - radius))
                .top(px(height / 2. - radius))
                .size(px(radius * 2.))
        };
        let land = self.land.clone();
        let mut stage = self
            .viewport(cx)
            .bg(if globe { p.canvas } else { p.sea })
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, win, _| {
                        // Batch the faint registration dots in one draw order.
                        let mut dots = PathBuilder::fill();
                        let dx = point(px(1.5), px(0.));
                        let dy = point(px(0.), px(1.5));
                        for y in (0..f32::from(b.size.height) as usize).step_by(22) {
                            for x in (0..f32::from(b.size.width) as usize).step_by(22) {
                                let pos = b.origin + point(px(x as f32), px(y as f32));
                                dots.move_to(pos);
                                dots.line_to(pos + dx);
                                dots.line_to(pos + dx + dy);
                                dots.line_to(pos + dy);
                                dots.close();
                            }
                        }
                        if let Ok(dots) = dots.build() {
                            win.paint_path(dots, p.coast.opacity(0.38));
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .when(globe, |v| v.child(layer(false)))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, win, _| proj.draw(b, &land, p, win),
                )
                .absolute()
                .size_full(),
            )
            .when(globe, |v| v.child(layer(true)));
        let mut pins = vec![];
        for &(r, n) in self.regions.iter().rev() {
            if n == 0
                && (!interactive || (!self.all_regions && self.region.as_deref() != Some(&r.name)))
            {
                continue;
            }
            let Some(pt) = proj.at(r.longitude as f32, r.latitude as f32) else {
                continue;
            };
            let active = self.region.as_deref() == Some(&r.name);
            let hot = active || self.hovered == Some(&r.name);
            let size = if hot {
                11.
            } else if n > 0 {
                9.
            } else {
                6.
            };
            let color = if n > 0 { p.governance } else { p.secondary };
            pins.push((r, n, pt, active, hot));
            if hot {
                stage = stage.child(
                    div()
                        .absolute()
                        .left(pt.x - px(10.))
                        .top(pt.y - px(10.))
                        .size(px(20.))
                        .rounded_full()
                        .bg(color.opacity(0.3)),
                );
            }
            let hit = 16.;
            let tip = if n > 0 {
                format!("{} · {} ({})", r.display_name, n, r.physical_location)
            } else {
                format!("{} · {}", r.display_name, r.physical_location)
            };
            stage = stage.child(
                div()
                    .id(SharedString::from(format!("pin-{}", r.name)))
                    .absolute()
                    .left(pt.x - px(hit / 2.))
                    .top(pt.y - px(hit / 2.))
                    .size(px(hit))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .aria_label(r.display_name.clone())
                    .tooltip(move |win, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(win, cx)
                    })
                    .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                        s.hovered = h.then_some(&r.name);
                        cx.notify()
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| s.choose_region(r, cx)))
                    .child(
                        div()
                            .size(px(size))
                            .rounded_full()
                            .border_1()
                            .border_color(if n > 0 { p.navy } else { p.secondary })
                            .bg(if n > 0 { color } else { p.canvas }),
                    ),
            );
        }
        pins.sort_by_key(|(_, n, _, a, h)| std::cmp::Reverse((*a, *h, *n)));
        let mut occupied = pins
            .iter()
            .filter(|(_, n, _, _, hot)| *n > 0 || *hot)
            .map(|(_, _, pt, _, _)| {
                Bounds::new(*pt - point(px(7.), px(7.)), size(px(14.), px(14.)))
            })
            .collect::<Vec<_>>();
        let cap = ((width * height / 76000.) as usize).max(3);
        let mut shown = 0;
        for (r, n, pt, active, hot) in pins {
            if !hot && (n == 0 || shown >= cap) {
                continue;
            }
            let w = (r.display_name.chars().count() as f32 * 7.8 + if n > 0 { 62. } else { 28. })
                .min(width - 16.);
            let gap = if width > 550. { 53. } else { 25. };
            let x = f32::from(pt.x);
            let y = f32::from(pt.y);
            if !(0.0..=width).contains(&x) || !(0.0..=height).contains(&y) {
                continue;
            }
            let mut sides = [x + gap, x - w - gap];
            if !active && x < width * 0.55 || x > width * 0.72 {
                sides.reverse()
            }
            let Some(rect) = [-42., 42., 0., -84., 84., -126., 126.]
                .into_iter()
                .flat_map(|dy| {
                    sides.map(|xx| {
                        Bounds::new(point(px(xx), px(y + dy - 16.)), size(px(w), px(32.)))
                    })
                })
                .find(|a| {
                    a.left() > px(4.)
                        && a.right() < px(width - 4.)
                        && a.top() > px(6.)
                        && a.bottom() < px(height - 6.)
                        && !occupied.iter().any(|b| a.intersects(b))
                })
            else {
                continue;
            };
            occupied.push(rect);
            shown += 1;
            let to = point(
                if pt.x < rect.left() {
                    rect.left()
                } else {
                    rect.right()
                },
                rect.top() + px(16.),
            );
            let color = if active { p.governance } else { p.secondary };
            stage = stage
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, win, _| {
                            let mut line = PathBuilder::stroke(px(1.));
                            line.move_to(b.origin + pt);
                            line.line_to(b.origin + to);
                            if let Ok(path) = line.build() {
                                win.paint_path(path, color);
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .child(
                    h_flex()
                        .absolute()
                        .id(SharedString::from(format!("callout-{}", r.name)))
                        .left(rect.left())
                        .top(rect.top())
                        .w(rect.size.width)
                        .h_8()
                        .gap_1()
                        .px_2()
                        .rounded_lg()
                        .bg(p.panel)
                        .border_1()
                        .border_color(if active { color } else { p.border })
                        .cursor_pointer()
                        .hover(|v| v.bg(p.hover))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().truncate().flex_1().child(r.display_name.clone()))
                        .when(n > 0, |v| {
                            v.child(
                                count(n, cx)
                                    .when(active, |b| b.bg(p.governance).text_color(p.panel)),
                            )
                        })
                        .on_click(cx.listener(move |s, _, _, cx| s.choose_region(r, cx))),
                );
        }
        stage
    }
}

fn share(n: usize, total: usize) -> String {
    format!("{:.1}", 100. * n as f32 / total.max(1) as f32)
}
impl Maps {
    fn open_location(&self, location: String, win: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        win.defer(cx, move |win, cx| {
            let _ = owner.update(cx, |s, cx| {
                if let Some(ws) = &s.workspace {
                    ws.explorer
                        .update(cx, |e, cx| e.location(location, win, cx))
                }
                s.show(Route::Estate, win, cx)
            });
        });
    }
    fn region_directory(&self, total: usize, cx: &Context<Self>) -> Div {
        let t = &words(cx).desktop.regions;
        let p = palette(cx);
        let q = self.search.read(cx).value().trim().to_lowercase();
        let active_total = self.regions.iter().filter(|(_, n)| *n > 0).count();
        let unused_total = self.regions.len().saturating_sub(active_total);
        let show_unused = self.all_regions || !q.is_empty();
        let mut entries = v_flex().gap_1().p_3();
        let mut any = false;

        let filter_regions = |used: bool| {
            self.regions
                .iter()
                .copied()
                .filter(|(r, n)| {
                    (*n > 0) == used
                        && (q.is_empty()
                            || [&r.display_name, &r.name, &r.geography, &r.physical_location]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&q)))
                })
                .collect::<Vec<_>>()
        };

        let render_row = |r: &'static Region, n: usize, used: bool| {
            let selected = self.region.as_deref() == Some(&r.name);
            let value = label(&t.share, &[("percent", &share(n, total))]);
            let color = if used { p.governance } else { p.secondary };
            let mut row =
                h_flex()
                    .id(SharedString::from(format!("region-{}", r.name)))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(r.display_name.clone())
                    .aria_selected(selected)
                    .rounded_lg()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .cursor_pointer()
                    .bg(if selected {
                        p.selected
                    } else if self.hovered == Some(&r.name) {
                        p.hover
                    } else {
                        p.panel
                    })
                    .child(dot(color).when(!used, |v| {
                        v.bg(p.panel).border_1().border_color(p.secondary)
                    }))
                    .child(
                        v_flex()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .when(selected, |v| v.text_color(p.accent))
                                            .child(r.display_name.clone()),
                                    )
                                    .when(used, |v| {
                                        v.child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(color)
                                                .child(n.to_string()),
                                        )
                                    })
                                    .when(!used && !r.open, |v| {
                                        v.child(chip(t.status_announced.clone(), p.secondary))
                                    })
                                    .when(!used && r.open && r.availability_zones, |v| {
                                        v.child(div().text_xs().text_color(p.secondary).child("AZ"))
                                    }),
                            )
                            .child(
                                h_flex()
                                    .text_xs()
                                    .gap_1()
                                    .text_color(p.secondary)
                                    .child(div().flex_1().truncate().child(format!(
                                        "{} · {}",
                                        r.physical_location, r.geography
                                    )))
                                    .when(used, |v| v.child(value)),
                            )
                            .when(used, |v| {
                                v.child(bar(
                                    SharedString::from(format!("share-{}", r.name)),
                                    n as f32 / total.max(1) as f32,
                                    color,
                                    cx,
                                ))
                            }),
                    )
                    .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                        s.hovered = h.then_some(&r.name);
                        cx.notify()
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| s.choose_region(r, cx)));
            if used {
                row = row.child(
                    Button::new(SharedString::from(format!("go-{}", r.name)))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::ArrowUpRight))
                        .tooltip(label(&t.open_region, &[("name", &r.display_name)]))
                        .on_click(cx.listener(move |s, _, win, cx| {
                            cx.stop_propagation();
                            s.open_location(
                                azdocs::model::azure_values::display_location(&r.name).into_owned(),
                                win,
                                cx,
                            );
                        })),
                );
            }
            row
        };

        // 1. Active regions in use
        let active_rows = filter_regions(true);
        if !active_rows.is_empty() {
            any = true;
            entries = entries
                .child(
                    h_flex()
                        .px_2()
                        .py_1()
                        .justify_between()
                        .items_center()
                        .child(caption(&t.active, cx))
                        .child(count(active_rows.len(), cx)),
                )
                .children(active_rows.into_iter().map(|(r, n)| render_row(r, n, true)));
        }

        // 2. Unmapped locations (global, etc.) — right under active regions so never buried
        let unplaced = self
            .unplaced
            .iter()
            .filter(|(name, _)| q.is_empty() || name.to_lowercase().contains(&q))
            .map(|(name, n)| (name.clone(), *n))
            .collect::<Vec<_>>();
        if !unplaced.is_empty() {
            any = true;
            entries = entries.child(
                h_flex()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .justify_between()
                    .items_center()
                    .child(caption(&t.unmapped, cx))
                    .child(count(unplaced.len(), cx)),
            );
            for (i, (location, n)) in unplaced.into_iter().enumerate() {
                entries = entries.child(
                    Button::new(("unplaced", i))
                        .ghost()
                        .small()
                        .w_full()
                        .justify_between()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(div().truncate().text_xs().child(location.clone()))
                                .child(
                                    h_flex()
                                        .gap_1()
                                        .items_center()
                                        .child(count(n, cx))
                                        .child(Icon::new(IconName::ArrowUpRight).small()),
                                ),
                        )
                        .on_click(cx.listener(move |s, _, win, cx| {
                            s.open_location(location.clone(), win, cx)
                        })),
                );
            }
        }

        // 3. Unused Azure regions (shown by default when all_regions is on, or when searching)
        if show_unused {
            let unused_rows = filter_regions(false);
            if !unused_rows.is_empty() {
                any = true;
                entries = entries
                    .child(
                        h_flex()
                            .px_2()
                            .pt_2()
                            .pb_1()
                            .justify_between()
                            .items_center()
                            .child(caption(&t.other, cx))
                            .child(count(unused_rows.len(), cx)),
                    )
                    .children(
                        unused_rows
                            .into_iter()
                            .map(|(r, n)| render_row(r, n, false)),
                    );
            }
        }

        if !any {
            entries = entries.child(
                div()
                    .p_2()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(t.no_matches.clone()),
            );
        }

        v_flex()
            .w(rems(17.5))
            .min_w(px(240.))
            .flex_none()
            .bg(p.panel)
            .border_r_1()
            .border_color(p.line)
            .child(
                section(cx)
                    .p_3()
                    .gap_2()
                    .child(search("region-search", &self.search, &t.search))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                choice("all-regions", self.all_regions, cx)
                                    .small()
                                    .toggled(self.all_regions)
                                    .label(words(cx).gpui.show_all_regions.clone())
                                    .icon(Icon::new(if self.all_regions {
                                        IconName::SquareCheck
                                    } else {
                                        IconName::Square
                                    }))
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.all_regions ^= true;
                                        cx.notify()
                                    })),
                            )
                            .child(div().text_xs().text_color(p.secondary).child(format!(
                                "{active_total} / {}",
                                active_total + unused_total
                            ))),
                    ),
            )
            .child(
                div()
                    .id("directory")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(entries),
            )
    }
    fn region_details(
        &self,
        r: &'static Region,
        n: usize,
        total: usize,
        cx: &Context<Self>,
    ) -> Div {
        let d = &words(cx).desktop;
        let t = &d.regions;
        let p = palette(cx);
        let coords = label(
            &t.coordinate_format,
            &[
                ("latitude", &format!("{:.2}", r.latitude.abs())),
                ("ns", if r.latitude < 0. { &t.south } else { &t.north }),
                ("longitude", &format!("{:.2}", r.longitude.abs())),
                ("ew", if r.longitude < 0. { &t.west } else { &t.east }),
            ],
        );
        let mut pair_info = v_flex();
        let mut detail = section(cx)
            .child(caption(&t.inspect, cx))
            .child(pair(&t.programmatic_name, &r.name, cx))
            .child(pair(&t.coordinates, coords, cx))
            .child(pair(
                &t.availability_zones,
                if r.availability_zones {
                    &t.zones_available
                } else {
                    &t.zones_unavailable
                },
                cx,
            ));
        if let Some(name) = &r.paired_region {
            if let Some(&(other, _)) = self.regions.iter().find(|(a, _)| {
                a.display_name.eq_ignore_ascii_case(name) || a.name.eq_ignore_ascii_case(name)
            }) {
                pair_info = pair_info.child(
                    h_flex()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(t.paired_region.clone()),
                        )
                        .child(
                            Button::new("paired-region")
                                .ghost()
                                .small()
                                .label(name.clone())
                                .child(
                                    Icon::new(IconName::ChevronRight)
                                        .small()
                                        .text_color(p.accent),
                                )
                                .on_click(
                                    cx.listener(move |s, _, _, cx| s.choose_region(other, cx)),
                                ),
                        ),
                );
            } else {
                pair_info = pair_info.child(pair(&t.paired_region, name, cx))
            }
        }
        if let Some(year) = r.year_opened {
            detail = detail.child(pair(&t.opened, year, cx))
        }
        if let Some(desc) = &r.data_residency {
            detail = detail.child(
                v_flex()
                    .text_xs()
                    .gap_1()
                    .child(
                        div()
                            .text_color(p.secondary)
                            .child(t.data_residency.clone()),
                    )
                    .child(desc.clone()),
            )
        }
        let types = self
            .region_types
            .get(&r.name)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let region_display = azdocs::model::azure_values::display_location(&r.name).into_owned();
        let region_issues: Vec<_> = self
            .estate
            .rows
            .iter()
            .filter(|row| row.location.eq_ignore_ascii_case(&region_display))
            .flat_map(|row| row.issues.iter().copied())
            .collect();
        let max_sev = region_issues
            .iter()
            .map(|&i| self.estate.findings[i].severity)
            .min();
        let mut summary = section(cx).child(
            h_flex()
                .justify_between()
                .items_center()
                .child(caption(&d.estate.types, cx))
                .child(count(types.len(), cx)),
        );
        for (i, ((kind, azure), qty)) in types.iter().enumerate() {
            let loc = region_display.clone();
            summary = summary.child(
                Button::new(("region-type", i))
                    .ghost()
                    .small()
                    .w_full()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .items_center()
                            .text_xs()
                            .child(art(&self.browser.icons[azure]))
                            .child(div().truncate().flex_1().text_left().child(kind.clone()))
                            .child(count(*qty, cx)),
                    )
                    .on_click(cx.listener(move |s, _, win, cx| {
                        s.open_location(loc.clone(), win, cx);
                    })),
            );
        }
        let panel =
            v_flex()
                .child(
                    section(cx)
                        .child(
                            h_flex()
                                .gap_2()
                                .text_xs()
                                .child(dot(if r.open { p.governance } else { p.secondary }))
                                .child(if r.open {
                                    t.status_open.clone()
                                } else {
                                    t.status_announced.clone()
                                }),
                        )
                        .child(
                            div()
                                .text_2xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(r.display_name.clone()),
                        )
                        .child(
                            h_flex()
                                .gap_1()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(Icon::new(IconName::MapPin).small().text_color(p.governance))
                                .child(format!("{} · {}", r.physical_location, r.geography)),
                        )
                        .child(pair_info),
                )
                .child(
                    section(cx)
                        .child(caption(&t.column_resources, cx))
                        .child(
                            h_flex()
                                .gap_2()
                                .items_baseline()
                                .child(
                                    div()
                                        .text_2xl()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(n.to_string()),
                                )
                                .child(div().text_xs().text_color(p.secondary).child(label(
                                    &t.regional_share,
                                    &[("percent", &share(n, total))],
                                )))
                                .when(!region_issues.is_empty(), |row| {
                                    let sev_col = max_sev
                                        .map(|s| severity_color(s.as_str(), cx))
                                        .unwrap_or(p.warning);
                                    row.child(div().flex_1()).child(
                                        h_flex()
                                            .gap_1()
                                            .items_center()
                                            .rounded_md()
                                            .px_1p5()
                                            .py_0p5()
                                            .bg(sev_col.opacity(0.12))
                                            .text_xs()
                                            .text_color(sev_col)
                                            .child(Icon::new(IconName::TriangleAlert).small())
                                            .child(region_issues.len().to_string()),
                                    )
                                }),
                        )
                        .when(n > 0, |v| {
                            v.child(
                                primary("region-resources")
                                    .w_full()
                                    .label(t.open_resources.clone())
                                    .child(div().flex_1())
                                    .child(Icon::new(IconName::ArrowRight))
                                    .on_click(cx.listener(move |s, _, win, cx| {
                                        s.open_location(
                                            azdocs::model::azure_values::display_location(&r.name)
                                                .into_owned(),
                                            win,
                                            cx,
                                        )
                                    })),
                            )
                        }),
                )
                .when(n > 0, |v| v.child(summary))
                .child(detail);
        div().flex_1().min_h_0().bg(p.panel).child(
            div()
                .size_full()
                .id(SharedString::from(format!("inspector-{}", r.name)))
                .overflow_y_scrollbar()
                .child(reveal(SharedString::from(format!("fly-{}", r.name)), panel)),
        )
    }
    pub(super) fn regions_view(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let t = &words(cx).desktop.regions;
        let total = self.regions.iter().map(|(_, n)| *n).sum::<usize>();
        let tools = |id: &'static str, icon, name: &str| {
            Button::new(id)
                .small()
                .ghost()
                .icon(Icon::new(icon))
                .tooltip(name.to_owned())
                .accessibility_label(name.to_owned())
        };
        let toggle = h_flex().gap_1().children(
            [
                (true, &t.globe, IconName::Globe),
                (false, &t.map, IconName::Map),
            ]
            .map(|(globe, name, icon)| {
                choice(
                    if globe { "globe" } else { "flat-map" },
                    self.globe == globe,
                    cx,
                )
                .small()
                .icon(Icon::new(icon))
                .label(name.clone())
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.globe = globe;
                    s.recenter(true, cx)
                }))
            }),
        );
        let toolbar = h_flex()
            .gap_2()
            .child(
                tools(
                    "locate",
                    IconName::Crosshair,
                    &self.selected_region().map_or_else(
                        || t.zoom_reset.clone(),
                        |(r, _)| label(&t.recenter, &[("name", &r.display_name)]),
                    ),
                )
                .on_click(cx.listener(|s, _, _, cx| s.recenter(false, cx))),
            )
            .child(
                tools("region-less", IconName::Minus, &t.zoom_out)
                    .on_click(cx.listener(|s, _, _, cx| s.zoom_map(1. / 1.4, cx))),
            )
            .child(
                div()
                    .w_11()
                    .text_center()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(format!("{:.0}%", self.zoom * 100.)),
            )
            .child(
                tools("region-more", IconName::Plus, &t.zoom_in)
                    .on_click(cx.listener(|s, _, _, cx| s.zoom_map(1.4, cx))),
            )
            .child(
                tools("region-reset", IconName::RotateCcw, &t.zoom_reset)
                    .on_click(cx.listener(|s, _, _, cx| s.recenter(true, cx))),
            );
        let unplaced_total: usize = self.unplaced.values().sum();
        let active_count = self.regions.iter().filter(|(_, n)| *n > 0).count();
        let unused_count = self.regions.len().saturating_sub(active_count);
        let stage = v_flex()
            .flex_1()
            .min_w_0()
            .bg(p.canvas)
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap_2()
                    .px_3()
                    .py_2p5()
                    .justify_between()
                    .bg(p.panel)
                    .border_b_1()
                    .border_color(p.line)
                    .child(toggle)
                    .child(toolbar),
            )
            .child(self.world(true, cx).with_animation(
                ("projection", usize::from(self.globe)),
                motion(180),
                |v, t| v.opacity(0.4 + 0.6 * t),
            ))
            .child(
                h_flex()
                    .flex_wrap()
                    .px_4()
                    .py_2p5()
                    .gap_2()
                    .text_xs()
                    .bg(p.panel)
                    .border_t_1()
                    .border_color(p.border)
                    .text_color(p.secondary)
                    .child(dot(p.governance))
                    .child(format!("{} ({active_count})", t.legend_active))
                    .when(self.all_regions && self.view.0 > 460., |v| {
                        v.child(
                            dot(p.secondary)
                                .bg(p.panel)
                                .border_1()
                                .border_color(p.secondary),
                        )
                        .child(format!("{} ({unused_count})", t.legend_quiet))
                    })
                    .child(div().flex_1())
                    .child(t.mapped.clone())
                    .child(div().text_color(p.text).child(total.to_string()))
                    .when(unplaced_total > 0, |v| {
                        v.child("·")
                            .child(t.unmapped.clone())
                            .child(div().text_color(p.text).child(unplaced_total.to_string()))
                    }),
            );
        h_flex()
            .flex_1()
            .min_w_0()
            .items_stretch()
            .child(self.region_directory(total, cx))
            .child(stage)
            .when_some(self.selected_region(), |v, (r, n)| {
                v.child(
                    v_flex()
                        .w(rems(20.))
                        .min_w(px(270.))
                        .max_w(px(360.))
                        .flex_none()
                        .border_l_1()
                        .border_color(p.line)
                        .child(self.region_details(r, n, total, cx)),
                )
            })
    }
}

#[core::prelude::v1::test]
fn unit_globe_hides_pins_on_the_far_side() {
    let projection = Projection {
        globe: true,
        lon: 15.,
        lat: 36.,
        scale: 3.,
        centre: Point::default(),
    };
    assert_eq!(projection.at(15., 36.), Some(Point::default()));
    assert!(projection.at(-165., -36.).is_none());
}

#[core::prelude::v1::test]
fn unit_flight_takes_the_short_arc_across_the_date_line() {
    let (x, y) = travel((170., 0.), (-170., 0.), 0.5);
    assert!((x.abs() - 180.).abs() < 0.001 && y.abs() < 0.001);
}
