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
fn unit_review_opens_resource_and_returns_without_preparing_districts(cx: &mut TestAppContext) {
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
        win.render_frame(cx);
        assert!(win.find("copy-id").visible());
        win.press("secondary-[", cx);
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Overview);
        let maps = shell.read(cx).workspace.as_ref().unwrap().maps.read(cx);
        assert!(maps.atlas.data.is_none() && maps.atlas.pending.is_none());
        assert!(win.find("open-atlas").visible());
    })
    .unwrap();
}
