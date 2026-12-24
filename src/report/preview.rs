//! What each export looks like before it is written: the cover of a report, the
//! first slide of a deck and the first sheet of a workbook, as SVG.
//!
//! The words, artwork and figures are the ones the export itself uses. Only the
//! placing is repeated here, because Typst, Word and PowerPoint each do their own.

use std::fmt::Write as _;

use super::branding::BrandingContext;
use super::dashboard::{Amount, Dashboard, Form, Plot};
use super::document::CoverWords;
use super::figure::{self, Chart, Panel};
use super::fonts::{Weight, cut, text_width, wrap};
use super::theme::{CoverStyle, ThemeTokens, Tone, color::Rgb};
use super::{ReportContext, ReportDepth, ReportKind};
use crate::diagram::DiagramScope;
use crate::diagram::graph::EstateGraph;
use crate::diagram::page::DiagramDetail;
use crate::diagram::svg::{self, escape};
use crate::error::StoreError;
use crate::model::thousands;
use crate::store::Store;

/// Which program opens the file, because each sets the type in its own face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    Pdf,
    Word,
    PowerPoint,
}

/// What a cover says about the snapshot.
#[derive(Debug, Clone, Copy)]
pub struct Subject<'a> {
    pub created_at: &'a str,
    pub subscriptions: usize,
}

/// Width over height of an A4 page and of a slide.
pub const PAGE: f32 = 794.0 / 1123.0;
pub const SLIDE: f32 = 16.0 / 9.0;
/// Width over height of the first sheet of a workbook, as far as it is drawn.
pub const SHEET: f32 = (SHEET_WIDTH / SHEET_HEIGHT) as f32;

const SHEET_WIDTH: f64 = 1200.0;
const SHEET_HEIGHT: f64 = 720.0;

pub fn cover(
    branding: &BrandingContext,
    kind: ReportKind,
    depth: ReportDepth,
    paper: Paper,
    subject: Subject<'_>,
) -> String {
    let Subject {
        created_at,
        subscriptions,
    } = subject;
    if paper == Paper::PowerPoint {
        let words = CoverWords::of_deck(branding, kind, created_at, subscriptions);
        return slide(branding, &words);
    }
    let words = CoverWords::of_report(branding, kind, depth, created_at, subscriptions);
    page(branding, &words, paper)
}

/// Text in a picture. `weight` is the face, and widths are measured with it.
struct Pen<'a> {
    out: String,
    ink: &'a str,
}

impl Pen<'_> {
    fn text(&mut self, (x, y): (f64, f64), size: f64, weight: u16, tracking: f64, words: &str) {
        let _ = write!(
            self.out,
            r#"<text x="{x:.1}" y="{y:.1}" font-size="{size:.1}" font-weight="{weight}" letter-spacing="{:.2}" fill="{}">{}</text>"#,
            tracking * size,
            self.ink,
            escape(words)
        );
    }
}

/// An SVG placed inside another. `fit` is its `preserveAspectRatio`.
fn placed(svg: &str, (x, y, width, height): (f64, f64, f64, f64), fit: &str) -> Option<String> {
    let start = svg.find("<svg")?;
    let end = start + svg[start..].find('>')?;
    let tag = &svg[start..end];
    let attribute = |name: &str| {
        tag.split_once(&format!(" {name}=\""))
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(value, _)| value)
    };
    let units = attribute("viewBox")?;
    let family = attribute("font-family")
        .map(|family| format!(r#" font-family="{family}""#))
        .unwrap_or_default();
    Some(format!(
        r#"<svg x="{x:.1}" y="{y:.1}" width="{width:.1}" height="{height:.1}" viewBox="{units}" preserveAspectRatio="{fit}"{family}>{}"#,
        &svg[end + 1..]
    ))
}

fn rect((x, y, width, height): (f64, f64, f64, f64), fill: &str) -> String {
    format!(
        r#"<rect x="{x:.1}" y="{y:.1}" width="{width:.1}" height="{height:.1}" fill="{fill}"/>"#
    )
}

fn mark(on_dark: bool, x: f64, y: f64, size: f64) -> String {
    let bytes = if on_dark {
        crate::mark::on_dark_svg()
    } else {
        crate::mark::primary_svg()
    };
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|svg| placed(svg, (x, y, size, size), "xMidYMid meet"))
        .unwrap_or_default()
}

fn drawing((width, height): (f64, f64), family: &str, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {width} {height}" width="{width}" height="{height}" font-family="{}">{body}</svg>"#,
        escape(family)
    )
}

/// The largest size, `largest` at most, at which the title's longest word fits.
fn title_size(title: &str, largest: f64, width: f64, tracking: f64) -> f64 {
    let widest = title
        .split_whitespace()
        .map(|word| set_width(word, largest, tracking))
        .fold(0.0, f64::max);
    largest * (width / widest.max(1.0)).min(1.0)
}

fn set_width(text: &str, size: f64, tracking: f64) -> f64 {
    text_width(text, size, Weight::Bold) + tracking * size * text.chars().count() as f64
}

/// The title over as many lines as it takes at `size`.
fn title_lines(title: &str, size: f64, width: f64, tracking: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in title.split_whitespace() {
        match lines.last_mut() {
            Some(line) if set_width(&format!("{line} {word}"), size, tracking) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// The cover of a printed report, in the units of the artwork: 96 to the inch.
fn page(branding: &BrandingContext, words: &CoverWords<'_>, paper: Paper) -> String {
    const WIDTH: f64 = 794.0;
    const HEIGHT: f64 = 1123.0;
    const LEFT: f64 = 60.0;
    const INNER: f64 = WIDTH - 2.0 * LEFT;
    const PT: f64 = 96.0 / 72.0;
    let tokens = &branding.tokens;
    let (palette, layout, typography) = (&tokens.palette, &tokens.layout, &tokens.typography);
    let band = layout.cover == CoverStyle::Band;
    let filled = if band {
        f64::from(layout.cover_band_pt) * PT
    } else {
        HEIGHT
    };
    let mut body = rect((0.0, 0.0, WIDTH, HEIGHT), &palette.surface);
    body.push_str(&ground(
        tokens,
        tokens.art(words.tone),
        words.tone,
        (0.0, 0.0, WIDTH, filled),
    ));
    let top = if band { filled + 56.0 } else { 56.0 };
    body.push_str(&mark(!band, LEFT, top, 63.0));

    let mut pen = Pen {
        out: body,
        ink: if band { &palette.ink } else { &palette.on_band },
    };
    let tracking = f64::from(typography.title_tracking_em);
    let size = title_size(
        words.title,
        f64::from(typography.title_pt) * PT,
        INNER,
        tracking,
    );
    let small = f64::from(typography.subtitle_pt) * PT;
    let lead = if words.subtitle.is_empty() {
        Vec::new()
    } else {
        wrap(words.subtitle, small, Weight::Regular, INNER * 0.88, 4)
    };
    let first_lead = 957.0 - small * 1.15 * lead.len().saturating_sub(1) as f64;
    let title = title_lines(words.title, size, INNER, tracking);
    for (index, line) in title.iter().rev().enumerate() {
        let y = first_lead - 47.0 - size * index as f64;
        pen.text((LEFT, y), size, typography.title_weight, tracking, line);
    }
    for (index, line) in lead.iter().enumerate() {
        let y = first_lead + small * 1.15 * index as f64;
        pen.text((LEFT, y), small, 400, 0.0, line);
    }
    let _ = write!(
        pen.out,
        r#"<path d="M{LEFT} 1010H{:.1}" stroke="{}" stroke-opacity="0.38"/>"#,
        WIDTH - LEFT,
        pen.ink
    );
    let mut x = LEFT;
    for (label, value) in &words.facts {
        pen.text((x, 1045.0), 12.0, 400, 0.0, label);
        pen.text((x, 1062.0), 16.0, 600, 0.0, value);
        x +=
            text_width(label, 12.0, Weight::Regular).max(text_width(value, 16.0, Weight::SemiBold))
                + 45.0;
    }
    let family = match paper {
        Paper::Word | Paper::PowerPoint => {
            format!("{}, {}", typography.docx_serif, typography.serif)
        }
        Paper::Pdf => typography.serif.clone(),
    };
    drawing((WIDTH, HEIGHT), &family, &pen.out)
}

/// The first slide of a deck, in points.
fn slide(branding: &BrandingContext, words: &CoverWords<'_>) -> String {
    const WIDTH: f64 = 960.0;
    const HEIGHT: f64 = 540.0;
    const LEFT: f64 = 50.0;
    const TITLE: f64 = 500.0;
    let tokens = &branding.tokens;
    let (palette, typography) = (&tokens.palette, &tokens.typography);
    let mut body = ground(
        tokens,
        tokens.slide_art.get(&words.tone).map(String::as_str),
        words.tone,
        (0.0, 0.0, WIDTH, HEIGHT),
    );
    body.push_str(&mark(true, LEFT - 6.0, 40.0, 44.0));
    let mut pen = Pen {
        out: body,
        ink: &palette.on_band,
    };
    let tracking = f64::from(typography.title_tracking_em);
    let size = title_size(
        words.title,
        f64::from(typography.title_pt) * 1.1,
        TITLE,
        tracking,
    );
    let title = title_lines(words.title, size, TITLE, tracking);
    for (index, line) in title.iter().rev().enumerate() {
        let y = 346.0 - size * 1.05 * index as f64;
        pen.text((LEFT, y), size, typography.title_weight, tracking, line);
    }
    let lead = cut(words.subtitle, 18.0, Weight::Regular, WIDTH - 2.0 * LEFT);
    pen.text((LEFT, 390.0), 18.0, 400, 0.0, &lead);
    let _ = write!(
        pen.out,
        r#"<path d="M{LEFT} 442H{}" stroke="{}" stroke-opacity="0.8" stroke-width="0.75"/>"#,
        LEFT + 600.0,
        palette.covers.tone(words.tone).sheet_3
    );
    let step = 600.0 / words.facts.len().max(1) as f64;
    for (index, (label, value)) in words.facts.iter().enumerate() {
        let x = LEFT + step * index as f64;
        pen.text((x, 468.0), 11.0, 400, 0.0, label);
        pen.text((x, 487.0), 15.0, 700, 0.0, value);
    }
    let family = format!("{}, {}", typography.docx_serif, typography.serif);
    drawing((WIDTH, HEIGHT), &family, &pen.out)
}

/// The artwork over `area`, cropped to it, or the one colour a theme without
/// artwork has there.
fn ground(
    tokens: &ThemeTokens,
    art: Option<&str>,
    tone: Tone,
    area: (f64, f64, f64, f64),
) -> String {
    art.and_then(|art| placed(art, area, "xMidYMin slice"))
        .unwrap_or_else(|| {
            let palette = &tokens.palette;
            let color = if tokens.layout.cover == CoverStyle::Poster {
                &palette.covers.tone(tone).top
            } else {
                &palette.band
            };
            rect(area, color)
        })
}

/// The top of the Excel workbook's first sheet, with this estate's figures.
pub fn workbook(report: &ReportContext, branding: &BrandingContext) -> String {
    const SIDE: f64 = 36.0;
    const INNER: f64 = SHEET_WIDTH - 2.0 * SIDE;
    const HERO: f64 = 206.0;
    const GAP: f64 = 16.0;
    let tokens = &branding.tokens;
    let palette = &tokens.palette;
    let dashboard = Dashboard::compose(report, branding);
    let mut body = rect((0.0, 0.0, SHEET_WIDTH, SHEET_HEIGHT), &palette.surface);
    body.push_str(&ground(
        tokens,
        tokens.slide_art.get(&Tone::Full).map(String::as_str),
        Tone::Full,
        (0.0, 0.0, SHEET_WIDTH, HERO),
    ));
    let top = &palette.covers.tone(Tone::Full).top;
    let on_hero = Rgb::parse(top).map_or_else(
        || palette.on_band.clone(),
        |color| color.readable_on().to_hex(),
    );
    let mut pen = Pen {
        out: body,
        ink: &on_hero,
    };
    let tracking = f64::from(tokens.typography.title_tracking_em) * 0.6;
    pen.text((SIDE, 66.0), 17.0, 600, 0.0, &dashboard.dated);
    pen.text((SIDE, 122.0), 48.0, 800, tracking, &branding.title);
    pen.text((SIDE, 158.0), 19.0, 400, 0.0, &dashboard.subtitle);

    let count = dashboard.measures.len().max(1) as f64;
    let step = (INNER + GAP) / count;
    for (index, measure) in dashboard.measures.iter().enumerate() {
        let x = SIDE + step * index as f64;
        let value = match measure.value {
            Amount::Count(count) => thousands(count),
            Amount::Share(share) => format!("{:.0}%", share * 100.0),
        };
        let _ = write!(
            pen.out,
            r#"<rect x="{x:.1}" y="230" width="{:.1}" height="108" rx="12" fill="{}"/>"#,
            step - GAP,
            palette.card
        );
        pen.ink = if measure.alarming {
            &palette.severity.high.text
        } else {
            &palette.ink
        };
        pen.text((x + 18.0, 286.0), 42.0, 700, -0.02, &value);
        pen.ink = &palette.muted;
        let room = step - GAP - 32.0;
        let needed = text_width(&measure.label, 16.0, Weight::Regular);
        let size = 16.0 * (room / needed.max(1.0)).clamp(0.75, 1.0);
        let label = cut(&measure.label, size, Weight::Regular, room);
        pen.text((x + 18.0, 316.0), size, 400, 0.0, &label);
    }

    let panels: Vec<Panel> = dashboard
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .flatten()
        .filter_map(|(_, plot)| panel(plot))
        .take(2)
        .collect();
    if !panels.is_empty() {
        let charts = figure::row(tokens, &panels);
        let height = charts.height * INNER / figure::WIDTH;
        if let Some(charts) = placed(&charts.svg, (SIDE, 356.0, INNER, height), "xMidYMin meet") {
            pen.out.push_str(&charts);
        }
    }
    tabs(&mut pen, branding);
    drawing(
        (SHEET_WIDTH, SHEET_HEIGHT),
        &tokens.typography.sans,
        &pen.out,
    )
}

/// The names along the foot of the window, the first one open.
fn tabs<'a>(pen: &mut Pen<'a>, branding: &'a BrandingContext) {
    const TOP: f64 = SHEET_HEIGHT - 46.0;
    let palette = &branding.tokens.palette;
    let words = &branding.labels.report.xlsx;
    pen.out
        .push_str(&rect((0.0, TOP, SHEET_WIDTH, 46.0), &palette.card));
    let mut x = 24.0;
    for (index, name) in [
        &words.sheet_summary,
        &words.sheet_inventory,
        &branding.labels.common.columns.resource_groups,
        &words.sheet_checks,
        &words.sheet_findings,
        &words.sheet_governance,
        &words.sheet_services,
        &words.sheet_locations,
    ]
    .into_iter()
    .enumerate()
    {
        let open = index == 0;
        let weight = if open {
            Weight::SemiBold
        } else {
            Weight::Regular
        };
        let width = text_width(name, 16.0, weight) + 32.0;
        if x + width > SHEET_WIDTH {
            break;
        }
        if open {
            let _ = write!(
                pen.out,
                r#"<rect x="{x:.1}" y="{:.1}" width="{width:.1}" height="30" rx="8" fill="{}"/>"#,
                TOP + 8.0,
                palette.surface
            );
        }
        pen.ink = if open { &palette.ink } else { &palette.muted };
        pen.text((x + 16.0, TOP + 29.0), 16.0, weight.css(), 0.0, name);
        x += width + 6.0;
    }
}

/// A plot of the first sheet as a chart of the reports. A gauge needs a panel
/// of its own shape, so it is left to the sheet.
fn panel(plot: &Plot) -> Option<Panel> {
    let chart = match &plot.form {
        Form::Parts(parts) => Chart::Split {
            parts: parts
                .iter()
                .map(|part| figure::Part {
                    label: part.name.clone(),
                    count: part.count,
                    color: part.color.clone(),
                })
                .collect(),
        },
        Form::Bars(parts) => {
            let most = parts.iter().map(|part| part.count).max()?.max(1) as f64;
            Chart::Bars {
                rows: parts
                    .iter()
                    .take(6)
                    .map(|part| figure::Bar {
                        label: part.name.clone(),
                        detail: String::new(),
                        value: thousands(part.count),
                        length: part.count as f64 / most,
                        rest: 0.0,
                        color: part.color.clone(),
                    })
                    .collect(),
            }
        }
        Form::Stacks { names, series } => Chart::Stacks {
            rows: names
                .iter()
                .enumerate()
                .take(6)
                .map(|(row, name)| {
                    let parts: Vec<_> = series
                        .iter()
                        .map(|series| (series.counts[row], series.color.clone()))
                        .collect();
                    figure::Stack {
                        label: name.clone(),
                        value: thousands(parts.iter().map(|(count, _)| count).sum()),
                        parts,
                    }
                })
                .collect(),
            thickness: 11.0,
            full: false,
            legend: Vec::new(),
        },
        Form::Gauge { .. } => return None,
    };
    Some(Panel::new(plot.title.clone(), chart))
}

/// The top of the draw.io workbook's network sheet, or of the estate where
/// there is no network to draw.
pub fn diagrams(
    store: &Store,
    snapshot_id: &str,
    scope: &DiagramScope,
    branding: &BrandingContext,
) -> Result<String, StoreError> {
    const SIDE: f64 = 36.0;
    let labels = &branding.labels.diagram;
    let palette = &branding.tokens.palette;
    let mut graph = EstateGraph::networks(store, snapshot_id, scope, labels)?;
    let words = &labels.workbook;
    let detail = if graph.nodes.is_empty() {
        graph = EstateGraph::hierarchy(store, snapshot_id, scope, labels)?;
        ""
    } else {
        words.network_detail.as_str()
    };
    let title = std::mem::take(&mut graph.title);
    let picture = svg::render_for(&graph, DiagramDetail::Full, labels);
    let mut pen = Pen {
        out: rect((0.0, 0.0, SHEET_WIDTH, SHEET_HEIGHT), &palette.surface),
        ink: &palette.accent,
    };
    // The picture goes under the title, so its own room for one is covered.
    if let Some(picture) = placed(
        &picture,
        (SIDE / 2.0, 92.0, SHEET_WIDTH - SIDE, SHEET_HEIGHT * 4.0),
        "xMidYMin meet",
    ) {
        pen.out.push_str(&picture);
    }
    pen.out
        .push_str(&rect((0.0, 0.0, SHEET_WIDTH, 124.0), &palette.surface));
    pen.text((SIDE, 44.0), 17.0, 600, 0.0, &words.estate);
    pen.ink = &palette.ink;
    pen.text((SIDE, 82.0), 34.0, 700, -0.02, &title);
    pen.ink = &palette.muted;
    let detail = cut(detail, 16.0, Weight::Regular, SHEET_WIDTH - 2.0 * SIDE);
    pen.text((SIDE, 110.0), 16.0, 400, 0.0, &detail);
    Ok(drawing(
        (SHEET_WIDTH, SHEET_HEIGHT),
        &branding.tokens.typography.sans,
        &pen.out,
    ))
}
