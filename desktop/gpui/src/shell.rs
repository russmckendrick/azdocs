mod find;
mod history;
mod iac;
mod maps;
mod navigation;
mod places;
use history::History;
use places::Place;
pub(crate) use tools::has_active_job;
impl Global for Appearance {}
#[cfg(feature = "dev-stats")]
mod pacing;
mod review;
mod tools;
use crate::{
    components::*,
    data::{Estate, Source},
    theme::{Appearance, Words, palette, words},
    *,
};
use explorer::Explorer;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
    prelude::FluentBuilder,
};
use queries::Queries;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route {
    Overview,
    Estate,
    Explore,
    Regions,
    Findings,
    Governance,
    Changes,
    Exports,
    Iac,
    Timeline,
    Collect,
    Queries,
    Websites,
    Settings,
}
/// The views kept by a [`review::Review`], in the order of `Workspace::reviews`.
const REVIEWS: [Route; 4] = [
    Route::Findings,
    Route::Governance,
    Route::Changes,
    Route::Timeline,
];

impl Route {
    fn workspace(self) -> Self {
        match self {
            Self::Explore => Self::Estate,
            _ => self,
        }
    }
    fn review(self) -> Option<usize> {
        REVIEWS.iter().position(|r| *r == self)
    }
    /// Views that change something, so the status bar must not say read-only.
    fn writes(self) -> bool {
        matches!(
            self,
            Self::Exports | Self::Iac | Self::Collect | Self::Websites | Self::Settings
        )
    }
}

struct Workspace {
    _explore: Subscription,
    _inventory_changes: Subscription,
    _query_resource: Subscription,
    estate: Arc<Estate>,
    explorer: Entity<Explorer>,
    queries: Entity<Queries>,
    reviews: [Entity<review::Review>; 4],
    maps: Entity<maps::Maps>,
    iac: Entity<iac::IacWorkspace>,
    tools: Entity<tools::Tools>,
}

pub(crate) struct Shell {
    #[cfg(feature = "dev-stats")]
    pacing: Option<Entity<pacing::Meter>>,
    focus: FocusHandle,
    search: Entity<InputState>,
    sidebar_open: bool,
    finding: bool,
    finder: Entity<InputState>,
    find_cursor: usize,
    find_scroll: UniformListScrollHandle,
    last_database: Option<Source>,
    route: Route,
    /// The view last used in each place, to come back to.
    last: [Route; 6],
    appearance: Appearance,
    history: History,
    activity: Entity<tools::ActivityBar>,
    workspace: Option<Workspace>,
    initial_resource: Option<String>,
    error: Option<String>,
    notice: Option<String>,
    loading: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(source: Source, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let owner: WeakEntity<Self> = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            owner.update(cx, |s, cx| s.can_close(cx)).unwrap_or(true)
        });
        let appearance = if let Some(mode) = cx.try_global::<Appearance>() {
            *mode
        } else if cfg!(test) {
            Appearance::Dark
        } else {
            match std::fs::read_to_string(
                azdocs::config::default_config_path().with_file_name("gpui-theme"),
            )
            .as_deref()
            {
                Ok("light") => Appearance::Light,
                Ok("system") => Appearance::System,
                _ => Appearance::Dark,
            }
        };
        if !cx.has_global::<Appearance>() {
            cx.set_global(appearance);
            appearance.apply(window, cx);
        }
        let placeholder = words(cx).gpui.find_anything.clone();
        let finder = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let search = cx.new(|cx| InputState::new(window, cx));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let subscriptions = vec![
            cx.observe_global_in::<Appearance>(window, |this, _, cx| {
                this.appearance = *cx.global::<Appearance>();
                this.refresh_map_colors(cx);
                cx.notify();
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.appearance == Appearance::System {
                    this.appearance.apply(window, cx);
                    this.refresh_map_colors(cx);
                }
            }),
            cx.subscribe_in(&finder, window, |s, _, ev, win, cx| {
                if s.finding {
                    match ev {
                        InputEvent::Change => {
                            s.find_cursor = 0;
                            s.find_scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => s.open_found(win, cx),
                        _ => {}
                    }
                }
            }),
        ];
        let mut shell = Self {
            #[cfg(feature = "dev-stats")]
            pacing: None,
            focus,
            search,
            sidebar_open: true,
            finding: false,
            finder,
            find_cursor: 0,
            find_scroll: UniformListScrollHandle::new(),
            last_database: None,
            route: Route::Overview,
            last: Place::ALL.map(|place| place.views()[0]),
            appearance,
            history: History::default(),
            activity: tools::ActivityBar::new(cx.weak_entity(), window, cx),
            workspace: None,
            initial_resource: None,
            error: None,
            notice: None,
            loading: None,
            _subscriptions: subscriptions,
        };
        shell.load(source, window, cx);
        shell
    }

    pub(crate) fn start_setup(&mut self) {
        self.route = Route::Settings;
    }

    fn load(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .workspace
            .as_ref()
            .is_some_and(|w| w.tools.read(cx).running())
        {
            self.error = Some(words(cx).gpui.busy.clone());
            cx.notify();
            return;
        }
        if self
            .workspace
            .as_ref()
            .is_some_and(|w| w.tools.read(cx).dirty(cx))
        {
            self.notice = Some(words(cx).desktop.settings.editor["leave_detail"].clone());
            cx.notify();
            return;
        }
        self.error = None;
        let labels = cx.global::<Words>().0.clone();
        // Replacing the foreground task cancels a superseded load, even if
        // its background SQLite read is still completing.
        let job =
            cx.background_spawn(
                async move { crate::work::deep(move || Estate::load(source, &labels)) },
            );
        self.loading = Some(cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.loading = None;
                match result {
                    Ok(estate) => {
                        this.search.update(cx, |s, cx| s.set_value("", window, cx));
                        let owner = cx.weak_entity();
                        let explorer = cx.new(|cx| {
                            Explorer::new(estate.clone(), this.search.clone(), window, cx)
                        });
                        let _explore = cx.subscribe_in(
                            &explorer,
                            window,
                            |s, _, event: &record::Jump, win, cx| s.jump(*event, win, cx),
                        );
                        let maps = cx.new(|c| {
                            maps::Maps::new(
                                estate.clone(),
                                owner.clone(),
                                explorer.clone(),
                                window,
                                c,
                            )
                        });
                        let _inventory_changes = cx.observe(&explorer, |s, _, cx| {
                            if s.route == Route::Estate
                                && let Some(ws) = &s.workspace
                            {
                                ws.maps.update(cx, |m, cx| m.sync_inventory(cx));
                            }
                        });
                        let queries = cx.new(|cx| Queries::new(estate.clone(), window, cx));
                        let _query_resource = cx.subscribe_in(
                            &queries,
                            window,
                            |s, _, event: &queries::QueryResource, win, cx| {
                                s.open_resource(&event.0, win, cx)
                            },
                        );
                        let snap = estate.snapshot();
                        let labels = &words(cx).gpui;
                        window.set_window_title(&azdocs::labels::fill(
                            &labels.window_title,
                            &[
                                ("tenant", &snap.name),
                                ("date", &snap.date),
                                ("title", &labels.title),
                            ],
                        ));
                        if estate.path.is_some() {
                            this.last_database = Some(Source {
                                path: estate.path.clone(),
                                snapshot: Some(snap.id.clone()),
                            });
                        }
                        this.history = History::default();
                        this.finding = false;
                        if this.workspace.is_some() {
                            this.route = Route::Overview;
                        }

                        this.workspace = Some(Workspace {
                            _query_resource,
                            explorer,
                            _explore,
                            reviews: REVIEWS.map(|route| {
                                cx.new(|c| {
                                    review::Review::new(
                                        route,
                                        estate.clone(),
                                        owner.clone(),
                                        window,
                                        c,
                                    )
                                })
                            }),
                            maps,
                            iac: cx.new(|c| iac::IacWorkspace::new(estate.clone(), window, c)),
                            _inventory_changes,
                            tools: cx.new(|c| {
                                tools::Tools::new(
                                    estate.clone(),
                                    owner.clone(),
                                    this.activity.clone(),
                                    window,
                                    c,
                                )
                            }),
                            queries,
                            estate,
                        });
                        if let Some(id) = this.initial_resource.take()
                            && let Some(ws) = &this.workspace
                            && let Some(ix) = ws.estate.row_index(&id)
                        {
                            ws.explorer.update(cx, |s, cx| s.open_row(ix, window, cx));
                        }
                        if this.route == Route::Settings
                            && let Some(ws) = &this.workspace
                            && ws.estate.path.is_none()
                        {
                            ws.tools.update(cx, |t, _| t.start_setup());
                        }
                        this.show(this.route, window, cx);
                        if this.route != Route::Overview
                            && let Some(ws) = &this.workspace
                        {
                            ws.reviews[2].update(cx, |r, cx| r.activate(cx));
                        }
                    }
                    Err(error) => {
                        this.error = Some(format!("{}: {error}", words(cx).gpui.open_failed))
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn refresh_map_colors(&self, cx: &mut Context<Self>) {
        if let Some(ws) = &self.workspace {
            ws.maps.update(cx, |v, cx| v.refresh_colors(cx));
        }
    }
    fn appearance(&mut self, mode: Appearance, window: &mut Window, cx: &mut Context<Self>) {
        mode.apply(window, cx);
        cx.set_global(mode);
        if !cfg!(test) {
            let path = azdocs::config::default_config_path().with_file_name("gpui-theme");
            if let Some(parent) = path.parent()
                && std::fs::create_dir_all(parent).is_ok()
            {
                let _ = std::fs::write(path, mode.key());
            }
        }
        cx.notify();
    }
    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(words(cx).desktop.dialogs.open_database_title.clone().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = selection.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(mut paths))) => {
                    if let Some(path) = paths.pop() {
                        this.load(
                            Source {
                                path: Some(path),
                                snapshot: None,
                            },
                            window,
                            cx,
                        )
                    }
                }
                Ok(Err(error)) => {
                    this.error = Some(error.to_string());
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn workspace_route(&mut self, route: Route, win: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        if route.workspace() == Route::Estate {
            self.estate_view(route, win, cx);
        } else {
            self.show(route, win, cx);
        }
    }

    fn search_inventory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The focused search field leaves the tree even when Resources was already open.
        self.focus.focus(window, cx);
        self.finding = false;
        if self.route != Route::Estate {
            self.change_route(Route::Estate, cx);
            if let Some(ws) = &self.workspace {
                ws.maps
                    .update(cx, |m, cx| m.activate(Route::Estate, window, cx));
            }
        }
    }

    fn estate_view(&mut self, route: Route, win: &mut Window, cx: &mut Context<Self>) {
        if route == self.route {
            self.activate(win, cx);
            return;
        }
        self.change_route(route, cx);
        if let Some(ws) = &self.workspace
            && route == Route::Estate
        {
            ws.maps.update(cx, |m, cx| m.inspect_selection(win, cx));
        }
        self.activate(win, cx);
    }
    fn show(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        // Publishing starts from what was in view, and keeps its scope from then on.
        if route.place() == Place::Publish
            && self.route.place() != Place::Publish
            && let Some(ws) = &self.workspace
        {
            let scope = match self.route {
                Route::Estate => ws.explorer.read(cx).linked_source().scope,
                Route::Explore => ws.maps.read(cx).inventory_target().0,
                _ => explorer::Scope::All,
            };
            ws.tools.update(cx, |t, _| t.set_export_scope(scope));
            ws.iac.update(cx, |v, cx| v.set_scope(scope, cx));
        }
        self.change_route(route, cx);
        self.activate(window, cx);
    }
    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.route;
        self.last[route.place() as usize] = route;
        self.finding = false;
        self.focus.focus(window, cx);
        if let Some(ws) = &self.workspace {
            if let Some(ix) = route.review() {
                ws.reviews[ix].update(cx, |r, cx| r.activate(cx));
            }
            match route {
                Route::Queries => ws.queries.update(cx, |q, cx| q.activate(cx)),
                Route::Estate | Route::Explore | Route::Regions | Route::Overview => {
                    ws.maps.update(cx, |v, cx| v.activate(route, window, cx));
                    if route == Route::Estate {
                        ws.explorer
                            .update(cx, |e, cx| e.focus_selection(window, cx));
                    }
                }
                Route::Settings | Route::Exports | Route::Collect | Route::Websites => {
                    ws.tools.update(cx, |v, cx| v.activate(route, window, cx))
                }
                Route::Iac
                | Route::Findings
                | Route::Governance
                | Route::Changes
                | Route::Timeline => {}
            }
        }
        cx.notify();
    }

    fn open_collection(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Collect, win, cx);
    }
    /// Which queries worked, on the timeline.
    fn show_health(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Timeline, win, cx);
        if let Some(ws) = &self.workspace {
            ws.reviews[3].update(cx, |r, cx| r.show_health(cx));
        }
    }
    fn body(&self, window: &Window, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let body = h_flex().relative().min_h_0().flex_1().items_stretch();
        if let Some(ws) = &self.workspace {
            let compact = !self.sidebar_open || window.viewport_size().width < px(820.);
            let surface = match self.route {
                Route::Queries => ws.queries.clone().into_any_element(),
                Route::Estate | Route::Overview | Route::Explore | Route::Regions => {
                    ws.maps.clone().into_any_element()
                }
                Route::Findings => ws.reviews[0].clone().into_any_element(),
                Route::Governance => ws.reviews[1].clone().into_any_element(),
                Route::Changes => ws.reviews[2].clone().into_any_element(),
                Route::Timeline => ws.reviews[3].clone().into_any_element(),
                Route::Iac => ws.iac.clone().into_any_element(),
                Route::Settings | Route::Exports | Route::Collect | Route::Websites => {
                    ws.tools.clone().into_any_element()
                }
            };
            body.child(self.sidebar(ws, compact, window, cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .children(self.views(ws, window, cx))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .items_stretch()
                                .child(surface),
                        ),
                )
                .when(self.finding, |b| b.child(self.find_panel(ws, cx)))
        } else if self.loading.is_some() {
            body.child(empty(
                &w.desktop.shell.loading_title,
                &w.desktop.shell.loading_detail,
                cx,
            ))
        } else {
            body.child(
                v_flex()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .gap_3()
                    .child(w.desktop.shell.status_none.clone())
                    .child(
                        Button::new("retry")
                            .label(w.desktop.shell.open_database.clone())
                            .on_click(cx.listener(|s, _, win, cx| s.browse(win, cx))),
                    )
                    .child(
                        Button::new("sample")
                            .ghost()
                            .label(w.gpui.demo.clone())
                            .on_click(
                                cx.listener(|s, _, win, cx| s.load(Source::default(), win, cx)),
                            ),
                    ),
            )
        }
    }

    fn status(&self, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let mut bar = h_flex()
            .flex_none()
            .bg(p.navy)
            .text_color(p.muted)
            .h_7()
            .gap_3()
            .px_4()
            .text_xs();
        #[cfg(feature = "dev-stats")]
        if let Some(meter) = &self.pacing
            && meter.read(cx).detailed()
        {
            return bar.justify_center().child(meter.clone());
        }
        if self.loading.is_some() {
            return bar.child(w.desktop.shell.loading_title.clone());
        }
        if let Some(ws) = &self.workspace {
            if ws.estate.path.is_none() {
                bar = bar
                    .child(Icon::new(IconName::Database).small())
                    .child(w.desktop.shell.preview_badge.clone())
                    .child(div().flex_1().truncate().child(w.gpui.setup_source.clone()));
            } else {
                let s = ws.estate.snapshot();
                bar = bar
                    .child(div().size_2().rounded_full().bg(if s.status == "complete" {
                        p.success
                    } else {
                        p.warning
                    }))
                    .child(azdocs::labels::fill(
                        &w.desktop.shell.status_snapshot,
                        &[("status", &s.status)],
                    ))
                    .child(Icon::new(IconName::Database).small())
                    .child(
                        div().truncate().flex_1().child(
                            ws.estate
                                .path
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default(),
                        ),
                    )
                    .when(!self.route.writes(), |b| b.child(w.gpui.read_only.clone()));
            }
        }
        #[cfg(feature = "dev-stats")]
        if let Some(meter) = &self.pacing {
            return bar.child(meter.clone());
        }
        bar
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let root = v_flex();
        #[cfg(feature = "dev-stats")]
        let root = root
            .on_action(cx.listener(|s, _: &CycleStats, win, cx| {
                // The toolkit overlay is fixed over the window controls. Use
                // its profiler data in the existing status bar instead.
                match &s.pacing {
                    None => s.pacing = Some(cx.new(|cx| pacing::Meter::new(win, cx))),
                    Some(meter) if meter.read(cx).detailed() => s.pacing = None,
                    Some(meter) => meter.update(cx, |m, cx| m.expand(cx)),
                }
                cx.notify();
                cx.stop_propagation()
            }))
            .on_action(cx.listener(|s, _: &ResetStats, _, cx| {
                if let Some(meter) = &s.pacing {
                    meter.update(cx, |meter, cx| meter.reset(cx));
                }
                cx.stop_propagation()
            }));
        root.size_full()
            .track_focus(&self.focus)
            .key_context("Azdocs")
            .bg(p.canvas)
            .text_color(p.text)
            .text_size(rems(0.8125))
            .on_action(
                cx.listener(|s, _: &GoBack, w, cx| s.travel(NavigationDirection::Back, 1, w, cx)),
            )
            .on_action(cx.listener(|s, _: &GoForward, w, cx| {
                s.travel(NavigationDirection::Forward, 1, w, cx)
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|s, _, w, cx| s.travel(NavigationDirection::Back, 1, w, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|s, _, w, cx| s.travel(NavigationDirection::Forward, 1, w, cx)),
            )
            .on_action(cx.listener(|s, _: &NewWindow, w, cx| s.new_window(None, w, cx)))
            .on_action(cx.listener(|s, _: &CloseWindow, w, cx| {
                if s.can_close(cx) {
                    w.remove_window()
                }
            }))
            .on_action(cx.listener(|s, _: &OpenData, w, cx| s.browse(w, cx)))
            .on_action(
                cx.listener(|s, _: &ShowOverview, w, cx| s.open_place(Place::Overview, w, cx)),
            )
            .on_action(cx.listener(|s, _: &ShowEstate, w, cx| s.open_place(Place::Estate, w, cx)))
            .on_action(cx.listener(|s, _: &ShowReview, w, cx| s.open_place(Place::Review, w, cx)))
            .on_action(cx.listener(|s, _: &ShowPublish, w, cx| s.open_place(Place::Publish, w, cx)))
            .on_action(
                cx.listener(|s, _: &ShowSnapshots, w, cx| s.open_place(Place::Snapshots, w, cx)),
            )
            .on_action(
                cx.listener(|s, _: &ShowSettings, w, cx| s.open_place(Place::Settings, w, cx)),
            )
            .on_action(cx.listener(|s, _: &NextView, w, cx| s.step_view(1, w, cx)))
            .on_action(cx.listener(|s, _: &PreviousView, w, cx| s.step_view(-1, w, cx)))
            .on_action(cx.listener(|s, _: &SearchResources, w, cx| {
                s.start_find(w, cx);
            }))
            .on_action(cx.listener(|s, _: &ClosePanel, w, cx| {
                if s.finding {
                    s.finding = false;
                    s.focus.focus(w, cx);
                    cx.notify();
                } else if s.route == Route::Queries
                    && s.workspace
                        .as_ref()
                        .is_some_and(|ws| ws.queries.read(cx).has_detail())
                {
                    if let Some(ws) = &s.workspace {
                        ws.queries.update(cx, |q, cx| q.close(cx))
                    }
                } else if s.route == Route::Settings {
                    s.leave_settings(w, cx)
                } else if let Some(ws) = &s.workspace {
                    if let Some(ix) = s.route.review() {
                        ws.reviews[ix].update(cx, |r, cx| r.close(cx));
                    }
                    if s.route == Route::Overview {
                        ws.maps.update(cx, |m, cx| m.close_details(cx));
                    }
                    if s.route == Route::Explore {
                        ws.maps.update(cx, |m, cx| m.clear_trace(cx));
                        return;
                    }
                    if s.route == Route::Estate {
                        ws.explorer.update(cx, |v, cx| v.close(cx));
                    }
                    s.focus.focus(w, cx);
                }
            }))
            .child(self.header(window, cx))
            .when_some(self.error.as_ref(), |root, error| {
                root.child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_2()
                        .items_center()
                        .bg(p.panel)
                        .border_b_1()
                        .border_color(p.line)
                        .text_color(p.danger)
                        .child(Icon::new(IconName::TriangleAlert).small())
                        .child(div().flex_1().child(error.clone()))
                        .child(
                            Button::new("dismiss-error")
                                .ghost()
                                .small()
                                .label(words(cx).desktop.shell.dismiss.clone())
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when_some(self.notice.as_ref(), |v, msg| {
                v.child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_2()
                        .items_center()
                        .bg(p.panel)
                        .border_b_1()
                        .border_color(p.line)
                        .text_color(p.secondary)
                        .child(Icon::new(IconName::Info).small())
                        .child(div().flex_1().child(msg.clone()))
                        .child(
                            Button::new("close-notice")
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.notice = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(self.body(window, cx))
            .child(self.activity.clone())
            .child(self.status(cx))
    }
}

impl Shell {
    fn jump(&mut self, event: record::Jump, win: &mut Window, cx: &mut Context<Self>) {
        use record::Jump;
        let Some(ws) = &self.workspace else { return };
        if let Jump::Finding(i) = event {
            if self.route == Route::Findings {
                self.remember(cx)
            }
            self.show(Route::Findings, win, cx);
            if let Some(ws) = &self.workspace {
                ws.reviews[0].update(cx, |s, cx| s.open_occurrence(i, win, cx));
            }
            return;
        }
        let (Jump::Resource(i) | Jump::Network(i) | Jump::Changes(i)) = event else {
            return;
        };
        let id = ws.estate.rows[i].resource.id.clone();
        if matches!(event, Jump::Resource(_)) {
            self.open_resource(&id, win, cx);
            return;
        }
        let map = matches!(event, Jump::Network(_));
        self.show(if map { Route::Explore } else { Route::Changes }, win, cx);
        if let Some(ws) = &self.workspace {
            if map {
                ws.maps.update(cx, |s, cx| s.inspect_network(id, cx));
            } else {
                ws.reviews[2].update(cx, |s, cx| s.focus_resource_id(id, win, cx));
            }
        }
    }
    fn open_resource(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        if self.route == Route::Estate {
            self.remember(cx)
        }
        if let Some(ws) = &self.workspace
            && let Some(ix) = ws.estate.row_index(id)
        {
            if self.route == Route::Explore {
                ws.maps.update(cx, |m, cx| m.select_linked(ix, cx));
                self.estate_view(Route::Estate, window, cx);
            } else {
                ws.explorer.update(cx, |v, cx| v.open_row(ix, window, cx));
                self.show(Route::Estate, window, cx);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
