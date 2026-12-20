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
        v_flex()
            .gap_1()
            .border_t_1()
            .border_color(p.line)
            .p_4()
            .child(
                h_flex()
                    .mb_2()
                    .justify_between()
                    .child(caption(title, cx))
                    .child(count(items.len(), cx)),
            )
            .when(items.len() > PAGE, |v| {
                v.child(
                    h_flex()
                        .rounded_md()
                        .bg(p.canvas)
                        .justify_between()
                        .child(
                            Button::new(("prev-facet", key))
                                .small()
                                .ghost()
                                .disabled(start == 0)
                                .tooltip(page.previous.clone())
                                .icon(Icon::new(IconName::ArrowLeft))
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
                                .icon(Icon::new(IconName::ArrowRight))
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
                                choice(
                                    SharedString::from(format!("facet-{key}-{name}")),
                                    selected,
                                    cx,
                                )
                                .small()
                                .h_8()
                                .w_full()
                                .px_1()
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
                                                    .text_color(p.secondary),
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
                                v.child(bar(
                                    SharedString::from(format!("facet-bar-{name}")),
                                    ratio,
                                    p.accent,
                                    cx,
                                ))
                            })
                    }),
            )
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
                record::azure_portal_url(
                    &self.model.estate.snapshot().tenant,
                    &format!("/subscriptions/{}", sub.id),
                )
            }),
            Scope::Group(ix) => self.model.estate.groups.get(ix).and_then(|group| {
                if group.name == w.common.subscription_scope {
                    record::azure_portal_url(
                        &self.model.estate.snapshot().tenant,
                        &format!("/subscriptions/{}", group.subscription),
                    )
                } else {
                    record::azure_portal_url(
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
        v_flex()
            .when_some(scope_portal, |v, url| {
                v.child(
                    div().px_4().pt_3().child(
                        Button::new("open-scope-portal")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::ExternalLink))
                            .label(portal_label.clone())
                            .tooltip(format!("{portal_label} · {url}"))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    ),
                )
            })
            .child(
                v_flex()
                    .p_4()
                    .gap_4()
                    .child(caption(&w.common.columns.tag_coverage, cx))
                    .child(
                        h_flex()
                            .gap_4()
                            .child(
                                ProgressCircle::new("coverage")
                                    .size_20()
                                    .color(p.success)
                                    .value(percent)
                                    .accessibility_label(w.common.columns.tag_coverage.clone())
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_base()
                                            .child(format!("{percent}%")),
                                    ),
                            )
                            .child(
                                v_flex().flex_1().gap_2().children(
                                    [
                                        (&w.desktop.estate.tagged, result.tagged),
                                        (&w.desktop.estate.untagged, total - result.tagged),
                                    ]
                                    .map(|(label, n)| {
                                        h_flex()
                                            .justify_between()
                                            .text_xs()
                                            .child(label.clone())
                                            .child(n.to_string())
                                    }),
                                ),
                            ),
                    ),
            )
            .child(self.breakdown_list(&w.desktop.estate.types, &result.types, true, cx))
            .child(self.breakdown_list(&w.desktop.estate.locations, &result.locations, false, cx))
    }

    fn detail(&self, ix: usize, cx: &Context<Self>) -> Div {
        let e = &self.model.estate;
        v_flex()
            .p_4()
            .gap_3()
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
                Button::new("resource-changes")
                    .small()
                    .ghost()
                    .self_start()
                    .label(words(cx).gpui.recorded_changes.clone())
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Jump::Changes(ix)))),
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
        v_flex()
            .w(if selected.is_some() {
                if narrow { rems(20.5) } else { rems(24.) }
            } else if narrow {
                rems(15.)
            } else {
                rems(17.)
            })
            .flex_none()
            .bg(p.panel)
            .border_l_1()
            .border_color(p.border)
            .child(
                h_flex()
                    .flex_none()
                    .px_4()
                    .h_12()
                    .justify_between()
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_base()
                            .child(title.clone()),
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
