use super::{Comparison, Estate, Labels, Route, Source, Summary};
use crate::shell::tests::open;
use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};
use std::sync::Arc;

#[test]
fn unit_review_separates_findings_from_affected_resources() {
    let labels = Labels::builtin().unwrap();
    let estate = Estate::load(Source::default(), &labels).unwrap();
    let review = Summary::new(&estate, &labels);
    assert_eq!(review.severity, [2, 1, 3, 0]);
    assert_eq!(review.affected, 5);
    assert_eq!(review.emphasis, "Production.");
    assert_eq!((review.tagged, review.gaps.len()), (13, 2));
}

#[test]
fn unit_review_omits_subscription_when_a_high_finding_is_unlinked() {
    let labels = Labels::builtin().unwrap();
    let mut estate = Estate::load(Source::default(), &labels).unwrap();
    Arc::get_mut(&mut estate).unwrap().findings[1].resource_id = None;
    let review = Summary::new(&estate, &labels);
    assert_eq!(review.emphasis, labels.gpui.priority_spread);
}

#[test]
fn unit_review_comparison_counts_resource_changes_only() {
    let labels = Labels::builtin().unwrap();
    let estate = Estate::load(Source::default(), &labels).unwrap();
    let diff = Comparison::load(&estate).unwrap().unwrap();
    assert_eq!(diff.date, "16 Aug 2026");
    assert_eq!(diff.rows.map(|r| r.count), [2, 3, 1]);
}

#[gpui_kit::test]
fn unit_review_opens_evidence_and_returns_to_overview(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        crate::theme::Appearance::Light.apply(win, cx);
        win.render_frame(cx);
        win.press("secondary-1", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find(("brief-level", 0usize)).visible());
        win.click(("priority", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
        assert!(win.find("raw").visible());
        win.press("secondary-[", cx);
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Overview);
        win.click("details", cx);
        assert!(win.find("back-overview").visible());
        win.click("back-overview", cx);
        assert!(win.find("details").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_overview_group_directory_starts_with_all_subscriptions(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.press("secondary-1", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click("brief-groups", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let shell = shell.read(cx);
        assert_eq!(shell.route, Route::Explore);
        let maps = shell.workspace.as_ref().unwrap().maps.read(cx);
        let graph = &maps.scene.as_ref().unwrap().graph;
        assert_eq!(graph.lanes.len(), 2);
        assert!(graph.lanes.iter().all(|l| !l.expanded));
        win.click("toggle-tree", cx);
        assert!(win.find(("map-subscription", 0usize)).visible());
    })
    .unwrap();
}

#[test]
fn unit_trend_excludes_incomplete_and_later_snapshots() {
    let labels = Labels::builtin().unwrap();
    let mut estate = Estate::load(Source::default(), &labels).unwrap();
    let e = Arc::get_mut(&mut estate).unwrap();
    let mut newer = e.history[0].clone();
    newer.id = "later".into();
    e.history.insert(0, newer);
    let summary = Summary::new(e, &labels);
    assert_eq!(summary.trend, [1, 2]);
}

#[gpui_kit::test]
fn unit_dashboard_opens_the_exact_type_across_subscriptions(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let summary = Summary::new(&ws.estate, crate::theme::words(cx));
        let (ix, n) = summary.types[0];
        let kind = ws.estate.rows[ix].kind.clone();
        win.scroll(
            ("priority", 0usize),
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-700.))),
            cx,
        );
        win.click(("dashboard-type", ix), cx);
        assert_eq!(shell.read(cx).route, Route::Estate);
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let rows = ws.explorer.read(cx).linked_source().filtered.unwrap();
        assert_eq!(rows.len(), n);
        assert!(rows.iter().all(|&i| ws.estate.rows[i].kind == kind));
    })
    .unwrap();
}
