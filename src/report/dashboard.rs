//! What the Excel workbook's first sheet shows: the figures and comparisons of
//! the reports, as values a spreadsheet can chart.

use std::collections::BTreeMap;

use super::ReportContext;
use super::branding::BrandingContext;

pub(crate) struct Dashboard {
    pub dated: String,
    pub subtitle: String,
    pub measures: Vec<Measure>,
    pub sections: Vec<Section>,
    pub checks: Vec<Check>,
    /// What each finding is about, by the id it records: a name, and where
    /// that is.
    pub subjects: BTreeMap<String, (String, String)>,
}

/// A headline figure.
pub(crate) struct Measure {
    pub value: Amount,
    pub label: String,
    /// Whether it counts something that needs attention.
    pub alarming: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Amount {
    Count(usize),
    /// From 0 to 1.
    Share(f64),
}

/// A heading, a sentence and rows of charts. The widths in a row add up to
/// [`COLUMNS`] at most.
pub(crate) struct Section {
    pub title: String,
    pub lead: String,
    pub rows: Vec<Vec<(u16, Plot)>>,
}

/// How many headline figures fit side by side. Charts take whole numbers of
/// them, so every edge on the sheet lines up.
pub(crate) const COLUMNS: u16 = 6;

pub(crate) struct Plot {
    pub title: String,
    pub form: Form,
}

pub(crate) enum Form {
    /// The parts of a whole, each with its colour.
    Parts(Vec<Part>),
    /// Named lengths, longest first.
    Bars(Vec<Part>),
    /// Named rows, each split by the same series.
    Stacks {
        names: Vec<String>,
        series: Vec<Series>,
    },
    /// How far along something is, from 0 to 1.
    Gauge { share: f64, detail: String },
}

pub(crate) struct Part {
    pub name: String,
    pub count: usize,
    pub color: String,
}

pub(crate) struct Series {
    pub name: String,
    pub color: String,
    /// One for each row.
    pub counts: Vec<usize>,
}

/// A check that found something, with its advice.
pub(crate) struct Check {
    pub query: String,
    pub name: String,
    /// High, medium, low, info.
    pub severity: usize,
    pub findings: usize,
    /// None when its findings name no resource, which is not the same as none
    /// affected.
    pub affected: Option<usize>,
    pub why: String,
    pub fix: String,
    /// A web page, or empty.
    pub source: String,
}

impl Dashboard {
    pub fn compose(report: &ReportContext, branding: &BrandingContext) -> Self {
        super::document::dashboard(report, branding)
    }
}
