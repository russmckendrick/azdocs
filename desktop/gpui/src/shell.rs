mod history;
mod maps;
use history::History;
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
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, InputState},
        popover::Popover,
        v_flex,
    },
    prelude::FluentBuilder,
};
use queries::Queries;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route {
    Overview,
    Estate,
    Queries,
    Findings,
    Governance,
    Changes,
    Explore,
    Regions,
    Exports,
    Settings,
}
const ROUTES: [Route; 10] = [
    Route::Overview,
    Route::Estate,
    Route::Explore,
    Route::Regions,
    Route::Findings,
    Route::Governance,
    Route::Changes,
    Route::Exports,
    Route::Queries,
    Route::Settings,
];

impl Route {
    fn review_column(self) -> bool {
        matches!(
            self,
            Self::Findings | Self::Governance | Self::Changes | Self::Exports | Self::Settings
        )
    }

    fn item(self, cx: &App) -> (&str, &str, IconName) {
        let w = words(cx);
        let n = &w.desktop.nav;
        match self {
            Self::Overview => (&n.overview, &w.gpui.summary_hint, IconName::LayoutDashboard),
            Self::Estate => (&n.estate, &w.gpui.estate_hint, IconName::Layers),
            Self::Findings => (&n.findings, &n.hints.findings, IconName::TriangleAlert),
            Self::Governance => (&n.governance, &n.hints.governance, IconName::Tags),
            Self::Changes => (&n.history, &n.hints.history, IconName::Clock),
            Self::Explore => (&n.topology, &n.hints.topology, IconName::Network),
            Self::Regions => (&n.regions, &n.hints.regions, IconName::Globe),
            Self::Exports => (&n.exports, &n.hints.exports, IconName::Download),
            Self::Settings => (
                &n.settings,
                &w.desktop.settings.appearance,
                IconName::Settings,
            ),
            Self::Queries => (&n.inventory, &w.gpui.query_hint, IconName::Database),
        }
    }
}

struct Workspace {
    _explore: Subscription,
    _query_resource: Subscription,
    estate: Arc<Estate>,
    explorer: Entity<Explorer>,
    queries: Entity<Queries>,
    reviews: [Entity<review::Review>; 3],
    maps: Entity<maps::Maps>,
    tools: Entity<tools::Tools>,
}

pub(crate) struct Shell {
    #[cfg(feature = "dev-stats")]
    pacing: Option<Entity<pacing::Meter>>,
    focus: FocusHandle,
    trigger: FocusHandle,
    command: Entity<InputState>,
    cursor: Option<Route>,
    search: Entity<InputState>,
    open: bool,
    pinned: bool,
    route: Route,
    appearance: Appearance,
    history: History,
    activity: Entity<tools::ActivityBar>,
    workspace: Option<Workspace>,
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
        let placeholder = words(cx).desktop.shell.search_placeholder.clone();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let hint = words(cx).desktop.nav.find_workspace.clone();
        let command = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&command, window, |s, _, event, win, cx| {
                if !s.open {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        s.cursor = if s.command.read(cx).value().is_empty() {
                            None
                        } else {
                            s.matches(cx).first().copied()
                        };
                        cx.notify()
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(r) = s.cursor.or_else(|| s.matches(cx).first().copied()) {
                            s.show(r, win, cx)
                        }
                    }
                    _ => {}
                }
            }),
            cx.observe_global_in::<Appearance>(window, |this, _, cx| {
                this.appearance = *cx.global::<Appearance>();
                this.update_atlas(cx);
                cx.notify();
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.appearance == Appearance::System {
                    this.appearance.apply(window, cx);
                    this.update_atlas(cx);
                }
            }),
            cx.subscribe_in(&search, window, |this, input, event, window, cx| {
                let Some(explorer) = this.workspace.as_ref().map(|w| w.explorer.clone()) else {
                    return;
                };
                match event {
                    InputEvent::Change => {
                        let query = input.read(cx).value();
                        if !query.is_empty() {
                            this.change_route(Route::Estate, cx);
                        }
                        explorer.update(cx, |v, cx| v.search(&query, window, cx));
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        this.change_route(Route::Estate, cx);
                        explorer.update(cx, |v, cx| v.open_first(window, cx));
                        cx.notify();
                    }
                    _ => {}
                }
            }),
        ];
        let mut shell = Self {
            #[cfg(feature = "dev-stats")]
            pacing: None,
            focus,
            trigger: cx.focus_handle().tab_stop(true),
            command,
            cursor: None,
            search,
            open: false,
            pinned: false,
            route: Route::Estate,
            appearance,
            history: History::default(),
            activity: tools::ActivityBar::new(cx.weak_entity(), window, cx),
            workspace: None,
            error: None,
            notice: None,
            loading: None,
            _subscriptions: subscriptions,
        };
        shell.load(source, window, cx);
        shell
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
        let job = cx.background_spawn(async move { Estate::load(source, &labels) });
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
                            |s, _, event: &explorer::Explore, win, cx| {
                                if let Some(ws) = &s.workspace {
                                    ws.maps.update(cx, |m, cx| m.navigate(event.0.clone(), cx));
                                    s.show(Route::Explore, win, cx);
                                }
                            },
                        );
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
                                ("tenant", &snap.tenant),
                                ("date", &snap.date),
                                ("title", &labels.title),
                            ],
                        ));
                        this.history = History::default();
                        this.workspace = Some(Workspace {
                            _query_resource,
                            explorer,
                            _explore,
                            reviews: [Route::Findings, Route::Governance, Route::Changes].map(
                                |route| {
                                    cx.new(|c| {
                                        review::Review::new(
                                            route,
                                            estate.clone(),
                                            owner.clone(),
                                            window,
                                            c,
                                        )
                                    })
                                },
                            ),
                            maps: cx
                                .new(|c| maps::Maps::new(estate.clone(), owner.clone(), window, c)),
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
                        this.show(this.route, window, cx);
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn update_atlas(&self, cx: &mut Context<Self>) {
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
        self.toggle(false, window, cx);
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

    fn toggle(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.cursor = None;
        if open {
            self.command.update(cx, |s, cx| s.set_value("", window, cx));
            let command = self.command.clone();
            window.on_next_frame(move |window, cx| command.focus_handle(cx).focus(window, cx));
        } else {
            self.trigger.focus(window, cx);
        }
        cx.notify();
    }

    fn show(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        self.change_route(route, cx);
        self.activate(window, cx);
    }
    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.route;
        self.toggle(false, window, cx);
        self.focus.focus(window, cx);
        if let Some(ws) = &self.workspace {
            match route {
                Route::Queries => ws.queries.update(cx, |q, cx| q.activate(cx)),
                Route::Findings | Route::Governance | Route::Changes => ws.reviews
                    [route as usize - Route::Findings as usize]
                    .update(cx, |r, cx| r.activate(cx)),
                Route::Explore | Route::Regions | Route::Overview => {
                    ws.maps.update(cx, |v, cx| v.activate(route, window, cx))
                }
                Route::Settings | Route::Exports => {
                    ws.tools.update(cx, |v, cx| v.activate(route, window, cx))
                }
                _ => {}
            }
        }
        cx.notify();
    }

    fn matches(&self, cx: &App) -> Vec<Route> {
        let q = self.command.read(cx).value().trim().to_lowercase();
        let mut routes = ROUTES
            .into_iter()
            .filter(|r| {
                let (label, hint, _) = r.item(cx);
                label.to_lowercase().contains(&q) || hint.to_lowercase().contains(&q)
            })
            .collect::<Vec<_>>();
        if !q.is_empty() {
            routes.sort_by_key(|r| !r.item(cx).0.to_lowercase().contains(&q));
        }
        routes
    }
    fn navigate(&mut self, key: &str, cx: &mut Context<Self>) {
        let matches = self.matches(cx);
        if matches.is_empty() {
            return;
        }
        let current = self.cursor.unwrap_or(matches[0]);
        let column = |review| {
            matches
                .iter()
                .copied()
                .filter(|r| r.review_column() == review)
                .collect::<Vec<_>>()
        };
        let rows = column(current.review_column());
        let n = rows.len();
        let from = rows.iter().position(|r| *r == current).unwrap_or_default();
        self.cursor = Some(match key {
            "up" => rows[(from + n - 1) % n],
            "down" => {
                rows[if self.cursor.is_some() {
                    (from + 1) % n
                } else {
                    0
                }]
            }
            "left" | "right" if self.command.read(cx).value().is_empty() => {
                let adjacent = column(!current.review_column());
                adjacent.get(from).copied().unwrap_or(current)
            }
            _ => return,
        });
        cx.stop_propagation();
        cx.notify()
    }
    fn switcher(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let w = words(cx);
        let p = palette(cx);
        let section = self.route;
        let matches = self.matches(cx);
        let cursor = self.cursor;
        let high = self.workspace.as_ref().map_or(0, |ws| {
            ws.estate
                .findings
                .iter()
                .filter(|f| f.severity == azdocs::model::Severity::High)
                .count()
        });

        let pinned = self.pinned;
        let handle = cx.weak_entity();
        let command = self.command.clone();
        let modifier = if cfg!(target_os = "macos") {
            &w.desktop.shortcuts.mod_mac
        } else {
            &w.desktop.shortcuts.mod_other
        };
        Popover::new("workspaces")
            .anchor(Anchor::TopLeft)
            .trigger(
                frame_button("switcher", self.open, cx)
                    .track_focus(&self.trigger)
                    .accessibility_label(w.desktop.nav.switch_workspace.clone())
                    .tooltip(format!("{} · {modifier}J", w.desktop.nav.switch_workspace))
                    .when(
                        window.viewport_size().width >= window.rem_size() * 79.,
                        |b| {
                            b.child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted)
                                    .child(w.desktop.nav.workspace.clone()),
                            )
                        },
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(section.item(cx).0.to_owned()),
                    )
                    .child(
                        Icon::new(if self.open {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .small()
                        .text_color(p.ice),
                    ),
            )
            .open(self.open)
            .on_open_change(cx.listener(|this, open, window, cx| this.toggle(*open, window, cx)))
            .track_focus(&command.focus_handle(cx))
            .content(move |_, _, cx| {
                let w = words(cx);
                let modifier = if cfg!(target_os = "macos") {
                    &w.desktop.shortcuts.mod_mac
                } else {
                    &w.desktop.shortcuts.mod_other
                };

                let item = |route: Route| {
                    let (name, hint, icon) = route.item(cx);
                    let ix = ROUTES.iter().position(|r| *r == route).unwrap_or_default();
                    let key = if route == Route::Settings {
                        format!("{modifier},")
                    } else {
                        format!("{modifier}{}", ix + 1)
                    };
                    let owner = handle.clone();
                    let selected = route == section;
                    let fg = if selected { p.accent } else { p.text };
                    h_flex()
                        .id(("workspace", ix))
                        .role(Role::ListBoxOption)
                        .aria_label(name.to_owned())
                        .aria_selected(selected)
                        .cursor_pointer()
                        .rounded_md()
                        .px_2()
                        .gap_2()
                        .h(px(54.))
                        .w_full()
                        .bg(if cursor == Some(route) {
                            p.hover
                        } else if selected {
                            p.selected
                        } else {
                            p.panel
                        })
                        .hover(move |v| v.bg(p.hover))
                        .child(Icon::new(icon).text_color(fg))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    h_flex()
                                        .gap_1()
                                        .text_color(fg)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(name.to_owned())
                                        .when(selected, |v| {
                                            v.child(Icon::new(IconName::Check).small())
                                        }),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_xs()
                                        .text_color(p.secondary)
                                        .child(hint.to_owned()),
                                ),
                        )
                        .when(route == Route::Findings && high > 0, |v| {
                            v.child(chip(high.to_string(), p.danger))
                        })
                        .child(div().text_xs().text_color(p.secondary).child(key))
                        .on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |s, cx| s.show(route, win, cx));
                        })
                };
                let mut body = h_flex().items_start().gap_3();
                if matches.is_empty() {
                    body = body.child(div().p_3().child(w.desktop.nav.no_workspace.clone()));
                }
                let searching = !command.read(cx).value().trim().is_empty();
                for (ix, heading) in [&w.desktop.nav.browse, &w.desktop.nav.review]
                    .into_iter()
                    .enumerate()
                {
                    let routes = matches
                        .iter()
                        .copied()
                        .filter(|r| usize::from(r.review_column()) == ix)
                        .collect::<Vec<_>>();
                    if !routes.is_empty() {
                        body = body.child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(div().px_2().child(caption(heading, cx)))
                                .children(routes.into_iter().map(item)),
                        );
                    }
                }
                let owner = handle.clone();
                let pin = handle.clone();
                let collect = handle.clone();
                let keys = handle.clone();
                v_flex()
                    .id("workspace-picker")
                    .bg(p.panel)
                    .w(px(540.))
                    .p_3()
                    .gap_3()
                    .capture_key_down(move |e, _, cx| {
                        let _ = keys.update(cx, |s, cx| s.navigate(&e.keystroke.key, cx));
                    })
                    .child(search(
                        "find-workspace",
                        &command,
                        &w.desktop.nav.find_workspace,
                    ))
                    .child(reveal(("menu-content", usize::from(searching)), body))
                    .child(
                        h_flex()
                            .gap_2()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.line)
                            .child(
                                Button::new("open-data")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .label(w.desktop.shell.open_data.clone())
                                    .on_click(move |_, window, cx| {
                                        let _ = owner.update(cx, |s, cx| s.browse(window, cx));
                                    }),
                            )
                            .child(
                                primary("menu-collect")
                                    .small()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .label(w.desktop.shell.collect.clone())
                                    .on_click(move |_, win, cx| {
                                        let _ =
                                            collect.update(cx, |s, cx| s.open_collection(win, cx));
                                    }),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("pin")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::PanelLeft))
                                    .label(if pinned {
                                        w.desktop.nav.unpin.clone()
                                    } else {
                                        w.desktop.nav.pin.clone()
                                    })
                                    .on_click(move |_, window, cx| {
                                        let _ = pin.update(cx, |s, cx| {
                                            s.pinned = !pinned;
                                            s.toggle(false, window, cx)
                                        });
                                    }),
                            ),
                    )
            })
    }
    fn open_collection(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Settings, win, cx);
        if let Some(ws) = &self.workspace {
            ws.tools.update(cx, |v, cx| v.collection(win, cx));
        }
    }
    fn header(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let wide = window.viewport_size().width >= window.rem_size() * 74.;
        let modes = [Appearance::System, Appearance::Light, Appearance::Dark]
            .into_iter()
            .map(|mode| {
                (
                    w.desktop.settings.theme_options[mode.key()].clone(),
                    mode,
                    mode == self.appearance,
                )
            })
            .collect();
        let mut header = h_flex()
            .flex_none()
            .h(rems(3.25))
            .px_4()
            .gap_2()
            .bg(p.navy)
            .text_color(p.ink)
            .when(cfg!(target_os = "macos"), |h| h.pl(px(88.)))
            .child(
                h_flex()
                    .gap_1()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        svg()
                            .data(include_bytes!(
                                "../../../docs/marks/assets/azdocs-mark-mono-paper.svg"
                            ))
                            .size_7()
                            .text_color(p.ice),
                    )
                    .when(wide, |b| {
                        b.child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .child(w.gpui.brand.clone()),
                        )
                    }),
            )
            .child(self.switcher(window, cx))
            .child(self.history_buttons(cx))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .min_w(rems(8.))
                    .w(if wide { rems(23.) } else { rems(14.) })
                    .child(
                        search("global-search", &self.search, &w.desktop.shell.search_aria)
                            .appearance(false)
                            .bg(if cx.theme().is_dark() {
                                p.lift
                            } else {
                                p.panel
                            })
                            .text_color(p.text)
                            .rounded_lg()
                            .suffix(div().text_xs().text_color(p.secondary).child(
                                if cfg!(target_os = "macos") {
                                    w.desktop.shell.shortcut_mac.clone()
                                } else {
                                    w.desktop.shell.shortcut_other.clone()
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            );
        if let Some(ws) = &self.workspace {
            let estate = &ws.estate;
            let snapshot = estate.snapshot();
            let label = snapshot.date.clone();
            if window.viewport_size().width >= window.rem_size() * 82. {
                header = header.child(
                    div()
                        .max_w(rems(9.))
                        .truncate()
                        .text_color(p.muted)
                        .child(snapshot.tenant.clone()),
                );
            }
            header = if estate.snapshots.len() > 1 {
                let options: Vec<_> = estate
                    .snapshots
                    .iter()
                    .enumerate()
                    .map(|(ix, s)| {
                        (
                            format!("{} · {} · {}", s.tenant, s.date, s.id),
                            s.id.clone(),
                            ix == estate.current,
                        )
                    })
                    .collect();
                let path = estate.path.clone();
                header
                    .child(picker(
                        self.compare_button(cx),
                        options.clone(),
                        cx.processor(|s, id, w, cx| s.new_window(Some(id), w, cx)),
                    ))
                    .child(picker(
                        frame_button("snapshot", false, cx).label(label).small(),
                        options,
                        cx.processor(move |this, id, window, cx| {
                            this.load(
                                Source {
                                    path: path.clone(),
                                    snapshot: Some(id),
                                },
                                window,
                                cx,
                            )
                        }),
                    ))
            } else {
                header
                    .child(
                        self.compare_button(cx)
                            .on_click(cx.listener(|s, _, w, cx| s.new_window(None, w, cx))),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .text_xs()
                            .text_color(p.muted)
                            .child(Icon::new(IconName::Calendar).small())
                            .child(label),
                    )
            }
        }
        header
            .child(
                frame_button("open", false, cx)
                    .icon(Icon::new(IconName::FolderOpen))
                    .accessibility_label(w.desktop.shell.open_data.clone())
                    .tooltip(w.desktop.shell.open_data.clone())
                    .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx))),
            )
            .child(
                frame_button("collect", false, cx)
                    .icon(Icon::new(IconName::RefreshCw))
                    .accessibility_label(w.desktop.shell.collect.clone())
                    .tooltip(w.desktop.shell.collect.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.open_collection(win, cx))),
            )
            .when(wide, |h| {
                h.child(
                    frame_button("settings", self.route == Route::Settings, cx)
                        .icon(Icon::new(IconName::Settings))
                        .tooltip(w.desktop.nav.settings.clone())
                        .accessibility_label(w.desktop.nav.settings.clone())
                        .on_click(cx.listener(|s, _, win, cx| s.show(Route::Settings, win, cx))),
                )
            })
            .child(picker(
                frame_button("appearance", false, cx)
                    .accessibility_label(w.desktop.settings.appearance.clone())
                    .tooltip(w.desktop.settings.appearance.clone())
                    .child(Icon::new(match self.appearance {
                        Appearance::Dark => IconName::Moon,
                        Appearance::Light => IconName::Sun,
                        Appearance::System => IconName::Monitor,
                    })),
                modes,
                cx.processor(|this, mode: Appearance, window, cx| {
                    this.appearance(mode, window, cx);
                }),
            ))
    }

    fn body(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let mut body = h_flex().min_h_0().flex_1().items_stretch();
        if self.pinned {
            body = body.child(
                v_flex()
                    .p_2()
                    .bg(p.navy)
                    .gap_2()
                    .children(ROUTES.map(|route| {
                        let (title, _, icon) = route.item(cx);
                        frame_button(
                            match route {
                                Route::Overview => "overview",
                                Route::Estate => "estate",
                                Route::Queries => "queries",
                                Route::Findings => "findings",
                                Route::Governance => "governance",
                                Route::Changes => "history",
                                Route::Explore => "topology",
                                Route::Regions => "regions",
                                Route::Exports => "exports",
                                Route::Settings => "settings",
                            },
                            self.route == route,
                            cx,
                        )
                        .icon(Icon::new(icon))
                        .accessibility_label(title.to_owned())
                        .tooltip(title.to_owned())
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.show(route, window, cx)),
                        )
                    })),
            );
        }
        if let Some(ws) = &self.workspace {
            let surface = match self.route {
                Route::Estate => ws.explorer.clone().into_any_element(),
                Route::Queries => ws.queries.clone().into_any_element(),
                Route::Overview | Route::Explore | Route::Regions => {
                    ws.maps.clone().into_any_element()
                }
                Route::Findings | Route::Governance | Route::Changes => ws.reviews
                    [self.route as usize - Route::Findings as usize]
                    .clone()
                    .into_any_element(),
                Route::Settings | Route::Exports => ws.tools.clone().into_any_element(),
            };
            body.child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_stretch()
                    .child(surface)
                    .with_animation(("workspace", self.route as usize), motion(150), |v, t| {
                        v.opacity(0.72 + 0.28 * t)
                    }),
            )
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
                            .unwrap_or_else(|| w.desktop.shell.preview_badge.clone()),
                    ),
                )
                .when(
                    !matches!(self.route, Route::Settings | Route::Exports),
                    |b| b.child(w.gpui.read_only.clone()),
                );
        }
        #[cfg(feature = "dev-stats")]
        if let Some(meter) = &self.pacing {
            return bar.child(meter.clone());
        }
        bar.child(div().text_color(p.ice).child(w.gpui.title.clone()))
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
            .on_action(cx.listener(|s, _: &SwitchWorkspace, w, cx| s.toggle(!s.open, w, cx)))
            .on_action(cx.listener(|s, _: &OpenData, w, cx| s.browse(w, cx)))
            .on_action(cx.listener(|s, _: &ShowOverview, w, cx| s.show(Route::Overview, w, cx)))
            .on_action(cx.listener(|s, _: &ShowEstate, w, cx| s.show(Route::Estate, w, cx)))
            .on_action(cx.listener(|s, _: &ShowFindings, w, cx| s.show(Route::Findings, w, cx)))
            .on_action(cx.listener(|s, _: &ShowGovernance, w, cx| s.show(Route::Governance, w, cx)))
            .on_action(cx.listener(|s, _: &ShowChanges, w, cx| s.show(Route::Changes, w, cx)))
            .on_action(cx.listener(|s, _: &ShowExplore, w, cx| s.show(Route::Explore, w, cx)))
            .on_action(cx.listener(|s, _: &ShowRegions, w, cx| s.show(Route::Regions, w, cx)))
            .on_action(cx.listener(|s, _: &ShowExports, w, cx| s.show(Route::Exports, w, cx)))
            .on_action(cx.listener(|s, _: &ShowSettings, w, cx| s.show(Route::Settings, w, cx)))
            .on_action(cx.listener(|s, _: &ShowQueries, w, cx| s.show(Route::Queries, w, cx)))
            .on_action(cx.listener(|s, _: &SearchResources, w, cx| {
                s.toggle(false, w, cx);
                s.search.focus_handle(cx).focus(w, cx);
            }))
            .on_action(cx.listener(|s, _: &ClosePanel, w, cx| {
                if s.open {
                    s.toggle(false, w, cx)
                } else if let Some(ws) = &s.workspace {
                    if s.route == Route::Findings {
                        ws.reviews[0].update(cx, |r, cx| r.close(cx));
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
                        .bg(p.panel)
                        .text_color(p.danger)
                        .child(words(cx).gpui.open_failed.clone())
                        .child(div().flex_1().child(error.clone()))
                        .child(
                            Button::new("dismiss-error")
                                .ghost()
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
                    h_flex().p_2().gap_3().child(msg.clone()).child(
                        Button::new("close-notice")
                            .ghost()
                            .icon(Icon::new(IconName::X))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.notice = None;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(self.body(cx))
            .child(self.activity.clone())
            .child(self.status(cx))
    }
}

impl Shell {
    fn open_resource(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ws) = &self.workspace
            && let Some(ix) = ws.estate.row_index(id)
        {
            ws.explorer.update(cx, |v, cx| v.open_row(ix, window, cx));
            self.show(Route::Estate, window, cx);
        }
    }
}

#[cfg(test)]
mod tests;
