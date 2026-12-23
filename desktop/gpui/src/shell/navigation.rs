//! The title bar: what is open on the left, find on the right.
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
        let wide = window.viewport_size().width >= window.rem_size() * 74.;
        let row = h_flex()
            .flex_none()
            .h_11()
            .px_3()
            .gap_1p5()
            .bg(p.navy)
            .text_color(p.ink)
            .border_b_1()
            .border_color(p.lift)
            .when(cfg!(target_os = "macos"), |h| h.pl(px(84.)))
            .child(azdocs_mark())
            .child(div().h_4().w_px().mx_1().bg(p.lift))
            .child(self.history_buttons(cx))
            .when_some(self.workspace.as_ref(), |row, ws| {
                row.child(self.source_menu(ws, wide, cx))
                    .child(self.snapshot_menu(ws, cx))
            })
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            );
        let Some(ws) = &self.workspace else {
            return row;
        };
        row.when(ws.estate.snapshot().status != "complete", |row| {
            row.child(
                frame_button("coverage-warning", false, cx)
                    .small()
                    .tooltip(g.overview_note.clone())
                    .accessibility_label(g.overview_note.clone())
                    .icon(
                        Icon::new(IconName::TriangleAlert)
                            .small()
                            .text_color(p.warning),
                    )
                    .on_click(cx.listener(|s, _, win, cx| s.show_health(win, cx))),
            )
        })
        .child(
            frame_button("find", self.finding, cx)
                .small()
                .icon(Icon::new(IconName::Search))
                .accessibility_label(g.find_anything.clone())
                .when(wide, |b| b.label(g.find_anything.clone()))
                .tooltip(format!(
                    "{} · {}",
                    g.find_anything,
                    window.keystroke_text_for(&SearchResources, cx)
                ))
                .on_click(cx.listener(|s, _, win, cx| s.start_find(win, cx))),
        )
    }

    fn source_menu(&self, ws: &Workspace, wide: bool, cx: &Context<Self>) -> impl IntoElement {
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
        let mut menu = vec![];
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
        let name = if e.path.is_some() {
            &snap.name
        } else {
            &g.sample_label
        };
        grouped_picker(
            frame_button("source-actions", false, cx)
                .small()
                .tooltip(g.tenant_menu.clone())
                .accessibility_label(format!("{} · {name}", g.tenant_menu))
                .child(
                    div()
                        .max_w(if wide { rems(15.) } else { rems(7.5) })
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                ),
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
        let mut menu = vec![MenuEntry::Section(g.snapshot_menu.clone())];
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
        let path = e.path.clone();
        let open = snap.id.clone();
        grouped_picker(
            frame_button("snapshot", false, cx)
                .small()
                .tooltip(g.snapshot_menu.clone())
                .label(snap.date.clone()),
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
