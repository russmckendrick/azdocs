//! Snapshot-wide review. Keep the comparison off the UI thread.
use super::*;
use crate::data::Observation;
use azdocs::{labels::Labels, model::Finding, store::Store};
use std::collections::HashSet;

#[derive(Default)]
pub(in crate::shell::maps) struct State {
    pub(super) summary: Option<Summary>,
    pub(super) pending: Option<Task<()>>,
    pub(super) comparison: Option<anyhow::Result<Comparison>>,
}

#[derive(Default)]
pub(super) struct Delta {
    pub(super) count: usize,
    pub(super) names: Vec<String>,
}
impl Delta {
    fn add(&mut self, id: &str) {
        self.count += 1;
        if self.names.len() < 3 {
            self.names
                .push(id.rsplit('/').next().unwrap_or(id).to_owned());
        }
    }
}
pub(super) struct Comparison {
    pub(super) base: String,
    pub(super) date: String,
    pub(super) rows: [Delta; 3],
}
impl Comparison {
    pub(super) fn load(e: &Estate) -> anyhow::Result<Option<Self>> {
        let snap = e.snapshot();
        let Some(Observation { id: base, date, .. }) = e.previous() else {
            return Ok(None);
        };
        let mut rows: [Delta; 3] = Default::default();
        let diff = Store::open_read_only(&e.database)?
            .with_tenant(Some(&snap.tenant))
            .snapshot_changes(base, &snap.id)?
            .resources;
        for r in diff.added {
            rows[0].add(&r.id)
        }
        for r in diff.changed {
            rows[1].add(&r.resource.id)
        }
        for r in diff.removed {
            rows[2].add(&r.id)
        }
        Ok(Some(Self {
            base: base.clone(),
            date: date.clone(),
            rows,
        }))
    }
}

/// The most rows that any list on the Overview keeps, for the largest window.
const MOST: usize = 14;

/// How much of each list is shown. The smallest window has the first few, and a
/// bigger one has more of them before it leaves the rest to the view they link to.
#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub(super) priority: usize,
    pub(super) types: usize,
    pub(super) list: usize,
    pub(super) gaps: usize,
    /// The severity ring, in rems.
    pub(super) ring: f32,
}

impl Fit {
    pub(super) const LEAST: Self = Self {
        priority: 2,
        types: 5,
        list: 3,
        gaps: 2,
        ring: 10.5,
    };

    /// `spare` is the height the page has left at its least, in rems, and `lines`
    /// is how many lines of lists share it.
    pub(super) fn new(spare: f32, lines: usize, checks: usize) -> Self {
        let least = Self::LEAST;
        // What a part gets of the spare height, over the height of a row in it.
        let more = |share: f32, row: f32| (spare.max(0.) * share / row) as usize;
        let each = 0.35 / lines.max(1) as f32;
        // The other checks keep their own list, so some are left for it.
        let distinct = checks.saturating_sub(least.list).max(least.priority);
        Self {
            priority: (least.priority + more(0.45, 4.4)).min(distinct),
            types: least.types + more(0.2, 2.),
            list: least.list + more(each, 3.4),
            gaps: least.gaps + more(each, 4.2),
            ring: (least.ring + spare.max(0.) * 0.2).min(18.),
        }
    }
}

pub(super) struct Check {
    /// Its first finding, for the severity and the name.
    pub(super) finding: usize,
    pub(super) count: usize,
}

pub(super) struct Share {
    pub(super) subscription: usize,
    pub(super) resources: usize,
    pub(super) findings: usize,
    pub(super) tagged: usize,
}

pub(super) struct Summary {
    /// The findings to look at first, of different checks if it can be.
    pub(super) priority: Vec<usize>,
    /// Every failing check, worst and then most frequent first.
    pub(super) checks: Vec<Check>,
    /// Resources and how many relationships each has.
    pub(super) busiest: Vec<(usize, usize)>,
    /// Empty when there is only one, which the totals already describe.
    pub(super) shares: Vec<Share>,
    pub(super) has_baseline: bool,
    /// The most common types, and how many there are in all.
    pub(super) types: Vec<(usize, usize)>,
    pub(super) kinds: usize,
    pub(super) successful: usize,
    pub(super) note: String,
    pub(super) severity: [usize; 4],
    pub(super) affected: usize,
    pub(super) connected: usize,
    pub(super) tagged: usize,
    pub(super) gaps: Vec<usize>,
    pub(super) partial_gaps: bool,
    pub(super) groups: Vec<usize>,
    pub(super) headline: String,
    pub(super) emphasis: String,
}

pub(super) fn resource(e: &Estate, f: &Finding) -> Option<usize> {
    e.row_index(f.resource_id.as_deref()?)
}

fn checks(e: &Estate) -> Vec<Check> {
    let mut found = BTreeMap::new();
    for (ix, f) in e.findings.iter().enumerate() {
        let check = found.entry(f.query_name.as_str()).or_insert(Check {
            finding: ix,
            count: 0,
        });
        check.count += 1;
        if f.severity < e.findings[check.finding].severity {
            check.finding = ix
        }
    }
    let mut checks: Vec<_> = found.into_values().collect();
    checks.sort_by_key(|c| (e.findings[c.finding].severity, std::cmp::Reverse(c.count)));
    checks
}

fn priority(e: &Estate) -> Vec<usize> {
    let mut seen = HashSet::new();
    let (mut first, repeats): (Vec<_>, Vec<_>) =
        (0..e.findings.len()).partition(|&ix| seen.insert(e.findings[ix].query_name.as_str()));
    first.extend(repeats);
    first.truncate(MOST);
    first
}

fn shares(e: &Estate) -> Vec<Share> {
    if e.subscriptions.len() < 2 {
        return vec![];
    }
    let mut shares: Vec<_> = (0..e.subscriptions.len())
        .map(|subscription| {
            let id = &e.subscriptions[subscription].id;
            let mut share = Share {
                subscription,
                resources: 0,
                findings: 0,
                tagged: 0,
            };
            for r in e
                .rows
                .iter()
                .filter(|r| e.groups[r.group].subscription == *id)
            {
                share.resources += 1;
                share.tagged += usize::from(r.tagged());
            }
            share.findings = e
                .findings
                .iter()
                .filter_map(|f| f.resource_id.as_deref())
                .filter(|id| e.in_subscription(id, subscription))
                .count();
            share
        })
        .collect();
    shares.sort_by_key(|s| {
        let sub = &e.subscriptions[s.subscription];
        (std::cmp::Reverse(s.resources), &sub.name, &sub.id)
    });
    shares.truncate(MOST);
    shares
}

fn headline(e: &Estate, w: &Labels, counts: [usize; 4]) -> (String, String) {
    let Some(first) = e.findings.first() else {
        return (w.desktop.overview.no_findings.clone(), String::new());
    };
    let level = first.severity;
    let n = counts[level as usize];
    let g = &w.gpui;
    let severity = w.common.severity.get(level.as_str()).label.to_lowercase();
    let args: [(&str, &dyn std::fmt::Display); 2] = [("count", &n), ("severity", &severity)];
    // An unlinked finding also rules out a subscription-specific headline.
    let subscription =
        |f: &Finding| resource(e, f).map(|ix| &e.groups[e.rows[ix].group].subscription);
    if let Some(id) = subscription(first)
        && e.findings
            .iter()
            .filter(|f| f.severity == level)
            .all(|f| subscription(f) == Some(id))
        && let Some(branch) = e.subscriptions.iter().find(|s| s.id == *id)
    {
        let phrase = match n {
            1 => &g.priority_single,
            2 => &g.priority_both,
            _ => &g.priority_many,
        };
        return (fill(phrase, &args), format!("{}.", branch.name));
    }
    if n == 1 {
        return (first.title.clone(), String::new());
    }
    (fill(&g.priority_total, &args), g.priority_spread.clone())
}

impl Summary {
    pub(super) fn new(e: &Estate, w: &Labels) -> Self {
        let mut severity = [0; 4];
        for f in &e.findings {
            severity[f.severity as usize] += 1;
        }
        let (headline, emphasis) = headline(e, w, severity);
        let mut groups: Vec<_> = (0..e.groups.len()).collect();
        groups.sort_by_key(|&ix| {
            let g = &e.groups[ix];
            (std::cmp::Reverse(g.members.len()), &g.name, &g.id)
        });
        groups.truncate(MOST);
        let mut kinds = BTreeMap::new();
        let mut gaps = Vec::new();
        let mut partial_gaps = false;
        let (mut tagged, mut connected, mut affected) = (0, 0, 0);
        for (ix, r) in e.rows.iter().enumerate() {
            kinds.entry(&r.kind).or_insert((ix, 0usize)).1 += 1;
            tagged += usize::from(r.tagged());
            connected += usize::from(!r.links.is_empty());
            affected += usize::from(!r.issues.is_empty());
            let missing = r
                .issues
                .iter()
                .map(|&i| &e.findings[i])
                .any(|f| f.query_name == "missing_required_tags");
            partial_gaps |= r.tagged() && missing;
            if gaps.len() < MOST && (!r.tagged() || missing) {
                gaps.push(ix)
            }
        }
        let mut types: Vec<_> = kinds.into_values().collect();
        types.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let kinds = types.len();
        types.truncate(MOST);
        let mut busiest: Vec<_> = e
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.links.is_empty())
            .map(|(ix, r)| (ix, r.links.len()))
            .collect();
        busiest.sort_by_key(|&(ix, n)| {
            let r = &e.rows[ix].resource;
            (std::cmp::Reverse(n), &r.name, &r.id)
        });
        busiest.truncate(MOST);
        let note = e
            .history
            .iter()
            .find(|v| v.id == e.snapshot().id)
            .and_then(|v| v.notes.clone())
            .unwrap_or_default();
        Self {
            priority: priority(e),
            checks: checks(e),
            busiest,
            shares: shares(e),
            note,
            has_baseline: e.previous().is_some(),
            types,
            kinds,
            successful: e.runs.iter().filter(|r| r.error.is_none()).count(),
            severity,
            affected,
            connected,
            tagged,
            gaps,
            partial_gaps,
            groups,
            headline,
            emphasis,
        }
    }
}
