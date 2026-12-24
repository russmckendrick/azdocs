//! Snapshots › Timeline: the tenant's history drawn in time. Every stop is a
//! snapshot, and choosing one opens it in this window, so the stop that is lit is
//! always what the rest of the app shows. Under it, in the other half of the page, is
//! what that snapshot changed. What was collected for it is a view of its own.
use super::*;
use azdocs::{
    diagram::icons::svg_bytes,
    labels::fill,
    model::{
        Severity,
        diff::{FindingRef, ResourceRef},
    },
    store::Store,
};
use chrono::Datelike;
use gpui_kit::component::{Disableable, button::ButtonCustomVariant, tooltip::Tooltip};
use std::collections::BTreeMap;

mod collected;
use collected::Category;
pub(super) use collected::mark;

/// The least room a stop takes, so that two dates never run into each other.
const STOP: f32 = 88.;
/// The column beside the drawing that names its lanes.
const GUTTER: f32 = 112.;
/// Under the lanes: the line, the dates and the years.
const RAIL: f32 = 52.;
/// The most of the drawing that one stop takes, however few there are.
const WIDEST: f32 = 0.24;
/// Over a point or a bar, for its number.
const FIGURE: f32 = 20.;

/// The most names a card keeps, for the largest window.
const NAMES: usize = 40;

/// Something that changed, with the picture or the severity that goes before it.
#[derive(Default)]
struct Named {
    icon: Option<Arc<Image>>,
    severity: Option<Severity>,
    name: String,
    /// How many there are of it, where a name stands for several.
    count: Option<usize>,
}

/// What a card shows: its figure, and as many of the names as there is room for.
struct Pile {
    count: usize,
    /// How many names there are in all. `names` stops at `NAMES`.
    lines: usize,
    names: Vec<Named>,
}

impl Pile {
    fn new(count: usize, lines: usize, names: impl Iterator<Item = Named>) -> Self {
        Self {
            count,
            lines,
            names: names.take(NAMES).collect(),
        }
    }

    /// Findings, worst first. The same one on several resources is one line.
    fn findings<'a>(all: impl Iterator<Item = (Severity, &'a String)>) -> Self {
        let mut found = BTreeMap::new();
        for finding in all {
            *found.entry(finding).or_insert(0usize) += 1;
        }
        Self::new(
            found.values().sum(),
            found.len(),
            found.iter().map(|((severity, title), n)| Named {
                severity: Some(*severity),
                name: (*title).clone(),
                count: (*n > 1).then_some(*n),
                ..Named::default()
            }),
        )
    }
}

/// What the first snapshot holds, which has nothing before it to be compared with:
/// its resources by type, subscriptions, resource groups and findings.
fn contents(e: &Estate) -> [Pile; 4] {
    let mut types = BTreeMap::<&str, (usize, &str)>::new();
    for r in &e.rows {
        types
            .entry(&r.kind)
            .or_insert((0, &r.resource.azure_type))
            .0 += 1;
    }
    let mut types: Vec<_> = types.into_iter().collect();
    types.sort_by_key(|(name, (n, _))| (std::cmp::Reverse(*n), *name));
    let ranked = |mut all: Vec<(usize, &str)>, icon: Arc<Image>| {
        all.sort_by_key(|(n, name)| (std::cmp::Reverse(*n), *name));
        Pile::new(
            all.len(),
            all.len(),
            all.into_iter().map(move |(n, name)| Named {
                icon: Some(icon.clone()),
                name: name.to_owned(),
                count: Some(n),
                ..Named::default()
            }),
        )
    };
    let subscriptions = e.subscriptions.iter().map(|s| (s.count, s.name.as_str()));
    let groups = e.groups.iter().map(|g| (g.members.len(), g.name.as_str()));
    [
        Pile::new(
            e.rows.len(),
            types.len(),
            types.iter().map(|(name, (n, kind))| Named {
                icon: Some(artwork(svg_bytes(kind))),
                name: (*name).to_owned(),
                count: Some(*n),
                ..Named::default()
            }),
        ),
        ranked(subscriptions.collect(), subscription_art()),
        ranked(groups.collect(), group_art()),
        Pile::findings(e.findings.iter().map(|f| (f.severity, &f.title))),
    ]
}

/// What the open snapshot changed. Counted the way Changes lists it, so that a
/// number here is the length of the list it opens.
struct Since {
    /// Resources added, changed and removed, then findings that are new and resolved.
    changes: [Pile; 5],
    links: usize,
}

impl Since {
    fn load(e: &Estate) -> anyhow::Result<Option<Self>> {
        let Some(base) = e.previous() else {
            return Ok(None);
        };
        let snap = e.snapshot();
        let diff = Store::open_read_only(&e.database)?
            .with_tenant(Some(&snap.tenant))
            .snapshot_changes(&base.id, &snap.id)?;
        let mut icons = BTreeMap::new();
        let mut resources = |all: Vec<ResourceRef>| {
            let n = all.len();
            let names = all.into_iter().map(|r| Named {
                icon: Some(
                    icons
                        .entry(r.azure_type)
                        .or_insert_with_key(|kind| artwork(svg_bytes(kind)))
                        .clone(),
                ),
                name: r.name,
                ..Named::default()
            });
            Pile::new(n, n, names)
        };
        let findings =
            |all: Vec<FindingRef>| Pile::findings(all.iter().map(|f| (f.severity, &f.title)));
        let changed = diff.resources.changed.into_iter().map(|c| c.resource);
        Ok(Some(Self {
            changes: [
                resources(diff.resources.added),
                resources(changed.collect()),
                resources(diff.resources.removed),
                findings(diff.findings.added),
                findings(diff.findings.resolved),
            ],
            links: diff.edges.added.len() + diff.edges.removed.len(),
        }))
    }

    fn total(&self) -> usize {
        self.links + self.changes.iter().map(|c| c.count).sum::<usize>()
    }
}

pub(super) struct Timeline {
    estate: Arc<Estate>,
    owner: WeakEntity<Shell>,
    /// Where each stop stands across the drawing, newest first like the history.
    stops: Vec<f32>,
    /// How much of the drawing each stop has to itself.
    span: f32,
    strip: ScrollHandle,
    since: Option<anyhow::Result<Option<Since>>>,
    pending: Option<Task<()>>,
    /// What the first snapshot holds, when that is the one that is open.
    contents: Option<[Pile; 4]>,
    /// The stop that was chosen, until its snapshot is open.
    opening: Option<usize>,
    collected: Vec<Category>,
    /// The categories somebody opened or closed. See `unfolded` for the others.
    folds: BTreeMap<String, bool>,
    /// Showing what was collected, and not the drawing.
    listing: bool,
    catalog: Entity<InputState>,
    _typed: Subscription,
}

/// What stays as it was when another snapshot is chosen.
pub(super) struct Kept {
    folds: BTreeMap<String, bool>,
    scroll: Point<Pixels>,
}

/// Places the stops from 0 to 1 by the time between them, without ever putting two
/// closer than `least`. Many snapshots in one day then stay apart, and a long gap
/// still reads as one.
fn spread(times: &[i64], least: f32) -> Vec<f32> {
    let (Some(first), Some(last)) = (times.iter().min(), times.iter().max()) else {
        return vec![];
    };
    if times.len() == 1 {
        return vec![0.5];
    }
    let span = (last - first).max(1) as f32;
    let least = least.min(1. / times.len() as f32);
    let spare = 1. - least * times.len() as f32;
    let mut order: Vec<_> = (0..times.len()).collect();
    order.sort_by_key(|&i| (times[i], std::cmp::Reverse(i)));
    let mut at = vec![0.; times.len()];
    for (step, &i) in order.iter().enumerate() {
        let elapsed = (times[i] - first) as f32 / span;
        at[i] = least * (step as f32 + 0.5) + spare * elapsed;
    }
    at
}

/// The widest that every stop can be without touching another or the edge.
fn span(stops: &[f32]) -> f32 {
    let mut order = stops.to_vec();
    order.sort_by(f32::total_cmp);
    let apart = order.windows(2).map(|pair| pair[1] - pair[0]);
    let edges = stops.iter().map(|x| 2. * x.min(1. - x));
    apart.chain(edges).fold(WIDEST, f32::min)
}

impl Timeline {
    pub(super) fn new(
        estate: Arc<Estate>,
        owner: WeakEntity<Shell>,
        kept: Option<Kept>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hint = words(cx).gpui.query_browser.clone();
        let catalog = cx.new(|cx| InputState::new(win, cx).placeholder(hint));
        let typed = cx.observe(&catalog, |_, _, cx| cx.notify());
        let times: Vec<_> = estate
            .history
            .iter()
            .map(|o| o.created.timestamp())
            .collect();
        // The narrowest drawing there is room for in the smallest window. A few stops
        // keep well apart, so that their bars have room to be bars.
        let n = times.len() as f32;
        let least = (STOP / (n * STOP).max(540.)).max(0.6 / n);
        let stops = match times.len() {
            // The other half of the drawing is for the one to come.
            1 => vec![0.25],
            _ => spread(&times, least),
        };
        let span = span(&stops);
        let strip = ScrollHandle::new();
        let collected = collected::categories(&estate);
        let contents = estate.previous().is_none().then(|| contents(&estate));
        let mut folds = BTreeMap::new();
        if let Some(kept) = kept {
            folds = kept.folds;
            strip.set_offset(kept.scroll);
        }
        Self {
            estate,
            owner,
            stops,
            span,
            strip,
            since: None,
            pending: None,
            contents,
            opening: None,
            collected,
            folds,
            listing: false,
            catalog,
            _typed: typed,
        }
    }

    pub(super) fn kept(&self) -> Kept {
        Kept {
            folds: self.folds.clone(),
            scroll: self.strip.offset(),
        }
    }

    pub(super) fn activate(&mut self, listing: bool, cx: &mut Context<Self>) {
        self.listing = listing;
        cx.notify();
        if self.since.is_some() || self.pending.is_some() {
            return;
        }
        let e = self.estate.clone();
        let job = cx.background_spawn(async move { crate::work::deep(move || Since::load(&e)) });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let since = job.await;
            let _ = this.update(cx, |s, cx| {
                s.pending = None;
                s.since = Some(since);
                cx.notify();
            });
        }));
    }

    /// The snapshot that was chosen did not open, so the old one stays lit.
    pub(super) fn stay(&mut self, cx: &mut Context<Self>) {
        self.opening = None;
        cx.notify();
    }

    fn choose(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        if self.opening.is_some() || ix == self.estate.position() {
            return;
        }
        let Some(stop) = self.estate.history.get(ix) else {
            return;
        };
        let source = Source {
            path: self.estate.path.clone(),
            snapshot: Some(stop.id.clone()),
        };
        self.opening = Some(ix);
        cx.notify();
        let owner = self.owner.clone();
        let this = cx.weak_entity();
        // The shell replaces this view, so it must not be in the middle of a change.
        win.defer(cx, move |win, cx| {
            let opens = owner.update(cx, |s, cx| {
                s.load(source, win, cx);
                s.loading.is_some()
            });
            if !opens.unwrap_or(false) {
                let _ = this.update(cx, |s, cx| s.stay(cx));
            }
        });
    }

    fn lit(&self) -> usize {
        self.opening.unwrap_or_else(|| self.estate.position())
    }
}

/// Which points of a day or a year two snapshots share decides what tells them
/// apart under the date.
fn second_line(history: &[crate::data::Observation], ix: usize) -> String {
    let at = history[ix].created;
    let twin = history
        .iter()
        .enumerate()
        .any(|(i, o)| i != ix && o.created.date_naive() == at.date_naive());
    if twin {
        at.format("%H:%M").to_string()
    } else {
        at.year().to_string()
    }
}

impl Timeline {
    /// The two lanes over one line of dates.
    fn band(&self, win: &Window, cx: &Context<Self>) -> Div {
        let e = &self.estate;
        let p = palette(cx);
        let w = words(cx);
        let c = &w.common.columns;
        let lit = self.lit();
        let z = zoom(win);
        let (rail, over) = (RAIL * z, FIGURE * z);
        let lanes = (half(win) - rail - AROUND).max(170.);
        let (upper, lower) = (lanes * 0.4, lanes * 0.6);
        let height = upper + lower + rail;

        let counts = || e.history.iter().map(|o| o.resources);
        let (least, most) = (counts().min().unwrap_or(0), counts().max().unwrap_or(0));
        let level = move |n: u64| {
            let share = if most == least {
                0.5
            } else {
                (n - least) as f32 / (most - least) as f32
            };
            over + 6. + (1. - share) * (upper - over - 20.)
        };
        let worst = e.history.iter().map(|o| o.findings).max().unwrap_or(0);
        let tallest = lower - over - 8.;

        let mut points: Vec<_> = self
            .stops
            .iter()
            .zip(&e.history)
            .map(|(x, o)| (*x, level(o.resources)))
            .collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let line = canvas(
            |_, _, _| (),
            move |b, _, win, _| {
                let at = |(x, y): (f32, f32)| b.origin + point(b.size.width * x, px(y));
                let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
                    return;
                };
                let mut stroke = PathBuilder::stroke(px(2.5));
                let mut under = PathBuilder::fill();
                under.move_to(at((first.0, upper)));
                for (i, &spot) in points.iter().enumerate() {
                    if i == 0 {
                        stroke.move_to(at(spot));
                    } else {
                        stroke.line_to(at(spot));
                    }
                    under.line_to(at(spot));
                }
                under.line_to(at((last.0, upper)));
                under.close();
                if let Ok(path) = under.build() {
                    win.paint_path(path, p.resources.opacity(0.1));
                }
                if points.len() > 1
                    && let Ok(path) = stroke.build()
                {
                    win.paint_path(path, p.resources);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(height));

        let place = |x: f32, span: f32| {
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(relative(x - span / 2.))
                .right(relative(1. - x - span / 2.))
                .mx(px(3.))
        };
        let column = |x: f32| place(x, self.span);
        let stops = e.history.iter().enumerate().map(|(i, o)| {
            let on = i == lit;
            let y = level(o.resources);
            let figure = |n: u64| {
                figures(n.to_string())
                    .w_full()
                    .text_center()
                    .text_size(px(13. * z))
                    .line_height(px(over - 4.))
                    .font_weight(if on {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
            };
            let size = z * if on { 11. } else { 8. };
            let share = o.findings as f32 / worst.max(1) as f32;
            let bar = v_flex()
                .w(relative(0.5))
                .min_w(px(26.))
                .h(px((tallest * share).max(if o.findings > 0 {
                    4.
                } else {
                    0.
                })))
                .rounded(px(5.))
                .overflow_hidden()
                .gap(px(1.))
                .children(
                    SEVERITIES
                        .iter()
                        .zip(o.severity)
                        .filter(|(_, n)| *n > 0)
                        .map(|(name, n)| {
                            div()
                                .w_full()
                                .min_h(px(1.5))
                                .flex_basis(px(0.))
                                .flex_grow(n as f32)
                                .bg(severity_color(name, cx))
                        }),
                );
            let warns = o.status != "complete";
            column(self.stops[i])
                .child(
                    div()
                        .absolute()
                        .top(px(y - over - 2.))
                        .w_full()
                        .child(figure(o.resources)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(y - size / 2.))
                        .left(relative(0.5))
                        .ml(px(-size / 2.))
                        .size(px(size))
                        .rounded_full()
                        .bg(p.resources)
                        .border(px(2.))
                        .border_color(p.panel),
                )
                .child(
                    v_flex()
                        .absolute()
                        .top(px(upper))
                        .w_full()
                        .h(px(lower))
                        .justify_end()
                        .items_center()
                        .gap(px(2.))
                        .child(figure(o.findings))
                        .child(bar),
                )
                .child(
                    v_flex()
                        .absolute()
                        .top(px(upper + lower))
                        .w_full()
                        .h(px(rail))
                        .items_center()
                        .child(
                            div()
                                .mt(px(4.))
                                .size(px(9.))
                                .rounded_full()
                                .bg(if on { p.selection } else { p.panel })
                                .border(px(2.))
                                .border_color(if on { p.selection } else { p.secondary }),
                        )
                        .child(
                            h_flex()
                                .mt(px(4.))
                                .h(px(18. * z))
                                .px(px(8. * z))
                                .gap(px(4. * z))
                                .rounded_full()
                                .text_size(px(12. * z))
                                .font_weight(FontWeight::SEMIBOLD)
                                .when(on, |v| v.bg(p.selection).text_color(p.on_fill))
                                .when(warns, |v| {
                                    v.child(
                                        Icon::new(IconName::TriangleAlert)
                                            .size(px(11. * z))
                                            .text_color(on_row(on, p.warning_text, cx)),
                                    )
                                })
                                .child(o.created.format("%-d %b").to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(12. * z))
                                .line_height(px(14. * z))
                                .text_color(p.secondary)
                                .child(second_line(&e.history, i)),
                        ),
                )
        });
        let presses = e.history.iter().enumerate().map(|(i, o)| {
            let on = i == lit;
            let units = &w.desktop.overview.atlas;
            let mut hint = vec![o.date.clone()];
            hint.extend(o.notes.clone());
            hint.push(
                [
                    fill(
                        units.resources.pick(o.resources as usize),
                        &[("count", &o.resources)],
                    ),
                    fill(&w.desktop.findings.count, &[("count", &o.findings)]),
                    fill(
                        units.subscriptions.pick(o.subscriptions as usize),
                        &[("count", &o.subscriptions)],
                    ),
                    o.status.clone(),
                ]
                .join(" · "),
            );
            column(self.stops[i]).child(
                Button::new(("snapshot-row", i))
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(p.text)
                            .hover(if on { transparent_black() } else { p.hover })
                            .active(p.hover)
                            .shadow(false),
                    )
                    .size_full()
                    .rounded(px(12.))
                    .toggled(on)
                    .accessibility_label(hint.join(" · "))
                    .tooltip(hint.join("\n"))
                    .on_click(cx.listener(move |s, _, win, cx| s.choose(i, win, cx))),
            )
        });
        let drawing = div()
            .relative()
            .w_full()
            .min_w(px(e.history.len() as f32 * STOP * z))
            .h(px(height))
            .children(self.stops.get(lit).map(|x| {
                column(*x).child(
                    div()
                        .size_full()
                        .rounded(px(12.))
                        .bg(p.fill.opacity(0.1))
                        .border(px(1.))
                        .border_color(p.fill.opacity(0.35)),
                )
            }))
            .child(
                div()
                    .absolute()
                    .top(px(upper + lower))
                    .w_full()
                    .h(HAIR)
                    .bg(p.line),
            )
            .child(
                div()
                    .absolute()
                    .top(px(upper + lower + 7.5))
                    .w(match &self.stops[..] {
                        [only] => relative(*only),
                        _ => relative(1.),
                    })
                    .h(px(2.))
                    .rounded_full()
                    .bg(p.track),
            )
            .when(e.history.len() == 1, |v| {
                v.child(
                    div()
                        .absolute()
                        .top(px(upper + lower + 7.5))
                        .left(relative(self.stops[0]))
                        .right_0()
                        .border_t(px(2.))
                        .border_dashed()
                        .border_color(p.secondary.opacity(0.45)),
                )
                .child(place(0.7, 0.42).child(self.next(z, cx)))
            })
            .child(line)
            .children(stops)
            .children(presses);

        let open = &e.history[e.position()];
        let legend = SEVERITIES.iter().zip(open.severity).map(|(name, n)| {
            h_flex()
                .gap_1p5()
                .text_size(px(12. * z))
                .line_height(px(15. * z))
                .child(dot(severity_color(name, cx)).size(px(7. * z)))
                .child(
                    div()
                        .flex_1()
                        .text_color(p.secondary)
                        .child(w.common.severity.get(name).label.clone()),
                )
                .child(figures(n.to_string()).font_weight(FontWeight::SEMIBOLD))
        });
        h_flex()
            .items_stretch()
            .child(
                v_flex()
                    .flex_none()
                    .w(px(GUTTER * z))
                    .pr_3()
                    .child(
                        div()
                            .h(px(upper))
                            .pt(px(4.))
                            .child(caption(&c.resources, cx).text_size(px(12. * z))),
                    )
                    .child(
                        v_flex()
                            .h(px(lower))
                            .justify_end()
                            .gap(px(2.))
                            .child(caption(&c.findings, cx).text_size(px(12. * z)).pb(px(2.)))
                            .children(legend),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("snapshot-strip")
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&self.strip)
                            .child(drawing),
                    )
                    .horizontal_scrollbar(&self.strip),
            )
    }

    /// Where the second snapshot will go. One alone has no line to draw, so this says
    /// what a second is for and leads to collecting it.
    fn next(&self, z: f32, cx: &Context<Self>) -> Button {
        let p = palette(cx);
        let t = &words(cx).gpui.timeline_page;
        let owner = self.owner.clone();
        Button::new("next-snapshot")
            .custom(
                ButtonCustomVariant::new(cx)
                    .foreground(p.text)
                    .hover(p.hover)
                    .active(p.hover)
                    .shadow(false),
            )
            .size_full()
            .rounded(px(12.))
            .border(px(1.))
            .border_dashed()
            .border_color(p.secondary.opacity(0.45))
            .accessibility_label(t.next.clone())
            .on_click(move |_, win, cx| {
                let _ = owner.update(cx, |s, cx| s.open_collection(win, cx));
            })
            .child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .child(
                        Icon::new(IconName::Plus)
                            .size(px(20. * z))
                            .text_color(p.accent),
                    )
                    .child(
                        div()
                            .text_size(px(13. * z))
                            .line_height(relative(1.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_center()
                            .child(t.next.clone()),
                    )
                    .child(
                        div()
                            .max_w(px(280. * z))
                            .whitespace_normal()
                            .text_center()
                            .text_size(px(12. * z))
                            .line_height(relative(1.4))
                            .text_color(p.secondary)
                            .child(t.next_detail.clone()),
                    ),
            )
    }

    /// Which snapshot is open, and what can be done with it.
    fn heading(&self, z: f32, cx: &Context<Self>) -> Div {
        let e = &self.estate;
        let w = words(cx);
        let t = &w.gpui.timeline_page;
        let at = e.position();
        let step = |id, icon, hint: &str, to: Option<usize>| {
            plain(id)
                .small()
                .icon(Icon::new(icon).small())
                .tooltip(hint.to_owned())
                .accessibility_label(hint.to_owned())
                .disabled(to.is_none_or(|to| to >= e.history.len()))
                .on_click(cx.listener(move |s, _, win, cx| {
                    if let Some(to) = to {
                        s.choose(to, win, cx);
                    }
                }))
        };
        let window = self.owner.clone();
        h_flex()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(20. * z))
                    .line_height(px(28. * z))
                    .font_weight(FontWeight::BOLD)
                    .child(e.snapshot().date.clone()),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(step(
                        "older-snapshot",
                        IconName::ChevronLeft,
                        &t.older,
                        Some(at + 1),
                    ))
                    .child(step(
                        "newer-snapshot",
                        IconName::ChevronRight,
                        &t.newer,
                        at.checked_sub(1),
                    ))
                    .child(
                        plain("snapshot-window")
                            .small()
                            .label(w.gpui.compare_window.clone())
                            .on_click(move |_, win, cx| {
                                let _ = window.update(cx, |s, cx| s.new_window(None, win, cx));
                            }),
                    ),
            )
    }

    fn go_changes(
        &self,
        category: Option<String>,
        filter: Option<String>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let owner = self.owner.clone();
        let base = self.estate.previous().map(|o| o.id.clone());
        move |_, win, cx| {
            let Some(base) = &base else { return };
            let _ = owner.update(cx, |s, cx| {
                s.show(Route::Changes, win, cx);
                if let Some(ws) = &s.workspace {
                    ws.reviews[2].update(cx, |r, cx| {
                        r.show_changes(base, category.clone(), filter.clone(), win, cx)
                    });
                }
            });
        }
    }

    /// The line under the date: how the collection went and what somebody wrote about
    /// it, with the way to everything that changed.
    fn about(&self, z: f32, cx: &Context<Self>) -> Div {
        let e = &self.estate;
        let p = palette(cx);
        let w = words(cx);
        let open = &e.history[e.position()];
        let good = open.status == "complete";
        let since = match (&self.since, e.previous()) {
            (Some(Ok(Some(since))), Some(base)) if since.total() > 0 => Some(
                link("since-all", cx)
                    .label(fill(&w.gpui.since_date, &[("date", &day(base))]))
                    .tooltip(fill(
                        w.gpui.brief_changes.pick(since.total()),
                        &[("count", &since.total())],
                    ))
                    .on_click(self.go_changes(None, None)),
            ),
            _ => None,
        };
        h_flex()
            .h(px(24. * z))
            .text_size(px(13. * z))
            .gap_2()
            .text_color(p.secondary)
            .child(dot(if good { p.success } else { p.warning }).flex_none())
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if good { p.success_text } else { p.warning_text })
                    .child(humanize(&open.status)),
            )
            .child(
                div().flex_none().child(fill(
                    w.desktop
                        .overview
                        .atlas
                        .subscriptions
                        .pick(open.subscriptions as usize),
                    &[("count", &open.subscriptions)],
                )),
            )
            .child(match open.notes.clone() {
                Some(note) => {
                    let whole = SharedString::from(note.clone());
                    div()
                        .id("snapshot-note")
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(p.text)
                        .tooltip(move |win, cx| Tooltip::new(whole.clone()).build(win, cx))
                        .child(note)
                        .into_any_element()
                }
                None => div().flex_1().into_any_element(),
            })
            .children(since)
            .when(e.previous().is_none(), |v| {
                v.child(
                    div()
                        .flex_none()
                        .px_2()
                        .child(w.desktop.history.earliest.clone()),
                )
            })
    }

    /// What this snapshot changed since the one before it, a card for each kind. Each
    /// is the way to the list of what it counts.
    fn changes(&self, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let w = words(cx);
        let h = &w.desktop.history;
        let c = &w.common.columns;
        let quiet = |text: &str| {
            card(cx).p_4().child(
                div()
                    .whitespace_normal()
                    .text_color(p.secondary)
                    .child(text.to_owned()),
            )
        };
        let Some(base) = self.estate.previous() else {
            return self.first(win, cx);
        };
        let since = match &self.since {
            None => return quiet(&w.desktop.shell.loading_title),
            Some(Ok(Some(since))) => since,
            Some(_) => return quiet(&w.gpui.comparison_error),
        };
        if since.total() == 0 {
            let text = &w.gpui.timeline_page.nothing_changed;
            return quiet(&fill(text, &[("date", &day(base))]));
        }
        let kinds = [
            (&c.resources, &h.added, p.success),
            (&c.resources, &h.changed, p.info),
            (&c.resources, &h.removed, p.danger),
            (&c.findings, &h.new_findings, p.danger),
            (&c.findings, &h.resolved_findings, p.success),
        ];
        deck(win).children(kinds.into_iter().zip(&since.changes).enumerate().map(
            |(i, ((category, name, color), pile))| {
                self.pile(("since", i), name, color, pile, win, cx)
                    .accessibility_label(format!("{category} · {name} · {}", pile.count))
                    .on_click(self.go_changes(Some(category.clone()), Some(name.clone())))
            },
        ))
    }

    /// The first snapshot changed nothing, so its cards are what it holds.
    fn first(&self, win: &Window, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let c = &words(cx).common.columns;
        let worst = self.estate.findings.first();
        let worst = worst.map_or(p.success, |f| severity_color(f.severity.as_str(), cx));
        let kinds = [
            (&c.resources, p.info, Route::Estate),
            (&c.subscriptions, p.info, Route::Estate),
            (&c.resource_groups, p.info, Route::Explore),
            (&c.findings, worst, Route::Findings),
        ];
        deck(win).children(
            kinds
                .into_iter()
                .zip(self.contents.iter().flatten())
                .enumerate()
                .map(|(i, ((name, color, route), pile))| {
                    let owner = self.owner.clone();
                    self.pile(("holds", i), name, color, pile, win, cx)
                        .accessibility_label(format!("{name} · {}", pile.count))
                        .on_click(move |_, win, cx| {
                            let _ = owner.update(cx, |s, cx| s.show(route, win, cx));
                        })
                }),
        )
    }

    /// One card about the open snapshot: a figure, what it counts, and its names.
    fn pile(
        &self,
        id: (&'static str, usize),
        name: &str,
        color: Hsla,
        pile: &Pile,
        win: &Window,
        cx: &App,
    ) -> Button {
        let p = palette(cx);
        let z = zoom(win);
        let line = px(LINE * z);
        let room = ((half(win) - (HEADING + CARD) * z) / (LINE * z)).max(1.) as usize;
        // The last line says how many there was no room for.
        let shown = if pile.lines > room {
            room - 1
        } else {
            pile.lines
        };
        let left = pile.lines - shown.min(pile.names.len());
        let none = pile.count == 0;
        let figure = figures(pile.count.to_string())
            .text_size(px(28. * z))
            .line_height(px(34. * z))
            .font_weight(FontWeight::BOLD)
            .text_color(if none { p.secondary } else { ink(color, cx) });
        let title = div()
            .w_full()
            .pb(px(6. * z))
            .text_size(px(13. * z))
            .line_height(px(20. * z))
            .truncate()
            .text_left()
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.to_owned());
        let names = pile.names.iter().take(shown).map(|n| {
            h_flex()
                .w_full()
                .h(line)
                .gap(px(6. * z))
                .text_size(px(12. * z))
                .line_height(line)
                .children(n.icon.as_ref().map(|icon| {
                    img(icon.clone())
                        .size(px(14. * z))
                        .flex_none()
                        .object_fit(ObjectFit::Contain)
                }))
                .children(n.severity.map(|v| {
                    dot(severity_color(v.as_str(), cx))
                        .size(px(7. * z))
                        .flex_none()
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_left()
                        .child(n.name.clone()),
                )
                .children(
                    n.count
                        .map(|n| figures(n.to_string()).flex_none().text_color(p.secondary)),
                )
        });
        card_button(id, cx)
            .flex_1()
            .min_w_0()
            .h_full()
            .items_start()
            .px(px(12. * z))
            .py(px(10. * z))
            .disabled(none)
            .child(
                v_flex()
                    .size_full()
                    .items_start()
                    .child(figure)
                    .child(title)
                    .children(names)
                    .when(left > 0, |v| {
                        v.child(
                            h_flex()
                                .h(line)
                                .text_size(px(12. * z))
                                .line_height(line)
                                .text_color(p.secondary)
                                .child(fill(
                                    &words(cx).desktop.overview.dashboard.more,
                                    &[("count", &left)],
                                )),
                        )
                    }),
            )
    }

    fn tally(&self, cx: &App) -> String {
        let runs = &self.estate.runs;
        fill(
            &words(cx).desktop.history.health_summary,
            &[
                (
                    "succeeded",
                    &runs.iter().filter(|r| r.error.is_none()).count(),
                ),
                ("total", &runs.len()),
            ],
        )
    }
}

/// In the order of `Observation::severity`.
const SEVERITIES: [&str; 4] = ["high", "medium", "low", "info"];

/// The height of the page's margins and of the gap between its halves.
const MARGINS: f32 = 56.;
/// Round the lanes, inside their card.
const AROUND: f32 = 14.;
/// The date and the line under it, over the cards.
const HEADING: f32 = 64.;
/// A card without its names, and one of them.
const CARD: f32 = 80.;
const LINE: f32 = 22.;

/// The drawing has one half of the page, and the snapshot that is open the other.
fn half(win: &Window) -> f32 {
    (win.viewport_size().height.as_f32() - Shell::BAR.as_f32() - MARGINS) / 2.
}

/// How much larger than usual the page is set. A big window is mostly read from
/// further away, and small text in large cards looks lost. It grows more slowly than
/// the window, so there is also room for more, and it never shrinks.
fn zoom(win: &Window) -> f32 {
    let seen = win.viewport_size();
    let larger = (seen.width.as_f32() / 1380.).min(seen.height.as_f32() / 850.);
    (1. + (larger - 1.) * 0.6).clamp(1., 1.8)
}

/// A row of cards that fills the lower half.
fn deck(win: &Window) -> Div {
    h_flex()
        .h(px(half(win) - HEADING * zoom(win)))
        .items_stretch()
        .gap_3()
}

fn day(stop: &crate::data::Observation) -> String {
    stop.created.format("%-d %b %Y").to_string()
}

impl Render for Timeline {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.listing {
            return self.collected(win, cx).into_any_element();
        }
        let z = zoom(win);
        let p = palette(cx);
        let page = v_flex()
            .w_full()
            .p_5()
            .gap_4()
            .child(card(cx).px_4().pt_2().pb_1().child(self.band(win, cx)))
            .child(
                v_flex()
                    .when(self.opening.is_some(), |v| v.opacity(0.45))
                    .child(
                        v_flex()
                            .h(px(HEADING * z))
                            .px_1()
                            .child(self.heading(z, cx))
                            .child(self.about(z, cx)),
                    )
                    .child(self.changes(win, cx)),
            );
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas)
            .child(
                div()
                    .id("timeline")
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(page),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
