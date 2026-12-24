//! What a summary presentation says, before it is written as one. The slides
//! are composed beside the printed pages (`document::compose`) and draw the
//! same charts, so the two cannot disagree about a figure.

use super::branding::BrandingContext;
use super::figure::Panel;
use super::theme::Tone;
use super::{ReportContext, ReportKind};

#[derive(Debug)]
pub(crate) struct Deck {
    pub title: String,
    pub company: String,
    /// The stored time of the snapshot, which dates the file too.
    pub created_at: String,
    /// At the foot of every slide of charts.
    pub footer: String,
    pub slides: Vec<Slide>,
}

#[derive(Debug)]
pub(crate) struct Slide {
    /// The part of the presentation it belongs to, as PowerPoint groups them.
    pub section: String,
    pub tone: Tone,
    /// The topic, over the title.
    pub topic: String,
    /// What the slide says. Never ends in a full stop.
    pub title: String,
    pub lead: String,
    pub frame: Frame,
    /// Paragraphs for the speaker.
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub(crate) enum Frame {
    /// Artwork from edge to edge, with the title at its foot.
    Cover {
        facts: Vec<Fact>,
    },
    /// One figure on artwork at the left, and charts beside it.
    Headline {
        figure: Fact,
        rest: Vec<Fact>,
        rows: Vec<Row>,
    },
    Charts {
        rows: Vec<Row>,
    },
    Photographs {
        shots: Vec<Shot>,
    },
}

#[derive(Debug)]
pub(crate) struct Fact {
    pub value: String,
    pub label: String,
}

/// Cells side by side.
pub(crate) type Row = Vec<Cell>;

/// Cards one above the other. `share` is its width against its neighbours'.
#[derive(Debug)]
pub(crate) struct Cell {
    pub share: f64,
    pub cards: Vec<Card>,
}

/// Charts that belong together, on one card.
pub(crate) type Card = Vec<Panel>;

#[derive(Debug)]
pub(crate) struct Shot {
    pub png: Vec<u8>,
    pub caption: String,
    pub detail: String,
}

impl Deck {
    pub fn compose(report: &ReportContext, kind: ReportKind, branding: &BrandingContext) -> Self {
        super::document::deck(report, kind, branding)
    }
}
