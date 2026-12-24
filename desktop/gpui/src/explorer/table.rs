use super::*;
use crate::record::{self, Jump};

// Sizing the columns from the space above their minima keeps the same
// proportions when a side pane opens. Compact mode folds Location into Type.
const MINIMUMS: [f32; 4] = [6., 4., 5., 6.5];
const DEFAULTS: [[f32; 4]; 2] = [[0.47, 0.34, 0.19, 0.], [0.60, 0.40, 0., 0.]];
const DIVIDER: f32 = 0.75;
/// The way to the map, after the last column.
const PLACE: f32 = 1.75;

pub(super) struct ColumnWidths {
    weights: [[f32; 4]; 2],
    origin: Option<(Pixels, [f32; 4])>,
}

impl Default for ColumnWidths {
    fn default() -> Self {
        Self {
            weights: DEFAULTS,
            origin: None,
        }
    }
}

#[derive(Clone, Copy)]
struct Resize {
    owner: EntityId,
    left: usize,
    right: usize,
    compact: bool,
}

impl Render for Resize {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Explorer {
    fn divider(
        &self,
        left: usize,
        name: &str,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let mode = usize::from(compact);
        let resize = Resize {
            owner: cx.entity_id(),
            left,
            right: if compact && left == 1 { 3 } else { left + 1 },
            compact,
        };
        let p = palette(cx);
        let label = fill(&words(cx).gpui.resize_column, &[("name", &name)]);
        h_flex()
            .id(("resize-resource-column", left))
            .test_support()
            .aria_label(label)
            .w(rems(DIVIDER))
            .h_6()
            .flex_none()
            .justify_center()
            .cursor_col_resize()
            .hover(|s| s.bg(p.hover))
            .child(div().w(HAIR).h_3p5().bg(p.border))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        s.columns.weights[mode] = DEFAULTS[mode];
                        cx.notify();
                    }
                    s.columns.origin = Some((e.position.x, s.columns.weights[mode]));
                }),
            )
            .on_drag(resize, |drag, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| *drag)
            })
            .on_drag_move(
                cx.listener(move |s, event: &DragMoveEvent<Resize>, window, cx| {
                    let drag = event.drag(cx);
                    if drag.owner != cx.entity_id() || drag.left != left || drag.compact != compact
                    {
                        return;
                    }
                    let Some((start, weights)) = s.columns.origin else {
                        return;
                    };
                    let width = s.scroll.0.borrow().base_handle.bounds().size.width;
                    let fixed = MINIMUMS.iter().sum::<f32>() + 2. + PLACE + 4. * DIVIDER
                        - if compact { MINIMUMS[2] + DIVIDER } else { 0. };
                    let available = width - window.rem_size() * fixed;
                    if available <= px(0.) {
                        return;
                    }
                    let delta = ((event.event.position.x - start) / available)
                        .clamp(-weights[left], weights[drag.right]);
                    s.columns.weights[mode][left] = weights[left] + delta;
                    s.columns.weights[mode][drag.right] = weights[drag.right] - delta;
                    cx.notify();
                }),
            )
    }

    pub(super) fn choose_row(
        &mut self,
        pos: usize,
        extend: bool,
        additive: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model
            .selection
            .choose(&self.model.results.visible, pos, extend, additive);
        self.table_focus.focus(window, cx);
        self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn table(&self, compact: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let m = &self.model;
        // The rows are inset, so the heading adds that inset to their padding.
        let table = v_flex().flex_1().min_h_0().child(
            h_flex()
                .px(px(28.))
                .h_7()
                .flex_none()
                .border_b(HAIR)
                .border_color(p.line)
                .child(self.columns(None, compact, cx)),
        );
        if m.results.visible.is_empty() {
            return table.child(empty(
                if m.estate.rows.is_empty() {
                    &w.desktop.estate.no_stored_resources
                } else {
                    &w.desktop.estate.empty_title
                },
                &w.desktop.estate.empty_detail,
                cx,
            ));
        }
        let list = uniform_list(
            "resources",
            m.results.visible.len(),
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                let p = palette(cx);
                range
                    .map(|pos| {
                        let ix = s.model.results.visible[pos];
                        let row = &s.model.estate.rows[ix];
                        let selected = s.model.selection.rows.contains(&ix);
                        let c = &words(cx).common;
                        let summary = format!(
                            "{} · {}",
                            azdocs::labels::counted(
                                &c.counted,
                                row.issues.len(),
                                &c.plurals.finding
                            ),
                            azdocs::labels::counted(
                                &c.counted,
                                row.links.len(),
                                &c.plurals.relationship
                            ),
                        );
                        let label = format!(
                            "{} · {} · {} · {summary}",
                            row.resource.name, row.kind, row.location
                        );
                        h_flex()
                            .w_full()
                            .id(SharedString::from(format!("row-{}", row.resource.id)))
                            .test_support()
                            .role(Role::ListBoxOption)
                            .aria_label(label)
                            .aria_selected(selected)
                            .h(px(44.))
                            .px(px(14.))
                            .rounded(px(9.))
                            .when(selected, |r| r.bg(p.selection).text_color(p.on_fill))
                            .when(!selected, |r| r.hover(|r| r.bg(p.hover)))
                            .on_click(cx.listener(move |s, e: &ClickEvent, win, cx| {
                                let modifiers = e.modifiers();
                                s.choose_row(pos, modifiers.shift, modifiers.secondary(cx), win, cx)
                            }))
                            .child(s.columns(Some(ix), compact, cx))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        table.child(
            div().flex_1().min_h_0().px(px(14.)).py_1p5().child(
                div()
                    .size_full()
                    .relative()
                    .rounded(px(9.))
                    .id("inventory")
                    .test_support()
                    .role(Role::ListBox)
                    .aria_label(w.desktop.estate.list_aria.clone())
                    .track_focus(&self.table_focus)
                    .focus_visible(|s| s.border_1().border_color(p.accent))
                    .on_key_down(cx.listener(|s, e: &KeyDownEvent, window, cx| {
                        let modifiers = e.keystroke.modifiers;
                        if modifiers.secondary(cx) {
                            match e.keystroke.key.as_str() {
                                "a" => {
                                    s.model.selection.all(&s.model.results.visible);
                                    cx.notify();
                                }
                                "c" => s.copy_selection(cx),
                                _ => return,
                            }
                            cx.stop_propagation();
                            return;
                        }
                        if e.keystroke.key == "m" {
                            if let Some(ix) = s.model.selection.active {
                                cx.emit(Jump::Map(ix));
                                cx.stop_propagation();
                            }
                            return;
                        }
                        let rows = &s.model.results.visible;
                        let at = s
                            .model
                            .selection
                            .active
                            .and_then(|i| rows.iter().position(|&v| v == i));
                        let last = rows.len().saturating_sub(1);
                        let pos = match e.keystroke.key.as_str() {
                            "down" => at.map_or(0, |i| (i + 1).min(last)),
                            "up" => at.map_or(last, |i| i.saturating_sub(1)),
                            "home" => 0,
                            "end" => last,
                            "pageup" => at.unwrap_or(0).saturating_sub(10),
                            "pagedown" => (at.unwrap_or(0) + 10).min(last),
                            "enter" => at.unwrap_or(0),
                            _ => return,
                        };
                        if pos < rows.len() {
                            s.choose_row(pos, modifiers.shift, false, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(list)
                    .vertical_scrollbar(&self.scroll),
            ),
        )
    }
}

impl Explorer {
    fn heading(&self, sort: Sort, name: &str, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let f = &self.model.filters;
        let current = f.sort == sort;
        let id = match sort {
            Sort::Name => "sort-name",
            Sort::Type => "sort-type",
            Sort::Location => "sort-location",
            Sort::Issues => "sort-signals",
        };
        let direction = if f.descending {
            IconName::ArrowDown
        } else {
            IconName::ArrowUp
        };
        let help = &words(cx).desktop.estate;
        let tooltip = if sort == Sort::Issues {
            help.sort_findings.clone()
        } else {
            format!("{} · {name}", help.sort_aria)
        };
        div().child(
            Button::new(id)
                .ghost()
                .small()
                .w_full()
                .px_0()
                .accessibility_label(tooltip.clone())
                .tooltip(tooltip)
                .child(
                    h_flex()
                        .w_full()
                        .gap_1()
                        .when(sort == Sort::Issues, |v| v.justify_end())
                        .child(caption(name, cx).when(current, |v| v.text_color(p.accent)))
                        .when(current, |v| {
                            v.child(Icon::new(direction).size(px(11.)).text_color(p.accent))
                        }),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.sort_by(sort, cx);
                })),
        )
    }

    fn signals(&self, ix: usize, selected: bool, cx: &App) -> Div {
        let row = &self.model.estate.rows[ix];
        let p = palette(cx);
        let slot = |n: usize, icon, color: Hsla| {
            h_flex().flex_1().justify_end().when(n > 0, |v| {
                v.child(
                    h_flex()
                        .gap_1()
                        .child(
                            Icon::new(icon)
                                .size(px(13.))
                                .text_color(on_row(selected, color, cx)),
                        )
                        .child(
                            div()
                                .text_color(on_row(selected, p.secondary, cx))
                                .child(n.to_string()),
                        ),
                )
            })
        };
        let issues = row.issues.len();
        let links = row.links.len();
        if issues + links == 0 {
            return h_flex()
                .justify_end()
                .text_color(on_row(selected, p.secondary, cx))
                .child(words(cx).common.verdict.none.clone());
        }
        let max_severity = row
            .issues
            .iter()
            .map(|&i| self.model.estate.findings[i].severity)
            .min()
            .map(|s| severity_ink(s.as_str(), cx))
            .unwrap_or(p.warning_text);
        h_flex()
            .gap_1()
            .child(slot(issues, IconName::TriangleAlert, max_severity))
            .child(slot(links, IconName::GitBranch, p.secondary))
    }

    // All header and body cells use the same four tracks, even when the
    // virtual list measures a single isolated row or the inspector changes width.
    fn columns(&self, ix: Option<usize>, compact: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let c = &w.common.columns;
        let (resource, kind, location, signals) = if let Some(ix) = ix {
            let e = &self.model.estate;
            let row = &e.rows[ix];
            let group = &e.groups[row.group];
            let selected = self.model.selection.rows.contains(&ix);
            let quiet = on_row(selected, p.secondary, cx);
            let secondary = |text: &str| {
                div()
                    .truncate()
                    .text_xs()
                    .text_color(quiet)
                    .child(text.to_owned())
            };
            let resource = h_flex()
                .gap_3()
                .child(
                    img(self.icons[&row.resource.azure_type].clone())
                        .size(px(26.))
                        .flex_none()
                        .object_fit(ObjectFit::Contain),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(row.resource.name.clone()),
                        )
                        .when(!matches!(self.model.filters.scope, Scope::Group(_)), |v| {
                            let label = if matches!(self.model.filters.scope, Scope::All)
                                && e.subscriptions.len() > 1
                            {
                                let sub = e
                                    .subscriptions
                                    .iter()
                                    .find(|s| s.id == group.subscription)
                                    .map_or(&group.subscription, |s| &s.name);
                                format!("{sub} · {}", group.name)
                            } else {
                                group.name.clone()
                            };
                            v.child(secondary(&label))
                        }),
                );
            let kind = v_flex()
                .child(div().truncate().text_color(quiet).child(row.kind.clone()))
                .when(compact, |v| v.child(secondary(&row.location)));
            (
                resource,
                kind,
                div()
                    .truncate()
                    .text_color(quiet)
                    .child(row.location.clone()),
                self.signals(ix, selected, cx),
            )
        } else {
            (
                self.heading(Sort::Name, &c.resource, cx),
                self.heading(Sort::Type, &c.r#type, cx),
                self.heading(Sort::Location, &c.location, cx),
                self.heading(Sort::Issues, &w.desktop.estate.signals, cx),
            )
        };
        let weights = self.columns.weights[usize::from(compact)];
        let cell = |index: usize, content: Div| {
            content
                .flex_basis(rems(MINIMUMS[index]))
                .flex_grow(weights[index])
                .min_w_0()
                .overflow_hidden()
        };
        h_flex()
            .w_full()
            .when(ix.is_some(), |v| v.gap(rems(DIVIDER)))
            .child(cell(0, resource))
            .when(ix.is_none(), |v| {
                v.child(self.divider(0, &c.resource, compact, cx))
            })
            .child(cell(1, kind))
            .when(ix.is_none(), |v| {
                v.child(self.divider(1, &c.r#type, compact, cx))
            })
            .when(!compact, |v| {
                v.child(cell(2, location)).when(ix.is_none(), |v| {
                    v.child(self.divider(2, &c.location, compact, cx))
                })
            })
            .child(cell(3, signals))
            .child(
                h_flex()
                    .flex_none()
                    .w(rems(PLACE))
                    .when(ix.is_none(), |v| v.ml(rems(DIVIDER)))
                    .justify_end()
                    .when_some(ix, |v, ix| {
                        let row = &self.model.estate.rows[ix];
                        let selected = self.model.selection.rows.contains(&ix);
                        v.child(
                            record::map_button(
                                ("row-map", ix),
                                &row.resource.name,
                                on_row(selected, p.secondary, cx),
                                cx,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(Jump::Map(ix));
                                },
                            )),
                        )
                    }),
            )
    }
}
