//! The charts beside a review. Each one leaves its own filter out of its counts,
//! so what is not chosen stays in view and every number is what a click gives.
use super::*;
use gpui_kit::component::{Disableable, button::ButtonCustomVariant};
use std::collections::HashMap;

/// How many lines a chart shows before it offers the rest.
const TOP: usize = 7;

/// What the entries can be counted by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Dim {
    Badge,
    Check,
    Category,
    Kind,
    Field,
    Group,
    Branch,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Key {
    Name(String),
    /// A resource group or a subscription of the estate.
    At(usize),
    Elsewhere,
}

/// Where an entry belongs, found once when the entries are read.
#[derive(Default)]
pub(super) struct Facts {
    check: String,
    kind: Option<String>,
    pub(super) group: Option<usize>,
    pub(super) branch: Option<usize>,
}

pub(super) struct Slice {
    pub(super) key: Key,
    /// One for each step of [`Review::scale`].
    pub(super) counts: Vec<usize>,
}
impl Slice {
    pub(super) fn total(&self) -> usize {
        self.counts.iter().sum()
    }
}

pub(super) struct Charts {
    pub(super) shown: bool,
    /// Whether every check and every place is listed.
    all: [bool; 2],
    pub(super) ranking: Dim,
    pub(super) place: Dim,
    pub(super) ranked: Vec<Slice>,
    pub(super) places: Vec<Slice>,
    /// The distinct resources, checks and resource groups in the list.
    affected: usize,
    checks: usize,
    groups: usize,
}
impl Charts {
    pub(super) fn new(route: Route) -> Self {
        Self {
            shown: true,
            all: [false; 2],
            ranking: if route == Route::Changes {
                Dim::Category
            } else {
                Dim::Check
            },
            place: Dim::Group,
            ranked: vec![],
            places: vec![],
            affected: 0,
            checks: 0,
            groups: 0,
        }
    }
}

pub(super) fn facts(e: &Estate, entries: &[Entry], route: Route) -> Vec<Facts> {
    let groups: HashMap<_, _> = e
        .groups
        .iter()
        .enumerate()
        .map(|(ix, g)| (g.id.as_str(), ix))
        .collect();
    let branches: HashMap<_, _> = e
        .subscriptions
        .iter()
        .enumerate()
        .map(|(ix, s)| (s.id.as_str(), ix))
        .collect();
    entries
        .iter()
        .enumerate()
        .map(|(ix, entry)| {
            let id = entry.id.as_deref().unwrap_or_default();
            let row = e.row_index(id).map(|i| &e.rows[i]);
            // Something inside a resource has no row, but its id names the group.
            let group = row.map(|r| r.group).or_else(|| {
                let end = id.match_indices('/').nth(4).map_or(id.len(), |m| m.0);
                groups.get(&id[..end]).copied()
            });
            let branch = group
                .map(|g| e.groups[g].subscription.as_str())
                .or_else(|| id.strip_prefix("/subscriptions/")?.split('/').next())
                .and_then(|id| branches.get(id).copied());
            Facts {
                check: if route == Route::Findings {
                    e.findings[ix].query_name.clone()
                } else {
                    String::new()
                },
                kind: row.map(|r| r.kind.clone()),
                group,
                branch,
            }
        })
        .collect()
}

/// Large numbers of one colour stay apart from small ones without hiding them.
fn heat(n: usize, peak: usize) -> f32 {
    if n == 0 {
        0.
    } else {
        0.14 + 0.42 * (n as f32 / peak.max(1) as f32).sqrt()
    }
}

impl Review {
    /// The charts give way to what is selected.
    pub(super) fn charts_open(&self) -> bool {
        self.charts.shown && self.selected.is_none() && !self.entries.is_empty()
    }

    fn values(&self, ix: usize, dim: Dim) -> Vec<Key> {
        let entry = &self.entries[ix];
        let Some(facts) = self.facts.get(ix) else {
            return vec![];
        };
        let place = |at: Option<usize>| vec![at.map_or(Key::Elsewhere, Key::At)];
        match dim {
            Dim::Badge => vec![Key::Name(entry.badge.clone())],
            Dim::Check => vec![Key::Name(facts.check.clone())],
            Dim::Category => vec![Key::Name(entry.category.clone())],
            Dim::Kind => vec![facts.kind.clone().map_or(Key::Elsewhere, Key::Name)],
            Dim::Field => entry
                .edits
                .iter()
                .map(|(name, _, _)| Key::Name(name.clone()))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            Dim::Group => place(facts.group),
            Dim::Branch => place(facts.branch),
        }
    }

    /// Whether an entry is left by every filter but those named.
    pub(super) fn passes(&self, ix: usize, needle: &str, skip: &[Dim], cx: &App) -> bool {
        let r = &self.entries[ix];
        let kept = |dim| !skip.contains(&dim);
        let category = self.category.as_ref().or_else(|| {
            (self.route == Route::Changes).then_some(&words(cx).common.columns.resources)
        });
        (!kept(Dim::Branch) || self.in_subscription(r))
            && self
                .drill
                .subject
                .as_ref()
                .is_none_or(|id| r.id.as_ref() == Some(id))
            && self.matches_tag(ix)
            && (!kept(Dim::Category) || category.is_none_or(|v| v == &r.category))
            && (!kept(Dim::Badge) || self.filter.as_ref().is_none_or(|v| v == &r.badge))
            && self
                .drill
                .facets
                .iter()
                .all(|(dim, key)| !kept(*dim) || self.values(ix, *dim).contains(key))
            && r.search.contains(needle)
    }

    /// Every badge an entry of this review can have, with its colour.
    pub(super) fn scale(&self, cx: &App) -> Vec<(&'static str, String, Hsla)> {
        let w = words(cx);
        let h = &w.desktop.history;
        let p = palette(cx);
        let level = &w.common.severity;
        match self.route {
            Route::Findings => vec![
                ("filter-high", &level.high.label, p.danger),
                ("filter-medium", &level.medium.label, p.warning),
                ("filter-low", &level.low.label, p.info),
                ("filter-info", &level.info.label, p.secondary),
            ],
            Route::Governance => vec![
                ("filter-tagged", &w.desktop.estate.tagged, p.success),
                ("filter-untagged", &w.desktop.estate.untagged, p.warning),
            ],
            _ => vec![
                ("filter-added", &h.added, p.success),
                ("filter-changed", &h.changed, p.info),
                ("filter-removed", &h.removed, p.danger),
                ("filter-new", &h.new_findings, p.warning),
                ("filter-resolved", &h.resolved_findings, p.success),
                ("filter-linked", &h.relationships_added, p.success),
                ("filter-unlinked", &h.relationships_removed, p.danger),
            ],
        }
        .into_iter()
        .map(|(id, name, color)| (id, name.clone(), color))
        .collect()
    }

    /// The steps of the scale that the chosen category can have.
    pub(super) fn steps(&self, cx: &App) -> std::ops::Range<usize> {
        let w = words(cx);
        let c = &w.common.columns;
        match (self.route, self.category.as_ref()) {
            (Route::Findings, _) => 0..4,
            (Route::Governance, _) => 0..2,
            (_, Some(v)) if v == &c.findings => 3..5,
            (_, Some(v)) if v == &w.desktop.record.relationships => 5..7,
            _ => 0..3,
        }
    }

    fn slices(&self, dim: Dim, needle: &str, scale: &[String], cx: &App) -> Vec<Slice> {
        // Each category of change has badges of its own, and the table of places
        // has a column for each badge.
        let skip: &[Dim] = match dim {
            Dim::Category if self.route == Route::Changes => &[Dim::Category, Dim::Badge],
            Dim::Group => &[Dim::Group, Dim::Badge],
            Dim::Branch => &[Dim::Branch, Dim::Badge],
            _ => &[dim],
        };
        let mut found = BTreeMap::<Key, Vec<usize>>::new();
        for ix in 0..self.entries.len() {
            if !self.passes(ix, needle, skip, cx) {
                continue;
            }
            let Some(step) = scale.iter().position(|b| *b == self.entries[ix].badge) else {
                continue;
            };
            for key in self.values(ix, dim) {
                found.entry(key).or_insert_with(|| vec![0; scale.len()])[step] += 1;
            }
        }
        found
            .into_iter()
            .map(|(key, counts)| Slice { key, counts })
            .collect()
    }

    pub(super) fn count_charts(&mut self, needle: &str, cx: &App) {
        if self.route == Route::Governance || self.facts.len() != self.entries.len() {
            return;
        }
        let scale: Vec<_> = self.scale(cx).into_iter().map(|s| s.1).collect();
        let mut ranked = self.slices(self.charts.ranking, needle, &scale, cx);
        // The map of keys has already put equal ones in order.
        ranked.sort_by_key(|s| std::cmp::Reverse(s.total()));
        let mut places = self.slices(self.charts.place, needle, &scale, cx);
        // The worst first, not the busiest.
        if self.route == Route::Findings {
            places.sort_by(|a, b| b.counts.cmp(&a.counts));
        } else {
            places.sort_by_key(|s| std::cmp::Reverse(s.total()));
        }
        self.charts.ranked = ranked;
        self.charts.places = places;
        let shown = || self.visible.iter().map(|&ix| (ix, &self.facts[ix]));
        let affected = shown()
            .filter_map(|(ix, _)| self.estate.row_index(self.entries[ix].id.as_deref()?))
            .collect::<BTreeSet<_>>()
            .len();
        let checks = shown()
            .map(|(_, f)| &f.check)
            .collect::<BTreeSet<_>>()
            .len();
        let groups = shown()
            .filter_map(|(_, f)| f.group)
            .collect::<BTreeSet<_>>()
            .len();
        self.charts.affected = affected;
        self.charts.checks = checks;
        self.charts.groups = groups;
    }

    pub(super) fn facet_name(&self, dim: Dim, key: &Key, cx: &App) -> String {
        let w = words(cx);
        match (dim, key) {
            (Dim::Check, Key::Name(name)) => display_key(name, cx),
            (Dim::Category, Key::Name(name)) => humanize(name),
            (_, Key::Name(name)) => name.clone(),
            (Dim::Branch, Key::At(ix)) => self.estate.subscriptions[*ix].name.clone(),
            (_, Key::At(ix)) => self.estate.groups[*ix].name.clone(),
            (Dim::Kind, Key::Elsewhere) => w.gpui.chart_no_type.clone(),
            (Dim::Branch, Key::Elsewhere) => w.desktop.findings.estate_level.clone(),
            (_, Key::Elsewhere) => w.gpui.chart_no_group.clone(),
        }
    }

    fn is_on(&self, dim: Dim, key: &Key, cx: &App) -> bool {
        match (dim, key) {
            (Dim::Category, Key::Name(name)) => {
                self.category.as_ref() == Some(name)
                    || (self.route == Route::Changes
                        && self.category.is_none()
                        && name == &words(cx).common.columns.resources)
            }
            (Dim::Branch, Key::At(ix)) => self.subscription == Some(*ix),
            _ => self.drill.facets.iter().any(|(d, k)| *d == dim && k == key),
        }
    }

    pub(super) fn set_facet(&mut self, dim: Dim, key: Key, on: bool, cx: &mut Context<Self>) {
        self.drill.facets.retain(|(d, _)| *d != dim);
        self.drill.group = None;
        match (dim, key) {
            (Dim::Category, Key::Name(name)) => {
                if self.route == Route::Changes {
                    self.filter = None;
                }
                self.category = on.then_some(name);
            }
            (Dim::Branch, Key::At(ix)) => self.subscription = on.then_some(ix),
            (_, key) => {
                if dim == Dim::Branch {
                    self.subscription = None;
                }
                if on {
                    self.drill.facets.push((dim, key));
                }
            }
        }
        self.apply(cx);
    }

    pub(super) fn panel_card(title: &str, action: Option<Div>, cx: &App) -> Div {
        card(cx).min_w_0().flex_none().p_3().gap_2().child(
            // The choice goes under the heading when they do not fit side by side.
            h_flex()
                .flex_wrap()
                .justify_between()
                .gap_x_2()
                .gap_y_1p5()
                .min_h(px(24.))
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_owned()),
                )
                .children(action),
        )
    }

    /// Opens the lines past [`TOP`], or closes them.
    fn rest(&self, which: usize, n: usize, cx: &Context<Self>) -> Option<Button> {
        let g = &words(cx).gpui;
        let all = self.charts.all[which];
        (n > TOP).then(|| {
            Button::new(("chart-rest", which))
                .ghost()
                .small()
                .text_color(palette(cx).accent)
                .label(if all {
                    g.chart_fewer.clone()
                } else {
                    label(&g.chart_more, &[("count", &n)])
                })
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.charts.all[which] = !all;
                    cx.notify()
                }))
        })
    }

    pub(super) fn dashboard(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .p_3()
            .gap_3()
            .child(self.ring_card(cx))
            .child(self.ranking_card(cx))
            .child(self.places_card(cx))
    }

    pub(super) fn ring_card(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let g = &w.gpui;
        let tags = self.route == Route::Governance;
        let tagged = self.estate.rows.iter().filter(|r| r.tagged()).count();
        let steps: Vec<_> = self
            .scale(cx)
            .drain(self.steps(cx))
            .enumerate()
            .map(|(i, (_, name, color))| {
                let n = match (tags, i) {
                    // The share of the estate, whatever the list is narrowed to.
                    (true, 0) => tagged,
                    (true, _) => self.estate.rows.len() - tagged,
                    _ => self.badge_counts.get(&name).copied().unwrap_or_default(),
                };
                (name, color, n)
            })
            .collect();
        let total: usize = steps.iter().map(|s| s.2).sum();
        let chosen = steps
            .iter()
            .find(|s| !tags && self.filter.as_ref() == Some(&s.0));
        let slices = steps
            .iter()
            .filter(|s| s.2 > 0)
            .map(|s| {
                let off = chosen.is_some_and(|c| c.0 != s.0);
                let color = if off { s.1.opacity(0.22) } else { s.1 };
                (s.2, color, SharedString::from(s.0.clone()))
            })
            .collect();
        let count = |text: &azdocs::labels::Plural, n: usize| label(text.pick(n), &[("count", &n)]);
        let (title, figure, note, facts) = match self.route {
            Route::Governance => {
                let percent = azdocs::report::governance::percent(tagged, total);
                (
                    &w.common.columns.tag_coverage,
                    format!("{percent}%"),
                    w.desktop.estate.tagged.clone(),
                    vec![label(
                        &g.with_tags,
                        &[("count", &tagged), ("total", &total)],
                    )],
                )
            }
            route => {
                let findings = route == Route::Findings;
                let all = if findings {
                    &w.desktop.nav.findings
                } else {
                    &g.chart_changes
                };
                let (n, name) = chosen.map_or((total, all), |s| (s.2, &s.0));
                let groups = count(
                    &w.desktop.overview.dashboard.groups_context,
                    self.charts.groups,
                );
                (
                    if findings {
                        &w.desktop.overview.dashboard.severity
                    } else {
                        &g.chart_changes
                    },
                    n.to_string(),
                    name.clone(),
                    if findings {
                        vec![
                            count(&g.affected, self.charts.affected),
                            count(&g.failing_checks, self.charts.checks),
                            groups,
                        ]
                    } else {
                        vec![groups]
                    },
                )
            }
        };
        Self::panel_card(title, None, cx).child(
            h_flex()
                .gap_5()
                .child(ring("review-ring", slices, figure, &note, 8., cx))
                .child(
                    v_flex().flex_1().min_w_0().gap_2().children(
                        facts
                            .into_iter()
                            .map(|v| div().font_weight(FontWeight::MEDIUM).child(v)),
                    ),
                ),
        )
    }

    fn switch(
        &self,
        dims: &[(Dim, &String)],
        current: Dim,
        place: bool,
        cx: &Context<Self>,
    ) -> Div {
        segments(cx)
            .flex_none()
            .children(dims.iter().map(|&(dim, name)| {
                segment(("chart-by", dim as usize), dim == current, cx)
                    .h(px(22.))
                    .px_2()
                    .label(name.clone())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if place {
                            s.charts.place = dim
                        } else {
                            s.charts.ranking = dim
                        }
                        let needle = s.applied.trim().to_lowercase();
                        s.count_charts(&needle, cx);
                        cx.notify()
                    }))
            }))
    }

    /// One line of a chart: a name, a bar and the number at the end of it. Lines of
    /// every chart have the same columns.
    pub(super) fn line(
        id: impl Into<ElementId>,
        name: String,
        on: bool,
        bar: impl IntoElement,
        value: String,
        cx: &App,
    ) -> Button {
        let p = palette(cx);
        Button::new(id)
            .ghost()
            .small()
            .flex_1()
            .min_w_0()
            .h(px(26.))
            .px_2()
            .toggled(on)
            .when(on, |v| v.bg(p.selected))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div()
                            .w(relative(0.46))
                            .flex_none()
                            .truncate()
                            .text_left()
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_2()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(if on { p.panel } else { p.track })
                            .child(bar),
                    )
                    .child(
                        figures(value)
                            .w(rems(2.6))
                            .flex_none()
                            .text_right()
                            .font_weight(FontWeight::SEMIBOLD),
                    ),
            )
    }

    /// The lines of a chart, with their text under the heading and their numbers at
    /// the edge of the card: only the fill under the pointer reaches past them.
    pub(super) fn lines_of(lines: impl IntoIterator<Item = Div>) -> Div {
        v_flex().mx(px(-8.)).gap_0p5().children(lines)
    }

    fn ranking_card(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let g = &w.gpui;
        let c = &w.common.columns;
        let dim = self.charts.ranking;
        let changes = self.route == Route::Changes;
        let dims = if changes {
            vec![
                (Dim::Category, &g.chart_areas),
                (Dim::Field, &g.chart_fields),
                (Dim::Kind, &g.chart_types),
            ]
        } else {
            vec![
                (Dim::Check, &g.chart_checks),
                (Dim::Category, &c.category),
                (Dim::Kind, &g.chart_types),
            ]
        };
        let scale = self.scale(cx);
        let peak = self.charts.ranked.first().map_or(1, Slice::total);
        let any = self
            .charts
            .ranked
            .iter()
            .any(|s| self.is_on(dim, &s.key, cx));
        let lines = self.charts.ranked.iter().enumerate().filter(|(i, slice)| {
            // What is chosen stays in view.
            *i < TOP || self.charts.all[0] || self.is_on(dim, &slice.key, cx)
        });
        let rows = lines.map(|(i, slice)| {
            let name = self.facet_name(dim, &slice.key, cx);
            let total = slice.total();
            let on = self.is_on(dim, &slice.key, cx);
            let key = slice.key.clone();
            let parts: Vec<_> = slice
                .counts
                .iter()
                .zip(&scale)
                .filter(|(n, _)| **n > 0)
                .collect();
            let detail = parts
                .iter()
                .map(|(n, step)| format!("{n} {}", step.1))
                .collect::<Vec<_>>()
                .join(" · ");
            let share = (total as f32 / peak.max(1) as f32).max(0.012);
            let stack = h_flex()
                .h_full()
                .gap(px(2.))
                .rounded_full()
                .overflow_hidden()
                .children(parts.iter().map(|(n, step)| {
                    div()
                        .h_full()
                        .w(relative(**n as f32 / total as f32))
                        .bg(step.2)
                }))
                .with_animation(
                    SharedString::from(format!("rank-{dim:?}-{i}")),
                    motion(180),
                    move |v, t| v.w(relative(t * share)),
                );
            h_flex().child(
                Self::line(("rank", i), name.clone(), on, stack, total.to_string(), cx)
                    .when(any && !on, |v| v.opacity(0.55))
                    .accessibility_label(format!("{name} · {detail}"))
                    .tooltip(format!("{name} · {detail}"))
                    .on_click(
                        cx.listener(move |s, _, _, cx| s.set_facet(dim, key.clone(), !on, cx)),
                    ),
            )
        });
        let content = if self.charts.ranked.is_empty() {
            v_flex().child(caption(&g.filter_empty, cx))
        } else {
            Self::lines_of(rows)
        };
        Self::panel_card(
            if changes {
                &g.chart_where_changed
            } else {
                &g.chart_what
            },
            Some(self.switch(&dims, dim, false, cx)),
            cx,
        )
        .child(content)
        .children(self.rest(0, self.charts.ranked.len(), cx))
    }

    fn places_card(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let g = &w.gpui;
        let c = &w.common.columns;
        let p = palette(cx);
        let dim = self.charts.place;
        let dims = [
            (Dim::Group, &g.chart_groups),
            (Dim::Branch, &c.subscriptions),
        ];
        let steps = self.steps(cx);
        let scale: Vec<_> = self.scale(cx).drain(steps.clone()).collect();
        let cell = px(if scale.len() > 3 { 45. } else { 58. });
        let peak = self
            .charts
            .places
            .iter()
            .flat_map(|s| &s.counts[steps.clone()])
            .copied()
            .max()
            .unwrap_or(1);
        let any = self
            .charts
            .places
            .iter()
            .any(|s| self.is_on(dim, &s.key, cx));
        let head = h_flex()
            .flex_none()
            .gap_1()
            .child(div().flex_1())
            .children(scale.iter().map(|s| {
                caption(&s.1, cx)
                    .w(cell)
                    .flex_none()
                    .truncate()
                    .text_center()
            }));
        let lines = self.charts.places.iter().enumerate().filter(|(i, slice)| {
            // What is chosen stays in view.
            *i < TOP || self.charts.all[1] || self.is_on(dim, &slice.key, cx)
        });
        let rows = lines.map(|(i, slice)| {
            let name = self.facet_name(dim, &slice.key, cx);
            let on = self.is_on(dim, &slice.key, cx);
            let key = slice.key.clone();
            // What the name gives, which keeps the chosen badge.
            let given: usize = slice.counts[steps.clone()]
                .iter()
                .zip(&scale)
                .filter(|(_, s)| self.filter.as_ref().is_none_or(|f| *f == s.1))
                .map(|(n, _)| n)
                .sum();
            let art_for = match (dim, &slice.key) {
                (_, Key::Elsewhere) | (_, Key::Name(_)) => None,
                (Dim::Branch, _) => Some(subscription_art()),
                _ => Some(group_art()),
            };
            h_flex()
                .gap_1()
                .when(any && !on, |v| v.opacity(0.55))
                .child(
                    Button::new(("place", i))
                        .ghost()
                        .small()
                        .flex_1()
                        .min_w_0()
                        .h(px(26.))
                        .px_1p5()
                        .toggled(on)
                        .when(on, |v| v.bg(p.selected))
                        .accessibility_label(format!("{name} · {given}"))
                        .tooltip(format!("{name} · {given}"))
                        .child(
                            h_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    div()
                                        .size(px(20.))
                                        .flex_none()
                                        .children(art_for.as_ref().map(art)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_left()
                                        .child(name.clone()),
                                ),
                        )
                        .on_click(
                            cx.listener(move |s, _, _, cx| s.set_facet(dim, key.clone(), !on, cx)),
                        ),
                )
                .children(
                    slice.counts[steps.clone()]
                        .iter()
                        .zip(&scale)
                        .enumerate()
                        .map(|(j, (&n, step))| {
                            let key = slice.key.clone();
                            let badge = step.1.clone();
                            let picked = on && self.filter.as_ref() == Some(&badge);
                            let ground = if n == 0 {
                                p.track.opacity(0.6)
                            } else {
                                p.panel.blend(step.2.opacity(heat(n, peak)))
                            };
                            let over = if n == 0 {
                                ground
                            } else {
                                p.panel.blend(step.2.opacity(heat(n, peak) + 0.1))
                            };
                            Button::new(("cell", i * 8 + j))
                                .custom(
                                    ButtonCustomVariant::new(cx)
                                        .color(ground)
                                        .foreground(p.text)
                                        .hover(over)
                                        .active(over)
                                        .shadow(false),
                                )
                                .bg(ground)
                                .w(cell)
                                .h(px(24.))
                                .flex_none()
                                .px_0()
                                .rounded(px(6.))
                                .toggled(picked)
                                .when(picked, |v| v.border_1().border_color(p.accent))
                                .disabled(n == 0)
                                .accessibility_label(format!("{name} · {badge} · {n}"))
                                .when(n > 0, |v| {
                                    v.child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(figures(n.to_string())),
                                    )
                                    .tooltip(format!("{name} · {badge} · {n}"))
                                })
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.filter = (!picked).then(|| badge.clone());
                                    s.set_facet(dim, key.clone(), !picked, cx)
                                }))
                        }),
                )
        });
        let content = if self.charts.places.is_empty() {
            v_flex().child(caption(&g.filter_empty, cx))
        } else {
            v_flex().ml(px(-6.)).gap_1().children(rows)
        };
        Self::panel_card(&g.chart_where, Some(self.switch(&dims, dim, true, cx)), cx)
            .child(v_flex().gap_1().child(head).child(content))
            .children(self.rest(1, self.charts.places.len(), cx))
    }
}
