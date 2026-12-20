use super::*;

impl Review {
    pub(super) fn search_bar(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let c = &w.common.columns;
        let g = &w.gpui;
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
            )))
            .when(self.grouped() || self.visible.len() != total, |v| {
                v.child(caption(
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
                ))
            });
        if self.filter.is_some()
            || self.category.is_some()
            || self.drill.subject.is_some()
            || self.subscription.is_some()
            || self.drill.tag != TagFilter::Any
            || !self.applied.is_empty()
        {
            top = top.child(
                Button::new("clear-review")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::X))
                    .tooltip(g.clear_filters.clone())
                    .accessibility_label(g.clear_filters.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.show_badge(None, None, win, cx))),
            );
        }
        if findings && !self.grouped() {
            top = top.child(
                choice("select-rows", self.drill.marking, cx)
                    .small()
                    .label(g.select_rows.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.drill.marking ^= true;
                        s.marked.clear();
                        cx.notify()
                    })),
            );
        }
        let mut filters = h_flex().gap_2().flex_wrap();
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
            filters = filters.child(picker(
                Button::new("category")
                    .small()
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
            ));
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
            filters = filters.child(picker(
                Button::new("group-by").small().label(title.clone()),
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
            ));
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
        v_flex()
            .gap_2()
            .px_4()
            .py_2()
            .child(top)
            .when(
                findings
                    || changes
                    || self.subscription.is_some()
                    || self.drill.subject.is_some()
                    || self.drill.tag != TagFilter::Any,
                |v| v.child(filters),
            )
            .child(self.breakdown(cx))
    }

    fn breakdown(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let g = &w.gpui;
        let h = &w.desktop.history;
        let c = &w.common.columns;
        let p = palette(cx);
        let level = &w.common.severity;
        let category = self.category.as_ref().unwrap_or(&c.resources);
        let (all, filters) = match self.route {
            Route::Findings => (
                &g.all_severities,
                vec![
                    ("filter-high", &level.high.label, p.danger),
                    ("filter-medium", &level.medium.label, p.warning),
                    ("filter-low", &level.low.label, p.info),
                    ("filter-info", &level.info.label, p.secondary),
                ],
            ),
            Route::Governance => (
                &g.key_any,
                vec![
                    ("filter-tagged", &w.desktop.estate.tagged, p.governance),
                    ("filter-untagged", &w.desktop.estate.untagged, p.warning),
                ],
            ),
            _ if category == &c.findings => (
                &g.all_changes,
                vec![
                    ("filter-new", &h.new_findings, p.warning),
                    ("filter-resolved", &h.resolved_findings, p.success),
                ],
            ),
            _ if category == &w.desktop.record.relationships => (
                &g.all_changes,
                vec![
                    ("filter-linked", &h.relationships_added, p.success),
                    ("filter-unlinked", &h.relationships_removed, p.danger),
                ],
            ),
            _ => {
                let mut options = vec![("filter-added", &h.added, p.success)];
                if category == &c.resources {
                    options.push(("filter-changed", &h.changed, p.accent));
                }
                options.push(("filter-removed", &h.removed, p.danger));
                (&g.all_changes, options)
            }
        };
        let total = self.badge_counts.values().sum();
        let button = |id: &'static str, name: &String, filter: Option<String>, n, color| {
            count_filter(id, self.filter == filter, name, n, total, color, cx).on_click(
                cx.listener(move |s, _, _, cx| {
                    s.filter = filter.clone();
                    s.drill.group = None;
                    s.apply(cx)
                }),
            )
        };
        h_flex()
            .gap_2()
            .child(button("filter-all", all, None, total, p.accent))
            .children(filters.into_iter().map(|(id, name, color)| {
                let n = self.badge_counts.get(name).copied().unwrap_or_default();
                button(id, name, Some(name.clone()), n, color)
            }))
    }
}
