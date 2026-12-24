//! Stored query rows are fetched on demand. Only one result set is retained.
use crate::{
    components::*,
    data::Estate,
    theme::{palette, words},
};
use azdocs::{
    labels::fill,
    model::rows::{cell_to_string, columns},
};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, InputState},
        scroll::ScrollableElement,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::Value;
use std::sync::Arc;

mod evidence;
pub(crate) use evidence::collected;

/// Where to go from here.
pub(crate) enum Leave {
    Resource {
        id: String,
        /// Its place on the map, rather than its record.
        map: bool,
    },
    /// Back to the list this was opened from.
    Collected,
}
impl EventEmitter<Leave> for Queries {}

#[derive(Default)]
struct IndexedRows {
    rows: Vec<Value>,
    columns: Vec<String>,
    search: Vec<String>,
}

impl IndexedRows {
    fn new(rows: Vec<Value>) -> Self {
        Self {
            columns: columns(&rows),
            search: rows
                .iter()
                .map(|row| row.to_string().to_lowercase())
                .collect(),
            rows,
        }
    }

    fn matching(&self, query: &str) -> Vec<usize> {
        if query.is_empty() {
            return (0..self.rows.len()).collect();
        }
        self.search
            .iter()
            .enumerate()
            .filter_map(|(ix, text)| text.contains(query).then_some(ix))
            .collect()
    }
}

pub(crate) struct QueryHistory {
    current: Option<String>,
    evidence: bool,
    search: SharedString,
    summaries: bool,
    selected: Option<usize>,
    scroll: Point<Pixels>,
}

pub(crate) struct Queries {
    restoring: Option<QueryHistory>,
    estate: Arc<Estate>,
    current: Option<String>,
    evidence: bool,
    raw: bool,
    search: Entity<InputState>,
    indexed: Arc<IndexedRows>,
    filtering: Option<Task<()>>,
    summaries: bool,
    summary_view: Option<Entity<evidence::Evidence>>,
    visible: Vec<usize>,
    selected: Option<usize>,
    load: Option<Task<()>>,
    error: Option<String>,
    scroll: UniformListScrollHandle,
    _changes: Subscription,
}

impl Queries {
    pub fn new(estate: Arc<Estate>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = words(cx).desktop.estate.query_search.clone();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let changes = cx.subscribe(&search, |s, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                s.restoring = None;
                s.filter(cx);
            }
        });
        Self {
            estate,
            restoring: None,
            current: None,
            evidence: false,
            raw: false,
            search,
            indexed: Default::default(),
            filtering: None,
            summaries: false,
            summary_view: None,
            visible: vec![],
            selected: None,
            load: None,
            error: None,
            scroll: UniformListScrollHandle::new(),
            _changes: changes,
        }
    }
    pub(crate) fn has_detail(&self) -> bool {
        self.evidence || self.selected.is_some()
    }
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if self.evidence {
            self.evidence = false;
        } else {
            self.selected = None;
        }
        cx.notify();
    }
    pub(crate) fn history(&self, cx: &App) -> QueryHistory {
        QueryHistory {
            current: self.current.clone(),
            evidence: self.evidence,
            search: self.search.read(cx).value(),
            summaries: self.summaries,
            selected: self.selected,
            scroll: self.scroll.0.borrow().base_handle.offset(),
        }
    }
    pub(crate) fn restore(
        &mut self,
        history: QueryHistory,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search
            .update(cx, |v, cx| v.set_value(history.search.clone(), win, cx));
        let changed = self.current != history.current;
        if changed && let Some(name) = &history.current {
            self.fetch(name.clone(), cx);
        }
        self.evidence = history.evidence;
        self.summaries = history.summaries;
        self.restoring = Some(history);
        if self.load.is_none() {
            self.filter(cx);
        }
        cx.notify();
    }
    pub fn open(&mut self, name: &str, win: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |v, cx| v.set_value("", win, cx));
        self.evidence = false;
        self.fetch(name.to_owned(), cx);
    }
    pub fn open_summaries(&mut self, cx: &mut Context<Self>) {
        self.summaries = true;
        cx.notify();
    }
    pub fn activate(&mut self, cx: &mut Context<Self>) {
        if self.current.is_none()
            && !self.summaries
            && let Some(name) = self.estate.inventory.values().flatten().next()
        {
            self.fetch(name.clone(), cx);
        }
    }
    fn fetch(&mut self, name: String, cx: &mut Context<Self>) {
        self.restoring = None;
        self.current = Some(name.clone());
        self.raw = false;
        self.error = None;
        self.selected = None;
        self.filtering = None;
        self.summaries = false;
        self.indexed = Default::default();
        self.visible.clear();
        let estate = self.estate.clone();
        let job = cx.background_spawn(async move {
            crate::work::deep(move || estate.query(&name).map(IndexedRows::new))
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.load = None;
                match result {
                    Ok(rows) => {
                        s.indexed = Arc::new(rows);
                        s.filter(cx);
                    }
                    Err(error) => s.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn filter(&mut self, cx: &mut Context<Self>) {
        let q = self.search.read(cx).value().trim().to_lowercase();
        // Dropping the previous foreground task detaches its result even if the
        // worker has already started scanning a previous table or search.
        self.filtering = None;
        if self.indexed.rows.len() <= 512 || q.is_empty() {
            self.show(self.indexed.matching(&q), cx);
            return;
        }
        let indexed = self.indexed.clone();
        let job = cx.background_spawn(async move { indexed.matching(&q) });
        self.filtering = Some(cx.spawn(async move |this, cx| {
            let visible = job.await;
            let _ = this.update(cx, |s, cx| {
                s.filtering = None;
                s.show(visible, cx);
            });
        }));
    }

    fn show(&mut self, visible: Vec<usize>, cx: &mut Context<Self>) {
        self.visible = visible;
        if let Some(history) = self.restoring.take() {
            self.selected = history.selected.filter(|ix| self.visible.contains(ix));
            let mut scroll = self.scroll.0.borrow_mut();
            scroll.deferred_scroll_to_item = None;
            scroll.base_handle.set_offset(history.scroll);
        } else {
            self.selected = None;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }
}
impl Queries {
    /// The way back, and what is open.
    fn bar(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        h_flex()
            .flex_none()
            .px_4()
            .py_2()
            .gap_2()
            .border_b(HAIR)
            .border_color(p.line)
            .child(
                plain("back-collected")
                    .icon(Icon::new(IconName::ChevronLeft).small())
                    .label(words(cx).gpui.timeline_page.collected.clone())
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Leave::Collected))),
            )
    }

    /// A query with the number of rows it stored.
    fn option(&self, name: &str, cx: &App) -> String {
        let t = &words(cx).desktop.inventory;
        let label = display_key(name, cx);
        let run = self.estate.runs.iter().find(|r| r.query_name == name);
        let Some(n) = run.and_then(|r| r.row_count) else {
            return label;
        };
        let rows = fill(t.row_count.pick(n as usize), &[("count", &n)]);
        fill(&t.query_option, &[("name", &label), ("rows", &rows)])
    }
}
impl Render for Queries {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let w = &words(cx).desktop;
        let p = palette(cx);
        let t = &w.inventory;
        let estate = &self.estate;
        let side = self.bar(cx);
        let page = v_flex()
            .items_stretch()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas);
        if self.summaries {
            let view = self
                .summary_view
                .get_or_insert_with(|| {
                    cx.new(|cx| evidence::Evidence::new(self.estate.clone(), None, cx))
                })
                .clone();
            return page
                .child(
                    side.child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(words(cx).desktop.inventory.summaries.clone()),
                    ),
                )
                .child(
                    div()
                        .id("summary-scroll")
                        .flex_1()
                        .overflow_y_scrollbar()
                        .child(view),
                );
        }
        let Some((current, category, names)) = self.current.as_ref().and_then(|current| {
            estate
                .inventory
                .iter()
                .find(|(_, v)| v.contains(current))
                .map(|(k, v)| (current, k, v))
        }) else {
            return page
                .child(side)
                .child(empty(&t.empty_title, &t.empty_detail, cx));
        };
        let mut options = vec![];
        for (key, names) in &estate.inventory {
            options.push(MenuEntry::Section(display_key(key, cx)));
            options.extend(names.iter().map(|name| MenuEntry::Item {
                label: self.option(name, cx),
                value: name.clone(),
                selected: name == current,
            }));
        }
        let side = side
            .child(grouped_picker(
                plain("query")
                    .max_w(px(360.))
                    .label(self.option(current, cx)),
                options,
                cx.processor(|s, name, _, cx| s.fetch(name, cx)),
            ))
            .child(div().flex_1())
            .child(caption(
                &fill(
                    &t.position,
                    &[
                        (
                            "index",
                            &(names.iter().position(|n| n == current).unwrap_or_default() + 1),
                        ),
                        ("total", &names.len()),
                        ("category", &display_key(category, cx)),
                    ],
                ),
                cx,
            ));
        let mut root = v_flex()
            .flex_1()
            .min_w_0()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(search(
                        "row-search",
                        &self.search,
                        &w.estate.query_search,
                        cx,
                    )))
                    .child(
                        plain("provenance")
                            .icon(
                                Icon::new(if self.evidence {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .small(),
                            )
                            .label(t.provenance.clone())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.evidence ^= true;
                                cx.notify()
                            })),
                    ),
            )
            .when_some(estate.descriptions.get(current), |v, text| {
                v.child(div().text_color(p.secondary).child(text.clone()))
            });
        let wrap = |body: Div| {
            v_flex()
                .items_stretch()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .bg(p.sheet)
                .child(side)
                .child(body)
        };
        if self.load.is_some() {
            return wrap(root.child(empty(&w.inventory.reading, "", cx)));
        }
        if let Some(error) = &self.error {
            return wrap(root.child(empty(&w.errors.generic, error, cx)));
        }
        if self.evidence {
            let mut details = v_flex().p_3().gap_2();
            if let Some(run) = self.estate.runs.iter().find(|r| r.query_name == *current) {
                if let (Some(rows), Some(ms)) = (run.row_count, run.duration_ms) {
                    let rows = fill(
                        w.inventory.row_count.pick(rows as usize),
                        &[("count", &rows)],
                    );
                    details = details.child(
                        div()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(fill(&w.history.run_detail, &[("rows", &rows), ("ms", &ms)])),
                    );
                }
                if let Some(err) = &run.error {
                    details =
                        details.child(div().text_xs().text_color(p.danger_text).child(err.clone()));
                }
                if let Some(value) = &run.provenance {
                    if let Some(scope) = value["authorization_scope"].as_str() {
                        details = details.child(pair(&t.scope, display_key(scope, cx), cx));
                    }
                    if let Some(subs) = value["subscriptions"].as_array() {
                        let scope = if subs.is_empty() {
                            t.all_visible.clone()
                        } else {
                            subs.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        details = details.child(pair(&t.subscriptions, scope, cx));
                    }
                    if let Some(kql) = value["kql"].as_str() {
                        details = details.child(code_block(
                            "provenance-kql",
                            &words(cx).gpui.query_text,
                            kql,
                            cx,
                        ));
                    }
                    if let Some(urls) = value["source"]["urls"].as_array() {
                        details = details.child(field(
                            &t.source,
                            &urls
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("\n"),
                            cx,
                        ));
                    }
                    details = details.child(
                        choice("raw-provenance", self.raw, cx)
                            .self_start()
                            .label(w.findings.raw.clone())
                            .icon(Icon::new(if self.raw {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            }))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.raw = !s.raw;
                                cx.notify();
                            })),
                    );
                    if self.raw {
                        details = details.child(code_block(
                            "provenance-raw-json",
                            &w.inventory.provenance,
                            &serde_json::to_string_pretty(value).unwrap_or_default(),
                            cx,
                        ));
                    }
                } else {
                    details = details.child(
                        div()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(w.inventory.provenance_missing.clone()),
                    );
                }
            } else {
                details = details.child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(w.inventory.provenance_missing.clone()),
                );
            }
            root = root.child(
                div()
                    .id("query-evidence")
                    .max_h(rems(16.))
                    .rounded(px(10.))
                    .border(HAIR)
                    .border_color(p.border)
                    .bg(p.canvas)
                    .overflow_y_scrollbar()
                    .child(reveal("show-query", details)),
            );
        }
        if let Some(error) = estate
            .runs
            .iter()
            .find(|r| &r.query_name == current)
            .and_then(|r| r.error.as_deref())
        {
            root = root.child(
                div()
                    .text_color(p.danger_text)
                    .child(fill(&t.failed, &[("error", &error)])),
            );
            if self.indexed.rows.is_empty() {
                return wrap(root);
            }
        }
        if self.visible.is_empty() {
            return wrap(root.child(empty(
                if self.indexed.rows.is_empty() {
                    &t.no_rows
                } else {
                    &t.no_search_rows
                },
                "",
                cx,
            )));
        }
        let named = self.indexed.columns.iter().any(|k| k == "name");
        let mut cols = self
            .indexed
            .columns
            .iter()
            .filter(|k| !named || *k != "id")
            .cloned()
            .collect::<Vec<_>>();
        if cols.is_empty() {
            cols.push(words(cx).common.columns.value.clone());
        }
        let cell = |v: String| div().flex_1().min_w(px(132.)).truncate().px_3().child(v);
        let width = cols.len() as f32 * 132.;
        let heading = h_flex()
            .w_full()
            .h_7()
            .flex_none()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.secondary)
            .border_b(HAIR)
            .border_color(p.line)
            .children(cols.iter().map(|k| cell(display_key(k, cx))));
        let list = uniform_list(
            "query-rows",
            self.visible.len(),
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| {
                        let ix = s.visible[pos];
                        let row = &s.indexed.rows[ix];
                        let active = s.selected == Some(ix);
                        h_flex()
                            .id(("query-row", ix))
                            .test_support()
                            .w_full()
                            .h(px(32.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .when(active, |v| v.bg(p.selection).text_color(p.on_fill))
                            .when(!active, |v| v.hover(|v| v.bg(p.hover)))
                            .children(cols.iter().map(|k| {
                                cell(cell_to_string(if row.is_object() {
                                    row.get(k)
                                } else {
                                    Some(row)
                                }))
                            }))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.selected = (!active).then_some(ix);
                                cx.notify()
                            }))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let table = div()
            .id(SharedString::from(format!("grid-{current}")))
            .flex_1()
            .min_h_0()
            .overflow_x_scrollbar()
            .child(
                v_flex()
                    .min_w(px(width))
                    .w_full()
                    .h_full()
                    .child(heading)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(list)
                            .vertical_scrollbar(&self.scroll),
                    ),
            );
        let mut body = h_flex().items_stretch().flex_1().min_h_0().child(table);
        if let Some(ix) = self.selected {
            let row_val = &self.indexed.rows[ix];
            let resource = estate.query_resource(current, row_val);
            let row_title = row_val
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| display_key(current, cx));
            let fields = v_flex()
                .p_4()
                .gap_2p5()
                .when_some(resource, |v, ri| {
                    let resource = &estate.rows[ri].resource;
                    let id = resource.id.clone();
                    let place = id.clone();
                    let open = plain("query-open-resource")
                        .label(w.topology.graph.open_record.clone())
                        .tooltip(resource.name.clone())
                        .icon(Icon::new(IconName::ArrowRight).small())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(Leave::Resource {
                                id: id.clone(),
                                map: false,
                            })
                        }));
                    let map = plain("query-map")
                        .label(words(cx).gpui.show_map.clone())
                        .icon(Icon::new(IconName::Network).small())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(Leave::Resource {
                                id: place.clone(),
                                map: true,
                            })
                        }));
                    v.child(h_flex().flex_wrap().gap_2().child(open).child(map))
                })
                .children(self.indexed.columns.iter().filter_map(|k| {
                    let raw = row_val.get(k);
                    let text = cell_to_string(raw);
                    if text.trim().is_empty() {
                        return None;
                    }
                    let label = display_key(k, cx);
                    if raw.is_some_and(|v| v.is_object() || v.is_array()) || text.len() > 64 {
                        let formatted = raw
                            .filter(|v| v.is_object() || v.is_array())
                            .and_then(|v| serde_json::to_string_pretty(v).ok())
                            .unwrap_or(text);
                        Some(code_block(
                            SharedString::from(format!("qfield-{ix}-{k}")),
                            &label,
                            &formatted,
                            cx,
                        ))
                    } else {
                        Some(pair(&label, text, cx))
                    }
                }))
                .when(self.indexed.columns.is_empty(), |v| {
                    v.child(code_block(
                        SharedString::from(format!("qraw-{ix}")),
                        &words(cx).common.columns.value,
                        &row_val.to_string(),
                        cx,
                    ))
                });
            body = body.child(
                v_flex()
                    .w(px(320.))
                    .flex_none()
                    .bg(p.panel)
                    .border_l_1()
                    .border_color(p.line)
                    .child(
                        h_flex()
                            .flex_none()
                            .px_4()
                            .h_11()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .border_b_1()
                            .border_color(p.line)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_sm()
                                    .child(row_title),
                            )
                            .child(
                                Button::new("close-row")
                                    .accessibility_label(w.shell.dismiss.clone())
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::X))
                                    .on_click(cx.listener(|s, _, _, cx| s.close(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id(("record", ix))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .child(reveal(("fields", ix), fields)),
                    ),
            );
        }
        let mut status = fill(
            t.row_count.pick(self.visible.len()),
            &[("count", &self.visible.len())],
        );
        if let Some(ms) = estate
            .runs
            .iter()
            .find(|r| &r.query_name == current)
            .and_then(|r| r.duration_ms)
        {
            status += &fill(&t.collected_in, &[("ms", &ms)]);
        }
        wrap(
            root.child(body)
                .child(div().text_xs().text_color(p.secondary).child(status)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::IndexedRows;
    use serde_json::json;
    use std::time::Instant;

    #[test]
    fn unit_index_matches_nested_json_without_reserialising_rows_on_search() {
        for n in [1000, 10_000] {
            let rows = (0..n).map(|ix| json!({
                "id": format!("/subscriptions/acme/resourceGroups/demo/providers/Microsoft.Compute/virtualMachines/vm-{ix}"),
                "name": format!("vm-{ix}"), "tags": {"Owner":"Müller"}, "status":"Active"
            })).collect();
            let start = Instant::now();
            let indexed = IndexedRows::new(rows);
            let built = start.elapsed();
            let bytes = indexed.search.capacity() * size_of::<String>()
                + indexed.search.iter().map(String::capacity).sum::<usize>();
            let start = Instant::now();
            assert_eq!(indexed.matching("müller").len(), n);
            assert_eq!(indexed.matching("vm-90\""), [90]);
            assert!(indexed.matching("missing").is_empty());
            assert_eq!(indexed.matching("").len(), n);
            eprintln!(
                "{n} rows, index {bytes} bytes in {built:?}, three searches + clear {:?}",
                start.elapsed()
            );
        }
    }
}
