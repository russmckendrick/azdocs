//! The toolbar: where you are on the left, the views of the place in the middle,
//! find on the right. The tenant menu is here too, at the foot of the sidebar.
use super::*;

#[derive(Clone)]
enum SourceAction {
    Open(Source),
    Manage,
    Demo,
    Browse,
}

#[derive(Clone)]
enum SnapshotAction {
    Open(String),
    Window,
    Collect,
}

impl Shell {
    pub(super) fn header(&self, window: &Window, cx: &Context<Self>) -> Div {
        let g = &words(cx).gpui;
        let p = palette(cx);
        let compact = self.compact(window);
        let width = window.viewport_size().width - Self::side(compact);
        // Centred while there is room. When there is not, the title needs the
        // free space more than the views need the middle.
        let tight = width < px(800.);
        let drag = || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };
        let row = h_flex()
            .flex_none()
            .h(Self::BAR)
            .px(px(if tight { 10. } else { 14. }))
            .gap(px(if tight { 6. } else { 12. }))
            .bg(p.sheet)
            .border_b(HAIR)
            .border_color(p.line)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(if tight { 4. } else { 8. }))
                    .when(compact, |v| v.child(self.fold_button(cx)))
                    .child(self.history_buttons(cx))
                    .when_some(self.workspace.as_ref(), |v, ws| {
                        v.child(div().min_w_0().child(self.snapshot_menu(ws, cx)))
                    })
                    // An empty strip needs no gap before it.
                    .child(drag().ml(px(-8.))),
            );
        let Some(ws) = &self.workspace else {
            return row;
        };
        row.children(self.views(ws, tight, cx)).child(
            h_flex()
                .when(!tight || self.route.place().views().len() == 1, |v| {
                    v.flex_1().min_w_0()
                })
                .h_full()
                .gap(px(if tight { 4. } else { 8. }))
                .child(drag())
                .when(ws.estate.snapshot().status != "complete", |v| {
                    v.child(
                        bar_button("coverage-warning", IconName::TriangleAlert)
                            .text_color(p.warning_text)
                            .tooltip(g.overview_note.clone())
                            .accessibility_label(g.overview_note.clone())
                            .on_click(cx.listener(|s, _, win, cx| s.show_health(win, cx))),
                    )
                })
                .children(self.tree_button(ws, cx))
                .child(self.find_button(width >= px(1000.), window, cx)),
        )
    }

    fn find_button(&self, wide: bool, window: &Window, cx: &Context<Self>) -> Button {
        let g = &words(cx).gpui;
        let p = palette(cx);
        let keys = window.keystroke_text_for(&SearchResources, cx);
        plain("find")
            .h(px(30.))
            .px(px(11.))
            .accessibility_label(g.find_anything.clone())
            .tooltip(format!("{} · {keys}", g.find_anything))
            .child(
                h_flex()
                    .gap(px(7.))
                    .text_color(p.secondary)
                    .child(Icon::new(IconName::Search).small())
                    .when(wide, |v| {
                        v.w(px(196.))
                            .child(div().flex_1().truncate().child(g.find_anything.clone()))
                            .child(div().text_xs().child(keys))
                    }),
            )
            .on_click(cx.listener(|s, _, win, cx| s.start_find(win, cx)))
    }

    /// What is open: the tenant, and the database it was read from.
    pub(super) fn source_menu(
        &self,
        ws: &Workspace,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let w = words(cx);
        let g = &w.gpui;
        let e = &ws.estate;
        let snap = e.snapshot();
        let item = |label: &str, value| MenuEntry::Item {
            label: label.to_owned(),
            value,
            selected: false,
        };
        let mut tenants = vec![];
        if e.path.is_none() {
            if let Some(source) = &self.last_database {
                tenants.push(item(&g.open_latest, SourceAction::Open(source.clone())));
            }
        } else {
            let mut seen = std::collections::BTreeSet::from([&snap.tenant]);
            for entry in &e.snapshots {
                if seen.insert(&entry.tenant) {
                    let source = Source {
                        path: e.path.clone(),
                        snapshot: Some(entry.id.clone()),
                    };
                    tenants.push(item(&entry.name, SourceAction::Open(source)));
                }
            }
        }
        // The full path, or what to do next while there is none.
        let origin = match &e.path {
            Some(path) => path.display().to_string(),
            None => g.setup_source.clone(),
        };
        let mut menu = vec![MenuEntry::Section(origin.clone()), MenuEntry::Separator];
        if !tenants.is_empty() {
            menu.push(MenuEntry::Section(g.tenant_menu.clone()));
            menu.extend(tenants);
            menu.push(MenuEntry::Separator);
        }
        menu.push(item(&w.desktop.shell.open_data, SourceAction::Browse));
        if e.path.is_some() {
            menu.push(item(&g.demo, SourceAction::Demo));
        }
        menu.push(item(
            &w.desktop.settings.editor["tenants"],
            SourceAction::Manage,
        ));
        let name = &snap.name;
        let p = palette(cx);
        let read_only = !self.route.writes();
        let kind = match &e.path {
            Some(path) => path
                .file_name()
                .map_or_else(|| origin.clone(), |v| v.to_string_lossy().into_owned()),
            None => w.desktop.shell.preview_badge.clone(),
        };
        let detail = if e.path.is_some() && read_only {
            format!("{} · {kind}", g.read_only)
        } else {
            kind
        };
        let mark = azdocs_mark(cx).size(px(24.));
        grouped_picker_at(
            Anchor::BottomLeft,
            plain("source-actions")
                .bg(transparent_black())
                .w_full()
                .h(px(46.))
                .rounded(px(9.))
                .px(if compact { px(0.) } else { px(9.) })
                .tooltip(format!("{name} · {detail} · {origin}"))
                .accessibility_label(format!("{} · {name}", g.tenant_menu))
                .map(|b| {
                    if compact {
                        return b.child(mark);
                    }
                    b.child(
                        h_flex()
                            .w_full()
                            .gap(px(9.))
                            .child(mark)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_start()
                                    .child(
                                        div()
                                            .w_full()
                                            .truncate()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .truncate()
                                            .text_xs()
                                            .text_color(p.sidebar_muted)
                                            .child(detail),
                                    ),
                            )
                            .child(
                                Icon::new(IconName::ChevronsUpDown)
                                    .size(px(13.))
                                    .text_color(p.sidebar_muted),
                            ),
                    )
                }),
            menu,
            cx.processor(|s, action, win, cx| match action {
                SourceAction::Demo => s.load(Source::default(), win, cx),
                SourceAction::Open(source) => s.load(source, win, cx),
                SourceAction::Browse => s.browse(win, cx),
                SourceAction::Manage => {
                    s.show(Route::Settings, win, cx);
                    if let Some(ws) = &s.workspace {
                        ws.tools.update(cx, |t, cx| t.tenants(win, cx));
                    }
                }
            }),
        )
    }

    fn snapshot_menu(&self, ws: &Workspace, cx: &Context<Self>) -> impl IntoElement {
        let w = words(cx);
        let g = &w.gpui;
        let e = &ws.estate;
        let snap = e.snapshot();
        let mut dates = std::collections::BTreeMap::new();
        for entry in &e.snapshots {
            *dates.entry((&entry.name, &entry.date)).or_insert(0usize) += 1;
        }
        let complete = snap.status == "complete";
        let status = azdocs::labels::fill(
            &w.desktop.shell.status_snapshot,
            &[("status", &snap.status)],
        );
        let mut menu = vec![
            MenuEntry::Section(status.clone()),
            MenuEntry::Separator,
            MenuEntry::Section(g.snapshot_menu.clone()),
        ];
        for entry in e.snapshots.iter().filter(|s| s.tenant == snap.tenant) {
            let mut label = entry.date.clone();
            if dates[&(&entry.name, &entry.date)] > 1 {
                label.push_str(" · ");
                label.extend(entry.id.chars().take(8));
            }
            menu.push(MenuEntry::Item {
                label,
                value: SnapshotAction::Open(entry.id.clone()),
                selected: entry.id == snap.id,
            });
        }
        menu.push(MenuEntry::Separator);
        for (label, value) in [
            (&g.compare_window, SnapshotAction::Window),
            (&w.desktop.shell.collect, SnapshotAction::Collect),
        ] {
            menu.push(MenuEntry::Item {
                label: label.clone(),
                value,
                selected: false,
            });
        }
        let p = palette(cx);
        let path = e.path.clone();
        let open = snap.id.clone();
        grouped_picker_at(
            Anchor::TopLeft,
            Button::new("snapshot")
                .ghost()
                .h(px(40.))
                .min_w_0()
                .flex_shrink_1()
                .rounded(px(10.))
                .px_2()
                .accessibility_label(format!("{} · {}", g.snapshot_menu, snap.date))
                // The toolbar shortens the date when there are many views.
                .tooltip(format!("{} · {status}", snap.date))
                .child(
                    v_flex()
                        .min_w_0()
                        .items_start()
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_base()
                                .line_height(relative(1.2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.route.place().item(cx).0.to_owned()),
                        )
                        .child(
                            h_flex()
                                .max_w_full()
                                .min_w_0()
                                .gap_1()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(
                                    dot(if complete { p.success } else { p.warning })
                                        .flex_none()
                                        .size(px(6.)),
                                )
                                .child(div().min_w_0().truncate().child(
                                    if self.loading.is_some() {
                                        w.desktop.shell.loading_title.clone()
                                    } else {
                                        snap.date.clone()
                                    },
                                ))
                                .child(Icon::new(IconName::ChevronDown).flex_none().size(px(10.))),
                        ),
                ),
            menu,
            cx.processor(move |s, action, win, cx| match action {
                SnapshotAction::Open(id) if id == open => {}
                SnapshotAction::Open(id) => s.load(
                    Source {
                        path: path.clone(),
                        snapshot: Some(id),
                    },
                    win,
                    cx,
                ),
                SnapshotAction::Window => s.new_window(None, win, cx),
                SnapshotAction::Collect => s.open_collection(win, cx),
            }),
        )
    }
}
