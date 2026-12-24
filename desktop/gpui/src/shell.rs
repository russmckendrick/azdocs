mod find;
mod history;
mod iac;
mod maps;
mod navigation;
mod places;
use history::History;
use places::Place;
pub(crate) use tools::{has_active_job, has_unsaved_settings};
impl Global for Appearance {}
#[cfg(feature = "dev-stats")]
mod pacing;
mod review;
mod shelf;
mod timeline;
mod tools;
use crate::glass::Glass;
use crate::{
    components::*,
    data::{Estate, Source},
    theme::{Appearance, GlassOpacity, Words, palette, words},
    updates::{Notice, Updates},
    *,
};
use explorer::Explorer;
use gpui_kit::component::ActiveTheme;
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
    Collected,
    Collect,
    Queries,
    Websites,
    Settings,
}
/// The views kept by a [`review::Review`], in the order of `Workspace::reviews`.
const REVIEWS: [Route; 3] = [Route::Findings, Route::Governance, Route::Changes];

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
    /// Views that change something, so nothing may say read-only while one is open.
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
    reviews: [Entity<review::Review>; 3],
    timeline: Entity<timeline::Timeline>,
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
    /// Behind the sidebar, where the system has it.
    glass: Option<Glass>,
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
            match std::fs::read_to_string(Self::preference("gpui-theme")).as_deref() {
                Ok("light") => Appearance::Light,
                Ok("system") => Appearance::System,
                _ => Appearance::Dark,
            }
        };
        if !cx.has_global::<GlassOpacity>() {
            let stored = if cfg!(test) {
                String::new()
            } else {
                std::fs::read_to_string(Self::preference("gpui-glass")).unwrap_or_default()
            };
            cx.set_global(GlassOpacity::parse(&stored));
        }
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
            cx.observe_global::<GlassOpacity>(|_, cx| cx.notify()),
            cx.observe(&Updates::shared(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&Updates::shared(cx), |s, _, notice: &Notice, cx| {
                // About already says where an update has got to.
                let shown = s.route == Route::Settings
                    && s.workspace
                        .as_ref()
                        .is_some_and(|ws| ws.tools.read(cx).shows_about())
                    && Updates::shared(cx).read(cx).phase.text(cx) == notice.0;
                if !shown {
                    s.tell(notice.0.clone(), cx)
                }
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
                        InputEvent::PressEnter { secondary, .. } => {
                            s.open_found(*secondary, win, cx)
                        }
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
            glass: None,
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

    pub(crate) fn lay_glass(&mut self, window: &Window) {
        self.glass = Glass::attach(window);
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
                            |s, _, event: &queries::Leave, win, cx| {
                                let queries::Leave::Resource { id, map } = event else {
                                    s.show(Route::Collected, win, cx);
                                    return;
                                };
                                let row =
                                    s.workspace.as_ref().and_then(|ws| ws.estate.row_index(id));
                                match row {
                                    Some(ix) if *map => s.show_on_map(ix, win, cx),
                                    _ => s.open_resource(id, win, cx),
                                }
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
                        // The Timeline is where a snapshot is chosen, so choosing
                        // one there must not lead away from it.
                        if this.workspace.is_some()
                            && !matches!(this.route, Route::Timeline | Route::Collected)
                        {
                            this.route = Route::Overview;
                        }
                        let before = this.workspace.as_ref().map(|ws| ws.timeline.clone());
                        let timeline = cx.new(|c| {
                            let before = before.as_ref().map(|v| v.read(c).kept());
                            timeline::Timeline::new(
                                estate.clone(),
                                owner.clone(),
                                before,
                                window,
                                c,
                            )
                        });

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
                            timeline,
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
                        this.error = Some(format!("{}: {error}", words(cx).gpui.open_failed));
                        if let Some(ws) = &this.workspace {
                            ws.timeline.update(cx, |t, cx| t.stay(cx));
                        }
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
        Self::store("gpui-theme", mode.key());
        cx.notify();
    }

    /// Small files beside the configuration, one for each preference.
    fn preference(name: &str) -> std::path::PathBuf {
        azdocs::config::default_config_path().with_file_name(name)
    }

    fn store(name: &str, value: &str) {
        if cfg!(test) {
            return;
        }
        let path = Self::preference(name);
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_ok()
        {
            let _ = std::fs::write(path, value);
        }
    }

    /// Saves the level all windows already show. An empty file is the standard
    /// level, which can then still change with the design.
    fn remember_glass(cx: &App) {
        let level = GlassOpacity::get(cx).0;
        Self::store(
            "gpui-glass",
            &level.map(|v| v.to_string()).unwrap_or_default(),
        );
    }

    /// On unless it was turned off.
    pub(crate) fn looks_for_updates() -> bool {
        !std::fs::read_to_string(Self::preference("gpui-updates")).is_ok_and(|v| v.trim() == "off")
    }
    fn remember_updates(on: bool) {
        Self::store("gpui-updates", if on { "on" } else { "off" });
    }

    fn show_about(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        // About says the same, with a button.
        self.notice = None;
        self.show(Route::Settings, win, cx);
        match &self.workspace {
            Some(ws) => ws.tools.update(cx, |t, cx| t.show_about(win, cx)),
            // Settings needs an open database. An update may be what opens it.
            None => cx.open_url(azdocs::update::RELEASES),
        }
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
            ws.iac.update(cx, |v, _| v.set_scope(scope));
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
                Route::Iac => ws.iac.update(cx, |v, cx| v.activate(cx)),
                Route::Timeline | Route::Collected => ws
                    .timeline
                    .update(cx, |t, cx| t.activate(route == Route::Collected, cx)),
                Route::Findings | Route::Governance | Route::Changes => {}
            }
        }
        cx.notify();
    }

    fn open_collection(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Collect, win, cx);
    }
    /// Which queries worked, with those that did not at the top.
    fn show_health(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Collected, win, cx);
    }
    /// The rows that a query stored, or the summaries of all that was collected.
    fn show_rows(&mut self, query: Option<&str>, win: &mut Window, cx: &mut Context<Self>) {
        if let Some(ws) = &self.workspace {
            ws.queries.update(cx, |q, cx| match query {
                Some(name) => q.open(name, win, cx),
                None => q.open_summaries(cx),
            });
        }
        self.show(Route::Queries, win, cx);
    }
    fn body(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let body = h_flex()
            .relative()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .items_stretch();
        if let Some(ws) = &self.workspace {
            let surface = match self.route {
                Route::Queries => ws.queries.clone().into_any_element(),
                Route::Estate | Route::Overview | Route::Explore | Route::Regions => {
                    ws.maps.clone().into_any_element()
                }
                Route::Findings => ws.reviews[0].clone().into_any_element(),
                Route::Governance => ws.reviews[1].clone().into_any_element(),
                Route::Changes => ws.reviews[2].clone().into_any_element(),
                Route::Timeline | Route::Collected => ws.timeline.clone().into_any_element(),
                Route::Iac => ws.iac.clone().into_any_element(),
                Route::Settings | Route::Exports | Route::Collect | Route::Websites => {
                    ws.tools.clone().into_any_element()
                }
            };
            body.child(surface)
        } else if self.loading.is_some() {
            body.child(empty(
                &w.desktop.shell.loading_title,
                &w.desktop.shell.loading_detail,
                cx,
            ))
        } else {
            body.child(
                empty(&w.desktop.shell.status_none, &w.gpui.setup_source, cx)
                    .child(
                        primary("retry")
                            .mt_2()
                            .label(w.desktop.shell.open_database.clone())
                            .on_click(cx.listener(|s, _, win, cx| s.browse(win, cx))),
                    )
                    .child(
                        plain("sample").label(w.gpui.demo.clone()).on_click(
                            cx.listener(|s, _, win, cx| s.load(Source::default(), win, cx)),
                        ),
                    ),
            )
        }
    }

    /// A message above the workspace that stays until it is dismissed.
    fn banner(&self, icon: IconName, tone: Hsla, text: &str, close: Button, cx: &App) -> Div {
        h_flex()
            .flex_none()
            .mx_3()
            .mt_3()
            .pl_3()
            .pr_1p5()
            .py_1p5()
            .gap_2()
            .rounded(px(10.))
            .bg(palette(cx).panel)
            .border(HAIR)
            .border_color(palette(cx).border)
            .child(Icon::new(icon).small().text_color(tone))
            .child(div().flex_1().min_w_0().child(text.to_owned()))
            .child(close)
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let pane = self.pane(window);
        let focused = self.map_focused(cx);
        if let Some(glass) = &mut self.glass {
            glass.place(pane, cx.theme().mode.is_dark(), window);
        }
        let root = h_flex().items_stretch();
        #[cfg(feature = "dev-stats")]
        let root = root
            .on_action(cx.listener(|s, _: &CycleStats, win, cx| {
                // The toolkit overlay is fixed over the window controls. Use
                // its profiler data in a line under the workspace instead.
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
            // The sidebar is see-through, so nothing may be painted under it.
            .relative()
            .text_color(p.text)
            .text_sm()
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
            .on_action(cx.listener(|s, _: &ShowAbout, w, cx| s.show_about(w, cx)))
            .on_action(cx.listener(|s, _: &CheckForUpdates, w, cx| {
                Updates::shared(cx).update(cx, |u, cx| u.look(true, cx));
                s.show_about(w, cx);
            }))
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
                } else if s.route == Route::Queries {
                    s.show(Route::Collected, w, cx)
                } else if s.route == Route::Settings {
                    s.leave_settings(w, cx)
                } else if s.route == Route::Websites
                    && let Some(ws) = &s.workspace
                    && ws.tools.update(cx, |t, cx| t.close_picture(cx))
                {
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
            .when(!focused, |v| {
                v.child(self.sidebar(self.compact(window), window, cx))
            })
            .child(self.sheet(focused, window, cx))
            .when_some(
                self.workspace.as_ref().filter(|_| self.finding),
                |root, ws| root.child(self.find_panel(ws, cx)),
            )
    }
}

impl Shell {
    /// The map has the whole window.
    fn map_focused(&self, cx: &App) -> bool {
        self.route == Route::Explore
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.maps.read(cx).focused())
    }

    /// Everything beside the sidebar.
    fn sheet(&self, focused: bool, window: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let sheet = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas)
            .when(!focused, |v| v.child(self.header(window, cx)))
            // With no toolbar, a message above would be under the window's buttons.
            .when(focused, |v| v.child(self.body(cx)))
            .when_some(self.error.as_ref(), |v, error| {
                let close = Button::new("dismiss-error")
                    .ghost()
                    .small()
                    .label(words(cx).desktop.shell.dismiss.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.error = None;
                        cx.notify();
                    }));
                v.child(self.banner(IconName::TriangleAlert, p.danger_text, error, close, cx))
            })
            .when_some(self.notice.as_ref(), |v, text| {
                let close = Button::new("close-notice")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::X))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.notice = None;
                        cx.notify();
                    }));
                v.child(self.banner(IconName::Info, p.accent, text, close, cx))
            })
            .when(!focused, |v| v.child(self.body(cx)))
            .child(self.activity.clone());
        #[cfg(feature = "dev-stats")]
        let sheet = sheet.children(self.pacing.clone().map(|meter| {
            h_flex()
                .flex_none()
                .h_6()
                .px_4()
                .justify_end()
                .text_xs()
                .border_t(HAIR)
                .border_color(p.line)
                .child(meter)
        }));
        sheet
    }
}

impl Shell {
    /// A line above the workspace that something worked, or did not.
    fn tell(&mut self, text: String, cx: &mut Context<Self>) {
        self.notice = Some(text);
        cx.notify();
    }
    fn fail(&mut self, text: String, cx: &mut Context<Self>) {
        self.error = Some(text);
        cx.notify();
    }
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
        if let Jump::Map(i) = event {
            self.show_on_map(i, win, cx);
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
    /// Opens the map where this resource is drawn.
    fn show_on_map(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        // Back must return to what was in view, so record that before the map moves.
        self.change_route(Route::Explore, cx);
        if let Some(ws) = &self.workspace {
            ws.maps.update(cx, |m, cx| m.show_resource(ix, cx));
        }
        self.activate(win, cx);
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
