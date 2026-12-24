//! Each review keeps its own filter and scroll position across workspace changes.
mod charts;
mod filters;
mod history;
mod inspector;
mod tags;
use super::*;
use crate::{
    data::Row,
    record::{self, Jump, Tab},
};
use azdocs::labels::fill as label;
use azdocs::model::normalize_arm_id;
use azdocs::{
    model::{rows::cell_to_string, short_name},
    store::Store,
};
use charts::{Charts, Dim, Facts, Key};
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
    edits: Vec<(String, String, String)>,
}
impl Entry {
    fn index(&mut self) {
        self.id = self.id.as_deref().map(normalize_arm_id);
        self.search = format!(
            "{} {} {} {} {} {:?} {:?}",
            self.title,
            self.subtitle,
            self.category,
            self.badge,
            self.id.as_deref().unwrap_or_default(),
            self.details,
            self.edits
        )
        .to_lowercase();
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grouping {
    Individual,
    Check,
    Resource,
}

#[derive(Clone, Default, PartialEq, Eq)]
enum TagFilter {
    #[default]
    Any,
    Gaps,
    Group(usize),
    Key(String, bool),
}

#[derive(Clone, Default)]
struct Drill {
    grouping: Option<Grouping>,
    group: Option<String>,
    position: usize,
    subject: Option<String>,
    tag: TagFilter,
    marking: bool,
    pane: Tab,
    /// What was chosen on the charts, beside the filters with a control of their own.
    facets: Vec<(Dim, Key)>,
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
    totals: BTreeMap<String, usize>,
    badge_counts: BTreeMap<String, usize>,
    focus: FocusHandle,
    groups: Vec<(String, Vec<usize>)>,
    requested: Option<usize>,
    applied: SharedString,
    health: bool,
    drill: Drill,
    facts: Vec<Facts>,
    charts: Charts,
    /// Room for a column of its own that says where an entry is.
    roomy: bool,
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
                    .map(|id| e.target_name(id))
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
                .map(|&i| &e.findings[i])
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
                subtitle: e.groups[row.group].name.clone(),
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
    let value = |v: Option<&Value>, other: Option<&Value>, after: bool| match v {
        None if after && other.is_some() => h.removed.clone(),
        None => w.gpui.missing_value.clone(),
        Some(Value::String(s)) if s.is_empty() => w.gpui.empty_value.clone(),
        Some(Value::Null) => Value::Null.to_string(),
        _ => cell_to_string(v),
    };
    let mut resource = |label: &String, id: &str, edits: Vec<(String, String, String)>| {
        out.push(Entry {
            badge: label.clone(),
            title: short_name(id).to_owned(),
            subtitle: edits
                .iter()
                .map(|(k, _, _)| k.clone())
                .collect::<Vec<_>>()
                .join(" · "),
            id: Some(id.into()),
            category: c.resources.clone(),
            edits,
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
                            value(f.before.as_ref(), f.after.as_ref(), false),
                            value(f.after.as_ref(), f.before.as_ref(), true),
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
                    subtitle: format!(
                        "{} · {}",
                        w.common.severity.get(f.severity.as_str()).label,
                        f.query_name
                    ),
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
                            value(
                                f.get("before").filter(|v| !v.is_null()),
                                f.get("after"),
                                false,
                            ),
                            value(
                                f.get("after").filter(|v| !v.is_null()),
                                f.get("before"),
                                true,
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
                    title: if is_edge {
                        format!(
                            "{} → {}",
                            short_name(&cell_to_string(f.get("sourceId"))),
                            short_name(&cell_to_string(f.get("targetId")))
                        )
                    } else {
                        cell_to_string(f.get("title"))
                    },
                    subtitle: if is_edge {
                        cell_to_string(f.get("kind"))
                    } else {
                        format!(
                            "{} · {}",
                            w.common
                                .severity
                                .get(&cell_to_string(f.get("severity")))
                                .label,
                            cell_to_string(f.get("queryName"))
                        )
                    },
                    details: if is_edge {
                        vec![(c.resource.clone(), cell_to_string(f.get("targetId")))]
                    } else {
                        vec![]
                    },
                    id: f
                        .get("resourceId")
                        .or(f.get("sourceId"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    ..Default::default()
                });
            }
        }
        for (key, badge, category) in [
            ("subscriptionsAdded", &h.added, &c.subscriptions),
            ("subscriptionsRemoved", &h.removed, &c.subscriptions),
            ("resourceGroupsAdded", &h.added, &c.resource_groups),
            ("resourceGroupsRemoved", &h.removed, &c.resource_groups),
        ] {
            for id in v[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                out.push(Entry {
                    title: short_name(id).to_owned(),
                    subtitle: id.to_owned(),
                    badge: badge.clone(),
                    category: category.clone(),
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
            if matches!(event, InputEvent::Change) && s.applied != s.input.read(cx).value() {
                s.drill.group = None;
                s.apply(cx)
            }
        });
        let mut icons = BTreeMap::new();

        for r in &estate.rows {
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
            totals: Default::default(),
            badge_counts: Default::default(),
            focus: cx.focus_handle().tab_stop(true),
            health: false,
            drill: Drill::default(),
            facts: vec![],
            charts: Charts::new(route),
            roomy: false,
            groups: Vec::new(),
            requested: None,
            applied: SharedString::default(),
        }
    }
    pub(super) fn change_total(&self, initial: Option<usize>, cx: &App) -> Option<usize> {
        if self.pending.is_some() || self.error.is_some() {
            return None;
        }
        if self.base.is_none() {
            return initial;
        }
        Some(
            self.totals
                .get(&words(cx).common.columns.resources)
                .copied()
                .unwrap_or_default(),
        )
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
        if self.base.is_some() || self.pending.is_some() || self.route == Route::Timeline {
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
        if self.route == Route::Governance && self.estate.governance.non_compliant > 0 {
            self.drill.tag = TagFilter::Gaps;
        }
        let job = cx.background_spawn(async move {
            crate::work::deep(move || {
                let mut rows = match route {
                    Route::Findings => findings(&e, &w),
                    Route::Governance => register(&e, &w),
                    _ => changes(&e, &id, &w)?,
                };
                let mut totals = BTreeMap::new();
                for r in &mut rows {
                    r.index();
                    *totals.entry(r.category.clone()).or_insert(0usize) += 1;
                }
                let facts = charts::facts(&e, &rows, route);
                Ok::<_, anyhow::Error>((rows, totals, facts))
            })
        });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.pending = None;
                if s.route == Route::Changes {
                    let owner = s.owner.clone();
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |_, cx| cx.notify());
                    });
                }
                match result {
                    Ok((rows, totals, facts)) => {
                        s.facts = facts;
                        s.totals = totals;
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
    pub(super) fn show_health(&mut self, cx: &mut Context<Self>) {
        self.health = true;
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
        self.drill = Drill::default();
        self.selected = None;
        self.requested = None;
        self.subscription = sub;
        self.category = None;
        self.filter = filter;
        self.apply(cx);
    }
    /// How many findings or other records the list holds now.
    #[cfg(test)]
    pub(super) fn shown(&self) -> usize {
        self.visible.len()
    }
    pub(super) fn show_check(
        &mut self,
        check: Option<&str>,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_badge(None, None, win, cx);
        self.drill.grouping = Some(Grouping::Check);
        self.drill.group = check.map(str::to_owned);
        self.apply(cx);
    }
    fn in_subscription(&self, entry: &Entry) -> bool {
        self.subscription.is_none_or(|ix| {
            entry
                .id
                .as_deref()
                .is_some_and(|id| self.estate.in_subscription(id, ix))
        })
    }
    pub(super) fn open_occurrence(&mut self, ix: usize, win: &mut Window, cx: &mut Context<Self>) {
        self.show_badge(None, None, win, cx);
        self.requested = Some(ix);
        self.apply(cx);
    }
    pub(super) fn focus_resource_id(
        &mut self,
        id: String,
        win: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_badge(None, None, win, cx);
        self.drill.subject = Some(id);
        self.apply(cx);
    }

    pub(super) fn show_gaps(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        self.show_badge(None, None, win, cx);
        if self.estate.governance.non_compliant > 0 {
            self.drill.tag = TagFilter::Gaps;
            self.apply(cx);
        }
    }
    fn grouping(&self) -> Grouping {
        self.drill.grouping.unwrap_or(Grouping::Individual)
    }
    fn grouped(&self) -> bool {
        self.grouping() != Grouping::Individual && self.drill.group.is_none()
    }
    fn matches_tag(&self, i: usize) -> bool {
        match &self.drill.tag {
            TagFilter::Any => true,
            TagFilter::Gaps | TagFilter::Group(_) => {
                let row = &self.estate.rows[i];
                !matches!(self.drill.tag,TagFilter::Group(ix) if ix!=row.group)
                    && row
                        .issues
                        .iter()
                        .any(|&j| self.estate.findings[j].query_name == "missing_required_tags")
            }
            TagFilter::Key(k, has) => {
                self.estate.rows[i]
                    .resource
                    .tags
                    .as_ref()
                    .and_then(Value::as_object)
                    .is_some_and(|v| v.contains_key(k))
                    == *has
            }
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        self.applied = self.input.read(cx).value();
        let needle = self.applied.trim().to_lowercase();
        // A selected bar filters the results, never the other bars. Count during the
        // same pass as search so switching filters always gives the advertised total.
        let mut counts = BTreeMap::<&str, usize>::new();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(ix, _)| self.passes(*ix, &needle, &[Dim::Badge], cx))
            .inspect(|(_, r)| *counts.entry(&r.badge).or_default() += 1)
            .filter(|(_, r)| self.filter.as_ref().is_none_or(|v| v == &r.badge))
            .map(|(ix, _)| ix)
            .collect();
        self.badge_counts = counts.into_iter().map(|(k, n)| (k.to_owned(), n)).collect();
        self.count_charts(&needle, cx);
        self.groups.clear();
        if self.grouping() != Grouping::Individual {
            let mut keys = BTreeMap::new();
            for &ix in &self.visible {
                let f = &self.estate.findings[ix];
                let key = if self.grouping() == Grouping::Check {
                    f.query_name.clone()
                } else {
                    self.entries[ix]
                        .id
                        .clone()
                        .unwrap_or_else(|| format!("#{ix}"))
                };
                let pos = *keys.entry(key.clone()).or_insert_with(|| {
                    self.groups.push((key, vec![]));
                    self.groups.len() - 1
                });
                self.groups[pos].1.push(ix);
            }
            self.groups.sort_by(|(ka, ia), (kb, ib)| {
                let sev = |items: &[usize]| {
                    items
                        .iter()
                        .map(|&j| self.estate.findings[j].severity)
                        .min()
                };
                sev(ia)
                    .cmp(&sev(ib))
                    .then_with(|| ib.len().cmp(&ia.len()))
                    .then_with(|| ka.cmp(kb))
            });
            if let Some(key) = &self.drill.group {
                if let Some(i) = self.groups.iter().position(|(k, _)| k == key) {
                    self.visible.clone_from(&self.groups[i].1);
                } else if !self.entries.is_empty() {
                    // Until the list has loaded, the group may still turn up.
                    self.drill.group = None;
                }
            }
        }
        self.drill.position = self.drill.position.min(self.groups.len().saturating_sub(1));
        self.raw = false;
        self.drill.pane = if self.route == Route::Governance {
            Tab::Details
        } else {
            Tab::Evidence
        };
        // Someone who works through the list goes on to its first entry. Someone who
        // works with the charts keeps them.
        let follow = self.selected.is_some() || !self.charts.shown || self.drill.subject.is_some();
        self.selected = if follow && self.route != Route::Governance && !self.grouped() {
            self.visible.first().copied()
        } else {
            None
        };
        self.marked.clear();
        self.scroll.scroll_to_item(
            if self.grouped() {
                self.drill.position
            } else {
                0
            },
            ScrollStrategy::Top,
        );
        if self.pending.is_none()
            && let Some(ix) = self.requested.take()
            && let Some(pos) = self.visible.iter().position(|&i| i == ix)
        {
            self.selected = Some(ix);
            self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        }
        cx.notify();
    }
    fn color(&self, badge: &str, cx: &App) -> Hsla {
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        if badge == w.common.severity.high.label
            || badge == d.governance.gaps
            || badge == d.history.removed
            || badge == d.history.new_findings
        {
            change_color("removed", cx)
        } else if badge == w.common.severity.medium.label || badge == d.estate.untagged {
            p.warning
        } else if badge == w.common.severity.low.label {
            p.info
        } else if badge == d.history.changed {
            change_color("changed", cx)
        } else if badge == d.estate.tagged
            || badge == d.history.added
            || badge == d.history.resolved_findings
        {
            change_color("added", cx)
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
            .and_then(|id| self.estate.row_index(id))
            .map(|ix| &self.estate.rows[ix])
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
    fn bulk(&self, compact: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let d = &words(cx).desktop.findings;
        let all = !self.visible.is_empty() && self.marked.len() == self.visible.len();
        let off = self.marked.is_empty();
        h_flex()
            .px_4()
            .py_2()
            .gap_2()
            .border_t(HAIR)
            .border_color(p.line)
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
            .when(!off, |v| {
                v.child(div().flex_1())
                    .child(
                        plain("copy-ids")
                            .small()
                            .icon(Icon::new(IconName::Copy))
                            .accessibility_label(d.copy_ids.clone())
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
                        plain("csv")
                            .small()
                            .icon(Icon::new(IconName::Download))
                            .accessibility_label(d.export_csv.clone())
                            .tooltip(d.export_csv.clone())
                            .when(!compact, |b| b.label(d.export_csv.clone()))
                            .on_click(cx.listener(|s, _, _, cx| s.save(cx))),
                    )
            })
    }
}
fn lines(title: &str, subtitle: &str, selected: bool, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(title.to_owned()),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(on_row(selected, palette(cx).secondary, cx))
                .child(subtitle.to_owned()),
        )
}

impl Review {
    fn entry(&self, ix: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let r = &self.entries[ix];
        let p = palette(cx);
        let w = words(cx);
        let governance = self.route == Route::Governance;
        let selected = self.selected == Some(ix);
        let row = self.row(ix);
        let quiet = on_row(selected, p.secondary, cx);
        let mut item = h_flex()
            .id((
                if self.route == Route::Changes {
                    "change"
                } else {
                    "entry"
                },
                ix,
            ))
            .test_support()
            .role(Role::Button)
            .aria_label(format!("{} · {} · {}", r.badge, r.title, r.subtitle))
            .aria_selected(selected)
            .w_full()
            .h(px(46.))
            .px(px(14.))
            .gap_2()
            .rounded(px(9.))
            .when(selected, |v| v.bg(p.selection).text_color(p.on_fill))
            .cursor_pointer()
            .when(!selected, |v| v.hover(|v| v.bg(p.hover)))
            .on_click(cx.listener(move |s, _, win, cx| {
                s.focus.focus(win, cx);
                s.selected = Some(ix);
                s.raw = false;
                cx.notify()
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
            let missing = record::missing_tags(&self.estate, row);
            let missing_chip = (!missing.is_empty()).then(|| {
                chip(
                    format!("{}: {}", w.desktop.governance.gaps, missing.join(", ")),
                    on_row(selected, p.danger_text, cx),
                )
            });
            item = item
                .child(
                    h_flex()
                        .gap_2()
                        .w(relative(0.32))
                        .children(icon)
                        .child(lines(&r.title, &r.category, selected, cx)),
                )
                .child(
                    div()
                        .w(relative(0.24))
                        .child(lines(&g.name, sub, selected, cx)),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .gap_1()
                        .min_w_0()
                        .overflow_hidden()
                        .when_some(missing_chip, |v, c| v.child(c.flex_none()))
                        .when(!row.tagged() && r.details.is_empty(), |v| {
                            v.child(
                                div()
                                    .text_xs()
                                    .text_color(quiet)
                                    .child(w.desktop.estate.untagged.clone()),
                            )
                        })
                        .children(
                            tags.into_iter()
                                .flat_map(|v| v.iter())
                                .take(2)
                                .map(|(k, v)| {
                                    chip(format!("{k}  {}", cell_to_string(Some(v))), quiet)
                                        .min_w_0()
                                        .truncate()
                                }),
                        )
                        .when_some(tags.map(|map| map.len()).filter(|&n| n > 2), |v, n| {
                            v.child(
                                caption(&label(&w.gpui.tag_overflow, &[("count", &(n - 2))]), cx)
                                    .text_color(quiet)
                                    .flex_none(),
                            )
                        }),
                );
        } else {
            let subtitle = if let Some(row) = row {
                let context = if self.route == Route::Changes {
                    row.kind.clone()
                } else {
                    humanize(&r.category)
                };
                let group = self.estate.groups[row.group].name.as_str();
                [
                    r.subtitle.as_str(),
                    // It has a column of its own when there is room.
                    if self.roomy { "" } else { group },
                    context.as_str(),
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
            } else if r
                .id
                .as_deref()
                .and_then(|id| self.estate.subscription_scope(id))
                .is_some()
            {
                label(&w.gpui.subscription_findings, &[("name", &r.subtitle)])
            } else {
                r.subtitle.clone()
            };
            item = item
                .when(self.drill.marking, |v| {
                    v.child(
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
                })
                .child(
                    h_flex()
                        .w(px(
                            if self.route != Route::Findings && self.steps(cx).start > 0 {
                                142.
                            } else if self.route == Route::Changes {
                                84.
                            } else {
                                68.
                            },
                        ))
                        .flex_none()
                        .child(
                            chip(
                                r.badge.clone(),
                                on_row(selected, ink(self.color(&r.badge, cx), cx), cx),
                            )
                            .font_weight(FontWeight::SEMIBOLD),
                        ),
                )
                // Every row keeps the room, so that the columns line up.
                .child(div().size(px(20.)).flex_none().children(icon.or_else(|| {
                    r.id.as_deref()
                        .and_then(|id| self.estate.subscription_scope(id))
                        .map(|_| art(&subscription_art()))
                })))
                .child(lines(&r.title, &subtitle, selected, cx))
                .when(self.roomy, |v| {
                    let facts = &self.facts[ix];
                    let name = facts.group.map(|g| self.estate.groups[g].name.as_str());
                    let sub = facts
                        .branch
                        .map(|b| self.estate.subscriptions[b].name.as_str());
                    v.child(div().w(relative(0.26)).flex_none().child(lines(
                        name.or(sub).unwrap_or_default(),
                        if name.is_some() {
                            sub.unwrap_or_default()
                        } else {
                            &w.gpui.chart_no_group
                        },
                        selected,
                        cx,
                    )))
                });
        }
        item.child(h_flex().w(px(28.)).flex_none().children(self.locate(
            ("entry-map", ix),
            ix,
            selected,
            cx,
        )))
    }
    /// The way to the map, for an entry about a resource in this snapshot.
    fn locate(
        &self,
        id: impl Into<ElementId>,
        ix: usize,
        selected: bool,
        cx: &App,
    ) -> Option<Button> {
        let row = self.estate.row_index(self.entries[ix].id.as_deref()?)?;
        let owner = self.owner.clone();
        Some(
            record::map_button(
                id,
                &self.estate.rows[row].resource.name,
                on_row(selected, palette(cx).secondary, cx),
                cx,
            )
            .on_click(move |_, win, cx| {
                cx.stop_propagation();
                let _ = owner.update(cx, |s, cx| s.jump(Jump::Map(row), win, cx));
            }),
        )
    }
    fn group_row(&self, pos: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (key, items) = &self.groups[pos];
        let r = &self.entries[items[0]];
        let p = palette(cx);
        let (name, context) = if self.grouping() == Grouping::Check {
            let affected = items
                .iter()
                .filter_map(|&j| self.entries[j].id.as_ref())
                .collect::<BTreeSet<_>>()
                .len();
            (
                key,
                label(
                    &words(cx).gpui.group_checks,
                    &[("count", &items.len()), ("affected", &affected)],
                ),
            )
        } else {
            (
                &r.subtitle,
                self.row(items[0]).map_or_else(
                    || key.clone(),
                    |row| format!("{} · {}", self.estate.groups[row.group].name, row.kind),
                ),
            )
        };
        let max_color = items
            .iter()
            .map(|&j| self.estate.findings[j].severity)
            .min()
            .map(|s| severity_color(s.as_str(), cx))
            .unwrap_or_else(|| self.color(&r.badge, cx));
        let here = self.drill.position == pos;
        h_flex()
            .id(("grouped", pos))
            .test_support()
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(here)
            .when(here, |v| v.bg(p.selection).text_color(p.on_fill))
            .when(!here, |v| v.hover(|v| v.bg(p.hover)))
            .h(px(46.))
            .px(px(14.))
            .gap_3()
            .rounded(px(9.))
            .cursor_pointer()
            .child(dot(on_row(here, max_color, cx)))
            .child(lines(
                &if self.grouping() == Grouping::Check {
                    display_key(name, cx)
                } else {
                    name.clone()
                },
                &context,
                here,
                cx,
            ))
            .when(self.roomy, |v| {
                let most = self.groups.iter().map(|g| g.1.len()).max().unwrap_or(1);
                v.child(
                    meter(
                        items.len() as f32 / most as f32,
                        on_row(here, max_color, cx),
                        cx,
                    )
                    .w(relative(0.2))
                    .flex_none(),
                )
            })
            .when(self.grouping() == Grouping::Resource, |v| {
                v.child(tally(items.len(), here, cx)).children(self.locate(
                    ("grouped-map", pos),
                    items[0],
                    here,
                    cx,
                ))
            })
            .child(
                Icon::new(IconName::ChevronRight)
                    .size(px(13.))
                    .text_color(on_row(here, p.secondary, cx)),
            )
            .on_click(cx.listener(move |s, _, win, cx| {
                s.drill.position = pos;
                s.drill.group = Some(s.groups[pos].0.clone());
                s.apply(cx);
                s.focus.focus(win, cx)
            }))
    }
    fn list(&self, cx: &Context<Self>) -> Stateful<Div> {
        let list = uniform_list(
            "review",
            if self.grouped() {
                self.groups.len()
            } else {
                self.visible.len()
            },
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| {
                        if s.grouped() {
                            s.group_row(pos, cx).into_any_element()
                        } else {
                            s.entry(s.visible[pos], cx).into_any_element()
                        }
                    })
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
                if s.grouped() {
                    let pos = s.drill.position;
                    match e.keystroke.key.as_str() {
                        "down" if pos + 1 < s.groups.len() => s.drill.position += 1,
                        "up" => s.drill.position = pos.saturating_sub(1),
                        "enter" => {
                            s.drill.group = Some(s.groups[pos].0.clone());
                            s.apply(cx);
                            return;
                        }
                        _ => return,
                    }
                    s.scroll
                        .scroll_to_item(s.drill.position, ScrollStrategy::Nearest);
                    cx.notify();
                    return;
                }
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
            .px(px(10.))
            .pb_2()
    }
    pub(super) fn focus_results(&self, win: &mut Window, cx: &mut App) {
        if !self.visible.is_empty() {
            self.focus.focus(win, cx);
        }
    }
    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        if self.raw {
            self.raw = false
        } else if self.drill.marking {
            self.drill.marking = false;
            self.marked.clear()
        } else if self.selected.take().is_none() && self.drill.group.take().is_some() {
            self.apply(cx)
        }
        cx.notify()
    }
}
impl Render for Review {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.roomy = win.viewport_size().width >= win.rem_size() * 80.;
        let p = palette(cx);
        let w = words(cx);
        let d = &w.desktop;
        let c = &w.common.columns;
        let mut page = v_flex().flex_1().min_w_0().min_h_0().bg(p.sheet);
        if self.route == Route::Timeline {
            return page.child(self.history(cx));
        }
        let changes = self.route == Route::Changes;
        let gov = self.route == Route::Governance;
        if changes {
            page = page.child(self.dates(cx).border_b(HAIR).border_color(p.line));
            if let Some(error) = &self.error {
                return page.child(empty(&d.history.base, error, cx));
            }
            if self.base.is_none() {
                if self.estate.history.len() <= 1 {
                    let owner = self.owner.clone();
                    return page.child(
                        v_flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .px_6()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(w.gpui.first_snapshot.clone()),
                            )
                            .child(
                                caption(&w.gpui.baseline_help, cx)
                                    .max_w(rems(36.))
                                    .text_center(),
                            )
                            .child(
                                primary("collect-next")
                                    .label(d.shell.collect.clone())
                                    .on_click(move |_, win, cx| {
                                        let _ =
                                            owner.update(cx, |s, cx| s.open_collection(win, cx));
                                    }),
                            ),
                    );
                }
                return page.child(empty(&d.history.earliest, &d.history.no_older, cx));
            }
        }
        if self.pending.is_some() {
            return page.child(empty(&d.shell.loading_title, "", cx));
        }
        let charts = self.charts_open();
        let mut middle = v_flex().flex_1().min_w_0().child(self.search_bar(cx));
        if gov {
            middle = middle.child(
                h_flex()
                    .h_7()
                    .mb_1()
                    .px(px(24.))
                    .gap_2()
                    .border_b(HAIR)
                    .border_color(p.line)
                    .child(caption(&c.resource, cx).w(relative(0.32)))
                    .child(caption(&c.resource_group, cx).w(relative(0.24)))
                    .child(caption(&c.tags, cx)),
            );
        }
        if self.drill.marking {
            middle = middle.child(self.bulk(win.viewport_size().width < win.rem_size() * 80., cx))
        }
        middle = if self.visible.is_empty() {
            let (title, detail) = if self.entries.is_empty() && self.route == Route::Findings {
                (&w.gpui.review_empty, w.gpui.review_coverage.as_str())
            } else if changes {
                (&w.gpui.no_comparison, "")
            } else {
                (&w.gpui.filter_empty, "")
            };
            middle.child(empty(title, detail, cx))
        } else {
            middle.child(self.list(cx))
        };
        let panel = self.selected.map(|i| self.panel(i, cx)).or_else(|| {
            charts.then(|| {
                if gov {
                    self.governance_panel(cx)
                } else {
                    self.dashboard(cx)
                }
            })
        });
        page.child(
            h_flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .items_stretch()
                .child(middle)
                .when_some(panel, |v, detail| {
                    let ix = self.selected.unwrap_or(usize::MAX);
                    v.child(
                        rail(
                            ("evidence", ix),
                            if changes { 0.4 } else { 0.36 },
                            330.,
                            detail,
                        )
                        .max_w(px(if changes { 620. } else { 490. }))
                        .bg(p.canvas)
                        .border_l(HAIR)
                        .border_color(p.line),
                    )
                }),
        )
    }
}

pub(super) struct ReviewState {
    base: Option<String>,
    health: bool,
    drill: Drill,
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
            drill: self.drill.clone(),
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
        let pane = state.drill.pane;
        self.drill = state.drill;
        self.apply(cx);
        self.drill.pane = pane;
        self.selected = state.selected.filter(|ix| self.visible.contains(ix));
        self.marked = state.marked;
        self.raw = state.raw;
        let mut scroll = self.scroll.0.borrow_mut();
        scroll.deferred_scroll_to_item = None;
        scroll.base_handle.set_offset(state.scroll);
    }
}

#[cfg(test)]
mod tests;
