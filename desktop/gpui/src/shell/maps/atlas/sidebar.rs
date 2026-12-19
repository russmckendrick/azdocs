use super::*;
use azdocs::report::governance::percent;
use gpui_kit::component::Disableable;

pub(super) fn severity_bar(counts: [usize; 4], p: Palette) -> Div {
    let total = counts.iter().sum::<usize>().max(1) as f32;
    h_flex()
        .w_full()
        .h_1p5()
        .rounded_full()
        .overflow_hidden()
        .bg(p.track)
        .children(
            LEVELS
                .into_iter()
                .zip(counts)
                .filter(|(_, n)| *n > 0)
                .map(|(s, n)| div().h_full().w(relative(n as f32 / total)).bg(tone(s, p))),
        )
}

pub(super) fn tag_bar(n: usize, total: usize, id: impl Into<ElementId>, cx: &App) -> Div {
    let p = palette(cx);
    bar(id, n as f32 / total.max(1) as f32, p.success, cx)
        .h_1p5()
        .when(total > 0, |b| b.bg(p.warning))
}

impl Maps {
    pub(super) fn relationships_action(
        &self,
        scope: Option<usize>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let maps_owner = self.owner.clone();
        move |_, win, cx| {
            let _ = maps_owner.update(cx, |s, cx| {
                s.show(Route::Explore, win, cx);
                if let Some(ws) = &s.workspace {
                    ws.maps.update(cx, |m, cx| {
                        let expanded_subscriptions = scope
                            .map(|i| m.estate.subscriptions[i].id.clone())
                            .into_iter()
                            .collect::<Vec<_>>();
                        m.request.scope.subscriptions = expanded_subscriptions.clone();
                        m.navigate(
                            TopologyMode::Estate {
                                expanded_subscriptions,
                            },
                            cx,
                        )
                    });
                }
            });
        }
    }
    pub(super) fn finding_action(
        &self,
        level: Option<Severity>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let owner = self.owner.clone();
        let scope = self.atlas.scope.filter(|_| self.atlas.spatial);
        move |_, win, cx| {
            let _ = owner.update(cx, |s, cx| {
                s.show(Route::Findings, win, cx);
                if let Some(ws) = &s.workspace {
                    ws.reviews[0].update(cx, |r, cx| r.atlas_findings(scope, level, win, cx));
                }
            });
        }
    }
    fn page(
        &self,
        id: usize,
        n: usize,
        title: &str,
        cx: &Context<Self>,
    ) -> (Div, std::ops::Range<usize>) {
        let a = &words(cx).desktop.overview.atlas;
        let page = self.atlas.pages[id].min(n.saturating_sub(1) / 6);
        let start = page * 6;
        let end = (start + 6).min(n);
        let name = if n > 6 {
            fill(
                &a.page,
                &[("start", &(start + 1)), ("end", &end), ("total", &n)],
            )
        } else {
            n.to_string()
        };
        let label = h_flex()
            .gap_1()
            .child(div().flex_1().child(caption(title, cx)))
            .child(div().text_xs().child(name))
            .when(n > 6, |v| {
                v.child(
                    Button::new(("atlas-prev", id))
                        .ghost()
                        .small()
                        .disabled(page == 0)
                        .icon(Icon::new(IconName::ChevronLeft))
                        .tooltip(a.previous.clone())
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.atlas.pages[id] = page.saturating_sub(1);
                            cx.notify()
                        })),
                )
                .child(
                    Button::new(("atlas-next", id))
                        .ghost()
                        .small()
                        .disabled(end >= n)
                        .icon(Icon::new(IconName::ChevronRight))
                        .tooltip(a.next.clone())
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.atlas.pages[id] = page + 1;
                            cx.notify()
                        })),
                )
            });
        (label, start..end)
    }

    pub(super) fn atlas_sidebar(&self, data: &Data, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let p = palette(cx);
        let a = &d.overview.atlas;
        let scope = data.scope;
        let owner = self.owner.clone();

        let total = data.severity.iter().sum::<usize>();
        let metric = |n: usize, label: &str| {
            v_flex()
                .items_start()
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(label.to_owned()),
                )
        };
        let overview = section(cx)
            .child(caption(&a.name, cx))
            .child(
                Button::new("atlas-resources")
                    .ghost()
                    .h_auto()
                    .justify_start()
                    .p_0()
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(data.resources.to_string()),
                            )
                            .child(
                                v_flex()
                                    .items_start()
                                    .child(d.overview.resources.clone())
                                    .child(div().text_xs().text_color(p.secondary).child(fill(
                                        d.overview.dashboard.groups_context.pick(data.groups.len()),
                                        &[("count", &data.groups.len())],
                                    ))),
                            ),
                    )
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if let Some(ws) = &s.workspace {
                                ws.explorer.update(cx, |v, cx| v.show_scope(scope, win, cx));
                                s.show(Route::Estate, win, cx);
                            }
                        });
                    }),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(
                        Button::new("atlas-links")
                            .ghost()
                            .h_auto()
                            .p_0()
                            .flex_1()
                            .justify_start()
                            .child(metric(data.links, &d.overview.relationships))
                            .on_click(self.relationships_action(scope)),
                    )
                    .child(
                        Button::new("review")
                            .ghost()
                            .p_0()
                            .h_auto()
                            .flex_1()
                            .justify_start()
                            .child(metric(total, &d.nav.findings))
                            .tooltip(w.gpui.atlas_review.clone())
                            .on_click(self.finding_action(None)),
                    ),
            );
        let mut side = v_flex().w_full().child(overview);
        if self.atlas.layer != 2 {
            let mut legend = h_flex().flex_wrap().gap_1();
            for (level, n) in LEVELS.into_iter().zip(data.severity) {
                if level == Severity::Info && n == 0 {
                    continue;
                }
                let label = &w.common.severity.get(level.as_str()).label;
                legend = legend.child(
                    Button::new(("atlas-level", level as usize))
                        .ghost()
                        .small()
                        .px_1()
                        .disabled(n == 0)
                        .accessibility_label(format!("{label} {n}"))
                        .child(dot(tone(level, p)))
                        .child(div().text_xs().child(format!("{label} {n}")))
                        .on_click(self.finding_action(Some(level))),
                );
            }
            side = side.child(
                section(cx)
                    .gap_2()
                    .child(caption(&d.overview.dashboard.severity, cx))
                    .child(severity_bar(data.severity, p))
                    .child(legend)
                    .when(self.atlas.layer == 1, |b| {
                        b.child(
                            div()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(fill(&w.gpui.atlas_affected, &[("count", &data.affected)])),
                        )
                    }),
            );
        }
        side = side.child(self.tag_panel(data, cx));
        let (head, range) = self.page(0, data.groups.len(), &w.common.columns.resource_groups, cx);
        let mut groups = section(cx).gap_1().child(head);
        for pos in range {
            let ix = data.groups[pos];
            let group = &self.estate.groups[ix];
            let n = group.members.len();
            let sub = self
                .estate
                .subscriptions
                .iter()
                .find(|s| s.id == group.subscription)
                .map_or(&group.subscription, |s| &s.name);
            let coverage = data.group_counts.get(&ix);
            let (number, meter) = match self.atlas.layer {
                1 => {
                    let counts = coverage.map_or([0; 4], |c| c.severity);
                    (
                        counts.iter().sum::<usize>().to_string(),
                        severity_bar(counts, p),
                    )
                }
                2 => {
                    let yes = coverage.map_or(0, |c| c.count(self.atlas.key.as_deref()));
                    (
                        format!("{yes}/{n}"),
                        tag_bar(yes, n, ("atlas-group-tags", ix), cx),
                    )
                }
                _ => (
                    n.to_string(),
                    meter(n as f32 / data.resources.max(1) as f32, p.accent, cx),
                ),
            };
            let owner = self.owner.clone();
            let target = self.atlas_target(data, ix);
            let index = data
                .model
                .islands
                .iter()
                .position(|i| i.groups.contains(&ix));
            let name = format!("{} · {sub}", group.name);
            groups = groups.child(
                div()
                    .id(("group-hover", ix))
                    .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                        if let Some(i) = index {
                            s.focus_island(i, *h, cx)
                        }
                    }))
                    .child(
                        choice(
                            ("atlas-directory", ix),
                            self.atlas.hover.is_some() && self.atlas.hover == index,
                            cx,
                        )
                        .accessibility_label(name.clone())
                        .tooltip(name)
                        .w_full()
                        .h_auto()
                        .px_1()
                        .py_2()
                        .child(art(&data.group_icon))
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap_1()
                                .child(div().truncate().child(group.name.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .truncate()
                                        .text_color(p.secondary)
                                        .child(sub.clone()),
                                ),
                        )
                        .child(
                            v_flex()
                                .w(px(56.))
                                .gap_1()
                                .child(div().text_right().text_xs().child(number))
                                .child(meter),
                        )
                        .child(
                            Icon::new(IconName::ChevronRight)
                                .small()
                                .text_color(p.secondary),
                        )
                        .on_click(move |_, win, cx| target.open(&owner, win, cx)),
                    ),
            );
        }
        side = side.child(groups);
        if self.atlas.layer == 0 {
            let (head, range) = self.page(1, data.types.len(), &d.overview.dashboard.types, cx);
            let mut types = section(cx).gap_2().child(head);
            for pos in range {
                let (ix, n) = data.types[pos];
                let row = &self.estate.rows[ix];
                let kind = row.kind.clone();
                let owner = self.owner.clone();
                types = types.child(
                    Button::new(("atlas-type", ix))
                        .ghost()
                        .px_1()
                        .w_full()
                        .tooltip(kind.clone())
                        .accessibility_label(kind.clone())
                        .child(art(&self.browser.icons[&row.resource.azure_type]))
                        .child(
                            div()
                                .text_left()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .child(kind.clone()),
                        )
                        .child(count(n, cx))
                        .on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                if let Some(ws) = &s.workspace {
                                    ws.explorer.update(cx, |v, cx| {
                                        v.atlas_type(scope, kind.clone(), win, cx)
                                    });
                                    s.show(Route::Estate, win, cx);
                                }
                            });
                        }),
                );
            }
            side = side.child(types);
        }
        rail("atlas-sidebar", 0.236, 280., side)
            .bg(p.panel)
            .border_r_1()
            .border_color(p.border)
    }

    fn tag_panel(&self, data: &Data, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let p = palette(cx);
        let tags = self.atlas.layer == 2;
        let key = self.atlas.key.as_deref().filter(|_| tags);
        let n = data.coverage.count(key);
        let total = data.resources;
        let mut panel = section(cx)
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(art(&data.tag_icon))
                    .child(div().flex_1().child(caption(&d.overview.tag_coverage, cx)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{}%", percent(n, total))),
                    ),
            )
            .child(tag_bar(n, total, "atlas-coverage", cx))
            .child(
                h_flex()
                    .justify_between()
                    .text_xs()
                    .child(h_flex().gap_1().child(dot(p.success)).child(format!(
                        "{} {n}",
                        if key.is_some() {
                            &w.gpui.atlas_present
                        } else {
                            &d.estate.tagged
                        }
                    )))
                    .child(h_flex().gap_1().child(dot(p.warning)).child(format!(
                        "{} {}",
                        if key.is_some() {
                            &w.gpui.atlas_missing
                        } else {
                            &d.estate.untagged
                        },
                        total - n
                    ))),
            );
        if !tags {
            return panel;
        }
        let mut keys = vec![(d.estate.all_tags.clone(), None, key.is_none())];
        keys.extend(data.coverage.keys.iter().map(|(k, n)| {
            (
                format!("{k} · {n}/{total}"),
                Some(k.clone()),
                key == Some(k),
            )
        }));
        panel = panel.child(picker(
            Button::new("atlas-key")
                .icon(Icon::new(IconName::Tag))
                .w_full()
                .accessibility_label(w.gpui.atlas_keys.clone())
                .tooltip(w.gpui.atlas_key_hint.clone())
                .label(key.unwrap_or(&d.estate.all_tags).to_owned()),
            keys,
            cx.processor(|s, k, _, cx| {
                s.atlas.key = k;
                cx.notify();
            }),
        ));
        if data.coverage.keys.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(w.gpui.atlas_no_keys.clone()),
            );
        }
        // Keep the full directory in the picker, with the least-covered
        // keys visible for comparison even before a selection is made.
        for (index, (name, count)) in data.least_covered.iter().enumerate() {
            let count = *count;
            let selected = key == Some(name);
            let next = (!selected).then(|| name.clone());
            panel = panel.child(
                choice(("atlas-key-row", index), selected, cx)
                    .w_full()
                    .px_1()
                    .accessibility_label(format!("{name} · {count}/{total}"))
                    .tooltip(name.clone())
                    .child(Icon::new(IconName::Tag).small().text_color(p.secondary))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .child(div().w(px(72.)).child(bar(
                        ("atlas-key-meter", index),
                        count as f32 / total.max(1) as f32,
                        p.success,
                        cx,
                    )))
                    .child(div().text_xs().child(format!("{count}/{total}")))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.atlas.key = next.clone();
                        cx.notify();
                    })),
            );
        }
        if !data.gaps.is_empty() {
            let (head, range) = self.page(2, data.gaps.len(), &w.gpui.atlas_missing_required, cx);
            panel = panel.child(head);
            for pos in range {
                let (ix, keys) = &data.gaps[pos];
                let row = &self.estate.rows[*ix];
                let id = row.resource.id.clone();
                let owner = self.owner.clone();
                panel = panel.child(
                    Button::new(("atlas-gap", *ix))
                        .ghost()
                        .w_full()
                        .px_1()
                        .h_auto()
                        .py_1()
                        .accessibility_label(row.resource.name.clone())
                        .tooltip(keys.clone())
                        .child(art(&self.browser.icons[&row.resource.azure_type]))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(row.resource.name.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.warning)
                                        .truncate()
                                        .child(keys.clone()),
                                ),
                        )
                        .child(Icon::new(IconName::ArrowUpRight).small())
                        .on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
                        }),
                );
            }
        }
        panel
    }
}
