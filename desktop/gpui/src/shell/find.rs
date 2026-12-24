//! One palette for everything: go to a view, or open a resource.
use super::*;
use gpui_kit::component::input::Input;

#[derive(Clone, Copy)]
pub(super) enum Hit {
    View(Route),
    Resource(usize),
}

impl Route {
    /// Other words people use for this view, such as the names it had before.
    fn answers_to(self, query: &str, cx: &App) -> bool {
        let w = words(cx);
        let n = &w.desktop.nav;
        let has = |name: &str| name.to_lowercase().contains(query);
        has(&self.title(cx))
            || match self {
                Self::Estate => has(&w.gpui.estate_inventory) || has(&w.common.columns.resources),
                Self::Explore => has(&n.topology) || has(&w.gpui.connections),
                Self::Governance => has(&n.governance),
                Self::Exports => has(&n.exports) || has(&w.gpui.publish_before),
                Self::Iac => {
                    has(&w.gpui.publish_before)
                        || w.gpui.iac_presets.values().any(|v| has(&v.label))
                }
                Self::Timeline => has(&w.gpui.show_history),
                Self::Collected => has(&w.gpui.collected_data) || has(&n.inventory),
                _ => false,
            }
    }
}

impl Shell {
    pub(super) fn start_find(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() {
            return;
        }
        self.finding = true;
        self.find_cursor = 0;
        self.find_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.finder.update(cx, |f, cx| f.set_value("", win, cx));
        self.finder.focus_handle(cx).focus(win, cx);
        cx.notify();
    }

    /// Views first: there are few of them and they are named by what is typed.
    pub(super) fn find_matches(&self, cx: &App) -> Vec<Hit> {
        let Some(ws) = &self.workspace else {
            return Vec::new();
        };
        let query = self.finder.read(cx).value().trim().to_lowercase();
        let mut hits: Vec<_> = Place::ALL
            .iter()
            .flat_map(|place| place.views())
            .filter(|route| query.is_empty() || route.answers_to(&query, cx))
            .map(|route| Hit::View(*route))
            .collect();
        if !query.is_empty() {
            hits.extend(
                ws.estate
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.search.contains(&query))
                    .map(|(ix, _)| Hit::Resource(ix)),
            );
        }
        hits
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

    fn open_hit(&mut self, hit: Hit, win: &mut Window, cx: &mut Context<Self>) {
        match hit {
            Hit::View(route) => self.workspace_route(route, win, cx),
            Hit::Resource(ix) => {
                if let Some(ws) = &self.workspace {
                    let id = ws.estate.rows[ix].resource.id.clone();
                    self.open_resource(&id, win, cx);
                }
            }
        }
    }

    pub(super) fn open_found(&mut self, map: bool, win: &mut Window, cx: &mut Context<Self>) {
        let hits = self.find_matches(cx);
        match hits.get(self.find_cursor).or_else(|| hits.first()) {
            Some(&Hit::Resource(ix)) if map => self.show_on_map(ix, win, cx),
            Some(&hit) => self.open_hit(hit, win, cx),
            None => {}
        }
    }

    /// Carries the search over to the resource list.
    fn list_found(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let q = self.finder.read(cx).value();
        if self.route == Route::Estate {
            self.remember(cx);
        }
        self.search_inventory(win, cx);
        if let Some(ws) = &self.workspace {
            ws.explorer.update(cx, |ex, cx| {
                ex.clear_linked_filters(win, cx);
                ex.find(&q, win, cx);
            });
        }
        cx.notify();
    }

    fn cancel_find(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        self.focus.focus(win, cx);
        cx.notify();
    }

    pub(super) fn find_panel(&self, ws: &Workspace, cx: &Context<Self>) -> impl IntoElement {
        let g = &words(cx).gpui;
        let p = palette(cx);
        let e = ws.estate.clone();
        let matches = self.find_matches(cx);
        let total = matches.len();
        let resources = matches
            .iter()
            .filter(|hit| matches!(hit, Hit::Resource(_)))
            .count();
        let cursor = self.find_cursor.min(total.saturating_sub(1));
        let items = uniform_list(
            "find-results",
            total,
            cx.processor(move |_s, range: std::ops::Range<usize>, win, cx| {
                range
                    .map(|pos| {
                        let hit = matches[pos];
                        let active = pos == cursor;
                        let (name, detail, icon, id) = match hit {
                            Hit::View(route) => (
                                route.title(cx),
                                vec![if route == route.place().views()[0] {
                                    route.place().shortcut(win, cx)
                                } else {
                                    String::new()
                                }],
                                Some(route.item(cx).1),
                                ElementId::from(("find-view", route as usize)),
                            ),
                            Hit::Resource(ix) => {
                                let row = &e.rows[ix];
                                (
                                    row.resource.name.clone(),
                                    vec![row.kind.clone(), e.groups[row.group].name.clone()],
                                    None,
                                    ElementId::from(("find-match", ix)),
                                )
                            }
                        };
                        row(id, active, cx)
                            .w_full()
                            .h(px(34.))
                            .px(px(10.))
                            .accessibility_label(name.clone())
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_3()
                                    .when_some(icon, |v, icon| {
                                        v.child(
                                            Icon::new(icon)
                                                .size(px(17.))
                                                .text_color(on_row(active, p.accent, cx)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(name),
                                    )
                                    .children(detail.iter().map(|text| {
                                        div()
                                            .max_w(relative(0.3))
                                            .truncate()
                                            .text_xs()
                                            .text_color(on_row(active, p.secondary, cx))
                                            .child(text.clone())
                                    }))
                                    .when_some(
                                        match hit {
                                            Hit::Resource(ix) => Some(ix),
                                            Hit::View(_) => None,
                                        },
                                        |v, ix| {
                                            v.child(
                                                record::map_button(
                                                    ("find-map", ix),
                                                    &e.rows[ix].resource.name,
                                                    on_row(active, p.secondary, cx),
                                                    cx,
                                                )
                                                .on_click(cx.listener(move |s, _, win, cx| {
                                                    cx.stop_propagation();
                                                    s.show_on_map(ix, win, cx)
                                                })),
                                            )
                                        },
                                    ),
                            )
                            .on_click(cx.listener(move |s, _, win, cx| s.open_hit(hit, win, cx)))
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
            .bg(black().opacity(0.12))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(104.))
            .px_4()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, win, cx| s.cancel_find(win, cx)),
            )
            .child(
                v_flex()
                    .id("find-palette")
                    .occlude()
                    .w_full()
                    .max_w(px(600.))
                    .rounded(px(18.))
                    .bg(p.popover)
                    .border(HAIR)
                    .border_color(p.border)
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(24.), black().opacity(0.3)).blur_radius(px(32.)),
                    ])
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
                            .flex_none()
                            .h(px(54.))
                            .px(px(18.))
                            .gap_2()
                            .border_b(HAIR)
                            .border_color(p.line)
                            .child(
                                Icon::new(IconName::Search)
                                    .size(px(20.))
                                    .text_color(p.secondary),
                            )
                            .child(
                                Input::new(&self.finder)
                                    .id("global-search")
                                    .aria_label(g.find_anything.clone())
                                    .appearance(false)
                                    .cleanable(true)
                                    .large()
                                    .flex_1()
                                    .text_size(px(18.)),
                            )
                            .child(
                                Button::new("cancel-find")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::X))
                                    .accessibility_label(words(cx).desktop.shell.dismiss.clone())
                                    .on_click(cx.listener(|s, _, win, cx| s.cancel_find(win, cx))),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(rems(20.))
                            .max_h(relative(0.6))
                            .p_2()
                            .map(|v| {
                                if total == 0 {
                                    v.flex()
                                        .items_center()
                                        .justify_center()
                                        .child(caption(&g.no_match_find, cx))
                                } else {
                                    v.child(items).vertical_scrollbar(&self.find_scroll)
                                }
                            }),
                    )
                    .when(resources > 0, |v| {
                        v.child(
                            h_flex()
                                .flex_none()
                                .px_3()
                                .py_2()
                                .border_t(HAIR)
                                .border_color(p.line)
                                .child(
                                    plain("all-matches")
                                        .label(azdocs::labels::fill(
                                            &g.match_count,
                                            &[("count", &resources)],
                                        ))
                                        .on_click(
                                            cx.listener(|s, _, win, cx| s.list_found(win, cx)),
                                        ),
                                ),
                        )
                    }),
            )
    }
}
