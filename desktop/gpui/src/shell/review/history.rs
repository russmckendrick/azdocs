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
        let root = h_flex()
            .flex_1()
            .min_w_0()
            .items_stretch()
            .bg(p.panel)
            .child(
                rail("ledger", 0.23, 222., aside)
                    .border_r_1()
                    .border_color(p.line),
            );
        let bases = self.bases();
        let mut body = v_flex().gap_3().p_4();
        if let Some(msg) = &self.error {
            body = body.child(div().text_color(p.danger).child(msg.clone()))
        }
        if !bases.is_empty() {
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
            let mut stats = h_flex().gap_2();
            for (i, (key, icon)) in [
                (&h.added, IconName::CirclePlus),
                (&h.changed, IconName::GitCompare),
                (&h.removed, IconName::CircleMinus),
            ]
            .into_iter()
            .enumerate()
            {
                let n = self
                    .entries
                    .iter()
                    .filter(|r| r.category == c.resources && r.badge == *key)
                    .count();
                let selected = self.filter.as_ref() == Some(key);
                let color = self.color(key, cx);
                let key = key.clone();
                stats = stats.child(
                    choice(("change", i), selected, cx)
                        .flex_1()
                        .h_16()
                        .border_1()
                        .border_color(p.border)
                        .accessibility_label(key.clone())
                        .child(Icon::new(icon).text_color(color))
                        .child(
                            v_flex()
                                .flex_1()
                                .child(div().text_lg().text_color(color).child(n.to_string()))
                                .child(div().text_xs().child(key.clone())),
                        )
                        .child(Icon::new(IconName::Funnel).small())
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.filter = (!selected).then(|| key.clone());
                            s.apply(cx)
                        })),
                );
            }
            body = body
                .child(stats)
                .child(self.search_bar(cx).p_0().bg(p.panel));
            if self.visible.is_empty() {
                body = body.child(h.no_changes.clone())
            }
        } else {
            body = body
                .child(h.earliest.clone())
                .child(h.no_older.clone())
                .child(self.search_bar(cx))
        }
        let mut rows = v_flex();
        for &i in &self.visible {
            let r = &self.entries[i];
            let item = self.row(i);
            let expanded = self.expanded.contains(&i);
            let subtitle = item.map_or_else(
                || r.id.clone().unwrap_or_default(),
                |r| format!("{} · {}", r.kind, e.groups[r.group].name),
            );
            let mut line = h_flex()
                .gap_2()
                .h_16()
                .border_b_1()
                .border_color(p.line)
                .children(item.map(|v| art(&self.icons[&v.resource.azure_type])))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .id(("resource", i))
                        .when(item.is_some(), |v| {
                            v.cursor_pointer()
                                .text_color(p.accent)
                                .on_click(cx.listener(move |s, _, win, cx| s.inspect(i, win, cx)))
                        })
                        .child(lines(&r.title, &subtitle, cx)),
                );
            if !r.details.is_empty() {
                line = line.child(
                    Button::new(("change-fields", i))
                        .ghost()
                        .small()
                        .label(label(
                            h.field_count.pick(r.details.len()),
                            &[("count", &r.details.len())],
                        ))
                        .child(
                            Icon::new(if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .small(),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !s.expanded.insert(i) {
                                s.expanded.remove(&i);
                            }
                            cx.notify()
                        })),
                );
            } else {
                line = line.child(chip(r.badge.clone(), self.color(&r.badge, cx)))
            }
            rows = rows.child(line);
            if expanded {
                let mut grid =
                    v_flex().ml_6().child(h_flex().bg(p.node).p_2().children(
                        [&c.field, &c.before, &c.after].map(|v| caption(v, cx).flex_1()),
                    ));
                for (k, values) in &r.details {
                    let (before, after) = values.split_once(" → ").unwrap_or((values, ""));
                    grid = grid.child(
                        h_flex()
                            .items_stretch()
                            .text_xs()
                            .child(div().flex_1().p_2().child(k.clone()))
                            .child(
                                div()
                                    .flex_1()
                                    .p_2()
                                    .bg(p.danger.opacity(0.08))
                                    .child(before.to_owned()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .p_2()
                                    .bg(p.success.opacity(0.08))
                                    .child(after.to_owned()),
                            ),
                    );
                }
                rows = rows.child(reveal(("expanded", i), grid));
            }
        }
        body = body
            .child(rows)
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
            body = body.child(reveal(
                "health",
                v_flex().gap_2().children(e.runs.iter().map(|r| {
                    pair(
                        &humanize(&r.query_name),
                        r.error.clone().unwrap_or_else(|| {
                            label(
                                &h.run_detail,
                                &[
                                    ("rows", &r.row_count.unwrap_or_default()),
                                    ("ms", &r.duration_ms.unwrap_or_default()),
                                ],
                            )
                        }),
                        cx,
                    )
                })),
            ));
        }
        let mut side = v_flex();
        let mut groups = BTreeMap::<&str, Vec<usize>>::new();
        for (i, r) in self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, r)| r.category != c.resources)
        {
            let key = if r.category == c.subscriptions || r.category == c.resource_groups {
                &r.category
            } else {
                &r.badge
            };
            groups.entry(key).or_default().push(i);
        }
        for (k, items) in groups {
            let mut block = section(cx).child(
                h_flex()
                    .justify_between()
                    .child(caption(k, cx))
                    .child(count(items.len(), cx)),
            );
            for i in items {
                let r = &self.entries[i];
                let severity = e
                    .findings
                    .iter()
                    .find(|f| f.title == r.title && f.resource_id == r.id)
                    .map(|f| w.common.severity.get(f.severity.as_str()).label.clone());
                block = block.child(
                    v_flex()
                        .gap_1()
                        .pt_2()
                        .border_t_1()
                        .border_color(p.line)
                        .id(("delta", i))
                        .when(self.row(i).is_some(), |v| {
                            v.cursor_pointer()
                                .text_color(p.accent)
                                .on_click(cx.listener(move |s, _, win, cx| s.inspect(i, win, cx)))
                        })
                        .when_some(severity, |v, k| {
                            v.child(h_flex().child(chip(k.clone(), self.color(&k, cx))))
                        })
                        .child(r.title.clone())
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(r.subtitle.clone()),
                        ),
                );
            }
            side = side.child(block);
        }
        root.child(
            div()
                .id("diff")
                .flex_1()
                .min_w_0()
                .overflow_y_scrollbar()
                .child(body),
        )
        .child(
            rail("delta-summary", 0.24, 230., side)
                .border_l_1()
                .border_color(p.line),
        )
    }
}
