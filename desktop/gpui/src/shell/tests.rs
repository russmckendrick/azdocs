use super::{Route, Shell};
use crate::{data::Source, theme::Appearance};
use azdocs::labels::Labels;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, SharedString, TestAppContext, WindowBounds,
    WindowOptions, px, size, test::TestWindowExt,
};
use std::sync::Arc;

/// Windows open asynchronously; tests want the opened one.
pub(crate) fn opened<T: 'static>(
    cx: &mut TestAppContext,
    task: gpui_kit::Task<anyhow::Result<T>>,
) -> T {
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let done = slot.clone();
    cx.update(|cx| {
        cx.spawn(async move |_| {
            *done.borrow_mut() = Some(task.await.unwrap());
        })
        .detach()
    });
    cx.run_until_parked();
    slot.take()
        .expect("the test platform opens windows at once")
}

pub(super) fn open(cx: &mut TestAppContext, width: f32) -> (AnyWindowHandle, Entity<Shell>) {
    open_at(cx, width, 750.)
}

pub(super) fn open_at(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (AnyWindowHandle, Entity<Shell>) {
    let window = cx.update(|cx| {
        crate::init(cx, Arc::new(Labels::builtin().unwrap()));
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(width), px(height)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(Source::default(), window, cx)),
        )
    });
    opened(cx, window)
}

/// Shows a view, however many clicks away it is.
pub(super) fn go(
    shell: &Entity<Shell>,
    route: Route,
    win: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) {
    shell.update(cx, |s, cx| s.workspace_route(route, win, cx));
    win.render_frame(cx);
}

pub(super) fn open_map(cx: &mut TestAppContext, width: f32) -> (AnyWindowHandle, Entity<Shell>) {
    let app = open(cx, width);
    let shell = &app.1;
    cx.update_window(app.0, |_, win, cx| {
        win.render_frame(cx);
        go(shell, Route::Explore, win, cx);
        win.click("toggle-tree", cx);
    })
    .unwrap();
    cx.run_until_parked();
    app
}

#[gpui_kit::test]
fn unit_sidebar_fits_every_place_without_scrolling_at_minimum_size(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Overview);
        assert!(win.find("settings").bounds().bottom() <= px(562.));
        win.click("settings", cx);
        assert!(win.find("load-config").visible());
        win.press("escape", cx);
        assert_eq!(shell.read(cx).route, Route::Overview);
        win.click("place-estate", cx);
        assert!(win.find("find").bounds().right() <= px(960.));
        assert!(win.find("toggle-tree").bounds().right() <= px(960.));
        assert!(win.find("filters").bounds().right() <= px(960.));
        win.click("place-snapshots", cx);
        assert!(win.find("websites").bounds().right() <= px(960.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_place_reopens_the_view_last_used_when_returning(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-2", cx);
        assert_eq!(shell.read(cx).route, Route::Estate);
        win.render_frame(cx);
        win.click("regions", cx);
        win.press("secondary-3", cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
        win.press("secondary-2", cx);
        assert_eq!(shell.read(cx).route, Route::Regions);
        win.press("ctrl-tab", cx);
        assert_eq!(shell.read(cx).route, Route::Estate);
        win.press("ctrl-shift-tab", cx);
        assert_eq!(shell.read(cx).route, Route::Regions);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_back_restores_disclosed_inventory_filters(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        assert!(win.try_find("type").is_none());
        win.click("filters", cx);
        win.click("local-search", cx);
        win.input("web-dev", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("clear").visible());
        go(&shell, Route::Overview, win, cx);
        win.click("history-back", cx);
        assert!(win.find("local-search").visible());
        win.click("clear", cx);
        win.click("filters", cx);
        assert!(win.try_find("type").is_none());
        assert!(win.try_find("clear").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_rows_fill_inventory_and_open_inspector_when_clicked(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        let estate = shell.read(cx).workspace.as_ref().unwrap().estate.clone();
        let id = SharedString::from(format!("row-{}", estate.rows[0].resource.id));
        assert_eq!(
            win.find(id.clone()).bounds().size.width,
            win.find("inventory").bounds().size.width
        );
        win.click(id, cx);
        assert!(win.find("copy-id").visible());
        win.press("down", cx);
        let id = SharedString::from(format!("row-{}", estate.rows[1].resource.id));
        assert_eq!(win.find(id).selected(), Some(true));
        win.press("escape", cx);
        assert!(win.try_find("copy-id").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_find_opens_a_view_by_a_former_name_when_confirmed(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1100.);
    for (former, route) in [("query", Route::Collected), ("publish", Route::Exports)] {
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.click("find", cx);
            win.render_frame(cx);
            assert!(win.find(("find-view", Route::Overview as usize)).visible());
            win.input(former, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| win.press("enter", cx))
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(shell.read(cx).route, route, "{former}");
            assert!(!shell.read(cx).finding);
        });
    }
}

#[gpui_kit::test]
fn unit_group_scope_and_keyboard_search_work_at_minimum_width(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        let group = shell
            .read(cx)
            .workspace
            .as_ref()
            .unwrap()
            .estate
            .groups
            .iter()
            .position(|g| g.name == "rg-app")
            .unwrap();
        win.click("toggle-tree", cx);
        win.click(("map-group", group), cx);
        assert!(win.find("crumb-all").visible());
        win.press("secondary-k", cx);
        assert_eq!(win.find("global-search").focused(), Some(true));
        win.input("web-dev", cx);
        assert_eq!(win.find("global-search").value(), Some("web-dev"));
    })
    .unwrap();
    cx.update_window(window, |_, win, cx| {
        win.press("enter", cx);
    })
    .unwrap();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("copy-id").visible());
        assert!(win.find("settings").bounds().right() <= px(960.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_frame_and_content_follow_the_mode_together(cx: &mut TestAppContext) {
    let (window, _) = open(cx, 1250.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let mut read = |appearance: Appearance| {
            appearance.apply(win, cx);
            win.render_frame(cx);
            crate::theme::palette(cx)
        };
        let (light, dark) = (read(Appearance::Light), read(Appearance::Dark));
        for (light, dark) in [
            (light.sidebar_plain, dark.sidebar_plain),
            (light.canvas, dark.canvas),
            (light.panel, dark.panel),
        ] {
            assert!(light.l > 0.8 && dark.l < 0.35);
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_name_heading_reverses_the_visible_rows_twice(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        let estate = shell.read(cx).workspace.as_ref().unwrap().estate.clone();
        let first = SharedString::from(format!("row-{}", estate.rows[0].resource.id));
        let last = SharedString::from(format!("row-{}", estate.rows.last().unwrap().resource.id));
        let top = win.find(first.clone()).bounds().top();
        win.click("sort-name", cx);
        assert_eq!(win.find(last).bounds().top(), top);
        win.click("sort-name", cx);
        assert_eq!(win.find(first).bounds().top(), top);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_every_view_renders_and_marks_its_tab(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1180.);
    for route in super::Place::ALL.iter().flat_map(|p| p.views()) {
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, *route, win, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(&shell.read(cx).route, route);
            match route {
                Route::Overview => {
                    assert!(win.find("details").visible());
                    assert!(win.find(("priority", 0usize)).bounds().size.width > px(100.));
                }
                Route::Explore => assert!(win.find("map-scope").visible()),
                Route::Regions => assert!(win.find("region-search").visible()),
                Route::Exports => {
                    assert!(win.find("folder").visible());
                    assert!(win.find("generate").visible());
                    let cover = |id: &'static str| win.find(id).bounds().size;
                    assert!(cover("full-report").width > px(150.));
                    assert!(cover("full-report").height > cover("full-report").width);
                    win.click("findings-report", cx);
                }
                Route::Iac => {
                    for language in ["iac-bicep", "iac-terraform", "iac-azcli"] {
                        win.click(language, cx);
                        win.render_frame(cx);
                        assert!(win.find("iac-copy-file").visible(), "{language}");
                        assert!(win.find(language).bounds().size.width > px(150.));
                    }
                    assert!(win.find("iac-export-folder").visible());
                }
                Route::Settings => assert!(win.find("load-config").visible()),
                Route::Findings | Route::Governance | Route::Changes => {
                    assert!(win.find("review-search").visible())
                }
                Route::Timeline => assert!(win.find(("snapshot-row", 0usize)).visible()),
                Route::Collected => assert!(win.find(("query-category", 0usize)).visible()),
                Route::Collect => assert!(win.find("setup-tenant").visible()),
                Route::Websites => assert!(win.try_find("load-config").is_none()),
                _ => {}
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn unit_code_folds_its_files_away_at_minimum_size(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| go(&shell, Route::Iac, win, cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.try_find(("iac-file", 0usize)).is_none());
        for id in [
            "iac-azcli",
            "iac-copy-file",
            "iac-folder",
            "iac-export-folder",
        ] {
            let bounds = win.find(id).bounds();
            assert!(bounds.right() <= px(960.), "{id}");
            assert!(bounds.bottom() <= px(590.), "{id}");
        }
        win.click("iac-files", cx);
        win.render_frame(cx);
        assert!(win.find(("iac-file", 0usize)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_toolbar_keeps_title_views_and_find_apart_at_minimum_size(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 960., 590.);
    for place in super::Place::ALL {
        let views = place.views();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            go(&shell, views[0], win, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let title = win.find("snapshot").bounds();
            let find = win.find("find").bounds();
            // The test platform's font is wider than any the app uses.
            assert!(
                title.size.width > px(32.),
                "{views:?} hide the title: {title:?}"
            );
            assert!(find.right() <= px(960.));
            if views.len() > 1 {
                let first = win.find(views[0].id()).bounds();
                let last = win.find(views[views.len() - 1].id()).bounds();
                assert!(title.right() <= first.left(), "{views:?} cover the title");
                assert!(last.right() <= find.left(), "{views:?} cover find");
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn unit_group_scope_opens_map_and_traces_a_connection(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        let group = shell
            .read(cx)
            .workspace
            .as_ref()
            .unwrap()
            .estate
            .groups
            .iter()
            .position(|g| g.name == "rg-app")
            .unwrap();
        win.click("toggle-tree", cx);
        win.click(("map-group", group), cx);
        win.click("estate-split", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Explore);
        win.click("map-lines", cx);
        win.click(("line", 0usize), cx);
        win.click("map-options", cx);
        win.click("mini", cx);
        win.click("history-back", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("map-search").visible());
        go(&shell, Route::Estate, win, cx);
        assert!(win.find("inventory").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_paired_region_opens_filtered_estate_after_projection_change(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Regions, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click("flat-map", cx);
        win.click("paired-region", cx);
        win.click("globe", cx);
        win.click("region-resources", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Estate);
        assert!(win.find("clear").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_query_grid_opens_record_and_switches_category(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Queries, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(("query-row", 0usize), cx);
        win.click("close-row", cx);
        win.press("escape", cx);
        assert_eq!(shell.read(cx).route, Route::Collected);
        win.render_frame(cx);
        let queries = &shell.read(cx).workspace.as_ref().unwrap().estate.inventory;
        let (name, _) = queries
            .values()
            .flatten()
            .map(|name| (name.clone(), ()))
            .next_back()
            .unwrap();
        shell.update(cx, |s, cx| s.show_rows(Some(&name), win, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find(("query-row", 0usize)).visible());
        win.click(("query-row", 0usize), cx);
        win.click("provenance", cx);
        win.press("escape", cx);
        assert!(win.find("close-row").visible());
        win.press("escape", cx);
        assert!(win.try_find("close-row").is_none());
        assert!(win.find("row-search").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_findings_can_toggle_evidence_and_dismiss_details(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find(("rank", 0usize)).visible());
        win.click(("entry", 0usize), cx);
        assert!(win.try_find(("rank", 0usize)).is_none());
        win.click("raw", cx);
        win.click("raw", cx);
        win.click("select-rows", cx);
        win.click("select-all", cx);
        win.click("select-all", cx);
        win.click("close-evidence", cx);
        assert!(win.find("review-search").visible());
        assert!(win.find(("rank", 0usize)).visible());
    })
    .unwrap();
}

/// Compare local CPU layout and scene preparation costs. No GPU or display pacing.
#[gpui_kit::test]
#[ignore]
fn unit_workspace_frame_probe(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    for (key, route) in [
        ("list", Some(Route::Estate)),
        ("findings", Some(Route::Findings)),
        ("reports", Some(Route::Exports)),
        ("home", Some(Route::Overview)),
        ("map", Some(Route::Explore)),
        ("regions", Some(Route::Regions)),
        ("regions zoomed", None),
        ("regions zoomed twice", None),
    ] {
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            match route {
                Some(route) => go(&shell, route, win, cx),
                None => win.click("region-more", cx),
            }
        })
        .unwrap();
        cx.run_until_parked();
        let mut times = vec![];
        for _ in 0..14 {
            cx.update_window(window, |_, win, cx| {
                shell.update(cx, |_, cx| cx.notify());
                let start = std::time::Instant::now();
                win.render_frame(cx);
                times.push(start.elapsed().as_secs_f32() * 1000.);
            })
            .unwrap();
        }
        times.sort_by(f32::total_cmp);
        eprintln!(
            "workspace {key} median {:.2} ms, p90 {:.2} ms",
            times[7], times[12]
        );
    }
}

#[cfg(feature = "dev-stats")]
#[gpui_kit::test]
fn unit_stats_overlay_cycles_without_changing_workspace(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let mode = |cx: &gpui_kit::App| {
            shell
                .read(cx)
                .pacing
                .as_ref()
                .map(|m| m.read(cx).detailed())
        };
        assert_eq!(mode(cx), None);
        for expected in [Some(false), Some(true), None] {
            win.press("secondary-shift-p", cx);
            assert_eq!(mode(cx), expected);
            win.render_frame(cx);
            assert_eq!(win.try_find("frame-pacing").is_some(), expected.is_some());
            win.press("secondary-shift-0", cx);
            assert_eq!(mode(cx), expected);
        }
        assert_eq!(shell.read(cx).route, Route::Overview);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_back_restores_estate_selection_and_forward_clears_when_branching(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        let estate = shell.read(cx).workspace.as_ref().unwrap().estate.clone();
        let first = SharedString::from(format!("row-{}", estate.rows[0].resource.id));
        let second = SharedString::from(format!("row-{}", estate.rows[1].resource.id));
        win.click(first.clone(), cx);
        go(&shell, Route::Findings, win, cx);
        go(&shell, Route::Estate, win, cx);
        win.click(second.clone(), cx);
        win.press("secondary-[", cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
        win.click("history-back", cx);
        assert_eq!(win.find(first.clone()).selected(), Some(true));
        win.press("secondary-]", cx);
        win.click("history-forward", cx);
        assert_eq!(win.find(second).selected(), Some(true));
        win.press("secondary-[", cx);
        go(&shell, Route::Regions, win, cx);
        win.press("secondary-]", cx);
        assert_eq!(shell.read(cx).route, Route::Regions);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_back_restores_finding_evidence_after_opening_a_resource(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(("entry", 0usize), cx);
        win.click("raw", cx);
        win.click("affected", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Estate);
        assert!(win.find("copy-id").visible());
        win.click("history-back", cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
        assert!(win.find("raw").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_new_window_has_its_own_history_and_closes_independently(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
        win.press("secondary-n", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let second = cx.update(|cx| {
        let windows = cx.windows();
        assert_eq!(windows.len(), 2);
        *windows
            .iter()
            .find(|w| w.window_id() != window.window_id())
            .unwrap()
    });
    cx.update_window(second, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-5", cx);
        win.press("secondary-[", cx);
        assert!(win.find("review-search").visible());
        assert_eq!(shell.read(cx).route, Route::Findings);
        win.press("secondary-w", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(cx.windows().len(), 1));
}

#[gpui_kit::test]
fn unit_history_is_reset_when_snapshot_is_reloaded(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
        shell.update(cx, |s, cx| s.load(Source::default(), win, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-[", cx);
        assert_eq!(shell.read(cx).route, Route::Overview);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_compare_opens_requested_snapshot_without_replacing_source(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("compare.db");
    let store = azdocs::store::Store::open(&path).unwrap();
    let ids = ["tenant-a", "tenant-b"].map(|tenant| {
        let snap = store.create_snapshot(tenant, None).unwrap();
        store
            .set_snapshot_status(&snap.id, azdocs::model::SnapshotStatus::Complete)
            .unwrap();
        snap.id
    });
    drop(store);
    let before = std::fs::read(&path).unwrap();
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        shell.update(cx, |s, cx| {
            s.load(
                Source {
                    path: Some(path.clone()),
                    snapshot: Some(ids[0].clone()),
                },
                win,
                cx,
            )
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("settings").bounds().right() <= px(960.));
        assert!(win.find("snapshot").visible());
        for id in ["history-menu", "snapshot"] {
            assert!(win.find(id).bounds().size.width > px(32.));
        }
        shell.update(cx, |s, cx| s.new_window(Some(ids[1].clone()), win, cx));
    })
    .unwrap();
    cx.run_until_parked();
    let other = cx
        .windows()
        .into_iter()
        .find(|w| w.window_id() != window.window_id())
        .unwrap();
    cx.update_window(other, |_, win, cx| {
        win.render_frame(cx);
        let second = gpui_kit::base::Root::read(win, cx)
            .view()
            .clone()
            .downcast::<Shell>()
            .ok()
            .unwrap();
        for (s, id) in [(&shell, &ids[0]), (&second, &ids[1])] {
            assert_eq!(
                &s.read(cx).workspace.as_ref().unwrap().estate.snapshot().id,
                id
            );
        }
    })
    .unwrap();
    assert_eq!(before, std::fs::read(path).unwrap());
}

#[gpui_kit::test]
fn unit_query_selection_survives_drill_through_and_later_query_change(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("evidence.db");
    let store = azdocs::store::Store::open(&path).unwrap();
    let snap = store.create_snapshot("tenant", None).unwrap();
    let id =
        "/subscriptions/Sub/resourceGroups/Group/providers/Microsoft.Compute/virtualMachines/VM";
    let vm = azdocs::collect::ingest::resource_from_row(&serde_json::json!({
        "id":id,"name":"VM","subscriptionId":"Sub","resourceGroup":"Group",
        "type":"Microsoft.Compute/virtualMachines","location":"uksouth"
    }))
    .unwrap();
    store.insert_resources(&snap.id, &[vm]).unwrap();
    store
        .insert_query_results(
            &snap.id,
            "patch_assessments",
            &[serde_json::json!({"resourceId":id.to_uppercase(),"securityUpdates":3})],
        )
        .unwrap();
    store
        .set_snapshot_status(&snap.id, azdocs::model::SnapshotStatus::Complete)
        .unwrap();
    drop(store);
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        shell.update(cx, |s, cx| {
            s.load(
                Source {
                    path: Some(path),
                    snapshot: None,
                },
                win,
                cx,
            )
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Queries, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(("query-row", 0usize), cx);
        win.click("query-open-resource", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("copy-id").visible());
        go(&shell, Route::Queries, win, cx);
        win.click("close-row", cx);
        win.press("escape", cx);
        win.render_frame(cx);
        win.click("summaries", cx);
        // The list, the closed row and the resource lie between.
        for _ in 0..4 {
            win.press("secondary-[", cx);
        }
        assert!(win.find("query-open-resource").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_cancel_find_preserves_the_local_resource_filter_and_trail(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Estate, win, cx);
        win.click("local-search", cx);
        win.input("web-dev", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.press("secondary-k", cx);
        win.input("nsg-app", cx);
        win.press("escape", cx);
        win.render_frame(cx);
        assert_eq!(win.find("local-search").value(), Some("web-dev"));
        assert_eq!(shell.read(cx).previous(), Some(Route::Overview));
        assert_eq!(shell.read(cx).route, Route::Estate);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_opening_all_search_matches_keeps_workspace_shortcuts_active(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-k", cx);
        win.input("web", cx);
        win.render_frame(cx);
        win.click("all-matches", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Estate);
        assert_eq!(win.find("local-search").value(), Some("web"));
        win.press("secondary-3", cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_glass_opacity_reaches_every_window_and_returns_to_standard(cx: &mut TestAppContext) {
    use crate::theme::{GlassOpacity, material};
    use gpui_kit::WindowBackgroundAppearance;
    let (first, shell) = open(cx, 960.);
    let (second, other) = open(cx, 960.);
    let glass = |shell: &Entity<Shell>, cx: &gpui_kit::App| {
        let tools = &shell.read(cx).workspace.as_ref().unwrap().tools;
        tools.read(cx).glass.clone()
    };
    let standard = cx.update(|cx| GlassOpacity::percent(cx));
    cx.update_window(first, |_, win, cx| {
        win.render_frame(cx);
        win.click("settings", cx);
        assert!(win.try_find("glass-reset").is_none());
        glass(&shell, cx).update(cx, |v, cx| v.step_thumb(false, -5., win, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(first, |_, win, cx| {
        win.render_frame(cx);
        let seen = material() != WindowBackgroundAppearance::Opaque;
        assert_eq!(win.try_find("glass-reset").is_some(), seen);
    })
    .unwrap();
    // A solid sidebar has no slider to follow the level.
    if cx.update(|_| material()) == WindowBackgroundAppearance::Opaque {
        return;
    }
    cx.update(|cx| {
        let level = GlassOpacity::get(cx).0.map(f32::from);
        assert_eq!(level, Some(glass(&shell, cx).read(cx).value().end()));
    });
    cx.update(|cx| {
        assert_eq!(glass(&other, cx).read(cx).value().end(), standard - 5.);
    });
    cx.update_window(second, |_, win, cx| {
        win.render_frame(cx);
        win.click("settings", cx);
        win.click("glass-reset", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(GlassOpacity::get(cx), GlassOpacity::default());
        assert_eq!(glass(&shell, cx).read(cx).value().end(), standard);
    });
}
