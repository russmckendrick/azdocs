mod components;
mod data;
#[path = "../../shared/endpoints.rs"]
mod endpoints;
mod explorer;
#[path = "../../src-tauri/src/groups.rs"]
mod groups;
#[path = "../../src-tauri/src/labels.rs"]
#[expect(
    dead_code,
    reason = "Only the topology wording is used from the shared Tauri label envelope."
)]
mod labels;
mod queries;
mod record;
mod shell;
mod theme;
#[path = "../../src-tauri/src/topology.rs"]
mod topology;

use azdocs::labels::Labels;
use gpui_kit::*;
use shell::Shell;
use std::sync::Arc;
use theme::{Words, words};

actions!(
    azdocs_gpui,
    [
        Quit,
        GoBack,
        GoForward,
        NewWindow,
        CloseWindow,
        SwitchWorkspace,
        OpenData,
        SearchResources,
        ShowEstate,
        ShowOverview,
        ShowQueries,
        ShowFindings,
        ShowGovernance,
        ShowChanges,
        ShowExplore,
        ShowRegions,
        ShowExports,
        ShowSettings,
        ClosePanel
    ]
);

#[cfg(feature = "dev-stats")]
actions!(azdocs_gpui, [CycleStats, ResetStats]);

fn init(cx: &mut App, labels: Arc<Labels>) {
    gpui_kit::init(cx);
    cx.set_app_identity("com.azdocs.gpui", &labels.gpui.title);
    cx.set_global(Words(labels));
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
        shortcut("secondary-j", Box::new(SwitchWorkspace)),
        shortcut("secondary-k", Box::new(SearchResources)),
        shortcut("secondary-o", Box::new(OpenData)),
        shortcut("secondary-1", Box::new(ShowOverview)),
        shortcut("secondary-2", Box::new(ShowEstate)),
        shortcut("secondary-3", Box::new(ShowExplore)),
        shortcut("secondary-4", Box::new(ShowRegions)),
        shortcut("secondary-5", Box::new(ShowFindings)),
        shortcut("secondary-6", Box::new(ShowGovernance)),
        shortcut("secondary-7", Box::new(ShowChanges)),
        shortcut("secondary-8", Box::new(ShowExports)),
        shortcut("secondary-9", Box::new(ShowQueries)),
        shortcut("secondary-,", Box::new(ShowSettings)),
        KeyBinding::new("escape", ClosePanel, Some("Azdocs")),
    ];
    cx.bind_keys(bindings);
    let w = words(cx);
    let menu = Menu::new(w.gpui.brand.clone()).items([
        MenuItem::action(w.desktop.shell.open_data.clone(), OpenData),
        MenuItem::action(w.desktop.nav.switch_workspace.clone(), SwitchWorkspace),
        MenuItem::action(w.desktop.estate.resource_search.clone(), SearchResources),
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
        MenuItem::action(w.desktop.nav.switch_workspace.clone(), SwitchWorkspace),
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

fn main() -> anyhow::Result<()> {
    let doc = azdocs::config::ConfigDocument::load(None).ok();
    let labels = Arc::new(match &doc {
        Some(doc) => azdocs::labels::resolve(&doc.values.branding)?,
        None => Labels::builtin()?,
    });
    let source = data::Source {
        path: std::env::args_os()
            .nth(1)
            .map(Into::into)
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
            let bounds = Bounds::centered(None, size(px(1380.), px(850.)), cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let setup = source.path.is_none();
            match open_workspace(source, bounds, cx) {
                Ok((_, shell)) if setup => shell.update(cx, |s, _| s.start_setup()),
                Ok(_) => {}
                Err(error) => {
                    eprintln!("{error}");
                    cx.quit();
                }
            }
            cx.activate(true);
        });
    Ok(())
}

fn open_workspace(
    source: data::Source,
    bounds: Bounds<Pixels>,
    cx: &mut App,
) -> anyhow::Result<(AnyWindowHandle, Entity<Shell>)> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.), px(590.))),
        titlebar: Some(TitlebarOptions {
            title: Some(words(cx).gpui.title.clone().into()),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: Some(point(px(16.), px(19.))),
        }),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Shell::new(source, window, cx))
    })
}
