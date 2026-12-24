use super::*;
use crate::theme::Palette;
use azdocs::labels::fill as label;

mod connectors;
mod directory;
pub(super) mod focus;
pub(super) mod layout;
pub(super) mod route;
pub(super) mod subscriptions;

pub(super) struct Browser {
    directory: directory::Directory,
    pub(super) query: Entity<InputState>,
    _changes: Subscription,
    pub(super) icons: BTreeMap<String, Arc<Image>>,
    pub(super) group: Arc<Image>,
    pub(super) subscription: Arc<Image>,
    lanes: Vec<String>,
    hidden: bool,
    pub(super) connections: bool,
    overview: bool,
    options: bool,
    /// Only the map, with everything the choice does not touch faded.
    pub(super) focused: bool,
    animate_trace: bool,
    pub(super) hover: Option<usize>,
    pub(super) class: Option<String>,
    pub(super) inspecting: bool,
    inspect_tab: crate::record::Tab,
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
            subscription: subscription_art(),
            group: crate::components::group_art(),
            lanes: vec![],
            hidden: true,
            connections: false,
            overview: false,
            options: false,
            focused: false,
            animate_trace: true,
            hover: None,
            class: None,
            inspecting: false,
            inspect_tab: crate::record::Tab::Details,
        }
    }
}
pub(super) fn kind_color(p: Palette, family: &str) -> Hsla {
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
/// The middle of the longest run, where a label covers the fewest turns.
fn middle(path: &[Coord]) -> Coord {
    let length = |s: &[Coord]| (s[1].x - s[0].x).abs() + (s[1].y - s[0].y).abs();
    path.windows(2)
        .max_by(|a, b| length(a).total_cmp(&length(b)))
        .map_or_else(
            || path.first().copied().unwrap_or(Coord { x: 0., y: 0. }),
            |s| Coord {
                x: (s[0].x + s[1].x) / 2.,
                y: (s[0].y + s[1].y) / 2.,
            },
        )
}
fn center(tile: Tile) -> (f32, f32) {
    (tile.x + tile.w / 2., tile.y + tile.h / 2.)
}

impl Maps {
    fn remember_map(&mut self, cx: &mut Context<Self>) {
        if let TopologyMode::Estate {
            expanded_subscriptions,
        } = &self.request.mode
        {
            self.browser.lanes.clone_from(expanded_subscriptions);
        }
        if self.route != Route::Explore {
            return;
        }
        let state = self.location(cx);
        let owner = self.owner.clone();
        let explorer = self.explorer.read(cx).history(cx);
        let estate = Arc::downgrade(&self.estate);
        cx.defer(move |cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.route == Route::Explore
                    && s.workspace
                        .as_ref()
                        .is_some_and(|ws| estate.ptr_eq(&Arc::downgrade(&ws.estate)))
                {
                    s.record_map_visit(explorer, state, cx)
                }
            });
        });
    }
    pub(in crate::shell) fn inspect_network(&mut self, id: String, cx: &mut Context<Self>) {
        // Shell navigation has already recorded the originating finding or resource.
        self.request.scope.subscriptions.clear();
        self.linked = Default::default();
        self.linked.row = self.estate.row_index(&id);
        self.request.mode = TopologyMode::Neighbourhood {
            resource_id: id,
            depth: 1,
            kind_classes: vec![],
        };
        self.browser.connections = false;
        self.build(cx);
    }
    pub(in crate::shell) fn navigate(&mut self, mode: TopologyMode, cx: &mut Context<Self>) {
        match mode {
            TopologyMode::Group { group_id } => {
                if let Some(ix) = self.estate.groups.iter().position(|g| g.id == group_id) {
                    self.open_branch(ix, None, cx);
                }
            }
            TopologyMode::Neighbourhood {
                ref resource_id, ..
            } => {
                self.remember_map(cx);
                self.linked.row = self.estate.row_index(resource_id);
                self.request.mode = mode;
                self.browser.connections = false;
                self.build(cx)
            }
            TopologyMode::Estate { .. } => {
                self.remember_map(cx);
                self.navigate_scoped(mode, vec![], cx)
            }
        }
    }

    pub(in crate::shell::maps) fn navigate_scoped(
        &mut self,
        mode: TopologyMode,
        subscriptions: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.linked = linked::Linked::default();
        self.request.mode = mode;
        self.request.scope.subscriptions = subscriptions;
        self.linked.scope = self.filter_scope();
        self.browser.connections = false;
        self.build(cx);
    }

    fn filter_scope(&self) -> explorer::Scope {
        self.request
            .scope
            .subscriptions
            .first()
            .and_then(|id| self.estate.subscriptions.iter().position(|s| &s.id == id))
            .map_or(explorer::Scope::All, explorer::Scope::Subscription)
    }
    pub(super) fn expanded_lanes(&self) -> &[String] {
        match &self.request.mode {
            TopologyMode::Estate {
                expanded_subscriptions,
            } => expanded_subscriptions,
            _ => &self.browser.lanes,
        }
    }

    pub(super) fn open_branch(&mut self, ix: usize, row: Option<usize>, cx: &mut Context<Self>) {
        self.remember_map(cx);
        let id = &self.estate.groups[ix].subscription;
        let mut lanes = self.expanded_lanes().to_vec();
        if !self.request.scope.subscriptions.contains(id) {
            self.request.scope.subscriptions.clear();
        }
        if !lanes.contains(id) {
            lanes.push(id.clone());
        }
        self.request.mode = TopologyMode::Estate {
            expanded_subscriptions: lanes,
        };
        // A direct choice must also reveal a group hidden by the isolated-groups filter.
        if !self.request.scope.show_unconnected
            && (row.is_some()
                || self
                    .scene
                    .as_ref()
                    .and_then(|s| s.group_tile(&self.estate.groups[ix].id))
                    .is_none())
        {
            self.request.scope.show_unconnected = true;
        }
        self.linked.open.insert(ix);
        if self.linked.filtered.is_none() {
            self.linked.scope = explorer::Scope::Group(ix);
        }
        self.linked.row = row;
        self.linked.hide_dock = false;
        self.browser.connections = false;
        self.build(cx);
    }

    fn toggle_group(&mut self, ix: usize, cx: &mut Context<Self>) {
        if !self.linked.open.contains(&ix)
            || !matches!(self.request.mode, TopologyMode::Estate { .. })
        {
            self.open_branch(ix, None, cx);
            return;
        }
        self.remember_map(cx);
        self.linked.open.remove(&ix);
        if self
            .linked
            .row
            .is_some_and(|i| self.estate.rows[i].group == ix)
        {
            self.linked.row = None
        }
        if self.linked.scope == explorer::Scope::Group(ix) {
            self.linked.scope = self.filter_scope()
        }
        self.build(cx);
    }

    pub(super) fn group_index(&self) -> Option<usize> {
        if let Some(ix) = self.linked.row {
            return Some(self.estate.rows[ix].group);
        }
        match self.linked.scope {
            explorer::Scope::Group(ix) if self.linked.open.contains(&ix) => Some(ix),
            _ => None,
        }
    }
    pub(super) fn neighbourhood(&mut self, id: String, cx: &mut Context<Self>) {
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
            if record && let Some(ix) = self.estate.row_index(id) {
                self.select_linked(ix, cx);
            } else if record {
                let owner = self.owner.clone();
                let id = id.clone();
                win.defer(cx, move |win, cx| {
                    let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
                });
            } else {
                self.neighbourhood(id.clone(), cx)
            }
        } else if let Some(group_id) = n.group_id.as_ref().or(match n.group_ids.as_slice() {
            [id] => Some(id),
            _ => None,
        }) {
            if let Some(ix) = self.estate.groups.iter().position(|g| &g.id == group_id) {
                self.toggle_group(ix, cx)
            }
        } else if let Some(lane) = &n.lane
            && n.kind == "subscription"
        {
            let lane = lane.clone();
            self.toggle_lane(&lane, cx);
        } else {
            self.connection = None;
            self.linked.row = None;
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
        self.linked.row = None;
        let endpoints = scene
            .graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.id == link.source_id || n.id == link.target_id)
            .filter_map(|(i, _)| scene.layout.nodes[i]);
        if !endpoints
            .clone()
            .all(|tile| self.cam.contains(tile, self.view))
        {
            self.animate(Camera::fit(endpoints, self.view.0, self.view.1 - 62.));
        }
        self.frame_focus();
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
                    if key == "enter"
                        && let Some(id) = scene.graph.nodes[i].resource_id.clone()
                    {
                        let owner = self.owner.clone();
                        win.defer(cx, move |win, cx| {
                            let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
                        });
                    } else {
                        self.node(i, key == "enter", win, cx)
                    }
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
                    self.linked.row = scene.graph.nodes[i]
                        .resource_id
                        .as_deref()
                        .and_then(|id| self.estate.row_index(id));
                    if let Some(row) = self.linked.row {
                        self.reveal_row(row);
                    }
                    self.connection = None;
                    let (x, y) = center(tile);
                    let z = self.cam.z;
                    let pt = self.cam.point(x, y);
                    if self.browser.focused {
                        self.frame_focus();
                    } else if pt.x < px(70.)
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
        if self.browser.options {
            self.browser.options = false;
            cx.notify();
            return;
        }
        if self.browser.focused {
            self.toggle_focus(cx);
            return;
        }
        if self.connection.is_none() && self.active.is_none() && self.browser.class.is_none() {
            self.browser.hidden = true;
        }
        self.connection = None;
        self.active = None;
        self.linked.row = None;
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
            .w(px(276.))
            .bg(p.sheet)
            .border_r(HAIR)
            .border_color(p.line)
            .child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .child(search("map-search", &b.query, &t.search_objects, cx))
                    .child(picker(
                        plain("filter-sub")
                            .w_full()
                            .child(navigation_label(IconName::KeyRound, &title)),
                        opts,
                        cx.processor(|s, id: Option<String>, win, cx| {
                            s.focus_subscription(id, win, cx);
                            s.sidebar_changed(win, cx)
                        }),
                    ))
                    .child(
                        segments(cx)
                            .w_full()
                            .child(
                                segment("map-tree", !b.connections, cx)
                                    .flex_1()
                                    .px_2()
                                    .icon(Icon::new(IconName::Layers).small())
                                    .label(d.overview.resources.clone())
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.browser.connections = false;
                                        cx.notify()
                                    })),
                            )
                            .child(
                                segment("map-lines", b.connections, cx)
                                    .flex_1()
                                    .px_2()
                                    .icon(Icon::new(IconName::GitBranch).small())
                                    .label(t.connection_list.clone())
                                    .child(tally(n, false, cx))
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.browser.connections = true;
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
                        .px_2p5()
                        .pb_3(),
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
        let mut bar = h_flex()
            .flex_none()
            .px_3()
            .h(px(44.))
            .gap_2()
            .border_b(HAIR)
            .border_color(p.line);
        let mut crumbs = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap_1()
            .text_color(p.secondary);
        crumbs = crumbs.child(
            Button::new("map-scope")
                .ghost()
                .small()
                .icon(Icon::new(IconName::Network))
                .label(d.estate.entire_estate.clone())
                .tooltip(t.map_view.clone())
                .on_click(cx.listener(|s, _, win, cx| s.estate_root(win, cx))),
        );
        let selected = self.group_index();
        let sub = selected
            .map(|i| &self.estate.groups[i].subscription)
            .or_else(|| match self.linked.scope {
                explorer::Scope::Subscription(ix) => Some(&self.estate.subscriptions[ix].id),
                _ => self.request.scope.subscriptions.first(),
            });
        if let Some(sub) = sub.and_then(|id| self.estate.subscriptions.iter().find(|v| &v.id == id))
        {
            let id = sub.id.clone();
            crumbs = crumbs
                .child(Icon::new(IconName::ChevronRight).small())
                .child(
                    Button::new("sub-crumb")
                        .small()
                        .ghost()
                        .label(sub.name.clone())
                        .on_click(cx.listener(move |s, _, win, cx| {
                            s.focus_subscription(Some(id.clone()), win, cx)
                        })),
                );
        }
        if let Some(ix) = selected {
            let name = self.estate.groups[ix].name.clone();
            crumbs = crumbs.child(Icon::new(IconName::ChevronRight).small());
            if matches!(self.request.mode, TopologyMode::Neighbourhood { .. }) {
                crumbs = crumbs.child(
                    Button::new("group-crumb")
                        .small()
                        .ghost()
                        .label(name)
                        .on_click(cx.listener(move |s, _, _, cx| s.open_branch(ix, None, cx))),
                );
            } else {
                crumbs = crumbs.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .text_color(p.text)
                        .child(name),
                );
            }
        }
        bar = bar.child(crumbs);
        if let TopologyMode::Neighbourhood { depth, .. } = &self.request.mode {
            let mut reach = segments(cx);
            for hops in [1, 2] {
                reach = reach.child(
                    segment(("depth", hops as usize), *depth == hops, cx)
                        .label(label(t.hops.pick(hops as usize), &[("count", &hops)]))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let TopologyMode::Neighbourhood { depth, .. } = &mut s.request.mode {
                                *depth = hops;
                                s.build(cx)
                            }
                        })),
                );
            }
            bar = bar.child(reach);
        } else {
            bar = bar.child(
                choice("unconnected", !self.request.scope.show_unconnected, cx)
                    .icon(Icon::new(IconName::GitBranch).small())
                    .label(words(cx).gpui.estate_connected.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.request.scope.show_unconnected ^= true;
                        if !s.request.scope.show_unconnected
                            && let Some(scene) = &s.scene
                        {
                            let hidden = scene
                                .children
                                .keys()
                                .map(|i| &scene.graph.nodes[*i])
                                .filter(|n| n.zone.as_deref() == Some("unconnected"))
                                .filter_map(|n| n.group_id.as_ref())
                                .collect::<std::collections::BTreeSet<_>>();
                            s.linked
                                .open
                                .retain(|&i| !hidden.contains(&s.estate.groups[i].id));
                            s.linked.row = None;
                            if s.group_index().is_none() {
                                s.linked.scope = s.filter_scope()
                            }
                        }
                        s.build(cx)
                    })),
            );
        }
        bar.child(
            plain("focus-mode")
                .icon(Icon::new(IconName::Maximize).small())
                .when(self.view.0 > 760., |v| v.label(t.tools.focus_mode.clone()))
                .accessibility_label(t.tools.focus_mode.clone())
                .tooltip(format!("{} · F", t.tools.focus_mode))
                .on_click(cx.listener(|s, _, _, cx| s.toggle_focus(cx))),
        )
        .child(self.save_menu(Anchor::TopRight, cx))
        .child(
            choice("map-options", self.browser.options, cx)
                .label(words(cx).gpui.map_options.clone())
                .on_click(cx.listener(|s, _, _, cx| {
                    s.browser.options ^= true;
                    cx.notify()
                })),
        )
    }
    pub(super) fn hit_test_connector(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(scene) = &self.scene else { return };
        let local = pos - self.origin;
        let lx = f32::from(local.x);
        let ly = f32::from(local.y);
        let cam = self.cam;
        let mut best: Option<(usize, f32)> = None;
        for (i, pts) in scene.layout.lines.iter().enumerate() {
            if let Some(class) = &self.browser.class
                && scene.graph.links[i].kind_class != *class
            {
                continue;
            }
            let screen: Vec<Point<Pixels>> = pts.iter().map(|c| cam.point(c.x, c.y)).collect();
            for seg in screen.windows(2) {
                let (ax, ay) = (f32::from(seg[0].x), f32::from(seg[0].y));
                let (bx, by) = (f32::from(seg[1].x), f32::from(seg[1].y));
                let min_x = ax.min(bx);
                let max_x = ax.max(bx);
                let min_y = ay.min(by);
                let max_y = ay.max(by);
                let dx = if lx < min_x {
                    min_x - lx
                } else if lx > max_x {
                    lx - max_x
                } else {
                    0.
                };
                let dy = if ly < min_y {
                    min_y - ly
                } else if ly > max_y {
                    ly - max_y
                } else {
                    0.
                };
                let dist = dx.hypot(dy);
                if dist <= 7. && best.is_none_or(|(_, d)| dist < d) {
                    best = Some((i, dist));
                }
            }
        }
        if let Some((hit, _)) = best {
            self.trace(hit, cx);
        }
    }

    fn options_menu(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = &words(cx).desktop.topology;
        let motion = self.browser.animate_trace && !cx.reduce_motion();
        let tool = |id: &'static str, icon, name: &String, tip: &String| {
            row(id, false, cx)
                .w_full()
                .px_2()
                .tooltip(tip.clone())
                .accessibility_label(tip.clone())
                .child(navigation_label(icon, name))
        };
        let overview = if self.browser.overview {
            &t.tools.hide_map
        } else {
            &t.tools.show_map
        };
        let owner = self.owner.clone();
        floating(cx)
            .flex()
            .flex_col()
            .id("view-options-popover")
            .absolute()
            .right_3()
            .top_2()
            .p_1p5()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                tool("mini", IconName::Map, overview, overview).on_click(cx.listener(
                    |s, _, _, cx| {
                        s.browser.overview ^= true;
                        cx.notify()
                    },
                )),
            )
            .child(
                tool(
                    "play-trace",
                    if motion {
                        IconName::Pause
                    } else {
                        IconName::Play
                    },
                    if motion {
                        &t.tools.motion_pause
                    } else {
                        &t.tools.motion_play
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
            .child(
                tool(
                    "map-help",
                    IconName::CircleQuestionMark,
                    &words(cx).desktop.settings.shortcuts,
                    &t.tools.help_body,
                )
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| s.show(Route::Settings, win, cx));
                }),
            )
    }

    fn inline_inspector(&self, ix: usize, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let e = &self.estate;
        let row = &e.rows[ix];
        let owner = self.owner.clone();
        v_flex()
            .w(px(332.))
            .min_w(px(280.))
            .flex_none()
            .bg(p.canvas)
            .border_l(HAIR)
            .border_color(p.line)
            .child(
                h_flex().flex_none().pr_2().h_10().justify_end().child(
                    Button::new("close-map-inspector")
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::X))
                        .accessibility_label(words(cx).desktop.shell.dismiss.clone())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.browser.inspecting = false;
                            cx.notify();
                        })),
                ),
            )
            .child(
                div()
                    .id(("map-inspector-body", ix))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .px_3()
                            .pb_4()
                            .gap_3p5()
                            .child(crate::record::identity(
                                e,
                                ix,
                                &self.browser.icons[&row.resource.azure_type],
                                cx,
                            ))
                            .child(crate::record::tabs(
                                self.browser.inspect_tab,
                                None,
                                cx,
                                cx.processor(|s, tab, _, cx| {
                                    s.browser.inspect_tab = tab;
                                    cx.notify();
                                }),
                            ))
                            .child(crate::record::body(
                                e,
                                ix,
                                self.browser.inspect_tab,
                                cx,
                                move |jump, win, cx| {
                                    let _ = owner.update(cx, |s, cx| s.jump(jump, win, cx));
                                },
                            )),
                    ),
            )
    }

    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let t = &words(cx).desktop.topology;
        let p = palette(cx);
        let g = &words(cx).gpui;
        let scene_is_overview =
            matches!(self.request.mode, TopologyMode::Estate { .. }) && self.linked.open.is_empty();
        let tool = |id: &'static str, icon, text: &String| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .accessibility_label(text.clone())
                .tooltip(text.clone())
        };
        floating(cx)
            .flex()
            .items_center()
            .absolute()
            .bottom_3()
            .right_3()
            .p_1()
            .gap_0p5()
            .rounded_full()
            .when(!scene_is_overview, |v| {
                v.child(
                    tool("core", IconName::Crosshair, &t.focus_core)
                        .label(g.fit_selection.clone())
                        .on_click(cx.listener(|s, _, _, cx| {
                            if let Some(tile) = s.active.and_then(|i| {
                                s.scene.as_ref()?.layout.nodes.get(i).copied().flatten()
                            }) {
                                s.animate(Camera::fit(
                                    std::iter::once(tile),
                                    s.view.0,
                                    (s.view.1 - 62.).max(100.),
                                ))
                            } else {
                                s.fit(false)
                            }
                            cx.notify()
                        })),
                )
            })
            .child(
                tool("fit", IconName::Scan, &t.tools.fit_all)
                    .label(g.fit_canvas.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.fit(true);
                        cx.notify()
                    })),
            )
            .child(div().h_4().w(HAIR).mx_1().bg(p.border))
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
        floating(cx)
            .absolute()
            // Above the zoom controls.
            .bottom(px(60.))
            .right_3()
            .id("minimap")
            .aria_label(words(cx).desktop.topology.tools.minimap.clone())
            .w(px(220.))
            .h(px(150.))
            .rounded(px(12.))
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
    pub(in crate::shell) fn tree_open(&self) -> bool {
        !self.browser.hidden
    }
    pub(in crate::shell) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.browser.hidden ^= true;
        cx.notify()
    }

    pub(super) fn estate_view(&mut self, win: &Window, cx: &Context<Self>) -> Div {
        self.prepare_directory(cx);
        let p = palette(cx);
        let root = h_flex()
            .flex_1()
            .min_w_0()
            .items_stretch()
            .bg(p.graph_canvas)
            .when(!self.browser.hidden && !self.focused(), |v| {
                v.child(self.navigator(cx))
            });
        let content = if self.route == Route::Estate {
            self.explorer.clone().into_any_element()
        } else {
            self.graph(win, cx).into_any_element()
        };
        root.child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_stretch()
                .child(content)
                .with_animation(
                    ("estate-view", self.route as usize),
                    motion(if cx.reduce_motion() { 1 } else { 130 }),
                    |view, t| view.opacity(0.78 + 0.22 * t),
                ),
        )
    }

    fn graph(&self, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let t = &words(cx).desktop.topology;
        let mut main = v_flex().flex_1().min_w_0().child(if self.browser.focused {
            self.focus_bar(cx)
        } else {
            self.trail(cx)
        });
        if let Some(err) = &self.error {
            main = main.child(
                h_flex()
                    .px_3()
                    .gap_2()
                    .child(div().flex_1().text_color(p.danger_text).child(err.clone()))
                    .child(
                        plain("retry-map")
                            .label(t.retry.clone())
                            .on_click(cx.listener(|s, _, _, cx| s.build(cx))),
                    ),
            );
        }
        let Some(scene) = &self.scene else {
            return main
                .track_focus(&self.focus)
                .child(empty(&t.building, "", cx));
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
        let active = self
            .active
            .or(self.browser.hover)
            .filter(|&i| i < g.nodes.len());
        let tracing = active.is_some_and(|i| {
            g.links
                .iter()
                .any(|l| l.source_id == g.nodes[i].id || l.target_id == g.nodes[i].id)
        });
        let lit = self.lit();
        let bright = |i: usize| lit.as_ref().is_none_or(|l| l.nodes[i]);
        let shade = |i: usize| if bright(i) { 1. } else { focus::DIM };
        let mut labels = vec![];
        stage = self.draw_subscriptions(stage, scene, cam, lit.as_ref(), &mut labels, cx);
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
                    .border_color(color.opacity(0.55))
                    .rounded(px(14.))
                    .opacity(shade(i)),
            );
            let card = h_flex()
                .id(("network", i))
                .absolute()
                .opacity(shade(i))
                .left(pt.x + px(5.))
                .top(pt.y - px(10.))
                .max_w(px((tile.w * cam.z - 10.).max(1.)))
                .overflow_hidden()
                .h_6()
                .gap_2()
                .px_2()
                .rounded_full()
                .bg(if active == Some(i) {
                    p.selected
                } else {
                    p.graph_canvas
                })
                .text_xs()
                .cursor_pointer()
                .when(n.kind == "vnet" && tile.w * cam.z > 110., |v| {
                    v.child(Icon::new(IconName::Network).small().text_color(color))
                })
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(n.name.clone()),
                )
                .when(tile.w * cam.z > 205., |v| {
                    v.child(div().text_color(p.secondary).child(n.subtitle.clone()))
                })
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
                        .opacity(shade(i))
                        .size(px(44. * cam.z))
                        .object_fit(ObjectFit::Contain),
                );
            }
            if cam.z > 0.46 {
                labels.push(card.into_any_element());
            }
        }
        let mut lines = Vec::with_capacity(g.links.len());
        let mut short_labels = std::collections::BTreeMap::new();
        for (i, pts) in scene.layout.lines.iter().enumerate() {
            let l = &g.links[i];
            let ids = [l.source_id.as_str(), l.target_id.as_str()];
            for id in ids {
                *attached.entry(id).or_default() += l.count;
            }
            let hot = match &lit {
                Some(lit) => lit.links[i],
                None => self.connection.map_or_else(
                    || active.is_some_and(|j| ids.contains(&g.nodes[j].id.as_str())),
                    |n| n == i,
                ),
            };
            let dim = self
                .browser
                .class
                .as_ref()
                .is_some_and(|k| k != &l.kind_class)
                || (!hot && (tracing || lit.is_some() || self.connection.is_some()));
            if hot {
                peers.extend(ids)
            }
            let color = kind_color(p, &l.kind_class).opacity(if dim && lit.is_some() {
                0.1
            } else if dim {
                0.16
            } else if hot {
                1.
            } else {
                0.83
            });
            let points: Vec<Point<Pixels>> = pts.iter().map(|p| cam.point(p.x, p.y)).collect();
            lines.push(connectors::Connector { points, color, hot });
            if hot && self.browser.animate_trace && !cx.reduce_motion() && !cfg!(test) {
                let path = pts.clone();
                labels.push(
                    div()
                        .absolute()
                        .size(px(6.))
                        .rounded_full()
                        .bg(color)
                        .with_animation(
                            ("trace-motion", i),
                            Animation::new(std::time::Duration::from_millis(1750)).repeat(),
                            move |v, t| {
                                let lengths: Vec<f32> = path
                                    .windows(2)
                                    .map(|l| (l[1].x - l[0].x).abs() + (l[1].y - l[0].y).abs())
                                    .collect();
                                let mut at = t * lengths.iter().sum::<f32>();
                                for (seg, &length) in path.windows(2).zip(&lengths) {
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
                        )
                        .into_any_element(),
                );
            }
            if hot && pts.len() >= 2 {
                // At overview scale a plate can cover both endpoints. Keep
                // the trace readable beside the camera controls instead.
                let first = pts[0];
                let last = *pts.last().expect("pts has >= 2");
                let span = (first.x - last.x).abs() * cam.z;
                if span < 140. || cam.z < 0.7 {
                    short_labels.insert(&l.label, color);
                    continue;
                }
                let at = middle(pts);
                let at = cam.point(at.x, at.y);
                labels.push(
                    div()
                        .absolute()
                        .left(at.x - px(56.))
                        .top(at.y - px(12.))
                        .rounded_full()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .bg(p.node)
                        .border(HAIR)
                        .border_color(color)
                        .child(l.label.clone())
                        .into_any_element(),
                );
            }
        }
        // Paint traces above muted crossings, below all nodes and labels.
        stage = stage.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, win, _| {
                    for line in lines
                        .iter()
                        .filter(|l| !l.hot)
                        .chain(lines.iter().filter(|l| l.hot))
                    {
                        line.paint(bounds.origin, win);
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        for (i, n) in g.nodes.iter().enumerate().filter(|(i, n)| {
            !scene.children.contains_key(i) && !matches!(n.kind.as_str(), "vnet" | "subnet")
        }) {
            let Some(tile) = scene.layout.nodes[i] else {
                continue;
            };
            let pt = cam.point(tile.x, tile.y);
            let w_px = tile.w * cam.z;
            let h_px = tile.h * cam.z;
            let current = active == Some(i);
            let near = peers.contains(n.id.as_str());
            let margin = 120.;
            if !current
                && !near
                && (f32::from(pt.x) + w_px < -margin
                    || f32::from(pt.y) + h_px < -margin
                    || f32::from(pt.x) > self.view.0 + margin
                    || f32::from(pt.y) > self.view.1 + margin)
            {
                continue;
            }
            let service = matches!(n.kind.as_str(), "resource" | "external");
            let border = if current || near {
                p.accent
            } else if n.kind == "external" {
                p.kinds[1]
            } else {
                p.node_border
            };
            // Text keeps its size while the tile shrinks, so a name on two lines
            // needs the room that the second line of a short one would have.
            let detailed = service && cam.z > 0.88 && {
                let name = azdocs::diagram::text::text_width(&n.name, 11.25) as f32 * 1.08;
                name < w_px - 8. || cam.z >= 0.99
            };
            let links = attached.get(n.id.as_str()).copied().unwrap_or_default();
            let node_tip = {
                let mut parts = vec![n.name.clone()];
                if !n.subtitle.is_empty() {
                    parts.push(n.subtitle.clone());
                }
                if n.finding_count > 0 {
                    parts.push(format!(
                        "{} {}",
                        n.finding_count,
                        words(cx).common.plurals.finding.pick(n.finding_count)
                    ));
                }
                parts.join(" · ")
            };
            let block = v_flex()
                .id(("node", i))
                .test_support()
                .role(Role::Button)
                .aria_label(n.name.clone())
                .tooltip(move |win, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(node_tip.clone()).build(win, cx)
                })
                .absolute()
                .left(pt.x)
                .top(pt.y)
                .w(px(w_px))
                .h(px(h_px))
                .opacity(shade(i))
                .items_center()
                .cursor_pointer()
                .when(!service, |v| {
                    let compact = tile.h * cam.z < 30. || tile.w * cam.z < 78.;
                    let edge = (27. * cam.z)
                        .min(tile.h * cam.z * 0.7)
                        .min(tile.w * cam.z * 0.65);
                    v.flex_row()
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
                            v.child(text).when(
                                n.kind == "subscription"
                                    || n.group_id.is_some()
                                    || n.group_ids.len() == 1,
                                |v| {
                                    v.child(
                                        Icon::new(IconName::ChevronRight)
                                            .small()
                                            .text_color(p.secondary),
                                    )
                                },
                            )
                        })
                        .bg(p.node)
                        .rounded(px(10.))
                        .border(if current { px(2.) } else { px(1.) })
                        .border_color(border)
                })
                .when(service, |v| {
                    v.pt(px(2. * cam.z)).child(
                        h_flex()
                            .flex_none()
                            .size(px(68. * cam.z))
                            .justify_center()
                            .rounded(px(15. * cam.z))
                            .border(if current { px(2.) } else { px(1.) })
                            .border_color(border)
                            .bg(p.node)
                            .when_some(scene.icons[i].clone(), |v, icon| {
                                v.child(
                                    img(icon)
                                        .size(px(42. * cam.z))
                                        .object_fit(ObjectFit::Contain),
                                )
                            }),
                    )
                })
                .when(service && cam.z > 0.38, |v| {
                    v.child(
                        div()
                            .w_full()
                            .flex_none()
                            .mt_1()
                            .px_1()
                            .text_center()
                            .whitespace_normal()
                            .line_height(rems(0.95))
                            .max_h(rems(2.))
                            .overflow_hidden()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(n.name.clone()),
                    )
                })
                .when(detailed, |v| {
                    v.child(
                        div()
                            .w_full()
                            .text_center()
                            .truncate()
                            .line_height(rems(0.95))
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
            if !bright(i) {
                continue;
            }
            if n.finding_count > 0 && service && cam.z > 0.55 {
                let sev_color = n
                    .resource_id
                    .as_deref()
                    .and_then(|id| self.estate.row_index(id))
                    .and_then(|rix| {
                        self.estate.rows[rix]
                            .issues
                            .iter()
                            .map(|&fi| self.estate.findings[fi].severity)
                            .min()
                    })
                    .map(|s| severity_ink(s.as_str(), cx))
                    .unwrap_or(p.warning_text);
                labels.push(
                    h_flex()
                        .id(("finding-badge", i))
                        .absolute()
                        .left(pt.x + px((tile.w / 2. - 54.) * cam.z))
                        .top(pt.y - px(6.))
                        .px_1()
                        .gap_0p5()
                        .rounded_full()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(sev_color)
                        .border(HAIR)
                        .border_color(sev_color.opacity(0.5))
                        .bg(p.node)
                        .child(Icon::new(IconName::TriangleAlert).small())
                        .child(n.finding_count.to_string())
                        .into_any_element(),
                );
            }
            if links > 0 && service && cam.z > 0.7 && n.resource_id.is_some() {
                labels.push(
                    h_flex()
                        .id(("reach", i))
                        .absolute()
                        .left(pt.x + px((tile.w / 2. + 24.) * cam.z))
                        .top(pt.y - px(6.))
                        .px_1()
                        .gap_1()
                        .rounded_full()
                        .text_xs()
                        .text_color(p.secondary)
                        .border(HAIR)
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
        if !short_labels.is_empty() {
            labels.push(
                v_flex()
                    .absolute()
                    .left_3()
                    .bottom_3()
                    .gap_1()
                    .when(self.view.0 < 610., |v| v.bottom(rems(3.5)))
                    .children(short_labels.into_iter().map(|(label, color)| {
                        h_flex()
                            .bg(p.node)
                            .rounded_full()
                            .px_2()
                            .py_1()
                            .gap_2()
                            .text_xs()
                            .child(div().size_2().rounded_full().bg(color))
                            .child(label.clone())
                    }))
                    .into_any_element(),
            );
        }
        stage = stage
            .children(labels)
            .when(self.browser.overview, |v| {
                v.child(self.overview_map(scene, cam, cx))
            })
            .when(self.browser.options, |v| v.child(self.options_menu(cx)))
            .child(self.toolbar(cx));
        let c = &g.counts;
        // Singleton group tiles show their own name and open directly.
        let named = g
            .nodes
            .iter()
            .filter(|node| node.group_ids.len() == 1)
            .count();
        let collapsed: usize = g
            .lanes
            .iter()
            .filter(|l| !l.expanded)
            .map(|l| l.group_count)
            .sum();
        let tiles = c.aggregated.saturating_sub(collapsed + named);
        let mut details_parts = vec![format!(
            "{} {}",
            g.links.len(),
            t.connector.pick(g.links.len())
        )];
        for (key, n) in [
            ("folded", c.folded),
            ("collapsed", collapsed),
            ("tiles", tiles),
            ("external", c.external),
            ("hidden", c.hidden_by_filter),
        ] {
            if n > 0 {
                details_parts.push(format!("{n} {}", t.counts[key]));
            }
        }
        let breakdown_tip = details_parts.join(" · ");
        let summary_text = format!(
            "{} · {} {}",
            label(
                &t.drawn_caption,
                &[
                    ("drawn", &(c.drawn + named)),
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
            ),
            c.total_links,
            t.relationship.pick(c.total_links),
        );
        let mut rail = h_flex()
            .flex_wrap()
            .px_4()
            .py_1p5()
            .gap_2()
            .items_center()
            .border_t(HAIR)
            .border_color(p.line)
            .text_xs()
            .text_color(p.secondary)
            .child(
                div()
                    .id("map-accounting-summary")
                    .tooltip(move |win, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(breakdown_tip.clone())
                            .build(win, cx)
                    })
                    .child(summary_text),
            )
            .child(div().flex_1());
        for (i, family) in g.kind_classes.iter().enumerate() {
            let key = family.class.clone();
            let active_class = self.browser.class.as_ref() == Some(&key);
            rail = rail.child(
                h_flex()
                    .id(("family", i))
                    .cursor_pointer()
                    .gap_1()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .when(active_class, |v| v.bg(p.fill).text_color(p.on_fill))
                    .child(div().w_3().h(px(3.)).rounded_full().bg(on_row(
                        active_class,
                        kind_color(p, &key),
                        cx,
                    )))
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
        if self.browser.class.is_some() {
            rail = rail.child(
                Button::new("clear-family")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .accessibility_label(words(cx).gpui.clear_filters.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.browser.class = None;
                        cx.notify();
                    })),
            );
        }
        if collapsed > 0 && g.lanes.iter().all(|lane| !lane.expanded) {
            rail = h_flex()
                .px_4()
                .py_1p5()
                .gap_2()
                .border_t(HAIR)
                .border_color(p.line)
                .text_xs()
                .text_color(p.secondary)
                .child(words(cx).gpui.expand_subscriptions.clone())
                .child(div().flex_1())
                .child(label(
                    t.graph_extra.group_count.pick(collapsed),
                    &[("count", &collapsed)],
                ))
                .child(format!(
                    "· {} {}",
                    c.total_links,
                    t.relationship.pick(c.total_links)
                ));
        }
        let body = main.child(stage).when(!self.browser.focused, |v| {
            v.child(rail).when(self.linked.row.is_some(), |v| {
                v.child(self.selection_panel(self.view.0, cx))
            })
        });
        if self.browser.inspecting
            && !self.browser.focused
            && let Some(ix) = self.linked.row
        {
            h_flex()
                .flex_1()
                .min_w_0()
                .items_stretch()
                .child(body)
                .child(self.inline_inspector(ix, cx))
        } else {
            body
        }
    }
}

pub(in crate::shell) struct BrowserState {
    scroll: ListOffset,
    query: SharedString,
    lanes: Vec<String>,
    hidden: bool,
    connections: bool,
    overview: bool,
}
impl Browser {
    pub(super) fn state(&self, cx: &App) -> BrowserState {
        BrowserState {
            scroll: self.directory.list.logical_scroll_top(),
            query: self.query.read(cx).value(),
            lanes: self.lanes.clone(),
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
        self.lanes = state.lanes;
        self.hidden = state.hidden;
        self.connections = state.connections;
        self.overview = state.overview;
    }
}
