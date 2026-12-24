use super::*;

impl Review {
    pub(super) fn search_bar(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let c = &w.common.columns;
        let g = &w.gpui;
        let charts = self.charts_open();
        let changes = self.route == Route::Changes;
        let findings = self.route == Route::Findings;
        let category = self
            .category
            .as_ref()
            .or_else(|| changes.then_some(&c.resources));
        let total = if changes {
            category
                .and_then(|c| self.totals.get(c))
                .copied()
                .unwrap_or_default()
        } else {
            self.entries.len()
        };
        let mut top = h_flex()
            .gap_2()
            .child(div().flex_1().min_w_0().child(search(
                "review-search",
                &self.input,
                self.route.item(cx).0,
                cx,
            )));

        let tally = (self.grouped() || self.visible.len() != total).then(|| {
            caption(
                &label(
                    if self.grouped() {
                        &g.group_totals
                    } else {
                        &g.result_total
                    },
                    &[
                        ("groups", &self.groups.len()),
                        ("count", &self.visible.len()),
                        ("total", &total),
                    ],
                ),
                cx,
            )
        });
        let mut pickers = Vec::new();
        let mut filters = self.breakdown(cx);
        if findings || changes {
            let mut categories = Vec::new();
            if changes {
                for cat in [
                    &c.resources,
                    &c.findings,
                    &d.record.relationships,
                    &c.subscriptions,
                    &c.resource_groups,
                ] {
                    let n = self.totals.get(cat).copied().unwrap_or_default();
                    categories.push((
                        format!("{cat}  {n}"),
                        Some(cat.clone()),
                        category == Some(cat),
                    ));
                }
            } else {
                categories.push((g.all_categories.clone(), None, category.is_none()));
                for cat in self.totals.keys() {
                    categories.push((humanize(cat), Some(cat.clone()), category == Some(cat)));
                }
            }
            pickers.push(
                picker(
                    plain("category")
                        .label(category.map_or_else(|| g.all_categories.clone(), |s| humanize(s))),
                    categories,
                    cx.processor(move |s, cat, _, cx| {
                        s.category = cat;
                        s.drill.group = None;
                        if changes {
                            s.filter = None
                        }
                        s.apply(cx)
                    }),
                )
                .into_any_element(),
            );
        }

        if findings {
            let items = [
                (&g.occurrence, Grouping::Individual),
                (&g.by_check, Grouping::Check),
                (&g.by_resource, Grouping::Resource),
            ];
            let title = items
                .iter()
                .find(|(_, group)| *group == self.grouping())
                .map_or(&g.occurrence, |v| v.0);
            pickers.push(
                picker(
                    plain("group-by").label(title.clone()),
                    items
                        .into_iter()
                        .map(|(name, by)| (name.clone(), by, self.grouping() == by))
                        .collect(),
                    cx.processor(|s, by, win, cx| {
                        s.drill.grouping = Some(by);
                        s.drill.position = 0;
                        s.focus.focus(win, cx);
                        s.drill.marking = false;
                        s.drill.group = None;
                        s.apply(cx)
                    }),
                )
                .into_any_element(),
            );
            if self.drill.group.is_some() {
                filters = filters.child(
                    Button::new("back-to-groups")
                        .small()
                        .ghost()
                        .icon(Icon::new(IconName::ChevronLeft))
                        .label(g.all_groups.clone())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.drill.group = None;
                            s.drill.marking = false;
                            s.apply(cx)
                        })),
                );
            }
        }
        // One row while there is room for a search field beside them.
        if self.roomy {
            top = top.children(pickers);
        } else {
            filters = filters.children(pickers);
        }
        if findings && !self.grouped() {
            top = top.child(
                choice("select-rows", self.drill.marking, cx)
                    .icon(Icon::new(IconName::ListChecks).small())
                    .tooltip(g.select_rows.clone())
                    .accessibility_label(g.select_rows.clone())
                    .when(self.roomy, |v| v.label(g.select_rows.clone()))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.drill.marking ^= true;
                        s.marked.clear();
                        cx.notify()
                    })),
            );
        }
        top = top.child(
            plain("review-charts")
                .toggled(charts)
                .when(charts, |v| v.bg(palette(cx).selected))
                .icon(Icon::new(IconName::ChartPie).small())
                .tooltip(g.show_charts.clone())
                .accessibility_label(g.show_charts.clone())
                .when(self.roomy, |v| v.label(g.show_charts.clone()))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.charts.shown = !charts;
                    if s.charts.shown {
                        s.selected = None;
                    }
                    cx.notify()
                })),
        );
        if let Some(i) = self.subscription {
            filters = filters.child(chip(
                self.estate.subscriptions[i].name.clone(),
                palette(cx).secondary,
            ))
        }
        if let Some(id) = &self.drill.subject {
            filters = filters.child(chip(short_name(id).to_owned(), palette(cx).secondary))
        }
        let status = match &self.drill.tag {
            TagFilter::Key(k, has) => Some(label(
                if *has {
                    &g.present_key
                } else {
                    &g.missing_tag_key
                },
                &[("name", k)],
            )),
            TagFilter::Gaps => Some(g.audit_gaps.clone()),
            TagFilter::Group(i) => Some(format!(
                "{} · {}",
                g.audit_gaps, self.estate.groups[*i].name
            )),
            _ => None,
        };
        if let Some(name) = status {
            filters = filters.child(chip(name, palette(cx).secondary))
        }
        for (i, (dim, key)) in self.drill.facets.iter().enumerate() {
            let name = self.facet_name(*dim, key, cx);
            let (dim, key) = (*dim, key.clone());
            filters = filters.child(
                plain(("facet", i))
                    .small()
                    .icon(Icon::new(IconName::X).small())
                    .accessibility_label(label(&g.remove_filter, &[("name", &name)]))
                    .label(name)
                    .on_click(
                        cx.listener(move |s, _, _, cx| s.set_facet(dim, key.clone(), false, cx)),
                    ),
            )
        }
        // The count and the button that clears it stay together.
        let mut left = h_flex().flex_none().gap_0p5().children(tally);
        if self.filter.is_some()
            || self.category.is_some()
            || self.drill.subject.is_some()
            || self.subscription.is_some()
            || self.drill.tag != TagFilter::Any
            || !self.drill.facets.is_empty()
            || !self.applied.is_empty()
        {
            left = left.child(
                Button::new("clear-review")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::X))
                    .tooltip(g.clear_filters.clone())
                    .accessibility_label(g.clear_filters.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.show_badge(None, None, win, cx))),
            );
        }
        v_flex()
            .gap_2()
            .px_4()
            .py_2p5()
            .child(top)
            .child(filters.child(left))
    }

    fn breakdown(&self, cx: &Context<Self>) -> Div {
        let g = &words(cx).gpui;
        let all = match self.route {
            Route::Findings => &g.all_severities,
            Route::Governance => &g.key_any,
            _ => &g.all_changes,
        };
        let mut scale = self.scale(cx);
        // Four of them need more room than the narrowest list has. The dot and the
        // count are left, and the tooltip has the name.
        let named = self.roomy || self.steps(cx).len() < 4;
        let filters = scale.drain(self.steps(cx));
        let total = self.badge_counts.values().sum();
        let button = |id: &'static str,
                      name: &String,
                      shown: Option<&String>,
                      filter: Option<String>,
                      n: usize,
                      color: Option<Hsla>| {
            let on = self.filter == filter;
            choice(id, on, cx)
                .small()
                .h(px(28.))
                .px_2p5()
                .accessibility_label(format!("{name} · {n}"))
                .tooltip(format!("{name} · {n}"))
                .child(
                    h_flex()
                        .gap_1p5()
                        .children(color.map(|c| dot(on_row(on, c, cx))))
                        .children(shown.cloned())
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(n.to_string())),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.filter = filter.clone();
                    s.drill.group = None;
                    s.apply(cx)
                }))
        };
        h_flex()
            .gap_1p5()
            .flex_wrap()
            .child(button(
                "filter-all",
                all,
                Some(&g.filter_all),
                None,
                total,
                None,
            ))
            .children(filters.map(|(id, name, color)| {
                let n = self.badge_counts.get(&name).copied().unwrap_or_default();
                let shown = named.then_some(&name);
                button(id, &name, shown, Some(name.clone()), n, Some(color))
            }))
    }
}
