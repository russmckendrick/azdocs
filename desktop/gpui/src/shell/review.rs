//! Each review keeps its own filter and scroll position across workspace changes.
mod history;
use super::*;
use crate::data::Row;
use azdocs::labels::fill as label;
use azdocs::{
    model::{rows::cell_to_string, short_name},
    store::Store,
};
use gpui_kit::component::Disableable;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Entry {
    badge: String,
    title: String,
    subtitle: String,
    id: Option<String>,
    details: Vec<(String, String)>,
    category: String,
    search: String,
}
impl Entry {
    fn index(&mut self) {
        self.search = format!(
            "{} {} {} {} {} {:?}",
            self.title,
            self.subtitle,
            self.category,
            self.badge,
            self.id.as_deref().unwrap_or_default(),
            self.details
        )
        .to_lowercase();
    }
}
pub(super) struct Review {
    route: Route,
    estate: Arc<Estate>,
    owner: WeakEntity<Shell>,
    input: Entity<InputState>,
    _changes: Subscription,
    entries: Vec<Entry>,
    visible: Vec<usize>,
    selected: Option<usize>,
    subscription: Option<usize>,
    filter: Option<String>,
    category: Option<String>,
    scroll: UniformListScrollHandle,
    pending: Option<Task<()>>,
    base: Option<String>,
    error: Option<String>,
    marked: BTreeSet<usize>,
    raw: bool,
    icons: BTreeMap<String, Arc<Image>>,
    by_id: BTreeMap<String, usize>,
    focus: FocusHandle,
    health: bool,
    expanded: BTreeSet<usize>,
}

fn findings(e: &Estate, w: &Labels) -> Vec<Entry> {
    let f = &w.desktop.findings;
    e.findings
        .iter()
        .map(|i| {
            let mut details = vec![
                (f.query.clone(), i.query_name.clone()),
                (f.category.clone(), i.category.clone()),
            ];
            match i.detail.as_ref() {
                Some(Value::Object(map)) => details.extend(
                    map.iter()
                        .map(|(k, v)| (k.clone(), cell_to_string(Some(v)))),
                ),
                Some(v) => details.push((f.stored_evidence.clone(), cell_to_string(Some(v)))),
                None => details.push((f.stored_evidence.clone(), f.no_detail.clone())),
            }
            Entry {
                badge: w.common.severity.get(i.severity.as_str()).label.clone(),
                title: i.title.clone(),
                subtitle: i
                    .resource_id
                    .as_deref()
                    .map(short_name)
                    .unwrap_or(&f.estate_level)
                    .to_owned(),
                id: i.resource_id.clone(),
                details,
                category: i.category.clone(),
                ..Default::default()
            }
        })
        .collect()
}
fn register(e: &Estate, w: &Labels) -> Vec<Entry> {
    e.rows
        .iter()
        .map(|row| {
            let d = &w.desktop;
            let r = &row.resource;
            let gaps = row
                .issues
                .iter()
                .filter(|i| i.query_name == "missing_required_tags")
                .collect::<Vec<_>>();
            let mut details = gaps
                .iter()
                .map(|i| (i.title.clone(), cell_to_string(i.detail.as_ref())))
                .collect::<Vec<_>>();
            let tags = r.tags.as_ref().and_then(Value::as_object);
            if let Some(map) = tags {
                details.extend(
                    map.iter()
                        .map(|(k, v)| (k.clone(), cell_to_string(Some(v)))),
                );
            }
            Entry {
                badge: if row.tagged() {
                    d.estate.tagged.clone()
                } else {
                    d.estate.untagged.clone()
                },
                title: r.name.clone(),
                subtitle: format!(
                    "{} · {}",
                    e.groups[row.group].name,
                    cell_to_string(r.tags.as_ref())
                ),
                category: row.kind.clone(),
                id: Some(r.id.clone()),
                details,
                ..Default::default()
            }
        })
        .collect()
}

fn changes(e: &Estate, base: &str, w: &Labels) -> anyhow::Result<Vec<Entry>> {
    let h = &w.desktop.history;
    let c = &w.common.columns;
    let mut out = Vec::new();
    let mut resource = |label: &String, id: &str, details: Vec<(String, String)>| {
        out.push(Entry {
            badge: label.clone(),
            title: short_name(id).to_owned(),
            subtitle: details
                .iter()
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>()
                .join(" · "),
            id: Some(id.into()),
            category: c.resources.clone(),
            details,
            ..Default::default()
        });
    };
    if let Some(path) = &e.path {
        let snap = e.snapshot();
        let diff = Store::open_read_only(path)?
            .with_tenant(Some(&snap.tenant))
            .snapshot_changes(base, &snap.id)?;
        for r in diff.resources.added {
            resource(&h.added, &r.id, vec![]);
        }
        for r in diff.resources.changed {
            resource(
                &h.changed,
                &r.resource.id,
                r.fields
                    .iter()
                    .map(|f| {
                        (
                            format!("{} {}", f.field.as_str(), f.path),
                            format!(
                                "{} → {}",
                                cell_to_string(f.before.as_ref()),
                                cell_to_string(f.after.as_ref())
                            ),
                        )
                    })
                    .collect(),
            );
        }
        for r in diff.resources.removed {
            resource(&h.removed, &r.id, vec![]);
        }
        for (label, items) in [
            (&h.new_findings, diff.findings.added),
            (&h.resolved_findings, diff.findings.resolved),
        ] {
            for f in items {
                out.push(Entry {
                    badge: label.clone(),
                    title: f.title,
                    subtitle: f.query_name,
                    id: f.resource_id,
                    category: c.findings.clone(),
                    ..Default::default()
                });
            }
        }
        for (label, items) in [
            (&h.relationships_added, diff.edges.added),
            (&h.relationships_removed, diff.edges.removed),
        ] {
            for edge in items {
                out.push(Entry {
                    badge: label.clone(),
                    title: format!(
                        "{} → {}",
                        short_name(&edge.source_id),
                        short_name(&edge.target_id)
                    ),
                    subtitle: edge.kind,
                    id: Some(edge.source_id),
                    category: w.desktop.record.relationships.clone(),
                    details: vec![(c.resource.clone(), edge.target_id)],
                    ..Default::default()
                });
            }
        }
        for (cat, set) in [
            (&c.subscriptions, diff.subscriptions),
            (&c.resource_groups, diff.resource_groups),
        ] {
            for (badge, items) in [(&h.added, set.added), (&h.removed, set.removed)] {
                for id in items {
                    out.push(Entry {
                        badge: badge.clone(),
                        category: cat.clone(),
                        title: short_name(&id).into(),
                        subtitle: id,
                        ..Default::default()
                    });
                }
            }
        }
    } else if let Some(v) = &e.comparison {
        for (key, label) in [
            ("added", &h.added),
            ("changed", &h.changed),
            ("removed", &h.removed),
        ] {
            for id in v[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let details = v["fields"][id]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| {
                        (
                            format!(
                                "{} {}",
                                cell_to_string(f.get("field")),
                                cell_to_string(f.get("path"))
                            ),
                            format!(
                                "{} → {}",
                                cell_to_string(f.get("before")),
                                cell_to_string(f.get("after"))
                            ),
                        )
                    })
                    .collect();
                resource(label, id, details);
            }
        }
        for (key, label) in [
            ("findingsAdded", &h.new_findings),
            ("findingsResolved", &h.resolved_findings),
            ("edgesAdded", &h.relationships_added),
            ("edgesRemoved", &h.relationships_removed),
        ] {
            for f in v[key].as_array().into_iter().flatten() {
                let is_edge = f.get("sourceId").is_some();
                out.push(Entry {
                    badge: label.clone(),
                    category: if is_edge {
                        w.desktop.record.relationships.clone()
                    } else {
                        c.findings.clone()
                    },
                    title: cell_to_string(f.get("title").or(f.get("kind"))),
                    subtitle: cell_to_string(f.get("queryName").or(f.get("targetId"))),
                    id: f
                        .get("resourceId")
                        .or(f.get("sourceId"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    ..Default::default()
                });
            }
        }
    }
    Ok(out)
}

impl Review {
    pub(super) fn new(
        route: Route,
        estate: Arc<Estate>,
        owner: WeakEntity<Shell>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let w = words(cx);
        let hint = match route {
            Route::Findings => &w.desktop.findings.search,
            Route::Governance => &w.desktop.governance.search,
            _ => &w.desktop.history.search,
        }
        .clone();
        let input = cx.new(|cx| InputState::new(win, cx).placeholder(hint));
        let changes = cx.subscribe(&input, |s, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                s.apply(cx)
            }
        });
        let mut icons = BTreeMap::new();
        let mut by_id = BTreeMap::new();
        for (ix, r) in estate.rows.iter().enumerate() {
            by_id.insert(r.resource.id.clone(), ix);
            icons
                .entry(r.resource.azure_type.clone())
                .or_insert_with_key(|k| artwork(azdocs::diagram::icons::svg_bytes(k)));
        }
        Self {
            route,
            estate,
            owner,
            input,
            _changes: changes,
            entries: vec![],
            visible: vec![],
            selected: None,
            subscription: None,
            filter: None,
            category: None,
            scroll: UniformListScrollHandle::new(),
            pending: None,
            base: None,
            error: None,
            marked: BTreeSet::new(),
            raw: false,
            icons,
            by_id,
            focus: cx.focus_handle().tab_stop(true),
            health: false,
            expanded: BTreeSet::new(),
        }
    }
    fn bases(&self) -> Vec<(String, String, bool)> {
        let e = &self.estate;
        if let Some(v) = &e.comparison {
            let id = cell_to_string(v.get("baseSnapshotId"));
            return vec![(id.clone(), id, true)];
        }
        e.snapshots
            .iter()
            .skip(e.current + 1)
            .filter(|s| s.tenant == e.snapshot().tenant)
            .map(|s| {
                (
                    format!("{} · {}", s.date, s.id),
                    s.id.clone(),
                    self.base.as_ref() == Some(&s.id),
                )
            })
            .collect()
    }
    pub(super) fn activate(&mut self, cx: &mut Context<Self>) {
        if self.base.is_some() || self.pending.is_some() {
            return;
        }
        if self.route == Route::Changes {
            if let Some((_, id, _)) = self.bases().into_iter().next() {
                self.fetch(id, cx);
            }
        } else if self.entries.is_empty() {
            self.fetch(String::new(), cx);
        }
    }
    fn fetch(&mut self, id: String, cx: &mut Context<Self>) {
        self.fetch_review(id, None, cx);
    }
    fn fetch_review(&mut self, id: String, restore: Option<ReviewState>, cx: &mut Context<Self>) {
        let e = self.estate.clone();
        let w = cx.global::<Words>().0.clone();
        let route = self.route;
        let prior = self.base.replace(id.clone());
        self.error = None;
        self.filter = None;
        self.category = None;
        let job = cx.background_spawn(async move {
            let mut rows = match route {
                Route::Findings => findings(&e, &w),
                Route::Governance => register(&e, &w),
                _ => changes(&e, &id, &w)?,
            };
            for r in &mut rows {
                r.index();
            }
            Ok::<_, anyhow::Error>(rows)
        });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.pending = None;
                match result {
                    Ok(rows) => {
                        s.entries = rows;
                        if let Some(state) = restore
                            && state.query == s.input.read(cx).value()
                        {
                            s.apply_state(state, cx);
                            return;
                        }
                    }
                    Err(err) => {
                        s.base = prior;
                        s.error = Some(err.to_string());
                    }
                }
                s.apply(cx);
            });
        }));
        cx.notify();
    }
    pub(super) fn show_changes(
        &mut self,
        base: &str,
        filter: Option<String>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.base.as_deref() != Some(base) || self.error.is_some() {
            self.fetch(base.to_owned(), cx);
        }
        self.show_badge(None, filter, win, cx);
    }

    pub(super) fn show_badge(
        &mut self,
        sub: Option<usize>,
        filter: Option<String>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |v, cx| v.set_value("", win, cx));
        self.subscription = sub;
        self.category = None;
        self.filter = filter;
        self.apply(cx);
    }
    pub(super) fn atlas_findings(
        &mut self,
        sub: Option<usize>,
        severity: Option<azdocs::model::Severity>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filter = severity.map(|s| words(cx).common.severity.get(s.as_str()).label.clone());
        self.show_badge(sub, filter, win, cx);
    }
    fn in_subscription(&self, entry: &Entry) -> bool {
        self.subscription.is_none_or(|ix| {
            entry
                .id
                .as_deref()
                .is_some_and(|id| self.estate.in_subscription(id, ix))
        })
    }
    fn apply(&mut self, cx: &mut Context<Self>) {
        let needle = self.input.read(cx).value().trim().to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                (self.route != Route::Changes || r.category == words(cx).common.columns.resources)
                    && self.in_subscription(r)
                    && self.filter.as_ref().is_none_or(|v| v == &r.badge)
                    && self.category.as_ref().is_none_or(|v| v == &r.category)
                    && r.search.contains(&needle)
            })
            .map(|(ix, _)| ix)
            .collect();
        self.raw = false;
        self.expanded.clear();
        self.selected = if self.route == Route::Findings {
            self.visible.first().copied()
        } else {
            None
        };
        self.marked.clear();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }
    fn color(&self, badge: &str, cx: &App) -> Hsla {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        if badge == w.common.severity.high.label
            || badge == d.governance.gaps
            || badge == d.history.removed
        {
            p.danger
        } else if badge == w.common.severity.medium.label || badge == d.estate.untagged {
            p.warning
        } else if badge == w.common.severity.low.label || badge == d.history.changed {
            p.info
        } else if badge == d.estate.tagged
            || badge == d.history.added
            || badge == d.history.resolved_findings
        {
            p.success
        } else {
            p.secondary
        }
    }
    fn save(&self, cx: &mut Context<Self>) {
        let w = words(cx);
        let f = &w.desktop.findings;
        let ask = cx.prompt_for_new_path(std::path::Path::new("."), Some(&f.csv_name));
        let e = self.estate.clone();
        let rows = if self.marked.is_empty() {
            self.visible.clone()
        } else {
            self.marked.iter().copied().collect()
        };
        let c = &w.common.columns;
        let cols = [
            c.severity.clone(),
            c.category.clone(),
            f.query.clone(),
            c.title.clone(),
            c.resource.clone(),
        ];
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = ask.await else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    let mut out = csv::Writer::from_path(path)?;
                    out.write_record(cols)?;
                    for ix in rows {
                        let r = &e.findings[ix];
                        out.write_record([
                            r.severity.as_str(),
                            &r.category,
                            &r.query_name,
                            &r.title,
                            r.resource_id.as_deref().unwrap_or_default(),
                        ])?;
                    }
                    out.flush()?;
                    Ok::<_, anyhow::Error>(())
                })
                .await;
            if let Err(err) = result {
                let _ = this.update(cx, |s, cx| {
                    s.error = Some(err.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Review {
    fn row(&self, i: usize) -> Option<&Row> {
        self.entries
            .get(i)?
            .id
            .as_ref()
            .and_then(|id| self.by_id.get(id))
            .map(|&ix| &self.estate.rows[ix])
    }
    fn inspect(&self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = &self.entries[ix].id {
            let owner = self.owner.clone();
            let id = id.clone();
            win.defer(cx, move |win, cx| {
                let _ = owner.update(cx, |s, cx| s.open_resource(&id, win, cx));
            });
        }
    }
    fn facet(&self, name: &str, n: usize, category: bool, cx: &Context<Self>) -> Button {
        let color = self.color(name, cx);
        let active = if category {
            &self.category
        } else {
            &self.filter
        };
        let all = name == words(cx).desktop.estate.all;
        let selected = active.as_deref() == Some(name) || (all && active.is_none());
        let key = name.to_owned();
        choice(
            SharedString::from(format!("facet-{category}-{key}")),
            selected,
            cx,
        )
        .small()
        .w_full()
        .h_9()
        .accessibility_label(name.to_owned())
        .child(
            h_flex()
                .gap_2()
                .w_full()
                .when(!category && !all, |v| v.child(dot(color)))
                .child(div().flex_1().truncate().child(humanize(name)))
                .child(n.to_string()),
        )
        .on_click(cx.listener(move |s, _, _, cx| {
            let value = (!selected && !all).then(|| key.clone());
            if category {
                s.category = value
            } else {
                s.filter = value
            }
            s.apply(cx)
        }))
    }
    fn findings_summary(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let sev = &w.common.severity;
        let needle = self.input.read(cx).value().trim().to_lowercase();
        let mut categories = BTreeMap::new();
        let mut counts = BTreeMap::new();
        for r in self
            .entries
            .iter()
            .filter(|r| self.in_subscription(r) && r.search.contains(&needle))
        {
            *categories.entry(&r.category).or_insert(0usize) += 1;
            if self.category.as_ref().is_none_or(|k| k == &r.category) {
                *counts.entry(&r.badge).or_insert(0usize) += 1;
            }
        }
        let mut parts = vec![];
        let mut levels = section(cx).child(caption(&w.common.columns.severity, cx));
        for s in [&sev.high, &sev.medium, &sev.low, &sev.info] {
            let qty = counts.get(&s.label).copied().unwrap_or_default();
            levels = levels.child(self.facet(&s.label, qty, false, cx));
            parts.push((qty, self.color(&s.label, cx)));
        }
        v_flex()
            .child(h_flex().justify_center().pt_6().pb_2().child(ring(
                counts.values().sum::<usize>().to_string(),
                &w.common.columns.findings,
                parts,
                cx,
            )))
            .child(levels)
            .child(
                section(cx)
                    .child(caption(&w.desktop.estate.query_categories, cx))
                    .children(
                        categories
                            .into_iter()
                            .map(|(k, n)| self.facet(k, n, true, cx)),
                    ),
            )
    }
    fn governance_summary(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop;
        let c = &w.common.governance;
        let p = palette(cx);
        let g = &self.estate.governance;
        let tagged = self.estate.rows.iter().filter(|r| r.tagged()).count();
        let total = self.estate.rows.len();
        let percent = azdocs::report::governance::percent(tagged, total);
        let summary = section(cx)
            .child(h_flex().justify_center().py_3().child(ring(
                format!("{percent}%"),
                &w.common.columns.tag_coverage,
                vec![(tagged, p.governance), (total - tagged, p.node_border)],
                cx,
            )))
            .child(self.facet(&d.estate.all, total, false, cx))
            .child(self.facet(&d.estate.tagged, tagged, false, cx))
            .child(self.facet(&d.estate.untagged, total - tagged, false, cx));
        let meter = |name: &str, value: u32, key: bool, i: usize, healthy: bool| {
            let owner = self.owner.clone();
            let text = name.to_owned();
            Button::new((if key { "key" } else { "branch" }, i))
                .ghost()
                .w_full()
                .px_1()
                .h_11()
                .accessibility_label(name.to_owned())
                .child(
                    v_flex()
                        .gap_2()
                        .w_full()
                        .child(
                            h_flex()
                                .gap_1()
                                .text_xs()
                                .child(div().flex_1().truncate().child(text.clone()))
                                .child(format!("{value}%"))
                                .child(
                                    Icon::new(IconName::ArrowUpRight)
                                        .small()
                                        .text_color(p.secondary),
                                ),
                        )
                        .child(bar(
                            ("coverage", i),
                            value as f32 / 100.,
                            if healthy { p.governance } else { p.warning },
                            cx,
                        )),
                )
                .on_click(move |_, win, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if let Some(ws) = &s.workspace {
                            if key {
                                ws.explorer.update(cx, |e, cx| e.tag(text.clone(), win, cx))
                            } else if let Some(sub) = ws.estate.subscriptions.iter().position(|v| {
                                v.id == ws.estate.governance.subscriptions[i].subscription_id
                            }) {
                                ws.explorer
                                    .update(cx, |e, cx| e.show_scope(Some(sub), win, cx))
                            }
                            s.show(Route::Estate, win, cx)
                        }
                    });
                })
        };
        v_flex()
            .child(summary)
            .child(
                section(cx)
                    .child(caption(&c.coverage_by_key, cx))
                    .children(
                        g.top_keys
                            .iter()
                            .enumerate()
                            .map(|(i, k)| meter(&k.key, k.percent, true, i, true)),
                    )
                    .child(
                        div()
                            .text_color(p.secondary)
                            .text_xs()
                            .child(label(&d.governance.key_caption, &[("tagged", &tagged)])),
                    ),
            )
            .child(
                section(cx)
                    .child(caption(&c.coverage_by_subscription, cx))
                    .children(
                        g.subscriptions
                            .iter()
                            .enumerate()
                            .map(|(i, k)| meter(&k.display_name, k.percent, false, i, k.healthy)),
                    )
                    .child(
                        div()
                            .text_color(p.secondary)
                            .text_xs()
                            .child(d.governance.subscription_caption.clone()),
                    ),
            )
    }
    fn governance_panel(&self, cx: &Context<Self>) -> Div {
        let w = words(cx);
        let d = &w.desktop.governance;
        let p = palette(cx);
        let g = &self.estate.governance;
        let mut top = section(cx).child(caption(&d.required, cx));
        if let Some(tags) = &self.estate.required {
            if tags.is_empty() {
                top = top.child(d.not_enforced.clone())
            } else {
                top = top
                    .child(label(&d.required_tags_from, &[("tags", &"")]))
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .children(tags.iter().map(|s| chip(s.clone(), p.secondary))),
                    );
            }
        } else {
            top = top.child(w.common.verdict.none.clone())
        }
        let mut gaps = section(cx).child(caption(&d.gaps, cx)).child(
            h_flex()
                .gap_3()
                .child(div().text_2xl().child(g.non_compliant.to_string()))
                .child(w.common.columns.non_compliant.clone()),
        );
        if !g.has_compliance_data() {
            gaps = gaps.child(d.all_clear.clone())
        }
        for group in &g.worst_groups {
            gaps =
                gaps.child(
                    v_flex()
                        .gap_2()
                        .pt_3()
                        .border_t_1()
                        .border_color(p.line)
                        .child(
                            h_flex()
                                .gap_2()
                                .child(art(&group_art()))
                                .child(group.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.secondary)
                                .child(group.subscription_name.clone()),
                        )
                        .child(pair(
                            &w.common.columns.non_compliant,
                            format!("{} / {}", group.non_compliant, group.resources),
                            cx,
                        ))
                        .child(h_flex().flex_wrap().gap_1().children(
                            group.missed_tags.iter().map(|k| {
                                chip(k.clone(), if group.flagged { p.danger } else { p.warning })
                            }),
                        )),
                );
        }
        if g.has_compliance_data() {
            gaps = gaps.child(div().text_xs().text_color(p.secondary).child(label(
                &d.worst_caption,
                &[("audit", &"missing_required_tags")],
            )))
        }
        let owner = self.owner.clone();
        let n = self
            .estate
            .findings
            .iter()
            .filter(|i| i.category.eq_ignore_ascii_case("governance"))
            .count();
        v_flex().child(top).child(gaps).child(
            section(cx).child(
                Button::new("governance-findings")
                    .ghost()
                    .label(d.governance_findings.clone())
                    .child(count(n, cx))
                    .child(Icon::new(IconName::ArrowUpRight).small())
                    .on_click(move |_, win, cx| {
                        let _ = owner.update(cx, |shell, cx| {
                            shell.show(Route::Findings, win, cx);
                            if let Some(ws) = &shell.workspace {
                                ws.reviews[0].update(cx, |s, cx| {
                                    s.input.update(cx, |v, cx| v.set_value("", win, cx));
                                    s.filter = None;
                                    s.subscription = None;
                                    s.category = Some("governance".into());
                                    s.apply(cx)
                                });
                            }
                        });
                    }),
            ),
        )
    }
    fn finding_panel(&self, ix: usize, cx: &Context<Self>) -> Div {
        let r = &self.entries[ix];
        let w = words(cx);
        let c = &w.common.columns;
        let f = &w.desktop.findings;
        let p = palette(cx);
        let mut view = v_flex().child(
            section(cx)
                .child(
                    h_flex()
                        .justify_between()
                        .child(chip(r.badge.clone(), self.color(&r.badge, cx)))
                        .child(
                            Button::new("close-evidence")
                                .ghost()
                                .small()
                                .tooltip(f.close_evidence.clone())
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.selected = None;
                                    cx.notify()
                                })),
                        ),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(r.title.clone()),
                ),
        );
        if let Some(row) = self.row(ix) {
            view = view.child(
                section(cx).child(caption(&f.affected_resource, cx)).child(
                    Button::new("affected")
                        .ghost()
                        .h_12()
                        .w_full()
                        .px_0()
                        .accessibility_label(r.subtitle.clone())
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(art(&self.icons[&row.resource.azure_type]))
                                .child(lines(&r.subtitle, &row.kind, cx))
                                .child(
                                    Icon::new(IconName::ArrowUpRight)
                                        .small()
                                        .text_color(p.accent),
                                ),
                        )
                        .on_click(cx.listener(move |s, _, win, cx| s.inspect(ix, win, cx))),
                ),
            );
        }
        let detail = self.estate.findings[ix].detail.as_ref();
        let text = if self.raw {
            detail
                .and_then(|v| serde_json::to_string_pretty(v).ok())
                .unwrap_or_else(|| f.no_detail.clone())
        } else if let Some(value) = detail {
            cell_to_string(Some(value.get("summary").unwrap_or(value)))
        } else {
            f.no_detail.clone()
        };
        let summary =
            if !self.raw && detail.is_some_and(|v| v.is_object() && v.get("summary").is_none()) {
                v_flex().gap_2().children(
                    r.details
                        .iter()
                        .skip(2)
                        .map(|(k, v)| pair(&humanize(k), v, cx)),
                )
            } else {
                div().text_xs().text_color(p.secondary).child(text)
            };
        let evidence = section(cx)
            .child(caption(&f.stored_evidence, cx))
            .child(
                h_flex()
                    .gap_1()
                    .children([(false, &f.summary), (true, &f.raw)].map(|(raw, title)| {
                        choice(
                            if raw { "raw" } else { "summary-text" },
                            raw == self.raw,
                            cx,
                        )
                        .small()
                        .label(title.clone())
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.raw = raw;
                            cx.notify()
                        }))
                    })),
            )
            .child(reveal(("finding-body", usize::from(self.raw)), summary));
        let mut context = section(cx)
            .child(caption(&f.audit_context, cx))
            .child(pair(&f.query, &self.estate.findings[ix].query_name, cx))
            .child(pair(&f.category, humanize(&r.category), cx));
        if let Some(row) = self.row(ix) {
            context = context.child(pair(
                &c.resource_group,
                &self.estate.groups[row.group].name,
                cx,
            ))
        }
        view.child(evidence).child(
            context.child(pair(
                &f.snapshot,
                self.estate
                    .snapshot()
                    .id
                    .chars()
                    .take(8)
                    .collect::<String>(),
                cx,
            )),
        )
    }
    fn bulk(&self, compact: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let d = &words(cx).desktop.findings;
        let all = !self.visible.is_empty() && self.marked.len() == self.visible.len();
        let off = self.marked.is_empty();
        h_flex()
            .p_2()
            .gap_2()
            .bg(p.node)
            .child(
                Button::new("select-all")
                    .ghost()
                    .small()
                    .icon(Icon::new(if all {
                        IconName::SquareCheck
                    } else {
                        IconName::Square
                    }))
                    .label(if off {
                        d.select_all.clone()
                    } else {
                        label(
                            d.selected.pick(self.marked.len()),
                            &[("count", &self.marked.len())],
                        )
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if all {
                            s.marked.clear()
                        } else {
                            s.marked = s.visible.iter().copied().collect()
                        }
                        cx.notify()
                    })),
            )
            .child(div().flex_1())
            .child(
                Button::new("copy-ids")
                    .small()
                    .disabled(off)
                    .icon(Icon::new(IconName::Copy))
                    .tooltip(d.copy_ids.clone())
                    .when(!compact, |v| v.label(d.copy_ids.clone()))
                    .on_click(cx.listener(|s, _, _, cx| {
                        let ids = s
                            .marked
                            .iter()
                            .filter_map(|&i| s.entries[i].id.as_deref())
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect::<Vec<_>>()
                            .join("\n");
                        cx.write_to_clipboard(ClipboardItem::new_string(ids));
                    })),
            )
            .child(
                Button::new("csv")
                    .small()
                    .disabled(off)
                    .icon(Icon::new(IconName::Download))
                    .label(d.export_csv.clone())
                    .on_click(cx.listener(|s, _, _, cx| s.save(cx))),
            )
    }
}
fn lines(title: &str, subtitle: &str, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(palette(cx).secondary)
                .child(subtitle.to_owned()),
        )
}

impl Review {
    fn search_bar(&self, cx: &Context<Self>) -> Div {
        let d = &words(cx).desktop;
        let qty = self.visible.len();
        let summary = match self.route {
            Route::Findings => label(d.findings.results.pick(qty), &[("count", &qty)]),
            Route::Governance => label(
                &d.estate.of_total,
                &[("count", &qty), ("total", &self.entries.len())],
            ),
            _ => String::new(),
        };
        h_flex()
            .gap_3()
            .p_4()
            .bg(palette(cx).canvas)
            .child(div().flex_1().min_w_0().child(search(
                "review-search",
                &self.input,
                self.route.item(cx).0,
            )))
            .when_some(self.subscription, |v, i| {
                v.child(
                    choice("clear-findings-scope", true, cx)
                        .small()
                        .label(self.estate.subscriptions[i].name.clone())
                        .child(Icon::new(IconName::X).small())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.subscription = None;
                            s.apply(cx)
                        })),
                )
            })
            .child(div().text_xs().child(summary))
    }
    fn entry(&self, ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let r = &self.entries[ix];
        let p = palette(cx);
        let w = words(cx);
        let governance = self.route == Route::Governance;
        let selected = self.selected == Some(ix);
        let row = self.row(ix);
        let mut item = h_flex()
            .id(("entry", ix))
            .test_support()
            .w_full()
            .h(rems(if governance { 3.75 } else { 4.25 }))
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(p.line)
            .bg(if selected { p.selected } else { p.panel })
            .cursor_pointer()
            .when(!selected, |v| v.hover(|v| v.bg(p.hover)))
            .on_click(cx.listener(move |s, _, win, cx| {
                if governance {
                    s.inspect(ix, win, cx)
                } else {
                    s.focus.focus(win, cx);
                    s.selected = Some(ix);
                    s.raw = false;
                    cx.notify()
                }
            }));
        let icon = row.map(|r| art(&self.icons[&r.resource.azure_type]));
        if governance && let Some(row) = row {
            let g = &self.estate.groups[row.group];
            let sub = self
                .estate
                .subscriptions
                .iter()
                .find(|s| s.id == g.subscription)
                .map_or(g.subscription.as_str(), |s| s.name.as_str());
            let tags = row.resource.tags.as_ref().and_then(Value::as_object);
            item = item
                .child(
                    h_flex()
                        .gap_2()
                        .w(relative(0.32))
                        .children(icon)
                        .child(lines(&r.title, &r.category, cx)),
                )
                .child(div().w(relative(0.24)).child(lines(&g.name, sub, cx)))
                .child(
                    h_flex()
                        .flex_1()
                        .gap_1()
                        .min_w_0()
                        .overflow_hidden()
                        .when(!row.tagged(), |v| {
                            v.child(
                                div()
                                    .text_xs()
                                    .text_color(p.secondary)
                                    .child(w.desktop.estate.untagged.clone()),
                            )
                        })
                        .children(tags.into_iter().flat_map(|v| v.iter()).map(|(k, v)| {
                            chip(format!("{k}  {}", cell_to_string(Some(v))), p.secondary)
                                .truncate()
                        })),
                );
        } else {
            let subtitle = if let Some(row) = row {
                format!(
                    "{} · {} · {}",
                    r.subtitle,
                    self.estate.groups[row.group].name,
                    humanize(&r.category)
                )
            } else {
                r.subtitle.clone()
            };
            item = item
                .child(
                    Button::new(("marked", ix))
                        .ghost()
                        .small()
                        .icon(Icon::new(if self.marked.contains(&ix) {
                            IconName::SquareCheck
                        } else {
                            IconName::Square
                        }))
                        .accessibility_label(label(
                            &w.desktop.findings.select_aria,
                            &[("name", &r.title)],
                        ))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            if !s.marked.insert(ix) {
                                s.marked.remove(&ix);
                            }
                            cx.notify();
                        })),
                )
                .children(icon)
                .child(lines(&r.title, &subtitle, cx))
                .child(chip(r.badge.clone(), self.color(&r.badge, cx)));
        }
        item.child(
            Icon::new(IconName::ChevronRight)
                .small()
                .text_color(p.secondary),
        )
    }
    fn list(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = palette(cx);
        let list = uniform_list(
            "review",
            self.visible.len(),
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| s.entry(s.visible[pos], cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .flex_1()
            .relative()
            .min_h_0()
            .id("review-list")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, win, cx| {
                let at = s
                    .selected
                    .and_then(|i| s.visible.iter().position(|&r| r == i));
                let pos = match e.keystroke.key.as_str() {
                    "down" => at.map_or(0, |i| i + 1),
                    "up" => at.unwrap_or(1).saturating_sub(1),
                    "enter" => {
                        if let Some(i) = s.selected {
                            s.inspect(i, win, cx)
                        }
                        return;
                    }
                    _ => return,
                };
                if let Some(&ix) = s.visible.get(pos) {
                    s.selected = Some(ix);
                    s.raw = false;
                    s.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
                    cx.notify()
                }
            }))
            .child(list)
            .vertical_scrollbar(&self.scroll)
            .border_t_1()
            .border_color(p.border)
    }
    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        cx.notify()
    }
}
impl Render for Review {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let c = &w.common.columns;
        let mut root = h_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .items_stretch()
            .bg(p.panel);
        if self.pending.is_some() && self.entries.is_empty() {
            return root.child(empty(&d.shell.loading_title, "", cx));
        }
        if self.route == Route::Changes {
            return self.history(cx);
        }
        let gov = self.route == Route::Governance;
        let left = if gov {
            self.governance_summary(cx)
        } else {
            self.findings_summary(cx)
        };
        root = root.child(
            rail("summary", 0.2, 206., left)
                .border_r_1()
                .border_color(p.line),
        );
        let mut middle = v_flex().flex_1().min_w_0().child(self.search_bar(cx));
        if let Some(err) = &self.error {
            middle = middle.child(div().text_color(p.danger).child(err.clone()))
        }
        if gov {
            middle = middle.child(
                h_flex()
                    .bg(p.node)
                    .h_10()
                    .px_3()
                    .gap_2()
                    .child(caption(&c.resource, cx).w(relative(0.32)))
                    .child(caption(&c.resource_group, cx).w(relative(0.24)))
                    .child(caption(&c.tags, cx)),
            );
        } else {
            middle = middle.child(self.bulk(win.viewport_size().width < px(1100.), cx))
        }
        middle = if self.visible.is_empty() {
            middle.child(empty(
                if gov {
                    &d.governance.no_results
                } else {
                    &d.findings.empty_title
                },
                "",
                cx,
            ))
        } else {
            middle.child(self.list(cx))
        };
        let panel = if gov {
            Some(self.governance_panel(cx))
        } else {
            self.selected.map(|i| self.finding_panel(i, cx))
        };
        root.child(middle).when_some(panel, |v, detail| {
            let ix = self.selected.unwrap_or(0);
            v.child(
                rail(
                    ("evidence", ix),
                    0.24,
                    240.,
                    reveal(("evidence-enter", ix), detail),
                )
                .border_l_1()
                .border_color(p.line),
            )
        })
    }
}

pub(super) struct ReviewState {
    base: Option<String>,
    health: bool,
    expanded: BTreeSet<usize>,
    query: SharedString,
    subscription: Option<usize>,
    filter: Option<String>,
    category: Option<String>,
    selected: Option<usize>,
    marked: BTreeSet<usize>,
    raw: bool,
    scroll: Point<Pixels>,
}

impl Review {
    pub(super) fn review_state(&self, cx: &App) -> ReviewState {
        ReviewState {
            base: self.base.clone(),
            health: self.health,
            expanded: self.expanded.clone(),
            query: self.input.read(cx).value(),
            subscription: self.subscription,
            filter: self.filter.clone(),
            category: self.category.clone(),
            selected: self.selected,
            marked: self.marked.clone(),
            raw: self.raw,
            scroll: self.scroll.0.borrow().base_handle.offset(),
        }
    }
    pub(super) fn restore(&mut self, state: ReviewState, win: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |s, cx| s.set_value(state.query.clone(), win, cx));
        if self.route == Route::Changes
            && self.base != state.base
            && let Some(id) = state.base.clone()
        {
            self.fetch_review(id, Some(state), cx);
            return;
        }
        self.apply_state(state, cx);
    }
    fn apply_state(&mut self, state: ReviewState, cx: &mut Context<Self>) {
        self.health = state.health;
        self.subscription = state.subscription;
        self.filter = state.filter;
        self.category = state.category;
        self.apply(cx);
        self.expanded = state.expanded;
        self.selected = state.selected;
        self.marked = state.marked;
        self.raw = state.raw;
        let mut scroll = self.scroll.0.borrow_mut();
        scroll.deferred_scroll_to_item = None;
        scroll.base_handle.set_offset(state.scroll);
    }
}

#[cfg(test)]
mod tests {
    use crate::shell::{Route, tests::open};
    use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};
    #[gpui_kit::test]
    fn unit_review_change_row_navigates_to_its_baseline(cx: &mut TestAppContext) {
        let (window, shell) = open(cx, 1380.);
        cx.update_window(window, |_, win, cx| {
            win.render_frame(cx);
            win.press("secondary-1", cx);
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
}
