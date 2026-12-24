//! Composes the printed reports page by page. Figures come from
//! [`crate::report::insight`], words from the labels, and looks from the
//! theme; what is decided here is only what goes on which page.

mod dashboard;
mod evidence;
mod findings;
mod full;
mod infrastructure;
pub(in crate::report) use infrastructure::percent;
mod register;
mod slides;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::{
    ActionItem, Block, CellDetail, CellMark, ContentsItem, ContentsPart, Cover, GalleryItem, Mark,
    PrintDocument, RecordText, RecordValue, SourceLink, Statistic, TableColumn, TableKind,
    TableLink, emphasised, measured_weights,
};
use crate::diagram::assets::DiagramAsset;
use crate::labels::{FamilyLabels, Plural, fill};
use crate::model::azure_types::Family;
use crate::model::thousands;
use crate::report::branding::BrandingContext;
use crate::report::figure::{self, Panel, Part, Stack};
use crate::report::insight::Mix;
use crate::report::theme::{SeriesPalette, Tone};
use crate::report::{ReportContext, ReportDepth, ReportKind};

pub(super) fn document<'a>(
    report: &'a ReportContext,
    kind: ReportKind,
    depth: ReportDepth,
    branding: &'a BrandingContext,
    diagrams: &'a [DiagramAsset],
) -> PrintDocument<'a> {
    let everything = depth == ReportDepth::Everything;
    let mut pages = Pages::new(report, branding, kind, depth, diagrams);
    match kind {
        ReportKind::Infrastructure => infrastructure::compose(&mut pages),
        ReportKind::Findings => findings::compose(&mut pages),
        ReportKind::Full => full::compose(&mut pages),
    }
    let CoverWords {
        tone,
        title,
        subtitle,
        facts,
    } = CoverWords::of_report(
        branding,
        kind,
        depth,
        &report.created_at,
        report.totals.subscriptions,
    );
    if everything || kind == ReportKind::Full {
        let parts = pages.contents_page(title);
        pages.blocks.splice(0..0, parts);
    }
    PrintDocument {
        cover: Cover {
            tone,
            facts: facts
                .into_iter()
                .map(|(label, value)| Statistic {
                    value: Cow::Owned(value),
                    label: Cow::Borrowed(label),
                })
                .collect(),
            name: Cow::Borrowed(title),
            dated: dated(&report.created_at, &branding.labels.report.document.dated),
            product_mark: true,
            title: Cow::Borrowed(title),
            subtitle: Cow::Borrowed(subtitle),
            company: Cow::Borrowed(&branding.company),
            tenant: Cow::Borrowed(&report.tenant_id),
            snapshot: Cow::Borrowed(&report.snapshot_id),
            collected: Cow::Borrowed(&report.created_at),
            status: Cow::Borrowed(&report.status),
        },
        depth,
        blocks: pages.blocks,
    }
}

/// What a cover says. One place decides it, so that the picture of a cover in
/// the app is the cover that is written.
pub(in crate::report) struct CoverWords<'a> {
    pub tone: Tone,
    pub title: &'a str,
    pub subtitle: &'a str,
    /// Label and value: who it is for, when, and how much of Azure.
    pub facts: Vec<(&'a str, String)>,
}

impl<'a> CoverWords<'a> {
    pub fn of_report(
        branding: &'a BrandingContext,
        kind: ReportKind,
        depth: ReportDepth,
        created_at: &str,
        subscriptions: usize,
    ) -> Self {
        let words = &branding.labels.report.document;
        let everything = depth == ReportDepth::Everything;
        let (tone, title, overview, full) = match kind {
            ReportKind::Infrastructure => (
                Tone::Infrastructure,
                &words.infrastructure,
                &words.infrastructure_subtitle,
                &words.infrastructure_everything,
            ),
            ReportKind::Findings => (
                Tone::Findings,
                &words.findings,
                &words.findings_subtitle,
                &words.findings_everything,
            ),
            ReportKind::Full => (
                Tone::Full,
                &words.full,
                &words.full_subtitle,
                &words.full_everything,
            ),
        };
        let subtitle = if everything { full } else { overview };
        Self::new(branding, tone, title, subtitle, created_at, subscriptions)
    }

    pub fn of_deck(
        branding: &'a BrandingContext,
        kind: ReportKind,
        created_at: &str,
        subscriptions: usize,
    ) -> Self {
        let labels = &branding.labels.report;
        let words = &labels.document;
        let (tone, title, subtitle) = match kind {
            ReportKind::Infrastructure => (
                Tone::Infrastructure,
                &labels.infrastructure.section,
                &words.infrastructure_subtitle,
            ),
            ReportKind::Findings => (
                Tone::Findings,
                &labels.risk.section,
                &words.findings_subtitle,
            ),
            ReportKind::Full => (
                Tone::Full,
                &labels.slides.whole,
                &labels.slides.whole_subtitle,
            ),
        };
        Self::new(branding, tone, title, subtitle, created_at, subscriptions)
    }

    fn new(
        branding: &'a BrandingContext,
        tone: Tone,
        title: &'a str,
        subtitle: &'a str,
        created_at: &str,
        subscriptions: usize,
    ) -> Self {
        let words = &branding.labels.report.document;
        let facts = [
            (words.prepared_for.as_str(), branding.company.clone()),
            (words.collected.as_str(), dated(created_at, &words.date)),
            (
                words.scope.as_str(),
                counted(&words.scope_subscriptions, subscriptions),
            ),
        ];
        Self {
            tone,
            title,
            // The user's own subtitle beats the report's.
            subtitle: if branding.subtitle.is_empty() {
                subtitle
            } else {
                &branding.subtitle
            },
            facts: facts
                .into_iter()
                .filter(|(_, value)| !value.is_empty())
                .collect(),
        }
    }
}

/// The first sheet of the Excel workbook.
pub(in crate::report) fn dashboard(
    report: &ReportContext,
    branding: &BrandingContext,
) -> crate::report::dashboard::Dashboard {
    dashboard::compose(report, branding)
}

/// The name a query goes by in azdocs, as words.
pub(in crate::report) fn readable(labels: &crate::labels::Labels, name: &str) -> String {
    findings::readable(&labels.report.risk, name)
}

/// The summary presentation of a report.
pub(in crate::report) fn deck(
    report: &ReportContext,
    kind: ReportKind,
    branding: &BrandingContext,
) -> crate::report::deck::Deck {
    slides::compose(report, kind, branding)
}

/// A stored timestamp in the reader's words, or as stored when it is not one.
fn dated(stamp: &str, pattern: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|time| time.to_utc().format(pattern).to_string())
        .unwrap_or_else(|_| stamp.to_owned())
}

/// A counted phrase: the plural form carries the `{count}` itself.
fn counted(words: &Plural, count: usize) -> String {
    fill(words.pick(count), &[("count", &thousands(count))])
}

struct Pages<'a> {
    report: &'a ReportContext,
    branding: &'a BrandingContext,
    diagrams: &'a [DiagramAsset],
    kind: ReportKind,
    /// Whether nothing is to be cut.
    everything: bool,
    blocks: Vec<Block<'a>>,
    figures: usize,
    /// Every page opened so far, with the part it belongs to.
    contents: Vec<(&'a str, ContentsItem)>,
    /// Where each resource's record is, by normalized id. Empty when the
    /// report prints no records, so nothing links to one.
    records: BTreeMap<&'a str, usize>,
    /// Where everything found on a resource is listed, likewise.
    found: BTreeMap<&'a str, usize>,
}

impl<'a> Pages<'a> {
    fn new(
        report: &'a ReportContext,
        branding: &'a BrandingContext,
        kind: ReportKind,
        depth: ReportDepth,
        diagrams: &'a [DiagramAsset],
    ) -> Self {
        let everything = depth == ReportDepth::Everything;
        Self {
            report,
            branding,
            diagrams,
            kind,
            everything,
            blocks: Vec::new(),
            figures: 0,
            contents: Vec::new(),
            records: if everything {
                report
                    .analysis
                    .resources
                    .keys()
                    .enumerate()
                    .map(|(index, id)| (id.as_str(), index))
                    .collect()
            } else {
                BTreeMap::new()
            },
            found: if everything {
                let affected: BTreeSet<&str> = report
                    .analysis
                    .issues
                    .iter()
                    .flat_map(|issue| &issue.resource_ids)
                    .map(String::as_str)
                    .collect();
                affected.into_iter().zip(0..).collect()
            } else {
                BTreeMap::new()
            },
        }
    }

    /// Open a new page. `lead` may hold `**strong**` words.
    fn page(&mut self, id: impl Into<String>, section: &'a str, title: &str, lead: &[String]) {
        let id = id.into();
        self.contents.push((
            section,
            ContentsItem {
                title: title.to_owned(),
                detail: String::new(),
                target: id.clone(),
            },
        ));
        self.blocks.push(Block::Page {
            id,
            section: Cow::Borrowed(section),
            title: Cow::Owned(title.to_owned()),
            lead: emphasised(&lead.join(" ")),
        });
    }

    /// The part the evidence belongs to: the appendix that both reports share
    /// in the full one, or `alone` in a report of its own.
    fn back(&self, alone: &'a str) -> &'a str {
        if self.kind == ReportKind::Full {
            &self.branding.labels.report.document.appendix
        } else {
            alone
        }
    }

    /// Open a part of a document that has several.
    fn part(&mut self, tone: Tone, title: &'a str, subtitle: &'a str) {
        self.blocks.push(Block::Opener {
            tone,
            title: Cow::Borrowed(title),
            subtitle: Cow::Borrowed(subtitle),
        });
    }

    /// A heading further down a page.
    fn heading(&mut self, title: &'a str) {
        self.blocks.push(Block::Picture {
            id: String::new(),
            title: Cow::Borrowed(title),
            lead: Cow::Borrowed(""),
            note: String::new(),
            slug: None,
        });
    }

    /// What the contents say about the page just opened.
    fn about(&mut self, detail: impl Into<String>) {
        if let Some((_, item)) = self.contents.last_mut() {
            item.detail = detail.into();
        }
    }

    fn contents_page(&mut self, name: &'a str) -> [Block<'a>; 2] {
        let mut parts: Vec<ContentsPart<'a>> = Vec::new();
        for (section, item) in self.contents.drain(..) {
            match parts.last_mut() {
                Some(part) if part.title == section => part.items.push(item),
                _ => parts.push(ContentsPart {
                    title: Cow::Borrowed(section),
                    items: vec![item],
                }),
            }
        }
        [
            Block::Page {
                id: "contents".to_owned(),
                section: Cow::Borrowed(name),
                title: Cow::Borrowed(&self.branding.labels.report.document.contents),
                lead: if self.kind == ReportKind::Full {
                    emphasised(&self.branding.labels.report.document.full_contents)
                } else {
                    Vec::new()
                },
            },
            Block::Contents { parts },
        ]
    }

    /// The bookmark of a resource's record, when this report prints one.
    fn record(&self, id: &str) -> Option<String> {
        self.records
            .get(id)
            .map(|index| format!("resource-{index}"))
    }

    fn figure(&mut self, panels: &[Panel]) {
        if panels.is_empty() {
            return;
        }
        self.figures += 1;
        self.blocks.push(Block::figure(
            format!("figure-{}", self.figures),
            figure::row(&self.branding.tokens, panels),
        ));
    }

    fn statistics(&mut self, items: Vec<(String, &'a str)>) {
        self.blocks.push(Block::Statistics {
            items: items
                .into_iter()
                .map(|(value, label)| Statistic {
                    value: Cow::Owned(value),
                    label: Cow::Borrowed(label),
                })
                .collect(),
        });
    }

    /// Print a table, cut to the configured length and saying so.
    fn table(&mut self, grid: Grid<'a>) {
        let Grid {
            title,
            mut note,
            columns,
            mut rows,
            inventory,
            complete,
            shares,
        } = grid;
        if rows.is_empty() {
            return;
        }
        let total = rows.len();
        let limit = self.report.limits.max_evidence_rows.max(1) * if inventory { 3 } else { 1 };
        // A handful past the limit is not worth hiding.
        if !self.everything && !complete && total > limit + limit / 4 {
            rows.truncate(limit);
            let cut = self.showing(limit, total);
            note = if note.is_empty() {
                cut
            } else {
                format!("{cut} {note}")
            };
        }
        let mut marks = Vec::new();
        let mut links = Vec::new();
        let mut details = Vec::new();
        let rows: Vec<Vec<Cow<'a, str>>> = rows
            .into_iter()
            .enumerate()
            .map(|(row, fields)| {
                fields
                    .into_iter()
                    .enumerate()
                    .map(|(column, field)| {
                        if let Some(mark) = field.mark {
                            marks.push(CellMark { row, column, mark });
                        }
                        if let Some(text) = field.detail {
                            details.push(CellDetail { row, column, text });
                        }
                        if let Some((target, external)) = field.link {
                            links.push(TableLink {
                                row,
                                column,
                                target,
                                external,
                            });
                        }
                        field.text
                    })
                    .collect()
            })
            .collect();
        let headers: Vec<&str> = columns.iter().map(|(label, _)| *label).collect();
        let weights = shares.unwrap_or_else(|| measured_weights(&headers, &rows, &marks, &details));
        self.blocks.push(Block::Table {
            style: TableKind::Data,
            title: Cow::Borrowed(title),
            note: Cow::Owned(note),
            // Short tables read as one thing; the rest may break, or they
            // would leave half a page empty behind them.
            keep_together: rows.len() <= 6,
            columns: columns
                .iter()
                .zip(weights)
                .map(|((label, end), weight)| TableColumn {
                    label: Cow::Borrowed(*label),
                    mono: false,
                    end: *end,
                    weight,
                })
                .collect(),
            rows,
            links,
            marks,
            details,
        });
    }

    fn showing(&self, shown: usize, total: usize) -> String {
        let words = &self.branding.labels.report.document;
        fill(
            if self.everything {
                &words.showing_everything
            } else {
                &words.showing
            },
            &[("shown", &shown), ("total", &total)],
        )
    }

    /// The first `most` of `rows`, and a line saying so when that cuts any.
    /// A chart has to stay on its page, so a full report draws no more than
    /// an overview does and lists the rest further on.
    fn first<'r, T>(&self, rows: &'r [T], most: usize) -> (&'r [T], String) {
        if rows.len() > most {
            (&rows[..most], self.showing(most, rows.len()))
        } else {
            (rows, String::new())
        }
    }

    /// One part per service family, in the order and colours every chart uses.
    fn family_parts(&self, mix: &Mix) -> Vec<Part> {
        let words = &self.branding.labels.report.families;
        Family::ALL
            .into_iter()
            .map(|family| Part {
                label: words.name(family).to_owned(),
                count: mix[family.index()],
                color: self.family_color(family),
            })
            .collect()
    }

    fn family_stack(&self, label: impl Into<String>, mix: &Mix) -> Stack {
        Stack {
            label: label.into(),
            value: thousands(mix.iter().sum()),
            parts: self
                .family_parts(mix)
                .into_iter()
                .map(|part| (part.count, part.color))
                .collect(),
        }
    }

    fn family_color(&self, family: Family) -> String {
        family_color(&self.branding.tokens.palette.series, family).to_owned()
    }
}

fn family_color(series: &SeriesPalette, family: Family) -> &str {
    match family {
        Family::Compute => &series.compute,
        Family::Network => &series.network,
        Family::Data => &series.data,
        Family::Identity => &series.identity,
        Family::Integration => &series.integration,
        Family::Monitoring => &series.monitoring,
        Family::Other => &series.other,
    }
}

/// The largest family's name, for a table's "mostly" column.
fn mostly<'w>(mix: &Mix, words: &'w FamilyLabels) -> &'w str {
    // The first of equals, so the order of the families decides a tie.
    let largest = Family::ALL
        .into_iter()
        .rev()
        .max_by_key(|family| mix[family.index()])
        .unwrap_or(Family::Other);
    words.name(largest)
}

/// A table under construction. Columns are `(label, set to the right)`.
struct Grid<'a> {
    title: &'a str,
    note: String,
    columns: Vec<(&'a str, bool)>,
    rows: Vec<Vec<Field<'a>>>,
    /// Whether the rows are what the report is about, rather than examples.
    inventory: bool,
    /// Whether every row is printed whatever the report's depth.
    complete: bool,
    /// How the width is shared, where several tables have to line up.
    shares: Option<Vec<u32>>,
}

impl<'a> Grid<'a> {
    fn new(title: &'a str, columns: &[(&'a str, bool)]) -> Self {
        Self {
            title,
            note: String::new(),
            columns: columns.to_vec(),
            rows: Vec::new(),
            inventory: false,
            complete: false,
            shares: None,
        }
    }

    /// Three times the length evidence gets.
    fn inventory(mut self) -> Self {
        self.inventory = true;
        self
    }

    /// Never cut: a list of what the report goes on to describe.
    fn complete(mut self) -> Self {
        self.complete = true;
        self
    }

    fn shares(mut self, shares: &[u32]) -> Self {
        self.shares = Some(shares.to_vec());
        self
    }

    fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    fn rows(mut self, rows: impl IntoIterator<Item = Vec<Field<'a>>>) -> Self {
        self.rows.extend(rows);
        self
    }
}

struct Field<'a> {
    text: Cow<'a, str>,
    mark: Option<Mark>,
    link: Option<(String, bool)>,
    detail: Option<String>,
}

impl<'a> Field<'a> {
    fn text(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            mark: None,
            link: None,
            detail: None,
        }
    }

    fn number(value: usize) -> Self {
        Self::text(thousands(value))
    }

    fn icon(azure_type: &str, text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            mark: Some(Mark::Icon(azure_type.to_owned())),
            ..Self::text(text)
        }
    }

    fn dot(color: &str, text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            mark: Some(Mark::Dot(color.to_owned())),
            ..Self::text(text)
        }
    }

    /// A quieter second line.
    fn over(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    fn external(mut self, url: impl Into<String>) -> Self {
        self.link = Some((url.into(), true));
        self
    }

    /// A link to somewhere else in the document, or none.
    fn to(mut self, target: Option<String>) -> Self {
        self.link = target.map(|target| (target, false));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_thousands_groups_digits_by_three() {
        for (value, text) in [
            (0, "0"),
            (999, "999"),
            (1_090, "1,090"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(thousands(value), text);
        }
    }

    #[test]
    fn unit_dated_keeps_a_stamp_it_cannot_read() {
        assert_eq!(
            dated("2026-12-19T17:53:00+00:00", "%-d %B %Y"),
            "19 December 2026"
        );
        assert_eq!(dated("yesterday", "%-d %B %Y"), "yesterday");
    }

    #[test]
    fn unit_mostly_names_the_first_of_equal_families() {
        let labels = crate::labels::Labels::default();
        let mut mix = Mix::default();
        mix[Family::Data.index()] = 2;
        mix[Family::Network.index()] = 2;

        assert_eq!(mostly(&mix, &labels.report.families), "Networking");
    }
}
