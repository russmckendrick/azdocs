//! Retain a static estate mesh and animate only the camera and signal buffer.
use super::*;
use std::sync::Mutex;
mod mesh;
#[cfg(target_os = "macos")]
mod metal;
mod portable;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 4],
    normal: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Frame {
    plots: [[f32; 4]; 3],
    hues: [[f32; 4]; 3],
    camera: [f32; 4],
    view: [f32; 4],
    params: [f32; 4],
    sky: [f32; 4],
    tint: [f32; 4],
    signals: [[f32; 4]; 31],
    sites: [[f32; 4]; 31],
}
fn rgb(c: Hsla) -> [f32; 3] {
    let v = c.to_rgb();
    [v.r, v.g, v.b]
}
fn rgba(c: Hsla, a: f32) -> [f32; 4] {
    let [r, g, b] = rgb(c);
    [r, g, b, a]
}
struct Site {
    pos: [f32; 3],
    k: f32,
    g: usize,
    j: usize,
    artwork: bool,
    block: Block,
}
#[derive(Clone, Copy)]
struct Plot {
    x: f32,
    z: f32,
    r: f32,
    tint: [f32; 3],
}
enum Backend {
    #[cfg(test)]
    Headless,
    #[cfg(target_os = "macos")]
    Metal(metal::Metal),
    Portable(Arc<Mutex<portable::Portable>>),
}
pub(super) struct Districts {
    sites: Vec<Site>,
    plots: Vec<Plot>,
    backend: Backend,
    submitted: Option<([u32; 2], Frame)>,
}
impl Districts {
    pub(super) fn artwork(&self, id: usize) -> bool {
        self.sites
            .iter()
            .any(|site| site.g * 10 + site.j == id && site.artwork)
    }
    pub(super) fn new(e: &Estate, model: &Model, p: Palette) -> Option<Self> {
        if model.islands.is_empty()
            || model.islands.len() > 3
            || model.islands.iter().any(|i| i.blocks.len() > 10)
        {
            return None;
        }
        let (vertices, sites, plots) = mesh::build(e, model, p);
        let portable = || {
            portable::Portable::new(&vertices)
                .ok()
                .map(|r| Backend::Portable(Arc::new(Mutex::new(r))))
        };
        #[cfg(target_os = "macos")]
        let backend = if std::env::var("AZDOCS_GPUI_RENDERER").as_deref() == Ok("wgpu") {
            portable()?
        } else {
            metal::Metal::new(&vertices)
                .map(Backend::Metal)
                .or_else(portable)?
        };
        #[cfg(not(target_os = "macos"))]
        let backend = portable()?;
        Some(Self {
            sites,
            plots,
            backend,
            submitted: None,
        })
    }
}
#[derive(Clone, Copy)]
// Yaw, elevation, magnification and ground-plane pivot. World-space
// focus survives orbit, window resizing and opening the summary.
struct Pose([f32; 5]);
impl Default for Pose {
    fn default() -> Self {
        Self([0., 0.51, 1., 0., 0.])
    }
}
impl Pose {
    fn zoom(&mut self, factor: f32) {
        self.0[2] = (self.0[2] * factor).clamp(0.48, 4.);
    }
    fn pan(&mut self, dx: f32, dy: f32, area: Size<Pixels>) {
        let k = self.scale(area.width.into(), area.height.into()).max(0.01);
        let (s, c) = self.0[0].sin_cos();
        let dz = dy / self.0[1].sin();
        self.0[3] = (self.0[3] - (dx * c - dz * s) / k).clamp(-560., 560.);
        self.0[4] = (self.0[4] - (dx * s + dz * c) / k).clamp(-560., 560.);
    }
    fn orbit(&mut self, dx: f32, dy: f32) {
        self.0[0] += dx * 0.006;
        self.0[1] = (self.0[1] + dy * 0.005).clamp(0.23, 1.32);
    }
    fn scale(self, w: f32, h: f32) -> f32 {
        (w / 1030.).min(h / 574.) * self.0[2]
    }
    fn project(self, [x, y, z]: [f32; 3], w: f32, h: f32) -> (f32, f32, f32) {
        let [yaw, pitch, _, px, pz] = self.0;
        let (x, z) = (x - px, z - pz);
        let (s, c) = yaw.sin_cos();
        let (a, b) = pitch.sin_cos();
        let k = self.scale(w, h);
        let dz = c * z - s * x;
        (
            w / 2. + k * (x * c + z * s),
            h / 2. + k * (a * dz - b * y),
            b * dz + a * y,
        )
    }
}
#[derive(Default)]
pub(super) struct Camera {
    pose: Pose,
    presented: Option<Pose>,
    queued: Option<Pose>,
    goal: Pose,
    paused: bool,
    time: f32,
    last: Option<Instant>,
    drag: Option<Point<Pixels>>,
    distance: f32,
    over: Option<usize>,
    job: Option<Task<()>>,
    image: Option<Arc<RenderImage>>,
    signals: [[f32; 4]; 31],
}
impl Camera {
    pub(super) fn refresh(&mut self, reset: bool) {
        self.job = None;
        self.presented = None;
        self.queued = None;
        self.over = None;
        if reset {
            self.pose = Pose::default();
            self.goal = self.pose;
            self.signals = Default::default();
        }
    }
}
fn approach(current: &mut f32, target: f32, easing: f32) -> bool {
    *current += (target - *current) * easing;
    if (*current - target).abs() < 0.0001 {
        *current = target;
        false
    } else {
        true
    }
}

impl Camera {
    fn step(
        &mut self,
        atlas: &Districts,
        layer: usize,
        key: Option<&str>,
        p: Palette,
        reduced: bool,
    ) -> bool {
        let now = Instant::now();
        let dt = self
            .last
            .replace(now)
            .map_or(0., |prev| now.duration_since(prev).as_secs_f32().min(0.05));
        let mut moving = !self.paused && !reduced;
        if moving {
            self.time += dt;
        }
        let easing = if reduced { 1. } else { 1. - (-dt * 17.).exp() };
        for (a, b) in self.pose.0.iter_mut().zip(self.goal.0) {
            moving |= approach(a, b, easing);
        }
        for (i, site) in atlas.sites.iter().enumerate() {
            let b = &site.block;
            let target = match layer {
                1 => b
                    .severity
                    .map_or(rgba(p.canvas, -1.), |level| rgba(tone(level, p), 1.)),
                2 if b.coverage.count(key) < b.count => rgba(p.warning, 1.),
                2 => rgba(p.success, 0.25),
                _ => [0.; 4],
            };
            for (a, b) in self.signals[i + 1].iter_mut().zip(target) {
                moving |= approach(a, b, easing);
            }
        }
        moving
    }
    fn frame(&self, d: &Districts, w: f32, h: f32, hover: Option<usize>, p: Palette) -> Frame {
        let [yaw, pitch, ..] = self.pose.0;
        let (tx, ty, _) = self.pose.project([0.; 3], w, h);
        let k = self.pose.scale(w, h);
        let mut frame = Frame {
            camera: [yaw.cos(), yaw.sin(), pitch.cos(), pitch.sin()],
            view: [2. * k / w, -2. * k / h, 2. * tx / w - 1., 1. - 2. * ty / h],
            params: [self.time, d.sites.len() as f32, 0., 0.],
            sky: rgba(p.canvas, 1.),
            tint: rgba(p.accent, 1.),
            signals: self.signals,
            ..Default::default()
        };
        for (i, plot) in d.plots.iter().enumerate() {
            frame.plots[i] = [plot.x, plot.z, plot.r, 1.];
            let [r, g, b] = plot.tint;
            frame.hues[i] = [r, g, b, 1.];
        }
        for (i, site) in d.sites.iter().enumerate() {
            let active = self.over == Some(site.g * 10 + site.j) || hover == Some(site.g);
            frame.sites[i + 1] = [
                site.pos[0],
                site.pos[2],
                site.k,
                if active { 1. } else { 0. },
            ];
        }
        frame
    }
}
pub(super) enum Picture {
    #[cfg(target_os = "macos")]
    Surface(metal::Surface),
    Image(Arc<RenderImage>),
}
impl Picture {
    fn paint(self, b: Bounds<Pixels>, win: &mut Window) {
        match self {
            #[cfg(target_os = "macos")]
            Self::Surface(s) => win.paint_surface(b, s),
            Self::Image(img) => {
                let _ = win.paint_image(b, b, Default::default(), img, 0, false);
            }
        }
    }
}
impl Maps {
    pub(super) fn district_picture(
        &mut self,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Picture> {
        let a = &mut self.atlas;
        let data = a.data.as_mut()?;
        if a.details || data.scope != a.scope {
            return None;
        }
        let d = data.districts.as_mut()?;
        let (w, h) = (f32::from(a.bounds.width), f32::from(a.bounds.height));
        if w < 1. || h < 1. {
            return None;
        }
        let p = palette(cx);
        let camera = &mut a.camera;
        let moving = camera.step(
            d,
            a.layer,
            a.key.as_deref(),
            p,
            cx.reduce_motion() || !win.is_window_active(),
        );
        let frame = camera.frame(d, w, h, a.hover, p);
        let portable = matches!(d.backend, Backend::Portable(_));
        let scale = win
            .scale_factor()
            .min(if portable { 1.25 } else { 2. })
            .min(4096. / w.max(h));
        let size = [w, h].map(|x| ((x * scale) as u32).max(2).next_multiple_of(2));
        let changed = d.submitted.as_ref() != Some(&(size, frame));
        match &mut d.backend {
            #[cfg(test)]
            Backend::Headless => None,
            #[cfg(target_os = "macos")]
            Backend::Metal(m) => {
                let mut accepted = changed;
                let (surface, busy) = m.draw(size, &frame, &mut accepted);
                // The surface belongs to the last completed submission. Keep
                // labels and hit targets with it until the new frame arrives.
                if accepted || !busy {
                    camera.presented = camera.queued;
                }
                if accepted {
                    camera.queued = Some(camera.pose);
                    d.submitted = Some((size, frame));
                }
                if busy || moving {
                    win.request_animation_frame();
                }
                if surface.is_none() && !busy {
                    data.districts = None;
                }
                surface.map(Picture::Surface)
            }
            Backend::Portable(renderer) => {
                if changed && camera.job.is_none() {
                    let renderer = renderer.clone();
                    let pose = camera.pose;
                    d.submitted = Some((size, frame));
                    let job = cx
                        .background_spawn(async move { renderer.lock().ok()?.draw(size, &frame) });
                    camera.job = Some(cx.spawn_in(win, async move |this, cx| {
                        let result = job.await;
                        let _ = this.update_in(cx, |s, win, cx| {
                            let camera = &mut s.atlas.camera;
                            camera.job = None;
                            if let Some(prev) = camera.image.take() {
                                let _ = win.drop_image(prev);
                            }
                            if result.is_none()
                                && let Some(data) = &mut s.atlas.data
                            {
                                data.districts = None;
                            }
                            camera.presented = Some(pose);
                            camera.image = result;
                            cx.notify();
                        });
                    }));
                }
                if moving && camera.job.is_none() {
                    win.request_animation_frame();
                }
                camera
                    .presented
                    .and(camera.image.clone())
                    .map(Picture::Image)
            }
        }
    }
}

impl Camera {
    pub(super) fn highlight(&mut self, id: usize, active: bool) {
        if active || self.over == Some(id) {
            self.over = active.then_some(id);
        }
    }
    pub(super) fn dragged(&self) -> bool {
        self.distance > 4.
    }
    fn focus(&mut self, plot: Plot) {
        self.goal = Pose([
            self.goal.0[0],
            0.57,
            (420. / plot.r).clamp(1.35, 3.),
            plot.x,
            plot.z,
        ]);
    }
}

impl Maps {
    pub(super) fn district_stage(
        &self,
        data: &Data,
        d: &Districts,
        picture: Option<Picture>,
        cx: &Context<Self>,
    ) -> Div {
        let p = palette(cx);
        let area = self.atlas.bounds;
        let (w, h) = (f32::from(area.width), f32::from(area.height));
        let owner = cx.weak_entity();
        let mut stage = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(p.canvas)
            .track_focus(&self.focus)
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if area != bounds.size {
                            let owner = owner.clone();
                            cx.defer(move |cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.atlas.bounds = bounds.size;
                                    cx.notify()
                                });
                            });
                        }
                    },
                    move |b, _, win, _| {
                        if let Some(img) = picture {
                            img.paint(b, win);
                        }
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, win, cx| {
                    s.focus.focus(win, cx);
                    s.atlas.camera.drag = Some(e.position);
                    s.atlas.camera.distance = 0.;
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                let camera = &mut s.atlas.camera;
                if !e.dragging() {
                    camera.drag = None;
                    return;
                }
                if let Some(prev) = camera.drag.replace(e.position) {
                    let delta = e.position - prev;
                    let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                    camera.distance += dx.hypot(dy);
                    if e.modifiers.shift {
                        camera.goal.pan(dx, dy, s.atlas.bounds);
                    } else {
                        camera.goal.orbit(dx, dy)
                    }
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                s.atlas
                    .camera
                    .goal
                    .zoom((f32::from(e.delta.pixel_delta(px(16.)).y) * 0.002).exp());
                cx.notify();
            }))
            .on_pinch(cx.listener(|s, e: &PinchEvent, _, cx| {
                s.atlas.camera.goal.zoom(1. + e.delta);
                cx.notify()
            }))
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, _, cx| {
                let pose = &mut s.atlas.camera.goal;
                match e.keystroke.key.as_str() {
                    "0" => *pose = Pose::default(),
                    "+" | "=" => pose.zoom(1.2),
                    "-" => pose.zoom(1. / 1.2),
                    "left" => pose.orbit(-40., 0.),
                    "right" => pose.orbit(40., 0.),
                    "up" => pose.orbit(0., 32.),
                    "down" => pose.orbit(0., -32.),
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }));
        let camera = &self.atlas.camera;
        let pose = camera.presented.unwrap_or(camera.pose);
        let k = pose.scale(w, h);
        if k > 0. {
            // Place nearer controls last so overlapping models pick in depth order.
            let mut targets = d
                .sites
                .iter()
                .enumerate()
                .map(|(i, site)| {
                    let [x, y, z] = site.pos;
                    let lift = camera.signals[i + 1][3].max(0.) * 14.;
                    (pose.project([x, y + 30. * site.k + lift, z], w, h), site)
                })
                .collect::<Vec<_>>();
            targets.sort_by(|a, b| a.0.2.total_cmp(&b.0.2));
            for ((x, y, _), site) in targets {
                let size = ((if site.artwork { 41. } else { 53. }) * k * site.k).max(18.);
                let b = &site.block;
                stage = stage.child(
                    div()
                        .absolute()
                        .left(px(x - size / 2.))
                        .top(px(y - size / 2.))
                        .size(px(size))
                        .child(self.roof(data, b, site.g * 10 + site.j, size, cx)),
                );
            }
            let mut placed = Vec::<(f32, f32)>::new();
            for (i, &plot) in d.plots.iter().enumerate() {
                let (x, y, _) = pose.project([plot.x, 0., plot.z], w, h);
                let radius = k * plot.r;
                if x + radius < 0. || x - radius > w || y + radius < 0. || y - radius > h {
                    continue;
                }
                let width = (w * 0.25).clamp(168., 240.);
                let x = (x - width / 2.).clamp(6., (w - width - 6.).max(6.));
                let y = (y - radius * pose.0[1].sin() - 52. * k - 33.).max(6.);
                if placed
                    .iter()
                    .any(|(u, v)| (x - u).abs() < width + 6. && (y - v).abs() < 38.)
                {
                    continue;
                }
                placed.push((x, y));
                let [r, g, b] = plot.tint;
                stage =
                    stage.child(
                        h_flex()
                            .absolute()
                            .left(px(x))
                            .top(px(y))
                            .w(px(width))
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.island_label(data, i, cx)),
                            )
                            .child(
                                choice(("focus-district", i), false, cx)
                                    .small()
                                    .icon(
                                        Icon::new(IconName::Crosshair)
                                            .text_color(Hsla::from(Rgba { r, g, b, a: 1. })),
                                    )
                                    .tooltip(words(cx).gpui.district_focus.clone())
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.atlas.camera.focus(plot);
                                        cx.notify()
                                    })),
                            ),
                    );
            }
        }
        v_flex()
            .flex_1()
            .min_w_0()
            .child(stage)
            .child(self.district_tools(data, cx))
    }
}

impl Maps {
    fn district_tools(&self, data: &Data, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let t = &w.desktop.topology.tools;
        let camera = &self.atlas.camera;
        let tool = |id: &'static str, icon, label: &String| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .accessibility_label(label.clone())
                .tooltip(label.clone())
        };
        let mut bar = h_flex()
            .gap_3()
            .h(px(48.))
            .px_4()
            .flex_none()
            .bg(p.panel)
            .border_t_1()
            .border_color(p.border)
            .text_sm();
        match self.atlas.layer {
            1 => {
                bar = bar.child(
                    div()
                        .w(px(108.))
                        .child(sidebar::severity_bar(data.severity, p)),
                );
                for (level, n) in LEVELS.into_iter().zip(data.severity) {
                    if n > 0 {
                        bar = bar.child(
                            Button::new(("district-level", level as usize))
                                .ghost()
                                .small()
                                .on_click(self.finding_action(Some(level)))
                                .child(div().size_2().rounded_full().bg(tone(level, p)))
                                .child(format!(
                                    "{} {n}",
                                    w.common.severity.get(level.as_str()).label
                                )),
                        );
                    }
                }
            }
            2 => {
                let key = self.atlas.key.as_deref();
                let yes = data.coverage.count(key);
                if !self.atlas.summary {
                    let mut options =
                        vec![(w.desktop.estate.all_tags.clone(), None, key.is_none())];
                    options.extend(data.coverage.keys.iter().map(|(k, n)| {
                        (
                            format!("{k} · {n}/{}", data.resources),
                            Some(k.clone()),
                            key == Some(k),
                        )
                    }));
                    bar = bar.child(picker(
                        Button::new("atlas-key")
                            .small()
                            .icon(Icon::new(IconName::Tag))
                            .max_w(rems(12.))
                            .label(key.unwrap_or(&w.desktop.estate.all_tags).to_owned()),
                        options,
                        cx.processor(|s, k, _, cx| {
                            s.atlas.key = k;
                            cx.notify()
                        }),
                    ));
                }
                bar = bar
                    .child(div().w(px(108.)).child(sidebar::tag_bar(
                        yes,
                        data.resources,
                        "district-coverage",
                        cx,
                    )))
                    .child(fill(
                        &w.desktop.overview.atlas.tagged,
                        &[("tagged", &yes), ("total", &data.resources)],
                    ));
            }
            _ => {
                for (icon, n, title) in [
                    (
                        IconName::Layers,
                        data.resources,
                        &w.desktop.overview.resources,
                    ),
                    (
                        IconName::GitBranch,
                        data.links,
                        &w.desktop.overview.relationships,
                    ),
                    (
                        IconName::TriangleAlert,
                        data.severity.iter().sum(),
                        &w.desktop.nav.findings,
                    ),
                ] {
                    bar = bar.child(
                        h_flex()
                            .gap_1()
                            .child(Icon::new(icon).small().text_color(p.secondary))
                            .child(format!("{n} {title}")),
                    );
                }
            }
        }
        bar.child(div().flex_1())
            .when(f32::from(self.atlas.bounds.width) > 1180., |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(w.gpui.district_camera.clone()),
                )
            })
            .child(
                h_flex()
                    .gap_1()
                    .child(tool("district-reset", IconName::Scan, &t.fit_all).on_click(
                        cx.listener(|s, _, _, cx| {
                            s.atlas.camera.goal = Pose::default();
                            cx.notify()
                        }),
                    ))
                    .child(
                        tool("district-minus", IconName::Minus, &t.zoom_out_tip).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.atlas.camera.goal.zoom(1. / 1.2);
                                cx.notify()
                            }),
                        ),
                    )
                    .child(
                        div()
                            .w(px(48.))
                            .text_center()
                            .child(format!("{:.0}%", camera.pose.0[2] * 100.)),
                    )
                    .child(
                        tool("district-plus", IconName::Plus, &t.zoom_in_tip).on_click(
                            cx.listener(|s, _, _, cx| {
                                s.atlas.camera.goal.zoom(1.2);
                                cx.notify()
                            }),
                        ),
                    )
                    .child(
                        tool(
                            "district-motion",
                            if camera.paused || cx.reduce_motion() {
                                IconName::Play
                            } else {
                                IconName::Pause
                            },
                            if cx.reduce_motion() {
                                &t.motion_reduced
                            } else if camera.paused {
                                &w.gpui.district_play
                            } else {
                                &w.gpui.district_pause
                            },
                        )
                        .on_click(cx.listener(|s, _, _, cx| {
                            if !cx.reduce_motion() {
                                s.atlas.camera.paused ^= true;
                                cx.notify()
                            }
                        })),
                    )
                    .child(tool(
                        "district-help",
                        IconName::CircleQuestionMark,
                        &w.gpui.district_camera,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Backend, Camera, Districts, Pose, mesh, portable};
    use crate::{
        data::{Estate, Source},
        theme::Palette,
    };
    use std::sync::{Arc, Mutex};

    fn fixture() -> (Arc<Estate>, super::Data, Palette) {
        let e = Estate::load(
            Source::default(),
            &azdocs::labels::Labels::builtin().unwrap(),
        )
        .unwrap();
        let p = Palette::read(true).unwrap();
        let data = super::prepare(&e, None, p).unwrap();
        (e, data, p)
    }

    #[test]
    fn unit_districts_keep_every_lot_inside_its_deck() {
        let (e, data, p) = fixture();
        let (vertices, sites, plots) = mesh::build(&e, &data.model, p);
        assert_eq!((plots.len(), sites.len()), (3, 15));
        for (i, site) in sites.iter().enumerate() {
            let plot = plots[site.g];
            assert!(
                (plot.x - site.pos[0]).abs()
                    + (plot.z - site.pos[2]).abs()
                    + 30. * site.k * 2f32.sqrt()
                    < plot.r
            );
            assert!(vertices.iter().any(|v| v.pos[3] == (i + 1) as f32));
        }
    }
    #[test]
    fn unit_district_projection_stays_aligned_with_shader_after_orbit() {
        let mut pose = Pose::default();
        pose.orbit(130., 45.);
        pose.zoom(1.8);
        let [yaw, pitch, _, _, _] = pose.0;
        let (x, y, _) = pose.project([100., 20., 0.], 1030., 574.);
        assert!((x - 515. - 180. * yaw.cos()).abs() < 0.001);
        assert!((y - 287. + 180. * yaw.sin() * pitch.sin() + 36. * pitch.cos()).abs() < 0.001);
    }

    #[test]
    fn unit_districts_group_by_type_and_account_for_mixed_remainder() {
        let (mut e, _, p) = fixture();
        let estate = Arc::get_mut(&mut e).unwrap();
        estate.groups.truncate(1);
        estate.groups[0].members = (0..estate.rows.len()).collect();
        for r in &mut estate.rows {
            r.group = 0;
        }
        let data = super::prepare(&e, None, p).unwrap();
        let (_, sites, _) = mesh::build(&e, &data.model, p);
        assert_eq!(sites.len(), 10);
        assert_eq!(sites.iter().map(|s| s.block.count).sum::<usize>(), 15);
        assert_eq!(
            sites
                .iter()
                .filter(|s| s.block.count == 2 && s.block.representative.is_some())
                .count(),
            2
        );
        let mixed = &sites.last().unwrap().block;
        assert!(mixed.row.is_none() && mixed.representative.is_none() && mixed.count == 4);
        assert_eq!(
            sites.iter().map(|s| s.block.coverage.tagged).sum::<usize>(),
            13
        );
        assert_eq!(
            sites
                .iter()
                .flat_map(|s| s.block.coverage.severity)
                .sum::<usize>(),
            6
        );
    }

    #[test]
    fn unit_unrecognised_workspace_uses_catalogue_art_instead_of_analytics() {
        let (mut e, data, p) = fixture();
        let row = &mut Arc::get_mut(&mut e).unwrap().rows[0];
        row.resource.azure_type = "Microsoft.MachineLearningServices/workspaces".into();
        let (_, sites, _) = mesh::build(&e, &data.model, p);
        assert!(sites.iter().any(|s| s.block.row == Some(0) && s.artwork));
    }

    #[gpui_kit::test]
    fn unit_district_models_open_the_inspector_after_zoom(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{AppContext, test::TestWindowExt};
        let (window, shell) = crate::shell::tests::open(cx, 1380.);
        cx.update_window(window, |_, w, cx| {
            w.render_frame(cx);
            w.press("secondary-1", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("open-atlas", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, w, cx| {
            let maps = shell.read(cx).workspace.as_ref().unwrap().maps.clone();
            maps.update(cx, |s, cx| {
                let data = s.atlas.data.as_mut().unwrap();
                let (_, sites, plots) =
                    mesh::build(&s.estate, &data.model, crate::theme::palette(cx));
                data.districts = Some(Districts {
                    sites,
                    plots,
                    backend: Backend::Headless,
                    submitted: None,
                });
                s.atlas.camera.goal.zoom(1.2);
                s.atlas.camera.pose = s.atlas.camera.goal;
                cx.notify();
            });
            w.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, w, cx| {
            w.render_frame(cx);
            w.click(("atlas-service", 0usize), cx);
            assert_eq!(shell.read(cx).route, crate::shell::Route::Estate);
            assert!(w.find("copy-id").visible());
        })
        .unwrap();
    }

    #[test]
    #[ignore = "requires a GPU adapter"]
    fn unit_portable_districts_render_all_layers() {
        let (e, data, p) = fixture();
        let (vertices, sites, plots) = mesh::build(&e, &data.model, p);
        let renderer = Arc::new(Mutex::new(portable::Portable::new(&vertices).unwrap()));
        let d = Districts {
            sites,
            plots,
            backend: Backend::Portable(renderer.clone()),
            submitted: None,
        };
        let mut camera = Camera::default();
        let mut last = None;
        for layer in 0..3 {
            assert!(!camera.step(&d, layer, Some("owner"), p, true));
            let frame = camera.frame(&d, 768., 448., None, p);
            assert_eq!(
                frame.signals.iter().filter(|m| m[3] > 0.9).count(),
                [0, 5, 2][layer]
            );
            let image = renderer.lock().unwrap().draw([768, 448], &frame).unwrap();
            let bytes = image.as_bytes(0).unwrap();
            assert_eq!(bytes.len(), 768 * 448 * 4);
            assert!(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|c| c[0] > 160)
                    .count()
                    > 1000
            );
            if let Some(prev) = last {
                assert!(bytes != prev);
            }
            last = Some(bytes.to_vec());
        }
    }
}
