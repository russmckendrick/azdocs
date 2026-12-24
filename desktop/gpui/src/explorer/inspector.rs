use super::*;
use crate::record::{self, Jump, Tab};
use gpui_kit::component::Disableable;
use gpui_kit::component::progress::ProgressCircle;
use std::collections::BTreeMap;

impl Explorer {
    fn breakdown_list(
        &self,
        title: &str,
        items: &BTreeMap<String, usize>,
        types: bool,
        cx: &Context<Self>,
    ) -> Div {
        let p = palette(cx);
        let mut sorted = items.iter().collect::<Vec<_>>();
        sorted.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        const PAGE: usize = 20;
        let key = usize::from(types);
        let start = self.pages[key].min(items.len().saturating_sub(1) / PAGE) * PAGE;
        let end = (start + PAGE).min(items.len());
        let page = &words(cx).desktop.overview.atlas;
        let panel = group(cx)
            .px_1p5()
            .py_1p5()
            .gap_0p5()
            .when(items.len() > PAGE, |v| {
                v.child(
                    h_flex()
                        .justify_between()
                        .child(
                            Button::new(("prev-facet", key))
                                .small()
                                .ghost()
                                .disabled(start == 0)
                                .tooltip(page.previous.clone())
                                .icon(Icon::new(IconName::ChevronLeft))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.pages[key] = start.saturating_sub(PAGE) / PAGE;
                                    cx.notify()
                                })),
                        )
                        .child(div().text_xs().text_color(p.secondary).child(fill(
                            &page.page,
                            &[
                                ("start", &(start + 1)),
                                ("end", &end),
                                ("total", &items.len()),
                            ],
                        )))
                        .child(
                            Button::new(("next-facet", key))
                                .small()
                                .ghost()
                                .disabled(end == items.len())
                                .tooltip(page.next.clone())
                                .icon(Icon::new(IconName::ChevronRight))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.pages[key] = start / PAGE + 1;
                                    cx.notify()
                                })),
                        ),
                )
            })
            .children(
                sorted
                    .into_iter()
                    .skip(start)
                    .take(PAGE)
                    .map(|(name, &total)| {
                        let key = if types { "type" } else { "location" };
                        let filter = if types {
                            &self.model.filters.kind
                        } else {
                            &self.model.filters.location
                        };
                        let selected = filter.as_ref() == Some(name);
                        let value = (!selected).then(|| name.clone());
                        let ratio = total as f32 / self.model.results.visible.len().max(1) as f32;
                        let icon = if types {
                            self.kind_icons.get(name)
                        } else {
                            None
                        };
                        v_flex()
                            .gap_1()
                            .child(
                                row(
                                    SharedString::from(format!("facet-{key}-{name}")),
                                    selected,
                                    cx,
                                )
                                .w_full()
                                .px_1p5()
                                .accessibility_label(name.clone())
                                .tooltip(name.clone())
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .w_full()
                                        .when_some(icon, |row, icon| row.child(art(icon)))
                                        .when(!types, |row| {
                                            row.child(
                                                Icon::new(IconName::MapPin)
                                                    .small()
                                                    .text_color(on_row(selected, p.secondary, cx)),
                                            )
                                        })
                                        .child(div().flex_1().truncate().child(name.clone()))
                                        .child(total.to_string()),
                                )
                                .on_click(cx.listener(
                                    move |s, _, _, cx| {
                                        if types {
                                            s.model.filters.kind = value.clone()
                                        } else {
                                            s.model.filters.location = value.clone()
                                        }
                                        s.refresh(cx);
                                    },
                                )),
                            )
                            .when(!types, |v| {
                                v.child(
                                    bar(
                                        SharedString::from(format!("facet-bar-{name}")),
                                        ratio,
                                        p.resources,
                                        cx,
                                    )
                                    .mx_1p5()
                                    .mb_1(),
                                )
                            })
                    }),
            );
        titled(title, Some(items.len()), panel, cx)
    }

    fn breakdown(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let result = &self.model.results;
        let total = result.visible.len();
        let percent = azdocs::report::governance::percent(result.tagged, total) as f32;
        if total == 0 {
            return empty(&w.desktop.estate.empty_title, "", cx);
        }
        let scope_portal = match self.model.filters.scope {
            Scope::All => None,
            Scope::Subscription(ix) => self.model.estate.subscriptions.get(ix).and_then(|sub| {
                azdocs::model::azure_portal_url(
                    &self.model.estate.snapshot().tenant,
                    &format!("/subscriptions/{}", sub.id),
                )
            }),
            Scope::Group(ix) => self.model.estate.groups.get(ix).and_then(|group| {
                if group.name == w.common.subscription_scope {
                    azdocs::model::azure_portal_url(
                        &self.model.estate.snapshot().tenant,
                        &format!("/subscriptions/{}", group.subscription),
                    )
                } else {
                    azdocs::model::azure_portal_url(
                        &self.model.estate.snapshot().tenant,
                        &format!(
                            "/subscriptions/{}/resourceGroups/{}",
                            group.subscription, group.name
                        ),
                    )
                }
            }),
        };
        let portal_label = w.gpui.open_in_portal.clone();
        let shares = [
            (&w.desktop.estate.tagged, result.tagged),
            (&w.desktop.estate.untagged, total - result.tagged),
        ]
        .map(|(label, n)| div().py_1().child(pair(label, n, cx)).into_any_element());
        v_flex()
            .px_3()
            .pb_4()
            .gap_4()
            .when_some(scope_portal, |v, url| {
                v.child(
                    plain("open-scope-portal")
                        .self_center()
                        .icon(Icon::new(IconName::ExternalLink).small())
                        .label(portal_label.clone())
                        .tooltip(format!("{portal_label} · {url}"))
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            })
            .child(titled(
                &w.common.columns.tag_coverage,
                None,
                group(cx).child(
                    h_flex()
                        .py_2()
                        .gap_4()
                        .child(
                            ProgressCircle::new("coverage")
                                .size_16()
                                .color(p.success)
                                .value(percent)
                                .accessibility_label(w.common.columns.tag_coverage.clone())
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(format!("{percent}%")),
                                ),
                        )
                        .child(rows(shares, (0., 0.), cx).flex_1()),
                ),
                cx,
            ))
            .child(self.breakdown_list(&w.desktop.estate.types, &result.types, true, cx))
            .child(self.breakdown_list(&w.desktop.estate.locations, &result.locations, false, cx))
    }

    fn detail(&self, ix: usize, cx: &Context<Self>) -> Div {
        let e = &self.model.estate;
        v_flex()
            .px_3()
            .pb_4()
            .gap_3p5()
            .child(record::identity(
                e,
                ix,
                &self.icons[&e.rows[ix].resource.azure_type],
                cx,
            ))
            .child(record::tabs(
                self.tab,
                None,
                cx,
                cx.processor(|s, t, _, cx| {
                    s.tab = t;
                    cx.notify()
                }),
            ))
            .child(
                h_flex()
                    .self_center()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .child(
                        plain("resource-map")
                            .icon(Icon::new(IconName::Network).small())
                            .label(words(cx).gpui.show_map.clone())
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Jump::Map(ix)))),
                    )
                    .child(
                        plain("resource-changes")
                            .label(words(cx).gpui.recorded_changes.clone())
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Jump::Changes(ix)))),
                    ),
            )
            .child(record::body(
                e,
                ix,
                self.tab,
                cx,
                cx.processor(|_, j, _, cx| cx.emit(j)),
            ))
    }

    pub(super) fn inspector(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = &words(cx).desktop;
        let selected = self.model.selection.active;
        let (id, title, body) = if let Some(ix) = selected {
            (
                self.model.estate.rows[ix].resource.id.clone(),
                &self.model.estate.rows[ix].resource.name,
                self.detail(ix, cx),
            )
        } else {
            ("summary".into(), &w.estate.breakdown, self.breakdown(cx))
        };
        let resource = selected.is_some();
        v_flex()
            .w(px(match (resource, narrow) {
                (true, false) => 332.,
                (true, true) => 300.,
                (false, false) => 264.,
                (false, true) => 236.,
            }))
            .flex_none()
            .bg(p.canvas)
            .border_l(HAIR)
            .border_color(p.line)
            .child(
                h_flex()
                    .flex_none()
                    .pl_6()
                    .pr_2()
                    .h_10()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            // A resource is named under its picture.
                            .when(!resource, |v| v.child(title.clone())),
                    )
                    .child(
                        Button::new("close-inspector")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::X))
                            .accessibility_label(w.shell.dismiss.clone())
                            .on_click(cx.listener(|s, _, window, cx| {
                                s.tab = Tab::Details;
                                s.model.selection.clear();
                                s.breakdown = false;
                                s.table_focus.focus(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(id))
                    .min_h_0()
                    .flex_1()
                    .overflow_y_scrollbar()
                    .child(body),
            )
    }
}
