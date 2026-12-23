use super::*;
use gpui_kit::component::Disableable;
use gpui_kit::component::chart::PieChart;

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
    /// The ring and what its colours count.
    pub(super) fn severity(&self, b: &Summary, cx: &App) -> Div {
        let w = words(cx);
        let p = palette(cx);
        let total = self.estate.findings.len();
        let mut slices = Vec::new();
        let mut legend = v_flex().flex_none().w(rems(8.5));
        for (level, n) in LEVELS.into_iter().zip(b.severity) {
            let name = &w.common.severity.get(level.as_str()).label;
            let color = severity_color(level.as_str(), cx);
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
                    .tooltip(share)
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(dot(color))
                            .child(div().flex_1().truncate().child(name.clone()))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(n.to_string()),
                            ),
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
            .inner_radius_ratio(0.68)
            .pad_angle(0.03)
            .appear(!cx.reduce_motion());
        // As large as the hole takes.
        let figure = match total {
            0..1_000 => 2.6,
            1_000..10_000 => 1.9,
            10_000..100_000 => 1.5,
            _ => 1.2,
        };
        let ring = div()
            .relative()
            .flex_none()
            .size(rems(10.5))
            .child(chart)
            .child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(rems(figure))
                            .line_height(rems(2.8))
                            .font_weight(FontWeight::BOLD)
                            .child(total.to_string()),
                    )
                    .child(quiet(w.desktop.nav.findings.clone(), p).text_xs()),
            );
        h_flex().flex_none().gap_4().child(ring).child(legend)
    }

    pub(super) fn composition(&self, base: Div, summary: &Summary, cx: &App) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let owner = self.owner.clone();
        let mut types = base.gap_1().child(heading(
            &w.gpui.common_types,
            link("browse-types", cx)
                .label(fill(
                    w.gpui.type_count.pick(summary.kinds),
                    &[("count", &summary.kinds)],
                ))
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
                                meter(n as f32 / peak as f32, p.resources, cx)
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
