#[path = "compose/mod.rs"]
mod compose;

pub(super) use compose::{CoverWords, dashboard, deck, percent, readable};

use std::borrow::Cow;

use serde::Serialize;

use super::branding::BrandingContext;
use super::figure::Figure;
use super::fonts::{Weight, text_width};
use super::theme::Tone;
use super::{ReportContext, ReportDepth, ReportKind};
use crate::diagram::assets::DiagramAsset;

#[derive(Debug, Serialize)]
pub(crate) struct PrintDocument<'a> {
    pub cover: Cover<'a>,
    pub depth: ReportDepth,
    pub blocks: Vec<Block<'a>>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Cover<'a> {
    /// Which of the theme's covers this is.
    pub tone: Tone,
    pub product_mark: bool,
    /// Who, when and what: the few facts a poster cover prints.
    pub facts: Vec<Statistic<'a>>,
    /// The report's own name, for the foot of every page.
    pub name: Cow<'a, str>,
    /// When the snapshot was collected, written out.
    pub dated: String,
    pub title: Cow<'a, str>,
    pub subtitle: Cow<'a, str>,
    pub company: Cow<'a, str>,
    pub tenant: Cow<'a, str>,
    pub snapshot: Cow<'a, str>,
    pub collected: Cow<'a, str>,
    pub status: Cow<'a, str>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Block<'a> {
    /// A new page: the part of the report it belongs to, its title and one or
    /// two sentences saying what the page shows.
    Page {
        id: String,
        section: Cow<'a, str>,
        title: Cow<'a, str>,
        lead: Vec<TextRun<'a>>,
    },
    /// A sheet of its own that opens one part of a document.
    Opener {
        /// Which of the theme's covers it wears.
        tone: Tone,
        title: Cow<'a, str>,
        subtitle: Cow<'a, str>,
    },
    /// A heading with a line under it and, when there is one, its diagram.
    Picture {
        /// What links point at; empty when nothing does.
        id: String,
        title: Cow<'a, str>,
        lead: Cow<'a, str>,
        /// A quieter line under that, or empty.
        note: String,
        slug: Option<Cow<'a, str>>,
    },
    /// The pages of a long report, by part.
    Contents {
        parts: Vec<ContentsPart<'a>>,
    },
    /// Everything recorded about one resource.
    Record {
        id: String,
        icon: String,
        name: Cow<'a, str>,
        detail: String,
        /// Set two to a row.
        settings: Vec<RecordValue>,
        /// Set across the whole width: lists and identifiers.
        wide: Vec<RecordValue>,
    },
    /// What to do first, each with what it is about.
    Actions {
        items: Vec<ActionItem<'a>>,
    },
    /// One check: what it found, why that matters and how to fix it.
    Check {
        id: String,
        /// Of its severity. The words under the title name it too.
        color: String,
        title: Cow<'a, str>,
        lead: Vec<TextRun<'a>>,
        why_title: Cow<'a, str>,
        why: Cow<'a, str>,
        fix_title: Cow<'a, str>,
        steps: Vec<&'a str>,
        source: Option<SourceLink<'a>>,
    },
    /// Photographs, two to a row.
    Gallery {
        items: Vec<GalleryItem<'a>>,
    },
    /// A row of charts. The words travel with the picture.
    Figure {
        slug: String,
        #[serde(skip)]
        svg: String,
        alt: String,
    },
    Statistics {
        items: Vec<Statistic<'a>>,
    },
    Table {
        style: TableKind,
        /// Printed with the table; empty when a heading above names it.
        title: Cow<'a, str>,
        note: Cow<'a, str>,
        keep_together: bool,
        columns: Vec<TableColumn<'a>>,
        rows: Vec<Vec<Cow<'a, str>>>,
        links: Vec<TableLink>,
        marks: Vec<CellMark>,
        details: Vec<CellDetail>,
    },
    EmptyState {
        text: Cow<'a, str>,
    },
}

pub(super) fn external_link_svg(color: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6M10 14 21 3"/><path d="M21 14v5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5"/></svg>"#
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ParagraphStyle {
    Body,
    Muted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TextStyle {
    Normal,
    Strong,
    Mono,
}

#[derive(Debug, Serialize)]
pub(crate) struct TextRun<'a> {
    pub text: Cow<'a, str>,
    pub style: TextStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<Cow<'a, str>>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Statistic<'a> {
    pub value: Cow<'a, str>,
    pub label: Cow<'a, str>,
}

#[derive(Debug, Serialize)]
pub(crate) struct TableLink {
    pub row: usize,
    pub column: usize,
    pub target: String,
    pub external: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct ActionItem<'a> {
    pub icon: String,
    pub title: Cow<'a, str>,
    pub detail: String,
    /// Where this document says more.
    pub target: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct SourceLink<'a> {
    pub title: Cow<'a, str>,
    pub url: Cow<'a, str>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ContentsPart<'a> {
    pub title: Cow<'a, str>,
    pub items: Vec<ContentsItem>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ContentsItem {
    pub title: String,
    pub detail: String,
    pub target: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct RecordValue {
    pub label: String,
    /// Usually one; a list keeps its items apart so each can be a link.
    pub values: Vec<RecordText>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RecordText {
    pub text: String,
    /// A record elsewhere in this document.
    pub target: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct GalleryItem<'a> {
    pub slug: String,
    #[serde(skip)]
    pub png: &'a [u8],
    pub caption: Cow<'a, str>,
    pub detail: Cow<'a, str>,
}

/// A quieter second line under the words in a table cell.
#[derive(Debug, Serialize)]
pub(crate) struct CellDetail {
    pub row: usize,
    pub column: usize,
    pub text: String,
}

/// What stands before the words in a table cell.
#[derive(Debug, Serialize)]
pub(crate) struct CellMark {
    pub row: usize,
    pub column: usize,
    #[serde(flatten)]
    pub mark: Mark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mark {
    /// The icon of an Azure resource type.
    Icon(String),
    /// A dot in this colour. The words beside it carry the meaning.
    Dot(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TableKind {
    Data,
}

#[derive(Debug, Serialize)]
pub(crate) struct TableColumn<'a> {
    pub label: Cow<'a, str>,
    pub mono: bool,
    /// Set against the right-hand edge, for numbers.
    pub end: bool,
    pub weight: u32,
}

/// Column shares from the width of the words themselves. When they do not all
/// fit, the widest columns give way first, so a one-word column never wraps to
/// make room for a long name that wraps anyway.
pub(crate) fn measured_weights(
    headers: &[&str],
    rows: &[Vec<Cow<'_, str>>],
    marks: &[CellMark],
    details: &[CellDetail],
) -> Vec<u32> {
    /// The text column of an A4 page less a panel's own edges, in points.
    const ROOM: f64 = 456.0;
    const INSET: f64 = 11.0;
    const MARK: f64 = 17.0;
    let natural: Vec<f64> = headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            let widest = rows
                .iter()
                .filter_map(|row| row.get(index))
                .map(|value| text_width(value, 9.0, Weight::Regular))
                .fold(0.0, f64::max);
            let widest = details
                .iter()
                .filter(|detail| detail.column == index)
                .map(|detail| text_width(&detail.text, 8.0, Weight::Regular))
                .fold(widest, f64::max);
            let mark = if marks.iter().any(|mark| mark.column == index) {
                MARK
            } else {
                0.0
            };
            (widest + mark).max(text_width(header, 8.5, Weight::SemiBold)) + INSET
        })
        .collect();
    let mut widths = natural.clone();
    if natural.iter().sum::<f64>() > ROOM {
        // The level at which capping every column makes them fit: raise it
        // column by column, narrowest first.
        let mut sorted = natural.clone();
        sorted.sort_by(f64::total_cmp);
        let mut left = ROOM;
        let mut level = ROOM / sorted.len().max(1) as f64;
        for (index, width) in sorted.iter().enumerate() {
            level = left / (sorted.len() - index) as f64;
            if *width > level {
                break;
            }
            left -= width;
        }
        for width in &mut widths {
            *width = width.min(level);
        }
    }
    widths.iter().map(|width| width.round() as u32).collect()
}

impl<'a> PrintDocument<'a> {
    /// One of the printed reports.
    pub fn compose(
        report: &'a ReportContext,
        kind: ReportKind,
        depth: ReportDepth,
        branding: &'a BrandingContext,
        diagrams: &'a [DiagramAsset],
    ) -> Self {
        compose::document(report, kind, depth, branding, diagrams)
    }

    pub fn icon_types(&self) -> impl Iterator<Item = &str> {
        self.blocks.iter().flat_map(|block| match block {
            Block::Record { icon, .. } => vec![icon.as_str()],
            Block::Actions { items } => items.iter().map(|item| item.icon.as_str()).collect(),
            Block::Table { marks, .. } => marks
                .iter()
                .filter_map(|mark| match &mark.mark {
                    Mark::Icon(azure_type) => Some(azure_type.as_str()),
                    Mark::Dot(_) => None,
                })
                .collect(),
            _ => Vec::new(),
        })
    }
}

impl<'a> Block<'a> {
    pub fn figure(slug: impl Into<String>, figure: Figure) -> Self {
        Self::Figure {
            slug: slug.into(),
            svg: figure.svg,
            alt: figure.alt,
        }
    }
}

/// `**bold**` in a label becomes a strong run. Azure allows no asterisk in a
/// name, so a filled-in name never opens one.
pub(super) fn emphasised<'a>(text: &str) -> Vec<TextRun<'a>> {
    text.split("**")
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(index, part)| TextRun {
            text: Cow::Owned(part.to_owned()),
            style: if index % 2 == 1 {
                TextStyle::Strong
            } else {
                TextStyle::Normal
            },
            severity: None,
        })
        .collect()
}

pub(super) fn normal<'a>(text: impl Into<Cow<'a, str>>) -> TextRun<'a> {
    TextRun {
        text: text.into(),
        style: TextStyle::Normal,
        severity: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_measured_weights_keep_short_columns_whole_when_a_long_one_wraps() {
        let long =
            "a-resource-name-that-runs-on-and-on-past-anything-a-page-could-hold-in-one-line";
        let rows = vec![vec![
            Cow::Borrowed(long),
            Cow::Borrowed(long),
            Cow::Borrowed("None seen"),
        ]];

        let weights = measured_weights(&["Name", "Group", "Backup"], &rows, &[], &[]);

        let short = text_width("None seen", 9.0, Weight::Regular) + 11.0;
        assert_eq!(f64::from(weights[2]), short.round());
        assert_eq!(weights[0], weights[1]);
        assert!(weights.iter().sum::<u32>() <= 458, "{weights:?}");
    }

    #[test]
    fn unit_emphasised_reads_strong_words_between_asterisks() {
        let runs = emphasised("The **largest** one");

        let seen: Vec<_> = runs.iter().map(|r| (r.text.as_ref(), r.style)).collect();
        assert_eq!(
            seen,
            [
                ("The ", TextStyle::Normal),
                ("largest", TextStyle::Strong),
                (" one", TextStyle::Normal)
            ]
        );
    }
}
