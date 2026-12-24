//! Snapshot dashboard and shortcuts to the underlying evidence.
use super::*;
mod charts;
mod model;
use crate::theme::Palette;
use azdocs::{labels::fill, model::Severity};
use gpui_kit::component::button::ButtonCustomVariant;
const LEVELS: [Severity; 4] = [
    Severity::High,
    Severity::Medium,
    Severity::Low,
    Severity::Info,
];

impl Shell {
    pub(super) fn open_group(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        self.show(Route::Estate, win, cx);
        if let Some(ws) = &self.workspace {
            ws.explorer.update(cx, |e, cx| e.group(ix, win, cx));
        }
    }

    /// The findings by check, or those of one.
    pub(in crate::shell) fn open_check(
        &mut self,
        check: Option<&str>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show(Route::Findings, win, cx);
        if let Some(ws) = &self.workspace {
            ws.reviews[0].update(cx, |r, cx| r.show_check(check, win, cx));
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
                h_flex().px_5().pt_4().child(
                    plain("back-overview")
                        .icon(Icon::new(IconName::ChevronLeft).small())
                        .label(words(cx).desktop.nav.overview.clone())
                        .on_click(cx.listener(|s, _, _, cx| s.close_details(cx))),
                ),
            )
            .child(self.dashboard(cx))
    }
}

pub(in crate::shell::maps) use model::State;
use model::{Comparison, Fit, Summary, resource};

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

fn heading(name: &str, action: Button) -> Div {
    title(name).child(action)
}
/// As tall as one with a link, so rows of panels line up.
fn title(name: &str) -> Div {
    h_flex().gap_1().min_h(px(24.)).child(
        div()
            .min_w_0()
            .flex_1()
            .truncate()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.to_owned()),
    )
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
fn panel(cx: &App) -> Div {
    card(cx).min_w_0().flex_1().gap_2().p_3()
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
        let rem = win.rem_size();
        let seen = win.viewport_size();
        // Room for the findings and the map side by side.
        let wide = seen.width >= rem * 86.;
        let others = b.checks.len() > Fit::LEAST.priority;
        let panels = 3 + usize::from(!b.shares.is_empty()) + usize::from(others);
        // All in one row once there is room for it. Before that four go two and
        // two, not three and one.
        let across = if (seen.width / rem / 24.) as usize > panels {
            panels
        } else if wide && panels != 4 {
            3
        } else {
            2
        };
        let lines = panels.div_ceil(across);
        // About what the page needs at its least, in rems.
        let least = if wide { 34. } else { 56. } + 14. * lines as f32;
        let fit = Fit::new(
            (seen.height - Shell::BAR) / rem - least,
            lines,
            b.checks.len(),
        );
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
        // The rows share whatever height is left, so a bigger window has bigger
        // panels and not an empty foot.
        let row = |share: f32| {
            h_flex()
                .items_stretch()
                .gap_3()
                .flex_shrink_0()
                .flex_grow(share)
        };
        let regions = self.regions.iter().take_while(|(_, n)| *n > 0).count();
        let map = panel(cx).min_h(rems(16.)).child(heading(
            &coverage.regions,
            link("dashboard-map", cx)
                .label(fill(a.regions.pick(regions), &[("count", &regions)]))
                .on_click(self.show_action(Route::Regions)),
        ));
        let map = map.child(self.world(false, cx).rounded(px(8.)));
        let findings = self.findings_summary(b, fit, cx);
        let mut lists = vec![];
        if !b.shares.is_empty() {
            lists.push(self.subscriptions(b, fit, cx));
        }
        lists.push(self.group_summary(b, fit, cx));
        lists.push(self.coverage(b, fit, cx));
        lists.push(self.connected(b, fit, cx));
        if others {
            lists.push(self.other_checks(b, fit, cx));
        }
        let mut lists = lists.into_iter().peekable();
        let mut body = v_flex()
            .w_full()
            .min_h(seen.height - Shell::BAR)
            .px_4()
            .pt_2()
            .pb_4()
            .gap_3()
            .child(tenant)
            .map(|v| {
                if wide {
                    v.child(
                        row(1.)
                            .child(findings.flex_none().w(relative(0.58)))
                            .child(map),
                    )
                } else {
                    v.child(findings.flex_none())
                        .child(map.flex_none().h(rems(16.)))
                }
            })
            .child(self.resources_summary(b, fit, wide, cx));
        while lists.peek().is_some() {
            body = body.child(row(1.).children(lists.by_ref().take(across)));
        }
        v_flex().flex_1().min_w_0().min_h_0().bg(p.canvas).child(
            div()
                .id("intelligence")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(body),
        )
    }

    /// The one place for findings: how many, how bad and which to open first.
    fn findings_summary(&self, b: &Summary, fit: Fit, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let o = &w.desktop.overview;
        let card = panel(cx).child(heading(
            &o.dashboard.severity,
            link("all-findings", cx)
                .label(o.review_all.clone())
                .on_click(self.finding_action(None)),
        ));
        if self.estate.findings.is_empty() {
            return card
                .child(quiet(b.headline.clone(), p))
                .child(quiet(w.gpui.review_coverage.clone(), p));
        }
        let mut first = v_flex().flex_1().min_w_0().gap_2().justify_center().child(
            v_flex()
                .gap_0p5()
                .child(caption(&w.gpui.priority_review, cx))
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} {}", b.headline, b.emphasis).trim().to_owned()),
                )
                .when(b.affected > 0, |v| {
                    v.child(quiet(
                        fill(w.gpui.affected.pick(b.affected), &[("count", &b.affected)]),
                        p,
                    ))
                }),
        );
        for &ix in b.priority.iter().take(fit.priority) {
            first = first.child(self.priority(ix, b, cx));
        }
        card.child(
            h_flex()
                .flex_1()
                .items_center()
                .gap_5()
                .child(self.severity(b, fit.ring, cx))
                .child(first),
        )
    }

    fn priority(&self, ix: usize, b: &Summary, cx: &App) -> Button {
        let p = palette(cx);
        let e = &self.estate;
        let w = words(cx);
        let o = &w.desktop.overview;
        let f = &e.findings[ix];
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
        let color = severity_color(f.severity.as_str(), cx);
        let level = &w.common.severity.get(f.severity.as_str()).label;
        let owner = self.owner.clone();
        let mut detail = f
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
        let times = b
            .checks
            .iter()
            .find(|c| e.findings[c.finding].query_name == f.query_name)
            .map_or(1, |c| c.count);
        if times > 1 {
            let times = fill(w.gpui.occurrences.pick(times), &[("count", &times)]);
            detail = format!("{times}  ·  {detail}");
        }
        let tint = p.panel.blend(color.opacity(0.1));
        let over = p.panel.blend(color.opacity(0.16));
        card_button(("priority", ix), cx)
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(tint)
                    .foreground(p.text)
                    .hover(over)
                    .active(over)
                    .shadow(false),
            )
            .bg(tint)
            .border_color(color.opacity(0.35))
            .w_full()
            .min_w_0()
            .h_auto()
            .px_3()
            .py_2()
            .accessibility_label(format!("{level} · {} · {meta}", f.title))
            .tooltip(f.title.clone())
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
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
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .truncate()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(f.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(severity_ink(f.severity.as_str(), cx))
                                            .child(level.clone()),
                                    ),
                            )
                            .child(quiet(meta, p))
                            .child(quiet(detail, p)),
                    )
                    .children(resource(e, f).map(|row| self.locate(("priority-map", ix), row, cx)))
                    .child(next(p)),
            )
            .on_click(move |_, win, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.jump(crate::record::Jump::Finding(ix), win, cx)
                });
            })
    }

    /// The one place for the number of resources, what they are, and what came
    /// and went.
    fn resources_summary(&self, b: &Summary, fit: Fit, wide: bool, cx: &App) -> Div {
        let p = palette(cx);
        let o = &words(cx).desktop.overview;
        let e = &self.estate;
        let (subs, groups) = (e.subscriptions.len(), e.groups.len());
        let owner = self.owner.clone();
        let total = Button::new(("brief-metric", Route::Estate as usize))
            .ghost()
            .rounded(px(10.))
            .flex_none()
            .w(rems(12.))
            .h_auto()
            .self_start()
            .px_0()
            .py_0p5()
            .accessibility_label(format!("{} · {}", o.resources, e.rows.len()))
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(o.resources.clone()),
                            )
                            .child(next(p)),
                    )
                    .child(
                        div()
                            .text_size(rems(3.2))
                            .line_height(rems(3.6))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ink(p.info, cx))
                            .child(e.rows.len().to_string()),
                    )
                    .child(quiet(
                        fill(o.atlas.subscriptions.pick(subs), &[("count", &subs)]),
                        p,
                    ))
                    .child(quiet(
                        fill(
                            o.dashboard.groups_context.pick(groups),
                            &[("count", &groups)],
                        ),
                        p,
                    )),
            )
            .on_click(move |_, win, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.show(Route::Estate, win, cx);
                    if let Some(ws) = &s.workspace {
                        ws.explorer.update(cx, |v, cx| v.show_scope(None, win, cx))
                    }
                });
            });
        let part = || {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .pl_4()
                .border_l(HAIR)
                .border_color(p.line)
        };
        let now = h_flex()
            .items_stretch()
            .gap_4()
            .flex_1()
            .min_w_0()
            .child(total)
            .child(self.composition(part(), b, fit.types, cx));
        let card = panel(cx).flex_none();
        if !b.has_baseline {
            return card.child(now);
        }
        if wide {
            let changes = self.deltas(part().flex_none().w(relative(0.34)), cx);
            return card.child(h_flex().items_stretch().gap_4().child(now).child(changes));
        }
        card.gap_3().child(now).child(self.deltas(
            v_flex().gap_2().pt_3().border_t(HAIR).border_color(p.line),
            cx,
        ))
    }

    /// A line of a list: what it is, a note under it, and its share of the most.
    /// The way from a resource named here to its place on the map.
    fn locate(&self, id: impl Into<ElementId>, ix: usize, cx: &App) -> Button {
        let owner = self.owner.clone();
        crate::record::map_button(
            id,
            &self.estate.rows[ix].resource.name,
            palette(cx).secondary,
            cx,
        )
        .on_click(move |_, win, cx| {
            cx.stop_propagation();
            let _ = owner.update(cx, |s, cx| s.jump(crate::record::Jump::Map(ix), win, cx));
        })
    }

    fn ranked(
        &self,
        id: impl Into<ElementId>,
        art: impl IntoElement,
        (name, note): (String, String),
        (count, share): (usize, Option<f32>),
        cx: &App,
    ) -> Button {
        let p = palette(cx);
        Button::new(id)
            .ghost()
            .w_full()
            .h_auto()
            .px_2()
            .py_1p5()
            .accessibility_label(format!("{name} · {note} · {count}"))
            .tooltip(name.clone())
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(art)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .child(quiet(note, p)),
                    )
                    .child(
                        v_flex()
                            .when(share.is_some(), |v| v.w(relative(0.29)))
                            .gap_1()
                            .child(
                                div()
                                    .text_right()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(count.to_string()),
                            )
                            .children(share.map(|v| meter(v, p.resources, cx))),
                    )
                    .child(next(p)),
            )
    }

    fn subscriptions(&self, b: &Summary, fit: Fit, cx: &App) -> Div {
        let e = &self.estate;
        let w = words(cx);
        let mut col = panel(cx).gap_1().child(title(&w.gpui.by_subscription));
        for s in b.shares.iter().take(fit.list) {
            let ix = s.subscription;
            let findings = &w.desktop.overview.atlas.findings;
            let note = fill(
                &w.gpui.subscription_line,
                &[
                    (
                        "findings",
                        &fill(findings.pick(s.findings), &[("count", &s.findings)]),
                    ),
                    (
                        "tagged",
                        &azdocs::report::governance::percent(s.tagged, s.resources),
                    ),
                ],
            );
            let owner = self.owner.clone();
            col = col.child(
                self.ranked(
                    ("brief-subscription", ix),
                    art(&self.browser.subscription),
                    (e.subscriptions[ix].name.clone(), note),
                    (
                        s.resources,
                        Some(s.resources as f32 / e.rows.len().max(1) as f32),
                    ),
                    cx,
                )
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.show(Route::Estate, win, cx);
                        if let Some(ws) = &s.workspace {
                            ws.explorer
                                .update(cx, |v, cx| v.show_scope(Some(ix), win, cx))
                        }
                    });
                }),
            );
        }
        col
    }

    fn connected(&self, b: &Summary, fit: Fit, cx: &App) -> Div {
        let e = &self.estate;
        let w = words(cx);
        let n = e.edges.len();
        let mut col = panel(cx)
            .gap_1()
            .child(heading(
                &w.gpui.most_connected,
                link("brief-groups", cx)
                    .label(fill(w.gpui.relationship_count.pick(n), &[("count", &n)]))
                    .tooltip(w.desktop.topology.map_view.clone())
                    .on_click(self.relationships_action()),
            ))
            .child(quiet(
                fill(
                    w.gpui.brief_connected.pick(b.connected),
                    &[("count", &b.connected)],
                ),
                palette(cx),
            ));
        for &(ix, links) in b.busiest.iter().take(fit.list) {
            let r = &e.rows[ix];
            let owner = self.owner.clone();
            col = col.child(
                self.ranked(
                    ("brief-connected", ix),
                    art(&self.browser.icons[&r.resource.azure_type]),
                    (r.resource.name.clone(), r.kind.clone()),
                    (links, None),
                    cx,
                )
                .child(self.locate(("connected-map", ix), ix, cx))
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.jump(crate::record::Jump::Network(ix), win, cx)
                    });
                }),
            );
        }
        col
    }

    /// The checks that the findings at the top do not already show.
    fn other_checks(&self, b: &Summary, fit: Fit, cx: &App) -> Div {
        let e = &self.estate;
        let w = words(cx);
        let n = b.checks.len();
        let owner = self.owner.clone();
        let mut col = panel(cx).gap_1().child(heading(
            &w.gpui.other_checks,
            link("brief-checks", cx)
                .label(fill(w.gpui.failing_checks.pick(n), &[("count", &n)]))
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| s.open_check(None, win, cx));
                }),
        ));
        let shown = |c: &&model::Check| {
            let name = &e.findings[c.finding].query_name;
            !b.priority
                .iter()
                .take(fit.priority)
                .any(|&ix| e.findings[ix].query_name == *name)
        };
        for c in b.checks.iter().filter(shown).take(fit.list) {
            let f = &e.findings[c.finding];
            let key = f.query_name.clone();
            let owner = self.owner.clone();
            col = col.child(
                self.ranked(
                    ("brief-check", c.finding),
                    dot(severity_color(f.severity.as_str(), cx)),
                    (
                        display_key(&f.query_name, cx),
                        w.common.severity.get(f.severity.as_str()).label.clone(),
                    ),
                    (c.count, None),
                    cx,
                )
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| s.open_check(Some(&key), win, cx));
                }),
            );
        }
        col
    }

    fn deltas(&self, base: Div, cx: &App) -> Div {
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
            return base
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
            // The counts are of resources, so the list one opens is too.
            let category = filter.as_ref().map(|_| w.common.columns.resources.clone());
            move |_: &ClickEvent, win: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |s, cx| {
                    s.show(Route::Changes, win, cx);
                    if let Some(ws) = &s.workspace {
                        ws.reviews[2].update(cx, |r, cx| {
                            r.show_changes(&base, category.clone(), filter.clone(), win, cx)
                        })
                    }
                });
            }
        };
        let title = fill(&w.gpui.since_date, &[("date", &diff.date)]);
        let total: usize = diff.rows.iter().map(|d| d.count).sum();
        let mut col = base.child(heading(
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
        let colors = [p.success, p.info, p.danger];
        col = col.child(
            h_flex().w_full().h_3().gap_1().children(
                diff.rows
                    .iter()
                    .zip(colors)
                    .filter(|(d, _)| d.count > 0)
                    .map(|(d, color)| {
                        div()
                            .h_full()
                            .rounded_sm()
                            .bg(color)
                            .min_w(px(6.))
                            .w(relative(d.count as f32 / total as f32))
                    }),
            ),
        );
        for (i, (name, color)) in [
            (&h.added, p.success),
            (&h.changed, p.info),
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
                                    .text_color(ink(color, cx))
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

    fn coverage(&self, b: &Summary, fit: Fit, cx: &App) -> Div {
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
                let gaps = n - b.tagged;
                fill(w.gpui.untagged_count.pick(gaps), &[("count", &gaps)])
            })
            .tooltip(fill(
                &o.atlas.tagged,
                &[("tagged", &b.tagged), ("total", &n)],
            ))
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
        let mut col = panel(cx).child(heading(&o.tag_coverage, action));
        if n == 0 {
            return col.child(quiet(fill(o.atlas.resources.pick(0), &[("count", &0)]), p));
        }
        let pct = format!("{}%", azdocs::report::governance::percent(b.tagged, n));
        let cells = if n <= 30 {
            h_flex().w_full().gap_1().children((0..n).map(|i| {
                div().h_5().flex_1().rounded_sm().bg(if i < b.tagged {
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
                .child(
                    div()
                        .text_size(rems(2.4))
                        .line_height(rems(2.8))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.success_text)
                        .child(pct),
                )
                .child(div().flex_1().min_w_0().child(cells)),
        );
        if b.gaps.is_empty() {
            return col.child(
                div()
                    .text_color(p.secondary)
                    .child(o.dashboard.tags_note.clone()),
            );
        }
        for &ix in b.gaps.iter().take(fit.gaps) {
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
                                    .child(quiet(label, p).text_color(p.warning_text)),
                            )
                            .child(self.locate(("gap-map", ix), ix, cx))
                            .child(next(p)),
                    )
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| s.jump(target, win, cx));
                    }),
            );
        }
        col
    }

    fn group_summary(&self, b: &Summary, fit: Fit, cx: &App) -> Div {
        let e = &self.estate;
        let o = &words(cx).desktop.overview;
        let mut col = panel(cx).gap_1().child(title(&o.resource_groups));
        for &ix in b.groups.iter().take(fit.list) {
            let g = &e.groups[ix];
            let sub = e
                .subscriptions
                .iter()
                .find(|s| s.id == g.subscription)
                .map_or(&g.subscription, |s| &s.name);
            let owner = self.owner.clone();
            let n = g.members.len();
            col = col.child(
                self.ranked(
                    ("brief-group", ix),
                    art(&self.browser.group),
                    (g.name.clone(), sub.clone()),
                    (n, Some(n as f32 / e.rows.len().max(1) as f32)),
                    cx,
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
