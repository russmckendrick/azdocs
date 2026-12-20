use super::*;

impl Review {
    pub(super) fn panel(&self, ix: usize, cx: &Context<Self>) -> Div {
        let r = &self.entries[ix];
        let w = words(cx);
        let g = &w.gpui;
        let f = &w.desktop.findings;
        let p = palette(cx);
        let mut view = v_flex();
        let header = h_flex()
            .justify_between()
            .gap_2()
            .child(chip(r.badge.clone(), self.color(&r.badge, cx)))
            .child(
                Button::new("close-evidence")
                    .ghost()
                    .small()
                    .tooltip(w.desktop.shell.dismiss.clone())
                    .icon(Icon::new(IconName::X))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.selected = None;
                        cx.notify()
                    })),
            );
        let mut title = section(cx).child(header);
        let row = r.id.as_deref().and_then(|id| self.estate.row_index(id));
        if self.route != Route::Governance {
            title = title.child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(r.title.clone()),
            );
        }
        if let Some(i) = row {
            let owner = self.owner.clone();
            let jump = move |j, win: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |s, cx| s.jump(j, win, cx));
            };
            let res = &self.estate.rows[i].resource;
            let first = match self.route {
                Route::Findings => Some(g.evidence.as_str()),
                Route::Changes => Some(g.diff.as_str()),
                _ => None,
            };
            title = title.child(
                Button::new("affected")
                    .ghost()
                    .h_auto()
                    .py_2()
                    .px_0()
                    .w_full()
                    .accessibility_label(res.name.clone())
                    .child(
                        h_flex()
                            .gap_2()
                            .w_full()
                            .child(div().flex_1().min_w_0().child(record::identity(
                                &self.estate,
                                i,
                                &self.icons[&res.azure_type],
                                cx,
                            )))
                            .child(
                                Icon::new(IconName::ArrowUpRight)
                                    .small()
                                    .text_color(p.accent),
                            ),
                    )
                    .on_click(cx.listener(move |s, _, win, cx| s.inspect(ix, win, cx))),
            );
            view = view.child(title.child(record::tabs(
                self.drill.pane,
                first,
                cx,
                cx.processor(|s, tab, _, cx| {
                    s.drill.pane = tab;
                    cx.notify()
                }),
            )));
            if self.drill.pane != Tab::Evidence {
                return view.child(section(cx).child(record::body(
                    &self.estate,
                    i,
                    self.drill.pane,
                    cx,
                    jump,
                )));
            }
        } else {
            view = view.child(title.when_some(r.id.as_ref(), |v, id| {
                if let Some(sub) = self.estate.subscription_scope(id) {
                    return v.child(
                        h_flex()
                            .gap_2()
                            .child(art(&subscription_art()))
                            .child(field(&w.common.columns.subscription, &sub.name, cx).flex_1()),
                    );
                }
                v.child(caption(
                    if self.route == Route::Findings {
                        &g.external_target
                    } else {
                        &g.no_resource
                    },
                    cx,
                ))
                .child(field(&w.common.columns.resource, id, cx))
            }));
        }
        if self.route == Route::Changes {
            return view.child(self.difference(r, cx));
        }
        if self.route != Route::Findings {
            return view;
        }
        let finding = &self.estate.findings[ix];
        let mut evidence = section(cx).child(caption(&f.stored_evidence, cx));
        if let Some(detail) = &finding.detail {
            evidence = if detail.as_object().is_some_and(|o| !o.is_empty()) {
                // Keep the complete, copyable evidence below. Promote useful values above
                // identifiers, empty fields and duplicates of the heading.
                let visible = r.details.iter().skip(2).filter(|(k, v)| {
                    !v.trim().is_empty()
                        && v != &r.title
                        && !r.id.as_ref().is_some_and(|id| v.eq_ignore_ascii_case(id))
                        && !matches!(k.as_str(), "id" | "subscriptionId")
                        && !(k == "name"
                            && detail
                                .get("id")
                                .and_then(Value::as_str)
                                .is_some_and(|id| short_name(id) == v))
                });
                evidence.children(visible.map(|(key, value)| {
                    let name = display_key(key, cx);
                    if value.len() > 40 || value.contains('/') {
                        field(&name, value, cx)
                    } else {
                        pair(&name, value, cx)
                    }
                }))
            } else {
                evidence.child(cell_to_string(Some(detail)))
            };
            evidence = evidence.child(
                choice("raw", self.raw, cx)
                    .small()
                    .self_start()
                    .icon(Icon::new(if self.raw {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }))
                    .label(f.raw.clone())
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.raw ^= true;
                        cx.notify()
                    })),
            );
            if self.raw {
                evidence = evidence.child(code_block(
                    "finding-raw-json",
                    &f.raw,
                    &serde_json::to_string_pretty(detail).unwrap_or_default(),
                    cx,
                ));
            }
        } else {
            evidence = evidence.child(f.no_detail.clone());
        }
        view.child(evidence).child(
            section(cx)
                .child(caption(&f.audit_context, cx))
                .child(field(&f.query, &finding.query_name, cx))
                .child(pair(&f.category, humanize(&r.category), cx))
                .child(pair(&f.snapshot, &self.estate.snapshot().date, cx))
                .when_some(row, |v, i| {
                    let owner = self.owner.clone();
                    v.child(
                        Button::new("finding-changes")
                            .small()
                            .ghost()
                            .self_start()
                            .label(g.recorded_changes.clone())
                            .on_click(move |_, win, cx| {
                                let _ = owner.update(cx, |s, cx| s.jump(Jump::Changes(i), win, cx));
                            }),
                    )
                }),
        )
    }

    fn difference(&self, r: &Entry, cx: &App) -> Div {
        let w = words(cx);
        let h = &w.desktop.history;
        let e = &self.estate;
        let base = self.base.as_deref().unwrap_or_default();
        let date = e
            .history
            .iter()
            .find(|o| o.id == base)
            .map_or(base, |o| o.date.as_str());
        let mut view = section(cx);
        if r.edits.is_empty() {
            let removed =
                [&h.removed, &h.resolved_findings, &h.relationships_removed].contains(&&r.badge);
            view = view
                .child(pair(
                    &h.captured,
                    if removed { date } else { &e.snapshot().date },
                    cx,
                ))
                .when(removed, |v| v.child(caption(&w.gpui.baseline_only, cx)))
                .child(r.subtitle.clone())
                .children(r.details.iter().map(|(k, v)| field(k, v, cx)));
        } else {
            view = view.child(caption(&w.gpui.changed_fields, cx)).child(
                h_flex()
                    .gap_2()
                    .children([date, &e.snapshot().date].map(|v| caption(v, cx).flex_1())),
            );
            for (name, from, to) in &r.edits {
                view = view
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.clone()),
                    )
                    .child(
                        h_flex()
                            .items_stretch()
                            .gap_2()
                            .children([from, to].map(|text| {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .p_2()
                                    .bg(palette(cx).node)
                                    .text_sm()
                                    .child(text.clone())
                            })),
                    );
            }
        }
        if e.path.is_some() {
            let owner = self.owner.clone();
            let id = base.to_owned();
            let target = if r.badge == h.added {
                None
            } else {
                r.id.clone()
            };
            view = view.child(
                Button::new("open-baseline")
                    .small()
                    .outline()
                    .self_start()
                    .label(w.gpui.old_snapshot.clone())
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.open_window_at(Some(id.clone()), target.clone(), win, cx)
                        });
                    }),
            );
        }
        view
    }
}
