use super::*;
use gpui_kit::component::spinner::Spinner;

/// Only collection and the browser helper have cooperative stop points.
/// Export emitters must run to completion once they start writing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Job {
    Read,
    Save,
    Export,
    Collection,
    Capture,
}

struct Running {
    kind: Job,
    progress: String,
    cancel: Option<CancelToken>,
}

struct Finished {
    message: String,
    status: Completion,
    files: Vec<PathBuf>,
    snapshot: Option<Source>,
}

#[derive(Default)]
struct Registry(Vec<WeakEntity<ActivityBar>>);
impl Global for Registry {}

// Acquisition and release both run on the GPUI thread. One writer at a time
// also protects shared config files and output folders across windows.
fn bars(cx: &App) -> impl Iterator<Item = Entity<ActivityBar>> + '_ {
    cx.try_global::<Registry>()
        .into_iter()
        .flat_map(|v| v.0.iter())
        .filter_map(WeakEntity::upgrade)
}

pub(super) fn writer(cx: &App) -> Option<Entity<ActivityBar>> {
    bars(cx).find(|bar| bar.read(cx).running.is_some())
}

pub(crate) fn has_active_job(cx: &mut App) -> bool {
    let Some(active) = writer(cx) else {
        return false;
    };
    let handle = active.read(cx).window;
    active.update(cx, |bar, cx| bar.warn_if_running(cx));
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, win, _| win.activate_window());
    });
    true
}

/// Whether any window has changes in Settings that were not saved.
pub(crate) fn has_unsaved_settings(cx: &App) -> bool {
    bars(cx).any(|bar| {
        bar.read(cx).owner.upgrade().is_some_and(|shell| {
            let workspace = shell.read(cx).workspace.as_ref();
            workspace.is_some_and(|ws| ws.tools.read(cx).dirty(cx))
        })
    })
}

/// Owned by the window so a source change doesn't lose completed outputs.
pub(in crate::shell) struct ActivityBar {
    owner: WeakEntity<Shell>,
    window: AnyWindowHandle,
    running: Option<Running>,
    history: Vec<Finished>,
    expanded: bool,
    hidden: bool,
    warning: bool,
    pub(super) notify: bool,
}

impl ActivityBar {
    pub(in crate::shell) fn new(
        owner: WeakEntity<Shell>,
        win: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        if !cx.has_global::<Registry>() {
            cx.on_system_notification_response(|response, cx| {
                let Some(target) = bars(cx).find(|b| b.read(cx).tag() == response.tag) else {
                    return;
                };
                let window = target.read(cx).window;
                cx.activate(true);
                let _ = window.update(cx, |_, win, cx| {
                    win.activate_window();
                    target.update(cx, |bar, cx| bar.show_history(cx));
                });
            });
        }
        let bar = cx.new(|_| Self {
            owner,
            window: win.window_handle(),
            running: None,
            history: vec![],
            expanded: false,
            hidden: false,
            warning: false,
            notify: false,
        });
        let registry = cx.default_global::<Registry>();
        registry.0.retain(|b| b.upgrade().is_some());
        registry.0.push(bar.downgrade());
        bar
    }

    fn tag(&self) -> SharedString {
        format!("azdocs-job-{}", self.window.window_id().as_u64()).into()
    }

    pub(super) fn toggle_notifications(&mut self, cx: &mut Context<Self>) {
        self.notify = !self.notify;
        if !self.notify {
            cx.dismiss_system_notification(&self.tag()).detach();
        }
        cx.notify();
    }

    pub(super) fn empty(&self) -> bool {
        self.history.is_empty() && self.running.is_none()
    }

    pub(super) fn show_history(&mut self, cx: &mut Context<Self>) {
        self.expanded = true;
        self.hidden = false;
        cx.notify();
    }

    pub(super) fn warn_if_running(&mut self, cx: &mut Context<Self>) -> bool {
        self.warning = self.running.is_some();
        if self.warning {
            cx.notify();
        }
        self.warning
    }

    pub(super) fn start(
        &mut self,
        kind: Job,
        progress: String,
        cancel: CancelToken,
        cx: &mut Context<Self>,
    ) {
        self.running = Some(Running {
            kind,
            progress,
            cancel: matches!(kind, Job::Capture | Job::Collection).then_some(cancel),
        });
        if kind != Job::Save {
            self.hidden = false;
        }
        cx.notify();
    }

    pub(super) fn progress(&mut self, text: String, cx: &mut Context<Self>) {
        if let Some(job) = &mut self.running {
            job.progress = text;
            cx.notify();
        }
    }

    pub(super) fn finish(&mut self, result: &anyhow::Result<Outcome>, cx: &mut Context<Self>) {
        let Some(job) = self.running.take() else {
            return;
        };
        self.warning = false;
        cx.notify();
        if job.kind == Job::Save {
            return;
        }
        let w = words(cx);
        let mut entry = Finished {
            message: w.gpui.job_finished.clone(),
            status: Completion::Done,
            files: vec![],
            snapshot: None,
        };
        match result {
            Ok(Outcome::Files(files)) => {
                entry.message = w.desktop.exports.complete.clone();
                entry.files = files.clone();
            }
            Ok(Outcome::Collected(source, message, status)) => {
                entry.message = message.clone();
                entry.snapshot = Some(source.clone());
                entry.status = *status;
            }
            Ok(Outcome::Capture(message, status)) => {
                entry.message = message.clone();
                entry.status = *status;
            }
            Ok(Outcome::Stopped(message)) => {
                entry.message = message.clone();
                entry.status = Completion::Stopped;
            }
            Err(error) => {
                entry.status = Completion::Failed;
                entry.message = format!("{error:#}");
            }
            _ => {}
        }
        if self.notify {
            // OS notifications can appear on a locked screen. Result text,
            // paths and tenant identifiers belong in the application only.
            cx.show_system_notification(SystemNotification {
                tag: self.tag(),
                title: w.gpui.title.clone().into(),
                body: if matches!(entry.status, Completion::Warning | Completion::Failed) {
                    &w.gpui.job_failed
                } else {
                    &w.gpui.job_finished
                }
                .clone()
                .into(),
                actions: vec![SystemNotificationAction {
                    id: "view".into(),
                    label: w.gpui.job_details.clone().into(),
                }],
            });
        }
        self.history.insert(0, entry);
        self.history.truncate(12);
    }

    fn details(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let w = words(cx);
        let p = palette(cx);
        let mut list = v_flex().gap_2().p_3();
        for (i, entry) in self.history.iter().enumerate() {
            list = list.child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .text_color(match entry.status {
                                Completion::Failed => p.danger_text,
                                Completion::Warning => p.warning_text,
                                _ => p.text,
                            })
                            .child(entry.message.clone()),
                    )
                    .when_some(entry.snapshot.clone(), |v, source| {
                        let owner = self.owner.clone();
                        v.child(
                            plain(("job-open", i))
                                .small()
                                .disabled(self.running.is_some())
                                .label(w.gpui.job_open_snapshot.clone())
                                .on_click(move |_, win, cx| {
                                    let _ =
                                        owner.update(cx, |s, cx| s.load(source.clone(), win, cx));
                                }),
                        )
                    }),
            );
            for (j, path) in entry.files.iter().enumerate() {
                let output = path.clone();
                list = list.child(
                    Button::new(SharedString::from(format!("job-file-{i}-{j}")))
                        .small()
                        .ghost()
                        .justify_start()
                        .icon(Icon::new(IconName::FolderOpen))
                        .label(path.display().to_string())
                        .on_click(move |_, _, cx| cx.reveal_path(&output)),
                );
            }
        }
        div()
            .id("job-history")
            .max_h(rems(12.))
            .overflow_y_scrollbar()
            .child(list)
    }
}

impl Render for ActivityBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.hidden && self.running.is_none() {
            return div();
        }
        let w = words(cx);
        let p = palette(cx);
        let cancel = self.running.as_ref().and_then(|job| job.cancel.clone());
        let stopping = cancel.as_ref().is_some_and(CancelToken::is_cancelled);
        let (text, icon, color) = if let Some(job) = &self.running {
            (
                if stopping {
                    &w.gpui.job_stopping
                } else {
                    &job.progress
                },
                IconName::Clock,
                p.accent,
            )
        } else if let Some(done) = self.history.first() {
            match done.status {
                Completion::Done => (&done.message, IconName::Check, p.success_text),
                Completion::Stopped => (&done.message, IconName::Square, p.secondary),
                Completion::Warning => (&done.message, IconName::TriangleAlert, p.warning_text),
                Completion::Failed => (&done.message, IconName::TriangleAlert, p.danger_text),
            }
        } else {
            return div();
        };
        card(cx)
            .flex_none()
            .mx_3()
            .my_3()
            .text_color(p.text)
            .text_sm()
            .when(self.warning, |v| {
                v.child(
                    div()
                        .px_3()
                        .pt_2()
                        .text_color(p.warning_text)
                        .child(w.gpui.job_wait.clone()),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .px_3()
                    .h_9()
                    .child(if self.running.is_some() && !cx.reduce_motion() {
                        Spinner::new().small().color(color).into_any_element()
                    } else {
                        Icon::new(icon).small().text_color(color).into_any_element()
                    })
                    .child(div().flex_1().min_w_0().truncate().child(text.clone()))
                    .when_some(cancel, |v, token| {
                        v.child(
                            plain("cancel-job")
                                .small()
                                .label(w.desktop.settings.editor["cancel"].clone())
                                .disabled(stopping)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    token.cancel();
                                    cx.notify();
                                })),
                        )
                    })
                    .when(!self.history.is_empty(), |v| {
                        v.child(
                            Button::new("job-details")
                                .small()
                                .ghost()
                                .label(format!("{} · {}", w.gpui.job_details, self.history.len()))
                                .icon(Icon::new(if self.expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronUp
                                }))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.expanded = !s.expanded;
                                    cx.notify();
                                })),
                        )
                    })
                    .when(self.running.is_none(), |v| {
                        v.child(
                            Button::new("dismiss-jobs")
                                .small()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .tooltip(w.desktop.shell.dismiss.clone())
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.hidden = true;
                                    s.expanded = false;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when(self.expanded && !self.history.is_empty(), |v| {
                v.child(self.details(cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
        let win = cx.update(|cx| {
            if !cx.has_global::<Words>() {
                crate::init(cx, Arc::new(Labels::builtin().unwrap()));
            }
            let bounds = Bounds::new(Default::default(), size(px(1200.), px(750.)));
            crate::open_workspace(Source::default(), bounds, cx)
        });
        crate::shell::tests::opened(cx, win)
    }

    #[gpui_kit::test]
    fn unit_job_keeps_export_outputs_available_when_workspace_changes(cx: &mut TestAppContext) {
        let (window, shell) = open(cx);
        cx.update_window(window, |_, win, cx| {
            let tools = shell.read(cx).workspace.as_ref().unwrap().tools.clone();
            tools.update(cx, |t, cx| {
                t.run("start".into(), Job::Export, win, cx, |_, _, progress| {
                    progress.try_send("progress".into()).unwrap();
                    Ok(Outcome::Files(vec!["sample.pdf".into()]))
                })
            });
            shell.update(cx, |s, cx| s.show(Route::Findings, win, cx));
            assert!(writer(cx).is_some());
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            assert!(writer(cx).is_none());
            assert_eq!(shell.read(cx).route, Route::Findings);
            win.render_frame(cx);
            win.click("job-details", cx);
            assert!(win.find("job-file-0-0").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_job_blocks_quit_until_worker_acknowledges_cancel(cx: &mut TestAppContext) {
        let (window, shell) = open(cx);
        cx.update_window(window, |_, win, cx| {
            let cancel = CancelToken::default();
            let bar = shell.read(cx).activity.clone();
            bar.update(cx, |bar, cx| {
                bar.start(Job::Collection, "start".into(), cancel.clone(), cx)
            });
            shell.update(cx, |s, cx| s.show(Route::Governance, win, cx));
            win.render_frame(cx);
            assert!(shell.read(cx).workspace.is_some());
            assert!(!shell.update(cx, |s, cx| s.can_close(cx)));
            win.click("cancel-job", cx);
            assert!(cancel.is_cancelled());
            assert!(has_active_job(cx));
            bar.update(cx, |bar, cx| {
                bar.finish(&Ok(Outcome::Stopped("stopped".into())), cx)
            });
            assert!(!has_active_job(cx));
            assert!(shell.update(cx, |s, cx| s.can_close(cx)));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_job_rejects_competing_write_in_second_window_without_blocking_its_close(
        cx: &mut TestAppContext,
    ) {
        let (win, shell) = open(cx);
        let (other_win, other) = open(cx);
        let bar = cx.update(|cx| shell.read(cx).activity.clone());
        cx.update_window(win, |_, win, cx| {
            bar.update(cx, |bar, cx| {
                bar.start(Job::Export, "export".into(), CancelToken::default(), cx)
            });
            win.render_frame(cx);
            assert!(win.try_find("cancel-job").is_none());
        })
        .unwrap();
        cx.update_window(other_win, |_, win, cx| {
            let tools = other.read(cx).workspace.as_ref().unwrap().tools.clone();
            tools.update(cx, |t, cx| {
                t.run("save".into(), Job::Save, win, cx, |_, _, _| {
                    panic!("competing writer started")
                })
            });
            assert!(tools.read(cx).error);
            assert!(!tools.read(cx).running());
            assert!(other.update(cx, |s, cx| s.can_close(cx)));
            bar.update(cx, |bar, cx| bar.finish(&Ok(Outcome::Files(vec![])), cx));
            assert!(!has_active_job(cx));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_job_notifications_are_opt_in_and_keep_sensitive_results_in_window(
        cx: &mut TestAppContext,
    ) {
        let (window, shell) = open(cx);
        let bar = cx.update(|cx| shell.read(cx).activity.clone());
        let finish = |bar: &mut ActivityBar, cx: &mut Context<ActivityBar>| {
            bar.start(
                Job::Export,
                "secret tenant".into(),
                CancelToken::default(),
                cx,
            );
            bar.finish(&Ok(Outcome::Files(vec!["/secret/path".into()])), cx);
        };
        cx.update(|cx| bar.update(cx, finish));
        assert!(cx.shown_system_notifications().is_empty());
        cx.update(|cx| {
            bar.update(cx, |bar, cx| {
                bar.toggle_notifications(cx);
                finish(bar, cx);
            })
        });
        let notifications = cx.shown_system_notifications();
        assert_eq!(notifications.len(), 1);
        assert!(!format!("{notifications:?}").contains("secret"));
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: notifications[0].tag.clone(),
            action_id: Some(notifications[0].actions[0].id.clone()),
        });
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert!(bar.read(cx).expanded);
            assert!(win.find("job-file-0-0").visible());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn unit_profile_switch_preserves_dirty_secret_until_explicit_discard(cx: &mut TestAppContext) {
        let (window, shell) = open(cx);
        cx.update_window(window, |_, win, cx| {
            shell.update(cx, |s, cx| s.show(Route::Settings, win, cx))
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            let tools = shell.read(cx).workspace.as_ref().unwrap().tools.clone();
            tools.update(cx, |s, cx| {
                s.pane = Pane::Connection;
                s.inputs["new_secret"].update(cx, |input, cx| input.set_value("draft", win, cx));
                assert!(s.dirty(cx));
                s.request(settings::Pending::Tenant(Some("next".to_string())), win, cx);
            });
            win.render_frame(cx);
            win.click("keep-editing", cx);
            assert!(tools.read(cx).dirty(cx));
            assert!(tools.read(cx).tenant.is_none());
            tools.update(cx, |s, cx| {
                s.request(settings::Pending::Tenant(Some("next".to_string())), win, cx)
            });
            win.render_frame(cx);
            win.click("discard-and-switch", cx);
            assert_eq!(tools.read(cx).tenant.as_deref(), Some("next"));
            assert!(!tools.read(cx).dirty(cx));
        })
        .unwrap();
    }
}
