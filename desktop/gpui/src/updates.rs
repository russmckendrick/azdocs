//! Where an update has got to, for every window that shows it.
//!
//! The app looks a few seconds after it opens and once a day after that, unless
//! that is turned off, and says so once if there is a new version. Nothing is
//! downloaded until someone asks for it.
use crate::theme::words;
use azdocs::{
    labels::fill,
    update::{self, Install, RELEASES, Release, UPGRADE, Updater, Version},
};
use gpui_kit::*;
use std::time::Duration;

/// Not at once, so it does not slow down opening.
const FIRST: Duration = Duration::from_secs(8);
const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
/// A change smaller than this is not worth drawing.
const STEP: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Phase {
    Idle,
    Checking,
    Latest,
    Available(Release),
    /// With the bytes that have come so far.
    Downloading(Release, u64),
    Installing(Release),
    /// In place. A restart opens it.
    Ready(Release),
    /// The release that could not be installed, or none when looking failed.
    Failed(Option<Release>, String),
}

impl Phase {
    pub(crate) fn busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading(..) | Self::Installing(_)
        )
    }

    /// Whether there is something for the person to do.
    pub(crate) fn waiting(&self) -> bool {
        matches!(
            self,
            Self::Available(_) | Self::Ready(_) | Self::Failed(Some(_), _)
        )
    }

    /// How much of the download has come, once its size is known.
    pub(crate) fn part(&self) -> Option<f32> {
        match self {
            Self::Downloading(r, got) if r.size > 0 => Some((*got as f32 / r.size as f32).min(1.)),
            _ => None,
        }
    }

    pub(crate) fn text(&self, cx: &App) -> String {
        let t = &words(cx).gpui.updates;
        let version = |text: &str, r: &Release| fill(text, &[("version", &r.version)]);
        match self {
            Self::Idle => t.idle.clone(),
            Self::Checking => t.checking.clone(),
            Self::Latest => t.latest.clone(),
            Self::Available(r) => version(&t.available, r),
            Self::Downloading(r, got) => {
                let amount = match self.part() {
                    Some(part) => fill(
                        &words(cx).gpui.percent,
                        &[("value", &(part * 100.).floor())],
                    ),
                    None => fill(&t.megabytes, &[("size", &(got / 1_000_000))]),
                };
                fill(
                    &t.downloading,
                    &[("version", &r.version), ("size", &amount)],
                )
            }
            Self::Installing(r) => version(&t.installing, r),
            Self::Ready(r) => version(&t.ready, r),
            Self::Failed(None, why) => fill(&t.check_failed, &[("reason", why)]),
            Self::Failed(Some(r), why) => fill(
                &t.install_failed,
                &[("version", &r.version), ("reason", why)],
            ),
        }
    }
}

/// Something to say above the workspace of every window.
pub(crate) struct Notice(pub String);

pub(crate) struct Updates {
    pub install: Install,
    pub phase: Phase,
    /// Whether to look without being asked.
    pub automatic: bool,
}

impl EventEmitter<Notice> for Updates {}

struct Shared(Entity<Updates>);
impl Global for Shared {}

impl Updates {
    pub(crate) fn create(cx: &mut App) {
        let updates = cx.new(|_| Self {
            install: Install::find(),
            phase: Phase::Idle,
            automatic: true,
        });
        cx.set_global(Shared(updates));
    }

    pub(crate) fn shared(cx: &App) -> Entity<Self> {
        cx.global::<Shared>().0.clone()
    }

    /// Look now and then, for as long as the app is open.
    pub(crate) fn start(automatic: bool, cx: &mut App) {
        let updates = Self::shared(cx);
        updates.update(cx, |s, _| s.automatic = automatic);
        if !updates.read(cx).install.can_check() {
            return;
        }
        cx.spawn(async move |cx| {
            let mut wait = FIRST;
            loop {
                cx.background_executor().timer(wait).await;
                wait = DAILY;
                updates.update(cx, |s, cx| {
                    let idle = matches!(
                        s.phase,
                        Phase::Idle | Phase::Latest | Phase::Failed(None, _)
                    );
                    if idle && s.automatic {
                        s.look(false, cx);
                    }
                });
            }
        })
        .detach();
    }

    /// Ask GitHub. An answer nobody `asked` for is only worth saying if there is
    /// something new.
    pub(crate) fn look(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.phase.busy() || matches!(self.phase, Phase::Ready(_)) || !self.install.can_check() {
            return;
        }
        self.phase = Phase::Checking;
        cx.notify();
        let work = cx.background_spawn(async {
            crate::work::deep(|| {
                online(async { Ok(Updater::new()?.check(Version::current()).await?) })
            })
        });
        cx.spawn(async move |this, cx| {
            let answer = work.await;
            let _ = this.update(cx, |s, cx| s.answered(answer, asked, cx));
        })
        .detach();
    }

    fn answered(
        &mut self,
        answer: anyhow::Result<Option<Release>>,
        asked: bool,
        cx: &mut Context<Self>,
    ) {
        self.phase = match answer {
            Ok(Some(release)) => {
                if !asked {
                    let text = &words(cx).gpui.updates.found;
                    cx.emit(Notice(fill(text, &[("version", &release.version)])));
                }
                Phase::Available(release)
            }
            Ok(None) => Phase::Latest,
            // It looks again tomorrow, so this is not worth a message.
            Err(error) => Phase::Failed(None, error.to_string()),
        };
        cx.notify();
    }

    /// The name of whatever comes next, if there is anything.
    pub(crate) fn next<'a>(&self, cx: &'a App) -> Option<&'a str> {
        let t = &words(cx).gpui.updates;
        match (&self.phase, &self.install) {
            (Phase::Available(_), Install::Homebrew) => Some(&t.copy_command),
            (Phase::Available(_), Install::Package) => Some(&t.open_download),
            (Phase::Available(_), Install::Direct(_)) => Some(&t.install),
            (Phase::Failed(Some(_), _), _) => Some(&t.again),
            (Phase::Ready(_), _) => Some(&t.restart),
            _ => None,
        }
    }

    /// Do it: copy the command, open the page, fetch and install, or restart.
    pub(crate) fn go_on(&mut self, cx: &mut Context<Self>) {
        match (&self.phase, &self.install) {
            (Phase::Ready(_), Install::Direct(bundle)) => {
                let bundle = bundle.clone();
                cx.defer(move |cx| restart(bundle, cx));
            }
            (Phase::Available(r) | Phase::Failed(Some(r), _), Install::Direct(_)) => {
                let release = r.clone();
                self.fetch(release, cx);
            }
            (Phase::Available(_), Install::Homebrew) => {
                cx.write_to_clipboard(ClipboardItem::new_string(UPGRADE.to_owned()));
            }
            (Phase::Available(_), Install::Package) => cx.open_url(&self.page()),
            _ => {}
        }
    }

    pub(crate) fn page(&self) -> String {
        match &self.phase {
            Phase::Available(r) | Phase::Ready(r) | Phase::Failed(Some(r), _) => r.page.clone(),
            _ => RELEASES.to_owned(),
        }
    }

    fn fetch(&mut self, release: Release, cx: &mut Context<Self>) {
        let Install::Direct(bundle) = self.install.clone() else {
            return;
        };
        self.phase = Phase::Downloading(release.clone(), 0);
        cx.notify();
        let (send, heard) = async_channel::unbounded();
        let wanted = release.clone();
        // Closes the channel when it ends, well or badly.
        let work = cx.background_spawn(async move {
            crate::work::deep(move || {
                // Goes with everything in it, whatever happens.
                let folder = tempfile::tempdir()?;
                let image = online(async {
                    let mut said = 0;
                    let updater = Updater::new()?;
                    let progress = |got| {
                        if got >= said + STEP {
                            said = got;
                            let _ = send.try_send(Phase::Downloading(wanted.clone(), got));
                        }
                    };
                    Ok(updater.download(&wanted, folder.path(), progress).await?)
                })?;
                let _ = send.try_send(Phase::Installing(wanted.clone()));
                Ok(update::install(&image, &bundle, wanted.version)?)
            })
        });
        cx.spawn(async move |this, cx| {
            while let Ok(mut phase) = heard.recv().await {
                while let Ok(newer) = heard.try_recv() {
                    phase = newer;
                }
                let _ = this.update(cx, |s, cx| {
                    s.phase = phase;
                    cx.notify();
                });
            }
            let result: anyhow::Result<()> = work.await;
            let _ = this.update(cx, |s, cx| {
                s.phase = match result {
                    Ok(()) => Phase::Ready(release),
                    Err(error) => Phase::Failed(Some(release), error.to_string()),
                };
                cx.emit(Notice(s.phase.text(cx)));
                cx.notify();
            });
        })
        .detach();
    }
}

/// The library asks over the network with Tokio, which GPUI does not run.
fn online<T>(work: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

/// Quit and open the app that is now at `bundle`, unless that loses something.
fn restart(bundle: std::path::PathBuf, cx: &mut App) {
    if crate::shell::has_active_job(cx) {
        return;
    }
    if crate::shell::has_unsaved_settings(cx) {
        let text = words(cx).gpui.updates.unsaved.clone();
        Updates::shared(cx).update(cx, |_, cx| cx.emit(Notice(text)));
        return;
    }
    cx.set_restart_path(bundle);
    cx.restart();
}

#[cfg(test)]
mod tests {
    use super::*;
    use azdocs::labels::Labels;
    use core::prelude::v1::test;
    use std::sync::Arc;

    fn release(size: u64) -> Release {
        Release::new(Version::parse("9.1.0").unwrap(), size)
    }

    fn direct() -> Install {
        Install::Direct("/Applications/azdocs.app".into())
    }

    #[gpui_kit::test]
    fn unit_next_step_fits_how_the_app_was_installed(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx, Arc::new(Labels::builtin().unwrap()));
            let next = |install, phase| {
                let updates = Updates {
                    install,
                    phase,
                    automatic: true,
                };
                updates.next(cx).map(str::to_owned)
            };
            let new = || Phase::Available(release(1));
            assert_eq!(next(direct(), new()).unwrap(), "Install update");
            assert_eq!(next(Install::Homebrew, new()).unwrap(), "Copy the command");
            assert_eq!(
                next(Install::Package, new()).unwrap(),
                "Open the download page"
            );
            assert_eq!(next(direct(), Phase::Latest), None);
            let failed = Phase::Failed(Some(release(1)), "x".into());
            assert!(failed.waiting());
            assert_eq!(next(direct(), failed).unwrap(), "Try again");
            assert!(!Phase::Failed(None, "x".into()).waiting());
        });
    }

    #[gpui_kit::test]
    fn unit_download_says_how_far_it_is_when_the_size_is_unknown(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx, Arc::new(Labels::builtin().unwrap()));
            let text = |size, got| Phase::Downloading(release(size), got).text(cx);
            assert_eq!(text(10_000_000, 4_290_000), "Downloading 9.1.0: 42%");
            assert_eq!(text(10_000_000, 99_000_000), "Downloading 9.1.0: 100%");
            assert_eq!(text(0, 4_200_000), "Downloading 9.1.0: 4 MB");
        });
    }

    #[gpui_kit::test]
    fn unit_new_version_is_announced_only_when_nobody_asked(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(cx, Arc::new(Labels::builtin().unwrap())));
        let updates = cx.update(|cx| Updates::shared(cx));
        let said = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = said.clone();
        cx.update(|cx| {
            cx.subscribe(&updates, move |_, _: &Notice, _| count.set(count.get() + 1))
                .detach()
        });
        for (asked, answer, total) in [
            (true, Ok(Some(release(1))), 0),
            (false, Err(anyhow::anyhow!("offline")), 0),
            (false, Ok(None), 0),
            (false, Ok(Some(release(1))), 1),
        ] {
            cx.update(|cx| updates.update(cx, |s, cx| s.answered(answer, asked, cx)));
            cx.run_until_parked();
            assert_eq!(said.get(), total);
        }
    }

    #[gpui_kit::test]
    fn unit_development_copy_never_asks_github(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx, Arc::new(Labels::builtin().unwrap()));
            let updates = Updates::shared(cx);
            updates.update(cx, |s, cx| s.look(true, cx));
            assert_eq!(updates.read(cx).install, Install::Development);
            assert_eq!(updates.read(cx).phase, Phase::Idle);
        });
    }
}
