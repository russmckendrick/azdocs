//! Puts [`Chart`]s on paper. Each form draws at the origin and reports its
//! height; [`row`] measures them all, then lays the panels out at one height.

use std::fmt::Write as _;

use super::{Bar, Chart, Drawing, Figure, GAP, Item, Panel, Part, Span, Stack, WIDTH};
use crate::diagram::callouts::{self, Callout};
use crate::diagram::icons;
use crate::report::fonts::{Weight, cut, text_width, wrap};
use crate::report::theme::ThemeTokens;
use crate::report::world_map::{self, View};

/// Points to drawing units: a unit is 0.25 mm.
const PT: f64 = 1.0 / 0.708_66;
const TITLE: f64 = 10.0 * PT;
const BODY: f64 = 9.0 * PT;
const SMALL: f64 = 8.0 * PT;
/// Inside edge of a panel.
const PAD: f64 = 17.0;
/// Space between two fills that touch, so they never read as one.
const HAIR: f64 = 2.0;

pub(super) fn row(tokens: &ThemeTokens, panels: &[Panel]) -> Figure {
    let count = panels.len().max(1) as f64;
    let width = (WIDTH - GAP * (count - 1.0)) / count;
    let inner = width - 2.0 * PAD;
    let drawn: Vec<(f64, String)> = panels
        .iter()
        .map(|panel| {
            let drawing = sheet(tokens, &tokens.palette.card, panel, inner, 0.0);
            (drawing.height, svg(&drawing.marks))
        })
        .collect();
    let height = drawn.iter().map(|(h, _)| *h).fold(0.0, f64::max) + 2.0 * PAD;
    let typography = &tokens.typography;
    let family = &typography.sans;
    // The layout radius is in points, as Typst draws its own panels.
    let radius = f64::from(tokens.layout.radius_pt) * PT;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH}\" height=\"{h}\" viewBox=\"0 0 {WIDTH} {h}\"><g font-family=\"{}\">",
        xml(family),
        h = num(height),
    );
    for (index, (_, body)) in drawn.iter().enumerate() {
        let x = index as f64 * (width + GAP);
        let _ = write!(
            svg,
            "<rect x=\"{}\" y=\"0\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"/><g transform=\"translate({} {PAD})\">{body}</g>",
            num(x),
            num(width),
            num(height),
            num(radius),
            xml(&tokens.palette.card),
            num(x + PAD),
        );
    }
    svg.push_str("</g></svg>");
    Figure {
        svg,
        alt: super::words(panels),
        height,
    }
}

/// Draw one panel's title, chart and note at the origin, without the panel
/// behind them. `ground` is that panel's colour. `air` is the extra space, or
/// thickness, given to each row of the chart.
pub(super) fn sheet(
    tokens: &ThemeTokens,
    ground: &str,
    panel: &Panel,
    width: f64,
    air: f64,
) -> Drawing {
    let mut pen = Pen::new(tokens, ground, air);
    let mut y = 0.0;
    if !panel.title.is_empty() {
        // A title a little too long for its panel is set smaller, not cut.
        let needed = text_width(&panel.title, TITLE, Weight::SemiBold);
        let size = TITLE * (width / needed).clamp(0.85, 1.0);
        let title = cut(&panel.title, size, Weight::SemiBold, width);
        pen.text(0.0, TITLE * 0.8, size, Weight::SemiBold, Ink::Main, &title);
        y = TITLE + 11.0 + air.max(0.0) * 0.6;
    }
    y += pen.chart(&panel.chart, width, y);
    if !panel.note.is_empty() {
        y += 9.0 + air.max(0.0) * 0.6;
        for line in wrap(&panel.note, SMALL, Weight::Regular, width, 4) {
            pen.text(
                0.0,
                y + SMALL * 0.8,
                SMALL,
                Weight::Regular,
                Ink::Muted,
                &line,
            );
            y += SMALL * 1.35;
        }
    }
    Drawing {
        marks: pen.marks,
        height: y,
    }
}

/// One thing on the paper, in drawing units. The printed reports write marks
/// as SVG and the slides as shapes, so a chart looks the same in both.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mark {
    Text {
        x: f64,
        /// The baseline.
        y: f64,
        size: f64,
        weight: Weight,
        fill: String,
        anchor: Anchor,
        value: String,
    },
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        radius: f64,
        fill: String,
        opacity: f64,
    },
    /// Square where it meets the axis, rounded where the value ends.
    Bar {
        x: f64,
        y: f64,
        length: f64,
        thick: f64,
        radius: f64,
        fill: String,
        opacity: f64,
    },
    /// A share of a circle, over a paler whole one.
    Ring {
        cx: f64,
        cy: f64,
        radius: f64,
        stroke: f64,
        share: f64,
        color: String,
    },
    Line {
        from: (f64, f64),
        to: (f64, f64),
        color: String,
    },
    /// The land and the markers, as a drawing of their own.
    Map {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        svg: String,
    },
    /// The icon of an Azure type.
    Icon {
        x: f64,
        y: f64,
        size: f64,
        azure_type: String,
    },
}

fn svg(marks: &[Mark]) -> String {
    let mut out = String::new();
    for mark in marks {
        // Writing to a string cannot fail.
        let _ = match mark {
            Mark::Text {
                x,
                y,
                size,
                weight,
                fill,
                anchor,
                value,
            } => {
                let anchor = match anchor {
                    Anchor::Start => "",
                    Anchor::Middle => " text-anchor=\"middle\"",
                    Anchor::End => " text-anchor=\"end\"",
                };
                write!(
                    out,
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\" font-weight=\"{}\" fill=\"{}\"{anchor}>{}</text>",
                    num(*x),
                    num(*y),
                    num(*size),
                    weight.css(),
                    xml(fill),
                    xml(value),
                )
            }
            Mark::Rect {
                x,
                y,
                width,
                height,
                radius,
                fill,
                opacity,
            } => write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"{}/>",
                num(*x),
                num(*y),
                num(*width),
                num(*height),
                num(*radius),
                xml(fill),
                see_through(*opacity),
            ),
            Mark::Bar {
                x,
                y,
                length,
                thick,
                radius,
                fill,
                opacity,
            } => write!(
                out,
                "<path d=\"M{x0} {y0}H{x1}a{r} {r} 0 0 1 {r} {r}V{y1}a{r} {r} 0 0 1 -{r} {r}H{x0}Z\" fill=\"{}\"{}/>",
                xml(fill),
                see_through(*opacity),
                x0 = num(*x),
                y0 = num(*y),
                x1 = num(x + length - radius),
                y1 = num(y + thick - radius),
                r = num(*radius),
            ),
            Mark::Ring {
                cx,
                cy,
                radius,
                stroke,
                share,
                color,
            } => {
                let around = std::f64::consts::TAU * radius;
                let circle = format!(
                    "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"{}\" fill=\"none\" stroke=\"{}\"",
                    num(*radius),
                    xml(color),
                    cx = num(*cx),
                    cy = num(*cy),
                );
                let stroke = num(*stroke);
                let track = write!(
                    out,
                    "{circle} stroke-opacity=\"{TRACK}\" stroke-width=\"{stroke}\"/>"
                );
                if *share > 0.0 {
                    write!(
                        out,
                        "{circle} stroke-width=\"{stroke}\" stroke-linecap=\"round\" stroke-dasharray=\"{} {}\" transform=\"rotate(-90 {} {})\"/>",
                        num(around * share),
                        num(around),
                        num(*cx),
                        num(*cy),
                    )
                } else {
                    track
                }
            }
            Mark::Line { from, to, color } => write!(
                out,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{LEADER}\"/>",
                num(from.0),
                num(from.1),
                num(to.0),
                num(to.1),
                xml(color),
            ),
            Mark::Map { x, y, svg, .. } => write!(
                out,
                "{}",
                svg.replacen(
                    "<svg ",
                    &format!("<svg x=\"{}\" y=\"{}\" ", num(*x), num(*y)),
                    1
                )
            ),
            Mark::Icon {
                x,
                y,
                size,
                azure_type,
            } => write!(
                out,
                "<image x=\"{}\" y=\"{}\" width=\"{size}\" height=\"{size}\" href=\"{}\"/>",
                num(*x),
                num(*y),
                icons::svg_data_uri(azure_type),
                size = num(*size),
            ),
        };
    }
    out
}

/// How strongly the rest of a ring shows, and the width of a map's leaders.
pub(crate) const TRACK: f64 = 0.16;
pub(crate) const LEADER: f64 = 0.8;

fn see_through(opacity: f64) -> String {
    if opacity < 1.0 {
        format!(" fill-opacity=\"{}\"", num(opacity))
    } else {
        String::new()
    }
}

#[derive(Clone, Copy)]
enum Ink {
    Main,
    Muted,
    /// On a filled bar.
    Paper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchor {
    Start,
    Middle,
    End,
}

struct Pen<'t> {
    tokens: &'t ThemeTokens,
    /// The colour of the panel being drawn on.
    ground: &'t str,
    air: f64,
    marks: Vec<Mark>,
}

impl<'t> Pen<'t> {
    fn new(tokens: &'t ThemeTokens, ground: &'t str, air: f64) -> Self {
        Self {
            tokens,
            ground,
            air,
            marks: Vec::new(),
        }
    }

    fn text(&mut self, x: f64, y: f64, size: f64, weight: Weight, ink: Ink, value: &str) {
        self.text_at(x, y, size, weight, ink, Anchor::Start, value);
    }

    #[allow(clippy::too_many_arguments)] // One call per label; a struct would only rename these.
    fn text_at(
        &mut self,
        x: f64,
        y: f64,
        size: f64,
        weight: Weight,
        ink: Ink,
        anchor: Anchor,
        value: &str,
    ) {
        if value.is_empty() {
            return;
        }
        let palette = &self.tokens.palette;
        let fill = match ink {
            Ink::Main => &palette.ink,
            Ink::Muted => &palette.muted,
            Ink::Paper => &palette.surface,
        };
        self.marks.push(Mark::Text {
            x,
            y,
            size,
            weight,
            fill: fill.clone(),
            anchor,
            value: value.to_owned(),
        });
    }

    fn rect(&mut self, x: f64, y: f64, width: f64, height: f64, radius: f64, fill: &str) {
        self.shade(x, y, width, height, radius, fill, 1.0);
    }

    #[allow(clippy::too_many_arguments)] // As above.
    fn shade(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        radius: f64,
        fill: &str,
        opacity: f64,
    ) {
        self.marks.push(Mark::Rect {
            x,
            y,
            width,
            height,
            radius: radius.min(width / 2.0).min(height / 2.0),
            fill: fill.to_owned(),
            opacity,
        });
    }

    fn chart(&mut self, chart: &Chart, width: f64, y: f64) -> f64 {
        match chart {
            Chart::Split { parts } => self.split(parts, width, y),
            Chart::Stacks {
                rows,
                thickness,
                full,
                legend,
            } => self.stacks(rows, *thickness, *full, legend, width, y),
            Chart::Bars { rows } => self.bars(rows, width, y),
            Chart::Heat { columns, rows } => self.heat(columns, rows, width, y),
            Chart::Pairs {
                names,
                pairs,
                color,
            } => self.pairs(names, pairs, color, width, y),
            Chart::Ring {
                share,
                value,
                detail,
                color,
            } => self.ring(*share, value, detail, color, width, y),
            Chart::Spans {
                headings,
                rows,
                color,
                flag_color,
            } => self.spans(headings, rows, color, flag_color, width, y),
            Chart::Map { locations } => self.map(locations, width, y),
            Chart::Columns { columns, color } => self.columns(columns, color, width, y),
            Chart::List { items, large } => self.list(items, *large, width, y),
            Chart::Number { value, label } => self.number(value, label, width, y),
        }
    }

    /// Lengths of `parts` along `width`: a part too small to see still gets a
    /// sliver, taken from the longest.
    fn segments(parts: &[usize], total: usize, width: f64) -> Vec<f64> {
        const SLIVER: f64 = 3.0;
        let shown = parts.iter().filter(|n| **n > 0).count();
        if shown == 0 || total == 0 {
            return vec![0.0; parts.len()];
        }
        let room = (width - HAIR * (shown as f64 - 1.0)).max(1.0);
        let mut lengths: Vec<f64> = parts
            .iter()
            .map(|n| *n as f64 / total as f64 * room)
            .collect();
        let mut owed = 0.0;
        for (length, count) in lengths.iter_mut().zip(parts) {
            if *count > 0 && *length < SLIVER {
                owed += SLIVER - *length;
                *length = SLIVER;
            }
        }
        if let Some(longest) = lengths.iter_mut().max_by(|a, b| a.total_cmp(b)) {
            *longest = (*longest - owed).max(SLIVER);
        }
        lengths
    }

    fn split(&mut self, parts: &[Part], width: f64, y: f64) -> f64 {
        let height = 30.0 + self.air;
        let counts: Vec<usize> = parts.iter().map(|p| p.count).collect();
        let lengths = Self::segments(&counts, counts.iter().sum(), width);
        let mut x = 0.0;
        for (part, length) in parts.iter().zip(lengths) {
            if part.count == 0 {
                continue;
            }
            self.rect(x, y, length, height, 4.0, &part.color);
            let label = part.count.to_string();
            if text_width(&label, BODY, Weight::Bold) + 14.0 <= length {
                self.text(
                    x + 7.0,
                    y + height / 2.0 + BODY * 0.36,
                    BODY,
                    Weight::Bold,
                    Ink::Paper,
                    &label,
                );
            }
            x += length + HAIR;
        }
        let items: Vec<_> = parts
            .iter()
            .filter(|p| p.count > 0)
            .map(|p| (p.label.as_str(), p.color.as_str(), p.count.to_string()))
            .collect();
        height + 11.0 + self.legend(&items, width, y + height + 11.0)
    }

    /// Swatches with names, wrapped into as many lines as they need.
    fn legend(&mut self, items: &[(&str, &str, String)], width: f64, y: f64) -> f64 {
        const LINE: f64 = 18.0;
        let (mut x, mut line) = (0.0, 0.0);
        for (label, color, count) in items {
            let label_width = text_width(label, SMALL, Weight::Regular);
            let count_width = if count.is_empty() {
                0.0
            } else {
                4.0 + text_width(count, SMALL, Weight::Regular)
            };
            let needed = 15.0 + label_width + count_width;
            if x > 0.0 && x + needed > width {
                x = 0.0;
                line += 1.0;
            }
            let baseline = y + line * LINE + 9.0;
            self.rect(x, baseline - 8.5, 9.5, 9.5, 3.0, color);
            self.text(x + 15.0, baseline, SMALL, Weight::Regular, Ink::Main, label);
            self.text(
                x + 15.0 + label_width + 4.0,
                baseline,
                SMALL,
                Weight::Regular,
                Ink::Muted,
                count,
            );
            x += needed + 16.0;
        }
        (line + 1.0) * LINE - 6.0
    }

    fn stacks(
        &mut self,
        rows: &[Stack],
        thickness: f64,
        full: bool,
        legend: &[(String, String)],
        width: f64,
        y: f64,
    ) -> f64 {
        let largest = rows
            .iter()
            .map(|r| r.parts.iter().map(|(n, _)| n).sum::<usize>())
            .max()
            .unwrap_or(0);
        // Some of the room to spare thickens the bars; the rest parts them.
        let thicker = self.air.max(0.0) * 0.35;
        let thickness = thickness + thicker;
        let space = 11.0 + self.air - thicker;
        let mut top = y;
        for row in rows {
            let value_width = text_width(&row.value, BODY, Weight::SemiBold);
            let label = cut(
                &row.label,
                BODY,
                Weight::Regular,
                width - value_width - 10.0,
            );
            self.text(
                0.0,
                top + BODY * 0.8,
                BODY,
                Weight::Regular,
                Ink::Main,
                &label,
            );
            self.text_at(
                width,
                top + BODY * 0.8,
                BODY,
                Weight::SemiBold,
                Ink::Main,
                Anchor::End,
                &row.value,
            );
            top += BODY + 5.0;
            let counts: Vec<usize> = row.parts.iter().map(|(n, _)| *n).collect();
            let total: usize = counts.iter().sum();
            let room = if full || largest == 0 {
                width
            } else {
                width * total as f64 / largest as f64
            };
            let mut x = 0.0;
            for ((count, color), length) in
                row.parts.iter().zip(Self::segments(&counts, total, room))
            {
                if *count > 0 {
                    self.rect(x, top, length, thickness, 3.0, color);
                    x += length + HAIR;
                }
            }
            if total == 0 {
                let track = self.tokens.palette.bar_track.clone();
                self.rect(0.0, top, width, thickness, 3.0, &track);
            }
            top += thickness + space;
        }
        top -= if rows.is_empty() { 0.0 } else { space };
        if !legend.is_empty() {
            let items: Vec<_> = legend
                .iter()
                .map(|(label, color)| (label.as_str(), color.as_str(), String::new()))
                .collect();
            top += 12.0;
            top += self.legend(&items, width, top);
        }
        top - y
    }

    fn bars(&mut self, rows: &[Bar], width: f64, y: f64) -> f64 {
        const SPACE: f64 = 10.0;
        let thick = 9.5 + (self.air.max(0.0) * 0.25).min(7.0);
        let value_width = rows
            .iter()
            .map(|r| text_width(&r.value, BODY, Weight::SemiBold))
            .fold(24.0, f64::max);
        let room = width - value_width - 2.0 * SPACE;
        let widest = rows
            .iter()
            .map(|r| {
                text_width(&r.label, BODY, Weight::Regular).max(text_width(
                    &r.detail,
                    SMALL,
                    Weight::Regular,
                ))
            })
            .fold(0.0, f64::max);
        let label_width = (widest + 2.0).clamp(room * 0.42, room * 0.68);
        let bar_width = room - label_width;
        let longest = rows
            .iter()
            .map(|r| r.length + r.rest)
            .fold(f64::EPSILON, f64::max);
        let mut top = y;
        for row in rows {
            let lines = wrap(&row.label, BODY, Weight::Regular, label_width, 2);
            let detail = f64::from(u8::from(!row.detail.is_empty())) * (SMALL * 1.3);
            let height = lines.len() as f64 * BODY * 1.28 + detail;
            let mut baseline = top + BODY * 0.95;
            for line in &lines {
                self.text(0.0, baseline, BODY, Weight::Regular, Ink::Main, line);
                baseline += BODY * 1.28;
            }
            let detail = cut(&row.detail, SMALL, Weight::Regular, label_width);
            self.text(
                0.0,
                baseline - 1.0,
                SMALL,
                Weight::Regular,
                Ink::Muted,
                &detail,
            );
            let middle = top + height / 2.0;
            let x = label_width + SPACE;
            let scale = bar_width / longest;
            let length = if row.length > 0.0 {
                (row.length * scale).max(2.0)
            } else {
                0.0
            };
            self.bar(x, middle - thick / 2.0, length, thick, &row.color, 1.0);
            if row.rest > 0.0 {
                self.bar(
                    x + length,
                    middle - thick / 2.0,
                    (row.rest * scale).max(2.0),
                    thick,
                    &row.color,
                    0.22,
                );
            }
            self.text_at(
                width,
                middle + BODY * 0.36,
                BODY,
                Weight::SemiBold,
                Ink::Main,
                Anchor::End,
                &row.value,
            );
            top += height + 10.0 + self.air;
        }
        (top - y - 10.0 - self.air).max(0.0)
    }

    fn bar(&mut self, x: f64, y: f64, length: f64, thick: f64, color: &str, opacity: f64) {
        if length <= 0.0 {
            return;
        }
        self.marks.push(Mark::Bar {
            x,
            y,
            length,
            thick,
            radius: 4.0_f64.min(length).min(thick / 2.0),
            fill: color.to_owned(),
            opacity,
        });
    }

    fn heat(
        &mut self,
        columns: &[(String, String)],
        rows: &[(String, Vec<usize>)],
        width: f64,
        y: f64,
    ) -> f64 {
        const CELL: f64 = 44.0;
        let names = width - (CELL + HAIR) * columns.len() as f64;
        for (index, (label, _)) in columns.iter().enumerate() {
            self.text_at(
                names + (CELL + HAIR) * index as f64 + HAIR + CELL / 2.0,
                y + SMALL * 0.8,
                SMALL,
                Weight::SemiBold,
                Ink::Muted,
                Anchor::Middle,
                label,
            );
        }
        let most: Vec<usize> = (0..columns.len())
            .map(|c| {
                rows.iter()
                    .filter_map(|(_, n)| n.get(c))
                    .copied()
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let mut top = y + SMALL + 7.0;
        for (name, counts) in rows {
            let lines = wrap(name, SMALL, Weight::Regular, names - 6.0, 2);
            let height = if lines.len() > 1 { 34.0 } else { 26.0 } + self.air;
            let mut baseline =
                top + height / 2.0 + SMALL * 0.36 - (lines.len() as f64 - 1.0) * SMALL * 0.6;
            for line in &lines {
                self.text(0.0, baseline, SMALL, Weight::Regular, Ink::Main, line);
                baseline += SMALL * 1.2;
            }
            for (index, (count, (_, color))) in counts.iter().zip(columns).enumerate() {
                let x = names + (CELL + HAIR) * index as f64 + HAIR;
                // Square root, so one busy group does not wash out the rest.
                let strength = if *count == 0 || most[index] == 0 {
                    0.035
                } else {
                    0.14 + 0.44 * (*count as f64 / most[index] as f64).sqrt()
                };
                self.shade(x, top, CELL, height, 4.0, color, strength);
                if *count > 0 {
                    self.text_at(
                        x + CELL / 2.0,
                        top + height / 2.0 + SMALL * 0.36,
                        SMALL,
                        Weight::SemiBold,
                        Ink::Main,
                        Anchor::Middle,
                        &count.to_string(),
                    );
                }
            }
            top += height + HAIR;
        }
        top - HAIR - y
    }

    fn pairs(
        &mut self,
        names: &[String],
        pairs: &[(usize, usize)],
        color: &str,
        width: f64,
        y: f64,
    ) -> f64 {
        let count = names.len().max(1) as f64;
        let widest = names
            .iter()
            .map(|name| text_width(name, SMALL, Weight::Regular))
            .fold(0.0, f64::max);
        // The names come first, as long as the cells can still be told apart.
        let cell = ((width - widest - 26.0) / count - HAIR)
            .max(width * 0.4 / count - HAIR)
            .clamp(8.0, 24.0 + self.air);
        let label_width = width - (cell + HAIR) * names.len() as f64;
        let height = cell.max(20.0 + self.air);
        for index in 0..names.len() {
            self.text_at(
                label_width + (cell + HAIR) * index as f64 + cell / 2.0,
                y + SMALL * 0.8,
                SMALL,
                Weight::SemiBold,
                Ink::Muted,
                Anchor::Middle,
                &(index + 1).to_string(),
            );
        }
        let blank = self.tokens.palette.bar_track.clone();
        let mut top = y + SMALL + 7.0;
        for (row, name) in names.iter().enumerate() {
            let baseline = top + height / 2.0 + SMALL * 0.36;
            let number = (row + 1).to_string();
            self.text(0.0, baseline, SMALL, Weight::SemiBold, Ink::Main, &number);
            let name = cut(name, SMALL, Weight::Regular, label_width - 24.0);
            self.text(16.0, baseline, SMALL, Weight::Regular, Ink::Main, &name);
            for column in 0..names.len() {
                if row == column {
                    continue;
                }
                let hit = pairs.contains(&(row, column)) || pairs.contains(&(column, row));
                self.rect(
                    label_width + (cell + HAIR) * column as f64,
                    top,
                    cell,
                    height,
                    4.0,
                    if hit { color } else { &blank },
                );
            }
            top += height + HAIR;
        }
        top - HAIR - y
    }

    fn ring(
        &mut self,
        share: f64,
        value: &str,
        detail: &str,
        color: &str,
        width: f64,
        y: f64,
    ) -> f64 {
        const STROKE: f64 = 12.0;
        // Its own thickness counts too: the ring stays inside the panel.
        let radius = (54.0 + self.air).min(width / (2.0 + STROKE / 54.0));
        // The figure in the middle grows with the ring around it.
        let grown = radius / 54.0;
        let stroke = STROKE * grown;
        let (cx, cy) = (width / 2.0, y + radius + stroke / 2.0);
        self.marks.push(Mark::Ring {
            cx,
            cy,
            radius,
            stroke,
            share: share.clamp(0.0, 1.0),
            color: color.to_owned(),
        });
        self.text_at(
            cx,
            cy + 6.0 * grown,
            27.0 * grown,
            Weight::Bold,
            Ink::Main,
            Anchor::Middle,
            value,
        );
        self.text_at(
            cx,
            cy + 6.0 * grown + SMALL * 1.4,
            SMALL,
            Weight::Regular,
            Ink::Muted,
            Anchor::Middle,
            detail,
        );
        2.0 * radius + stroke
    }

    fn spans(
        &mut self,
        headings: &[String; 3],
        rows: &[Span],
        color: &str,
        flag_color: &str,
        width: f64,
        y: f64,
    ) -> f64 {
        const BAND: f64 = 17.0;
        let (value_x, flag_x) = (width - 76.0, width);
        let widest = rows
            .iter()
            .map(|row| text_width(&row.label, BODY, Weight::Regular))
            .fold(0.0, f64::max);
        let label_width = (widest + 2.0).clamp(width * 0.36, width * 0.5);
        let bar_x = label_width + 12.0;
        let bar_width = value_x - 44.0 - bar_x;
        for (x, anchor, heading) in [
            (0.0, Anchor::Start, &headings[0]),
            (value_x, Anchor::End, &headings[1]),
            (flag_x, Anchor::End, &headings[2]),
        ] {
            self.text_at(
                x,
                y + SMALL * 0.8,
                SMALL,
                Weight::Regular,
                Ink::Muted,
                anchor,
                heading,
            );
        }
        let rule = self.tokens.palette.rule.clone();
        let mut top = y + SMALL + 5.0;
        for row in rows {
            self.rect(0.0, top, width, 0.7, 0.0, &rule);
            let height = 39.0 + self.air;
            let label = cut(&row.label, BODY, Weight::Regular, label_width);
            self.text(
                0.0,
                top + 16.0 + self.air / 2.0,
                BODY,
                Weight::Regular,
                Ink::Main,
                &label,
            );
            let detail = cut(&row.detail, SMALL, Weight::Regular, label_width);
            self.text(
                0.0,
                top + 30.0 + self.air / 2.0,
                SMALL,
                Weight::Regular,
                Ink::Muted,
                &detail,
            );
            let bar_y = top + (height - BAND) / 2.0;
            self.shade(bar_x, bar_y, bar_width, BAND, 4.0, color, 0.13);
            for (start, length) in &row.pieces {
                let x = bar_x + start.clamp(0.0, 1.0) * bar_width;
                let end = bar_x + bar_width;
                let length = (length * bar_width - HAIR).max(2.0).min(end - x);
                if length > 0.0 {
                    self.rect(x, bar_y, length, BAND, 3.0, color);
                }
            }
            let baseline = top + height / 2.0 + BODY * 0.36;
            self.text_at(
                value_x,
                baseline,
                BODY,
                Weight::SemiBold,
                Ink::Main,
                Anchor::End,
                &row.value,
            );
            let (ink, weight) = if row.flagged {
                (Ink::Main, Weight::SemiBold)
            } else {
                (Ink::Muted, Weight::Regular)
            };
            self.text_at(flag_x, baseline, BODY, weight, ink, Anchor::End, &row.flag);
            if row.flagged {
                let x = flag_x - text_width(&row.flag, BODY, weight) - 14.0;
                self.rect(x, baseline - 8.5, 8.0, 8.0, 4.0, flag_color);
            }
            top += height;
        }
        top - y
    }

    fn map(&mut self, locations: &[crate::report::NameCount], width: f64, y: f64) -> f64 {
        let Some(map) = world_map::figure(locations, &self.tokens.palette, View::Print, width)
        else {
            return 0.0;
        };
        self.marks.push(Mark::Map {
            x: 0.0,
            y,
            width: map.width,
            height: map.height,
            svg: map.svg.clone(),
        });
        let words: Vec<(String, String)> = map
            .markers
            .iter()
            .map(|m| {
                let location = &locations[m.location];
                (location.display.clone(), location.count.to_string())
            })
            .collect();
        let callouts: Vec<Callout> = map
            .markers
            .iter()
            .zip(&words)
            .map(|(m, (name, count))| Callout {
                x: m.x,
                y: m.y,
                radius: m.radius,
                width: text_width(name, SMALL, Weight::Regular)
                    + 5.0
                    + text_width(count, SMALL, Weight::Bold),
                height: SMALL * 1.25,
            })
            .collect();
        let placed = callouts::place(&callouts, 4.0, (map.width, map.height));
        let leader = self.tokens.palette.map.leader.clone();
        for (callout, spot) in callouts.iter().zip(&placed) {
            if spot.leader {
                let r = spot.rect;
                self.marks.push(Mark::Line {
                    from: (callout.x, callout.y + y),
                    to: (
                        callout.x.clamp(r.x, r.x + r.width),
                        callout.y.clamp(r.y, r.y + r.height) + y,
                    ),
                    color: leader.clone(),
                });
            }
        }
        for (spot, (name, count)) in placed.iter().zip(&words) {
            let r = spot.rect;
            let baseline = r.y + y + r.height * 0.78;
            // The name lies over land, so it stands on a wash of the panel.
            let ground = self.ground;
            self.shade(
                r.x - 2.0,
                r.y + y,
                r.width + 4.0,
                r.height,
                3.0,
                ground,
                0.78,
            );
            self.text(r.x, baseline, SMALL, Weight::Regular, Ink::Main, name);
            let after = r.x + text_width(name, SMALL, Weight::Regular) + 5.0;
            self.text(after, baseline, SMALL, Weight::Bold, Ink::Main, count);
        }
        map.height
    }

    /// Rows of a name over a detail, led by an icon or a dot.
    fn list(&mut self, items: &[Item], large: bool, width: f64, y: f64) -> f64 {
        let (size, detail_size, icon, gap) = if large {
            (11.4 * PT, 9.4 * PT, 36.0, 15.0)
        } else {
            (BODY, SMALL, 24.0, 11.0)
        };
        let mut top = y;
        for item in items {
            let lead = if !item.icon.is_empty() {
                icon + gap
            } else if !item.color.is_empty() {
                18.0
            } else {
                0.0
            };
            let value_width = text_width(&item.value, BODY, Weight::SemiBold);
            let room = width - lead - value_width - if value_width > 0.0 { 12.0 } else { 0.0 };
            let weight = if large {
                Weight::Bold
            } else {
                Weight::SemiBold
            };
            // A title that stands alone can take the line below it too.
            let most = if item.detail.is_empty() { 3 } else { 2 };
            let title = wrap(&item.title, size, weight, room, most);
            let detail = if item.detail.is_empty() {
                Vec::new()
            } else {
                wrap(
                    &item.detail,
                    detail_size,
                    Weight::Regular,
                    room,
                    if large { 3 } else { 1 },
                )
            };
            let words = title.len() as f64 * size * 1.25 + detail.len() as f64 * detail_size * 1.35;
            let height = if item.icon.is_empty() {
                words
            } else {
                words.max(icon)
            };
            if !item.icon.is_empty() {
                self.marks.push(Mark::Icon {
                    x: 0.0,
                    y: top + (height - icon) / 2.0,
                    size: icon,
                    azure_type: item.icon.clone(),
                });
            } else if !item.color.is_empty() {
                self.rect(0.0, top + size * 0.28, 9.0, 9.0, 4.5, &item.color);
            }
            let mut baseline = top + (height - words) / 2.0 + size;
            for line in &title {
                self.text(lead, baseline, size, weight, Ink::Main, line);
                baseline += size * 1.25;
            }
            baseline += detail_size * 1.12 - size;
            for line in &detail {
                self.text(
                    lead,
                    baseline,
                    detail_size,
                    Weight::Regular,
                    Ink::Muted,
                    line,
                );
                baseline += detail_size * 1.35;
            }
            self.text_at(
                width,
                top + height / 2.0 + BODY * 0.36,
                BODY,
                Weight::SemiBold,
                Ink::Main,
                Anchor::End,
                &item.value,
            );
            top += height + gap + self.air;
        }
        (top - y - gap - self.air).max(0.0)
    }

    /// One figure that needs no chart, with what it counts beside it.
    fn number(&mut self, value: &str, label: &str, width: f64, y: f64) -> f64 {
        const LINE: f64 = BODY * 1.25;
        let size = 46.0 + self.air;
        let value = cut(value, size, Weight::Bold, width * 0.7);
        let height = size * 0.74;
        self.text(0.0, y + height, size, Weight::Bold, Ink::Main, &value);
        let left = text_width(&value, size, Weight::Bold) + 10.0;
        let lines = wrap(label, BODY, Weight::Regular, width - left, 2);
        let mut baseline = y + height / 2.0 + BODY * 0.36 - (lines.len() as f64 - 1.0) * LINE / 2.0;
        for line in &lines {
            self.text(left, baseline, BODY, Weight::Regular, Ink::Muted, line);
            baseline += LINE;
        }
        height
    }

    fn columns(&mut self, columns: &[(String, usize)], color: &str, width: f64, y: f64) -> f64 {
        let tall = 84.0 + self.air;
        let most = columns.iter().map(|(_, n)| *n).max().unwrap_or(0).max(1);
        let step = width / columns.len().max(1) as f64;
        let thick = (step * 0.56).min(34.0);
        let floor = y + SMALL + 6.0 + tall;
        // Close columns set their names a little smaller rather than cut them.
        let widest = columns
            .iter()
            .map(|(label, _)| text_width(label, SMALL, Weight::Regular))
            .fold(1.0, f64::max);
        let named = SMALL * ((step - 2.0) / widest).clamp(0.78, 1.0);
        let rule = self.tokens.palette.rule.clone();
        for (index, (label, count)) in columns.iter().enumerate() {
            let middle = step * (index as f64 + 0.5);
            if *count > 0 {
                let height = (*count as f64 / most as f64 * tall).max(3.0);
                self.rect(
                    middle - thick / 2.0,
                    floor - height,
                    thick,
                    height,
                    4.0,
                    color,
                );
                self.text_at(
                    middle,
                    floor - height - 5.0,
                    SMALL,
                    Weight::SemiBold,
                    Ink::Main,
                    Anchor::Middle,
                    &count.to_string(),
                );
            }
            let label = cut(label, named, Weight::Regular, step);
            self.text_at(
                middle,
                floor + SMALL * 1.35,
                named,
                Weight::Regular,
                Ink::Muted,
                Anchor::Middle,
                &label,
            );
        }
        self.rect(0.0, floor, width, 0.7, 0.0, &rule);
        floor + SMALL * 1.7 - y
    }
}

/// Two decimals at most, without trailing zeros: short, and the same on every
/// platform.
fn num(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
pub(super) fn segments_for_test(parts: &[usize], total: usize, width: f64) -> Vec<f64> {
    Pen::segments(parts, total, width)
}
