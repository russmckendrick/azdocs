//! Snapshots › Collect snapshot: the stages of a collection, which fill in as it runs,
//! and beside them what it will collect and the button that starts it.
use super::*;
use crate::shell::shelf::{column, heading, picked, setting};
use crate::shell::timeline::mark;
use azdocs::querypack::QueryPack;
use gpui_kit::component::{spinner::Spinner, switch::Switch};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub(super) enum Stage {
    #[default]
    Inventory,
    Discovery,
    Pictures,
}

/// How far a collection has got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Collecting {
    pub stage: Stage,
    pub done: usize,
    pub total: usize,
    pub rows: u64,
    pub failed: usize,
    pub latest: Option<String>,
}

/// What a job says while it runs: a line for the bar at the foot of the window and,
/// for a collection, the figures its page draws.
pub(super) struct Step {
    pub text: String,
    pub collecting: Option<Collecting>,
}

impl From<&str> for Step {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            collecting: None,
        }
    }
}

pub(super) struct Live {
    pub started: Instant,
    pub at: Collecting,
    _clock: Task<()>,
}

/// The queries a collection runs, counted by category.
pub(super) fn plan() -> Vec<(String, usize)> {
    let mut found = BTreeMap::<String, usize>::new();
    if let Ok(pack) = QueryPack::load() {
        for query in pack.all() {
            *found.entry(query.category.clone()).or_default() += 1;
        }
    }
    found.into_iter().collect()
}

/// Minutes and seconds, as a clock shows them.
fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Progressed {
    Waiting,
    Running,
    Done,
    Off,
}

impl Tools {
    /// Starts the page's own account of a collection, with a clock that keeps
    /// going between two reports.
    pub(super) fn watch(&mut self, cx: &mut Context<Self>) {
        let clock = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let running = this.update(cx, |s: &mut Self, cx| {
                    cx.notify();
                    s.live.is_some()
                });
                if !running.unwrap_or(false) {
                    return;
                }
            }
        });
        self.live = Some(Live {
            started: Instant::now(),
            at: Collecting::default(),
            _clock: clock,
        });
    }

    fn progressed(&self, stage: Stage) -> Progressed {
        let off = stage == Stage::Pictures && !self.auto_capture;
        match &self.live {
            _ if off => Progressed::Off,
            None => Progressed::Waiting,
            Some(live) => match live.at.stage.cmp(&stage) {
                std::cmp::Ordering::Less => Progressed::Waiting,
                std::cmp::Ordering::Equal => Progressed::Running,
                std::cmp::Ordering::Greater => Progressed::Done,
            },
        }
    }

    fn stage_card(
        &self,
        stage: Stage,
        icon: IconName,
        (title, detail): (&str, &str),
        body: Option<Div>,
        cx: &App,
    ) -> Div {
        let p = palette(cx);
        let at = self.progressed(stage);
        let (tone, ground) = match at {
            Progressed::Running => (p.on_fill, p.fill),
            Progressed::Done => (p.on_fill, p.success),
            Progressed::Waiting => (p.accent, p.track),
            Progressed::Off => (p.secondary, p.track),
        };
        let sign = if at == Progressed::Running && !cx.reduce_motion() {
            Spinner::new().small().color(tone).into_any_element()
        } else {
            Icon::new(if at == Progressed::Done {
                IconName::Check
            } else {
                icon
            })
            .small()
            .text_color(tone)
            .into_any_element()
        };
        card(cx)
            .p_4()
            .gap_4()
            .child(
                h_flex()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded_full()
                            .bg(ground)
                            .child(sign),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(at == Progressed::Off, |v| v.text_color(p.secondary))
                                    .child(title.to_owned()),
                            )
                            .child(
                                div()
                                    .whitespace_normal()
                                    .text_color(p.secondary)
                                    .child(detail.to_owned()),
                            ),
                    )
                    .when(at == Progressed::Off, |v| {
                        v.child(caption(&words(cx).gpui.collect_page.off, cx))
                    }),
            )
            .children(body)
    }

    /// Every query as a mark: by category before a collection, and in the order they
    /// finish while one runs.
    fn queries(&self, win: &Window, cx: &App) -> Div {
        let w = words(cx);
        let t = &w.common.websites;
        let p = palette(cx);
        let Some(live) = &self.live else {
            let total: usize = self.plan.iter().map(|v| v.1).sum();
            let name = &w.gpui.collect_page.queries;
            // As many columns as fit beside the ring.
            let room = win.viewport_size().width.as_f32() - 212. - 304. - 240.;
            let across = ((room / 170.) as u16).clamp(2, 9);
            return h_flex()
                .items_start()
                .gap_6()
                .child(ring(
                    "collect-ring",
                    vec![(total.max(1), p.resources, name.clone().into())],
                    total.to_string(),
                    name,
                    8.5,
                    cx,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .grid()
                        .grid_cols(across)
                        .gap_x_5()
                        .gap_y_3()
                        .children(self.plan.iter().map(|(category, n)| {
                            v_flex()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .gap_2()
                                        .text_xs()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(display_key(category, cx)),
                                        )
                                        .child(figures(n.to_string()).text_color(p.secondary)),
                                )
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .gap(px(3.))
                                        .children((0..*n).map(|_| mark(p.resources.opacity(0.4)))),
                                )
                        })),
                );
        };
        let at = &live.at;
        let total = at.total.max(at.done).max(1);
        let good = at.done.saturating_sub(at.failed);
        let share = |n: usize| n * 100 / total;
        let slices = [
            (good, p.success, &w.gpui.collect_page.succeeded),
            (at.failed, p.danger, &t.failed_count),
            (total - at.done, p.track, &t.remaining_count),
        ]
        .into_iter()
        .filter(|v| v.0 > 0)
        .map(|(n, color, name)| (n, color, SharedString::from(name.clone())))
        .collect();
        let fact = |name: &str, value: String, ink: Hsla| {
            v_flex()
                .min_w(px(92.))
                .gap_0p5()
                .child(caption(name, cx))
                .child(
                    figures(value)
                        .text_size(rems(1.4))
                        .line_height(relative(1.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink),
                )
        };
        let failed = if at.failed > 0 { p.danger_text } else { p.text };
        h_flex()
            .items_start()
            .gap_6()
            .child(ring(
                "collect-ring",
                slices,
                format!("{}%", share(at.done)),
                &azdocs::labels::fill(
                    &t.count_progress,
                    &[("completed", &at.done), ("total", &at.total)],
                ),
                8.5,
                cx,
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_x_6()
                            .gap_y_3()
                            .child(fact(&t.rows_count, at.rows.to_string(), p.text))
                            .child(fact(&t.failed_count, at.failed.to_string(), failed))
                            .child(fact(&t.elapsed, clock(live.started.elapsed()), p.text)),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(3.))
                            .children((0..total).map(|i| {
                                mark(if i < good {
                                    p.success
                                } else if i < at.done {
                                    p.danger
                                } else {
                                    p.track
                                })
                            })),
                    )
                    .children(at.latest.as_ref().map(|latest| {
                        v_flex()
                            .gap_0p5()
                            .child(caption(&t.latest_query, cx))
                            .child(div().whitespace_normal().child(latest.clone()))
                    })),
            )
    }

    pub(super) fn collection(&self, win: &Window, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.common.websites;
        let g = &w.gpui.collect_page;
        let p = palette(cx);
        let stages = v_flex()
            .w_full()
            .px_5()
            .py_5()
            .gap_3()
            .child(div().px(px(7.)).child(caption(&t.stages, cx)))
            .child(self.stage_card(
                Stage::Inventory,
                IconName::Database,
                (&t.stage_inventory, &g.inventory),
                Some(self.queries(win, cx)),
                cx,
            ))
            .child(self.stage_card(
                Stage::Discovery,
                IconName::Globe,
                (&t.stage_discovery, &g.discovery),
                None,
                cx,
            ))
            .child(self.stage_card(
                Stage::Pictures,
                IconName::Monitor,
                (&t.title, &g.pictures),
                None,
                cx,
            ));
        h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .bg(p.canvas)
            .child(
                div().flex_1().min_w_0().h_full().child(
                    div()
                        .id("collection-stages")
                        .size_full()
                        .overflow_y_scrollbar()
                        .child(stages),
                ),
            )
            .child(div().flex_none().w(HAIR).bg(p.line))
            .child(self.collect_options(cx))
    }

    fn collect_options(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let a = &d.settings.editor;
        let t = &w.common.websites;
        let title = &t.new_snapshot;
        let Some(doc) = &self.document else {
            return column("collect-options", v_flex(), v_flex(), cx);
        };
        if doc.has_legacy() {
            return column(
                "collect-options",
                v_flex().child(heading(title, &a["legacy_detail"], cx)),
                v_flex().child(self.migrate(cx).w_full()),
                cx,
            );
        }
        let tenants: Vec<_> = doc
            .values
            .tenants
            .iter()
            .map(|(k, p)| (p.name.clone(), k.clone(), Some(k) == self.tenant.as_ref()))
            .collect();
        let chosen = tenants
            .iter()
            .find(|v| v.2)
            .map_or_else(|| a["select_tenant"].clone(), |v| v.0.clone());
        let tenant = (!tenants.is_empty()).then(|| {
            group(cx).child(setting(
                &w.gpui.collect_page.tenant,
                picker(
                    picked("tenant", chosen).disabled(self.running()),
                    tenants,
                    cx.processor(|s, id: String, win, cx| {
                        if s.tenant.as_ref() != Some(&id) {
                            s.request(settings::Pending::Tenant(Some(id)), win, cx);
                        }
                    }),
                ),
            ))
        });
        if !self.collect_ready() {
            let detail = if self.tenant.is_some() {
                &w.gpui.inactive_credential
            } else {
                &w.gpui.collection_setup
            };
            return column(
                "collect-options",
                v_flex().child(heading(title, detail, cx)).children(tenant),
                v_flex().child(
                    primary("setup-tenant")
                        .w_full()
                        .label(a["setup"].clone())
                        .on_click(cx.listener(|s, _, win, cx| {
                            s.go(Route::Settings, Some(Pane::Connection), win, cx)
                        })),
                ),
                cx,
            );
        }
        let mut body = v_flex()
            .child(heading(title, &w.gpui.collect_detail, cx))
            .children(tenant);
        if let Ok(config) = doc.resolve(self.tenant.as_deref()) {
            let scope = if config.collect.subscriptions.is_empty() {
                d.inventory.all_visible.clone()
            } else {
                config.collect.subscriptions.join(", ")
            };
            body = body.child(
                group(cx)
                    .py_2p5()
                    .gap_3()
                    .child(field(&a["scope"], &scope, cx))
                    .child(field(
                        &d.settings.database,
                        &config.storage.db_path.display().to_string(),
                        cx,
                    )),
            );
        }
        body = body.child(
            group(cx).py_2p5().child(
                h_flex()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .child(w.gpui.capture_after.clone()),
                    )
                    .child(
                        Switch::new("auto-capture")
                            .checked(self.auto_capture)
                            .disabled(self.running())
                            .accessibility_label(w.gpui.capture_after.clone())
                            .on_change(cx.listener(|s, checked, _, cx| {
                                s.auto_capture = *checked;
                                cx.notify();
                            })),
                    ),
            ),
        );
        let foot = v_flex().child(
            primary("start-collection")
                .w_full()
                .disabled(self.running() || self.tenant.is_none())
                .label(d.shell.collect.clone())
                .on_click(cx.listener(|s, _, win, cx| s.collect(win, cx))),
        );
        column("collect-options", body, foot, cx)
    }

    fn collect(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.document.clone() else {
            return;
        };
        let tenant = self.tenant.clone();
        let auto = self.auto_capture;
        self.run(
            words(cx).desktop.shell.preparing_collection.clone(),
            Job::Collection,
            win,
            cx,
            move |w, cancel, progress| {
                jobs::collect(doc.resolve(tenant.as_deref())?, &w, cancel, &progress, auto)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    #[test]
    fn unit_plan_counts_every_query_once() {
        let total: usize = plan().iter().map(|v| v.1).sum();
        assert_eq!(total, QueryPack::load().unwrap().all().len());
        assert!(plan().is_sorted(), "the same order each time");
    }

    #[test]
    fn unit_clock_pads_seconds_and_keeps_counting_past_an_hour() {
        assert_eq!(clock(Duration::from_secs(9)), "0:09");
        assert_eq!(clock(Duration::from_secs(3725)), "62:05");
    }

    #[gpui_kit::test]
    fn unit_stages_follow_the_collection_and_say_when_one_is_off(cx: &mut TestAppContext) {
        let (window, shell) = crate::shell::tests::open_at(cx, 960., 590.);
        cx.update_window(window, |_, win, cx| {
            crate::shell::tests::go(&shell, Route::Collect, win, cx)
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            let tools = shell.read(cx).workspace.as_ref().unwrap().tools.clone();
            tools.update(cx, |s, cx| {
                assert!(s.progressed(Stage::Inventory) == Progressed::Waiting);
                assert!(s.progressed(Stage::Pictures) == Progressed::Off);
                s.watch(cx);
                if let Some(live) = &mut s.live {
                    live.at = Collecting {
                        stage: Stage::Discovery,
                        done: 148,
                        total: 148,
                        rows: 4210,
                        failed: 1,
                        latest: Some("Storage accounts".into()),
                    };
                }
                assert!(s.progressed(Stage::Inventory) == Progressed::Done);
                assert!(s.progressed(Stage::Discovery) == Progressed::Running);
            });
            win.render_frame(cx);
            tools.update(cx, |s, _| s.live = None);
        })
        .unwrap();
    }
}
