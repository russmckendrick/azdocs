use super::*;
impl Review {
    pub(super) fn history(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let h = &d.history;
        let c = &w.common.columns;
        let e = &self.estate;
        let p = palette(cx);
        let mut ledger = section(cx).child(
            h_flex()
                .justify_between()
                .child(h.snapshots.clone())
                .child(count(e.history.len(), cx)),
        );
        for (i, o) in e.history.iter().enumerate() {
            let active = e.snapshot().id == o.id;
            let path = e.path.clone();
            let id = o.id.clone();
            let owner = self.owner.clone();
            let row = v_flex()
                .gap_1()
                .w_full()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(o.date.clone()),
                )
                .when_some(o.notes.clone(), |v, n| {
                    v.child(div().text_xs().truncate().text_color(p.secondary).child(n))
                })
                .child(
                    h_flex()
                        .text_xs()
                        .gap_2()
                        .flex_wrap()
                        .child(label(&h.resources, &[("count", &o.resources)]))
                        .child(label(&d.findings.count, &[("count", &o.findings)]))
                        .child(label(&h.subscriptions, &[("count", &o.subscriptions)]))
                        .child(
                            div()
                                .text_color(if o.status == "complete" {
                                    p.success
                                } else {
                                    p.warning
                                })
                                .child(o.status.clone()),
                        ),
                );
            ledger = ledger.child(
                choice(("snapshot-row", i), active, cx)
                    .p_2()
                    .w_full()
                    .h_auto()
                    .accessibility_label(o.date.clone())
                    .child(row)
                    .when(!active && path.is_some(), |v| {
                        v.on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.load(
                                    Source {
                                        path: path.clone(),
                                        snapshot: Some(id.clone()),
                                    },
                                    win,
                                    cx,
                                )
                            });
                        })
                    }),
            );
        }
        let trend = e
            .history
            .iter()
            .skip_while(|o| o.id != e.snapshot().id)
            .collect::<Vec<_>>();
        let data = trend.iter().rev().map(|v| v.resources).collect::<Vec<_>>();
        let min = data.iter().copied().min().unwrap_or(0).saturating_sub(1);
        let max = data.iter().copied().max().unwrap_or(0) + 1;
        let graph = div().h_32().child(
            canvas(
                |_, _, _| (),
                move |b, _, win, _| {
                    let mut path = PathBuilder::stroke(px(2.));
                    for (i, &v) in data.iter().enumerate() {
                        let pos = b.origin
                            + point(
                                b.size.width
                                    * (i as f32 / (data.len().saturating_sub(1).max(1) as f32)),
                                b.size.height * ((max - v) as f32 / (max - min) as f32),
                            );
                        if i == 0 {
                            path.move_to(pos)
                        } else {
                            path.line_to(pos)
                        }
                        win.paint_quad(gpui_kit::fill(
                            Bounds::new(pos - point(px(3.), px(3.)), size(px(6.), px(6.))),
                            p.accent,
                        ));
                    }
                    if let Ok(path) = path.build() {
                        win.paint_path(path, p.accent)
                    }
                },
            )
            .size_full(),
        );
        let aside = v_flex().child(ledger).child(
            section(cx)
                .child(caption(&d.overview.growth_aria, cx))
                .child(reveal("trend-graph", graph))
                .child(
                    h_flex()
                        .justify_between()
                        .text_xs()
                        .text_color(p.secondary)
                        .when_some(trend.last(), |v, o| {
                            v.child(o.date.split(" · ").next().unwrap_or_default().to_owned())
                        })
                        .when(trend.len() > 1, |v| {
                            v.child(
                                trend[0]
                                    .date
                                    .split(" · ")
                                    .next()
                                    .unwrap_or_default()
                                    .to_owned(),
                            )
                        }),
                ),
        );
        let mut body = v_flex()
            .gap_3()
            .p_4()
            .child(div().mt_4().text_lg().child(h.trend.clone()))
            .child(
                div()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(h.trend_note.clone()),
            )
            .child(
                h_flex().gap_2().bg(p.node).p_2().children(
                    [&h.captured, &c.status, &c.resources, &c.findings]
                        .map(|k| caption(k, cx).flex_1()),
                ),
            );
        for o in trend.iter().rev() {
            body = body.child(
                h_flex().gap_2().px_2().text_xs().children(
                    [
                        o.date.clone(),
                        o.status.clone(),
                        o.resources.to_string(),
                        o.findings.to_string(),
                    ]
                    .map(|v| div().flex_1().truncate().child(v)),
                ),
            );
        }
        body = body.child(
            Button::new("query-health")
                .ghost()
                .label(h.health.clone())
                .child(label(
                    &h.health_summary,
                    &[
                        (
                            "succeeded",
                            &e.runs.iter().filter(|r| r.error.is_none()).count(),
                        ),
                        ("total", &e.runs.len()),
                    ],
                ))
                .child(Icon::new(if self.health {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                }))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.health ^= true;
                    cx.notify()
                })),
        );
        if self.health {
            let mut runs: Vec<_> = e.runs.iter().collect();
            runs.sort_by_key(|r| (r.error.is_none(), r.query_name.as_str()));
            body = body.child(reveal(
                "health",
                v_flex().gap_2().children(runs.into_iter().map(|r| {
                    let failed = r.error.is_some();
                    let detail = r.error.clone().unwrap_or_else(|| {
                        label(
                            &h.run_detail,
                            &[
                                ("rows", &r.row_count.unwrap_or_default()),
                                ("ms", &r.duration_ms.unwrap_or_default()),
                            ],
                        )
                    });
                    h_flex()
                        .w_full()
                        .gap_2()
                        .items_center()
                        .text_xs()
                        .child(dot(if failed { p.danger } else { p.success }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(if failed { p.danger } else { p.secondary })
                                .child(display_key(&r.query_name, cx)),
                        )
                        .child(
                            div()
                                .max_w(relative(0.55))
                                .text_right()
                                .text_color(if failed { p.danger } else { p.text })
                                .child(detail),
                        )
                })),
            ));
        }
        h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .child(
                rail("ledger", 0.35, 290., aside)
                    .border_r_1()
                    .border_color(p.line),
            )
            .child(
                div()
                    .id("history-details")
                    .flex_1()
                    .overflow_y_scrollbar()
                    .child(body),
            )
    }

    pub(super) fn dates(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let h = &w.desktop.history;
        let e = &self.estate;
        let bases = self.bases();
        let mut body = h_flex().gap_2().px_4().py_2();
        if self.drill.ledger {
            body = body.child(div().flex_1().child(caption(&w.gpui.show_history, cx)));
        } else if !bases.is_empty() {
            let title = bases
                .iter()
                .find(|(_, _, s)| *s)
                .map(|(_, id, _)| {
                    e.history.iter().find(|o| &o.id == id).map_or_else(
                        || id.clone(),
                        |o| {
                            label(
                                &h.base_option,
                                &[("date", &o.date), ("count", &o.resources)],
                            )
                        },
                    )
                })
                .unwrap_or_default();
            body = body.child(
                h_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_2()
                    .text_xs()
                    .child(caption(&h.base, cx))
                    .child(picker(
                        Button::new("base").small().label(title).max_w(px(270.)),
                        bases,
                        cx.processor(|s, id, _, cx| s.fetch(id, cx)),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(label(&h.target, &[("date", &e.snapshot().date)])),
                    ),
            );
        } else {
            body = body.child(div().flex_1().child(e.snapshot().date.clone()));
        }
        body.child(
            choice("show-history", self.drill.ledger, cx)
                .small()
                .label(w.gpui.show_history.clone())
                .on_click(cx.listener(|s, _, win, cx| {
                    if let Some(owner) = s.owner.upgrade() {
                        owner.read(cx).focus.clone().focus(win, cx);
                    }
                    s.drill.ledger ^= true;
                    cx.notify()
                })),
        )
    }
}
