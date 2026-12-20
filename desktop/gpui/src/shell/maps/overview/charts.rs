use super::*;
use gpui_kit::component::Disableable;
use gpui_kit::component::chart::{AreaChart, PieChart};

fn share_label(n: usize, total: usize) -> String {
    const MIN: f64 = 0.1;
    const MAX: f64 = 100. - MIN;
    let share = n as f64 * 100. / total.max(1) as f64;
    if n > 0 && share < MIN {
        format!("<{MIN}%")
    } else if n < total && share > MAX {
        format!(">{MAX}%")
    } else if share.fract() == 0. {
        format!("{share}%")
    } else {
        format!("{share:.1}%")
    }
}

impl Maps {
    pub(super) fn trend(&self, summary: &Summary, cx: &App) -> Option<Div> {
        let points = &summary.trend;
        let [latest, .., oldest] = points.as_slice() else {
            return None;
        };
        let w = words(cx);
        let p = palette(cx);
        let d = &w.desktop;
        let owner = self.owner.clone();
        let card = panel(p).child(heading(
            &d.history.trend,
            link("dashboard-history", cx)
                .label(w.gpui.show_history.clone())
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.show(Route::Changes, win, cx);
                        if let Some(ws) = &s.workspace {
                            ws.reviews[2].update(cx, |r, cx| r.show_history(cx));
                        }
                    });
                }),
        ));
        let history = &self.estate.history;
        let oldest = &history[*oldest];
        let latest = &history[*latest];
        // A date can repeat, including the minute. Use the snapshot id as the scale key.
        let data: Vec<_> = points
            .iter()
            .rev()
            .map(|&ix| {
                let o = &history[ix];
                (
                    SharedString::from(o.id.clone()),
                    o.resources,
                    o.findings,
                    SharedString::from(o.date.clone()),
                )
            })
            .collect();
        let max_resources = data.iter().map(|o| o.1).max().unwrap_or_default();
        let res_step = max_resources / 3 + 1;
        let max_findings = data.iter().map(|o| o.2).max().unwrap_or_default();
        let find_step = max_findings / 2 + 1;
        let resources_graph = AreaChart::new(data.clone())
            .id("snapshot-series-resources")
            .x(|o| o.0.clone())
            .x_axis(false)
            .tooltip_title(|o| o.3.clone())
            .y(|o| o.1 as f64)
            .linear()
            .name(d.overview.resources.clone())
            .stroke(p.accent)
            .fill(p.accent.opacity(0.14))
            .y_axis(true)
            .y_domain(0., res_step as f64 * 3.)
            .y_padding(0., 0.)
            .y_tick_count(4)
            .y_tick_format(|v| format!("{v:.0}"))
            .appear(!cx.reduce_motion());
        let findings_graph = AreaChart::new(data)
            .id("snapshot-series-findings")
            .x(|o| o.0.clone())
            .x_axis(false)
            .tooltip_title(|o| o.3.clone())
            .y(|o| o.2 as f64)
            .linear()
            .name(d.nav.findings.clone())
            .stroke(p.governance)
            .fill(p.governance.opacity(0.14))
            .y_axis(true)
            .y_domain(0., find_step as f64 * 2.)
            .y_padding(0., 0.)
            .y_tick_count(3)
            .y_tick_format(|v| format!("{v:.0}"))
            .appear(!cx.reduce_motion());
        let series = |name: &str, color, n: u64| {
            h_flex()
                .gap_1()
                .child(dot(color))
                .child(quiet(name.to_owned(), p))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.to_string()),
                )
        };
        Some(
            card.child(
                h_flex()
                    .gap_3()
                    .child(series(&d.overview.resources, p.accent, latest.resources))
                    .child(div().flex_1())
                    .child(quiet(
                        fill(&w.gpui.recent_trend, &[("count", &points.len())]),
                        p,
                    )),
            )
            .child(
                div()
                    .id("dashboard-trend")
                    .h(rems(3.75))
                    .child(resources_graph),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(series(&d.nav.findings, p.governance, latest.findings)),
            )
            .child(
                div()
                    .id("dashboard-trend-findings")
                    .h(rems(2.))
                    .child(findings_graph),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(quiet(oldest.date.clone(), p))
                    .child(quiet(latest.date.clone(), p)),
            ),
        )
    }

    pub(super) fn severity(&self, b: &Summary, wide: bool, cx: &App) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let o = &w.desktop.overview;
        let total = self.estate.findings.len();
        let card = panel(p).flex_none().w(relative(0.42)).child(heading(
            &o.dashboard.severity,
            link("all-findings", cx)
                .label(o.review_all.clone())
                .on_click(self.finding_action(None)),
        ));
        if total == 0 {
            return card
                .child(quiet(o.no_findings.clone(), p))
                .child(quiet(w.gpui.review_coverage.clone(), p));
        }
        let mut slices = Vec::new();
        let mut legend = v_flex().min_w_0().flex_1().gap_1();
        for (level, n) in LEVELS.into_iter().zip(b.severity) {
            let name = &w.common.severity.get(level.as_str()).label;
            let color = tone(level, p);
            if n > 0 {
                slices.push((n, color, SharedString::from(name.clone())));
            }
            let share = share_label(n, total);
            legend = legend.child(
                Button::new(("brief-level", level as usize))
                    .ghost()
                    .small()
                    .w_full()
                    .h_8()
                    .px_2()
                    .accessibility_label(format!("{name} · {n} · {share}"))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(dot(color))
                            .child(div().flex_1().truncate().child(name.clone()))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(n.to_string()))
                            .child(quiet(share, p).w_16().text_right()),
                    )
                    .disabled(n == 0)
                    .on_click(self.finding_action(Some(level))),
            );
        }
        let chart = PieChart::new(slices)
            .id("severity-ring")
            .value(|s| s.0 as f32)
            .color(|s| s.1)
            .tooltip_name(|s| s.2.clone())
            .inner_radius_ratio(0.72)
            .appear(!cx.reduce_motion());
        let ring = div()
            .relative()
            .flex_none()
            .size(if wide { rems(10.) } else { rems(9.) })
            .child(chart)
            .child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(total.to_string()),
                    )
                    .child(quiet(w.desktop.nav.findings.clone(), p)),
            );
        card.child(h_flex().gap_2().flex_1().child(ring).child(legend))
    }

    pub(super) fn composition(&self, summary: &Summary, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let owner = self.owner.clone();
        let mut types = panel(p).gap_1().child(heading(
            &w.gpui.common_types,
            link("browse-types", cx)
                .label(w.desktop.overview.dashboard.all_types.clone())
                .tooltip(w.desktop.overview.dashboard.all_types.clone())
                .accessibility_label(w.desktop.overview.dashboard.all_types.clone())
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.show(Route::Estate, win, cx);
                        if let Some(ws) = &s.workspace {
                            ws.explorer.update(cx, |e, cx| e.show_types(None, win, cx));
                        }
                    });
                }),
        ));
        let Some(&(_, peak)) = summary.types.first() else {
            return types.child(quiet(w.desktop.overview.dashboard.empty.clone(), p));
        };
        for &(ix, n) in &summary.types {
            let r = &self.estate.rows[ix];
            let name = r.kind.clone();
            let owner = self.owner.clone();
            types = types.child(
                Button::new(("dashboard-type", ix))
                    .ghost()
                    .h_8()
                    .px_1()
                    .w_full()
                    .accessibility_label(format!("{name} · {n}"))
                    .tooltip(name.clone())
                    .child(
                        h_flex()
                            .gap_2()
                            .w_full()
                            .child(art(&self.browser.icons[&r.resource.azure_type]))
                            .child(div().flex_1().truncate().child(name.clone()))
                            .child(
                                meter(n as f32 / peak as f32, p.accent, cx)
                                    .w(relative(0.30))
                                    .h_2(),
                            )
                            .child(div().min_w(rems(2.)).text_right().child(n.to_string()))
                            .child(next(p)),
                    )
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.show(Route::Estate, win, cx);
                            if let Some(ws) = &s.workspace {
                                ws.explorer
                                    .update(cx, |e, cx| e.show_types(Some(&name), win, cx));
                            }
                        });
                    }),
            );
        }
        types
    }
}

#[cfg(test)]
mod tests {
    use super::share_label;

    #[test]
    fn unit_share_distinguishes_small_slices_from_an_empty_bucket() {
        assert_eq!(share_label(0, 5000), "0%");
        assert_eq!(share_label(1, 5000), "<0.1%");
        assert_eq!(share_label(4999, 5000), ">99.9%");
        assert_eq!(share_label(6, 1090), "0.6%");
    }
}
