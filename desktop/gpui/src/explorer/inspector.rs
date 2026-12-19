use super::*;
use azdocs::{
    labels::edge_label,
    model::{rows::cell_to_string, short_name},
};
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
        const PAGE: usize = 6;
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
        v_flex()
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
        let w = words(cx);
        let p = palette(cx);
        let c = &w.common.columns;
        let words = &w.desktop.record;
        let estate = &self.model.estate;
        let row = &estate.rows[ix];
        let r = &row.resource;
        let group = &estate.groups[row.group];
        let sub = estate
            .subscriptions
            .iter()
            .find(|s| s.id == group.subscription)
            .map_or(&group.subscription, |s| &s.name);
        let mut view = v_flex()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(art(&self.icons[&r.azure_type]))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(r.name.clone()),
                    ),
            )
            .when(!row.links.is_empty(), |v| {
                let id = r.id.clone();
                v.child(
                    primary("explore-resource")
                        .small()
                        .icon(Icon::new(IconName::GitBranch))
                        .label(fill(
                            words.explore_relationships.pick(row.links.len()),
                            &[("count", &row.links.len())],
                        ))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(Explore(crate::topology::TopologyMode::Neighbourhood {
                                resource_id: id.clone(),
                                depth: 1,
                                kind_classes: vec![],
                            }))
                        })),
                )
            })
            .child(field(&c.r#type, &row.kind, cx))
            .child(field(&c.location, &row.location, cx))
            .child(field(&c.subscription, sub, cx))
            .child(field(&c.resource_group, &group.name, cx))
            .child(
                Button::new("copy-id")
                    .outline()
                    .small()
                    .label(words.copy_id.clone())
                    .icon(Icon::new(IconName::Copy))
                    .on_click({
                        let id = r.display_id.clone();
                        move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(id.clone()))
                    }),
            );
        if let Some(tags) = r.tags.as_ref().and_then(|v| v.as_object()) {
            view = view
                .child(caption(&c.tags, cx))
                .children(tags.iter().map(|(key, value)| {
                    h_flex()
                        .gap_2()
                        .justify_between()
                        .child(div().text_color(p.secondary).child(key.clone()))
                        .child(
                            div()
                                .flex_1()
                                .text_right()
                                .child(cell_to_string(Some(value))),
                        )
                }));
        }
        view = view
            .child(caption(&words.findings_title, cx))
            .when(row.issues.is_empty(), |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(words.no_findings.clone()),
                )
            })
            .children(row.issues.iter().map(|issue| {
                let color = match issue.severity.as_str() {
                    "high" => p.danger,
                    "medium" => p.warning,
                    _ => p.secondary,
                };
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_color(color)
                            .child(w.common.severity.get(issue.severity.as_str()).label.clone()),
                    )
                    .child(issue.title.clone())
                    .when_some(issue.detail.as_ref(), |v, value| {
                        v.child(
                            div()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(cell_to_string(Some(value.get("summary").unwrap_or(value)))),
                        )
                    })
            }))
            .child(caption(&words.relationships, cx))
            .when(row.links.is_empty(), |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(words.no_relationship_rows.clone()),
                )
            })
            .children(row.links.iter().map(|link| {
                let direction = if link.outbound {
                    &words.outbound
                } else {
                    &words.inbound
                };
                v_flex()
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(format!("{direction} · {}", edge_label(link.kind, w))),
                    )
                    .child(short_name(&link.peer).to_owned())
            }));
        for (label, bag) in [
            (&words.properties, &r.properties),
            (&words.sku, &r.sku),
            (&words.identity, &r.identity),
        ] {
            if let Some(value) = bag {
                view = view.child(field(
                    label,
                    &serde_json::to_string_pretty(value).unwrap_or_default(),
                    cx,
                ));
            }
        }
        view.child(crate::queries::collected(estate.clone(), ix))
    }

    pub(super) fn inspector(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = &words(cx).desktop;
        let selected = self.model.selection.active;
        let (id, title, body) = if let Some(ix) = selected {
            (
                self.model.estate.rows[ix].resource.id.clone(),
                &w.record.context_title,
                self.detail(ix, cx),
            )
        } else {
            ("summary".into(), &w.estate.breakdown, self.breakdown(cx))
        };
        v_flex()
            .w(if selected.is_some() {
                rems(21.)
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
                                if s.model.selection.clear().is_none() {
                                    s.breakdown = false
                                };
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
