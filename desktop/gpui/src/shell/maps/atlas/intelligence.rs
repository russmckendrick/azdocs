//! Editorial review and shortcuts to the underlying snapshot evidence.
use super::*;
mod model;
pub(in crate::shell::maps) use model::State;
use model::{Comparison, Summary, resource};

impl Maps {
    pub(in crate::shell::maps) fn prepare_overview(&mut self, cx: &mut Context<Self>) {
        if self.atlas.spatial {
            if self.atlas.data.is_none() && self.atlas.pending.is_none() {
                self.prepare_atlas(cx)
            }
            return;
        }
        if self.brief.summary.is_some() || self.brief.pending.is_some() {
            return;
        }
        let e = self.estate.clone();
        let w = cx.global::<Words>().0.clone();
        self.brief.pending = Some(cx.spawn(async move |this, cx| {
            let (summary, e) = cx
                .background_spawn(async move { (Summary::new(&e, &w), e) })
                .await;
            if this
                .update(cx, |s, cx| {
                    s.brief.summary = Some(summary);
                    cx.notify()
                })
                .is_err()
            {
                return;
            }
            let result = cx
                .background_spawn(async move { Comparison::load(&e) })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.brief.pending = None;
                s.brief.comparison = result.transpose();
                cx.notify()
            });
        }));
    }
}

fn enter(id: &'static str, view: Div, ms: u64, cx: &App) -> AnyElement {
    if cx.reduce_motion() {
        return view.into_any_element();
    }
    view.with_animation(id, motion(ms), |v, t| {
        v.opacity(0.35 + 0.65 * t).relative().top(px(9. * (1. - t)))
    })
    .into_any_element()
}
fn heading(title: &str, action: Button) -> Div {
    h_flex()
        .gap_1()
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(action)
}
fn link(id: &'static str, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .text_color(palette(cx).accent)
        .icon(Icon::new(IconName::ArrowUpRight))
}
fn quiet(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_color(p.secondary)
        .text_size(px(13.))
        .child(text.into())
}
fn next(p: Palette) -> Icon {
    Icon::new(IconName::ChevronRight)
        .small()
        .text_color(p.secondary)
}
fn panel(p: Palette) -> Div {
    v_flex()
        .min_w_0()
        .flex_1()
        .gap_2()
        .p_4()
        .rounded_xl()
        .bg(p.panel)
        .border_1()
        .border_color(p.line)
}

impl Maps {
    pub(super) fn intelligence(&self, win: &Window, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let d = &w.desktop;
        let a = &d.overview.atlas;
        let Some(b) = &self.brief.summary else {
            return empty(&d.shell.loading_title, "", cx);
        };
        let wide = win.viewport_size().width >= px(1180.);
        let tenant = h_flex()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.estate.snapshot().tenant.clone()),
            )
            .child(quiet(b.note.clone(), p).flex_1())
            .child(
                Button::new("open-atlas")
                    .ghost()
                    .icon(Icon::new(IconName::Map))
                    .label(a.name.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.atlas.spatial = true;
                        s.prepare_overview(cx);
                        cx.notify()
                    })),
            )
            .child(
                Button::new("details")
                    .icon(Icon::new(IconName::Calendar))
                    .label(self.estate.snapshot().date.clone())
                    .tooltip(a.details.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.atlas.details = true;
                        cx.notify()
                    })),
            );
        let panels = h_flex()
            .items_stretch()
            .gap_4()
            .child(self.deltas(cx))
            .child(self.coverage(b, cx))
            .child(self.group_summary(b, cx));
        let body = v_flex()
            .mx_auto()
            .w_full()
            .max_w(px(1560.))
            .px(px(if wide { 40. } else { 22. }))
            .py_5()
            .gap_5()
            .child(tenant)
            .child(enter("brief-lead", self.priority(b, wide, cx), 220, cx))
            .child(enter("brief-summary", self.metrics(b, wide, cx), 280, cx))
            .child(enter("brief-breakdown", panels, 340, cx));
        v_flex().flex_1().min_w_0().min_h_0().bg(p.canvas).child(
            div()
                .id("intelligence")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(body),
        )
    }

    fn priority(&self, b: &Summary, wide: bool, cx: &App) -> Div {
        let p = palette(cx);
        let e = &self.estate;
        let w = words(cx);
        let o = &w.desktop.overview;
        let a = &o.atlas;
        let n = e.findings.len();
        let label = fill(a.findings.pick(n), &[("count", &n)]);
        let resources = fill(a.resources.pick(b.affected), &[("count", &b.affected)]);
        let summary = if b.affected == 0 {
            label
        } else {
            fill(
                &w.gpui.priority_summary,
                &[("findings", &label), ("resources", &resources)],
            )
        };
        let color = e.findings.first().map_or(p.accent, |f| tone(f.severity, p));
        let size = if wide { 36. } else { 28. };
        let headline = v_flex()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(size))
            .line_height(px(size * 1.15))
            .child(b.headline.clone())
            .when(!b.emphasis.is_empty(), |v| {
                v.child(
                    div()
                        .text_color(p.accent)
                        .truncate()
                        .child(b.emphasis.clone()),
                )
            });
        let lead = v_flex()
            .flex_1()
            .min_w_0()
            .gap_3()
            .child(
                h_flex().gap_2().child(dot(color)).child(
                    caption(
                        if n > 0 {
                            &w.gpui.priority_review
                        } else {
                            &w.gpui.intelligence
                        },
                        cx,
                    )
                    .text_color(color),
                ),
            )
            .child(headline)
            .child(
                h_flex().gap_2().flex_wrap().child(quiet(summary, p)).child(
                    link("all-findings", cx)
                        .label(o.review_all.clone())
                        .on_click(self.finding_action(None)),
                ),
            );
        let mut features = v_flex().flex_1().min_w_0().gap_3();
        for (ix, f) in e.findings.iter().take(2).enumerate() {
            let row = resource(e, f).map(|i| &e.rows[i]);
            let meta = row.map_or_else(
                || {
                    f.resource_id
                        .clone()
                        .unwrap_or_else(|| o.estate_level.clone())
                },
                |r| format!("{}  ·  {}", e.groups[r.group].name, r.resource.name),
            );
            let color = tone(f.severity, p);
            let level = &w.common.severity.get(f.severity.as_str()).label;
            let owner = self.owner.clone();
            let id = row.map(|r| r.resource.id.clone());
            let detail = f
                .detail
                .as_ref()
                .map(|v| match (v["ruleName"].as_str(), v["port"].as_str()) {
                    (Some(rule), Some(port)) => {
                        fill(&w.gpui.brief_rule, &[("name", &rule), ("value", &port)])
                    }
                    _ => v["summary"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| humanize(&f.category)),
                })
                .unwrap_or_else(|| humanize(&f.category));
            let fallback = self.finding_action(Some(f.severity));
            let tile = Button::new(("priority", ix))
                .ghost()
                .w_full()
                .h_auto()
                .p_0()
                .rounded_xl()
                .tooltip(f.title.clone())
                .child(
                    h_flex()
                        .w_full()
                        .gap_4()
                        .p_4()
                        .min_h(px(94.))
                        .rounded_xl()
                        .border_1()
                        .border_color(p.line)
                        .bg(linear_gradient(
                            110.,
                            linear_color_stop(p.panel.blend(p.accent.opacity(0.06)), 0.),
                            linear_color_stop(p.panel, 1.),
                        ))
                        .hover(|v| v.bg(p.hover).border_color(p.border))
                        .child(match row {
                            Some(r) => img(self.browser.icons[&r.resource.azure_type].clone())
                                .size_10()
                                .flex_none()
                                .object_fit(ObjectFit::Contain)
                                .into_any_element(),
                            None => Icon::new(IconName::TriangleAlert)
                                .text_color(color)
                                .into_any_element(),
                        })
                        .child(
                            v_flex()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(quiet(meta, p))
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(if wide { 17. } else { 15. }))
                                        .child(f.title.clone()),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .text_xs()
                                        .child(dot(color))
                                        .child(div().text_color(color).child(level.clone()))
                                        .child(quiet(detail, p).flex_1()),
                                ),
                        )
                        .child(next(p)),
                )
                .on_click(move |ev, win, cx| {
                    if let Some(id) = &id {
                        let _ = owner.update(cx, |s, cx| s.open_resource(id, win, cx));
                    } else {
                        fallback(ev, win, cx)
                    }
                });
            features = features.child(tile);
        }
        if n == 0 {
            let runs = &e.runs;
            let successes = runs.iter().filter(|r| r.error.is_none()).count();
            let text = if runs.is_empty() {
                o.dashboard.coverage_empty.clone()
            } else {
                fill(
                    &o.dashboard.coverage_count,
                    &[("succeeded", &successes), ("total", &runs.len())],
                )
            };
            features = features.child(
                panel(p)
                    .child(caption(&o.dashboard.coverage, cx))
                    .child(div().text_lg().child(text))
                    .child(
                        div()
                            .text_color(p.secondary)
                            .child(o.dashboard.coverage_note.clone()),
                    ),
            );
        }
        h_flex().gap_6().py_2().child(lead).child(features)
    }

    fn metrics(&self, b: &Summary, wide: bool, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let o = &w.desktop.overview;
        let e = &self.estate;
        let a = &o.atlas;
        let subs = e.subscriptions.len();
        let groups = e.groups.len();
        let mut totals = vec![
            (
                &o.resources,
                e.rows.len(),
                IconName::Layers,
                Route::Estate,
                format!(
                    "{}  ·  {}",
                    fill(a.subscriptions.pick(subs), &[("count", &subs)]),
                    fill(
                        o.dashboard.groups_context.pick(groups),
                        &[("count", &groups)]
                    )
                ),
            ),
            (
                &o.relationships,
                e.edges.len(),
                IconName::GitBranch,
                Route::Explore,
                fill(
                    w.gpui.brief_connected.pick(b.connected),
                    &[("count", &b.connected)],
                ),
            ),
        ];
        if wide {
            let regions = self.regions.iter().take_while(|(_, n)| *n > 0);
            let names = regions
                .clone()
                .take(2)
                .map(|(r, _)| r.display_name.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            let total = regions.count();
            if total > 0 {
                totals.push((
                    &w.desktop.nav.regions,
                    total,
                    IconName::Globe,
                    Route::Regions,
                    names,
                ));
            }
        }
        let mut strip = h_flex()
            .bg(p.panel)
            .rounded_xl()
            .border_1()
            .border_color(p.line)
            .p_2()
            .gap_2();
        let divider = || div().w_px().h(px(54.)).bg(p.line);
        for (name, n, icon, route, description) in totals {
            let owner = self.owner.clone();
            let explore = self.relationships_action(None);
            strip = strip
                .child(
                    Button::new(("brief-metric", route as usize))
                        .ghost()
                        .flex_1()
                        .min_w_0()
                        .h_auto()
                        .p_3()
                        .child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(Icon::new(icon).text_color(p.accent))
                                        .child(
                                            div()
                                                .text_size(px(24.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(n.to_string()),
                                        )
                                        .child(name.clone())
                                        .child(div().flex_1())
                                        .child(next(p)),
                                )
                                .child(quiet(description, p)),
                        )
                        .on_click(move |ev, win, cx| {
                            if route == Route::Explore {
                                return explore(ev, win, cx);
                            }
                            let _ = owner.update(cx, |s, cx| {
                                s.show(route, win, cx);
                                if route == Route::Estate
                                    && let Some(ws) = &s.workspace
                                {
                                    ws.explorer.update(cx, |v, cx| v.show_scope(None, win, cx))
                                }
                            });
                        }),
                )
                .child(divider());
        }
        let mut legend = h_flex().min_w_0().gap_1().flex_wrap();
        for (level, n) in LEVELS.into_iter().zip(b.severity).filter(|(_, n)| *n > 0) {
            let color = tone(level, p);
            legend = legend.child(
                Button::new(("brief-level", level as usize))
                    .ghost()
                    .small()
                    .px_2()
                    .bg(color.opacity(0.1))
                    .child(dot(color))
                    .child(format!(
                        "{}  {n}",
                        w.common.severity.get(level.as_str()).label
                    ))
                    .on_click(self.finding_action(Some(level))),
            );
        }
        strip.child(
            v_flex()
                .w(relative(if wide { 0.30 } else { 0.38 }))
                .px_3()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(caption(&w.desktop.nav.findings, cx)),
                        )
                        .child(legend),
                )
                .child(sidebar::severity_bar(b.severity, p)),
        )
    }

    fn deltas(&self, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let h = &d.history;
        let owner = self.owner.clone();
        let Some(Ok(diff)) = &self.brief.comparison else {
            let message = if self.brief.pending.is_some() {
                &d.shell.loading_title
            } else if self.brief.comparison.is_some() {
                &w.gpui.comparison_error
            } else {
                &d.overview.dashboard.changes_empty
            };
            return panel(p)
                .child(heading(
                    &d.nav.history,
                    link("changes-open", cx)
                        .tooltip(d.nav.history.clone())
                        .on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |s, cx| s.show(Route::Changes, win, cx));
                        }),
                ))
                .child(div().text_color(p.secondary).child(message.clone()));
        };
        let go = |filter: Option<String>| {
            let owner = self.owner.clone();
            let base = diff.base.clone();
            move |_: &ClickEvent, win: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |s, cx| {
                    s.show(Route::Changes, win, cx);
                    if let Some(ws) = &s.workspace {
                        ws.reviews[2]
                            .update(cx, |r, cx| r.show_changes(&base, filter.clone(), win, cx))
                    }
                });
            }
        };
        let title = fill(&w.gpui.since_date, &[("date", &diff.date)]);
        let total: usize = diff.rows.iter().map(|d| d.count).sum();
        let mut col = panel(p).child(heading(
            &title,
            link("changes-open", cx)
                .label(fill(w.gpui.brief_changes.pick(total), &[("count", &total)]))
                .on_click(go(None)),
        ));
        if total == 0 {
            return col.child(div().text_color(p.secondary).child(fill(
                &d.overview.dashboard.changes_none,
                &[("date", &diff.date)],
            )));
        }
        for (i, (name, color)) in [
            (&h.added, p.success),
            (&h.changed, p.accent),
            (&h.removed, p.danger),
        ]
        .into_iter()
        .enumerate()
        {
            let delta = &diff.rows[i];
            let mut names = delta.names.join(" · ");
            if delta.count > delta.names.len() {
                names.push_str(" …")
            }
            col = col.child(
                Button::new(("delta", i))
                    .ghost()
                    .w_full()
                    .h_auto()
                    .p_2()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .child(
                                div()
                                    .min_w(px(26.))
                                    .text_size(px(24.))
                                    .text_color(color)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(delta.count.to_string()),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .gap_1()
                                    .child(name.clone())
                                    .when(!names.is_empty(), |v| v.child(quiet(names, p))),
                            )
                            .child(next(p)),
                    )
                    .on_click(go(Some(name.clone()))),
            );
        }
        col
    }

    fn coverage(&self, b: &Summary, cx: &App) -> Div {
        let p = palette(cx);
        let e = &self.estate;
        let w = words(cx);
        let o = &w.desktop.overview;
        let n = e.rows.len();
        let owner = self.owner.clone();
        let untagged = !b.partial_gaps && b.tagged < n;
        let action = link("brief-governance", cx)
            .label(if !untagged {
                w.desktop.nav.governance.clone()
            } else {
                w.gpui.review_gaps.clone()
            })
            .on_click(move |_, win, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.show(Route::Governance, win, cx);
                    if let Some(ws) = &s.workspace {
                        let filter = untagged.then(|| words(cx).desktop.estate.untagged.clone());
                        ws.reviews[1].update(cx, |r, cx| r.show_badge(None, filter, win, cx));
                    }
                });
            });
        let mut col = panel(p).child(heading(&o.tag_coverage, action));
        if n == 0 {
            return col.child(quiet(fill(o.atlas.resources.pick(0), &[("count", &0)]), p));
        }
        let pct = format!("{}%", azdocs::report::governance::percent(b.tagged, n));
        let cells = if n <= 30 {
            h_flex().w_full().gap_1().children((0..n).map(|i| {
                div().h_4().flex_1().rounded_sm().bg(if i < b.tagged {
                    p.success
                } else {
                    p.warning
                })
            }))
        } else {
            meter(b.tagged as f32 / n as f32, p.success, cx)
                .h_3()
                .bg(p.warning)
        };
        col = col.child(
            h_flex()
                .gap_4()
                .py_2()
                .child(
                    div()
                        .text_size(px(30.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(pct),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(cells)
                        .child(quiet(
                            fill(&o.atlas.tagged, &[("tagged", &b.tagged), ("total", &n)]),
                            p,
                        )),
                ),
        );
        if b.gaps.is_empty() {
            return col.child(
                div()
                    .text_color(p.secondary)
                    .child(o.dashboard.tags_note.clone()),
            );
        }
        for &ix in &b.gaps {
            let r = &e.rows[ix];
            let id = r.resource.id.clone();
            let owner = self.owner.clone();
            let keys = r
                .issues
                .iter()
                .find(|f| f.query_name == "missing_required_tags")
                .and_then(|f| f.detail.as_ref())
                .and_then(|v| v["missing"].as_array())
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let label = if !keys.is_empty() {
                fill(&w.gpui.gap_keys, &[("value", &keys)])
            } else if !r.tagged() {
                o.dashboard.untagged.clone()
            } else {
                w.gpui.atlas_missing_required.clone()
            };
            col = col.child(
                Button::new(("brief-gap", ix))
                    .ghost()
                    .p_2()
                    .h_auto()
                    .w_full()
                    .tooltip(label.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .child(art(&self.browser.icons[&r.resource.azure_type]))
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .gap_1()
                                    .child(div().truncate().child(r.resource.name.clone()))
                                    .child(quiet(label, p).text_color(p.warning)),
                            )
                            .child(next(p)),
                    )
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
                    }),
            );
        }
        col
    }

    fn group_summary(&self, b: &Summary, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let e = &self.estate;
        let o = &words(cx).desktop.overview;
        let mut col = panel(p).child(heading(
            &o.resource_groups,
            link("brief-groups", cx)
                .label(fill(
                    &words(cx).gpui.brief_groups,
                    &[("count", &e.groups.len())],
                ))
                .tooltip(o.atlas.name.clone())
                .on_click(cx.listener(|s, _, _, cx| {
                    s.atlas.summary = true;
                    if s.atlas.scope.take().is_some() {
                        s.atlas.data = None;
                        s.atlas.pending = None;
                    }
                    s.atlas.spatial = true;
                    s.prepare_overview(cx);
                    cx.notify();
                })),
        ));
        for &ix in &b.groups {
            let g = &e.groups[ix];
            let sub = e
                .subscriptions
                .iter()
                .find(|s| s.id == g.subscription)
                .map_or(&g.subscription, |s| &s.name);
            let target = GroupTarget {
                ix,
                layer: 0,
                key: None,
                kind: None,
            };
            let owner = self.owner.clone();
            let fraction = g.members.len() as f32 / e.rows.len().max(1) as f32;
            col = col.child(
                Button::new(("brief-group", ix))
                    .ghost()
                    .w_full()
                    .p_2()
                    .h_auto()
                    .tooltip(g.name.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .child(art(&self.browser.group))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(div().truncate().child(g.name.clone()))
                                    .child(quiet(sub.clone(), p)),
                            )
                            .child(
                                v_flex()
                                    .w(px(62.))
                                    .gap_1()
                                    .child(div().text_right().child(g.members.len().to_string()))
                                    .child(if cx.reduce_motion() {
                                        meter(fraction, p.accent, cx)
                                    } else {
                                        bar(("share", ix), fraction, p.accent, cx)
                                    }),
                            )
                            .child(next(p)),
                    )
                    .on_click(move |_, win, cx| target.open(&owner, win, cx)),
            );
        }
        col
    }
}

#[cfg(test)]
mod tests;
