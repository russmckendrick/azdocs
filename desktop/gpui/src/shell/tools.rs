mod about;
mod activities;
mod collect;
mod jobs;
pub(super) use activities::ActivityBar;
use activities::Job;
pub(crate) use activities::{has_active_job, has_unsaved_settings};
mod covers;
mod gallery;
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
type Progress = async_channel::Sender<collect::Step>;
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
    Sites(Vec<gallery::Site>),
    Capture(String, Completion),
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
    /// How finely the pictures are drawn, for the size they are shown at.
    detail: u8,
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
    sites: Vec<gallery::Site>,
    /// The address that is picked in the gallery.
    site: Option<String>,
    thumbnails: gallery::Thumbnails,
    shrinking: Option<Task<()>>,
    full: Option<gallery::Full>,
    auto_capture: bool,
    /// The queries of a collection by category.
    plan: Vec<(String, usize)>,
    /// The collection that is running.
    live: Option<collect::Live>,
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
            detail: 1,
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
            site: None,
            thumbnails: Default::default(),
            shrinking: None,
            full: None,
            auto_capture: false,
            plan: vec![],
            live: None,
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
        if route == Route::Collect && self.plan.is_empty() {
            self.plan = collect::plan();
        }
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
        if kind == Job::Collection {
            self.watch(cx);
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
                        if let (Some(at), Some(live)) = (msg.collecting, &mut s.live) {
                            live.at = at;
                            cx.notify();
                        }
                        s.activity.update(cx, |bar, cx| bar.progress(msg.text, cx));
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = job.await;
            let _ = this.update_in(cx, |s, win, cx| {
                s.busy = None;
                s.live = None;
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
                    Ok(Outcome::Sites(sites)) => s.hang(sites, cx),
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
}

impl Render for Tools {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mut view = v_flex()
            .min_h_0()
            .flex_1()
            .min_w_0()
            .child(match self.route {
                Route::Exports => {
                    self.sharpen(win, cx);
                    self.exports(win, cx)
                }
                // Unsaved settings come first, and ask there what to do.
                Route::Collect if self.pane == Pane::Collection => self.collection(win, cx),
                Route::Websites if self.pane == Pane::Websites => self.websites(win, cx),
                _ => self.settings(win, cx),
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

    #[test]
    fn unit_sample_sites_are_listed_but_cannot_be_captured() {
        use crate::data::{Estate, Source};
        let labels = azdocs::labels::Labels::builtin().unwrap();
        let sample = Estate::load(Source::default(), &labels).unwrap();
        let listed = super::gallery::sites(&sample).unwrap();
        assert!(!listed.is_empty());
        assert!(listed.iter().all(|site| !site.ready));

        // The same database, opened as somebody's own.
        let source = Source {
            path: Some(sample.database.clone()),
            snapshot: None,
        };
        let theirs = Estate::load(source, &labels).unwrap();
        assert!(
            super::gallery::sites(&theirs)
                .unwrap()
                .iter()
                .any(|site| site.ready)
        );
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
