mod linked;
mod location;
mod nested;
mod overview;
pub(super) use location::Location;
mod explore;
mod regions;
use super::*;
use crate::topology::*;
use azdocs::model::azure_values::{Region, region_catalogue};
use serde::Deserialize;
use std::{collections::BTreeMap, time::Instant};

#[derive(Clone, Copy, Deserialize)]
struct Coord {
    x: f32,
    y: f32,
}
#[derive(Clone, Copy, Deserialize)]
struct Tile {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    entry: bool,
}
#[derive(Deserialize)]
struct Layout {
    nodes: Vec<Option<Tile>>,
    lines: Vec<[Coord; 4]>,
}
struct Scene {
    children: nested::Children,
    frames: Vec<explore::subscriptions::SubscriptionFrame>,
    graph: TopologyGraphDto,
    layout: Layout,
    icons: Vec<Option<Arc<Image>>>,
}

impl Scene {
    fn group_tile(&self, id: &str) -> Option<Tile> {
        let i = self.graph.nodes.iter().position(|n| {
            n.group_id.as_deref() == Some(id) || n.group_ids.iter().any(|member| member == id)
        })?;
        self.layout.nodes[i]
    }
}

#[cfg(test)]
fn layout(
    e: &Estate,
    request: TopologyRequest,
    w: &Labels,
    width: f32,
    height: f32,
) -> anyhow::Result<Scene> {
    layout_open(e, request, w, width, height, &Default::default())
}
fn layout_open(
    e: &Estate,
    request: TopologyRequest,
    w: &Labels,
    width: f32,
    height: f32,
    open: &std::collections::BTreeSet<usize>,
) -> anyhow::Result<Scene> {
    anyhow::ensure!(
        request
            .snapshot_id
            .as_ref()
            .is_none_or(|id| id == &e.snapshot().id),
        "{}",
        w.desktop.topology.stale
    );
    let resources: Vec<_> = e.rows.iter().map(|r| r.resource.clone()).collect();
    let counts = e
        .rows
        .iter()
        .map(|r| (r.resource.id.clone(), r.issues.len()))
        .collect();
    let input = TopologyInput {
        subscriptions: &e.source_subs,
        resource_groups: &e.source_groups,
        resources: &resources,
        edges: &e.edges,
        finding_counts: &counts,
        labels: &crate::labels::AppLabels::from(w),
    };
    let mut graph = crate::topology::build(&request, &input);
    let children = nested::expand(&mut graph, &input, &request, e, open);
    let json=serde_json::json!({"graph":graph,"children":children,"viewport":{"width":width,"height":height},"words":w.desktop.topology.graph}).to_string();
    let result = geometry(json)?;
    let layout: Layout = serde_json::from_str(&result)?;
    anyhow::ensure!(
        layout.nodes.iter().all(Option::is_some)
            && layout.nodes.len() == graph.nodes.len()
            && layout.lines.len() == graph.links.len(),
        "{}",
        w.desktop.topology.graph.layout_failed
    );
    let mut icons = BTreeMap::new();
    // Estate nodes describe containers, so the topology DTO intentionally
    // has no Azure resource type for them. Share one image per kind per scene.
    let mut subscription = None;
    let mut group = None;
    let images = graph
        .nodes
        .iter()
        .map(|n| {
            if n.kind == "subscription" {
                return Some(subscription.get_or_insert_with(subscription_art).clone());
            }
            if n.kind == "resource-group" || !n.group_ids.is_empty() {
                return Some(group.get_or_insert_with(group_art).clone());
            }
            n.azure_type.as_ref().map(|kind| {
                icons
                    .entry(kind.clone())
                    .or_insert_with(|| artwork(azdocs::diagram::icons::svg_bytes(kind)))
                    .clone()
            })
        })
        .collect();
    Ok(Scene {
        children,
        frames: explore::subscriptions::frames(e, &mut graph, &layout, w),
        graph,
        layout,
        icons: images,
    })
}

#[derive(Clone, Copy)]
struct Camera {
    x: f32,
    y: f32,
    z: f32,
}
impl Camera {
    fn contains(self, tile: Tile, (width, height): (f32, f32)) -> bool {
        let origin = self.point(tile.x, tile.y);
        origin.x >= px(12.)
            && origin.y >= px(12.)
            && origin.x + px(tile.w * self.z) <= px(width - 12.)
            && origin.y + px(tile.h * self.z) <= px(height - 62.)
    }
    fn point(self, x: f32, y: f32) -> Point<Pixels> {
        point(px(x * self.z + self.x), px(y * self.z + self.y))
    }
    fn fit(tiles: impl Iterator<Item = Tile>, width: f32, height: f32) -> Self {
        let mut a = f32::INFINITY;
        let mut b = a;
        let mut c = -a;
        let mut d = c;
        for n in tiles {
            a = a.min(n.x);
            b = b.min(n.y);
            c = c.max(n.x + n.w);
            d = d.max(n.y + n.h);
        }
        if !a.is_finite() {
            return Self {
                x: 0.,
                y: 0.,
                z: 1.,
            };
        }
        let z = ((width - 60.) / (c - a))
            .min((height - 60.) / (d - b))
            .clamp(0.04, 1.25);
        Self {
            x: (width - (a + c) * z) / 2.,
            y: (height - (b + d) * z) / 2.,
            z,
        }
    }
}

type RegionTypes = BTreeMap<String, Vec<((String, String), usize)>>;
pub(super) struct Maps {
    region_types: RegionTypes,
    unplaced: BTreeMap<String, usize>,
    estate: Arc<Estate>,
    owner: WeakEntity<Shell>,
    route: Route,
    scene: Option<Scene>,
    revision: u64,
    explorer: Entity<Explorer>,
    browser: explore::Browser,
    linked: linked::Linked,
    brief: overview::State,
    snapshot_details: bool,
    pending: Option<Task<()>>,
    error: Option<String>,
    request: TopologyRequest,
    active: Option<usize>,
    connection: Option<usize>,
    cam: Camera,
    start: Camera,
    since: Instant,
    drag: Option<Point<Pixels>>,
    focus: FocusHandle,
    view: (f32, f32),
    sky: [Arc<Image>; 2],
    flight: Option<regions::Flight>,
    hovered: Option<&'static str>,
    globe: bool,
    lon: f32,
    lat: f32,
    zoom: f32,
    offset: Point<Pixels>,
    region: Option<String>,
    all_regions: bool,
    regions: Vec<(&'static Region, usize)>,
    land: Arc<Vec<Vec<f32>>>,
    search: Entity<InputState>,
    _search: Subscription,
}
impl Maps {
    pub(super) fn new(
        estate: Arc<Estate>,
        owner: WeakEntity<Shell>,
        explorer: Entity<Explorer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hint = words(cx).desktop.regions.search.clone();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let changed = cx.observe(&search, |_, _, cx| cx.notify());
        let mut counts = BTreeMap::new();
        let mut unplaced = BTreeMap::new();
        let mut by_type = BTreeMap::<String, BTreeMap<(&str, &str), usize>>::new();
        for row in &estate.rows {
            let key = row
                .resource
                .location
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if region_catalogue().contains_key(&key) {
                *counts.entry(key.clone()).or_insert(0usize) += 1;
                *by_type
                    .entry(key)
                    .or_default()
                    .entry((&row.kind, &row.resource.azure_type))
                    .or_default() += 1;
            } else {
                *unplaced.entry(row.location.clone()).or_default() += 1;
            }
        }
        let region_types = by_type
            .into_iter()
            .map(|(name, types)| {
                let mut rows = types
                    .into_iter()
                    .map(|((kind, azure), n)| ((kind.to_owned(), azure.to_owned()), n))
                    .collect::<Vec<_>>();
                rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                (name, rows)
            })
            .collect();
        let mut regions: Vec<_> = region_catalogue()
            .iter()
            .map(|(k, r)| (r, counts.get(k).copied().unwrap_or(0)))
            .collect();
        regions.sort_by_key(|(r, n)| (std::cmp::Reverse(*n), &r.display_name));
        let selected = regions.first().filter(|(_, n)| *n > 0).map(|(r, _)| *r);
        let (lon, lat) = regions::home(selected);
        let browser = explore::Browser::new(&estate, window, cx);
        // Small estates can show the whole directory immediately. Large
        // estates start at subscriptions, with every branch available.
        let mode = TopologyMode::Estate {
            expanded_subscriptions: if estate.groups.len() <= 12 && estate.subscriptions.len() <= 4
            {
                estate.subscriptions.iter().map(|s| s.id.clone()).collect()
            } else {
                vec![]
            },
        };
        let cam = Camera {
            x: 0.,
            y: 0.,
            z: 1.,
        };
        Self {
            estate,
            region_types,
            unplaced,
            owner,
            route: Route::Overview,
            scene: None,
            revision: 0,
            browser,
            explorer,
            linked: Default::default(),
            brief: Default::default(),
            snapshot_details: false,
            pending: None,
            error: None,
            request: TopologyRequest {
                mode,
                snapshot_id: None,
                scope: TopologyScope::default(),
            },
            active: None,
            connection: None,
            cam,
            start: cam,
            since: Instant::now(),
            drag: None,
            focus: cx.focus_handle(),
            view: (900., 600.),
            globe: true,
            sky: [false, true].map(|rim| regions::atmosphere(palette(cx), rim)),
            flight: None,
            hovered: None,
            lon,
            lat,
            zoom: 1.,
            offset: Point::default(),
            all_regions: false,
            region: selected.map(|r| r.name.clone()),
            regions,
            land: Arc::new(
                serde_json::from_str(include_str!("../../../../data/land_outline.json"))
                    .expect("built-in land rings tested by world_map"),
            ),
            search,
            _search: changed,
        }
    }
    pub(super) fn activate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        self.route = route;
        if route == Route::Overview {
            self.snapshot_details = false;
            self.prepare_overview(cx);
        }
        if matches!(route, Route::Explore | Route::Regions) {
            self.focus.focus(window, cx);
        }
        if route == Route::Estate {
            self.sync_inventory(cx);
        }
        if route.workspace() == Route::Estate && self.scene.is_none() && self.pending.is_none() {
            self.build(cx);
        }
        cx.notify();
    }
    pub(super) fn refresh_colors(&mut self, cx: &mut Context<Self>) {
        self.sky = [false, true].map(|rim| regions::atmosphere(palette(cx), rim));
    }
    fn build(&mut self, cx: &mut Context<Self>) {
        self.build_with_trace(None, cx)
    }
    fn build_with_trace(&mut self, trace: Option<location::Trace>, cx: &mut Context<Self>) {
        self.revision += 1;
        let e = self.estate.clone();
        let req = self.request.clone();
        let w = cx.global::<Words>().0.clone();
        let (width, height) = self.view;
        self.error = None;
        self.browser.hover = None;
        self.browser.class = None;
        self.active = None;
        self.connection = None;
        let open = self.linked.open.clone();
        let job =
            cx.background_spawn(async move { layout_open(&e, req, &w, width, height, &open) });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.pending = None;
                match result {
                    Ok(scene) => {
                        // Anchor a changing group at its previous screen position
                        // so the camera settles from the tile that was opened.
                        if s.route == Route::Explore
                            && trace.is_none()
                            && let Some(ix) = s.group_index()
                            && let Some(id) = s.estate.groups.get(ix).map(|g| &g.id)
                            && let Some(old) = s.scene.as_ref().and_then(|prev| prev.group_tile(id))
                            && let Some(new) = scene.group_tile(id)
                        {
                            s.cam.x += (old.x + old.w / 2. - new.x - new.w / 2.) * s.cam.z;
                            s.cam.y += (old.y - new.y) * s.cam.z;
                        }
                        let first = s.scene.is_none();
                        s.scene = Some(scene);
                        if let Some(trace) = trace {
                            s.restore_trace(trace)
                        } else {
                            s.fit(false);
                            s.restore_linked_selection(cx);
                            // There is no previous drawing to animate from on initial load.
                            if first {
                                s.start = s.cam;
                            }
                        }
                    }
                    Err(err) => s.error = Some(err.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn animate(&mut self, to: Camera) {
        self.start = self.cam;
        self.cam = to;
        self.since = Instant::now();
    }
    fn fit(&mut self, all: bool) {
        if let Some(scene) = &self.scene {
            let tiles = &scene.layout.nodes;
            let has_entry = tiles.iter().flatten().any(|n| n.entry);
            let mut target = Camera::fit(
                tiles
                    .iter()
                    .flatten()
                    .filter(|n| all || !has_entry || n.entry)
                    .copied()
                    .chain(scene.frames.iter().map(|f| f.bounds)),
                self.view.0,
                (self.view.1 - 62.).max(100.),
            );
            // Keep a large estate readable on drill-down. Explicit Fit all
            // still includes every sibling, regardless of zoom.
            if !all
                && target.z < 0.5
                && let Some(ix) = self.group_index()
                && let Some(mut tile) = scene.group_tile(&self.estate.groups[ix].id)
            {
                tile.y -= 62.;
                tile.h += 80.;
                target = Camera::fit(
                    std::iter::once(tile),
                    self.view.0,
                    (self.view.1 - 62.).max(100.),
                );
            }
            self.animate(target);
        }
    }
    fn zoom(&mut self, m: f32, cx: &mut Context<Self>) {
        if self.route == Route::Explore {
            let c = self.cam;
            let z = (c.z * m).clamp(0.03, 3.);
            let (w, h) = self.view;
            self.animate(Camera {
                x: w / 2. + (c.x - w / 2.) * z / c.z,
                y: h / 2. + (c.y - h / 2.) * z / c.z,
                z,
            });
        } else {
            self.zoom_map(m, cx);
        }
        cx.notify();
    }
    fn pan(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        if self.route == Route::Explore {
            self.cam.x += dx;
            self.cam.y += dy;
            self.start = self.cam;
        } else if self.globe {
            self.flight = None;
            let unit = 180. / (std::f32::consts::PI * self.radius().max(1.));
            self.lon -= dx * unit;
            self.lat = (self.lat + dy * unit).clamp(-90., 90.);
        } else {
            self.flight = None;
            self.offset += point(px(dx), px(dy));
        }
        cx.notify();
    }
    fn viewport(&self, cx: &Context<Self>) -> Stateful<Div> {
        let owner = cx.weak_entity();
        let previous = self.view;
        let surface = div()
            .id("map-surface")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, cx| {
                        let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        if size == previous {
                            return;
                        }
                        let owner = owner.clone();
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |s, cx| {
                                if s.view != size {
                                    let resized =
                                        s.view.0 != size.0 || (s.view.1 - size.1).abs() > 68.;
                                    s.view = size;
                                    if resized && s.route == Route::Explore {
                                        s.fit(false);
                                    }
                                    cx.notify();
                                }
                            });
                        });
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            );
        // Scrolling the dashboard over its map must leave the Regions camera alone.
        if self.route == Route::Overview {
            return surface;
        }
        surface
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.focus.focus(w, cx);
                    s.drag = Some(e.position);
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if e.dragging() {
                    if let Some(prev) = s.drag.replace(e.position) {
                        let d = e.position - prev;
                        s.pan(d.x.into(), d.y.into(), cx);
                    }
                } else {
                    s.drag = None;
                }
            }))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                s.zoom(
                    (f32::from(e.delta.pixel_delta(px(16.)).y) * 0.002).exp(),
                    cx,
                )
            }))
            .on_key_down(cx.listener(
                |s, e: &KeyDownEvent, win, cx| match e.keystroke.key.as_str() {
                    key if s.route == Route::Explore && s.graph_key(key, win, cx) => {}
                    "0" => {
                        s.recenter(true, cx);
                        cx.notify();
                    }
                    "left" => s.pan(32., 0., cx),
                    "right" => s.pan(-32., 0., cx),
                    "up" => s.pan(0., 32., cx),
                    "down" => s.pan(0., -32., cx),
                    "+" | "=" => s.zoom(1.2, cx),
                    "-" => s.zoom(1. / 1.2, cx),
                    _ => {}
                },
            ))
    }
    fn dashboard(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let p = palette(cx);
        let e = &self.estate;
        let totals = [
            (&w.common.columns.resources, e.rows.len(), Route::Estate),
            (
                &w.common.columns.findings,
                e.findings.len(),
                Route::Findings,
            ),
            (
                &w.common.columns.tagged,
                e.rows.iter().filter(|r| r.tagged()).count(),
                Route::Governance,
            ),
            (&d.overview.relationships, e.edges.len(), Route::Explore),
        ];
        let card = || {
            v_flex()
                .p_4()
                .gap_3()
                .rounded_xl()
                .bg(p.panel)
                .border_1()
                .border_color(p.border)
        };
        let mut side = v_flex().gap_4().w(relative(0.3));
        let mut subs = card().child(caption(&w.common.columns.subscriptions, cx));
        for (ix, sub) in e.subscriptions.iter().enumerate() {
            let owner = self.owner.clone();
            subs = subs.child(
                choice(("jump", ix), false, cx)
                    .w_full()
                    .h_auto()
                    .py_2()
                    .child(
                        v_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(div().flex_1().truncate().child(sub.name.clone()))
                                    .child(count(sub.count, cx)),
                            )
                            .child(meter(
                                sub.count as f32 / e.rows.len().max(1) as f32,
                                p.accent,
                                cx,
                            )),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.search.update(cx, |i, cx| i.set_value("", window, cx));
                            if let Some(ws) = &s.workspace {
                                ws.explorer.update(cx, |v, cx| v.jump(ix, window, cx));
                            }
                            s.show(Route::Estate, window, cx);
                        });
                    }),
            );
        }
        let mut issues = card().child(caption(&d.overview.attention, cx));
        for f in e.findings.iter().take(4) {
            issues = issues.child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(if f.severity.as_str() == "high" {
                                p.danger
                            } else {
                                p.warning
                            })
                            .child(w.common.severity.get(f.severity.as_str()).label.clone()),
                    )
                    .child(f.title.clone()),
            );
        }
        issues = issues.child(
            Button::new("all-findings")
                .ghost()
                .label(d.overview.review_all.clone())
                .on_click(|_, win, cx| win.dispatch_action(Box::new(ShowFindings), cx)),
        );
        side = side.child(subs).child(issues);
        let mut centre = v_flex().flex_1().min_w_0().gap_4();
        centre = centre.child(
            card()
                .h(rems(20.))
                .child(
                    h_flex()
                        .justify_between()
                        .child(caption(&d.nav.regions, cx))
                        .child(
                            Button::new("to-regions")
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::ArrowRight))
                                .on_click(|_, win, cx| {
                                    win.dispatch_action(Box::new(ShowRegions), cx)
                                }),
                        ),
                )
                .child(self.world(false, cx)),
        );
        let mut groups = card().child(caption(&d.overview.resource_groups, cx));
        for (ix, g) in e.groups.iter().enumerate() {
            let owner = self.owner.clone();
            groups = groups.child(
                choice(("snapshot-group", ix), false, cx)
                    .w_full()
                    .h(rems(4.))
                    .child(
                        h_flex()
                            .gap_4()
                            .w_full()
                            .child(div().w(relative(0.28)).truncate().child(g.name.clone()))
                            .child(
                                h_flex().gap_1().flex_1().items_end().children(
                                    g.members
                                        .chunks(g.members.len().div_ceil(20).max(1))
                                        .enumerate()
                                        .map(|(j, rows)| {
                                            let color = if rows
                                                .iter()
                                                .any(|&i| !e.rows[i].issues.is_empty())
                                            {
                                                p.warning
                                            } else if rows.iter().any(|&i| !e.rows[i].tagged()) {
                                                p.secondary
                                            } else {
                                                p.accent
                                            };
                                            let batch = rows.len();
                                            div().w_4().rounded_sm().bg(color).with_animation(
                                                ("group-share", j),
                                                Animation::new(std::time::Duration::from_millis(
                                                    440,
                                                )),
                                                move |v, t| {
                                                    v.h(px(
                                                        4. + (batch as f32).sqrt().min(4.) * 8. * t
                                                    ))
                                                },
                                            )
                                        }),
                                ),
                            )
                            .child(count(g.members.len(), cx)),
                    )
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| s.open_group(ix, win, cx));
                    }),
            );
        }
        centre = centre.child(groups);
        v_flex().flex_1().min_w_0().child(
            div().id("dashboard").flex_1().overflow_y_scrollbar().child(
                v_flex()
                    .p_5()
                    .gap_4()
                    .child(h_flex().gap_4().children(totals.map(|(label, n, route)| {
                        let owner = self.owner.clone();
                        card()
                            .flex_1()
                            .child(caption(label, cx))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(FontWeight::BOLD)
                                            .child(n.to_string()),
                                    )
                                    .child(Icon::new(IconName::ArrowRight).text_color(p.accent)),
                            )
                            .id(("metric", route as usize))
                            .hover(|v| v.bg(p.hover))
                            .cursor_pointer()
                            .on_click(move |_, win, cx| {
                                let _ = owner.update(cx, |s, cx| s.show(route, win, cx));
                            })
                    })))
                    .child(h_flex().items_start().gap_4().child(centre).child(side)),
            ),
        )
    }
}
impl Render for Maps {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance(win, cx);
        match self.route {
            Route::Estate | Route::Explore => self.estate_view(win, cx),
            Route::Regions => self.regions_view(cx),
            _ => self.overview(win, cx),
        }
    }
}

#[core::prelude::v1::test]
fn unit_estate_tiles_have_artwork_when_subscriptions_expand() {
    let labels = Labels::builtin().unwrap();
    let estate = Estate::load(Source::default(), &labels).unwrap();
    let mut kinds = std::collections::BTreeSet::new();
    for expanded_subscriptions in [
        vec![],
        estate.subscriptions.iter().map(|s| s.id.clone()).collect(),
    ] {
        let scene = layout(
            &estate,
            TopologyRequest {
                mode: TopologyMode::Estate {
                    expanded_subscriptions,
                },
                snapshot_id: None,
                scope: TopologyScope::default(),
            },
            &labels,
            900.,
            640.,
        )
        .unwrap();
        for (i, node) in scene.graph.nodes.iter().enumerate() {
            kinds.insert(node.kind.clone());
            assert!(scene.icons[i].is_some(), "missing artwork for {}", node.id);
        }
    }
    assert_eq!(
        kinds,
        ["subscription", "aggregate", "resource-group"]
            .map(String::from)
            .into()
    );
}

#[core::prelude::v1::test]
fn unit_native_layout_assigns_every_map_node_and_connector() {
    let w = Labels::builtin().unwrap();
    let e = Estate::load(Source::default(), &w).unwrap();
    for mode in [
        TopologyMode::Estate {
            expanded_subscriptions: vec![],
        },
        TopologyMode::Group {
            group_id: e.groups[0].id.clone(),
        },
        TopologyMode::Neighbourhood {
            resource_id: e.rows[0].resource.id.clone(),
            depth: 2,
            kind_classes: vec![],
        },
    ] {
        let scene = layout(
            &e,
            TopologyRequest {
                mode,
                snapshot_id: None,
                scope: TopologyScope::default(),
            },
            &w,
            900.,
            640.,
        )
        .unwrap();
        assert_eq!(
            scene.graph.nodes.len(),
            scene.layout.nodes.iter().flatten().count()
        );
        for line in scene.layout.lines {
            for pair in line.windows(2) {
                assert!(pair[0].x == pair[1].x || pair[0].y == pair[1].y);
            }
        }
    }
}

fn geometry(json: String) -> anyhow::Result<String> {
    // A pure in-memory geometry function with no file, module or network bindings.
    let runtime = rquickjs::Runtime::new()?;
    let context = rquickjs::Context::full(&runtime)?;
    let result = context
        .with(|ctx| {
            use rquickjs::CatchResultExt;
            ctx.eval::<rquickjs::Object, _>(concat!(
                include_str!("../../assets/layout.bundle.js"),
                "\nAzLayout"
            ))
            .and_then(|o| o.get::<_, rquickjs::Function>("plan"))
            .and_then(|plan| plan.call::<_, String>((json,)))
            .catch(&ctx)
            .map_err(|e| e.to_string())
        })
        .map_err(|err| anyhow::anyhow!("{err}"))?;
    Ok(result)
}

#[core::prelude::v1::test]
fn unit_demo_keeps_subnet_placement_and_external_ports_in_application_group() {
    let w = Labels::builtin().unwrap();
    let estate = Estate::load(Source::default(), &w).unwrap();
    let group = estate.groups.iter().find(|g| g.name == "rg-app").unwrap();
    let scene = layout(
        &estate,
        TopologyRequest {
            snapshot_id: None,
            mode: TopologyMode::Group {
                group_id: group.id.clone(),
            },
            scope: Default::default(),
        },
        &w,
        1084.,
        660.,
    )
    .unwrap();
    let nodes = &scene.graph.nodes;
    let subnet = nodes.iter().find(|n| n.name == "snet-app").unwrap();
    for name in ["pe-sql", "vm-app-01"] {
        assert_eq!(
            nodes
                .iter()
                .find(|n| n.name == name)
                .unwrap()
                .parent_id
                .as_ref(),
            Some(&subnet.id)
        );
    }
    let (i, external) = nodes
        .iter()
        .enumerate()
        .find(|(_, n)| n.name == "vnet-hub")
        .unwrap();
    let tile = scene.layout.nodes[i].unwrap();
    let (edge, _) = scene
        .graph
        .links
        .iter()
        .enumerate()
        .find(|(_, l)| l.source_id == external.id)
        .unwrap();
    let end = scene.layout.lines[edge][0];
    assert!((end.x - tile.x - tile.w / 2. - 34.).abs() < 0.1);
}
