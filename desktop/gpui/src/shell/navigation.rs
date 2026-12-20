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
    Tenant(Source),
    Manage,
    Demo,
    Open,
    Collect,
    Sites,
}

impl Route {
    pub(super) fn is_sheet(self) -> bool {
        matches!(self, Self::Queries | Self::Settings | Self::Exports)
    }
    fn resources(self) -> bool {
        matches!(self, Self::Estate | Self::Explore | Self::Regions)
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
            .h_11()
            .px_3()
            .gap_1p5()
            .bg(p.navy)
            .text_color(p.ink)
            .border_b_1()
            .border_color(p.lift)
            .when(cfg!(target_os = "macos"), |h| h.pl(px(82.)))
            .when(self.workspace.is_some(), |h| {
                h.child(
                    frame_button("toggle-sidebar", self.sidebar_open, cx)
                        .small()
                        .icon(Icon::new(if self.sidebar_open {
                            IconName::PanelLeftClose
                        } else {
                            IconName::PanelLeftOpen
                        }))
                        .accessibility_label(d.nav.switch_workspace.clone())
                        .tooltip(if self.sidebar_open {
                            d.nav.unpin.clone()
                        } else {
                            d.nav.pin.clone()
                        })
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.sidebar_open ^= true;
                            cx.notify();
                        })),
                )
            })
            .child(self.switcher(window, cx))
            .child(self.history_buttons(cx));
        if let Some(ws) = &self.workspace {
            let e = &ws.estate;
            let snap = e.snapshot();
            let mut menu: Vec<MenuEntry<SourceAction>> = vec![];
            let mut has_tenants = false;
            if e.path.is_none()
                && let Some(source) = &self.last_database
            {
                menu.push(MenuEntry::Section(g.source_tenant.clone()));
                has_tenants = true;
                menu.push(MenuEntry::Item {
                    label: g.open_latest.clone(),
                    value: SourceAction::Tenant(source.clone()),
                    selected: false,
                });
            }
            let mut seen = std::collections::BTreeSet::new();
            if e.path.is_some() {
                for entry in &e.snapshots {
                    if seen.insert(&entry.tenant) && entry.tenant != snap.tenant {
                        if !has_tenants {
                            menu.push(MenuEntry::Section(g.tenant_menu.clone()));
                            has_tenants = true;
                        }
                        menu.push(MenuEntry::Item {
                            label: entry.name.clone(),
                            value: SourceAction::Tenant(Source {
                                path: e.path.clone(),
                                snapshot: Some(entry.id.clone()),
                            }),
                            selected: false,
                        });
                    }
                }
            }
            if has_tenants {
                menu.push(MenuEntry::Separator);
            }
            menu.push(MenuEntry::Section(g.data_actions.clone()));
            menu.push(MenuEntry::Item {
                label: d.shell.open_data.clone(),
                value: SourceAction::Open,
                selected: false,
            });
            menu.push(MenuEntry::Item {
                label: d.shell.collect.clone(),
                value: SourceAction::Collect,
                selected: false,
            });
            if e.path.is_some() {
                menu.push(MenuEntry::Item {
                    label: g.demo.clone(),
                    value: SourceAction::Demo,
                    selected: false,
                });
            }
            menu.push(MenuEntry::Separator);
            menu.push(MenuEntry::Item {
                label: d.settings.editor["tenants"].clone(),
                value: SourceAction::Manage,
                selected: false,
            });
            menu.push(MenuEntry::Item {
                label: w.common.websites.title.clone(),
                value: SourceAction::Sites,
                selected: false,
            });
            row = row.child(grouped_picker(
                frame_button("source-actions", false, cx)
                    .small()
                    .tooltip(g.source_tenant.clone())
                    .accessibility_label(format!("{} · {}", snap.name, g.data_actions))
                    .child(
                        div()
                            .max_w(if wide { rems(15.) } else { rems(7.5) })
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
                    SourceAction::Open => s.browse(win, cx),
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
        row = row.child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        );
        if let Some(ws) = &self.workspace {
            let snap = ws.estate.snapshot();
            if self.route.is_sheet() {
                let origin = self.previous().unwrap_or(Route::Overview);
                row = row.child(
                    frame_button("dismiss-sheet", false, cx)
                        .small()
                        .icon(Icon::new(IconName::ArrowLeft))
                        .label(azdocs::labels::fill(
                            &g.review_return,
                            &[("name", &origin.item(cx).0)],
                        ))
                        .on_click(cx.listener(|s, _, win, cx| s.dismiss_sheet(win, cx))),
                );
            } else if self.route == Route::Explore
                && let Some(previous) = self.previous()
                && !previous.resources()
            {
                row = row.child(
                    frame_button("return-to-list", false, cx)
                        .small()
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
                    frame_button("coverage-warning", false, cx)
                        .small()
                        .tooltip(g.overview_note.clone())
                        .accessibility_label(g.overview_note.clone())
                        .icon(
                            Icon::new(IconName::TriangleAlert)
                                .small()
                                .text_color(p.warning),
                        )
                        .on_click(cx.listener(|s, _, win, cx| {
                            s.show(Route::Changes, win, cx);
                            if let Some(ws) = &s.workspace {
                                ws.reviews[2].update(cx, |r, cx| r.show_health(cx));
                            }
                        })),
                );
            }
            if self.route.workspace() == Route::Estate {
                let open = ws.maps.read(cx).tree_open();
                row = row.child(
                    frame_button("toggle-tree", open, cx)
                        .small()
                        .toggled(open)
                        .icon(Icon::new(IconName::PanelLeft))
                        .accessibility_label(g.show_tree.clone())
                        .tooltip(g.show_tree.clone())
                        .when(wide, |b| b.label(g.show_tree.clone()))
                        .on_click(cx.listener(|s, _, _, cx| {
                            if let Some(ws) = &s.workspace {
                                ws.maps.update(cx, |m, cx| m.toggle_sidebar(cx));
                            }
                        })),
                );
            }
        }
        row.child(
            frame_button("find", self.finding, cx)
                .small()
                .icon(Icon::new(IconName::Search))
                .accessibility_label(g.find.clone())
                .when(wide, |b| b.label(g.find.clone()))
                .tooltip(g.snapshot_search.clone())
                .on_click(cx.listener(|s, _, win, cx| s.start_find(win, cx))),
        )
        .child(
            frame_button("exports", self.route == Route::Exports, cx)
                .small()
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

    pub(super) fn sidebar(&self, ws: &Workspace, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let g = &w.gpui;
        let e = &ws.estate;
        let change_total = ws.reviews[2]
            .read(cx)
            .change_total(ws.maps.read(cx).initial_change_total(), cx);

        let nav_item = |route: Route, title: &str, badge: Option<usize>| {
            let active = self.route == route;
            let icon = route.item(cx).2;
            frame_button(route.id(), active, cx)
                .small()
                .w_full()
                .h_8()
                .px_2()
                .justify_start()
                .toggled(active)
                .tooltip(format!("{title} · {}", route.shortcut(win, cx)))
                .accessibility_label(title.to_owned())
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(icon).small().text_color(if active {
                            p.ice
                        } else {
                            p.muted
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if active { p.ink } else { p.muted })
                                .child(title.to_owned()),
                        )
                        .when_some(badge.filter(|&n| n > 0), |row, n| {
                            row.child(
                                div()
                                    .rounded_md()
                                    .px_1p5()
                                    .bg(p.lift)
                                    .text_xs()
                                    .text_color(if active { p.ink } else { p.muted })
                                    .child(n.to_string()),
                            )
                        }),
                )
                .on_click(cx.listener(move |s, _, win, cx| s.workspace_route(route, win, cx)))
        };

        let section_heading = |title: &str| {
            div()
                .px_2()
                .pt_2()
                .pb_0p5()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(title.to_owned())
        };

        v_flex()
            .w(rems(12.5))
            .flex_none()
            .bg(p.navy)
            .text_color(p.ink)
            .border_r_1()
            .border_color(p.lift)
            .p_2()
            .gap_1()
            .child(nav_item(Route::Overview, &g.snapshot_summary, None))
            .child(section_heading(&d.nav.browse))
            .child(nav_item(
                Route::Estate,
                &w.common.columns.resources,
                Some(e.rows.len()),
            ))
            .child(nav_item(Route::Explore, &g.connections, None))
            .child(nav_item(Route::Regions, &d.nav.regions, None))
            .child(nav_item(Route::Queries, &g.collected_data, None))
            .child(section_heading(&d.nav.review))
            .child(nav_item(
                Route::Findings,
                &d.nav.findings,
                Some(e.findings.len()),
            ))
            .child(nav_item(Route::Governance, &g.tags_view, None))
            .child(nav_item(Route::Changes, &d.nav.history, change_total))
            .child(div().flex_1())
            .child(
                v_flex()
                    .pt_2()
                    .gap_1()
                    .border_t_1()
                    .border_color(p.lift)
                    .child(
                        frame_button("sidebar-open-data", false, cx)
                            .small()
                            .w_full()
                            .h_8()
                            .px_2()
                            .justify_start()
                            .icon(Icon::new(IconName::FolderOpen).small().text_color(p.muted))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted)
                                    .child(d.shell.open_data.clone()),
                            )
                            .on_click(cx.listener(|s, _, win, cx| s.browse(win, cx))),
                    )
                    .child(
                        frame_button("sidebar-collect", false, cx)
                            .small()
                            .w_full()
                            .h_8()
                            .px_2()
                            .justify_start()
                            .icon(Icon::new(IconName::RefreshCw).small().text_color(p.muted))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted)
                                    .child(d.shell.collect.clone()),
                            )
                            .on_click(cx.listener(|s, _, win, cx| s.open_collection(win, cx))),
                    ),
            )
    }
    pub(super) fn start_find(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() {
            return;
        }
        self.toggle(false, win, cx);
        self.finding = true;
        self.find_cursor = 0;
        self.find_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.finder.update(cx, |f, cx| f.set_value("", win, cx));
        self.finder.focus_handle(cx).focus(win, cx);
        cx.notify();
    }
    pub(super) fn find_matches(&self, cx: &App) -> Vec<usize> {
        let Some(ws) = &self.workspace else {
            return Vec::new();
        };
        let query = self.finder.read(cx).value().trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        ws.estate
            .rows
            .iter()
            .enumerate()
            .filter_map(|(ix, r)| r.search.contains(&query).then_some(ix))
            .collect()
    }
    pub(super) fn step_find(&mut self, delta: isize, cx: &mut Context<Self>) {
        let total = self.find_matches(cx).len();
        if total == 0 {
            self.find_cursor = 0;
            return;
        }
        self.find_cursor = (self.find_cursor as isize + delta).rem_euclid(total as isize) as usize;
        self.find_scroll
            .scroll_to_item(self.find_cursor, ScrollStrategy::Nearest);
        cx.notify();
    }
    pub(super) fn find_results(&mut self, open: bool, win: &mut Window, cx: &mut Context<Self>) {
        let q = self.finder.read(cx).value();
        if open && !q.trim().is_empty() {
            let matches = self.find_matches(cx);
            if let Some(&ix) = matches.get(self.find_cursor).or_else(|| matches.first())
                && let Some(ws) = &self.workspace
            {
                let id = ws.estate.rows[ix].resource.id.clone();
                self.open_resource(&id, win, cx);
                return;
            }
        }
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
    pub(super) fn find_panel(&self, ws: &Workspace, cx: &Context<Self>) -> impl IntoElement {
        let g = &words(cx).gpui;
        let p = palette(cx);
        let query = self.finder.read(cx).value().trim().to_lowercase();
        let e = ws.estate.clone();
        let matches = self.find_matches(cx);
        let total = matches.len();
        let cursor = self.find_cursor.min(total.saturating_sub(1));
        let items = uniform_list(
            "find-results",
            total,
            cx.processor(move |_s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| {
                        let ix = matches[pos];
                        let row = &e.rows[ix];
                        let id = row.resource.id.clone();
                        let active = pos == cursor;
                        choice(("find-match", ix), active, cx)
                            .w_full()
                            .h_11()
                            .px_2()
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
                                            .font_weight(if active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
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

        div()
            .id("find-scrim")
            .absolute()
            .inset_0()
            .bg(p.navy.opacity(0.45))
            .flex()
            .justify_center()
            .items_start()
            .pt(rems(3.))
            .px_4()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, win, cx| {
                    s.finding = false;
                    s.focus.focus(win, cx);
                    cx.notify();
                }),
            )
            .child(
                v_flex()
                    .id("find-palette")
                    .w_full()
                    .max_w(rems(44.))
                    .max_h(rems(32.))
                    .rounded_xl()
                    .bg(p.panel)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .p_4()
                    .gap_3()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .capture_key_down(cx.listener(|s, event: &KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "down" => {
                                s.step_find(1, cx);
                                cx.stop_propagation();
                            }
                            "up" => {
                                s.step_find(-1, cx);
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    }))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().flex_1().child(search(
                                "global-search",
                                &self.finder,
                                &g.snapshot_search,
                            )))
                            .child(
                                Button::new("cancel-find")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::X))
                                    .accessibility_label(words(cx).desktop.shell.dismiss.clone())
                                    .on_click(cx.listener(|s, _, win, cx| {
                                        s.finding = false;
                                        s.focus.focus(win, cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(!query.is_empty(), |v| {
                        v.child(
                            h_flex().justify_between().items_center().child(
                                Button::new("all-matches")
                                    .small()
                                    .label(azdocs::labels::fill(
                                        &g.match_count,
                                        &[("count", &total)],
                                    ))
                                    .on_click(
                                        cx.listener(|s, _, win, cx| s.find_results(false, win, cx)),
                                    ),
                            ),
                        )
                    })
                    .child(
                        div()
                            .w_full()
                            .h(if query.is_empty() {
                                rems(3.)
                            } else {
                                rems(20.)
                            })
                            .min_h_0()
                            .map(|v| {
                                if query.is_empty() {
                                    v.flex()
                                        .items_center()
                                        .justify_center()
                                        .child(caption(&g.snapshot_search, cx))
                                } else if total == 0 {
                                    v.flex()
                                        .items_center()
                                        .justify_center()
                                        .child(caption(&g.no_match_find, cx))
                                } else {
                                    v.child(items).vertical_scrollbar(&self.find_scroll)
                                }
                            }),
                    ),
            )
    }
}
