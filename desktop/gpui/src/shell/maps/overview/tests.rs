use super::{Comparison, Estate, Fit, Labels, Route, Source, Summary};
use crate::shell::tests::{open, open_at};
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
fn unit_review_ranks_checks_connections_and_subscriptions() {
    let labels = Labels::builtin().unwrap();
    let estate = Estate::load(Source::default(), &labels).unwrap();
    let review = Summary::new(&estate, &labels);
    let checks: Vec<_> = review
        .checks
        .iter()
        .map(|c| (estate.findings[c.finding].query_name.as_str(), c.count))
        .collect();
    assert_eq!(
        checks[2..],
        [
            ("web_app_https_only_disabled", 1),
            ("missing_required_tags", 2),
            ("unassociated_nsgs", 1),
        ]
    );
    assert_eq!(
        review.checks.iter().map(|c| c.count).sum::<usize>(),
        estate.findings.len()
    );
    // Two different checks, though the first may have failed more than once.
    let names = review
        .priority
        .iter()
        .take(Fit::LEAST.priority)
        .map(|&ix| &estate.findings[ix].query_name)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(names.len(), 2);
    assert!(
        review
            .busiest
            .is_sorted_by_key(|&(_, n)| std::cmp::Reverse(n))
    );
    let shares: Vec<_> = review
        .shares
        .iter()
        .map(|s| (s.resources, s.findings, s.tagged))
        .collect();
    assert_eq!(shares, [(13, 3, 13), (2, 3, 0)]);
}

#[gpui_kit::test]
fn unit_overview_check_opens_its_findings(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 1380., 1400.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        shell.update(cx, |s, cx| s.workspace_route(Route::Overview, win, cx));
        win.render_frame(cx);
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let summary = Summary::new(&ws.estate, crate::theme::words(cx));
        win.click(("brief-check", summary.checks[3].finding), cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
    })
    .unwrap();
    // The list loads in the background, and has to keep the choice.
    cx.run_until_parked();
    cx.update(|cx| {
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let summary = Summary::new(&ws.estate, crate::theme::words(cx));
        assert_eq!(ws.reviews[0].read(cx).shown(), summary.checks[3].count);
    });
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
    assert_eq!(diff.date, "16 Aug 2026 · 09:40");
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
    let (window, shell) = open_at(cx, 1380., 1400.);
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

/// Nothing on the Overview waits behind a tab, a toggle or a setting.
#[gpui_kit::test]
fn unit_overview_shows_every_panel_without_a_toggle(cx: &mut TestAppContext) {
    let (window, shell) = open_at(cx, 1380., 1400.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        shell.update(cx, |s, cx| s.workspace_route(Route::Overview, win, cx));
        win.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find(("brief-metric", Route::Estate as usize)).visible());
        for level in 0..4usize {
            assert!(win.find(("brief-level", level)).visible());
        }
        for change in 0..3usize {
            assert!(win.find(("delta", change)).visible());
        }
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let summary = Summary::new(&ws.estate, crate::theme::words(cx));
        for &ix in summary.priority.iter().take(Fit::LEAST.priority) {
            assert!(win.find(("priority", ix)).visible());
        }
        for share in summary.shares.iter().take(Fit::LEAST.list) {
            assert!(
                win.find(("brief-subscription", share.subscription))
                    .visible()
            );
        }
        for &ix in summary.groups.iter().take(Fit::LEAST.list) {
            assert!(win.find(("brief-group", ix)).visible());
        }
        for &(ix, _) in summary.types.iter().take(Fit::LEAST.types) {
            assert!(win.find(("dashboard-type", ix)).visible());
        }
        for &ix in &summary.gaps {
            assert!(win.find(("brief-gap", ix)).visible());
        }
        for &(ix, _) in summary.busiest.iter().take(Fit::LEAST.list) {
            assert!(win.find(("brief-connected", ix)).visible());
        }
        for check in &summary.checks[2..] {
            assert!(win.find(("brief-check", check.finding)).visible());
        }
        for id in [
            "dashboard-health",
            "details",
            "dashboard-map",
            "all-findings",
            "changes-open",
            "brief-governance",
            "brief-groups",
            "brief-checks",
            "browse-types",
        ] {
            assert!(win.find(id).visible(), "{id} is not on the Overview");
        }
    })
    .unwrap();
}

#[test]
fn unit_a_bigger_window_shows_more_and_leaves_checks_for_their_list() {
    let least = Fit::new(-20., 2, 29);
    assert_eq!((least.priority, least.types, least.list), (2, 5, 3));
    let big = Fit::new(60., 1, 29);
    assert!(big.priority > 2 && big.types > 5 && big.list > 3);
    assert_eq!(Fit::new(60., 1, 5).priority, 2);
}

/// The page has no width or height at which it stops.
#[gpui_kit::test]
fn unit_overview_fills_a_very_large_window(cx: &mut TestAppContext) {
    let (window, _) = open_at(cx, 3000., 1700.);
    cx.update_window(window, |_, win, cx| win.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find("details").bounds().right() > gpui_kit::px(2900.));
        let checks = win.find("brief-checks").bounds();
        let governance = win.find("brief-governance").bounds();
        assert_eq!(checks.top(), governance.top(), "one line of lists");
        assert!(checks.right() > gpui_kit::px(2900.));
    })
    .unwrap();
}
