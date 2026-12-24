//! Charts for the reports, drawn once as SVG: the PDF embeds the vectors and
//! Word a picture of the same drawing.
//!
//! A chart is one of a closed set of forms, and sits on a panel with a title.
//! A row of panels is one figure the width of the text column. Every colour,
//! radius and family comes from the theme, and every word from the caller.

mod draw;

use super::theme::ThemeTokens;
pub(crate) use draw::{Anchor, LEADER, Mark, TRACK};

/// Drawing units across the text column: four to the millimetre, as for the
/// diagrams (`diagram::page`), so one unit is 0.25 mm in print.
pub(crate) const WIDTH: f64 = 680.0;
/// Space between two panels, across and down the page.
pub(crate) const GAP: f64 = 14.0;

/// A share of a whole, or a series in a legend.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    pub label: String,
    pub count: usize,
    pub color: String,
}

/// A named row whose bar is split by the caller's series.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stack {
    pub label: String,
    /// Printed at the right-hand end; empty prints nothing.
    pub value: String,
    pub parts: Vec<(usize, String)>,
}

/// A named row with one bar. `rest` draws a paler length after it: what is
/// left to win, or what is not yet covered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bar {
    pub label: String,
    pub detail: String,
    pub value: String,
    pub length: f64,
    pub rest: f64,
    pub color: String,
}

/// One address range and the pieces of it that are taken, as shares of it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Span {
    pub label: String,
    pub detail: String,
    pub pieces: Vec<(f64, f64)>,
    pub value: String,
    pub flag: String,
    pub flagged: bool,
}

/// A line of a list. An icon leads it, or a dot of `color`, or nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Item {
    /// The Azure type whose icon to show.
    pub icon: String,
    pub color: String,
    pub title: String,
    pub detail: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Chart {
    /// One thick bar split into parts, with a legend that carries the counts.
    Split { parts: Vec<Part> },
    /// Rows on one scale, each split by the same series. `full` stretches
    /// every row to the whole width, for shares rather than sizes.
    Stacks {
        rows: Vec<Stack>,
        thickness: f64,
        full: bool,
        legend: Vec<(String, String)>,
    },
    /// Labels on the left, bars in the middle, values on the right.
    Bars { rows: Vec<Bar> },
    /// Counts by row and column, shaded within each column's own colour.
    Heat {
        columns: Vec<(String, String)>,
        rows: Vec<(String, Vec<usize>)>,
    },
    /// Which pairs of names meet, by index into `names`.
    Pairs {
        names: Vec<String>,
        pairs: Vec<(usize, usize)>,
        color: String,
    },
    /// One share of a whole, with the figure in the middle.
    Ring {
        share: f64,
        value: String,
        detail: String,
        color: String,
    },
    /// Address ranges and how much of each is taken.
    Spans {
        headings: [String; 3],
        rows: Vec<Span>,
        color: String,
        flag_color: String,
    },
    /// Where the resources are.
    Map { locations: Vec<super::NameCount> },
    /// Counts over a run of equal steps, such as months.
    Columns {
        columns: Vec<(String, usize)>,
        color: String,
    },
    /// Names to read rather than lengths to compare.
    List { items: Vec<Item>, large: bool },
    /// One figure and what it counts.
    Number { value: String, label: String },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Panel {
    pub title: String,
    pub chart: Chart,
    /// A line beneath the chart: what it leaves out, or how to read it.
    pub note: String,
    /// Whether the title already says that this is only the first of more, so
    /// that a slide need not repeat it when it fits fewer.
    pub partial: bool,
}

impl Panel {
    pub fn new(title: impl Into<String>, chart: Chart) -> Self {
        Self {
            title: title.into(),
            chart,
            note: String::new(),
            partial: false,
        }
    }

    pub fn partial(mut self) -> Self {
        self.partial = true;
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
}

/// A row of panels, ready to place at the width of the text column.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Figure {
    pub svg: String,
    /// The same information as words, for a reader who cannot see it.
    pub alt: String,
    /// In drawing units; [`WIDTH`] wide.
    pub height: f64,
}

/// One panel's marks, from the origin.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawing {
    pub marks: Vec<Mark>,
    /// In drawing units.
    pub height: f64,
}

/// Panels drawn one above the other to fit a space on a slide.
///
/// Rows that do not fit are left out from the end, and `showing` says how many
/// are left of how many. Room to spare goes to the rows, up to what each form
/// can take before it looks stretched.
pub(crate) fn fit(
    tokens: &ThemeTokens,
    ground: &str,
    panels: &[Panel],
    (width, height): (f64, f64),
    showing: &dyn Fn(usize, usize) -> String,
) -> Drawing {
    let gaps = STACKED * panels.len().saturating_sub(1) as f64;
    let mut panels = panels.to_vec();
    // A map keeps its shape, so one too tall for its space is drawn narrower.
    let full = width;
    let mut width = width;
    if let [panel] = &panels[..]
        && matches!(panel.chart, Chart::Map { .. })
    {
        while width > full * 0.4 && draw::sheet(tokens, ground, panel, width, 0.0).height > height {
            width -= full * 0.01;
        }
    }
    let inset = (full - width) / 2.0;
    let natural = |panels: &[Panel], air: f64| -> Vec<f64> {
        panels
            .iter()
            .map(|panel| draw::sheet(tokens, ground, panel, width, panel.chart.air(air)).height)
            .collect()
    };
    let totals: Vec<usize> = panels.iter().map(|panel| panel.chart.rows()).collect();
    let notes: Vec<String> = panels.iter().map(|panel| panel.note.clone()).collect();
    loop {
        let heights = natural(&panels, -1.0);
        if heights.iter().sum::<f64>() + gaps <= height {
            break;
        }
        // The longest list gives way first.
        let longest = panels
            .iter()
            .enumerate()
            .filter(|(_, panel)| panel.chart.rows() > 1)
            .max_by(|(a, _), (b, _)| heights[*a].total_cmp(&heights[*b]))
            .map(|(index, _)| index);
        let Some(longest) = longest else { break };
        let rows = panels[longest].chart.rows();
        panels[longest].chart.keep(rows - 1);
        if !panels[longest].partial {
            panels[longest].note =
                format!("{} {}", showing(rows - 1, totals[longest]), notes[longest])
                    .trim()
                    .to_owned();
        }
    }
    // Between two of these a form grows in proportion to its air.
    let [least, middle, most] =
        [-1.0, 0.0, 1.0].map(|air| natural(&panels, air).iter().sum::<f64>() + gaps);
    let share = |low: f64, high: f64| {
        if high > low {
            ((height - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let air = if height < middle {
        share(least, middle) - 1.0
    } else {
        share(middle, most)
    };
    let mut marks = Vec::new();
    let mut top = 0.0;
    for panel in &panels {
        let drawing = draw::sheet(tokens, ground, panel, width, panel.chart.air(air));
        marks.extend(drawing.marks.into_iter().map(|mark| mark.moved(inset, top)));
        top += drawing.height + STACKED;
    }
    Drawing {
        marks,
        height: (top - STACKED).max(0.0),
    }
}

/// The heights a set of panels takes: with one row of each chart, with as few
/// as are still worth their place, with every row, and spread out to the most
/// they can fill.
pub(crate) fn extent(tokens: &ThemeTokens, panels: &[Panel], width: f64) -> [f64; 4] {
    const FEWEST: usize = 3;
    let gaps = STACKED * panels.len().saturating_sub(1) as f64;
    let at = |panels: &[Panel], air: f64| {
        panels
            .iter()
            .map(|panel| draw::sheet(tokens, "", panel, width, panel.chart.air(air)).height)
            .sum::<f64>()
            + gaps
    };
    let cut = |rows: usize| {
        let mut panels = panels.to_vec();
        for panel in &mut panels {
            panel.chart.keep(rows);
        }
        at(&panels, -1.0)
    };
    [cut(1), cut(FEWEST), at(panels, 0.0), at(panels, 1.0)]
}

/// Space between two charts on one panel.
const STACKED: f64 = 20.0;

/// What a set of panels says, for their alternative text.
pub(crate) fn words(panels: &[Panel]) -> String {
    panels
        .iter()
        .map(|p| {
            if p.title.is_empty() {
                format!("{}.", p.chart.words())
            } else {
                format!("{}: {}.", p.title, p.chart.words())
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Draw `panels` side by side at equal widths and one height.
pub(crate) fn row(tokens: &ThemeTokens, panels: &[Panel]) -> Figure {
    draw::row(tokens, panels)
}

impl Mark {
    fn moved(mut self, right: f64, down: f64) -> Self {
        match &mut self {
            Self::Text { x, y, .. }
            | Self::Rect { x, y, .. }
            | Self::Bar { x, y, .. }
            | Self::Map { x, y, .. }
            | Self::Icon { x, y, .. }
            | Self::Ring { cx: x, cy: y, .. } => {
                *x += right;
                *y += down;
            }
            Self::Line { from, to, .. } => {
                for end in [from, to] {
                    end.0 += right;
                    end.1 += down;
                }
            }
        }
        self
    }
}

impl Chart {
    /// Rows that can be left out from the end: one for a chart that is whole
    /// or nothing.
    fn rows(&self) -> usize {
        match self {
            Self::Stacks { rows, .. } => rows.len(),
            Self::Bars { rows } => rows.len(),
            Self::Heat { rows, .. } => rows.len(),
            Self::Spans { rows, .. } => rows.len(),
            Self::List { items, .. } => items.len(),
            Self::Pairs { names, .. } => names.len(),
            Self::Split { .. }
            | Self::Ring { .. }
            | Self::Map { .. }
            | Self::Columns { .. }
            | Self::Number { .. } => 1,
        }
    }

    fn keep(&mut self, most: usize) {
        match self {
            Self::Stacks { rows, .. } => rows.truncate(most),
            Self::Bars { rows } => rows.truncate(most),
            Self::Heat { rows, .. } => rows.truncate(most),
            Self::Spans { rows, .. } => rows.truncate(most),
            Self::List { items, .. } => items.truncate(most),
            Self::Pairs { names, pairs, .. } => {
                names.truncate(most);
                pairs.retain(|(a, b)| *a < most && *b < most);
            }
            Self::Split { .. }
            | Self::Ring { .. }
            | Self::Map { .. }
            | Self::Columns { .. }
            | Self::Number { .. } => {}
        }
    }

    /// Drawing units for `share` of the air it can take: one is as loose as it
    /// goes and minus one as tight.
    fn air(&self, share: f64) -> f64 {
        share
            * if share < 0.0 {
                self.squeeze()
            } else {
                self.stretch()
            }
    }

    /// How much closer the rows of a slide can stand than those in print.
    fn squeeze(&self) -> f64 {
        match self {
            Self::Spans { .. } => 6.0,
            Self::Stacks { .. } | Self::Bars { .. } | Self::List { .. } => 4.0,
            Self::Ring { .. } => 12.0,
            Self::Split { .. }
            | Self::Heat { .. }
            | Self::Pairs { .. }
            | Self::Columns { .. }
            | Self::Number { .. }
            | Self::Map { .. } => 0.0,
        }
    }

    /// The most that each row, or the whole of a chart with none, can grow by.
    fn stretch(&self) -> f64 {
        // A few rows can stand further apart than many.
        let rows = (170.0 / self.rows().max(1) as f64).clamp(18.0, 46.0);
        match self {
            Self::Split { .. } => 18.0,
            Self::Stacks { .. } | Self::Bars { .. } => rows,
            Self::Heat { .. } => 8.0,
            Self::Pairs { .. } => 14.0,
            Self::Spans { .. } => 10.0,
            Self::Ring { .. } => 26.0,
            Self::Columns { .. } => 130.0,
            Self::List { .. } => rows * 0.5,
            Self::Number { .. } => 16.0,
            Self::Map { .. } => 0.0,
        }
    }

    /// What the chart says, for its alternative text.
    fn words(&self) -> String {
        let list = |items: Vec<String>| items.join(", ");
        match self {
            Self::Split { parts } => list(
                parts
                    .iter()
                    .filter(|p| p.count > 0)
                    .map(|p| format!("{} {}", p.label, p.count))
                    .collect(),
            ),
            Self::Stacks { rows, .. } => list(
                rows.iter()
                    .map(|r| format!("{} {}", r.label, r.value).trim().to_owned())
                    .collect(),
            ),
            Self::Bars { rows } => list(
                rows.iter()
                    .map(|r| format!("{} {}", r.label, r.value))
                    .collect(),
            ),
            Self::Heat { columns, rows } => list(
                rows.iter()
                    .map(|(name, counts)| {
                        let counts: Vec<_> = columns
                            .iter()
                            .zip(counts)
                            .filter(|(_, n)| **n > 0)
                            .map(|((column, _), n)| format!("{column} {n}"))
                            .collect();
                        format!("{name} ({})", counts.join(", "))
                    })
                    .collect(),
            ),
            Self::Pairs { names, pairs, .. } => list(
                pairs
                    .iter()
                    .filter_map(|(a, b)| Some(format!("{} / {}", names.get(*a)?, names.get(*b)?)))
                    .collect(),
            ),
            Self::Ring { value, detail, .. } => format!("{value} ({detail})"),
            Self::Spans { rows, .. } => list(
                rows.iter()
                    .map(|r| format!("{} {} {}", r.label, r.detail, r.value))
                    .collect(),
            ),
            Self::Map { locations } => list(
                locations
                    .iter()
                    .map(|l| format!("{} {}", l.display, l.count))
                    .collect(),
            ),
            Self::Columns { columns, .. } => list(
                columns
                    .iter()
                    .filter(|(_, n)| *n > 0)
                    .map(|(name, n)| format!("{name} {n}"))
                    .collect(),
            ),
            Self::List { items, .. } => list(
                items
                    .iter()
                    .map(|item| {
                        let after: Vec<&str> = [item.detail.as_str(), item.value.as_str()]
                            .into_iter()
                            .filter(|text| !text.is_empty())
                            .collect();
                        if after.is_empty() {
                            item.title.clone()
                        } else {
                            format!("{} ({})", item.title, after.join(", "))
                        }
                    })
                    .collect(),
            ),
            Self::Number { value, label } => format!("{value} {label}"),
        }
    }
}

#[cfg(test)]
mod tests;
