use crate::data::Estate;
use azdocs::model::rows::cell_to_string;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Scope {
    #[default]
    All,
    Subscription(usize),
    Group(usize),
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Signal {
    #[default]
    All,
    Issues,
    Linked,
    Untagged,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Sort {
    #[default]
    Name,
    Type,
    Location,
    Issues,
}
#[derive(Clone, Default)]
pub(super) struct Filters {
    pub scope: Scope,
    pub signal: Signal,
    pub kind: Option<String>,
    pub location: Option<String>,
    pub tag: Option<(String, Option<String>)>,
    pub missing_key: Option<String>,
    pub sort: Sort,
    pub descending: bool,
    pub local: String,
    pub search: String,
}

#[derive(Default)]
pub(super) struct Results {
    pub visible: Vec<usize>,
    pub counts: [usize; 4],
    pub types: BTreeMap<String, usize>,
    pub locations: BTreeMap<String, usize>,
    pub tagged: usize,
}

#[derive(Clone, Copy)]
pub(super) enum Node {
    Subscription(usize),
    Group(usize),
    Resource(usize),
}

// These are stable indices into Estate.rows, never positions in a sorted list.
#[derive(Clone, Default)]
pub(super) struct Selection {
    pub active: Option<usize>,
    pub rows: BTreeSet<usize>,
    anchor: Option<usize>,
}

impl Selection {
    pub fn clear(&mut self) -> Option<usize> {
        let active = self.active;
        *self = Self::default();
        active
    }

    pub fn choose(&mut self, visible: &[usize], pos: usize, extend: bool, additive: bool) {
        let ix = visible[pos];
        if !additive {
            self.rows.clear();
        }
        if extend {
            let anchor = self.anchor.get_or_insert(ix);
            let start = visible.iter().position(|i| i == anchor).unwrap_or(pos);
            self.rows.extend(&visible[start.min(pos)..=start.max(pos)]);
        } else if !self.rows.insert(ix) {
            self.rows.remove(&ix);
            self.active = self
                .active
                .filter(|i| *i != ix)
                .or_else(|| visible.iter().find(|i| self.rows.contains(i)).copied());
            self.anchor = self.active;
            return;
        } else {
            self.anchor = Some(ix);
        }
        self.active = Some(ix);
    }

    pub fn all(&mut self, visible: &[usize]) {
        self.rows = visible.iter().copied().collect();
        self.active = self.active.or_else(|| visible.first().copied());
        self.anchor = self.active;
    }

    fn retain_visible(&mut self, visible: &[usize]) {
        if self.rows.is_empty() {
            return;
        }
        self.rows = visible
            .iter()
            .copied()
            .filter(|i| self.rows.contains(i))
            .collect();
        self.active = self
            .active
            .filter(|i| self.rows.contains(i))
            .or_else(|| visible.iter().find(|i| self.rows.contains(i)).copied());
        self.anchor = self
            .anchor
            .filter(|i| self.rows.contains(i))
            .or(self.active);
    }
}

pub(super) struct Model {
    pub estate: Arc<Estate>,
    pub filters: Filters,
    pub results: Results,
    pub selection: Selection,
    pub expanded_subs: BTreeSet<usize>,
    pub expanded_groups: BTreeSet<usize>,
    pub nodes: Vec<Node>,
    pub types: BTreeSet<String>,
    pub locations: BTreeSet<String>,
    pub tags: BTreeMap<String, BTreeSet<String>>,
}

impl Model {
    pub fn new(estate: Arc<Estate>) -> Self {
        let mut tags: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for row in &estate.rows {
            if let Some(map) = row.resource.tags.as_ref().and_then(|t| t.as_object()) {
                for (name, value) in map {
                    tags.entry(name.clone())
                        .or_default()
                        .insert(cell_to_string(Some(value)));
                }
            }
        }
        let mut model = Self {
            types: estate.rows.iter().map(|r| r.kind.clone()).collect(),
            locations: estate.rows.iter().map(|r| r.location.clone()).collect(),
            tags,
            expanded_subs: BTreeSet::from_iter((!estate.subscriptions.is_empty()).then_some(0)),
            estate,
            filters: Filters::default(),
            results: Results::default(),
            selection: Selection::default(),
            expanded_groups: BTreeSet::new(),
            nodes: vec![],
        };
        model.tree("");
        model.filter();
        model
    }

    pub fn tree(&mut self, needle: &str) {
        let needle = needle.trim().to_lowercase();
        let mut nodes = Vec::new();
        for (ix, sub) in self.estate.subscriptions.iter().enumerate() {
            let matched = sub.name.to_lowercase().contains(&needle) || sub.id.contains(&needle);
            let start = nodes.len();
            nodes.push(Node::Subscription(ix));
            if self.expanded_subs.contains(&ix) || !needle.is_empty() {
                for &group in &sub.groups {
                    let g = &self.estate.groups[group];
                    if !matched && !g.name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    nodes.push(Node::Group(group));
                    if self.expanded_groups.contains(&group) {
                        nodes.extend(g.members.iter().copied().map(Node::Resource));
                    }
                }
            }
            if !matched && nodes.len() == start + 1 {
                nodes.pop();
            }
        }
        self.nodes = nodes;
    }

    pub fn filter(&mut self) {
        // Only allocate a key on the first occurrence of a type or location.
        fn increment(counts: &mut BTreeMap<String, usize>, name: &str) {
            if let Some(count) = counts.get_mut(name) {
                *count += 1;
            } else {
                counts.insert(name.to_owned(), 1);
            }
        }

        let f = &self.filters;
        let mut result = Results::default();
        for (ix, row) in self.estate.rows.iter().enumerate() {
            let in_scope = match f.scope {
                Scope::All => true,
                Scope::Subscription(s) => {
                    self.estate.groups[row.group].subscription == self.estate.subscriptions[s].id
                }
                Scope::Group(g) => row.group == g,
            };
            if !in_scope
                || (!f.search.is_empty() && !row.search.contains(&f.search))
                || (!f.local.is_empty() && !row.search.contains(&f.local))
                || f.kind.as_ref().is_some_and(|k| k != &row.kind)
                || f.location.as_ref().is_some_and(|l| l != &row.location)
            {
                continue;
            }
            if f.missing_key.as_ref().is_some_and(|key| {
                row.resource
                    .tags
                    .as_ref()
                    .and_then(|t| t.get(key))
                    .is_some()
            }) {
                continue;
            }
            if let Some((key, value)) = &f.tag {
                let Some(stored) = row.resource.tags.as_ref().and_then(|t| t.get(key)) else {
                    continue;
                };
                if value
                    .as_ref()
                    .is_some_and(|v| v != &cell_to_string(Some(stored)))
                {
                    continue;
                }
            }
            let flags = [
                true,
                !row.issues.is_empty(),
                !row.links.is_empty(),
                !row.tagged(),
            ];
            for (total, flag) in result.counts.iter_mut().zip(flags) {
                *total += usize::from(flag);
            }
            if !flags[f.signal as usize] {
                continue;
            }
            result.visible.push(ix);
            result.tagged += usize::from(row.tagged());
            increment(&mut result.types, &row.kind);
            increment(&mut result.locations, &row.location);
        }
        let rows = &self.estate.rows;
        // Source order is case-insensitive resource name, then normalized ID.
        // Stable sorting keeps ties in that order in either direction.
        if f.sort != Sort::Name || f.descending {
            result.visible.sort_by(|&a, &b| {
                let order = match f.sort {
                    Sort::Name => a.cmp(&b),
                    Sort::Type => rows[a].kind.cmp(&rows[b].kind),
                    Sort::Location => rows[a].location.cmp(&rows[b].location),
                    Sort::Issues => (rows[a].issues.len(), rows[a].links.len())
                        .cmp(&(rows[b].issues.len(), rows[b].links.len())),
                };
                if f.descending { order.reverse() } else { order }
            });
        }
        self.selection.retain_visible(&result.visible);
        self.results = result;
    }
}
