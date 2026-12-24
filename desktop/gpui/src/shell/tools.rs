mod about;
mod activities;
mod jobs;
pub(super) use activities::ActivityBar;
use activities::Job;
pub(crate) use activities::{has_active_job, has_unsaved_settings};
mod settings;
mod specimen;
use super::*;
use anyhow::Context as _;
use azdocs::cli::{ReportFormat, SeverityArg};
use azdocs::{
    collect::CancelToken,
    config::{ConfigDocument, SettingsValues},
    store::Store,
};
use gpui_kit::component::{
    Disableable,
    checkbox::Checkbox,
    input::Input,
    slider::{SliderEvent, SliderState},
};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Copy, Clone, PartialEq, Eq, Default)]
enum Preset {
    #[default]
    Assessment,
    Word,
    Data,
    Diagram,
}

impl Preset {
    const ALL: [Self; 4] = [Self::Assessment, Self::Word, Self::Data, Self::Diagram];

    fn id(self) -> &'static str {
        match self {
            Self::Assessment => "field-report",
            Self::Word => "word-report",
            Self::Data => "data-workbook",
            Self::Diagram => "diagram-workbook",
        }
    }

    fn report(self) -> Option<ReportFormat> {
        match self {
            Self::Assessment => Some(ReportFormat::Pdf),
            Self::Word => Some(ReportFormat::Docx),
            Self::Data => Some(ReportFormat::Xlsx),
            Self::Diagram => None,
        }
    }

    fn labels(self, w: &Labels) -> &azdocs::labels::ExportPresetLabels {
        &w.desktop.exports.presets[self.id()]
    }

    fn supports_reference(self) -> bool {
        matches!(self, Self::Assessment | Self::Word)
    }
}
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
    Shortcuts,
    Diagnostics,
    About,
}

pub(super) struct Tools {
    estate: Arc<Estate>,
    owner: WeakEntity<Shell>,
    route: Route,
    pane: Pane,
    export: jobs::Export,
    themes: Vec<specimen::Specimen>,
    configured: String,
    document: Option<Arc<ConfigDocument>>,
    tenant: Option<String>,
    inputs: BTreeMap<&'static str, Entity<InputState>>,
    adding: bool,
    removing: bool,
    use_environment: bool,
    make_default: bool,
    scope_open: bool,
    branding_open: bool,
    advanced_open: bool,
    input_events: Vec<Subscription>,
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
    pub(super) glass: Entity<SliderState>,
    _glass_events: [Subscription; 2],
    _updates: Subscription,
}
impl Tools {
    pub(super) fn new(
        estate: Arc<Estate>,
        owner: WeakEntity<Shell>,
        activity: Entity<ActivityBar>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let glass = cx.new(|cx| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(5.)
                .default_value(GlassOpacity::percent(cx))
        });
        let glass_events = [
            cx.subscribe(&glass, |_, _, event, cx| match event {
                SliderEvent::Change(v) => {
                    cx.set_global(GlassOpacity(Some(v.end().round() as u8)));
                }
                SliderEvent::Release(_) => Shell::remember_glass(cx),
            }),
            // Another window may have moved it.
            cx.observe_global_in::<GlassOpacity>(win, |s, win, cx| {
                let level = GlassOpacity::percent(cx);
                if s.glass.read(cx).value().end() != level {
                    s.glass.update(cx, |v, cx| v.set_value(level, win, cx));
                }
                cx.notify();
            }),
        ];
        Self {
            estate,
            owner,
            route: Route::Settings,
            pane: Pane::Appearance,
            export: jobs::Export::default(),
            themes: vec![],
            configured: String::new(),
            document: None,
            tenant: None,
            inputs: BTreeMap::new(),
            adding: false,
            removing: false,
            use_environment: false,
            make_default: false,
            scope_open: false,
            branding_open: false,
            advanced_open: false,
            input_events: vec![],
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
            glass,
            _glass_events: glass_events,
            _updates: cx.observe(&Updates::shared(cx), |_, _, cx| cx.notify()),
        }
    }
    pub(super) fn blocks_close(&self, cx: &mut App) -> bool {
        self.activity.update(cx, |bar, cx| bar.warn_if_running(cx))
    }
    pub(super) fn running(&self) -> bool {
        self.busy.is_some()
    }
    pub(super) fn set_export_scope(&mut self, scope: explorer::Scope) {
        let (sub, group) = match scope {
            explorer::Scope::All => (None, None),
            explorer::Scope::Subscription(i) => (Some(i), None),
            explorer::Scope::Group(i) => (
                self.estate
                    .subscriptions
                    .iter()
                    .position(|v| v.id == self.estate.groups[i].subscription),
                Some(i),
            ),
        };
        self.export.subscription = sub;
        self.export.group = group;
    }
    pub(super) fn activate(&mut self, route: Route, win: &mut Window, cx: &mut Context<Self>) {
        self.route = route;
        if self.document.is_none() && !self.running() {
            self.load(None, win, cx);
        }
        let pane = match route {
            Route::Collect => Pane::Collection,
            Route::Websites => Pane::Websites,
            Route::Settings if matches!(self.pane, Pane::Collection | Pane::Websites) => {
                Pane::Appearance
            }
            Route::Settings => {
                // Coming back is the answer to the question about unsaved changes.
                self.pending = None;
                self.pane
            }
            _ => self.pane,
        };
        if self.pane != pane {
            self.request(settings::Pending::Pane(pane), win, cx);
        }
        cx.notify();
    }
    /// Another view of the same tools. Deferred, because the shell calls back here.
    fn go(&self, route: Route, pane: Option<Pane>, win: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        let tools = cx.weak_entity();
        win.defer(cx, move |win, cx| {
            let _ = owner.update(cx, |s, cx| s.show(route, win, cx));
            if let Some(pane) = pane {
                let _ = tools.update(cx, |t, cx| {
                    t.request(settings::Pending::Pane(pane), win, cx);
                });
            }
        });
    }
    pub(super) fn start_setup(&mut self) {
        self.pane = Pane::Connection;
    }
    pub(super) fn shows_about(&self) -> bool {
        self.pane == Pane::About
    }
    pub(super) fn show_about(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.pane != Pane::About {
            self.request(settings::Pending::Pane(Pane::About), win, cx);
        }
    }
    pub(super) fn tenants(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if self.pane != Pane::Connection {
            self.request(settings::Pending::Pane(Pane::Connection), win, cx);
        }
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
        let job = cx.background_spawn(async move {
            let work = move || op(w, cancel, sender);
            // The simulated window in tests allows progress from one thread only.
            if cfg!(test) {
                work()
            } else {
                crate::work::deep(work)
            }
        });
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
                        // Keep the profile just edited, even when another tenant owns the open snapshot.
                        let edited = (kind == Job::Save && s.pane == Pane::Connection)
                            .then(|| {
                                s.inputs
                                    .get("reference")
                                    .map(|i| i.read(cx).value().trim().to_owned())
                            })
                            .flatten()
                            .filter(|key| doc.values.tenants.contains_key(key));
                        s.tenant = edited
                            .or_else(|| {
                                doc.values
                                    .tenants
                                    .iter()
                                    .find(|(_, p)| {
                                        p.tenant_id
                                            .eq_ignore_ascii_case(&s.estate.snapshot().tenant)
                                    })
                                    .map(|(k, _)| k.clone())
                            })
                            .or_else(|| doc.values.default_tenant.clone())
                            .or_else(|| doc.values.tenants.keys().next().cloned());
                        s.document = Some(doc);
                        s.adding = false;
                        s.removing = false;
                        s.populate(win, cx);
                        if s.pane == Pane::Websites {
                            s.load_sites(win, cx);
                        } else if kind == Job::Save {
                            s.feedback = words(cx).desktop.settings.editor["saved"].clone();
                        }
                    }
                    Ok(Outcome::Message(msg)) => s.feedback = msg,
                    Ok(Outcome::Stopped(_)) => {}
                    Ok(Outcome::Files(paths)) => s.files = paths,
                    Ok(Outcome::Collected(source, notice, _)) => {
                        if s.pane != Pane::Collection
                            || s.dirty(cx)
                            || s.owner
                                .upgrade()
                                .is_none_or(|owner| owner.read(cx).route != Route::Collect)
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
                } else if path.is_none() {
                    crate::data::load_config()?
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
        let preset = job.preset.labels(w);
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
        // The chosen card has a ring; the others keep the same room for one.
        let option_card = |id: ElementId, active: bool| {
            card_button(id, cx)
                .h_auto()
                .p_3()
                .toggled(active)
                .border(px(2.5))
                .border_color(if active { p.fill } else { p.edge })
        };
        let preset_card = |item: Preset| {
            let id = item.id();
            let opt = item.labels(w);
            let active = item == job.preset;
            option_card(id.into(), active)
                .flex_1()
                .min_w_0()
                .accessibility_label(opt.label.clone())
                .child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            Icon::new(match item {
                                Preset::Data => IconName::Database,
                                Preset::Diagram => IconName::Network,
                                _ => IconName::File,
                            })
                            .text_color(if active {
                                p.accent
                            } else {
                                p.secondary
                            }),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .child(title(&opt.label).truncate())
                                .child(detail(&w.gpui.export_extensions[id])),
                        ),
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.export.preset = item;
                    cx.notify()
                }))
        };
        let mut left = h_flex().gap_3().items_stretch();
        for item in Preset::ALL {
            left = left.child(preset_card(item));
        }
        let name = job.theme.as_deref().unwrap_or(&self.configured);
        let mut settings = v_flex()
            .w_full()
            .max_w(px(760.))
            .mx_auto()
            .gap_5()
            .px_5()
            .py_5()
            .child(titled(
                &t.choose_title,
                None,
                v_flex()
                    .gap_2()
                    .child(left)
                    .child(detail(&preset.detail).px_3()),
                cx,
            ));
        if job.preset.supports_reference() {
            settings = settings.child(
                group(cx).py_2p5().child(
                    Checkbox::new("reference")
                        .checked(job.reference)
                        .label(t.include_reference.clone())
                        .tooltip(t.reference_detail.clone())
                        .on_change(cx.listener(|s, checked, _, cx| {
                            s.export.reference = *checked;
                            cx.notify()
                        })),
                ),
            );
        }
        if job.preset.supports_reference() {
            let styles =
                h_flex()
                    .items_stretch()
                    .gap_3()
                    .children(self.themes.iter().enumerate().map(|(i, spec)| {
                        let active = spec.name == name;
                        let configured = spec.name == self.configured;
                        let value = (!configured).then(|| spec.name.clone());
                        option_card(("export-style", i).into(), active)
                            .accessibility_label(spec.title.clone())
                            .flex_1()
                            .min_w_0()
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(
                                        img(spec.pages.clone())
                                            .w_full()
                                            .h_32()
                                            .object_fit(ObjectFit::Contain),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .flex_wrap()
                                            .child(title(&spec.title))
                                            .when(active, |v| {
                                                v.child(
                                                    Icon::new(IconName::Check)
                                                        .small()
                                                        .text_color(p.accent),
                                                )
                                            })
                                            .when(configured, |v| {
                                                v.child(detail(&t.theme_configured))
                                            }),
                                    )
                                    .child(detail(&spec.description)),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.export.theme = value.clone();
                                cx.notify()
                            }))
                    }));
            settings = settings.child(titled(
                &t.theme_title,
                None,
                v_flex()
                    .gap_2()
                    .child(styles)
                    .child(detail(&t.theme_detail).px_3()),
                cx,
            ));
        }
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
                        if job.subscription.is_some() {
                            g.name.clone()
                        } else {
                            let name = e
                                .subscriptions
                                .iter()
                                .find(|sub| sub.id == g.subscription)
                                .map_or(&g.subscription, |sub| &sub.name);
                            format!("{} · {}", g.name, name)
                        },
                        Some(i),
                        job.group == Some(i),
                    )
                }),
        );
        let has_scope = job.subscription.is_some() || job.group.is_some() || job.severity.is_some();
        let scope = group(cx)
            .py_3()
            .gap_2p5()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(picker(
                        plain("export-sub").label(job.subscription.map_or_else(
                            || t.scope_subscription.clone(),
                            |i| format!("{}: {}", t.scope_subscription, e.subscriptions[i].name),
                        )),
                        subs,
                        cx.processor(|s, v, _, cx| {
                            s.export.subscription = v;
                            s.export.group = None;
                            cx.notify();
                        }),
                    ))
                    .child(picker(
                        plain("export-group").label(job.group.map_or_else(
                            || t.scope_resource_group.clone(),
                            |i| format!("{}: {}", t.scope_resource_group, e.groups[i].name),
                        )),
                        groups,
                        cx.processor(|s, v, _, cx| {
                            s.export.group = v;
                            if let Some(group) = v {
                                s.set_export_scope(explorer::Scope::Group(group));
                            }
                            cx.notify();
                        }),
                    ))
                    .when(job.preset.report().is_some(), |v| {
                        let sev = &w.common.severity;
                        let level = |value: SeverityArg| {
                            sev.get(azdocs::model::Severity::from(value).as_str())
                                .label
                                .clone()
                        };
                        let mut opts = vec![(t.scope_any.clone(), None, job.severity.is_none())];
                        opts.extend(
                            [
                                SeverityArg::High,
                                SeverityArg::Medium,
                                SeverityArg::Low,
                                SeverityArg::Info,
                            ]
                            .into_iter()
                            .map(|v| (level(v), Some(v), job.severity == Some(v))),
                        );
                        v.child(picker(
                            plain("export-sev").label(job.severity.map_or_else(
                                || t.scope_severity.clone(),
                                |v| format!("{}: {}", t.scope_severity, level(v)),
                            )),
                            opts,
                            cx.processor(|s, v, _, cx| {
                                s.export.severity = v;
                                cx.notify();
                            }),
                        ))
                    })
                    .when(has_scope, |row| {
                        row.child(
                            Button::new("export-reset-scope")
                                .ghost()
                                .label(t.scope_reset.clone())
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.export.subscription = None;
                                    s.export.group = None;
                                    s.export.severity = None;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(detail(&t.scope_note))
            .child(detail(&w.gpui.export_scope_hint));
        settings = settings.child(titled(&t.scope_title, None, scope, cx));

        let mut footer =
            v_flex()
                .w_full()
                .max_w(px(760.))
                .mx_auto()
                .gap_2()
                .px_5()
                .py_3()
                .when(e.path.is_none(), |v| {
                    v.child(detail(&w.gpui.export_requires_database))
                })
                .child(
                    h_flex()
                        .gap_2()
                        .child(title(&t.destination))
                        .child(div().flex_1().min_w_0().truncate().text_xs().child(
                            job.destination.as_ref().map_or_else(
                                || t.not_selected.clone(),
                                |v| v.display().to_string(),
                            ),
                        ))
                        .child(
                            plain("folder")
                                .disabled(e.path.is_none())
                                .icon(Icon::new(IconName::FolderOpen).small())
                                .label(t.choose_folder.clone())
                                .on_click(cx.listener(|s, _, win, cx| s.choose(true, win, cx))),
                        ),
                );
        let mut actions = h_flex().gap_2().child(
            div().flex_1().min_w_0().truncate().child(
                [
                    job.subscription
                        .map(|s| e.subscriptions[s].name.clone())
                        .unwrap_or_else(|| w.desktop.estate.entire_estate.clone()),
                    job.group
                        .map(|i| e.groups[i].name.clone())
                        .unwrap_or_default(),
                ]
                .into_iter()
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
                .join(" / "),
            ),
        );
        if e.path.is_none() {
            actions = actions.child(
                primary("choose-source")
                    .label(w.desktop.shell.open_database.clone())
                    .on_click(|_, win, cx| win.dispatch_action(Box::new(OpenData), cx)),
            );
        } else {
            actions = actions.child(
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
        footer = footer.child(actions);
        for (ix, path) in self.files.iter().enumerate() {
            let path = path.clone();
            footer = footer.child(
                Button::new(("file", ix))
                    .ghost()
                    .label(path.display().to_string())
                    .on_click(move |_, _, cx| cx.reveal_path(&path)),
            );
        }
        v_flex().flex_1().min_h_0().bg(p.canvas).child(
            v_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id(("export-settings", job.preset as usize))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .child(settings),
                )
                // Only a long list of files needs its own scroll area, which always takes
                // the height it is allowed.
                .child(div().flex_none().h(HAIR).bg(p.line))
                .child(if self.files.len() > 3 {
                    div()
                        .max_h(relative(0.4))
                        .id("export-footer")
                        .overflow_y_scrollbar()
                        .child(footer)
                        .into_any_element()
                } else {
                    footer.flex_none().into_any_element()
                }),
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
        let quiet = palette(cx).secondary;
        let mut view = v_flex()
            .gap_4()
            .child(div().text_color(quiet).child(t.detail.clone()));
        if self.sites.is_empty() {
            return if self.running() {
                view
            } else {
                view.child(group(cx).py_2p5().child(t.empty.clone()))
            };
        }
        view = view.child(
            h_flex()
                .gap_3()
                .child(
                    plain("all-sites")
                        .disabled(self.running() || !self.sites.iter().any(|site| site.ready))
                        .label(t.capture_all.clone())
                        .on_click(cx.listener(|s, _, win, cx| s.capture(false, None, win, cx))),
                )
                .child(
                    plain("retry-sites")
                        .disabled(self.running())
                        .label(t.retry_all.clone())
                        .on_click(cx.listener(|s, _, win, cx| s.capture(true, None, win, cx))),
                ),
        );
        if let Some(image) = &self.preview {
            view = view.child(
                group(cx)
                    .py_2()
                    .gap_1()
                    .child(
                        Button::new("close-preview")
                            .self_end()
                            .small()
                            .ghost()
                            .label(t.close.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.preview = None;
                                cx.notify()
                            })),
                    )
                    .child(
                        img(image.clone())
                            .w_full()
                            .h(rems(19.))
                            .object_fit(ObjectFit::Contain),
                    ),
            );
        }
        let sites = self.sites.iter().enumerate().map(|(ix, site)| {
            let url = site.url.clone();
            let name = url.clone();
            let save_url = url.clone();
            h_flex()
                .gap_2()
                .py_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(site.url.clone()))
                        .child(caption(&site.status, cx)),
                )
                .when(site.ready, |v| {
                    v.child(
                        plain(("capture", ix))
                            .disabled(self.running())
                            .tooltip(site.url.clone())
                            .label(if site.saved {
                                t.refresh.clone()
                            } else {
                                t.capture.clone()
                            })
                            .on_click(cx.listener(move |s, _, win, cx| {
                                s.capture(false, Some(url.clone()), win, cx)
                            })),
                    )
                })
                .when(site.saved, |v| {
                    v.child(
                        plain(("view", ix))
                            .label(t.view.clone())
                            .on_click(cx.listener(move |s, _, win, cx| {
                                let url = name.clone();
                                let e = s.estate.clone();
                                s.run(
                                    words(cx).common.websites.preview_loading.clone(),
                                    Job::Read,
                                    win,
                                    cx,
                                    move |w, _, _| Ok(Outcome::Preview(png(&e, &url, &w)?)),
                                );
                            })),
                    )
                    .child(
                        plain(("save", ix))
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
                })
                .into_any_element()
        });
        view.child(group(cx).child(rows(sites, (0., 0.), cx)))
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
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mut view =
            v_flex()
                .min_h_0()
                .flex_1()
                .min_w_0()
                .child(if self.route == Route::Exports {
                    self.exports(cx)
                } else {
                    self.settings(win, cx)
                });
        if !self.feedback.is_empty() {
            view = view.child(
                h_flex()
                    .gap_3()
                    .border_t(HAIR)
                    .border_color(p.line)
                    .bg(p.canvas)
                    .px_5()
                    .py_2()
                    .max_h(rems(7.))
                    .child(
                        div()
                            .id("settings-feedback")
                            .overflow_y_scrollbar()
                            .flex_1()
                            .text_color(if self.error {
                                p.danger_text
                            } else {
                                p.secondary
                            })
                            .child(self.feedback.clone()),
                    ),
            );
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use crate::shell::{Route, tests::go};
    use gpui_kit::AppContext;
    #[gpui_kit::test]
    fn unit_export_uses_group_and_subscription_without_copying_list_search(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::test::TestWindowExt;
        let (window, shell) = crate::shell::tests::open(cx, 960.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, Route::Estate, win, cx);
            let ws = shell.read(cx).workspace.as_ref().unwrap();
            let (ix, group) = ws
                .estate
                .groups
                .iter()
                .enumerate()
                .find(|(_, g)| g.name == "rg-app")
                .unwrap();
            let subscription = ws
                .estate
                .subscriptions
                .iter()
                .position(|s| s.id == group.subscription);
            let tools = ws.tools.clone();
            ws.explorer.clone().update(cx, |e, cx| e.group(ix, win, cx));
            win.render_frame(cx);
            win.click("local-search", cx);
            win.input("storage", cx);
            go(&shell, Route::Exports, win, cx);
            assert_eq!(tools.read(cx).export.subscription, subscription);
            assert_eq!(tools.read(cx).export.group, Some(ix));
            assert!(win.find("folder").visible());
            win.click("history-back", cx);
            assert_eq!(win.find("local-search").value(), Some("storage"));
        })
        .unwrap();
    }
}
