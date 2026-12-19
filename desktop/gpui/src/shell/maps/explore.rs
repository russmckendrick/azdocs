use super::*;
use crate::theme::Palette;
use azdocs::labels::fill as label;

mod directory;

pub(super) struct Browser {
    directory: directory::Directory,
    query: Entity<InputState>,
    _changes: Subscription,
    pub(super) icons: BTreeMap<String, Arc<Image>>,
    pub(super) group: Arc<Image>,
    previous: Vec<TopologyMode>,
    hidden: bool,
    connections: bool,
    overview: bool,
    animate_trace: bool,
    pub(super) hover: Option<usize>,
    pub(super) class: Option<String>,
}

impl Browser {
    pub(super) fn new(estate: &Estate, win: &mut Window, cx: &mut Context<Maps>) -> Self {
        let placeholder = words(cx).desktop.topology.search_objects.clone();
        let query = cx.new(|cx| InputState::new(win, cx).placeholder(placeholder));
        let sub = cx.observe(&query, |_, _, cx| cx.notify());
        let mut icons = BTreeMap::new();
        for row in &estate.rows {
            icons
                .entry(row.resource.azure_type.clone())
                .or_insert_with_key(|k| artwork(azdocs::diagram::icons::svg_bytes(k)));
        }
        Self {
            directory: directory::Directory::new(estate),
            query,
            _changes: sub,
            icons,
            group: crate::components::group_art(),
            previous: vec![],
            hidden: false,
            connections: false,
            overview: false,
            animate_trace: true,
            hover: None,
            class: None,
        }
    }
}
fn kind_color(p: Palette, family: &str) -> Hsla {
    let i = match family {
        "network" => 0,
        "structure" => 1,
        "data" => 2,
        "identity" => 3,
        "monitoring" => 4,
        _ => return p.secondary,
    };
    p.kinds[i]
}
fn center(tile: Tile) -> (f32, f32) {
    (tile.x + tile.w / 2., tile.y + tile.h / 2.)
}

impl Maps {
    pub(in crate::shell) fn navigate(&mut self, mode: TopologyMode, cx: &mut Context<Self>) {
        self.browser
            .previous
            .push(std::mem::replace(&mut self.request.mode, mode));
        self.browser.connections = false;
        self.build(cx);
    }
    fn group_index(&self) -> Option<usize> {
        match &self.request.mode {
            TopologyMode::Group { group_id } => {
                self.estate.groups.iter().position(|g| &g.id == group_id)
            }
            TopologyMode::Neighbourhood { resource_id, .. } => self
                .estate
                .row_index(resource_id)
                .map(|ix| self.estate.rows[ix].group),
            _ => None,
        }
    }
    fn neighbourhood(&mut self, id: String, cx: &mut Context<Self>) {
        self.navigate(
            TopologyMode::Neighbourhood {
                resource_id: id,
                depth: 1,
                kind_classes: vec![],
            },
            cx,
        )
    }
    fn node(&mut self, i: usize, record: bool, win: &mut Window, cx: &mut Context<Self>) {
        let Some(n) = self
            .scene
            .as_ref()
            .and_then(|scene| scene.graph.nodes.get(i))
        else {
            return;
        };
        if let Some(id) = &n.resource_id {
            if record {
                let owner = self.owner.clone();
                let id = id.clone();
                win.defer(cx, move |win, cx| {
                    let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
                });
            } else {
                self.neighbourhood(id.clone(), cx)
            }
        } else if let Some(group_id) = &n.group_id {
            self.navigate(
                TopologyMode::Group {
                    group_id: group_id.clone(),
                },
                cx,
            )
        } else if let Some(lane) = &n.lane
            && n.kind == "subscription"
        {
            let mut expanded = match &self.request.mode {
                TopologyMode::Estate {
                    expanded_subscriptions,
                } => expanded_subscriptions.clone(),
                _ => vec![],
            };
            if expanded.contains(lane) {
                expanded.retain(|id| id != lane)
            } else {
                expanded.push(lane.clone())
            }
            self.navigate(
                TopologyMode::Estate {
                    expanded_subscriptions: expanded,
                },
                cx,
            );
        } else {
            self.connection = None;
            self.active = Some(i);
            self.browser.hidden = false;
            self.browser.connections = true;
            cx.notify();
        }
    }
    fn trace(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.connection == Some(ix) {
            self.connection = None;
            cx.notify();
            return;
        }
        let Some(scene) = &self.scene else { return };
        let link = &scene.graph.links[ix];
        self.connection = Some(ix);
        self.active = None;
        let target = Camera::fit(
            scene
                .graph
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.id == link.source_id || n.id == link.target_id)
                .filter_map(|(i, _)| scene.layout.nodes[i]),
            self.view.0,
            self.view.1 - 62.,
        );
        self.animate(target);
        cx.notify();
    }
    pub(super) fn graph_key(
        &mut self,
        key: &str,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        match key {
            "enter" | "r" => {
                if let Some(i) = self.active.or(self.browser.hover) {
                    self.node(i, key == "enter", win, cx)
                }
            }
            "0" => self.fit(false),
            "left" | "right" | "up" | "down" => {
                let origin = self.active.and_then(|i| scene.layout.nodes[i]).map(center);
                let mut best = f32::INFINITY;
                let mut next = None;
                for (i, tile) in scene.layout.nodes.iter().enumerate() {
                    let Some(tile) = tile else { continue };
                    let (x, y) = center(*tile);
                    let distance = if let Some((u, v)) = origin {
                        let (along, across) = match key {
                            "left" => (u - x, v - y),
                            "right" => (x - u, v - y),
                            "up" => (v - y, u - x),
                            _ => (y - v, u - x),
                        };
                        if along < 1. {
                            continue;
                        }
                        along + across.abs() * 2.
                    } else if tile.entry {
                        0.
                    } else {
                        1.
                    };
                    if distance < best {
                        next = Some(i);
                        best = distance
                    }
                }
                if let Some(i) = next
                    && let Some(tile) = scene.layout.nodes[i]
                {
                    self.active = Some(i);
                    self.connection = None;
                    let (x, y) = center(tile);
                    let z = self.cam.z;
                    let pt = self.cam.point(x, y);
                    if pt.x < px(70.)
                        || pt.x > px(self.view.0 - 70.)
                        || pt.y < px(70.)
                        || pt.y > px(self.view.1 - 125.)
                    {
                        self.animate(Camera {
                            x: self.view.0 / 2. - x * z,
                            y: (self.view.1 - 62.) / 2. - y * z,
                            z,
                        });
                    }
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }
    pub(in crate::shell) fn clear_trace(&mut self, cx: &mut Context<Self>) {
        if self.connection.is_none() && self.active.is_none() && self.browser.class.is_none() {
            self.browser.hidden = false;
        }
        self.connection = None;
        self.active = None;
        self.browser.class = None;
        cx.notify();
    }
    fn navigator(&self, cx: &Context<Self>) -> Div {
        let d = &words(cx).desktop;
        let t = &d.topology;
        let p = palette(cx);
        let e = &self.estate;
        let b = &self.browser;
        let all = label(
            t.subscription_count.pick(e.subscriptions.len()),
            &[("count", &e.subscriptions.len())],
        );
        let mut opts = vec![(all.clone(), None, true)];
        let mut title = all;
        for sub in &e.subscriptions {
            let yes = self.request.scope.subscriptions.contains(&sub.id);
            if yes {
                title = sub.name.clone();
                opts[0].2 = false
            }
            opts.push((sub.name.clone(), Some(sub.id.clone()), yes));
        }
        let n = self.scene.as_ref().map_or(0, |s| s.graph.links.len());
        v_flex()
            .flex_none()
            .w(rems(18.5))
            .bg(p.panel)
            .border_r_1()
            .border_color(p.border)
            .child(
                v_flex()
                    .gap_3()
                    .p_4()
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        h_flex()
                            .gap_1()
                            .child(div().flex_1().min_w_0().child(search(
                                "map-search",
                                &b.query,
                                &t.search_objects,
                            )))
                            .child(
                                Button::new("hide-nav")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::PanelLeft))
                                    .tooltip(t.hide_browser.clone())
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.browser.hidden = true;
                                        cx.notify()
                                    })),
                            ),
                    )
                    .child(picker(
                        Button::new("filter-sub")
                            .w_full()
                            .icon(Icon::new(IconName::KeyRound))
                            .label(title),
                        opts,
                        cx.processor(|s, id: Option<String>, _, cx| {
                            s.request.scope.subscriptions = id.into_iter().collect();
                            s.navigate(
                                TopologyMode::Estate {
                                    expanded_subscriptions: s.request.scope.subscriptions.clone(),
                                },
                                cx,
                            )
                        }),
                    ))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("map-scope")
                                    .small()
                                    .flex_1()
                                    .icon(Icon::new(IconName::Network))
                                    .label(t.map_view.clone())
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.navigate(
                                            TopologyMode::Estate {
                                                expanded_subscriptions: vec![],
                                            },
                                            cx,
                                        )
                                    })),
                            )
                            .child(
                                choice("map-lines", b.connections, cx)
                                    .small()
                                    .icon(Icon::new(IconName::GitBranch))
                                    .label(t.connection_list.clone())
                                    .child(count(n, cx))
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.browser.connections ^= true;
                                        cx.notify()
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id("map-directory")
                    .relative()
                    .child(
                        list(
                            b.directory.list.clone(),
                            cx.processor(|s, ix, _, cx| s.directory_item(ix, cx)),
                        )
                        .size_full()
                        .p_3(),
                    )
                    .vertical_scrollbar(&b.directory.list),
            )
    }
}

impl Maps {
    fn trail(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let d = &words(cx).desktop;
        let t = &d.topology;
        let mut bar = h_flex().flex_none().px_5().h_20().gap_3();
        if self.browser.hidden {
            bar = bar.child(
                Button::new("show-nav")
                    .ghost()
                    .icon(Icon::new(IconName::PanelLeft))
                    .tooltip(t.show_browser.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.browser.hidden = false;
                        cx.notify()
                    })),
            );
        }
        if !self.browser.previous.is_empty() {
            bar = bar.child(
                Button::new("back")
                    .small()
                    .ghost()
                    .icon(Icon::new(IconName::ArrowLeft))
                    .tooltip(t.back.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(mode) = s.browser.previous.pop() {
                            s.request.mode = mode;
                            s.build(cx)
                        }
                    })),
            );
        }
        let mut crumbs = h_flex().gap_1().text_xs().text_color(p.accent).child(
            Button::new("root-crumb")
                .ghost()
                .small()
                .px_0()
                .label(d.nav.topology.clone())
                .on_click(cx.listener(|s, _, _, cx| {
                    s.navigate(
                        TopologyMode::Estate {
                            expanded_subscriptions: vec![],
                        },
                        cx,
                    )
                })),
        );
        let mut title = t.map_view.clone();
        let mut icon = self.browser.group.clone();
        if let Some(ix) = self.browser.directory.selected {
            let g = &self.estate.groups[ix];
            title = g.name.clone();
            if let Some(sub) = self
                .estate
                .subscriptions
                .iter()
                .find(|v| v.id == g.subscription)
            {
                let id = sub.id.clone();
                crumbs = crumbs
                    .child(Icon::new(IconName::ChevronRight).small())
                    .child(
                        Button::new("sub-crumb")
                            .ghost()
                            .small()
                            .px_0()
                            .label(sub.name.clone())
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.navigate(
                                    TopologyMode::Estate {
                                        expanded_subscriptions: vec![id.clone()],
                                    },
                                    cx,
                                )
                            })),
                    );
            }
            if let TopologyMode::Neighbourhood { resource_id, .. } = &self.request.mode
                && let Some(r) = self
                    .estate
                    .rows
                    .iter()
                    .find(|r| &r.resource.id == resource_id)
            {
                let id = g.id.clone();
                crumbs = crumbs
                    .child(Icon::new(IconName::ChevronRight).small())
                    .child(
                        Button::new("group-crumb")
                            .small()
                            .ghost()
                            .label(g.name.clone())
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.navigate(
                                    TopologyMode::Group {
                                        group_id: id.clone(),
                                    },
                                    cx,
                                )
                            })),
                    );
                title = r.resource.name.clone();
                icon = self.browser.icons[&r.resource.azure_type].clone();
            }
        }
        let tally = self.scene.as_ref().map_or(String::new(), |sc| {
            format!(
                "{} {}",
                sc.graph.counts.total,
                if sc.graph.level == "estate" {
                    &t.unit_groups
                } else {
                    &t.unit_resources
                }
            )
        });
        bar = bar
            .child(img(icon).size_9().object_fit(ObjectFit::Contain))
            .child(
                v_flex().flex_1().min_w_0().child(crumbs).child(
                    h_flex()
                        .gap_3()
                        .child(
                            div()
                                .truncate()
                                .text_xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(div().text_xs().text_color(p.secondary).child(tally)),
                ),
            );
        if let TopologyMode::Neighbourhood { depth, .. } = &self.request.mode {
            for hops in [1, 2] {
                bar = bar.child(
                    choice(("depth", hops as usize), *depth == hops, cx)
                        .label(label(t.hops.pick(hops as usize), &[("count", &hops)]))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let TopologyMode::Neighbourhood { depth, .. } = &mut s.request.mode {
                                *depth = hops;
                                s.build(cx)
                            }
                        })),
                );
            }
        } else {
            bar = bar.child(
                choice("unconnected", self.request.scope.show_unconnected, cx)
                    .icon(Icon::new(IconName::GitBranch))
                    .label(t.unconnected.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.request.scope.show_unconnected ^= true;
                        s.build(cx)
                    })),
            );
        }
        bar.child(
            Button::new("map-focus")
                .ghost()
                .icon(Icon::new(if self.browser.hidden {
                    IconName::Minimize2
                } else {
                    IconName::Maximize2
                }))
                .tooltip(t.tools.focus_mode.clone())
                .on_click(cx.listener(|s, _, _, cx| {
                    s.browser.hidden ^= true;
                    cx.notify()
                })),
        )
    }
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let t = &words(cx).desktop.topology;
        let p = palette(cx);
        let motion = self.browser.animate_trace && !cx.reduce_motion();
        let tool = |id: &'static str, icon, text: &String| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .accessibility_label(text.clone())
                .tooltip(text.clone())
        };
        h_flex()
            .absolute()
            .bottom_3()
            .left(px((self.view.0 - 264.) / 2.))
            .p_1()
            .gap_1()
            .bg(p.panel)
            .border_1()
            .border_color(p.node_border)
            .rounded_xl()
            .child(
                tool("core", IconName::Crosshair, &t.focus_core).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.fit(false);
                        cx.notify()
                    },
                )),
            )
            .child(
                tool("fit", IconName::Scan, &t.tools.fit_all).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.fit(true);
                        cx.notify()
                    },
                )),
            )
            .child(div().h_4().w_px().bg(p.border))
            .child(
                tool("zoom-out", IconName::Minus, &t.tools.zoom_out_tip)
                    .on_click(cx.listener(|s, _, _, cx| s.zoom(0.8, cx))),
            )
            .child(
                div()
                    .text_center()
                    .w_12()
                    .text_xs()
                    .child(format!("{:.0}%", self.cam.z * 100.)),
            )
            .child(
                tool("zoom-in", IconName::Plus, &t.tools.zoom_in_tip)
                    .on_click(cx.listener(|s, _, _, cx| s.zoom(1.25, cx))),
            )
            .child(div().h_4().w_px().bg(p.border))
            .child(
                tool(
                    "mini",
                    IconName::Map,
                    if self.browser.overview {
                        &t.tools.hide_map
                    } else {
                        &t.tools.show_map
                    },
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.browser.overview ^= true;
                    cx.notify()
                })),
            )
            .child(
                tool(
                    "play-trace",
                    if motion {
                        IconName::Pause
                    } else {
                        IconName::Play
                    },
                    if cx.reduce_motion() {
                        &t.tools.motion_reduced
                    } else if motion {
                        &t.tools.motion_pause
                    } else {
                        &t.tools.motion_play
                    },
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    if !cx.reduce_motion() {
                        s.browser.animate_trace ^= true;
                        cx.notify()
                    }
                })),
            )
            .child(tool(
                "map-help",
                IconName::CircleQuestionMark,
                &t.tools.help_body,
            ))
    }
    fn overview_map(&self, scene: &Scene, cam: Camera, cx: &Context<Self>) -> Stateful<Div> {
        let p = palette(cx);
        let mini = Camera::fit(scene.layout.nodes.iter().flatten().copied(), 220., 150.);
        let origin = std::rc::Rc::new(std::cell::Cell::new(Point::<Pixels>::default()));
        let pos = origin.clone();
        let go = move |s: &mut Maps, pt: Point<Pixels>, cx: &mut Context<Maps>| {
            let at = pt - pos.get();
            let z = s.cam.z;
            s.cam = Camera {
                x: s.view.0 / 2. - (f32::from(at.x) - mini.x) * z / mini.z,
                y: s.view.1 / 2. - (f32::from(at.y) - mini.y) * z / mini.z,
                z,
            };
            s.start = s.cam;
            s.drag = None;
            cx.notify();
        };
        let click = go.clone();
        let rect = mini.point(-cam.x / cam.z, -cam.y / cam.z);
        div()
            .absolute()
            .bottom_3()
            .right_3()
            .id("minimap")
            .aria_label(words(cx).desktop.topology.tools.minimap.clone())
            .w(px(220.))
            .h(px(150.))
            .bg(p.panel)
            .rounded_lg()
            .border_1()
            .border_color(p.node_border)
            .overflow_hidden()
            .cursor_pointer()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| origin.set(bounds.origin),
                )
                .absolute()
                .size_full(),
            )
            .children(scene.layout.nodes.iter().flatten().map(|n| {
                let pt = mini.point(n.x, n.y);
                div()
                    .absolute()
                    .left(pt.x)
                    .top(pt.y)
                    .w(px((n.w * mini.z).max(2.)))
                    .h(px((n.h * mini.z).max(2.)))
                    .bg(p.secondary.opacity(0.5))
                    .rounded_sm()
            }))
            .child(
                div()
                    .absolute()
                    .left(rect.x)
                    .top(rect.y)
                    .w(px(self.view.0 * mini.z / cam.z))
                    .h(px(self.view.1 * mini.z / cam.z))
                    .bg(p.accent.opacity(0.12))
                    .border_1()
                    .border_color(p.accent),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    click(s, e.position, cx)
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if e.dragging() {
                    cx.stop_propagation();
                    go(s, e.position, cx)
                }
            }))
    }
    pub(super) fn graph(&mut self, win: &Window, cx: &Context<Self>) -> Div {
        self.prepare_directory(cx);
        let p = palette(cx);
        let t = &words(cx).desktop.topology;
        let root = h_flex()
            .flex_1()
            .min_w_0()
            .items_stretch()
            .bg(p.graph_canvas)
            .when(!self.browser.hidden, |v| v.child(self.navigator(cx)));
        let mut main = v_flex().flex_1().min_w_0().child(self.trail(cx));
        if let Some(err) = &self.error {
            main = main.child(
                h_flex()
                    .px_3()
                    .gap_2()
                    .child(div().flex_1().text_color(p.danger).child(err.clone()))
                    .child(
                        Button::new("retry-map")
                            .label(t.retry.clone())
                            .on_click(cx.listener(|s, _, _, cx| s.build(cx))),
                    ),
            );
        }
        let Some(scene) = &self.scene else {
            return root.child(main.child(empty(&t.building, "", cx)));
        };
        let dt = if cx.reduce_motion() {
            1.
        } else {
            (self.since.elapsed().as_secs_f32() / 0.32).min(1.)
        };
        if dt < 1. && !cfg!(test) {
            win.request_animation_frame()
        }
        let mix = |a: f32, b: f32| b + (a - b) * (1. - dt).powi(3);
        let cam = Camera {
            x: mix(self.start.x, self.cam.x),
            y: mix(self.start.y, self.cam.y),
            z: mix(self.start.z, self.cam.z),
        };
        let mut stage = self.viewport(cx).bg(p.graph_canvas).child(
            canvas(
                |_, _, _| (),
                move |bounds, _, win, _| {
                    let mut x = bounds.left() + px(cam.x.rem_euclid(24.));
                    while x < bounds.right() {
                        let mut y = bounds.top() + px(cam.y.rem_euclid(24.));
                        while y < bounds.bottom() {
                            win.paint_quad(gpui_kit::fill(
                                Bounds::new(point(x, y), size(px(1.5), px(1.5))),
                                p.grid,
                            ));
                            y += px(24.)
                        }
                        x += px(24.);
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        let g = &scene.graph;
        let active = self.active.or(self.browser.hover);
        let mut labels = vec![];
        let mut attached = BTreeMap::<&str, usize>::new();
        let mut peers = std::collections::BTreeSet::new();
        for (i, n) in g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| matches!(n.kind.as_str(), "vnet" | "subnet"))
        {
            let Some(tile) = scene.layout.nodes[i] else {
                continue;
            };
            let pt = cam.point(tile.x, tile.y);
            let color = p.kinds[usize::from(n.kind == "vnet")];
            let blank = !g.nodes.iter().any(|m| m.parent_id.as_ref() == Some(&n.id));
            stage = stage.child(
                div()
                    .absolute()
                    .left(pt.x)
                    .top(pt.y)
                    .w(px(tile.w * cam.z))
                    .h(px(tile.h * cam.z))
                    .bg(color.opacity(0.065))
                    .border_1()
                    .border_color(color.opacity(0.8))
                    .rounded_xl(),
            );
            let card = h_flex()
                .id(("network", i))
                .absolute()
                .left(pt.x + px(14.))
                .top(pt.y - px(12.))
                .h_6()
                .gap_2()
                .px_2()
                .rounded_md()
                .bg(p.graph_canvas)
                .text_xs()
                .cursor_pointer()
                .when(n.kind == "vnet", |v| {
                    v.child(Icon::new(IconName::Network).small().text_color(color))
                })
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(n.name.clone()),
                )
                .child(div().text_color(p.secondary).child(n.subtitle.clone()))
                .on_click(cx.listener(move |s, _, w, cx| s.node(i, true, w, cx)));
            if blank
                && n.kind == "vnet"
                && let Some(icon) = &scene.icons[i]
            {
                stage = stage.child(
                    img(icon.clone())
                        .absolute()
                        .left(pt.x + px((tile.w - 44.) * cam.z / 2.))
                        .top(pt.y + px((tile.h - 44.) * cam.z / 2.))
                        .size(px(44. * cam.z))
                        .object_fit(ObjectFit::Contain),
                );
            }
            if cam.z > 0.46 {
                labels.push(card.into_any_element());
            }
        }
        if cam.z > 0.66 && g.level == "group" {
            for (title, kind) in [
                (&t.regions.external, "external"),
                (&t.regions.services, "resource"),
                (&t.regions.unconnected, "shelf"),
            ] {
                let tiles = g
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| match kind {
                        "shelf" => n.zone.as_deref() == Some("unconnected"),
                        "resource" => {
                            n.kind == kind
                                && n.parent_id.is_none()
                                && n.zone.as_deref() == Some("core")
                        }
                        _ => n.kind == kind,
                    })
                    .filter_map(|(i, _)| scene.layout.nodes[i])
                    .collect::<Vec<_>>();
                if let Some(tile) = tiles.iter().min_by(|a, b| a.y.total_cmp(&b.y)) {
                    let pt = cam.point(tile.x + tile.w / 2., tile.y);
                    if pt.y >= px(32.) {
                        labels.push(
                            h_flex()
                                .absolute()
                                .left(pt.x - px(94.))
                                .top(pt.y - px(30.))
                                .w(px(188.))
                                .justify_center()
                                .gap_2()
                                .child(caption(title, cx))
                                .child(count(tiles.len(), cx))
                                .into_any_element(),
                        );
                    }
                }
            }
        }
        for (i, pts) in scene.layout.lines.iter().enumerate() {
            let l = &g.links[i];
            let ids = [l.source_id.as_str(), l.target_id.as_str()];
            for id in ids {
                *attached.entry(id).or_default() += l.count;
            }
            let hot = self.connection.map_or_else(
                || active.is_some_and(|j| ids.contains(&g.nodes[j].id.as_str())),
                |n| n == i,
            );
            let dim = self
                .browser
                .class
                .as_ref()
                .is_some_and(|k| k != &l.kind_class)
                || (!hot && (active.is_some() || self.connection.is_some()));
            if hot {
                peers.extend(ids)
            }
            let color = kind_color(p, &l.kind_class).opacity(if dim {
                0.16
            } else if hot {
                1.
            } else {
                0.83
            });
            let thick = if hot { px(2.5) } else { px(1.5) };
            for (j, seg) in pts.windows(2).enumerate() {
                let a = cam.point(seg[0].x, seg[0].y);
                let b = cam.point(seg[1].x, seg[1].y);
                if a == b {
                    continue;
                }
                let dx = (a.x - b.x).abs();
                let dy = (a.y - b.y).abs();
                stage = stage.child(
                    div()
                        .id(("segment", i * 3 + j))
                        .absolute()
                        .left(a.x.min(b.x) - px(4.))
                        .top(a.y.min(b.y) - px(4.))
                        .w(dx + px(9.))
                        .h(dy + px(9.))
                        .cursor_pointer()
                        .child(
                            div()
                                .absolute()
                                .left(px(4.))
                                .top(px(4.))
                                .w(dx.max(thick))
                                .h(dy.max(thick))
                                .bg(color),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| s.trace(i, cx))),
                );
            }
            let a = cam.point(pts[0].x, pts[0].y);
            let b = cam.point(pts[3].x, pts[3].y);
            stage = stage.child(
                div()
                    .absolute()
                    .left(a.x - px(2.))
                    .top(a.y - px(2.))
                    .size(px(5.))
                    .rounded_full()
                    .bg(color),
            );
            let tail = pts[..3]
                .iter()
                .rev()
                .find(|p| p.x != pts[3].x || p.y != pts[3].y)
                .unwrap_or(&pts[0]);
            let dx = pts[3].x - tail.x;
            let dy = pts[3].y - tail.y;
            let mark = if dx > 0. {
                "▸"
            } else if dx < 0. {
                "◂"
            } else if dy > 0. {
                "▾"
            } else {
                "▴"
            };
            stage = stage.child(
                div()
                    .absolute()
                    .left(
                        b.x - px(if dx > 0. {
                            9.
                        } else if dx < 0. {
                            1.
                        } else {
                            5.
                        }),
                    )
                    .top(
                        b.y - px(if dy > 0. {
                            13.
                        } else if dy < 0. {
                            4.
                        } else {
                            9.
                        }),
                    )
                    .text_color(color)
                    .child(mark),
            );
            if hot && self.browser.animate_trace && !cx.reduce_motion() && !cfg!(test) {
                let path = *pts;
                stage = stage.child(
                    div()
                        .absolute()
                        .size(px(6.))
                        .rounded_full()
                        .bg(color)
                        .with_animation(
                            ("trace-motion", i),
                            Animation::new(std::time::Duration::from_millis(1750)).repeat(),
                            move |v, t| {
                                let lengths = path
                                    .windows(2)
                                    .map(|l| (l[1].x - l[0].x).abs() + (l[1].y - l[0].y).abs());
                                let mut at = t * lengths.clone().sum::<f32>();
                                for (seg, length) in path.windows(2).zip(lengths) {
                                    if at <= length && length > 0. {
                                        let u = at / length;
                                        let pt = cam.point(
                                            seg[0].x + (seg[1].x - seg[0].x) * u,
                                            seg[0].y + (seg[1].y - seg[0].y) * u,
                                        );
                                        return v.left(pt.x - px(3.)).top(pt.y - px(3.));
                                    }
                                    at -= length;
                                }
                                v.opacity(0.)
                            },
                        ),
                );
            }
            if hot {
                let at = cam.point((pts[1].x + pts[2].x) / 2., (pts[1].y + pts[2].y) / 2.);
                labels.push(
                    div()
                        .absolute()
                        .left(at.x - px(56.))
                        .top(at.y - px(12.))
                        .rounded_md()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .bg(p.node)
                        .border_1()
                        .border_color(color)
                        .child(l.label.clone())
                        .into_any_element(),
                );
            }
        }
        for (i, n) in g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !matches!(n.kind.as_str(), "vnet" | "subnet"))
        {
            let Some(tile) = scene.layout.nodes[i] else {
                continue;
            };
            let pt = cam.point(tile.x, tile.y);
            let current = active == Some(i);
            let near = peers.contains(n.id.as_str());
            let service = matches!(n.kind.as_str(), "resource" | "external");
            let border = if current || near {
                p.accent
            } else if n.kind == "external" {
                p.kinds[1]
            } else {
                p.node_border
            };
            let links = attached.get(n.id.as_str()).copied().unwrap_or_default();
            let block = v_flex()
                .id(("node", i))
                .test_support()
                .role(Role::Button)
                .aria_label(n.name.clone())
                .absolute()
                .left(pt.x)
                .top(pt.y)
                .w(px(tile.w * cam.z))
                .h(px(tile.h * cam.z))
                .items_center()
                .cursor_pointer()
                .when(!service, |v| {
                    let tall = n.kind == "resource-group" && tile.h * cam.z >= 86.;
                    let compact = tile.h * cam.z < 30. || tile.w * cam.z < 78.;
                    let edge = (if tall { 36. } else { 27. } * cam.z)
                        .min(tile.h * cam.z * 0.7)
                        .min(tile.w * cam.z * 0.65);
                    v.when(!tall, |v| v.flex_row())
                        .justify_center()
                        .overflow_hidden()
                        .gap_2()
                        .when(!compact, |v| v.px_2())
                        .when_some(scene.icons[i].clone(), |v, icon| {
                            v.child(
                                img(icon)
                                    .flex_none()
                                    .size(px(edge))
                                    .object_fit(ObjectFit::Contain),
                            )
                        })
                        .when(!compact, |v| {
                            let text = v_flex()
                                .min_w_0()
                                .text_xs()
                                .when(tall, |v| v.text_center())
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(n.name.clone()),
                                )
                                .when(tile.h * cam.z >= 43., |copy| {
                                    copy.child(
                                        div()
                                            .truncate()
                                            .text_color(p.secondary)
                                            .child(n.subtitle.clone()),
                                    )
                                });
                            v.child(text).when(n.kind == "subscription", |v| {
                                v.child(
                                    Icon::new(IconName::ChevronRight)
                                        .small()
                                        .text_color(p.secondary),
                                )
                            })
                        })
                        .bg(if current { p.selected } else { p.node })
                        .rounded_lg()
                        .border_1()
                        .border_color(border)
                })
                .when(service, |v| {
                    v.pt(px(2. * cam.z)).child(
                        h_flex()
                            .flex_none()
                            .size(px(68. * cam.z))
                            .justify_center()
                            .rounded(px(15. * cam.z))
                            .border_1()
                            .border_color(border)
                            .bg(if current { p.selected } else { p.node })
                            .when_some(scene.icons[i].clone(), |v, icon| {
                                v.child(
                                    img(icon)
                                        .size(px(42. * cam.z))
                                        .object_fit(ObjectFit::Contain),
                                )
                            }),
                    )
                })
                .when(service && cam.z > 0.54, |v| {
                    v.child(
                        div()
                            .w_full()
                            .mt_1()
                            .text_center()
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(n.name.clone()),
                    )
                })
                .when(service && cam.z > 0.88, |v| {
                    v.child(
                        div()
                            .w_full()
                            .text_center()
                            .truncate()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(n.subtitle.clone()),
                    )
                })
                .on_hover(cx.listener(move |s, inside: &bool, _, cx| {
                    if *inside {
                        s.browser.hover = Some(i)
                    } else if s.browser.hover == Some(i) {
                        s.browser.hover = None
                    }
                    cx.notify()
                }))
                .on_click(cx.listener(move |s, _, w, cx| s.node(i, true, w, cx)));
            stage = stage.child(block);
            if links > 0 && service && cam.z > 0.7 && n.resource_id.is_some() {
                labels.push(
                    h_flex()
                        .id(("reach", i))
                        .absolute()
                        .left(pt.x + px((tile.w / 2. + 19.) * cam.z))
                        .top(pt.y - px(5.))
                        .px_1()
                        .gap_1()
                        .rounded_md()
                        .text_xs()
                        .text_color(p.secondary)
                        .border_1()
                        .border_color(p.node_border)
                        .bg(p.node)
                        .hover(|v| v.text_color(p.accent))
                        .cursor_pointer()
                        .child(Icon::new(IconName::GitBranch).small())
                        .child(links.to_string())
                        .on_click(cx.listener(move |s, _, w, cx| s.node(i, false, w, cx)))
                        .into_any_element(),
                );
            }
        }
        stage = stage
            .children(labels)
            .when(self.browser.overview, |v| {
                v.child(self.overview_map(scene, cam, cx))
            })
            .child(self.toolbar(cx));
        let c = &g.counts;
        let mut rail = h_flex()
            .flex_wrap()
            .px_3()
            .py_1()
            .gap_2()
            .bg(p.panel)
            .border_t_1()
            .border_color(p.border)
            .text_xs()
            .text_color(p.secondary)
            .child(label(
                &t.drawn_caption,
                &[
                    ("drawn", &c.drawn),
                    ("total", &c.total),
                    (
                        "unit",
                        if g.level == "estate" {
                            &t.unit_groups
                        } else {
                            &t.unit_resources
                        },
                    ),
                ],
            ));
        for (key, n) in [
            ("folded", c.folded),
            ("tiles", c.aggregated),
            ("external", c.external),
            ("hidden", c.hidden_by_filter),
        ] {
            if n > 0 {
                rail = rail.child(format!("· {n} {}", t.counts[key]))
            }
        }
        rail = rail
            .child(format!(
                "{} {}{}{} {}",
                c.total_links,
                t.relationship.pick(c.total_links),
                t.drawn_as,
                g.links.len(),
                t.connector.pick(g.links.len())
            ))
            .child(div().flex_1());
        for (i, family) in g.kind_classes.iter().enumerate() {
            let key = family.class.clone();
            rail = rail.child(
                h_flex()
                    .id(("family", i))
                    .cursor_pointer()
                    .gap_1()
                    .p_1()
                    .rounded_md()
                    .when(self.browser.class.as_ref() == Some(&key), |v| {
                        v.bg(p.selected)
                    })
                    .child(div().w_3().h(px(2.)).bg(kind_color(p, &key)))
                    .child(format!("{} {}", t.kind_classes[&key], family.count))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if s.browser.class.as_ref() == Some(&key) {
                            s.browser.class = None
                        } else {
                            s.browser.class = Some(key.clone())
                        }
                        cx.notify()
                    })),
            );
        }
        root.child(main.child(stage).child(rail))
    }
}

pub(in crate::shell) struct BrowserState {
    scroll: ListOffset,
    query: SharedString,
    previous: Vec<TopologyMode>,
    hidden: bool,
    connections: bool,
    overview: bool,
}
impl Browser {
    pub(super) fn state(&self, cx: &App) -> BrowserState {
        BrowserState {
            scroll: self.directory.list.logical_scroll_top(),
            query: self.query.read(cx).value(),
            previous: self.previous.clone(),
            hidden: self.hidden,
            connections: self.connections,
            overview: self.overview,
        }
    }
    pub(super) fn restore(
        &mut self,
        state: BrowserState,
        win: &mut Window,
        cx: &mut Context<Maps>,
    ) {
        self.query
            .update(cx, |s, cx| s.set_value(state.query, win, cx));
        self.directory.restore = Some(state.scroll);
        self.previous = state.previous;
        self.hidden = state.hidden;
        self.connections = state.connections;
        self.overview = state.overview;
    }
}
