use super::{Explorer, Model, Scope, Sort, clipboard::selection_tsv};
use crate::{
    data::{Estate, Row, Source},
    theme::Appearance,
};
use azdocs::labels::Labels;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Modifiers, SharedString, TestAppContext,
    WindowBounds, WindowOptions, component::input::InputState, point, px, size,
    test::TestWindowExt,
};
use std::{sync::Arc, time::Instant};

struct EstateFrame(Entity<Explorer>);

impl gpui_kit::Render for EstateFrame {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{ParentElement, Styled};
        gpui_kit::component::v_flex()
            .w_full()
            .h(px(640.))
            .child(self.0.clone())
    }
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Explorer>) {
    let window = cx.update(|cx| {
        let labels = Arc::new(Labels::builtin().unwrap());
        let estate = Estate::load(Source::default(), &labels).unwrap();
        crate::init(cx, labels);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1380.), px(750.)),
                ))),
                ..Default::default()
            },
            cx,
            move |window, cx| {
                Appearance::Light.apply(window, cx);
                let search = cx.new(|cx| InputState::new(window, cx));
                let explorer = cx.new(|cx| Explorer::new(estate, search, window, cx));
                cx.new(|_| EstateFrame(explorer))
            },
        )
    });
    let (window, frame) = crate::shell::tests::opened(cx, window);
    (window, cx.update(|cx| frame.read(cx).0.clone()))
}

#[gpui_kit::test]
fn unit_table_copies_visible_selection_when_extended_and_toggled(cx: &mut TestAppContext) {
    let (window, explorer) = open(cx);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let estate = explorer.read(cx).model.estate.clone();
        let row = |ix: usize| SharedString::from(format!("row-{}", estate.rows[ix].resource.id));
        win.click(row(0), cx);
        win.press("shift-down", cx);
        win.click_with_modifiers(row(3), Modifiers::secondary_key(cx), cx);
        win.click_with_modifiers(row(1), Modifiers::secondary_key(cx), cx);
        assert_eq!(win.find(row(1)).selected(), Some(false));
        win.press("secondary-c", cx);
        let text = cx.read_from_clipboard().unwrap().text().unwrap();
        let names = text
            .lines()
            .map(|line| line.split('\t').next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "Resource",
                &estate.rows[0].resource.name,
                &estate.rows[3].resource.name
            ]
        );
        win.press("secondary-a", cx);
        win.click("copy-rows", cx);
        let text = cx.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(text.lines().count(), estate.rows.len() + 1);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_table_resizes_an_adjacent_pair_and_resets_on_double_click(cx: &mut TestAppContext) {
    let (window, _) = open(cx);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        let id = ("resize-resource-column", 0usize);
        let left = win.find(id).bounds().center();
        let right = win
            .find(("resize-resource-column", 1usize))
            .bounds()
            .center();
        win.drag(left, left + point(px(30.), px(0.)), cx);
        assert!(win.find(id).bounds().center().x > left.x + px(20.));
        assert_eq!(
            win.find(("resize-resource-column", 1usize))
                .bounds()
                .center(),
            right
        );
        win.double_click(id, cx);
        assert_eq!(win.find(id).bounds().center(), left);
    })
    .unwrap();
}

#[gpui_kit::test]
fn unit_history_restores_filters_scroll_and_selection_after_drill_through(cx: &mut TestAppContext) {
    let (window, explorer) = open(cx);
    cx.update_window(window, |_, win, cx| {
        win.render_frame(cx);
        explorer.update(cx, |s, cx| {
            s.search.update(cx, |i, cx| i.set_value("Sub", win, cx));
            s.search("Sub", win, cx);
            s.local.update(cx, |i, cx| i.set_value("Prod", win, cx));
            s.model.filters.local = "prod".into();
            s.sort_by(Sort::Type, cx);
            s.choose_row(0, false, false, win, cx);
        });
        win.render_frame(cx);
        win.press("end", cx);
        win.press("shift-up", cx);
        let scroll = explorer.read(cx).scroll.0.borrow().base_handle.offset();
        assert!(scroll.y < px(0.));
        let history = explorer.read(cx).history(cx);
        explorer.update(cx, |s, cx| s.open_row(0, win, cx));
        win.render_frame(cx);
        explorer.update(cx, |s, cx| s.restore(history, win, cx));
        win.render_frame(cx);
        let s = explorer.read(cx);
        assert_eq!(s.search.read(cx).value().as_ref(), "Sub");
        assert_eq!(s.local.read(cx).value().as_ref(), "Prod");
        assert_eq!(s.model.filters.local, "prod");
        assert!(s.model.filters.sort == Sort::Type);
        assert_eq!(s.model.selection.rows.len(), 2);
        assert_eq!(s.scroll.0.borrow().base_handle.offset(), scroll);
    })
    .unwrap();
}

#[test]
fn unit_selection_follows_new_order_and_drops_hidden_rows_when_filtered() {
    let labels = Labels::builtin().unwrap();
    let estate = Estate::load(Source::default(), &labels).unwrap();
    let mut model = Model::new(estate);
    model
        .selection
        .choose(&model.results.visible, 0, false, false);
    model
        .selection
        .choose(&model.results.visible, 3, true, false);
    model.filters.descending = true;
    model.filter();
    let copied = selection_tsv(&model, &labels);
    assert_eq!(
        copied.lines().nth(1).unwrap().split('\t').next().unwrap(),
        model.estate.rows[3].resource.name
    );
    model.filters.local = model.estate.rows[0].resource.name.to_lowercase();
    model.filter();
    assert_eq!(model.selection.active, Some(0));
    assert_eq!(model.selection.rows.len(), 1);
    model.filters.local.clear();
    model.filter();
    assert_eq!(model.selection.rows.len(), 1);
}

#[test]
#[ignore = "local Estate filter timing, run with --ignored --nocapture"]
fn unit_filter_times_search_clear_and_scope_on_large_estates() {
    let labels = Labels::builtin().unwrap();
    for size in [1_000, 10_000] {
        let mut estate = Estate::load(Source::default(), &labels).unwrap();
        let rows = &mut Arc::get_mut(&mut estate).unwrap().rows;
        let original = std::mem::take(rows);
        rows.extend((0..size).map(|i| {
            let row = &original[i % original.len()];
            let mut resource = row.resource.clone();
            resource.id.push_str(&format!("-{i}"));
            resource.name.push_str(&format!("-{i}"));
            Row {
                resource,
                group: row.group,
                kind: row.kind.clone(),
                location: row.location.clone(),
                issues: row.issues.clone(),
                links: vec![],
                search: format!("{}-{i}", row.search),
            }
        }));
        let mut model = Model::new(estate);
        for (name, query, scope) in [
            ("search", "prod", Scope::All),
            ("clear", "", Scope::All),
            ("scope", "", Scope::Group(0)),
        ] {
            let mut samples = Vec::new();
            for _ in 0..30 {
                let start = Instant::now();
                model.filters.local = query.into();
                model.filters.scope = scope;
                model.filter();
                samples.push(start.elapsed());
                std::hint::black_box(&model.results);
            }
            samples.sort_unstable();
            eprintln!("{size} {name} p50 {:?}, p95 {:?}", samples[15], samples[28]);
            assert!(!model.results.visible.is_empty());
        }
    }
}

#[test]
fn unit_missing_key_includes_partially_tagged_resources() {
    let mut estate = Estate::load(Source::default(), &Labels::builtin().unwrap()).unwrap();
    let rows = &mut Arc::get_mut(&mut estate).unwrap().rows;
    rows[0].resource.tags = Some(serde_json::json!({"env":"dev"}));
    rows[1].resource.tags = Some(serde_json::json!({"owner":"Platform"}));
    let mut model = Model::new(estate);
    model.filters.missing_key = Some("owner".to_owned());
    model.filter();
    assert!(model.results.visible.contains(&0));
    assert!(!model.results.visible.contains(&1));
}
