use super::*;
impl Review {
    pub(super) fn tag_results(&mut self, tag: TagFilter, win: &mut Window, cx: &mut Context<Self>) {
        self.show_badge(None, None, win, cx);
        self.drill.tag = tag;
        self.apply(cx);
    }
    fn governance_summary(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let c = &w.common.governance;
        let p = palette(cx);
        let g = &self.estate.governance;
        let tagged = self.estate.rows.iter().filter(|r| r.tagged()).count();
        let total = self.estate.rows.len();
        let summary = group(cx)
            .py_2p5()
            .gap_2p5()
            .child(label(
                &w.gpui.with_tags,
                &[("count", &tagged), ("total", &total)],
            ))
            .child(bar(
                "all-tags",
                tagged as f32 / total.max(1) as f32,
                p.success,
                cx,
            ));
        v_flex()
            .gap_4()
            .child(titled(&w.common.columns.tag_coverage, None, summary, cx))
            .child(titled(
                &c.coverage_by_key,
                None,
                group(cx)
                    .py_2p5()
                    .gap_3p5()
                    .children(g.top_keys.iter().enumerate().map(|(i, k)| {
                        let controls =
                            h_flex()
                                .gap_1()
                                .flex_wrap()
                                .children([true, false].map(|has| {
                                    let title = if has {
                                        &w.gpui.present_key
                                    } else {
                                        &w.gpui.missing_tag_key
                                    };
                                    let count = if has {
                                        k.count
                                    } else {
                                        total.saturating_sub(k.count)
                                    };
                                    let tag = TagFilter::Key(k.key.clone(), has);
                                    choice(
                                        (if has { "key" } else { "missing-key" }, i),
                                        self.drill.tag == tag,
                                        cx,
                                    )
                                    .small()
                                    .h_6()
                                    .label(format!(
                                        "{}  {count}",
                                        label(title, &[("name", &k.key)])
                                    ))
                                    .on_click(cx.listener(
                                        move |s, _, win, cx| s.tag_results(tag.clone(), win, cx),
                                    ))
                                }));
                        v_flex()
                            .gap_2()
                            .child(pair(&k.key, format!("{}%", k.percent), cx))
                            .child(bar(("tag-bar", i), k.percent as f32 / 100., p.success, cx))
                            .child(caption(
                                &label(
                                    &w.gpui.tag_share,
                                    &[("count", &k.count), ("total", &tagged)],
                                ),
                                cx,
                            ))
                            .child(controls)
                    }))
                    .child(
                        div()
                            .text_color(p.secondary)
                            .text_xs()
                            .child(label(&d.governance.key_caption, &[("tagged", &tagged)])),
                    ),
                cx,
            ))
            .child(titled(
                &c.coverage_by_subscription,
                None,
                group(cx)
                    .py_2p5()
                    .gap_2p5()
                    .children(g.subscriptions.iter().enumerate().map(|(i, k)| {
                        let sub = self
                            .estate
                            .subscriptions
                            .iter()
                            .position(|v| v.id == k.subscription_id);
                        let active = sub.is_some() && self.subscription == sub;
                        let owner = self.owner.clone();
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        choice(("branch", i), active, cx)
                                            .flex_1()
                                            .min_w_0()
                                            .toggled(active)
                                            .accessibility_label(k.display_name.clone())
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .child(k.display_name.clone()),
                                                    )
                                                    .child(format!("{}%", k.percent)),
                                            )
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                s.subscription = if active { None } else { sub };
                                                s.apply(cx);
                                            })),
                                    )
                                    .when_some(sub, |row, sub| {
                                        row.child(
                                            Button::new(("branch-open", i))
                                                .ghost()
                                                .xsmall()
                                                .icon(Icon::new(IconName::ArrowUpRight))
                                                .tooltip(w.common.columns.resources.clone())
                                                .accessibility_label(format!(
                                                    "{} · {}",
                                                    k.display_name, w.common.columns.resources
                                                ))
                                                .on_click(move |_, win, cx| {
                                                    let _ = owner.update(cx, |s, cx| {
                                                        if let Some(ws) = &s.workspace {
                                                            ws.explorer.update(cx, |e, cx| {
                                                                e.show_scope(Some(sub), win, cx)
                                                            });
                                                            s.show(Route::Estate, win, cx);
                                                        }
                                                    });
                                                }),
                                        )
                                    }),
                            )
                            .child(bar(
                                ("subscription-bar", i),
                                k.percent as f32 / 100.,
                                if k.healthy { p.success } else { p.warning },
                                cx,
                            ))
                    }))
                    .child(
                        div()
                            .text_color(p.secondary)
                            .text_xs()
                            .child(d.governance.subscription_caption.clone()),
                    ),
                cx,
            ))
    }
    pub(super) fn governance_panel(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop.governance;
        let p = palette(cx);
        let g = &self.estate.governance;
        let mut gaps = group(cx).py_2p5().gap_3();
        if g.has_compliance_data() {
            gaps = gaps.child(
                choice("audit-gaps", self.drill.tag == TagFilter::Gaps, cx)
                    .label(w.gpui.audit_gaps.clone())
                    .child(tally(
                        g.non_compliant,
                        self.drill.tag == TagFilter::Gaps,
                        cx,
                    ))
                    .on_click(cx.listener(|s, _, win, cx| s.tag_results(TagFilter::Gaps, win, cx))),
            );
        } else {
            gaps = gaps
                .child(w.gpui.no_gaps_recorded.clone())
                .child(caption(&w.gpui.review_coverage, cx));
        }
        for group in &g.worst_groups {
            // The report supplies display names. Link only a unique match in this snapshot.
            let mut matches = self
                .estate
                .subscriptions
                .iter()
                .filter(|s| s.name == group.subscription_name)
                .flat_map(|s| s.groups.iter().copied())
                .filter(|&ix| {
                    self.estate.groups[ix]
                        .name
                        .eq_ignore_ascii_case(&group.name)
                });
            let target = matches.next().filter(|_| matches.next().is_none());
            gaps =
                gaps.child(
                    v_flex()
                        .gap_2()
                        .pt_3()
                        .border_t(HAIR)
                        .border_color(p.line)
                        .child(h_flex().gap_2().child(art(&group_art())).map(|v| {
                            if let Some(ix) = target {
                                v.child(
                                    Button::new(("gap-group", ix))
                                        .small()
                                        .ghost()
                                        .label(group.name.clone())
                                        .on_click(cx.listener(move |s, _, win, cx| {
                                            s.tag_results(TagFilter::Group(ix), win, cx)
                                        })),
                                )
                            } else {
                                v.child(group.name.clone())
                            }
                        }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(group.subscription_name.clone()),
                        )
                        .child(pair(
                            &w.common.columns.non_compliant,
                            format!("{} / {}", group.non_compliant, group.resources),
                            cx,
                        ))
                        .child(h_flex().flex_wrap().gap_1().children(
                            group.missed_tags.iter().map(|k| {
                                chip(
                                    k.clone(),
                                    if group.flagged {
                                        p.danger_text
                                    } else {
                                        p.warning_text
                                    },
                                )
                            }),
                        )),
                );
        }
        if g.has_compliance_data() {
            gaps = gaps.child(div().text_xs().text_color(p.secondary).child(label(
                &d.worst_caption,
                &[("audit", &"missing_required_tags")],
            )))
        }
        let owner = self.owner.clone();
        let n = self
            .estate
            .findings
            .iter()
            .filter(|i| i.category.eq_ignore_ascii_case("governance"))
            .count();
        v_flex()
            .px_3()
            .py_4()
            .gap_4()
            .child(titled(&w.gpui.recorded_requirements, None, gaps, cx))
            .child(self.governance_summary(cx))
            .child(
                group(cx).px_1().child(
                    record::row_button("governance-findings", cx)
                        .accessibility_label(d.governance_findings.clone())
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(div().flex_1().child(d.governance_findings.clone()))
                                .child(tally(n, false, cx))
                                .child(
                                    Icon::new(IconName::ArrowUpRight)
                                        .small()
                                        .text_color(p.accent),
                                ),
                        )
                        .on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |shell, cx| {
                                shell.show(Route::Findings, win, cx);
                                if let Some(ws) = &shell.workspace {
                                    ws.reviews[0].update(cx, |s, cx| {
                                        s.show_badge(None, None, win, cx);
                                        s.filter = None;
                                        s.subscription = None;
                                        s.category = Some("governance".into());
                                        s.apply(cx)
                                    });
                                }
                            });
                        }),
                ),
            )
    }
}
