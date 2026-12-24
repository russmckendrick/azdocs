use super::*;

fn share_bar(share: f32, color: Hsla) -> Div {
    div()
        .h_full()
        .rounded_full()
        .bg(color)
        .w(relative(share.clamp(0., 1.)))
}

impl Review {
    pub(super) fn tag_results(&mut self, tag: TagFilter, win: &mut Window, cx: &mut Context<Self>) {
        self.show_badge(None, None, win, cx);
        self.drill.tag = tag;
        self.apply(cx);
    }
    pub(super) fn branch_lines(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let g = &self.estate.governance;
        let lines = g.subscriptions.iter().enumerate().map(|(i, k)| {
            let sub = self
                .estate
                .subscriptions
                .iter()
                .position(|v| v.id == k.subscription_id);
            let active = sub.is_some() && self.subscription == sub;
            let owner = self.owner.clone();
            let name = format!("{} · {}%", k.display_name, k.percent);
            let color = if k.healthy { p.success } else { p.warning };
            h_flex()
                .gap_1()
                .child(
                    Self::line(
                        ("branch", i),
                        k.display_name.clone(),
                        active,
                        share_bar(k.percent as f32 / 100., color),
                        format!("{}%", k.percent),
                        cx,
                    )
                    .accessibility_label(name.clone())
                    .tooltip(name)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.subscription = if active { None } else { sub };
                        s.apply(cx);
                    })),
                )
                .child(
                    h_flex()
                        .justify_center()
                        .size(px(24.))
                        .flex_none()
                        .children(sub.map(|sub| {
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
                                })
                        })),
                )
        });
        v_flex().gap_2().child(Self::lines_of(lines)).child(
            div()
                .text_color(p.secondary)
                .text_xs()
                .child(w.desktop.governance.subscription_caption.clone()),
        )
    }

    /// One line for each key: how many resources have it, and how many do not. The
    /// two add up to the estate, and each is what a click on it lists.
    pub(super) fn key_lines(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let g = &self.estate.governance;
        let tagged = self.estate.rows.iter().filter(|r| r.tagged()).count();
        let total = self.estate.rows.len();
        let end = rems(4.2);
        let head = h_flex()
            .gap_1()
            .child(caption(&w.gpui.tag_have, cx).flex_1().pr_2().text_right())
            .child(
                caption(&w.gpui.tag_lack, cx)
                    .w(end)
                    .flex_none()
                    .pr_2()
                    .text_right(),
            );
        let lines = g.top_keys.iter().enumerate().map(|(i, k)| {
            let has = TagFilter::Key(k.key.clone(), true);
            let lacks = TagFilter::Key(k.key.clone(), false);
            let with = label(&w.gpui.present_key, &[("name", &k.key)]);
            let without = label(&w.gpui.missing_tag_key, &[("name", &k.key)]);
            let share = label(
                &w.gpui.tag_share,
                &[("count", &k.count), ("total", &tagged)],
            );
            let missing = total.saturating_sub(k.count);
            let off = self.drill.tag == lacks;
            h_flex()
                .gap_1()
                .child(
                    Self::line(
                        ("key", i),
                        k.key.clone(),
                        self.drill.tag == has,
                        share_bar(k.count as f32 / total.max(1) as f32, p.success),
                        k.count.to_string(),
                        cx,
                    )
                    .accessibility_label(format!("{with} · {share}"))
                    .tooltip(format!("{with} · {share} ({}%)", k.percent))
                    .on_click(
                        cx.listener(move |s, _, win, cx| s.tag_results(has.clone(), win, cx)),
                    ),
                )
                .child(
                    Button::new(("missing-key", i))
                        .ghost()
                        .small()
                        .w(end)
                        .flex_none()
                        .h(px(26.))
                        .px_2()
                        .toggled(off)
                        .when(off, |v| v.bg(p.selected))
                        .tooltip(format!("{without} · {missing}"))
                        .accessibility_label(format!("{without} · {missing}"))
                        .child(figures(missing.to_string()).w_full().text_right())
                        .on_click(
                            cx.listener(move |s, _, win, cx| s.tag_results(lacks.clone(), win, cx)),
                        ),
                )
        });
        v_flex()
            .gap_2()
            .child(Self::lines_of(std::iter::once(head).chain(lines)))
            .child(
                div()
                    .text_color(p.secondary)
                    .text_xs()
                    .child(label(&w.gpui.key_total, &[("total", &total)])),
            )
    }

    pub(super) fn gaps_button(&self, cx: &Context<Self>) -> Button {
        let on = self.drill.tag == TagFilter::Gaps;
        choice("audit-gaps", on, cx)
            .label(words(cx).gpui.audit_gaps.clone())
            .child(tally(self.estate.governance.non_compliant, on, cx))
            .on_click(cx.listener(|s, _, win, cx| s.tag_results(TagFilter::Gaps, win, cx)))
    }
    pub(super) fn gap_lines(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop.governance;
        let p = palette(cx);
        let g = &self.estate.governance;
        let mut gaps = v_flex().gap_3();
        if !g.has_compliance_data() {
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
                        .gap_1()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(art(&group_art()))
                                .map(|v| {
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
                                })
                                .child(div().flex_1())
                                .child(
                                    meter(
                                        group.non_compliant as f32 / group.resources.max(1) as f32,
                                        if group.flagged { p.danger } else { p.warning },
                                        cx,
                                    )
                                    .w(relative(0.26))
                                    .flex_none(),
                                ),
                        )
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
        gaps
    }

    pub(super) fn governance_link(&self, cx: &Context<Self>) -> Button {
        let d = &words(cx).desktop.governance;
        let p = palette(cx);
        let owner = self.owner.clone();
        let n = self
            .estate
            .findings
            .iter()
            .filter(|i| i.category.eq_ignore_ascii_case("governance"))
            .count();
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
            })
    }

    pub(super) fn governance_panel(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let c = &w.common.governance;
        v_flex()
            .p_3()
            .gap_3()
            .child(self.ring_card(cx))
            .child(
                Self::panel_card(&w.gpui.recorded_requirements, None, cx)
                    .when(self.estate.governance.has_compliance_data(), |v| {
                        v.child(self.gaps_button(cx))
                    })
                    .child(self.gap_lines(cx))
                    .child(div().mx(px(-8.)).child(self.governance_link(cx))),
            )
            .child(Self::panel_card(&c.coverage_by_key, None, cx).child(self.key_lines(cx)))
            .child(
                Self::panel_card(&c.coverage_by_subscription, None, cx)
                    .child(self.branch_lines(cx)),
            )
    }
}
