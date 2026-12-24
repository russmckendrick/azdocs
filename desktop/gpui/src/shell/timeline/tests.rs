use super::*;
use crate::shell::tests::{go, open, open_at};
use core::prelude::v1::test;
use gpui_kit::test::TestWindowExt;

const DAY: i64 = 86_400;

#[test]
fn unit_stops_follow_the_time_between_them_but_never_touch() {
    // Newest first, as the history is: two on one day, and one a year before.
    let at = spread(&[400 * DAY, 400 * DAY - 60, 35 * DAY, 0], 0.1);
    assert!(at.is_sorted_by(|a, b| a > b), "{at:?}");
    assert!(at.windows(2).all(|pair| pair[0] - pair[1] >= 0.0999));
    assert!(at[1] - at[2] > 2. * (at[2] - at[3]), "a year is a long gap");
    assert!(at.iter().all(|x| (0.0499..=0.9501).contains(x)), "{at:?}");
}

#[test]
fn unit_stops_have_a_place_when_there_are_few_or_very_many() {
    assert!(spread(&[], 0.1).is_empty());
    assert_eq!(spread(&[7], 0.1), [0.5]);
    let many: Vec<_> = (0..400).rev().collect();
    let at = spread(&many, 0.1);
    assert!(at.is_sorted_by(|a, b| a > b));
    assert!(at.iter().all(|x| (0. ..=1.).contains(x)));
}

#[gpui_kit::test]
fn unit_choosing_a_stop_opens_that_snapshot_and_stays_here(cx: &mut TestAppContext) {
    // The sample too: it has no file of the user's, and a history all the same.
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| {
        go(&shell, Route::Timeline, win, cx);
        win.render_frame(cx);
        assert_eq!(win.find(("snapshot-row", 0usize)).checked(), Some(true));
        win.click(("snapshot-row", 1usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        assert!(ws.estate.path.is_none());
        assert_eq!(ws.estate.position(), 1);
        assert_eq!(shell.read(cx).route, Route::Timeline);
        assert_eq!(win.find(("snapshot-row", 1usize)).checked(), Some(true));
        win.click("newer-snapshot", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        assert_eq!(ws.estate.position(), 0);
        assert!(ws.timeline.read(cx).opening.is_none());
    });
}

#[gpui_kit::test]
fn unit_each_count_of_changes_is_the_length_of_the_list_it_opens(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    for ix in 0..5usize {
        cx.update_window(window, |_, win, cx| go(&shell, Route::Timeline, win, cx))
            .unwrap();
        cx.run_until_parked();
        let count = cx
            .update_window(window, |_, win, cx| {
                win.render_frame(cx);
                let timeline = &shell.read(cx).workspace.as_ref().unwrap().timeline;
                let Some(Ok(Some(since))) = &timeline.read(cx).since else {
                    panic!("the fixture has an older snapshot");
                };
                let count = since.changes[ix].count;
                if count > 0 {
                    win.click(("since", ix), cx);
                }
                count
            })
            .unwrap();
        cx.run_until_parked();
        if count > 0 {
            cx.update(|cx| {
                assert_eq!(shell.read(cx).route, Route::Changes);
                let changes = &shell.read(cx).workspace.as_ref().unwrap().reviews[2];
                assert_eq!(changes.read(cx).shown(), count, "count {ix}");
            });
        }
    }
}

#[gpui_kit::test]
fn unit_every_query_is_listed_once_and_leads_to_what_it_collected(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        go(&shell, Route::Collected, win, cx);
        win.render_frame(cx);
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let mut listed: Vec<_> = categories_of(&ws.estate)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        listed.sort();
        let mut stored: Vec<_> = ws
            .estate
            .runs
            .iter()
            .map(|r| r.query_name.clone())
            .collect();
        stored.extend(ws.estate.inventory.values().flatten().cloned());
        stored.sort();
        stored.dedup();
        assert_eq!(listed, stored);

        let name = ws
            .estate
            .inventory
            .values()
            .flatten()
            .next()
            .unwrap()
            .clone();
        win.click("query-filter", cx);
        win.input(&name, cx);
        win.render_frame(cx);
        win.click(SharedString::from(format!("query-{name}")), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Queries);
        // Its tab stays lit, because the rows are a page of that view.
        assert_eq!(win.find("collected").checked(), Some(true));
        win.click("back-collected", cx);
    })
    .unwrap();
    // The page asks the window to go back, which takes a turn.
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(shell.read(cx).route, Route::Collected));
}

fn categories_of(estate: &Estate) -> Vec<(String, String)> {
    collected::categories(estate)
        .into_iter()
        .flat_map(|c| {
            let key = c.key;
            c.queries.into_iter().map(move |q| (key.clone(), q.name))
        })
        .collect()
}

#[test]
fn unit_failed_queries_come_first_when_a_collection_had_gaps() {
    let labels = Labels::builtin().unwrap();
    let mut estate = Arc::into_inner(Estate::load(Source::default(), &labels).unwrap()).unwrap();
    let last = estate.runs.len() - 1;
    estate.runs[last].error = Some("timed out".into());
    let name = estate.runs[last].query_name.clone();

    let categories = collected::categories(&estate);

    assert_eq!(categories[0].failed, 1);
    assert_eq!(categories[0].queries[0].name, name);
    assert!(categories[1..].iter().all(|c| c.failed == 0));
}

#[gpui_kit::test]
fn unit_every_query_shows_without_a_click_and_a_fold_outlasts_the_snapshot(
    cx: &mut TestAppContext,
) {
    let (window, shell) = open_at(cx, 1380., 850.);
    let first = |shell: &Entity<Shell>, cx: &App| {
        let timeline = &shell.read(cx).workspace.as_ref().unwrap().timeline;
        let query = &timeline.read(cx).collected[0].queries[0];
        SharedString::from(format!("query-{}", query.name))
    };
    cx.update_window(window, |_, win, cx| {
        go(&shell, Route::Collected, win, cx);
        win.render_frame(cx);
        let query = first(&shell, cx);
        assert!(win.find(query.clone()).visible());
        win.click(("query-category", 0usize), cx);
        win.render_frame(cx);
        assert!(win.try_find(query).is_none());
        go(&shell, Route::Timeline, win, cx);
        win.render_frame(cx);
        win.click(("snapshot-row", 1usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        go(&shell, Route::Collected, win, cx);
        win.render_frame(cx);
        assert!(win.try_find(first(&shell, cx)).is_none());
    })
    .unwrap();
}

#[test]
fn unit_columns_are_even_and_keep_the_order() {
    assert_eq!(collected::share(&[3, 3, 3, 3], 2), [0, 0, 1, 1]);
    // The longest sets the height, and nothing is left over for a fourth column.
    assert_eq!(collected::share(&[2, 2, 9, 3, 3, 3], 3), [0, 0, 1, 2, 2, 2]);
    assert_eq!(collected::share(&[5, 5], 1), [0, 0]);
    assert!(collected::share(&[], 4).is_empty());
}

/// Half the page is the drawing and half is the open snapshot, without scrolling.
#[gpui_kit::test]
fn unit_the_drawing_and_the_cards_share_the_page_equally(cx: &mut TestAppContext) {
    for (width, height) in [(960., 590.), (1380., 850.), (2600., 1600.)] {
        let (window, shell) = open_at(cx, width, height);
        cx.update_window(window, |_, win, cx| {
            go(&shell, Route::Timeline, win, cx);
            win.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            let middle = (52. + height) / 2.;
            let date = win.find("older-snapshot").bounds();
            assert!(
                (date.top().as_f32() - middle).abs() < 24.,
                "{height}: {date:?}"
            );
            let mut right = px(0.);
            for ix in 0..5usize {
                let card = win.find(("since", ix)).bounds();
                assert!(card.bottom() <= px(height), "{height}: {card:?}");
                assert!(card.left() >= right, "{width}: the cards overlap");
                assert!(card.size.height > px(90.), "{height}: {card:?}");
                right = card.right();
            }
            let z = zoom(win);
            assert_eq!(z > 1.1, height > 1000., "{height}: text grows by {z}");
            assert!(right <= px(width));
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn unit_the_first_snapshot_shows_what_it_holds_and_not_what_changed(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| {
        go(&shell, Route::Timeline, win, cx);
        win.render_frame(cx);
        let last = shell
            .read(cx)
            .workspace
            .as_ref()
            .unwrap()
            .estate
            .history
            .len()
            - 1;
        win.click(("snapshot-row", last), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        assert!(ws.estate.previous().is_none());
        assert!(win.try_find(("since", 0usize)).is_none());
        assert!(win.try_find("since-all").is_none());
        // Its cards are what it holds, and each opens the list of that.
        for ix in 0..4usize {
            assert!(win.find(("holds", ix)).bounds().bottom() <= px(590.));
        }
        // It is the first of several, so nothing waits for a second.
        assert!(win.try_find("next-snapshot").is_none());
        assert!(win.find("newer-snapshot").visible());
    })
    .unwrap();
}

#[test]
fn unit_stops_share_the_width_and_never_overlap() {
    // Six months apart by about the same: each has nearly a sixth.
    let even: Vec<_> = (0..6).rev().map(|n| n * 30 * DAY).collect();
    let stops = spread(&even, 0.163);
    assert!(span(&stops) > 0.16, "{}", span(&stops));
    // Two in one day leave the least to each, and one alone is not the whole width.
    assert!(span(&spread(&[90 * DAY, 90 * DAY - 60, 0], 0.2)) >= 0.199);
    assert_eq!(span(&[0.25]), WIDEST);
}

/// A tenant's first collection: one bar, and a place for the next.
#[gpui_kit::test]
fn unit_a_single_collection_leads_to_the_next_one(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.db");
    let store = Store::open(&path).unwrap();
    let snap = store.create_snapshot("tenant", None).unwrap();
    let vm = azdocs::collect::ingest::resource_from_row(&serde_json::json!({
        "id": "/subscriptions/s/resourceGroups/g/providers/Microsoft.Compute/virtualMachines/vm",
        "name": "vm", "subscriptionId": "s", "resourceGroup": "g",
        "type": "Microsoft.Compute/virtualMachines", "location": "uksouth"
    }))
    .unwrap();
    store.insert_resources(&snap.id, &[vm]).unwrap();
    store
        .set_snapshot_status(&snap.id, azdocs::model::SnapshotStatus::Complete)
        .unwrap();
    drop(store);
    let (window, shell) = open_at(cx, 960., 590.);
    cx.update_window(window, |_, win, cx| {
        shell.update(cx, |s, cx| {
            let source = Source {
                path: Some(path),
                snapshot: None,
            };
            s.load(source, win, cx)
        })
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        go(&shell, Route::Timeline, win, cx);
        let stop = win.find(("snapshot-row", 0usize)).bounds();
        let next = win.find("next-snapshot").bounds();
        assert!(stop.right() < next.left());
        assert!(next.right() <= px(960.));
        assert!(win.find(("holds", 0usize)).visible());
        assert!(win.try_find(("since", 0usize)).is_none());
        win.click("next-snapshot", cx);
        assert_eq!(shell.read(cx).route, Route::Collect);
    })
    .unwrap();
}
