mod activities;
mod jobs;
pub(super) use activities::ActivityBar;
use activities::Job;
pub(crate) use activities::has_active_job;
mod settings;
mod specimen;
use super::*;
use anyhow::Context as _;
use azdocs::{
    collect::CancelToken,
    config::{ConfigDocument, SettingsValues},
    store::Store,
};
use gpui_kit::component::{Disableable, input::Input};
use std::{collections::BTreeMap, path::PathBuf};
const PRESETS: [&str; 4] = [
    "field-report",
    "word-report",
    "data-workbook",
    "diagram-workbook",
];
type Progress = async_channel::Sender<String>;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Completion {
    Done,
    Stopped,
    Warning,
    Failed,
}

enum Outcome {
    Message(String),
    Document(Arc<ConfigDocument>),
    Files(Vec<PathBuf>),
    Collected(Source, String, Completion),
    Stopped(String),
    Sites(Vec<Site>),
    Preview(Vec<u8>),
    Capture(String, Completion),
}
struct Site {
    url: String,
    status: String,
    ready: bool,
    saved: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Appearance,
    Connection,
    Defaults,
    Collection,
    Websites,
}

pub(super) struct Tools {
    estate: Arc<Estate>,
    owner: WeakEntity<Shell>,
    route: Route,
    pane: Pane,
    export: jobs::Export,
    themes: Vec<specimen::Specimen>,
    hovered_style: Option<usize>,
    configured: String,
    document: Option<Arc<ConfigDocument>>,
    tenant: Option<String>,
    inputs: BTreeMap<&'static str, Entity<InputState>>,
    adding: bool,
    removing: bool,
    busy: Option<Task<()>>,
    activity: Entity<ActivityBar>,
    initial: BTreeMap<&'static str, String>,
    pending: Option<settings::Pending>,
    feedback: String,
    error: bool,
    files: Vec<PathBuf>,
    sites: Vec<Site>,
    preview: Option<Arc<Image>>,
    auto_capture: bool,
}
impl Tools {
    pub(super) fn new(
        estate: Arc<Estate>,
        owner: WeakEntity<Shell>,
        activity: Entity<ActivityBar>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self {
            estate,
            owner,
            route: Route::Settings,
            pane: Pane::Appearance,
            export: jobs::Export::default(),
            themes: vec![],
            hovered_style: None,
            configured: String::new(),
            document: None,
            tenant: None,
            inputs: BTreeMap::new(),
            adding: false,
            removing: false,
            busy: None,
            activity,
            initial: BTreeMap::new(),
            pending: None,
            feedback: String::new(),
            error: false,
            files: vec![],
            sites: vec![],
            preview: None,
            auto_capture: false,
        }
    }
    pub(super) fn blocks_close(&self, cx: &mut App) -> bool {
        self.activity.update(cx, |bar, cx| bar.warn_if_running(cx))
    }
    pub(super) fn running(&self) -> bool {
        self.busy.is_some()
    }
    pub(super) fn activate(&mut self, route: Route, win: &mut Window, cx: &mut Context<Self>) {
        self.route = route;
        if self.document.is_none() && !self.running() {
            self.load(None, win, cx);
        }
        cx.notify();
    }
    pub(super) fn collection(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.request(settings::Pending::Pane(Pane::Collection), win, cx);
        self.activate(Route::Settings, win, cx)
    }
    fn run(
        &mut self,
        title: String,
        kind: Job,
        win: &mut Window,
        cx: &mut Context<Self>,
        op: impl FnOnce(Arc<Labels>, CancelToken, Progress) -> anyhow::Result<Outcome> + Send + 'static,
    ) {
        if self.running() {
            return;
        }
        let cancel = CancelToken::default();
        if kind != Job::Read {
            // A pending workspace replacement would drop the task mid-write.
            if self
                .owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).loading.is_some())
                || activities::writer(cx).is_some()
            {
                self.feedback = words(cx).gpui.job_wait.clone();
                self.error = true;
                cx.notify();
                return;
            }
            self.activity.update(cx, |bar, cx| {
                bar.start(kind, title.clone(), cancel.clone(), cx)
            });
        }
        self.feedback = if kind == Job::Read {
            title
        } else {
            String::new()
        };
        self.error = false;
        let w = cx.global::<Words>().0.clone();
        let (sender, receiver) = async_channel::unbounded();
        let job = cx.background_spawn(async move { op(w, cancel, sender) });
        self.busy = Some(cx.spawn_in(win, async move |this, cx| {
            while let Ok(mut msg) = receiver.recv().await {
                // Coalesce bursts of query completions into one UI invalidation.
                while let Ok(newer) = receiver.try_recv() {
                    msg = newer;
                }
                if this
                    .update(cx, |s, cx| {
                        s.activity.update(cx, |bar, cx| bar.progress(msg, cx));
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = job.await;
            let _ = this.update_in(cx, |s, win, cx| {
                s.busy = None;
                s.feedback.clear();
                if kind != Job::Read {
                    s.activity.update(cx, |bar, cx| bar.finish(&result, cx));
                }
                match result {
                    Err(err) => {
                        if matches!(kind, Job::Read | Job::Save) {
                            s.feedback = format!("{err:#}");
                            s.error = true;
                        }
                    }
                    Ok(Outcome::Document(doc)) => {
                        s.tenant = doc
                            .values
                            .tenants
                            .iter()
                            .find(|(_, p)| {
                                p.tenant_id
                                    .eq_ignore_ascii_case(&s.estate.snapshot().tenant)
                            })
                            .map(|(k, _)| k.clone())
                            .or_else(|| doc.values.default_tenant.clone())
                            .or_else(|| doc.values.tenants.keys().next().cloned());
                        s.document = Some(doc);
                        s.adding = false;
                        s.removing = false;
                        s.populate(win, cx);
                    }
                    Ok(Outcome::Message(msg)) => s.feedback = msg,
                    Ok(Outcome::Stopped(_)) => {}
                    Ok(Outcome::Files(paths)) => s.files = paths,
                    Ok(Outcome::Collected(source, notice, _)) => {
                        if s.pane != Pane::Collection
                            || s.dirty(cx)
                            || s.owner
                                .upgrade()
                                .is_none_or(|owner| owner.read(cx).route != Route::Settings)
                        {
                            cx.notify();
                            return;
                        }
                        let owner = s.owner.clone();
                        win.defer(cx, move |win, cx| {
                            let _ = owner.update(cx, |shell, cx| {
                                shell.notice = Some(notice);
                                shell.load(source, win, cx);
                            });
                        });
                    }
                    Ok(Outcome::Sites(sites)) => s.sites = sites,
                    Ok(Outcome::Preview(bytes)) => {
                        s.preview = Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
                    }
                    Ok(Outcome::Capture(_, _)) => {
                        if s.pane == Pane::Websites {
                            s.load_sites(win, cx);
                        }
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn load(&mut self, path: Option<PathBuf>, win: &mut Window, cx: &mut Context<Self>) {
        self.run(
            words(cx).common.websites.preparing.clone(),
            Job::Read,
            win,
            cx,
            move |_, _, _| {
                let doc = if cfg!(test) && path.is_none() {
                    ConfigDocument::parse("", None)?
                } else {
                    ConfigDocument::load(path.as_deref())?
                };
                Ok(Outcome::Document(Arc::new(doc)))
            },
        );
    }
    fn choose(&mut self, folder: bool, win: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.prompt_for_paths(PathPromptOptions {
            directories: folder,
            files: !folder,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = ask.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update_in(cx, |s, win, cx| {
                    if folder {
                        s.export.destination = Some(path);
                        cx.notify();
                    } else {
                        s.request(settings::Pending::Load(path), win, cx)
                    }
                });
            }
        })
        .detach();
    }

    fn exports(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let t = &w.desktop.exports;
        let p = palette(cx);
        let e = &self.estate;
        let job = &self.export;
        let preset = &t.presets[PRESETS[job.preset]];

        let formats = [".pdf", ".docx", ".xlsx", ".drawio"];
        let detail = |text: &str| {
            div()
                .text_xs()
                .whitespace_normal()
                .text_color(p.secondary)
                .child(text.to_owned())
        };
        let title = |text: &str| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(text.to_owned())
        };
        let mut left = v_flex()
            .p_3()
            .gap_2()
            .child(div().p_2().child(title(&t.choose_title)));
        for (i, id) in PRESETS.iter().enumerate() {
            let opt = &t.presets[*id];
            let active = i == job.preset;
            left = left.child(
                h_flex()
                    .id(*id)
                    .role(Role::ListBoxOption)
                    .aria_label(opt.label.clone())
                    .aria_selected(active)
                    .items_start()
                    .w_full()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if active { p.selected } else { p.panel })
                    .hover(move |v| v.bg(if active { p.selected } else { p.hover }))
                    .child(
                        div()
                            .rounded_md()
                            .p_2()
                            .bg(p.canvas)
                            .text_color(if active { p.accent } else { p.secondary })
                            .child(Icon::new(match i {
                                2 => IconName::Database,
                                3 => IconName::Network,
                                _ => IconName::File,
                            })),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(title(&opt.label))
                                    .child(detail(formats[i])),
                            )
                            .child(detail(&opt.detail)),
                    )
                    .child(
                        div()
                            .size_4()
                            .rounded_full()
                            .border_1()
                            .border_color(if active { p.accent } else { p.border })
                            .when(active, |v| {
                                v.text_color(p.accent)
                                    .child(Icon::new(IconName::Check).small())
                            }),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.export.preset = i;
                        cx.notify()
                    })),
            );
        }
        left = left.child(div().p_2().child(detail(&t.advanced_note)));
        let name = job.theme.as_deref().unwrap_or(&self.configured);
        let style = self
            .themes
            .iter()
            .find(|t| t.name == name)
            .map_or(name, |t| &t.title);
        let mut right = v_flex()
            .gap_3()
            .p_5()
            .child(
                h_flex()
                    .gap_3()
                    .child(div().text_lg().child(title(&preset.label)))
                    .child(detail(formats[job.preset])),
            )
            .child(detail(&preset.includes));
        if job.preset < 2 {
            right = right.child(
                h_flex()
                    .gap_3()
                    .p_2()
                    .child(
                        choice("reference", job.reference, cx)
                            .icon(Icon::new(if job.reference {
                                IconName::SquareCheck
                            } else {
                                IconName::Square
                            }))
                            .accessibility_label(t.include_reference.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.export.reference ^= true;
                                cx.notify()
                            })),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .flex_1()
                            .child(title(&t.include_reference))
                            .child(detail(&t.reference_detail)),
                    ),
            );
        }
        right = right
            .child(
                v_flex()
                    .gap_2()
                    .pt_4()
                    .border_t_1()
                    .border_color(p.line)
                    .child(title(&t.theme_title))
                    .when(job.preset < 2, |v| v.child(detail(&t.theme_detail))),
            )
            .child(h_flex().items_stretch().flex_wrap().children(
                self.themes.iter().enumerate().map(|(i, spec)| {
                    let active = spec.name == name;
                    let hot = self.hovered_style == Some(i);
                    let configured = spec.name == self.configured;
                    let value = (!configured).then(|| spec.name.clone());
                    v_flex()
                        .id(("export-style", i))
                        .role(Role::ListBoxOption)
                        .aria_label(spec.title.clone())
                        .aria_selected(active)
                        .test_support()
                        .w_1_2()
                        .gap_2()
                        .rounded_md()
                        .p_3()
                        .cursor_pointer()
                        .bg(if active { p.selected } else { p.panel })
                        .hover(move |v| v.bg(if active { p.selected } else { p.hover }))
                        .on_hover(cx.listener(move |s, h: &bool, _, cx| {
                            if *h || s.hovered_style == Some(i) {
                                s.hovered_style = h.then_some(i);
                                cx.notify()
                            }
                        }))
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(139.))
                                .child(
                                    img(spec.pages.clone())
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                )
                                .with_animation(
                                    ("specimen-lift", 2 * i + usize::from(hot)),
                                    motion(150),
                                    move |v, t| v.top(px(if hot { -3. * t } else { 0. })),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .child(title(&spec.title))
                                .when(active, |v| {
                                    v.child(Icon::new(IconName::Check).small().text_color(p.accent))
                                })
                                .when(configured, |v| v.child(detail(&t.theme_configured))),
                        )
                        .child(detail(&spec.description))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.export.theme = value.clone();
                            cx.notify()
                        }))
                }),
            ));
        let mut subs = vec![(t.scope_any.clone(), None, job.subscription.is_none())];
        subs.extend(
            e.subscriptions
                .iter()
                .enumerate()
                .map(|(i, sub)| (sub.name.clone(), Some(i), job.subscription == Some(i))),
        );
        let mut groups = vec![(t.scope_any.clone(), None, job.group.is_none())];
        groups.extend(
            e.groups
                .iter()
                .enumerate()
                .filter(|(_, g)| {
                    job.subscription
                        .is_none_or(|i| e.subscriptions[i].id == g.subscription)
                })
                .map(|(i, g)| {
                    (
                        format!("{} · {}", g.name, g.subscription),
                        Some(i),
                        job.group == Some(i),
                    )
                }),
        );
        right = right
            .child(title(&t.scope_title))
            .child(detail(&t.scope_note))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(picker(
                        Button::new("export-sub").label(job.subscription.map_or_else(
                            || t.scope_subscription.clone(),
                            |i| e.subscriptions[i].name.clone(),
                        )),
                        subs,
                        cx.processor(|s, v, _, cx| {
                            s.export.subscription = v;
                            s.export.group = None;
                            cx.notify();
                        }),
                    ))
                    .child(picker(
                        Button::new("export-group").label(job.group.map_or_else(
                            || t.scope_resource_group.clone(),
                            |i| e.groups[i].name.clone(),
                        )),
                        groups,
                        cx.processor(|s, v, _, cx| {
                            s.export.group = v;
                            cx.notify();
                        }),
                    ))
                    .when(job.preset != 3, |v| {
                        let sev = &w.common.severity;
                        let list = [&sev.high, &sev.medium, &sev.low, &sev.info];
                        let mut opts = vec![(t.scope_any.clone(), None, job.severity.is_none())];
                        opts.extend(
                            list.iter()
                                .enumerate()
                                .map(|(i, s)| (s.label.clone(), Some(i), job.severity == Some(i))),
                        );
                        v.child(picker(
                            Button::new("export-sev").label(job.severity.map_or_else(
                                || t.scope_severity.clone(),
                                |i| list[i].label.clone(),
                            )),
                            opts,
                            cx.processor(|s, v, _, cx| {
                                s.export.severity = v;
                                cx.notify();
                            }),
                        ))
                    }),
            );

        let settings = right;
        let snap = e.snapshot();
        let mut right = v_flex()
            .gap_3()
            .p_5()
            .child(title(&t.run_title))
            .when(e.path.is_none(), |v| {
                v.child(detail(&w.desktop.shell.preview_badge))
            })
            .child(pair(
                &t.snapshot,
                snap.id.chars().take(8).collect::<String>(),
                cx,
            ))
            .child(pair(
                &t.source,
                azdocs::labels::fill(&t.source_value, &[("status", &snap.status)]),
                cx,
            ))
            .child(pair(&t.deliverable, &preset.label, cx))
            .child(pair(&t.theme, style, cx))
            .child(pair(&t.format, formats[job.preset], cx))
            .when(e.path.is_some(), |v| {
                v.child(pair(&t.access, &t.access_value, cx))
            })
            .child(
                div()
                    .border_t_1()
                    .border_color(p.line)
                    .pt_3()
                    .child(title(&t.scope_title)),
            )
            .child(pair(
                &t.scope_subscription,
                job.subscription
                    .map_or(&t.scope_any, |i| &e.subscriptions[i].name),
                cx,
            ))
            .child(pair(
                &t.scope_resource_group,
                job.group.map_or(&t.scope_any, |i| &e.groups[i].name),
                cx,
            ))
            .when(job.preset != 3, |v| {
                let sev = &w.common.severity;
                v.child(pair(
                    &t.scope_severity,
                    job.severity.map_or(&t.scope_any, |i| {
                        &[&sev.high, &sev.medium, &sev.low, &sev.info][i].label
                    }),
                    cx,
                ))
            })
            .child(
                div()
                    .border_t_1()
                    .border_color(p.line)
                    .pt_3()
                    .child(title(&t.destination)),
            )
            .child(
                div().text_xs().child(
                    job.destination
                        .as_ref()
                        .map_or_else(|| t.not_selected.clone(), |v| v.display().to_string()),
                ),
            )
            .child(
                Button::new("folder")
                    .icon(Icon::new(IconName::FolderOpen))
                    .label(t.choose_folder.clone())
                    .on_click(cx.listener(|s, _, win, cx| s.choose(true, win, cx))),
            );
        if e.path.is_none() {
            right = right.child(
                primary("choose-source")
                    .label(w.desktop.shell.open_database.clone())
                    .on_click(|_, win, cx| win.dispatch_action(Box::new(OpenData), cx)),
            );
        } else {
            right = right.child(
                primary("generate")
                    .label(azdocs::labels::fill(
                        &t.run_action,
                        &[("preset", &preset.action)],
                    ))
                    .disabled(
                        self.running() || job.destination.is_none() || self.document.is_none(),
                    )
                    .on_click(cx.listener(|s, _, win, cx| {
                        let Some(doc) = s.document.clone() else {
                            return;
                        };
                        let job = s.export.clone();
                        let e = s.estate.clone();
                        s.files.clear();
                        s.run(
                            words(cx).desktop.exports.generating.clone(),
                            Job::Export,
                            win,
                            cx,
                            move |w, cancel, _| job.write(&e, &doc, &w, &cancel),
                        );
                    })),
            );
        }
        for (ix, path) in self.files.iter().enumerate() {
            let path = path.clone();
            right = right.child(
                Button::new(("file", ix))
                    .ghost()
                    .label(path.display().to_string())
                    .on_click(move |_, _, cx| cx.reveal_path(&path)),
            );
        }
        h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .bg(p.panel)
            .child(
                rail("export-presets", 0.23, 228., left)
                    .border_r_1()
                    .border_color(p.line),
            )
            .child(
                div()
                    .id(("export-settings", job.preset))
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scrollbar()
                    .child(reveal(("preset-enter", job.preset), settings)),
            )
            .child(
                rail("export-run", 0.245, 245., right)
                    .border_l_1()
                    .border_color(p.line),
            )
    }
    fn load_sites(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.estate.path.clone() else {
            return;
        };
        let snap = self.estate.snapshot().clone();
        self.preview = None;
        self.run(
            words(cx).common.websites.preparing.clone(),
            Job::Read,
            win,
            cx,
            move |_, _, _| {
                let store = Store::open_read_only(&path)?.with_tenant(Some(&snap.tenant));
                let captures = store.website_captures(&snap.id, false)?;
                let sites = store
                    .website_endpoints(&snap.id)?
                    .into_iter()
                    .map(|site| {
                        let url = site.url.unwrap_or(site.resource_name);
                        let prior = captures.iter().find(|c| c.url == url);
                        Site {
                            ready: site.status == azdocs::model::websites::EndpointStatus::Ready,
                            saved: prior.is_some_and(|c| c.captured_at.is_some()),
                            status: prior
                                .map(|c| {
                                    c.error
                                        .clone()
                                        .unwrap_or_else(|| c.status.as_str().to_owned())
                                })
                                .unwrap_or_else(|| site.status.as_str().to_owned()),
                            url,
                        }
                    })
                    .collect();
                Ok(Outcome::Sites(sites))
            },
        );
    }
    fn capture(
        &mut self,
        retry: bool,
        url: Option<String>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.estate.path.clone() else {
            return;
        };
        let id = self.estate.snapshot().id.clone();
        self.run(
            words(cx).common.websites.capture_preview.clone(),
            Job::Capture,
            win,
            cx,
            move |w, cancel, _| {
                let (message, status) = jobs::capture(&path, &id, retry, url, &cancel, &w)?;
                Ok(Outcome::Capture(message, status))
            },
        );
    }
    fn websites(&self, cx: &Context<Self>) -> Div {
        let t = &words(cx).common.websites;
        let mut view = v_flex().gap_3().child(t.detail.clone());
        if self.sites.is_empty() {
            return view.child(t.empty.clone());
        }
        view = view.child(
            h_flex()
                .gap_3()
                .child(
                    Button::new("all-sites")
                        .label(t.capture_all.clone())
                        .on_click(cx.listener(|s, _, win, cx| s.capture(false, None, win, cx))),
                )
                .child(
                    Button::new("retry-sites")
                        .label(t.retry_all.clone())
                        .on_click(cx.listener(|s, _, win, cx| s.capture(true, None, win, cx))),
                ),
        );
        if let Some(image) = &self.preview {
            view = view.child(
                img(image.clone())
                    .w_full()
                    .h(rems(19.))
                    .object_fit(ObjectFit::Contain),
            );
        }
        for (ix, site) in self.sites.iter().enumerate() {
            let url = site.url.clone();
            let name = url.clone();
            let save_url = url.clone();
            view = view.child(
                h_flex()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(site.url.clone()))
                            .child(div().text_xs().child(site.status.clone())),
                    )
                    .when(site.ready, |v| {
                        v.child(
                            Button::new(("capture", ix))
                                .label(t.capture.clone())
                                .on_click(cx.listener(move |s, _, win, cx| {
                                    s.capture(false, Some(url.clone()), win, cx)
                                })),
                        )
                    })
                    .when(site.saved, |v| {
                        v.child(Button::new(("view", ix)).label(t.view.clone()).on_click(
                            cx.listener(move |s, _, win, cx| {
                                let url = name.clone();
                                let e = s.estate.clone();
                                s.run(
                                    words(cx).common.websites.preview_loading.clone(),
                                    Job::Read,
                                    win,
                                    cx,
                                    move |w, _, _| Ok(Outcome::Preview(png(&e, &url, &w)?)),
                                );
                            }),
                        ))
                        .child(
                            Button::new(("save", ix))
                                .label(t.save.clone())
                                .on_click(cx.listener(move |s, _, win, cx| {
                                    let ask = cx.prompt_for_new_path(
                                        std::path::Path::new("."),
                                        Some("website.png"),
                                    );
                                    let e = s.estate.clone();
                                    let url = save_url.clone();
                                    cx.spawn_in(win, async move |this, cx| {
                                        if let Ok(Ok(Some(path))) = ask.await {
                                            let _ = this.update_in(cx, |s, win, cx| {
                                                s.run(
                                                    words(cx).common.websites.preparing.clone(),
                                                    Job::Save,
                                                    win,
                                                    cx,
                                                    move |w, _, _| {
                                                        std::fs::write(path, png(&e, &url, &w)?)?;
                                                        Ok(Outcome::Message(
                                                            w.common.websites.saved.clone(),
                                                        ))
                                                    },
                                                )
                                            });
                                        }
                                    })
                                    .detach();
                                })),
                        )
                    }),
            );
        }
        view
    }
}
fn png(e: &Estate, url: &str, w: &Labels) -> anyhow::Result<Vec<u8>> {
    let msg = &w.common.websites.no_image;
    Store::open_read_only(e.path.as_ref().context(msg.clone())?)?
        .with_tenant(Some(&e.snapshot().tenant))
        .website_png(&e.snapshot().id, url)?
        .context(msg.clone())
}
impl Render for Tools {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mut view = v_flex()
            .flex_1()
            .min_w_0()
            .child(if self.route == Route::Exports {
                self.exports(cx)
            } else {
                self.settings(cx)
            });
        if !self.feedback.is_empty() {
            view = view.child(
                h_flex()
                    .gap_3()
                    .border_t_1()
                    .border_color(p.border)
                    .bg(p.panel)
                    .p_3()
                    .child(
                        div()
                            .flex_1()
                            .text_color(if self.error { p.danger } else { p.secondary })
                            .child(self.feedback.clone()),
                    ),
            );
        }
        view
    }
}
