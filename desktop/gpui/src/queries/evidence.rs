//! Resolve the snapshot's evidence only when its disclosure is opened. A resource
//! change drops the keyed view, so a slow read cannot overwrite the next record.
use super::*;
use azdocs::report::posture::EvidenceTable;
use gpui_kit::component::Disableable;
use std::collections::HashSet;

pub(crate) fn collected(estate: Arc<Estate>, ix: usize) -> impl IntoElement {
    Collected { estate, ix }
}

#[derive(IntoElement)]
struct Collected {
    estate: Arc<Estate>,
    ix: usize,
}

impl RenderOnce for Collected {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::from(format!(
            "collected-{:p}-{}",
            Arc::as_ptr(&self.estate),
            self.ix
        ));
        window.use_keyed_state(key, cx, |_, cx| {
            Evidence::new(self.estate, Some(self.ix), cx)
        })
    }
}

pub(super) struct Evidence {
    estate: Arc<Estate>,
    resource: bool,
    tables: Option<anyhow::Result<Vec<EvidenceTable>>>,
    pages: Vec<usize>,
    sources: HashSet<usize>,
    _load: Task<()>,
}

fn detail_columns(rows: &[Value], join: &str) -> Vec<String> {
    columns(rows)
        .into_iter()
        .filter(|c| {
            let key = c.as_str();
            !matches!(
                key,
                "id" | "subscriptionId" | "resourceGroup" | "location" | "type"
            ) && key != join
                && !(join == "id" && key == "name")
        })
        .collect()
}

fn resource_tables(estate: &Estate, ix: usize) -> anyhow::Result<Vec<EvidenceTable>> {
    Ok(estate
        .collected(ix)?
        .into_iter()
        .map(|(key, join, rows)| {
            let columns = detail_columns(&rows, &join);
            EvidenceTable {
                title: humanize(&key),
                key,
                status: String::new(),
                note: String::new(),
                rows: rows
                    .iter()
                    .map(|row| columns.iter().map(|c| cell_to_string(row.get(c))).collect())
                    .collect(),
                columns,
            }
        })
        .collect())
}

impl Evidence {
    pub(super) fn new(estate: Arc<Estate>, ix: Option<usize>, cx: &mut Context<Self>) -> Self {
        let data = estate.clone();
        let labels = cx.global::<crate::theme::Words>().0.clone();
        let job = cx.background_spawn(async move {
            match ix {
                Some(ix) => resource_tables(&data, ix),
                None => data.summaries(&labels),
            }
        });
        let load = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.pages = vec![0; result.as_ref().map_or(0, Vec::len)];
                s.tables = Some(result);
                cx.notify();
            });
        });
        Self {
            estate,
            resource: ix.is_some(),
            tables: None,
            pages: Vec::new(),
            sources: HashSet::new(),
            _load: load,
        }
    }

    fn table(&self, i: usize, table: &EvidenceTable, cx: &Context<Self>) -> impl IntoElement {
        let w = &words(cx).desktop;
        let p = palette(cx);
        let total = table.rows.len();
        let page = &w.overview.atlas;
        let size = if self.resource { 1 } else { 10 };
        let start = self.pages[i] * size;
        let end = (start + size).min(total);
        let mut block = v_flex()
            .id(("dataset", i))
            .p_4()
            .gap_2()
            .border_b_1()
            .border_color(p.line)
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(table.title.clone()),
                    )
                    .when(total > 0, |v| v.child(count(total, cx))),
            );
        if !self.resource {
            block = block
                .child(div().text_sm().child(table.status.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.secondary)
                        .child(table.note.clone()),
                );
        } else {
            let run = self.estate.runs.iter().find(|r| r.query_name == table.key);
            if let Some(run) = run {
                if let Some(err) = &run.error {
                    block = block.child(div().text_color(p.danger).text_xs().child(err.clone()));
                } else if let (Some(rows), Some(ms)) = (run.row_count, run.duration_ms) {
                    block = block.child(
                        div()
                            .text_color(p.secondary)
                            .text_xs()
                            .child(fill(&w.history.run_detail, &[("rows", &rows), ("ms", &ms)])),
                    );
                }
            }
            let open = self.sources.contains(&i);
            block = block.child(
                Button::new(("show-source", i))
                    .small()
                    .ghost()
                    .icon(Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }))
                    .label(w.inventory.provenance.clone())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.sources.remove(&i) {
                            s.sources.insert(i);
                        }
                        cx.notify();
                    })),
            );
            if open {
                block = if let Some(value) = run.and_then(|r| r.provenance.as_ref()) {
                    block.child(field(
                        &w.inventory.provenance,
                        &serde_json::to_string_pretty(value).unwrap_or_default(),
                        cx,
                    ))
                } else {
                    block.child(
                        div()
                            .text_xs()
                            .text_color(p.secondary)
                            .child(w.inventory.provenance_missing.clone()),
                    )
                };
            }
        }
        if total > size {
            block = block.child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        Button::new(("evidence-prev", i))
                            .small()
                            .ghost()
                            .disabled(start == 0)
                            .tooltip(page.previous.clone())
                            .icon(Icon::new(IconName::ArrowLeft))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.pages[i] = s.pages[i].saturating_sub(1);
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(p.secondary).child(fill(
                        &page.page,
                        &[("start", &(start + 1)), ("end", &end), ("total", &total)],
                    )))
                    .child(
                        Button::new(("evidence-next", i))
                            .small()
                            .ghost()
                            .disabled(end == total)
                            .tooltip(page.next.clone())
                            .icon(Icon::new(IconName::ArrowRight))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if end < total {
                                    s.pages[i] += 1;
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        if total > 0 && self.resource {
            block = block.children(
                table
                    .columns
                    .iter()
                    .zip(&table.rows[start])
                    .map(|(key, value)| field(key, value, cx)),
            );
        } else if total > 0 {
            let width = table.columns.len() as f32 * 144.;
            let row = |values: &[String]| {
                h_flex()
                    .min_w(px(width))
                    .w_full()
                    .items_start()
                    .py_2()
                    .text_xs()
                    .children(
                        values
                            .iter()
                            .map(|value| div().flex_1().min_w_0().px_2().child(value.clone())),
                    )
            };
            block = block.child(
                div()
                    .id(("summary-grid", i))
                    .w_full()
                    .overflow_x_scrollbar()
                    .child(
                        row(&table.columns)
                            .bg(p.track)
                            .text_color(p.secondary)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .children(
                        table.rows[start..end]
                            .iter()
                            .map(|values| row(values).border_b_1().border_color(p.line)),
                    ),
            );
        }
        block
    }
}

impl Render for Evidence {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let w = &words(cx).desktop;
        let p = palette(cx);
        let mut root = v_flex().w_full().bg(p.panel).text_xs();
        root = if self.resource {
            root.child(
                section(cx)
                    .child(caption(&w.record.collected_title, cx))
                    .child(
                        div()
                            .text_color(p.secondary)
                            .child(w.record.collected_detail.clone()),
                    ),
            )
        } else {
            root.child(section(cx).child(caption(&w.inventory.summaries, cx)))
        };
        match &self.tables {
            None => root.child(div().p_4().child(if self.resource {
                w.record.loading_collected.clone()
            } else {
                w.inventory.reading.clone()
            })),
            Some(Err(error)) => {
                root.child(div().p_4().text_color(p.danger).child(error.to_string()))
            }
            Some(Ok(tables)) if tables.is_empty() => root.child(
                div()
                    .p_4()
                    .text_color(p.secondary)
                    .child(w.record.no_collected.clone()),
            ),
            Some(Ok(tables)) => {
                root.children(tables.iter().enumerate().map(|(i, t)| self.table(i, t, cx)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::resource_tables;
    use crate::data::{Estate, Source};
    use azdocs::labels::Labels;

    #[test]
    fn unit_resource_detail_keeps_child_names_and_omits_repeated_parent_columns() {
        let labels = Labels::builtin().unwrap();
        let estate = Estate::load(Source::default(), &labels).unwrap();
        let subnet = &estate.query("subnets").unwrap()[0];
        let ix = estate.query_resource("subnets", subnet).unwrap();
        let tables = resource_tables(&estate, ix).unwrap();
        let table = |name: &str| tables.iter().find(|t| t.key == name).unwrap();
        let children = table("subnets");
        assert_eq!(children.columns[0], "name");
        assert_eq!(children.rows[0][0], subnet["name"]);
        assert!(!children.columns.iter().any(|c| c == "vnetId"));
        let parent = table("virtual_networks");
        assert!(!parent.columns.iter().any(|c| c == "name" || c == "id"));
        assert!(!estate.summaries(&labels).unwrap().is_empty());
    }
}
