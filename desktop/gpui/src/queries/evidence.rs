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
    ix: Option<usize>,
    open: bool,
    tables: Option<anyhow::Result<Vec<EvidenceTable>>>,
    pages: Vec<usize>,
    sources: HashSet<usize>,
    _load: Option<Task<()>>,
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
        let mut this = Self {
            estate,
            ix,
            open: ix.is_none(),
            tables: None,
            pages: Vec::new(),
            sources: HashSet::new(),
            _load: None,
        };
        if this.open {
            this.load(cx);
        }
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self._load.is_some() || self.tables.is_some() {
            return;
        }
        let data = self.estate.clone();
        let ix = self.ix;
        let labels = cx.global::<crate::theme::Words>().0.clone();
        let job = cx.background_spawn(async move {
            crate::work::deep(move || match ix {
                Some(ix) => resource_tables(&data, ix),
                None => data.summaries(&labels),
            })
        });
        let load = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.pages = vec![0; result.as_ref().map_or(0, Vec::len)];
                s.tables = Some(result);
                cx.notify();
            });
        });
        self._load = Some(load);
    }

    fn table(&self, i: usize, table: &EvidenceTable, cx: &Context<Self>) -> impl IntoElement {
        let w = &words(cx).desktop;
        let p = palette(cx);
        let resource = self.ix.is_some();
        let total = table.rows.len();
        let page = &w.overview.atlas;
        let size = if resource { 5 } else { 10 };
        let start = self.pages[i] * size;
        let end = (start + size).min(total);
        let title = if resource {
            display_key(&table.key, cx)
        } else {
            table.title.clone()
        };
        let mut block = group(cx).id(("dataset", i)).py_2p5().gap_2().child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .when(resource, |v| v.text_xs())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .when(total > 0, |v| v.child(count(total, cx))),
        );
        if !resource {
            block = block.child(div().child(table.status.clone())).child(
                div()
                    .text_xs()
                    .text_color(p.secondary)
                    .child(table.note.clone()),
            );
        } else {
            let run = self.estate.runs.iter().find(|r| r.query_name == table.key);
            if let Some(err) = run.and_then(|r| r.error.as_ref()) {
                block = block.child(div().text_color(p.danger_text).text_xs().child(err.clone()));
            }
            let open = self.sources.contains(&i);
            block = block.child(
                Button::new(("show-source", i))
                    .xsmall()
                    .ghost()
                    .self_start()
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
                    block.child(code_block(
                        ("evidence-provenance", i),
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
                            .icon(Icon::new(IconName::ChevronLeft))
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
                            .icon(Icon::new(IconName::ChevronRight))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if end < total {
                                    s.pages[i] += 1;
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        if total > 0 && resource {
            for (offset, row) in table.rows[start..end].iter().enumerate() {
                let pairs: Vec<_> = table
                    .columns
                    .iter()
                    .zip(row)
                    .filter(|(_, value)| !value.trim().is_empty())
                    .map(|(key, value)| pair(&display_key(key, cx), value, cx))
                    .collect();
                if !pairs.is_empty() {
                    block = block.child(
                        v_flex()
                            .gap_1()
                            .py_1p5()
                            .when(offset > 0, |v| v.border_t(HAIR).border_color(p.line))
                            .children(pairs),
                    );
                }
            }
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
                            .border_b(HAIR)
                            .border_color(p.line)
                            .text_color(p.secondary)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .children(
                        table.rows[start..end]
                            .iter()
                            .map(|values| row(values).border_b(HAIR).border_color(p.line)),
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
        let resource = self.ix.is_some();
        let mut root = v_flex().w_full().gap_2().text_xs();
        if resource {
            let table_count = self
                .tables
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .map(Vec::len);
            let open = self.open;
            root = root.child(disclosure(
                "toggle-collected-detail",
                &w.record.collected_title,
                table_count,
                open,
                cx,
                cx.listener(|s, _, _, cx| {
                    s.open = !s.open;
                    if s.open {
                        s.load(cx);
                    }
                    cx.notify();
                }),
            ));
            if !open {
                return root;
            }
        } else {
            root = root
                .max_w(px(960.))
                .mx_auto()
                .px_4()
                .py_4()
                .child(caption(&w.inventory.summaries, cx).px_3());
        }
        match &self.tables {
            None => root.child(div().p_3().text_color(p.secondary).child(if resource {
                w.record.loading_collected.clone()
            } else {
                w.inventory.reading.clone()
            })),
            Some(Err(error)) => root.child(
                div()
                    .p_3()
                    .text_color(p.danger_text)
                    .child(error.to_string()),
            ),
            Some(Ok(tables)) if tables.is_empty() => root.child(
                div()
                    .p_3()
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
