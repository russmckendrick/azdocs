//! One snapshot, four primary views and contextual tools.
use super::*;

impl Route {
    pub(super) fn shortcut(self, win: &Window, cx: &App) -> String {
        let action: &dyn Action = match self {
            Self::Overview => &ShowOverview,
            Self::Estate => &ShowEstate,
            Self::Explore => &ShowExplore,
            Self::Regions => &ShowRegions,
            Self::Queries => &ShowQueries,
            Self::Findings => &ShowFindings,
            Self::Governance => &ShowGovernance,
            Self::Changes => &ShowChanges,
            Self::Exports => &ShowExports,
            Self::Settings => &ShowSettings,
        };
        win.keystroke_text_for(action, cx)
    }

    fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Estate => "estate-inventory",
            Self::Explore => "estate-split",
            Self::Regions => "regions",
            Self::Queries => "queries",
            Self::Findings => "findings",
            Self::Governance => "governance",
            Self::Changes => "history",
            Self::Exports => "exports",
            Self::Settings => "settings",
        }
    }
}

#[derive(Clone)]
enum SourceAction {
    View(Route),
    Tenant(Source),
    Manage,
    Demo,
    History,
    Open,
    Collect,
    Sites,
}

impl Route {
    pub(super) fn is_sheet(self) -> bool {
        matches!(self, Self::Queries | Self::Settings | Self::Exports)
    }
    fn resources(self) -> bool {
        matches!(
            self,
            Self::Estate | Self::Explore | Self::Regions | Self::Governance
        )
    }
}

impl Shell {
    pub(super) fn header(&self, window: &Window, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let g = &w.gpui;
        let p = palette(cx);
        let wide = window.viewport_size().width >= window.rem_size() * 74.;
        let mut row = h_flex()
            .flex_none()
            .h_12()
            .px_3()
            .gap_2()
            .bg(p.navy)
            .text_color(p.ink)
            .when(cfg!(target_os = "macos"), |h| h.pl(px(84.)))
            .child(self.switcher(window, cx))
            .child(self.history_buttons(cx));
        if let Some(ws) = &self.workspace {
            let e = &ws.estate;
            let snap = e.snapshot();
            let mut menu = vec![];
            if e.path.is_none()
                && let Some(source) = &self.last_database
            {
                menu.push((
                    g.open_latest.clone(),
                    SourceAction::Tenant(source.clone()),
                    false,
                ));
            }
            let mut seen = std::collections::BTreeSet::new();
            if e.path.is_some() {
                for entry in &e.snapshots {
                    if seen.insert(&entry.tenant) && entry.tenant != snap.tenant {
                        menu.push((
                            format!("{} · {}", g.tenant_menu, entry.name),
                            SourceAction::Tenant(Source {
                                path: e.path.clone(),
                                snapshot: Some(entry.id.clone()),
                            }),
                            false,
                        ));
                    }
                }
            }
            menu.push((
                d.settings.editor["tenants"].clone(),
                SourceAction::Manage,
                false,
            ));
            for route in [Route::Overview, Route::Queries] {
                menu.push((
                    route.item(cx).0.to_owned(),
                    SourceAction::View(route),
                    self.route == route,
                ));
            }
            menu.extend([
                (g.show_history.clone(), SourceAction::History, false),
                (w.common.websites.title.clone(), SourceAction::Sites, false),
                (d.shell.open_data.clone(), SourceAction::Open, false),
                (d.shell.collect.clone(), SourceAction::Collect, false),
            ]);
            if e.path.is_some() {
                menu.push((g.demo.clone(), SourceAction::Demo, false));
            }
            row = row.child(picker(
                frame_button("source-actions", false, cx)
                    .small()
                    .tooltip(g.source_tenant.clone())
                    .accessibility_label(format!("{} · {}", snap.name, g.data_actions))
                    .child(
                        div()
                            .max_w(if wide { rems(15.) } else { rems(6.) })
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if e.path.is_some() {
                                snap.name.clone()
                            } else {
                                g.sample_label.clone()
                            }),
                    ),
                menu,
                cx.processor(|s, a, win, cx| match a {
                    SourceAction::Demo => s.load(Source::default(), win, cx),
                    SourceAction::Tenant(source) => s.load(source, win, cx),
                    SourceAction::Manage => {
                        s.show(Route::Settings, win, cx);
                        if let Some(ws) = &s.workspace {
                            ws.tools.update(cx, |t, cx| t.tenants(win, cx));
                        }
                    }
                    SourceAction::View(route) => s.show(route, win, cx),
                    SourceAction::Open => s.browse(win, cx),
                    SourceAction::History => {
                        s.show(Route::Changes, win, cx);
                        if let Some(ws) = &s.workspace {
                            ws.reviews[2].update(cx, |r, cx| r.show_history(cx));
                        }
                    }
                    SourceAction::Collect => s.open_collection(win, cx),
                    SourceAction::Sites => {
                        s.show(Route::Settings, win, cx);
                        if let Some(ws) = &s.workspace {
                            ws.tools.update(cx, |t, cx| t.open_sites(win, cx));
                        }
                    }
                }),
            ));
            if e.snapshots.len() > 1 {
                let mut unique = std::collections::BTreeMap::new();
                for entry in &e.snapshots {
                    *unique.entry((&entry.name, &entry.date)).or_insert(0usize) += 1;
                }
                let options = e
                    .snapshots
                    .iter()
                    .enumerate()
                    .map(|(ix, s)| {
                        (
                            if unique[&(&s.name, &s.date)] > 1 {
                                format!(
                                    "{} · {} · {}",
                                    s.name,
                                    s.date,
                                    s.id.chars().take(8).collect::<String>()
                                )
                            } else {
                                format!("{} · {}", s.name, s.date)
                            },
                            s.id.clone(),
                            ix == e.current,
                        )
                    })
                    .collect::<Vec<_>>();
                let path = e.path.clone();
                row = row
                    .child(picker(
                        frame_button("snapshot", false, cx)
                            .small()
                            .tooltip(g.snapshot_menu.clone())
                            .label(snap.date.clone()),
                        options.clone(),
                        cx.processor(move |s, id, win, cx| {
                            s.load(
                                Source {
                                    path: path.clone(),
                                    snapshot: Some(id),
                                },
                                win,
                                cx,
                            )
                        }),
                    ))
                    .child(picker(
                        self.compare_button(cx),
                        options,
                        cx.processor(|s, id, win, cx| s.new_window(Some(id), win, cx)),
                    ));
            } else {
                row = row
                    .child(div().text_xs().text_color(p.muted).child(snap.date.clone()))
                    .child(
                        self.compare_button(cx)
                            .on_click(cx.listener(|s, _, win, cx| s.new_window(None, win, cx))),
                    );
            }
        }
        row.child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .child(
            frame_button("find", self.finding, cx)
                .small()
                .icon(Icon::new(IconName::Search))
                .accessibility_label(g.find.clone())
                .when(wide, |b| b.label(g.find.clone()))
                .tooltip(g.snapshot_search.clone())
                .on_click(cx.listener(|s, _, win, cx| s.start_find(win, cx))),
        )
        .child(
            frame_button("exports", true, cx)
                .icon(Icon::new(IconName::Download))
                .accessibility_label(g.export_action.clone())
                .tooltip(g.export_action.clone())
                .when(wide, |b| b.label(g.export_action.clone()))
                .on_click(cx.listener(|s, _, win, cx| s.workspace_route(Route::Exports, win, cx))),
        )
        .child(
            frame_button("settings", self.route == Route::Settings, cx)
                .small()
                .icon(Icon::new(IconName::Settings))
                .tooltip(d.nav.settings.clone())
                .accessibility_label(d.nav.settings.clone())
                .on_click(cx.listener(|s, _, win, cx| s.workspace_route(Route::Settings, win, cx))),
        )
    }

    pub(super) fn navigation(&self, ws: &Workspace, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let g = &w.gpui;
        let e = &ws.estate;
        let snap = e.snapshot();
        let mut row = h_flex()
            .gap_2()
            .px_4()
            .h_11()
            .flex_none()
            .bg(p.panel)
            .border_b_1()
            .border_color(p.line);
        if self.finding {
            return row
                .child(caption(&g.snapshot_search, cx))
                .child(div().flex_1())
                .child(
                    Button::new("cancel-find")
                        .ghost()
                        .label(w.desktop.shell.dismiss.clone())
                        .on_click(cx.listener(|s, _, win, cx| {
                            s.finding = false;
                            s.focus.focus(win, cx);
                            cx.notify();
                        })),
                );
        }
        if self.route.is_sheet() {
            let name = self.route.item(cx).0;
            row = row
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_owned()),
                )
                .child(div().flex_1());
            let origin = self.previous().unwrap_or(Route::Overview);
            return row.child(
                Button::new("dismiss-sheet")
                    .small()
                    .icon(Icon::new(IconName::ArrowLeft))
                    .label(azdocs::labels::fill(
                        &g.review_return,
                        &[("name", &origin.item(cx).0)],
                    ))
                    .on_click(cx.listener(|s, _, win, cx| s.dismiss_sheet(win, cx))),
            );
        }
        for (route, name, n) in [
            (Route::Overview, &g.snapshot_summary, None),
            (
                Route::Findings,
                &w.desktop.nav.findings,
                Some(e.findings.len()),
            ),
            (
                Route::Estate,
                &w.common.columns.resources,
                Some(e.rows.len()),
            ),
            (
                Route::Changes,
                &w.desktop.nav.history,
                ws.reviews[2]
                    .read(cx)
                    .change_total(ws.maps.read(cx).initial_change_total(), cx),
            ),
        ] {
            let active = route == self.route || route == Route::Estate && self.route.resources();
            row = row.child(
                choice(route.id(), active, cx)
                    .label(name.clone())
                    .toggled(active)
                    .tooltip(
                        if route == Route::Changes
                            && let Some(total) = n
                        {
                            format!(
                                "{} · {}",
                                azdocs::labels::fill(&g.change_scope, &[("count", &total)]),
                                route.shortcut(win, cx)
                            )
                        } else {
                            format!("{} · {}", name, route.shortcut(win, cx))
                        },
                    )
                    .when_some(n, |b, n| b.child(count(n, cx)))
                    .on_click(cx.listener(move |s, _, win, cx| s.workspace_route(route, win, cx))),
            );
        }
        row = row.child(div().flex_1());
        if self.route == Route::Explore
            && let Some(previous) = self.previous()
            && !previous.resources()
        {
            row = row.child(
                Button::new("return-to-list")
                    .small()
                    .ghost()
                    .icon(Icon::new(IconName::ArrowLeft))
                    .label(azdocs::labels::fill(
                        &g.review_return,
                        &[("name", &previous.item(cx).0)],
                    ))
                    .on_click(cx.listener(|s, _, win, cx| s.dismiss_sheet(win, cx))),
            );
        }
        if snap.status != "complete" {
            row = row.child(
                Button::new("coverage-warning")
                    .small()
                    .ghost()
                    .label(g.overview_note.clone())
                    .icon(
                        Icon::new(IconName::TriangleAlert)
                            .small()
                            .text_color(p.warning),
                    )
                    .on_click(cx.listener(|s, _, win, cx| s.show(Route::Overview, win, cx))),
            );
        } else if self.route == Route::Overview {
            row = row.child(
                Button::new("queries")
                    .small()
                    .ghost()
                    .label(g.collected_data.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.show(Route::Queries, win, cx))),
            );
        }
        let mut bars = v_flex().flex_none().child(row);
        if self.route.resources() {
            let mut views = h_flex()
                .px_4()
                .h_10()
                .gap_1()
                .bg(p.panel)
                .border_b_1()
                .border_color(p.line);
            for (route, name) in [
                (Route::Estate, &g.list),
                (Route::Explore, &g.connections),
                (Route::Regions, &w.desktop.nav.regions),
                (Route::Governance, &g.tags_view),
            ] {
                let id = if route == Route::Estate {
                    "resource-list"
                } else {
                    route.id()
                };
                views = views.child(
                    choice(id, self.route == route, cx)
                        .small()
                        .toggled(self.route == route)
                        .icon(Icon::new(route.item(cx).2))
                        .label(name.clone())
                        .on_click(
                            cx.listener(move |s, _, win, cx| s.workspace_route(route, win, cx)),
                        ),
                );
            }
            if matches!(self.route, Route::Regions | Route::Governance) {
                views = views
                    .child(div().flex_1())
                    .child(caption(&g.source_scope, cx));
            }
            if self.route.workspace() == Route::Estate {
                let maps = ws.maps.read(cx);
                views = views
                    .child(div().flex_1())
                    .when(
                        maps.has_matches()
                            && self.route == Route::Explore
                            && win.viewport_size().width > px(1180.),
                        |v| v.child(caption(&g.scope_unfiltered, cx)),
                    )
                    .child(
                        choice("toggle-tree", maps.tree_open(), cx)
                            .toggled(maps.tree_open())
                            .small()
                            .icon(Icon::new(IconName::PanelLeft))
                            .label(g.show_tree.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                if let Some(ws) = &s.workspace {
                                    ws.maps.update(cx, |m, cx| m.toggle_sidebar(cx));
                                }
                            })),
                    );
            }
            bars = bars.child(views);
        }
        bars
    }
    pub(super) fn start_find(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() {
            return;
        }
        self.toggle(false, win, cx);
        self.finding = true;
        self.find_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.finder.update(cx, |f, cx| f.set_value("", win, cx));
        self.finder.focus_handle(cx).focus(win, cx);
        cx.notify();
    }
    pub(super) fn find_results(&mut self, open: bool, win: &mut Window, cx: &mut Context<Self>) {
        let q = self.finder.read(cx).value();
        if self.route == Route::Estate {
            self.remember(cx);
        }
        self.search_inventory(win, cx);
        if let Some(ws) = &self.workspace {
            ws.explorer.update(cx, |ex, cx| {
                ex.clear_linked_filters(win, cx);
                ex.find(&q, win, cx);
                if open {
                    ex.open_first(win, cx);
                }
            });
        }
        cx.notify();
    }
    pub(super) fn find_panel(&self, ws: &Workspace, cx: &Context<Self>) -> Div {
        let g = &words(cx).gpui;
        let p = palette(cx);
        let query = self.finder.read(cx).value().trim().to_lowercase();
        let e = ws.estate.clone();
        let matches = e
            .rows
            .iter()
            .enumerate()
            .filter_map(|(ix, r)| r.search.contains(&query).then_some(ix))
            .collect::<Vec<_>>();
        let total = matches.len();
        let items = uniform_list(
            "find-results",
            total,
            cx.processor(move |_s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| {
                        let ix = matches[pos];
                        let row = &e.rows[ix];
                        let id = row.resource.id.clone();
                        Button::new(("find-match", ix))
                            .ghost()
                            .w_full()
                            .h_12()
                            .accessibility_label(row.resource.name.clone())
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(row.resource.name.clone()),
                                    )
                                    .child(caption(&row.kind, cx).max_w(relative(0.3)).truncate())
                                    .child(
                                        caption(&e.groups[row.group].name, cx)
                                            .max_w(relative(0.3))
                                            .truncate(),
                                    ),
                            )
                            .on_click(
                                cx.listener(move |s, _, win, cx| s.open_resource(&id, win, cx)),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.find_scroll)
        .size_full();
        v_flex()
            .flex_1()
            .bg(p.panel)
            .items_center()
            .p_5()
            .gap_3()
            .child(div().w_full().max_w(rems(46.)).child(search(
                "global-search",
                &self.finder,
                &g.snapshot_search,
            )))
            .child(
                Button::new("all-matches")
                    .small()
                    .label(azdocs::labels::fill(&g.match_count, &[("count", &total)]))
                    .on_click(cx.listener(|s, _, win, cx| s.find_results(false, win, cx))),
            )
            .child(div().w_full().max_w(rems(46.)).min_h_0().flex_1().map(|v| {
                if total == 0 {
                    v.child(caption(&g.no_match_find, cx))
                } else {
                    v.child(items).vertical_scrollbar(&self.find_scroll)
                }
            }))
    }
}
