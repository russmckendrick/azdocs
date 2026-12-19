use super::{Route, Shell};
use crate::{data::Source, theme::Appearance};
use azdocs::labels::Labels;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, SharedString, TestAppContext, WindowBounds,
    WindowOptions, px, size, test::TestWindowExt,
};
use std::sync::Arc;

pub(super) fn open(cx: &mut TestAppContext, width: f32) -> (AnyWindowHandle, Entity<Shell>) {
    let window = cx.update(|cx| {
        crate::init(cx, Arc::new(Labels::builtin().unwrap()));
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(width), px(750.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(Source::default(), window, cx)),
        )
        .unwrap()
    });
    cx.run_until_parked();
    window
}

#[gpui_kit::test]
fn unit_rows_fill_inventory_and_open_inspector_when_clicked(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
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
fn unit_switcher_filters_by_name_and_confirms_with_return(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1100.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click("switcher", cx);
        assert!(shell.read(cx).open);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.input("query", cx);
    })
    .unwrap();
    cx.update_window(window, |_, win, cx| {
        assert_eq!(shell.read(cx).command.read(cx).value().as_ref(), "query");
        win.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(shell.read(cx).route, Route::Queries);
        assert!(!shell.read(cx).open);
    });
}

#[gpui_kit::test]
fn unit_group_scope_and_keyboard_search_work_at_minimum_width(cx: &mut TestAppContext) {
    let (window, _) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(
            SharedString::from("scope-/subscriptions/sub-prod/resourcegroups/rg-app"),
            cx,
        );
        assert!(win.find("clear").visible());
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
        assert!(win.find("appearance").bounds().right() <= px(960.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_switcher_restores_trigger_when_cancelled(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1200.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-j", cx);
        assert!(shell.read(cx).open);
        win.press("escape", cx);
        assert!(!shell.read(cx).open);
        assert!(shell.read(cx).trigger.is_focused(win));
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_light_mode_keeps_the_frame_navy(cx: &mut TestAppContext) {
    let (window, _) = open(cx, 1250.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let dark = crate::theme::palette(cx);
        Appearance::Light.apply(win, cx);
        win.render_frame(cx);
        let light = crate::theme::palette(cx);
        assert_eq!(dark.navy, light.navy);
        assert_ne!(light.panel, dark.panel);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_name_heading_reverses_the_visible_rows_twice(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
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
fn unit_workspace_shortcuts_render_every_destination(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1180.);
    for (i, route) in super::ROUTES.iter().enumerate() {
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let shortcut = if i == 9 {
                "secondary-,".to_owned()
            } else {
                format!("secondary-{}", i + 1)
            };
            win.press(&shortcut, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            assert_eq!(&shell.read(cx).route, route);
            match route {
                Route::Overview => {
                    assert!(win.find("open-atlas").visible());
                    assert!(win.find(("priority", 0usize)).bounds().size.width > px(100.));
                }
                Route::Explore => assert!(win.find("map-scope").visible()),
                Route::Regions => assert!(win.find("region-search").visible()),
                Route::Exports => {
                    assert!(win.find("folder").visible());
                    assert!(win.find(("export-style", 0usize)).bounds().size.width > px(200.));
                    win.click(("export-style", 1usize), cx);
                }
                Route::Settings => assert!(win.find("load-config").visible()),
                Route::Findings | Route::Governance | Route::Changes => {
                    assert!(win.find("review-search").visible())
                }
                _ => {}
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn unit_group_explore_button_opens_map_and_traces_a_connection(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(
            SharedString::from("scope-/subscriptions/sub-prod/resourcegroups/rg-app"),
            cx,
        );
        win.click("explore-group", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Explore);
        win.click("map-lines", cx);
        win.click(("line", 0usize), cx);
        win.click("mini", cx);
        win.click("back", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("map-search").visible());
        win.press("secondary-2", cx);
        assert!(win.find("inventory").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_paired_region_opens_filtered_estate_after_projection_change(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-4", cx);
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
    let (window, _) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-9", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(("query-row", 0usize), cx);
        win.click("close-row", cx);
        win.click(("query-category", 1usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find(("query-row", 0usize)).visible());
        win.click("provenance", cx);
        win.click("provenance", cx);
        assert!(win.find("row-search").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_findings_can_toggle_evidence_and_dismiss_details(cx: &mut TestAppContext) {
    let (window, _) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-5", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click("raw", cx);
        win.click("summary-text", cx);
        win.click("select-all", cx);
        win.click("select-all", cx);
        win.click("close-evidence", cx);
        assert!(win.find("review-search").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_switcher_arrow_keys_move_between_columns(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-j", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("down", cx);
        assert_eq!(shell.read(cx).cursor, Some(Route::Overview));
        win.press("right", cx);
        assert_eq!(shell.read(cx).cursor, Some(Route::Findings));
        win.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(shell.read(cx).route, Route::Findings));
}

/// Compare local CPU layout and scene preparation costs. No GPU or display pacing.
#[gpui_kit::test]
#[ignore]
fn unit_workspace_frame_probe(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    for key in ["2", "5", "8", "1", "3", "4", "4+", "4++"] {
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            if key.ends_with('+') {
                win.click("region-more", cx)
            } else {
                win.press(&format!("secondary-{key}"), cx)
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
        assert_eq!(shell.read(cx).route, Route::Estate);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_back_restores_estate_selection_and_forward_clears_when_branching(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let estate = shell.read(cx).workspace.as_ref().unwrap().estate.clone();
        let first = SharedString::from(format!("row-{}", estate.rows[0].resource.id));
        let second = SharedString::from(format!("row-{}", estate.rows[1].resource.id));
        win.click(first.clone(), cx);
        win.press("secondary-5", cx);
        win.press("secondary-2", cx);
        win.click(second.clone(), cx);
        win.press("secondary-[", cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
        win.click("history-back", cx);
        assert_eq!(win.find(first.clone()).selected(), Some(true));
        win.press("secondary-]", cx);
        win.click("history-forward", cx);
        assert_eq!(win.find(second).selected(), Some(true));
        win.press("secondary-[", cx);
        win.press("secondary-4", cx);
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
        win.press("secondary-5", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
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
        assert!(win.find("summary-text").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_new_window_has_its_own_history_and_closes_independently(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-5", cx);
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
        win.press("secondary-4", cx);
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
        win.press("secondary-5", cx);
        shell.update(cx, |s, cx| s.load(Source::default(), win, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-[", cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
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
        assert!(win.find("appearance").bounds().right() <= px(960.));
        assert!(win.find("snapshot").visible());
        for id in ["history-menu", "new-window"] {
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
        win.press("secondary-9", cx);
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
        win.press("secondary-9", cx);
        win.click("close-row", cx);
        win.click("summaries", cx);
        win.press("secondary-[", cx);
        win.press("secondary-[", cx);
        assert!(win.find("query-open-resource").visible());
    })
    .unwrap();
}
