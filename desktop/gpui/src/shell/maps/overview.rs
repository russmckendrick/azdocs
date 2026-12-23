//! Snapshot dashboard and shortcuts to the underlying evidence.
use super::*;
mod charts;
mod model;
use crate::theme::Palette;
use azdocs::{labels::fill, model::Severity};
const LEVELS: [Severity; 4] = [
    Severity::High,
    Severity::Medium,
    Severity::Low,
    Severity::Info,
];

fn tone(level: Severity, p: Palette) -> Hsla {
    match level {
        Severity::High => p.danger,
        Severity::Medium => p.warning,
        Severity::Low => p.info,
        Severity::Info => p.secondary,
    }
}
impl Shell {
    pub(super) fn open_group(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Estate, win, cx);
        if let Some(ws) = &self.workspace {
            ws.explorer.update(cx, |e, cx| e.group(ix, win, cx));
        }
    }
}
impl Maps {
    pub(in crate::shell) fn close_details(&mut self, cx: &mut Context<Self>) {
        self.snapshot_details = false;
        cx.notify();
    }

    pub(in crate::shell) fn initial_change_total(&self) -> Option<usize> {
        self.brief
            .comparison
            .as_ref()?
            .as_ref()
            .ok()
            .map(|diff| diff.rows.iter().map(|r| r.count).sum())
    }

    fn relationships_action(&self) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let owner = self.owner.clone();
        move |_, win, cx| {
            let _ = owner.update(cx, |s, cx| {
                if let Some(ws) = &s.workspace {
                    ws.maps.update(cx, |m, cx| m.estate_root(win, cx));
                }
                s.show(Route::Explore, win, cx);
            });
        }
    }
    fn show_action(&self, route: Route) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let owner = self.owner.clone();
        move |_, win, cx| {
            let _ = owner.update(cx, |s, cx| s.show(route, win, cx));
        }
    }
    fn finding_action(
        &self,
        level: Option<Severity>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let owner = self.owner.clone();
        move |_, win, cx| {
            let _ = owner.update(cx, |s, cx| {
                s.show(Route::Findings, win, cx);
                if let Some(ws) = &s.workspace {
                    let filter = level
                        .map(|level| words(cx).common.severity.get(level.as_str()).label.clone());
                    ws.reviews[0].update(cx, |r, cx| r.show_badge(None, filter, win, cx));
                }
            });
        }
    }

    pub(super) fn overview(&self, win: &Window, cx: &Context<Self>) -> Div {
        if !self.snapshot_details {
            return self.snapshot_dashboard(win, cx);
        }
        v_flex()
            .flex_1()
            .min_w_0()
            .child(
                div().p_2().child(
                    Button::new("back-overview")
                        .ghost()
                        .icon(Icon::new(IconName::ArrowLeft))
                        .label(words(cx).desktop.nav.overview.clone())
                        .on_click(cx.listener(|s, _, _, cx| s.close_details(cx))),
                ),
            )
            .child(self.dashboard(cx))
    }
}

pub(in crate::shell::maps) use model::State;
use model::{Comparison, Summary, resource};

impl Maps {
    pub(in crate::shell::maps) fn prepare_overview(&mut self, cx: &mut Context<Self>) {
        if self.brief.summary.is_some() || self.brief.pending.is_some() {
            return;
        }
        let e = self.estate.clone();
        let w = cx.global::<Words>().0.clone();
        self.brief.pending = Some(cx.spawn(async move |this, cx| {
            let (summary, e) = cx
                .background_spawn(
                    async move { crate::work::deep(move || (Summary::new(&e, &w), e)) },
                )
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
                .background_spawn(async move { crate::work::deep(move || Comparison::load(&e)) })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.brief.pending = None;
                s.brief.comparison = result.transpose();
                let _ = s.owner.update(cx, |_, cx| cx.notify());
                cx.notify()
            });
        }));
    }
}

fn heading(title: &str, action: Button) -> Div {
    h_flex()
        .gap_1()
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_base()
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
        .text_size(rems(0.8125))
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
        .p_3()
        .rounded_xl()
        .bg(p.panel)
        .border_1()
        .border_color(p.line)
}

impl Maps {
    fn snapshot_dashboard(&self, win: &Window, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let d = &w.desktop;
        let a = &d.overview.atlas;
        let Some(b) = &self.brief.summary else {
            return empty(&d.shell.loading_title, "", cx);
        };
        let wide = win.viewport_size().width >= win.rem_size() * 74.;
        let owner = self.owner.clone();
        let coverage = &d.overview.dashboard;
        let runs = self.estate.runs.len();
        let health = if runs == 0 {
            coverage.coverage_empty.clone()
        } else {
            fill(
                &d.history.health_summary,
                &[("succeeded", &b.successful), ("total", &runs)],
            )
        };
        let tenant = h_flex()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.estate.snapshot().name.clone()),
            )
            .child(quiet(b.note.clone(), p).flex_1())
            .child(
                Button::new("dashboard-health")
                    .ghost()
                    .small()
                    .child(dot(if runs == 0 {
                        p.secondary
                    } else if b.successful == runs {
                        p.success
                    } else {
                        p.warning
                    }))
                    .label(health)
                    .tooltip(coverage.coverage_note.clone())
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| s.show_health(win, cx));
                    }),
            )
            .child(
                Button::new("details")
                    .icon(Icon::new(IconName::Calendar))
                    .ghost()
                    .label(a.details.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.snapshot_details = true;
                        cx.notify()
                    })),
            );
        let row = || h_flex().items_stretch().gap_3().flex_none();
        let map = || {
            panel(p)
                .min_h(rems(14.))
                .child(heading(
                    &coverage.regions,
                    link("dashboard-map", cx)
                        .label(d.nav.regions.clone())
                        .on_click(self.show_action(Route::Regions)),
                ))
                .child(self.world(false, cx))
        };
        let trend = self.trend(b, cx);
        let has_trend = trend.is_some();
        let has_baseline = b.has_baseline;
        let body = v_flex()
            .mx_auto()
            .w_full()
            .max_w(rems(98.))
            .px_4()
            .py_2()
            .gap_3()
            .child(tenant)
            .child(self.metrics(b, cx))
            .when(!self.estate.findings.is_empty(), |v| {
                v.child(self.priority(b, wide, cx))
            })
            .child(
                row()
                    .child(trend.unwrap_or_else(map))
                    .child(self.severity(b, wide, cx)),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(
                        if has_baseline {
                            self.deltas(cx)
                        } else {
                            self.composition(b, cx)
                        }
                        .min_w(rems(20.)),
                    )
                    .child(self.coverage(b, cx).min_w(rems(20.)))
                    .child(self.group_summary(b, cx).min_w(rems(20.))),
            )
            .when(has_baseline, |v| {
                v.child(
                    row()
                        .flex_wrap()
                        .child(self.composition(b, cx).min_w(rems(22.)))
                        .when(has_trend, |v| v.child(map().min_w(rems(22.)))),
                )
            });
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
        let lead = v_flex()
            .w(relative(if wide { 0.29 } else { 0.25 }))
            .min_w_0()
            .gap_1()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(caption(&w.gpui.priority_review, cx))
                    .child(
                        link("priority-review-all", cx)
                            .label(o.review_all.clone())
                            .on_click(self.finding_action(None)),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} {}", b.headline, b.emphasis).trim().to_owned()),
            )
            .child(quiet(summary, p));
        let mut features = h_flex().flex_1().min_w_0().gap_2();
        let mut seen_checks = std::collections::HashSet::new();
        let mut picked: Vec<(usize, &azdocs::model::Finding)> = Vec::new();
        for (ix, f) in e.findings.iter().enumerate() {
            if seen_checks.insert(f.query_name.as_str()) {
                picked.push((ix, f));
                if picked.len() == 2 {
                    break;
                }
            }
        }
        if picked.len() < 2 {
            for (ix, f) in e.findings.iter().enumerate() {
                if !picked.iter().any(|(p_ix, _)| *p_ix == ix) {
                    picked.push((ix, f));
                    if picked.len() == 2 {
                        break;
                    }
                }
            }
        }
        for (ix, f) in picked {
            let row = resource(e, f).map(|i| &e.rows[i]);
            let meta = row.map_or_else(
                || {
                    f.resource_id
                        .as_deref()
                        .map(|id| e.target_name(id).to_owned())
                        .unwrap_or_else(|| o.estate_level.clone())
                },
                |r| format!("{}  ·  {}", e.groups[r.group].name, r.resource.name),
            );
            let color = tone(f.severity, p);
            let level = &w.common.severity.get(f.severity.as_str()).label;
            let owner = self.owner.clone();
            let detail = f
                .detail
                .as_ref()
                .and_then(|v| match (v["ruleName"].as_str(), v["port"].as_str()) {
                    (Some(rule), Some(port)) => Some(fill(
                        &w.gpui.brief_rule,
                        &[("name", &rule), ("value", &port)],
                    )),
                    _ => v["summary"]
                        .as_str()
                        .filter(|value| *value != f.title)
                        .map(str::to_owned),
                })
                .unwrap_or_else(|| display_key(&f.query_name, cx));
            let tile = Button::new(("priority", ix))
                .ghost()
                .flex_1()
                .min_w_0()
                .h_auto()
                .p_0()
                .rounded_xl()
                .accessibility_label(format!("{level} · {} · {meta}", f.title))
                .tooltip(f.title.clone())
                .child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .p_2()
                        .rounded_md()
                        .hover(|v| v.bg(p.hover))
                        .child(match row {
                            Some(r) => img(self.browser.icons[&r.resource.azure_type].clone())
                                .size_8()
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
                                        .text_sm()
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
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.jump(crate::record::Jump::Finding(ix), win, cx)
                    });
                });
            features = features.child(tile);
        }
        h_flex()
            .gap_3()
            .px_4()
            .py_1()
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .rounded_xl()
            .child(lead)
            .child(features)
    }

    fn metrics(&self, b: &Summary, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let o = &w.desktop.overview;
        let e = &self.estate;
        let a = &o.atlas;
        let subs = e.subscriptions.len();
        let groups = e.groups.len();
        let regions = self.regions.iter().take_while(|(_, n)| *n > 0);
        let names = regions
            .clone()
            .take(2)
            .map(|(r, _)| r.display_name.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        let totals = [
            (
                &o.resources,
                e.rows.len(),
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
                &w.desktop.nav.findings,
                e.findings.len(),
                Route::Findings,
                fill(&o.dashboard.high_context, &[("count", &b.severity[0])]),
            ),
            (
                &o.relationships,
                e.edges.len(),
                Route::Explore,
                fill(
                    w.gpui.brief_connected.pick(b.connected),
                    &[("count", &b.connected)],
                ),
            ),
            (
                &w.desktop.nav.regions,
                regions.count(),
                Route::Regions,
                names,
            ),
        ];
        let mut strip = h_flex().items_stretch().gap_3();
        for (name, n, route, description) in totals {
            let owner = self.owner.clone();
            let explore = self.relationships_action();
            let findings = self.finding_action(None);
            strip = strip.child(
                choice(("brief-metric", route as usize), false, cx)
                    .accessibility_label(format!("{name} · {n} · {description}"))
                    .tooltip(description.clone())
                    .flex_1()
                    .min_w_0()
                    .h_auto()
                    .px_3()
                    .py_2()
                    .border_1()
                    .border_color(p.line)
                    .rounded_xl()
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Icon::new(route.item(cx).1).small().text_color(p.secondary),
                                    )
                                    .child(div().truncate().flex_1().text_sm().child(name.clone()))
                                    .child(next(p)),
                            )
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(n.to_string()),
                            )
                            .child(quiet(description, p)),
                    )
                    .on_click(move |ev, win, cx| {
                        match route {
                            Route::Explore => return explore(ev, win, cx),
                            Route::Findings => return findings(ev, win, cx),
                            _ => {}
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
            );
        }
        strip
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
            } else {
                &w.gpui.comparison_error
            };
            return panel(p)
                .child(heading(
                    &d.nav.history,
                    link("changes-open", cx)
                        .accessibility_label(d.nav.history.clone())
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
        let colors = [p.success, p.accent, p.danger];
        col = col.child(
            h_flex()
                .w_full()
                .h_3()
                .rounded_md()
                .overflow_hidden()
                .children(
                    diff.rows
                        .iter()
                        .zip(colors)
                        .filter(|(d, _)| d.count > 0)
                        .map(|(d, color)| {
                            div()
                                .h_full()
                                .bg(color)
                                .w(relative(d.count as f32 / total as f32))
                        }),
                ),
        );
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
                    .accessibility_label(format!("{name} · {}", delta.count))
                    .ghost()
                    .w_full()
                    .h_auto()
                    .px_2()
                    .py_1()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .child(
                                div()
                                    .min_w(rems(1.625))
                                    .text_xl()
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
                        ws.reviews[1].update(cx, |r, cx| {
                            if untagged {
                                r.show_badge(None, filter, win, cx)
                            } else {
                                r.show_gaps(win, cx)
                            }
                        });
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
                        .text_2xl()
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
            let owner = self.owner.clone();
            let gap = r
                .issues
                .iter()
                .copied()
                .find(|&i| e.findings[i].query_name == "missing_required_tags");
            let target = gap.map_or(
                crate::record::Jump::Resource(ix),
                crate::record::Jump::Finding,
            );
            let keys = gap
                .map(|i| &e.findings[i])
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
                w.gpui.recorded_tag_gaps.clone()
            };
            col = col.child(
                Button::new(("brief-gap", ix))
                    .accessibility_label(format!("{} · {label}", r.resource.name))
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
                        let _ = owner.update(cx, |s, cx| s.jump(target, win, cx));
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
                .label(words(cx).gpui.connections.clone())
                .tooltip(words(cx).desktop.topology.map_view.clone())
                .on_click(self.relationships_action()),
        ));
        for &ix in &b.groups {
            let g = &e.groups[ix];
            let sub = e
                .subscriptions
                .iter()
                .find(|s| s.id == g.subscription)
                .map_or(&g.subscription, |s| &s.name);
            let owner = self.owner.clone();
            let fraction = g.members.len() as f32 / e.rows.len().max(1) as f32;
            col = col.child(
                Button::new(("brief-group", ix))
                    .ghost()
                    .w_full()
                    .p_2()
                    .h_auto()
                    .accessibility_label(format!("{} · {sub} · {}", g.name, g.members.len()))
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
                                    .w(relative(0.29))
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
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| s.open_group(ix, win, cx));
                    }),
            );
        }
        col
    }
}

#[cfg(test)]
mod tests;
