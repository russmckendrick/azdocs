mod about;
mod activities;
mod jobs;
pub(super) use activities::ActivityBar;
use activities::Job;
pub(crate) use activities::{has_active_job, has_unsaved_settings};
mod covers;
mod publish;
mod settings;
use super::*;
use anyhow::Context as _;
use azdocs::cli::{PrintedReport, ReportFormat, SeverityArg};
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

#[derive(Copy, Clone, PartialEq, Eq, Hash, Default)]
enum Preset {
    #[default]
    Full,
    Infrastructure,
    Findings,
    Data,
    Diagram,
}

impl Preset {
    const REPORTS: [Self; 3] = [Self::Full, Self::Infrastructure, Self::Findings];
    const WORKBOOKS: [Self; 2] = [Self::Data, Self::Diagram];

    fn id(self) -> &'static str {
        match self {
            Self::Full => "full-report",
            Self::Infrastructure => "infrastructure-report",
            Self::Findings => "findings-report",
            Self::Data => "data-workbook",
            Self::Diagram => "diagram-workbook",
        }
    }

    /// Which report it prints. A workbook is not a report.
    fn report(self) -> Option<PrintedReport> {
        match self {
            Self::Full => Some(PrintedReport::Full),
            Self::Infrastructure => Some(PrintedReport::Infrastructure),
            Self::Findings => Some(PrintedReport::Findings),
            Self::Data | Self::Diagram => None,
        }
    }

    fn labels(self, w: &Labels) -> &azdocs::labels::ExportPresetLabels {
        &w.desktop.exports.presets[self.id()]
    }

    fn icon(self) -> IconName {
        match self {
            Self::Full => IconName::File,
            Self::Infrastructure => IconName::Layers,
            Self::Findings => IconName::TriangleAlert,
            Self::Data => IconName::Database,
            Self::Diagram => IconName::Network,
        }
    }
}

/// What a report is written as.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Default)]
enum Paper {
    #[default]
    Pdf,
    Word,
    PowerPoint,
}

impl Paper {
    const ALL: [Self; 3] = [Self::Pdf, Self::Word, Self::PowerPoint];

    fn id(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Word => "word",
            Self::PowerPoint => "powerpoint",
        }
    }

    fn format(self) -> ReportFormat {
        match self {
            Self::Pdf => ReportFormat::Pdf,
            Self::Word => ReportFormat::Docx,
            Self::PowerPoint => ReportFormat::Pptx,
        }
    }

    /// Slides are a summary whatever is asked for.
    fn holds_everything(self) -> bool {
        self != Self::PowerPoint
    }

    fn labels(self, w: &Labels) -> &azdocs::labels::ExportFormatLabels {
        &w.desktop.exports.formats[self.id()]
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
    themes: Vec<covers::Style>,
    pictures: covers::Pictures,
    drawing: Option<Task<()>>,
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
            pictures: covers::Pictures::new(),
            drawing: None,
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
        self.draw(cx);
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
    /// Pick a configuration file to load.
    fn choose(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.prompt_for_paths(PathPromptOptions {
            directories: false,
            files: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(win, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = ask.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update_in(cx, |s, win, cx| {
                    s.request(settings::Pending::Load(path), win, cx);
                });
            }
        })
        .detach();
    }

    fn load_sites(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        let estate = self.estate.clone();
        self.preview = None;
        self.run(
            words(cx).common.websites.preparing.clone(),
            Job::Read,
            win,
            cx,
            move |_, _, _| Ok(Outcome::Sites(sites(&estate)?)),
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
                        .disabled(self.running() || self.estate.path.is_none())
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

/// The snapshot's web addresses, and what is known of each.
fn sites(e: &Estate) -> anyhow::Result<Vec<Site>> {
    let snap = e.snapshot();
    let store = Store::open_read_only(&e.database)?.with_tenant(Some(&snap.tenant));
    let captures = store.website_captures(&snap.id, false)?;
    Ok(store
        .website_endpoints(&snap.id)?
        .into_iter()
        .map(|site| {
            let url = site.url.unwrap_or(site.resource_name);
            let prior = captures.iter().find(|c| c.url == url);
            Site {
                // The sample's addresses are made up, so whoever has one of
                // them is a stranger.
                ready: e.path.is_some()
                    && site.status == azdocs::model::websites::EndpointStatus::Ready,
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
        .collect())
}

#[cfg(test)]
mod tests {
    use crate::shell::{Route, tests::go};
    use gpui_kit::AppContext;

    #[test]
    fn unit_sample_sites_are_listed_but_cannot_be_captured() {
        use crate::data::{Estate, Source};
        let labels = azdocs::labels::Labels::builtin().unwrap();
        let sample = Estate::load(Source::default(), &labels).unwrap();
        let listed = super::sites(&sample).unwrap();
        assert!(!listed.is_empty());
        assert!(listed.iter().all(|site| !site.ready));

        // The same database, opened as somebody's own.
        let source = Source {
            path: Some(sample.database.clone()),
            snapshot: None,
        };
        let theirs = Estate::load(source, &labels).unwrap();
        assert!(super::sites(&theirs).unwrap().iter().any(|site| site.ready));
    }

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
