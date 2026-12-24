use super::{
    Grouping, Tab, TagFilter,
    charts::{Dim, Key},
};

use crate::shell::{
    Route,
    tests::{go, open},
};
use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};
#[gpui_kit::test]
fn unit_review_change_row_navigates_to_its_baseline(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Overview, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click(("delta", 0usize), cx);
        assert_eq!(shell.read(cx).route, Route::Changes);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert!(win.find(("change", 0usize)).visible());
        let review = shell.read(cx).workspace.as_ref().unwrap().reviews[2].read(cx);
        assert_eq!(review.base.as_deref(), Some("9d12c813-2026"));
        let names = review
            .visible
            .iter()
            .map(|ix| review.entries[*ix].title.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["pe-sql", "sql-prod"]);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_high_findings_restore_exact_connection_after_map(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let high = crate::theme::words(cx).common.severity.high.label.clone();
        ws.reviews[0]
            .clone()
            .update(cx, |s, cx| s.show_badge(None, Some(high), win, cx));
        win.render_frame(cx);
        assert!(win.try_find("select-all").is_none());
        win.click(("entry", 0usize), cx);
        win.click("connections-tab", cx);
        win.click("explore-resource", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Explore);
        assert!(win.find(("depth", 1usize)).visible());
        win.click("history-back", cx);
        win.render_frame(cx);
        assert_eq!(shell.read(cx).route, Route::Findings);
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[0].read(cx);
        assert_eq!(r.visible, [0, 1]);
        assert_eq!(r.selected, Some(0));
        assert!(r.drill.pane == Tab::Connections);
        assert!(win.find("explore-resource").visible());
        win.press("down", cx);
        assert_eq!(
            shell.read(cx).workspace.as_ref().unwrap().reviews[0]
                .read(cx)
                .selected,
            Some(1)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_grouped_checks_keep_each_occurrence_and_bulk_set_distinct(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1200.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[0].clone();
        r.update(cx, |s, cx| {
            s.drill.grouping = Some(Grouping::Check);
            s.apply(cx)
        });
        win.render_frame(cx);
        let pos = r
            .read(cx)
            .groups
            .iter()
            .position(|x| x.0 == "missing_required_tags")
            .unwrap();
        win.click(("grouped", pos), cx);
        assert_eq!(r.read(cx).visible.len(), 2);
        assert!(r.read(cx).marked.is_empty());
        win.click("select-rows", cx);
        win.click("select-all", cx);
        assert_eq!(r.read(cx).marked.len(), 2);
        win.click("back-to-groups", cx);
        assert!(r.read(cx).grouped());
        assert!(!r.read(cx).drill.marking);
        assert!(r.read(cx).marked.is_empty());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_changes_distinguish_a_removed_tag_from_a_false_setting(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1200.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Changes, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[2].clone();
        let i = r
            .read(cx)
            .entries
            .iter()
            .position(|e| e.title == "web-dev")
            .unwrap();
        let edited = &r.read(cx).entries[i].edits;
        assert!(
            edited
                .iter()
                .any(|(_, before, after)| before == "true" && after == "false")
        );
        assert!(edited.iter().any(|(_, before, after)| before == "platform"
            && after == &crate::theme::words(cx).desktop.history.removed));
        win.render_frame(cx);
        win.click(("change", i), cx);
        assert!(win.find("evidence-tab").visible());
        go(&shell, Route::Timeline, win, cx);
        assert!(win.find("query-health").visible());
        go(&shell, Route::Changes, win, cx);
        assert_eq!(r.read(cx).selected, Some(i));
        assert!(win.find(("change", i)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_tag_presence_and_audit_filters_use_their_own_denominators(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1250.);
    cx.update_window(window, |_, win, cx| go(&shell, Route::Governance, win, cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let r = ws.reviews[1].clone();
        let key = ws
            .estate
            .governance
            .top_keys
            .iter()
            .find(|k| k.key == "owner")
            .unwrap();
        let count = key.count;
        let name = key.key.clone();
        assert!(r.read(cx).drill.tag == TagFilter::Gaps);
        assert_eq!(r.read(cx).visible.len(), ws.estate.governance.non_compliant);
        let total = ws.estate.rows.len();
        r.update(cx, |s, cx| {
            s.tag_results(TagFilter::Key(name.clone(), true), win, cx)
        });
        assert_eq!(r.read(cx).visible.len(), count);
        r.update(cx, |s, cx| {
            s.tag_results(TagFilter::Key(name, false), win, cx)
        });
        assert_eq!(r.read(cx).visible.len(), total - count);
        let ix = r.read(cx).visible[0];
        win.render_frame(cx);
        win.click(("entry", ix), cx);
        assert!(win.find("copy-id").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_resource_link_resolves_the_requested_finding_and_back_restores_resource(
    cx: &mut TestAppContext,
) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        let ws = shell.read(cx).workspace.as_ref().unwrap();
        let ix = ws
            .estate
            .rows
            .iter()
            .position(|r| r.issues.len() > 1)
            .unwrap();
        let last = *ws.estate.rows[ix].issues.last().unwrap();
        shell.update(cx, |s, cx| {
            s.jump(crate::record::Jump::Resource(ix), win, cx)
        });
        win.render_frame(cx);
        win.click(("record-finding", last), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let shell = shell.read(cx);
        let last = *shell
            .workspace
            .as_ref()
            .unwrap()
            .estate
            .rows
            .iter()
            .find(|r| r.issues.len() > 1)
            .unwrap()
            .issues
            .last()
            .unwrap();
        assert_eq!(shell.route, Route::Findings);
        assert_eq!(
            shell.workspace.as_ref().unwrap().reviews[0]
                .read(cx)
                .selected,
            Some(last)
        );
        assert!(win.find("raw").visible());
        win.click("history-back", cx);
        assert!(win.find("copy-id").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_dashboard_severity_filters_keep_other_counts_in_scope(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        crate::theme::Appearance::Dark.apply(win, cx);
        win.render_frame(cx);
        win.click(("brief-level", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let review = shell.read(cx).workspace.as_ref().unwrap().reviews[0].clone();
        assert_eq!(review.read(cx).visible, [0, 1]);
        assert_eq!(review.read(cx).badge_counts.values().sum::<usize>(), 6);
        win.click("filter-medium", cx);
        assert_eq!(review.read(cx).visible, [2]);
        win.click("review-search", cx);
        win.input("nsg-app", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let review = shell.read(cx).workspace.as_ref().unwrap().reviews[0].clone();
        let matches = review.read(cx).badge_counts.values().sum::<usize>();
        assert!((1..6).contains(&matches));
        win.click("filter-all", cx);
        assert_eq!(review.read(cx).visible.len(), matches);
        win.press("secondary-[", cx);
        assert_eq!(shell.read(cx).route, Route::Overview);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_query_health_opens_expanded_from_dashboard(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        win.click("dashboard-health", cx);
        let review = shell.read(cx).workspace.as_ref().unwrap().reviews[3].read(cx);
        assert_eq!(shell.read(cx).route, Route::Timeline);
        assert!(review.health);
        assert!(win.find("query-health").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_chart_counts_match_the_list_each_one_opens(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[0].clone();
        let all = r.read(cx).entries.len();
        for (ranking, place) in [
            (Dim::Check, Dim::Group),
            (Dim::Category, Dim::Branch),
            (Dim::Kind, Dim::Group),
        ] {
            r.update(cx, |s, cx| {
                s.charts.ranking = ranking;
                s.charts.place = place;
                s.apply(cx);
                let options: Vec<_> = [(ranking, &s.charts.ranked), (place, &s.charts.places)]
                    .into_iter()
                    .flat_map(|(dim, slices)| {
                        slices.iter().map(move |v| (dim, v.key.clone(), v.total()))
                    })
                    .collect();
                for dim in [ranking, place] {
                    let sum: usize = options.iter().filter(|o| o.0 == dim).map(|o| o.2).sum();
                    assert_eq!(sum, all, "{dim:?} leaves none out");
                }
                for (dim, key, n) in options {
                    s.set_facet(dim, key.clone(), true, cx);
                    assert_eq!(s.visible.len(), n, "{dim:?} {key:?}");
                    s.set_facet(dim, key, false, cx);
                    assert_eq!(s.visible.len(), all);
                }
            });
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_chart_choice_keeps_the_others_in_view_and_can_be_removed(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[0].clone();
        let all = r.read(cx).visible.len();
        let checks = r.read(cx).charts.ranked.len();
        assert!(checks > 1);
        win.click(("rank", 0usize), cx);
        assert!(r.read(cx).visible.len() < all);
        assert_eq!(r.read(cx).charts.ranked.len(), checks);
        win.render_frame(cx);
        win.click(("facet", 0usize), cx);
        assert_eq!(r.read(cx).visible.len(), all);
        win.render_frame(cx);
        win.click(("cell", 0usize), cx);
        let s = r.read(cx);
        assert_eq!(s.visible.len(), s.charts.places[0].counts[0]);
        assert_eq!(
            s.charts.places[0].counts[0],
            s.badge_counts[&s.entries[0].badge]
        );
        win.click("review-charts", cx);
        win.render_frame(cx);
        assert!(win.try_find(("cell", 0usize)).is_none());
        assert!(win.find("filter-high").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_changes_chart_opens_each_area_with_its_own_kinds(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Changes, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[2].clone();
        let areas: Vec<_> = r
            .read(cx)
            .charts
            .ranked
            .iter()
            .map(|v| (v.key.clone(), v.total()))
            .collect();
        assert_eq!(
            areas.iter().map(|a| a.1).sum::<usize>(),
            r.read(cx).entries.len()
        );
        for (key, n) in areas {
            let Key::Name(name) = &key else {
                panic!("an area has a name")
            };
            assert_eq!(r.read(cx).totals[name], n);
            r.update(cx, |s, cx| s.set_facet(Dim::Category, key, true, cx));
            assert_eq!(r.read(cx).visible.len(), n);
            win.render_frame(cx);
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_tag_charts_keep_every_action_and_can_be_hidden(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 1380.);
    cx.update_window(window, |_, win, cx| go(&shell, Route::Governance, win, cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[1].clone();
        for id in ["audit-gaps", "governance-findings", "filter-tagged"] {
            assert!(win.try_find(id).is_some(), "{id}");
        }
        assert!(win.try_find(("branch-open", 0usize)).is_some());
        win.click(("missing-key", 0usize), cx);
        assert!(matches!(r.read(cx).drill.tag, TagFilter::Key(_, false)));
        win.click("review-charts", cx);
        assert!(win.try_find("audit-gaps").is_none());
        assert!(win.find("filter-tagged").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_filter_keeps_the_side_someone_is_working_on(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, 960.);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        go(&shell, Route::Findings, win, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let r = shell.read(cx).workspace.as_ref().unwrap().reviews[0].clone();
        win.click("filter-medium", cx);
        assert!(r.read(cx).charts_open());
        win.click(("entry", 2usize), cx);
        assert!(!r.read(cx).charts_open());
        win.click("filter-high", cx);
        assert_eq!(r.read(cx).selected, Some(0));
        win.click("review-charts", cx);
        assert!(r.read(cx).charts_open());
        assert_eq!(r.read(cx).visible, [0, 1]);
    })
    .unwrap();
}
