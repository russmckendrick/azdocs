//! What was collected for the open snapshot: every query, whether it worked, and the
//! way to what it stored. Rows that belong to a resource are in its record too. Those
//! about a subscription or the whole tenant are only reached from here.
use super::*;

/// The height of a query in the list. A category heading is about two of them.
const QUERY: f32 = 28.;

/// Where the rows of a query are read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Leads {
    /// A table of the rows as they were stored.
    Rows,
    /// The findings of a check.
    Findings,
    /// Subscriptions, groups and resources are the inventory itself.
    Inventory,
}

pub(super) struct Query {
    pub name: String,
    /// In `Estate::runs`. Older snapshots have rows without a run.
    pub run: Option<usize>,
    pub leads: Leads,
}

pub(super) struct Category {
    pub key: String,
    pub queries: Vec<Query>,
    pub rows: u64,
    pub failed: usize,
}

/// Every query once: those that ran, and those that only left rows behind.
pub(super) fn categories(e: &Estate) -> Vec<Category> {
    let mut found = BTreeMap::<&str, Vec<Query>>::new();
    let mut shaped = BTreeMap::new();
    for (category, names) in &e.inventory {
        for name in names {
            shaped.insert(name.as_str(), category.as_str());
        }
    }
    for (ix, run) in e.runs.iter().enumerate() {
        let (category, leads) = match shaped.remove(run.query_name.as_str()) {
            Some(category) => (category, Leads::Rows),
            None if matches!(
                run.query_name.as_str(),
                "all_resources" | "subscriptions" | "resource_groups"
            ) =>
            {
                (run.category.as_str(), Leads::Inventory)
            }
            None => (run.category.as_str(), Leads::Findings),
        };
        found.entry(category).or_default().push(Query {
            name: run.query_name.clone(),
            run: Some(ix),
            leads,
        });
    }
    for (name, category) in shaped {
        found.entry(category).or_default().push(Query {
            name: name.to_owned(),
            run: None,
            leads: Leads::Rows,
        });
    }
    let mut found: Vec<_> = found
        .into_iter()
        .map(|(key, mut queries)| {
            let run = |q: &Query| q.run.map(|ix| &e.runs[ix]);
            let failed = |q: &Query| run(q).is_some_and(|r| r.error.is_some());
            queries.sort_by(|a, b| (!failed(a), &a.name).cmp(&(!failed(b), &b.name)));
            Category {
                key: key.to_owned(),
                rows: queries.iter().filter_map(|q| run(q)?.row_count).sum(),
                failed: queries.iter().filter(|q| failed(q)).count(),
                queries,
            }
        })
        .collect();
    // What went wrong is not left at the foot of a long list.
    found.sort_by_key(|c| c.failed == 0);
    found
}

impl Timeline {
    fn follow(&self, query: &Query) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let owner = self.owner.clone();
        let (name, leads) = (query.name.clone(), query.leads);
        move |_, win, cx| {
            let _ = owner.update(cx, |s, cx| match leads {
                Leads::Rows => s.show_rows(Some(&name), win, cx),
                Leads::Findings => s.open_check(Some(&name), win, cx),
                Leads::Inventory => s.show(Route::Estate, win, cx),
            });
        }
    }

    fn query(&self, ix: (usize, usize), query: &Query, cx: &Context<Self>) -> Button {
        let p = palette(cx);
        let w = words(cx);
        let run = query.run.map(|ix| &self.estate.runs[ix]);
        let error = run.and_then(|r| r.error.as_ref());
        let detail = run.map(|r| {
            let n = r.row_count.unwrap_or_default();
            let rows = fill(
                w.desktop.inventory.row_count.pick(n as usize),
                &[("count", &n)],
            );
            fill(
                &w.desktop.history.run_detail,
                &[("rows", &rows), ("ms", &r.duration_ms.unwrap_or_default())],
            )
        });
        // A check that found nothing has no list to open.
        let empty = query.leads == Leads::Findings
            && run.is_none_or(|r| r.row_count.unwrap_or_default() == 0);
        let name = display_key(&query.name, cx);
        row(
            SharedString::from(format!("query-{}", query.name)),
            false,
            cx,
        )
        .w_full()
        .h_auto()
        .min_h(px(28.))
        .py_1()
        .pl(px(20.))
        .pr_2()
        .disabled(empty)
        .accessibility_label(name.clone())
        .tab_index((ix.0 * 1000 + ix.1) as isize)
        .child(
            h_flex()
                .w_full()
                .items_start()
                .gap_2()
                .child(
                    div().pt(px(5.)).child(
                        dot(match (run, error) {
                            (_, Some(_)) => p.danger,
                            (Some(_), None) => p.success,
                            (None, None) => p.neutral,
                        })
                        .size(px(7.)),
                    ),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .items_start()
                        .child(div().w_full().truncate().text_color(p.text).child(name))
                        .when_some(error, |v, error| {
                            v.child(
                                div()
                                    .w_full()
                                    .whitespace_normal()
                                    .text_xs()
                                    .text_color(p.danger_text)
                                    .child(error.clone()),
                            )
                        }),
                )
                .when(error.is_none(), |v| {
                    v.children(
                        detail.map(|text| {
                            figures(text).flex_none().text_xs().text_color(p.secondary)
                        }),
                    )
                })
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(13.))
                        .mt(px(2.))
                        .text_color(if empty {
                            transparent_black()
                        } else {
                            p.secondary
                        }),
                ),
        )
        .on_click(self.follow(query))
    }

    /// Whether a category shows its queries. What failed is what somebody comes here
    /// to read, and a window with room for everything has no reason to hide any of it.
    fn unfolded(&self, category: &Category, roomy: bool) -> bool {
        let chosen = self.folds.get(&category.key).copied();
        chosen.unwrap_or(category.failed > 0 || roomy)
    }

    fn category(&self, at: usize, needle: &str, roomy: bool, cx: &Context<Self>) -> Option<Div> {
        let p = palette(cx);
        let w = words(cx);
        let t = &w.gpui.timeline_page;
        let category = &self.collected[at];
        let title = display_key(&category.key, cx);
        let hit = |text: &str| text.to_lowercase().contains(needle);
        let whole = needle.is_empty() || hit(&category.key) || hit(&title);
        let shown: Vec<_> = category
            .queries
            .iter()
            .enumerate()
            .filter(|(_, q)| whole || hit(&q.name) || hit(&display_key(&q.name, cx)))
            .collect();
        if shown.is_empty() {
            return None;
        }
        let open = !needle.is_empty() || self.unfolded(category, roomy);
        let n = category.queries.len();
        let summary = format!(
            "{} · {}",
            fill(t.queries.pick(n), &[("count", &n)]),
            fill(
                w.desktop.inventory.row_count.pick(category.rows as usize),
                &[("count", &category.rows)]
            ),
        );
        let key = category.key.clone();
        let head = row(("query-category", at), false, cx)
            .w_full()
            .h_auto()
            .px_2()
            .py_2()
            .toggled(open)
            .accessibility_label(format!("{title} · {summary}"))
            .child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_1p5()
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(px(13.))
                                .text_color(p.secondary),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_left()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title),
                            )
                            .when(category.failed > 0, |v| {
                                v.child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.danger_text)
                                        .child(fill(
                                            t.failed.pick(category.failed),
                                            &[("count", &category.failed)],
                                        )),
                                )
                            })
                            .child(
                                figures(summary)
                                    .flex_none()
                                    .text_xs()
                                    .text_color(p.secondary),
                            ),
                    )
                    // One mark for each query, so a gap in the evidence is seen
                    // without opening anything.
                    .child(
                        h_flex()
                            .w_full()
                            .pl(px(19.))
                            .flex_wrap()
                            .gap(px(3.))
                            .children(category.queries.iter().map(|q| {
                                let run = q.run.map(|ix| &self.estate.runs[ix]);
                                mark(match run {
                                    Some(r) if r.error.is_some() => p.danger,
                                    Some(_) => p.success,
                                    None => p.neutral,
                                })
                            })),
                    ),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                s.folds.insert(key.clone(), !open);
                cx.notify();
            }));
        Some(v_flex().child(head).when(open, |v| {
            v.child(
                v_flex()
                    .pb_1()
                    .children(shown.into_iter().map(|(i, q)| self.query((at, i), q, cx))),
            )
        }))
    }

    pub(super) fn collected(&self, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let needle = self.catalog.read(cx).value().trim().to_lowercase();
        let seen = win.viewport_size();
        // As many columns as have room for a name and its counts.
        let columns = ((seen.width.as_f32() - 212.) / 440.) as usize;
        let columns = columns.clamp(1, 6);
        // Every query, with a little over because the columns never come out even.
        let every: usize = self.collected.iter().map(|c| 2 + c.queries.len()).sum();
        let tall = (every.div_ceil(columns) + 3) as f32 * QUERY;
        let roomy = tall < seen.height.as_f32() - 180.;
        let blocks: Vec<_> = (0..self.collected.len())
            .filter_map(|at| Some((at, self.category(at, &needle, roomy, cx)?)))
            .collect();
        let owner = self.owner.clone();
        let summaries = row("summaries", false, cx)
            .w_full()
            .px_2()
            .accessibility_label(w.desktop.inventory.summaries.clone())
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        Icon::new(IconName::File)
                            .size(px(13.))
                            .text_color(p.secondary),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_left()
                            .font_weight(FontWeight::MEDIUM)
                            .child(w.desktop.inventory.summaries.clone()),
                    )
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(px(13.))
                            .text_color(p.secondary),
                    ),
            )
            .on_click(move |_, win, cx| {
                let _ = owner.update(cx, |s, cx| s.show_rows(None, win, cx));
            });
        let size = |at: usize| {
            let c = &self.collected[at];
            2 + if self.unfolded(c, roomy) || !needle.is_empty() {
                c.queries.len()
            } else {
                0
            }
        };
        let sizes: Vec<_> = blocks.iter().map(|(at, _)| size(*at)).collect();
        let mut sides: Vec<Vec<AnyElement>> = (0..columns).map(|_| vec![]).collect();
        for ((_, block), side) in blocks.into_iter().zip(share(&sizes, columns)) {
            sides[side].push(block.into_any_element());
        }
        let nothing = sides.iter().all(Vec::is_empty);
        let list = v_flex()
            .w_full()
            .p_5()
            .gap_3()
            .child(group(cx).p_1().child(summaries))
            .when(nothing && !needle.is_empty(), |v| {
                v.child(group(cx).py_2p5().child(w.gpui.filter_empty.clone()))
            })
            .when(nothing && needle.is_empty(), |v| {
                v.child(
                    group(cx)
                        .py_2p5()
                        .child(w.desktop.inventory.empty_detail.clone()),
                )
            })
            .child(h_flex().items_start().gap_3().children(
                sides.into_iter().filter(|v| !v.is_empty()).map(|side| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(group(cx).p_1().child(rows(side, (27., 8.), cx)))
                }),
            ));
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas)
            .child(
                h_flex()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .gap_3()
                    .border_b(HAIR)
                    .border_color(p.line)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .px_1()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.tally(cx)),
                    )
                    .child(div().w(px(240.)).flex_none().child(search(
                        "query-filter",
                        &self.catalog,
                        &w.gpui.query_browser,
                        cx,
                    ))),
            )
            .child(
                div().flex_1().min_h_0().child(
                    div()
                        .id("collected-list")
                        .size_full()
                        .overflow_y_scrollbar()
                        .child(list),
                ),
            )
    }
}

/// The column for each block, in the order they come: the shortest columns that hold
/// them all.
pub(super) fn share(sizes: &[usize], columns: usize) -> Vec<usize> {
    let all: usize = sizes.iter().sum();
    let least = sizes.iter().copied().max().unwrap_or(0);
    (least.max(all.div_ceil(columns))..=all)
        .find_map(|tall| {
            let (mut side, mut used) = (0, 0);
            let sides: Vec<_> = sizes
                .iter()
                .map(|size| {
                    if used + size > tall {
                        side += 1;
                        used = 0;
                    }
                    used += size;
                    side
                })
                .collect();
            (side < columns).then_some(sides)
        })
        .unwrap_or_default()
}

/// One query, in a strip of them.
pub(in crate::shell) fn mark(color: Hsla) -> Div {
    div()
        .flex_none()
        .w(px(7.))
        .h(px(12.))
        .rounded(px(2.))
        .bg(color)
}
