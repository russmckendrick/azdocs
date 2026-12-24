//! The azdocs desktop window. [`run`] takes over the main thread; everything it
//! shows comes from the `azdocs` library and a stored snapshot.

mod components;
mod data;
mod explorer;
mod glass;
mod network;
mod queries;
mod record;
mod sample_estate;
mod shell;
mod theme;
mod updates;
mod work;

use azdocs::labels::Labels;
use gpui_kit::*;
use shell::Shell;
use std::{path::PathBuf, sync::Arc};
use theme::{Words, words};

actions!(
    azdocs_gpui,
    [
        Quit,
        GoBack,
        GoForward,
        NewWindow,
        CloseWindow,
        OpenData,
        SearchResources,
        ShowOverview,
        ShowEstate,
        ShowReview,
        ShowPublish,
        ShowSnapshots,
        ShowSettings,
        ShowAbout,
        CheckForUpdates,
        NextView,
        PreviousView,
        ClosePanel
    ]
);

#[cfg(feature = "dev-stats")]
actions!(azdocs_gpui, [CycleStats, ResetStats]);

/// Shared with the bundle, the Linux desktop entry and the packages.
pub const APP_ID: &str = "dev.azdocs.desktop";

fn init(cx: &mut App, labels: Arc<Labels>) {
    gpui_kit::init(cx);
    cx.set_app_identity(APP_ID, &labels.gpui.title);
    cx.set_global(Words(labels));
    updates::Updates::create(cx);
    let shortcut = |key, action| {
        KeyBinding::load(key, action, None, false, None, cx)
            .expect("static azdocs shortcuts are validated in UI tests")
    };
    let bindings = [
        #[cfg(feature = "dev-stats")]
        shortcut("secondary-shift-p", Box::new(CycleStats)),
        #[cfg(feature = "dev-stats")]
        shortcut("secondary-shift-0", Box::new(ResetStats)),
        shortcut("secondary-[", Box::new(GoBack)),
        shortcut("secondary-]", Box::new(GoForward)),
        shortcut("secondary-n", Box::new(NewWindow)),
        shortcut("secondary-w", Box::new(CloseWindow)),
        shortcut("secondary-q", Box::new(Quit)),
        shortcut("secondary-k", Box::new(SearchResources)),
        shortcut("secondary-o", Box::new(OpenData)),
        shortcut("secondary-1", Box::new(ShowOverview)),
        shortcut("secondary-2", Box::new(ShowEstate)),
        shortcut("secondary-3", Box::new(ShowReview)),
        shortcut("secondary-4", Box::new(ShowPublish)),
        shortcut("secondary-5", Box::new(ShowSnapshots)),
        shortcut("ctrl-tab", Box::new(NextView)),
        shortcut("ctrl-shift-tab", Box::new(PreviousView)),
        shortcut("secondary-,", Box::new(ShowSettings)),
        KeyBinding::new("escape", ClosePanel, Some("Azdocs")),
    ];
    cx.bind_keys(bindings);
    let w = words(cx);
    let menu = Menu::new(w.gpui.brand.clone()).items([
        MenuItem::action(w.gpui.updates.about_menu.clone(), ShowAbout),
        MenuItem::action(w.gpui.updates.check_menu.clone(), CheckForUpdates),
        MenuItem::separator(),
        MenuItem::action(w.desktop.shell.open_data.clone(), OpenData),
        MenuItem::action(w.gpui.find_anything.clone(), SearchResources),
        MenuItem::separator(),
        #[cfg(feature = "dev-stats")]
        MenuItem::action(w.gpui.frame_stats.clone(), CycleStats),
        #[cfg(feature = "dev-stats")]
        MenuItem::action(w.gpui.reset_frame_stats.clone(), ResetStats),
        #[cfg(feature = "dev-stats")]
        MenuItem::separator(),
        MenuItem::action(w.gpui.quit.clone(), Quit),
    ]);
    let navigation = Menu::new(w.gpui.navigate_menu.clone()).items([
        MenuItem::action(w.gpui.back.clone(), GoBack),
        MenuItem::action(w.gpui.forward.clone(), GoForward),
        MenuItem::separator(),
        MenuItem::action(w.desktop.nav.overview.clone(), ShowOverview),
        MenuItem::action(w.desktop.nav.estate.clone(), ShowEstate),
        MenuItem::action(w.desktop.nav.review.clone(), ShowReview),
        MenuItem::action(w.gpui.publish.clone(), ShowPublish),
        MenuItem::action(w.gpui.snapshots.clone(), ShowSnapshots),
        MenuItem::separator(),
        MenuItem::action(w.gpui.next_view.clone(), NextView),
        MenuItem::action(w.gpui.previous_view.clone(), PreviousView),
    ]);
    let windows = Menu::new(w.gpui.window_menu.clone()).items([
        MenuItem::action(w.gpui.new_window.clone(), NewWindow),
        MenuItem::action(w.gpui.close_window.clone(), CloseWindow),
    ]);
    cx.set_menus(vec![menu, navigation, windows]);
    cx.on_action(|_: &Quit, cx| {
        if !shell::has_active_job(cx) {
            cx.quit()
        }
    });
}

/// Writes the resources and links of a database to a folder, without a window. The
/// website is built from these; `examples/network.rs` is the command for it.
pub fn write_network(database: &std::path::Path, out: &std::path::Path) -> anyhow::Result<()> {
    network::write(database, out)
}

/// How the window was asked to open.
#[derive(Debug, Default)]
pub struct Launch {
    /// The database to open; the configured one when absent.
    pub database: Option<PathBuf>,
    /// The config file to use in place of the usual search.
    pub config: Option<PathBuf>,
}

/// Open the window and stay until it is closed.
pub fn run(launch: Launch) -> anyhow::Result<()> {
    data::use_config(launch.config);
    let doc = data::load_config().ok();
    let labels = Arc::new(match &doc {
        Some(doc) => azdocs::labels::resolve(&doc.values.branding)?,
        None => Labels::builtin()?,
    });
    let source = data::Source {
        path: launch
            .database
            .or_else(|| data::startup_database(doc.as_ref())),
        snapshot: None,
    };
    let font =
        woff2_patched::convert_woff2_to_ttf(&mut &include_bytes!("../assets/inter.woff2")[..])?;
    gpui_kit::application()
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            if let Err(error) = cx.text_system().add_fonts(vec![font.into()]) {
                eprintln!("{error}");
            }
            init(cx, labels);
            updates::Updates::start(Shell::looks_for_updates(), cx);
            let bounds = Bounds::centered(None, size(px(1380.), px(850.)), cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            cx.on_app_quit(|_| async { sample_estate::close() })
                .detach();
            let setup = source.path.is_none();
            let opened = open_workspace(source, bounds, cx);
            cx.spawn(async move |cx| match opened.await {
                Ok((_, shell)) if setup => shell.update(cx, |s, _| s.start_setup()),
                Ok(_) => {}
                Err(error) => {
                    eprintln!("{error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
    Ok(())
}

fn open_workspace(
    source: data::Source,
    bounds: Bounds<Pixels>,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<Shell>)>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.), px(590.))),
        titlebar: Some(TitlebarOptions {
            title: Some(words(cx).gpui.title.clone().into()),
            appears_transparent: cfg!(target_os = "macos"),
            // Centred in the 52px strip over the sidebar.
            traffic_light_position: Some(point(px(19.), px(19.))),
        }),
        window_background: theme::material(),
        ..Default::default()
    };
    // The toolkit's own helper starts the driver, which it keeps to itself. Its page
    // is opaque, so a picture has the sidebar's tint and not the desktop behind it.
    #[cfg(feature = "driver")]
    {
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(source, window, cx);
                shell.lay_glass(window);
                shell
            })
        })
    }
    #[cfg(not(feature = "driver"))]
    {
        use anyhow::Context as _;
        let built = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = built.clone();
        let window = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| {
                let mut shell = Shell::new(source, window, cx);
                shell.lay_glass(window);
                shell
            });
            *slot.borrow_mut() = Some(shell.clone());
            // The toolkit paints its background under the whole window, which would
            // cover what the system shows through the sidebar.
            cx.new(|cx| base::Root::new(shell, window, cx).bg(transparent_black()))
        });
        cx.spawn(async move |_| {
            let window = window.await?;
            let shell = built
                .borrow_mut()
                .take()
                .context("the window opened without its content")?;
            Ok((window.into(), shell))
        })
    }
}
