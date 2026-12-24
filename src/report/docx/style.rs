//! Document setup and the themed building blocks the DOCX sections assemble.
//!
//! Everything visual comes from [`ThemeTokens`]; this module only implements
//! the closed set of layout strategies, exactly like `templates/typst/theme.typ`
//! does for the PDF.

use std::borrow::Cow;

use docx_rs::{
    AbstractNumbering, AlignmentType, BorderType, BreakType, Docx, IndentLevel, Level, LevelJc,
    LevelText, LineSpacing, NumberFormat, Numbering, NumberingId, PageMargin, Paragraph, Run,
    RunFonts, Shading, ShdType, SpecialIndentType, Start, Style, StyleType, Table, TableBorder,
    TableBorderPosition, TableBorders, TableCell, TableCellBorder, TableCellBorderPosition,
    TableCellMargins, TableLayoutType, TableRow, VAlignType, WidthType,
};

use crate::report::branding::BrandingContext;
use crate::report::document::{
    ActionItem, CellDetail, CellMark, ContentsPart, Mark, RecordText, RecordValue, SourceLink,
    TableColumn, TableLink,
};
use crate::report::theme::{TableStyle, ThemeTokens};

/// Twips (twentieths of a point) per inch — the unit Word measures pages in.
const TWIPS_PER_INCH: f32 = 1440.0;
/// EMU per twip, for image sizing.
pub const EMU_PER_TWIP: u32 = 635;

/// Space reserved below a page-filling table for Word's mandatory trailing
/// paragraph. The paragraph itself is collapsed by `sections::page_break`.
pub const TABLE_TRAILING_PARAGRAPH_TWIPS: u32 = 120;

/// Twips per point, the other half of the twip → EMU conversion. Dropping this
/// factor renders images at 1/20th of their intended size.
const TWIPS_PER_POINT: f32 = 20.0;

/// Word sizes runs in half-points.
pub fn half_points(pt: f32) -> usize {
    (pt * 2.0).round().max(1.0) as usize
}

/// Points to EMU, for sizing an inline image against the type scale.
pub fn pt_to_emu(pt: f32) -> u32 {
    (pt * TWIPS_PER_POINT * EMU_PER_TWIP as f32)
        .round()
        .max(1.0) as u32
}

/// Twips to EMU, for sizing an image against the page.
pub fn twips_to_emu(twips: u32) -> u32 {
    twips.saturating_mul(EMU_PER_TWIP)
}

/// Word measures borders in eighths of a point.
fn eighths(pt: f32) -> usize {
    (pt * 8.0).round().max(1.0) as usize
}

/// OOXML colour attributes are bare hex, with no leading `#`.
pub fn hex(color: &str) -> String {
    color.trim_start_matches('#').to_owned()
}

/// Page dimensions in twips for the paper names the PDF also accepts. Word
/// needs explicit numbers, so only the common sizes are mapped; anything else
/// falls back to A4 (see [`page_size`]).
fn paper_twips(name: &str) -> Option<(u32, u32)> {
    match name.trim().to_ascii_lowercase().as_str() {
        "a3" => Some((16838, 23811)),
        "a4" => Some((11906, 16838)),
        "a5" => Some((8391, 11906)),
        "us-letter" | "letter" => Some((12240, 15840)),
        "us-legal" | "legal" => Some((12240, 20160)),
        "us-tabloid" | "tabloid" => Some((15840, 24480)),
        _ => None,
    }
}

/// Parse a Typst-style length (`2cm`, `1in`, `18mm`, `36pt`) into twips.
fn length_twips(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    let split = trimmed.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = trimmed.split_at(split);
    let number: f32 = number.trim().parse().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let per_unit = match unit.trim().to_ascii_lowercase().as_str() {
        "in" => TWIPS_PER_INCH,
        "cm" => TWIPS_PER_INCH / 2.54,
        "mm" => TWIPS_PER_INCH / 25.4,
        "pt" => 20.0,
        _ => return None,
    };
    Some((number * per_unit).round() as u32)
}

/// Everything a section needs to render itself: the palette and type scale,
/// plus the text width tables and images must fit inside.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    /// Which of the theme's covers is being drawn.
    pub tone: crate::report::theme::Tone,
    pub tokens: &'a ThemeTokens,
    /// The resolved wording, so cover metadata and every other word the
    /// renderer writes itself comes from the same file as the document body.
    pub labels: &'a crate::labels::Labels,
    pub usable_twips: u32,
    pub usable_height_twips: u32,
    /// The physical sheet, for artwork anchored to the page rather than the
    /// text column.
    pub page_twips: (u32, u32),
}

/// Sheet and text-column sizes from [`document`], in twips.
pub struct Geometry {
    pub usable: u32,
    pub usable_height: u32,
    pub page: (u32, u32),
}

impl<'a> Ctx<'a> {
    /// The cover artwork, when the theme has any.
    pub fn art(&self) -> Option<&str> {
        self.tokens.art(self.tone)
    }

    pub fn serif(&self) -> RunFonts {
        let family = &self.tokens.typography.docx_serif;
        RunFonts::new().ascii(family).hi_ansi(family).cs(family)
    }

    pub fn sans(&self) -> RunFonts {
        let family = &self.tokens.typography.docx_sans;
        RunFonts::new().ascii(family).hi_ansi(family).cs(family)
    }

    pub fn mono(&self) -> RunFonts {
        let family = &self.tokens.typography.docx_mono;
        RunFonts::new().ascii(family).hi_ansi(family).cs(family)
    }
}

/// Apply page geometry, default fonts and paragraph styles. Returns the
/// document plus its geometry, which the caller threads into [`Ctx`].
pub fn document(branding: &BrandingContext) -> (Docx, Geometry) {
    let tokens = &branding.tokens;
    let typography = &tokens.typography;

    let (width, height) = match paper_twips(&branding.page_size) {
        Some(size) => size,
        None => {
            // Not fatal: Typst accepts far more paper names than Word does, so
            // the PDF still honours the configured size.
            tracing::warn!(
                paper = %branding.page_size,
                "DOCX does not know this paper size; falling back to A4"
            );
            paper_twips("a4").unwrap_or((11906, 16838))
        }
    };
    let margin = length_twips(&branding.margin).unwrap_or_else(|| {
        tracing::warn!(
            margin = %branding.margin,
            "DOCX cannot parse this margin; falling back to 2cm"
        );
        1134
    });
    // Keep at least a token text column even if someone configures absurd
    // margins, so the table grid never goes negative.
    let usable = width.saturating_sub(margin * 2).max(1440);
    let usable_height = height.saturating_sub(margin * 2).max(1440);

    let family = &typography.docx_sans;
    let docx = Docx::new()
        .default_fonts(RunFonts::new().ascii(family).hi_ansi(family).cs(family))
        .default_size(half_points(typography.base_pt))
        .default_line_spacing(
            LineSpacing::new().line((typography.line_height * 240.0).round() as i32),
        )
        .page_size(width, height)
        .page_margin(
            PageMargin::new()
                .top(margin as i32)
                .bottom(margin as i32)
                .left(margin as i32)
                .right(margin as i32),
        )
        // The cover gets no header or footer of its own.
        .title_pg();

    let docx = heading_styles(docx, tokens).add_style(
        Style::new("AzdocsTableHeader", StyleType::Paragraph)
            .name("Table header")
            .based_on("Normal"),
    );
    let docx = if tokens.layout.heading_numbering {
        heading_numbering(docx)
    } else {
        docx
    };
    (
        docx,
        Geometry {
            usable,
            usable_height,
            page: (width, height),
        },
    )
}

const HEADING_NUMBERING_ID: usize = 42;

fn heading_numbering(docx: Docx) -> Docx {
    let numbering = AbstractNumbering::new(HEADING_NUMBERING_ID)
        .add_level(
            Level::new(
                0,
                Start::new(1),
                NumberFormat::new("decimal"),
                LevelText::new("%1"),
                LevelJc::new("left"),
            )
            .paragraph_style("Heading1"),
        )
        .add_level(
            Level::new(
                1,
                Start::new(1),
                NumberFormat::new("decimal"),
                LevelText::new("%1.%2"),
                LevelJc::new("left"),
            )
            .paragraph_style("Heading2"),
        )
        .add_level(
            Level::new(
                2,
                Start::new(1),
                NumberFormat::new("decimal"),
                LevelText::new("%1.%2.%3"),
                LevelJc::new("left"),
            )
            .paragraph_style("Heading3"),
        );
    docx.add_abstract_numbering(numbering)
        .add_numbering(Numbering::new(HEADING_NUMBERING_ID, HEADING_NUMBERING_ID))
}

fn heading_styles(docx: Docx, tokens: &ThemeTokens) -> Docx {
    let typography = &tokens.typography;
    let sizes = [typography.h1_pt, typography.h2_pt, typography.h3_pt];
    let colors = [
        &tokens.palette.primary,
        &tokens.palette.primary_dark,
        &tokens.palette.ink,
    ];
    let mut docx = docx;
    for (index, (size, color)) in sizes.iter().zip(colors).enumerate() {
        let level = index + 1;
        let family = &typography.docx_serif;
        let heading = Style::new(format!("Heading{level}"), StyleType::Paragraph);
        // Word has regular and bold and nothing between.
        let heading = if typography.heading_weight > 500 {
            heading.bold()
        } else {
            heading
        };
        docx = docx.add_style(
            heading
                .name(format!("Heading {level}"))
                .based_on("Normal")
                .next("Normal")
                // The outline level is what populates Word's navigation pane
                // and lets the TOC field find these headings.
                .outline_lvl(index)
                .q_format(true)
                .size(half_points(*size))
                .color(hex(color))
                .fonts(RunFonts::new().ascii(family).hi_ansi(family).cs(family))
                .line_spacing(
                    LineSpacing::new()
                        .before([380, 280, 220][index])
                        .after([200, 150, 110][index]),
                ),
        );
    }
    for level in 1..=2 {
        docx = docx.add_style(
            Style::new(format!("ToC{level}"), StyleType::Paragraph)
                .name(format!("toc {level}"))
                .based_on("Normal")
                .next("Normal")
                .size(half_points(typography.table_pt))
                .fonts(
                    RunFonts::new()
                        .ascii(&typography.docx_sans)
                        .hi_ansi(&typography.docx_sans),
                )
                .line_spacing(LineSpacing::new().line(252).before(0).after(40)),
        );
    }
    docx.add_style(
        Style::new("Caption", StyleType::Paragraph)
            .name("Caption")
            .based_on("Normal")
            .next("Normal")
            .size(half_points(typography.small_pt))
            .italic()
            .color(hex(&tokens.palette.muted))
            .fonts(
                RunFonts::new()
                    .ascii(&typography.docx_sans)
                    .hi_ansi(&typography.docx_sans)
                    .cs(&typography.docx_sans),
            ),
    )
}

// ------------------------------------------------------------ paragraphs ----

pub fn heading(ctx: &Ctx, level: usize, text: &str) -> Paragraph {
    let paragraph = Paragraph::new()
        .style(&format!("Heading{level}"))
        .keep_next(true)
        .keep_lines(true)
        .add_run(Run::new().add_text(text));
    if ctx.tokens.layout.heading_numbering {
        paragraph.numbering(
            NumberingId::new(HEADING_NUMBERING_ID),
            IndentLevel::new(level.saturating_sub(1)),
        )
    } else {
        paragraph
    }
}

/// The title of a page or a picture. Set solid: the body's line height would
/// open a gap under it that grows with the type.
pub fn title(ctx: &Ctx, level: usize, text: &str) -> Paragraph {
    heading(ctx, level, text).line_spacing(LineSpacing::new().before(0).after(80).line(240))
}

/// Air between two tables, as thin as Word allows.
pub fn gap() -> Paragraph {
    Paragraph::new().line_spacing(
        LineSpacing::new()
            .before(0)
            .after(140)
            .line_rule(docx_rs::LineSpacingType::Exact)
            .line(1),
    )
}

/// The part of the report a page belongs to, above its title.
pub fn eyebrow(ctx: &Ctx, text: &str) -> Paragraph {
    Paragraph::new()
        .page_break_before(true)
        .keep_next(true)
        .line_spacing(LineSpacing::new().before(0).after(40))
        .add_run(
            Run::new()
                .add_text(text)
                .size(half_points(ctx.tokens.typography.stat_label_pt))
                .bold()
                .color(hex(&ctx.tokens.palette.accent))
                .fonts(ctx.sans()),
        )
}

pub fn empty_state(ctx: &Ctx, text: &str) -> Paragraph {
    Paragraph::new()
        .line_spacing(LineSpacing::new().after(140))
        .add_run(
            Run::new()
                .add_text(text)
                .size(half_points(ctx.tokens.typography.small_pt))
                .italic()
                .color(hex(&ctx.tokens.palette.muted))
                .fonts(ctx.sans()),
        )
}

/// Word breaks lines at spaces and hyphens but not at `/`, so an ARM id would
/// otherwise widen its column until the table runs off the page. Zero-width
/// spaces give it somewhere to break.
pub fn wrappable(value: &str) -> String {
    // Prose keeps its words whole; only a name this long needs the help.
    let joined = value.split(' ').any(|word| word.chars().count() > 16);
    let mut out = String::with_capacity(value.len());
    let mut span = 0;
    let mut before = ' ';
    for ch in value.chars() {
        // Where a joined-up name starts its next word.
        if joined && span > 2 && ch.is_ascii_uppercase() && before.is_ascii_lowercase() {
            out.push('\u{200B}');
            span = 0;
        }
        before = ch;
        out.push(ch);
        span += 1;
        if ch.is_whitespace() {
            span = 0;
        }
        if matches!(ch, '/' | '-' | '.' | '_') || span >= 12 {
            out.push('\u{200B}');
            span = 0;
        }
    }
    out
}

// ---------------------------------------------------------------- tables ----

fn borders(ctx: &Ctx) -> TableBorders {
    let color = hex(&ctx.tokens.palette.rule);
    let size = eighths(ctx.tokens.layout.rule_pt);
    let edge = |position| {
        TableBorder::new(position)
            .border_type(BorderType::Single)
            .size(size)
            .color(color.clone())
    };
    match ctx.tokens.layout.table {
        TableStyle::SolidHeader => TableBorders::with_empty()
            .set(edge(TableBorderPosition::Top))
            .set(edge(TableBorderPosition::Bottom))
            .set(edge(TableBorderPosition::Left))
            .set(edge(TableBorderPosition::Right))
            .set(edge(TableBorderPosition::InsideH))
            .set(edge(TableBorderPosition::InsideV)),
        // These two rule horizontally only; vertical rules add noise to dense
        // inventory tables without helping the reader.
        TableStyle::Card => TableBorders::with_empty().set(edge(TableBorderPosition::InsideH)),
        TableStyle::Banded => TableBorders::with_empty()
            .set(edge(TableBorderPosition::Top))
            .set(edge(TableBorderPosition::Bottom))
            .set(edge(TableBorderPosition::InsideH)),
    }
}

/// Distribute the text width across columns by how much content each holds.
/// Equal shares would starve a `name` column next to a one-word `location`.
fn column_widths(weights: &[u32], usable: u32) -> Vec<u32> {
    let total = weights.iter().sum::<u32>().max(1) as f32;
    let mut widths: Vec<u32> = weights
        .iter()
        .map(|w| ((*w as f32 / total) * usable as f32).round() as u32)
        .collect();
    // The grid must sum to exactly the text width or Word re-derives it, so
    // the last column absorbs the rounding remainder.
    let sum: u32 = widths.iter().sum();
    if let Some(last) = widths.last_mut() {
        *last = last.saturating_add(usable).saturating_sub(sum).max(1);
    }
    widths
}

fn header_cell(ctx: &Ctx, label: &str, width: u32, end: bool) -> TableCell {
    let tokens = ctx.tokens;
    let (fill, color) = match tokens.layout.table {
        TableStyle::SolidHeader => (
            Some(hex(&tokens.palette.primary)),
            hex(&tokens.palette.on_primary),
        ),
        TableStyle::Banded => (
            Some(hex(&tokens.palette.primary_tint)),
            hex(&tokens.palette.ink),
        ),
        TableStyle::Card => (Some(hex(&tokens.palette.card)), hex(&tokens.palette.muted)),
    };
    let mut cell = TableCell::new()
        .width(width as usize, WidthType::Dxa)
        .vertical_align(VAlignType::Center)
        .add_paragraph(
            Paragraph::new()
                .style("AzdocsTableHeader")
                .align(if end {
                    AlignmentType::Right
                } else {
                    AlignmentType::Left
                })
                .keep_next(true)
                .line_spacing(LineSpacing::new().line(252).before(0).after(0))
                .add_run(
                    Run::new()
                        .add_text(label)
                        .size(half_points(tokens.typography.table_header_pt))
                        .bold()
                        .color(color)
                        .fonts(ctx.sans()),
                ),
        );
    if let Some(fill) = fill {
        cell = cell.shading(Shading::new().shd_type(ShdType::Clear).fill(fill));
    }
    cell
}

/// One proportional, icon-marked link treatment for tables and source notes.
pub fn external_link(ctx: &Ctx, url: &str, display: &str, size: f32) -> docx_rs::Hyperlink {
    let mut link = docx_rs::Hyperlink::new(url, docx_rs::HyperlinkType::External);
    if let Ok(png) = crate::diagram::png::from_svg_transparent(
        &crate::report::document::external_link_svg(&ctx.tokens.palette.accent),
        2.0,
    ) {
        link = link.add_run(
            Run::new().add_image(docx_rs::Pic::new(&png).size(pt_to_emu(size), pt_to_emu(size))),
        );
    }
    link.add_run(
        Run::new()
            .add_text(format!("  {}", wrappable(display)))
            .fonts(ctx.sans())
            .size(half_points(size))
            .color(hex(&ctx.tokens.palette.accent)),
    )
}

/// How one cell of a data table is set.
#[derive(Default)]
struct Cell<'a> {
    width: u32,
    fill: Option<&'a str>,
    mono: bool,
    end: bool,
    target: Option<&'a TableLink>,
    /// Drawn before the words.
    mark: Option<Run>,
    /// A quieter line under them.
    detail: Option<&'a str>,
    keep_next: bool,
}

fn body_cell(ctx: &Ctx, value: &str, cell: Cell<'_>) -> TableCell {
    let tokens = ctx.tokens;
    let mut run = Run::new()
        .add_text(wrappable(value))
        .size(half_points(tokens.typography.table_pt));
    run = if cell.mono {
        run.fonts(ctx.mono())
    } else {
        run.fonts(ctx.sans())
    };
    let mut paragraph = Paragraph::new()
        .keep_next(cell.keep_next)
        .align(if cell.end {
            AlignmentType::Right
        } else {
            AlignmentType::Left
        })
        .line_spacing(LineSpacing::new().line(252).before(0).after(0));
    if let Some(mark) = cell.mark {
        // A hanging indent, so a wrapped name and the line under it start
        // where the name does.
        let inset = ((tokens.typography.table_pt + 6.0) * TWIPS_PER_POINT).round() as i32;
        paragraph = paragraph
            .indent(
                Some(inset),
                Some(SpecialIndentType::Hanging(inset)),
                None,
                None,
            )
            .add_run(mark)
            .add_run(Run::new().add_tab());
    }
    let paragraph = if let Some(target) = cell.target {
        let paragraph = if target.external {
            let inset = ((tokens.typography.table_pt + 5.0) * TWIPS_PER_POINT).round() as i32;
            paragraph.indent(
                Some(inset),
                Some(SpecialIndentType::Hanging(inset)),
                None,
                None,
            )
        } else {
            paragraph
        };
        paragraph.add_hyperlink(if target.external {
            external_link(ctx, &target.target, value, tokens.typography.table_pt)
        } else {
            docx_rs::Hyperlink::new(&target.target, docx_rs::HyperlinkType::Anchor)
                .add_run(run.color(hex(&tokens.palette.accent)))
        })
    } else {
        paragraph.add_run(run)
    };
    let paragraph = match cell.detail {
        Some(detail) => paragraph.add_run(
            Run::new()
                .add_break(BreakType::TextWrapping)
                .add_text(wrappable(detail))
                .size(half_points(8.0))
                .color(hex(&tokens.palette.muted))
                .fonts(ctx.sans()),
        ),
        None => paragraph,
    };
    let table_cell = TableCell::new()
        .width(cell.width as usize, WidthType::Dxa)
        .add_paragraph(paragraph);
    match cell.fill {
        Some(fill) => table_cell.shading(Shading::new().shd_type(ShdType::Clear).fill(hex(fill))),
        None => table_cell,
    }
}

/// Shared table shell: fixed layout, an explicit grid summing to the text
/// width, and optional zebra striping.
///
/// Header repetition is injected as OOXML after docx-rs serialises the table.
fn shell(ctx: &Ctx, widths: &[u32], rows: Vec<TableRow>) -> Table {
    let inset = (ctx.tokens.layout.table_inset_pt * TWIPS_PER_POINT).round() as usize;
    Table::new(rows)
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(widths.iter().map(|w| *w as usize).collect())
        .set_borders(borders(ctx))
        .margins(TableCellMargins::new().margin(inset / 2, inset, inset / 2, inset))
}

/// A data table as the print document describes it.
pub struct TableContent<'a> {
    /// Inside the panel, above the column names; empty for none.
    pub title: &'a str,
    pub note: &'a str,
    pub columns: &'a [TableColumn<'a>],
    pub rows: &'a [Vec<Cow<'a, str>>],
    pub links: &'a [TableLink],
    pub marks: &'a [CellMark],
    pub details: &'a [CellDetail],
    pub keep_together: bool,
}

/// Rows of data. On a card theme the whole table stands on one panel, with
/// its title and note inside it.
pub fn data_table(
    ctx: &Ctx,
    table: &TableContent<'_>,
    icon: impl Fn(&str) -> Option<Run>,
) -> Table {
    let weights: Vec<u32> = table.columns.iter().map(|c| c.weight).collect();
    /// Rows that stay with the note under them.
    const NOTE_COMPANY: usize = 2;
    let widths = column_widths(&weights, ctx.usable_twips);
    let tokens = ctx.tokens;
    let carded = tokens.layout.table == TableStyle::Card;
    let fill = |index: usize| {
        if carded {
            Some(tokens.palette.card.as_str())
        } else {
            (tokens.layout.zebra_rows && index % 2 == 1).then_some(tokens.palette.zebra.as_str())
        }
    };
    let across = |paragraph: Paragraph| {
        TableRow::new(vec![
            TableCell::new()
                .grid_span(widths.len())
                .width(ctx.usable_twips as usize, WidthType::Dxa)
                .shading(
                    Shading::new()
                        .shd_type(ShdType::Clear)
                        .fill(hex(&tokens.palette.card)),
                )
                .add_paragraph(paragraph),
        ])
        .cant_split()
    };

    let mut table_rows = Vec::new();
    if !table.title.is_empty() {
        table_rows.push(across(
            Paragraph::new()
                // The style marks a repeating header, and Word wants those
                // rows to start at the first.
                .style("AzdocsTableHeader")
                .keep_next(true)
                .line_spacing(LineSpacing::new().before(80).after(40))
                .add_run(
                    Run::new()
                        .add_text(table.title)
                        .bold()
                        .size(half_points(10.0))
                        .fonts(ctx.sans()),
                ),
        ));
    }
    table_rows.push(
        TableRow::new(
            table
                .columns
                .iter()
                .zip(&widths)
                .map(|(column, width)| header_cell(ctx, &column.label, *width, column.end))
                .collect(),
        )
        .cant_split(),
    );
    for (index, row) in table.rows.iter().enumerate() {
        table_rows.push(
            TableRow::new(
                table
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(column, spec)| {
                        let here = |at: (usize, usize)| at == (index, column);
                        let mark = table
                            .marks
                            .iter()
                            .find(|m| here((m.row, m.column)))
                            .and_then(|m| match &m.mark {
                                Mark::Icon(azure_type) => icon(azure_type),
                                Mark::Dot(color) => dot(color, tokens.typography.table_pt),
                            });
                        body_cell(
                            ctx,
                            row.get(column).map(Cow::as_ref).unwrap_or(""),
                            Cell {
                                width: widths[column],
                                fill: fill(index),
                                mono: spec.mono,
                                end: spec.end,
                                target: table.links.iter().find(|l| here((l.row, l.column))),
                                mark,
                                detail: table
                                    .details
                                    .iter()
                                    .find(|d| here((d.row, d.column)))
                                    .map(|d| d.text.as_str()),
                                // A note must not start a page without
                                // the rows it is about.
                                keep_next: (table.keep_together && index + 1 < table.rows.len())
                                    || (!table.note.is_empty()
                                        && index + NOTE_COMPANY >= table.rows.len()),
                            },
                        )
                    })
                    .collect(),
            )
            .cant_split(),
        );
    }
    if !table.note.is_empty() {
        table_rows.push(across(
            Paragraph::new()
                .line_spacing(LineSpacing::new().before(40).after(60))
                .add_run(
                    Run::new()
                        .add_text(table.note)
                        .size(half_points(8.0))
                        .color(hex(&tokens.palette.muted))
                        .fonts(ctx.sans()),
                ),
        ));
    }
    shell(ctx, &widths, table_rows)
}

/// One resource as the print document describes it.
pub struct RecordContent<'a> {
    pub bookmark: usize,
    pub id: &'a str,
    pub name: &'a str,
    pub detail: &'a str,
    pub settings: &'a [RecordValue],
    pub wide: &'a [RecordValue],
}

/// A resource on a panel of its own: its name, its settings two to a row,
/// then what needs the whole width.
pub fn record(ctx: &Ctx, content: &RecordContent<'_>, icon: Option<Run>) -> Table {
    /// The first rows stay with the name, so it never ends a page alone.
    const COMPANY: usize = 3;
    let tokens = ctx.tokens;
    let widths = column_widths(&[23, 27, 23, 27], ctx.usable_twips);
    let panel = |cell: TableCell| {
        cell.shading(
            Shading::new()
                .shd_type(ShdType::Clear)
                .fill(hex(&tokens.palette.card)),
        )
    };
    let small = |text: &str, color: &str| {
        Run::new()
            .add_text(wrappable(text))
            .size(half_points(8.0))
            .color(hex(color))
            .fonts(ctx.sans())
    };
    let line = |keep_next: bool| {
        Paragraph::new()
            .keep_next(keep_next)
            .line_spacing(LineSpacing::new().line(240).before(0).after(0))
    };
    let label = |text: &str, width: u32, keep: bool| {
        panel(
            TableCell::new()
                .width(width as usize, WidthType::Dxa)
                .add_paragraph(line(keep).add_run(small(text, &tokens.palette.muted))),
        )
    };
    let words = |values: &[RecordText], keep: bool| {
        let mut paragraph = line(keep);
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                paragraph = paragraph.add_run(small("  ·  ", &tokens.palette.muted));
            }
            paragraph = match &value.target {
                Some(target) => paragraph.add_hyperlink(
                    docx_rs::Hyperlink::new(target, docx_rs::HyperlinkType::Anchor)
                        .add_run(small(&value.text, &tokens.palette.accent)),
                ),
                None => paragraph.add_run(small(&value.text, &tokens.palette.ink)),
            };
        }
        paragraph
    };

    let mut heading = Paragraph::new()
        // The style marks a header that repeats, so a record that runs on to
        // another page says there whose it is.
        .style("AzdocsTableHeader")
        .keep_next(true)
        .line_spacing(LineSpacing::new().line(240).before(60).after(20));
    if !content.id.is_empty() {
        heading = heading
            .add_bookmark_start(content.bookmark, content.id)
            .add_bookmark_end(content.bookmark);
    }
    if let Some(icon) = icon {
        heading = heading.add_run(icon).add_run(Run::new().add_text("  "));
    }
    let heading = heading
        .add_run(
            Run::new()
                .add_text(wrappable(content.name))
                .bold()
                .size(half_points(tokens.typography.base_pt))
                .color(hex(&tokens.palette.ink))
                .fonts(ctx.sans()),
        )
        .add_run(small(
            &format!("   {}", content.detail),
            &tokens.palette.muted,
        ));
    let mut rows = vec![
        TableRow::new(vec![panel(
            TableCell::new()
                .grid_span(4)
                .width(ctx.usable_twips as usize, WidthType::Dxa)
                .add_paragraph(heading),
        )])
        .cant_split(),
    ];
    for (index, pair) in content.settings.chunks(2).enumerate() {
        let keep = index + 1 < COMPANY;
        let mut cells = Vec::with_capacity(4);
        for side in 0..2 {
            let (name, values) = pair.get(side).map_or(("", &[][..]), |setting| {
                (setting.label.as_str(), setting.values.as_slice())
            });
            cells.push(label(name, widths[side * 2], keep));
            cells.push(panel(
                TableCell::new()
                    .width(widths[side * 2 + 1] as usize, WidthType::Dxa)
                    .add_paragraph(words(values, keep)),
            ));
        }
        rows.push(TableRow::new(cells).cant_split());
    }
    for (index, setting) in content.wide.iter().enumerate() {
        let across: u32 = widths[1..].iter().sum();
        // The last lines stay together, so an id never starts a page alone.
        let keep = index + 1 < content.wide.len();
        rows.push(
            TableRow::new(vec![
                label(&setting.label, widths[0], keep),
                panel(
                    TableCell::new()
                        .grid_span(3)
                        .width(across as usize, WidthType::Dxa)
                        .add_paragraph(words(&setting.values, keep)),
                ),
            ])
            .cant_split(),
        );
    }
    let inset = (tokens.layout.table_inset_pt * TWIPS_PER_POINT).round() as usize;
    Table::new(rows)
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(widths.iter().map(|w| *w as usize).collect())
        .set_borders(TableBorders::new().clear_all())
        .margins(TableCellMargins::new().margin(inset / 3, inset, inset / 3, inset))
}

/// What to do first: each with the icon of what it is about.
pub fn actions(ctx: &Ctx, items: &[ActionItem<'_>], icon: impl Fn(&str) -> Option<Run>) -> Table {
    let tokens = ctx.tokens;
    let widths = column_widths(&[7, 93], ctx.usable_twips);
    let last = items.len().saturating_sub(1);
    let rows = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let ruled = |cell: TableCell| {
                let cell = cell.clear_all_border();
                if index == last {
                    return cell;
                }
                cell.set_border(
                    TableCellBorder::new(TableCellBorderPosition::Bottom)
                        .size(eighths(tokens.layout.rule_pt))
                        .color(hex(&tokens.palette.rule)),
                )
            };
            let mut mark = Paragraph::new().line_spacing(LineSpacing::new().before(60).after(60));
            if let Some(icon) = icon(&item.icon) {
                mark = mark.add_run(icon);
            }
            let words = |text: &str, points: f32| {
                Run::new()
                    .add_text(wrappable(text))
                    .size(half_points(points))
                    .color(hex(&tokens.palette.ink))
                    .fonts(ctx.sans())
            };
            TableRow::new(vec![
                ruled(
                    TableCell::new()
                        .width(widths[0] as usize, WidthType::Dxa)
                        .add_paragraph(mark),
                ),
                ruled(
                    TableCell::new()
                        .width(widths[1] as usize, WidthType::Dxa)
                        .add_paragraph(
                            Paragraph::new()
                                .keep_next(true)
                                .line_spacing(LineSpacing::new().before(80).after(20))
                                .add_hyperlink(
                                    docx_rs::Hyperlink::new(
                                        &item.target,
                                        docx_rs::HyperlinkType::Anchor,
                                    )
                                    .add_run(words(&item.title, 12.5).bold()),
                                ),
                        )
                        .add_paragraph(
                            Paragraph::new()
                                .line_spacing(LineSpacing::new().before(0).after(100))
                                .add_run(words(&item.detail, tokens.typography.base_pt)),
                        ),
                ),
            ])
            .cant_split()
        })
        .collect();
    Table::new(rows)
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(widths.iter().map(|w| *w as usize).collect())
        .set_borders(TableBorders::with_empty())
        .margins(TableCellMargins::new().margin(20, 80, 20, 0))
}

/// The title of a check, after a dot in the colour of its severity.
pub fn check_title(ctx: &Ctx, text: &str, color: &str) -> Paragraph {
    let mut title = Paragraph::new()
        .style("Heading2")
        .keep_next(true)
        .keep_lines(true)
        .line_spacing(LineSpacing::new().before(320).after(60).line(240));
    if let Some(dot) = dot(color, ctx.tokens.typography.h2_pt) {
        title = title.add_run(dot).add_run(Run::new().add_text(" "));
    }
    title.add_run(Run::new().add_text(text))
}

/// A coloured dot beside text of `points`. It is drawn, because the size of
/// the character depends on which font the reader's computer has for it.
fn dot(color: &str, points: f32) -> Option<Run> {
    // The clear strip below lifts it from the baseline to the middle of a
    // capital letter.
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 11" width="12" height="11"><circle cx="5" cy="5" r="5" fill="#{}"/></svg>"##,
        hex(color)
    );
    let png = crate::diagram::png::from_svg_transparent(&svg, 6.0).ok()?;
    let unit = points * 0.058;
    Some(
        Run::new().add_image(
            docx_rs::Pic::new(&png).size(pt_to_emu(unit * 12.0), pt_to_emu(unit * 11.0)),
        ),
    )
}

/// Why a check matters beside how to fix it, on a panel each.
pub fn advice(
    ctx: &Ctx,
    why: (&str, &str),
    fix: (&str, &[&str]),
    source: Option<&SourceLink<'_>>,
) -> Table {
    const GUTTER: u32 = 200;
    let tokens = ctx.tokens;
    let half = (ctx.usable_twips - GUTTER) / 2;
    let widths = [half, ctx.usable_twips - 2 * half, half];
    let words = |text: &str, points: f32, color: &str| {
        Run::new()
            .add_text(text)
            .size(half_points(points))
            .color(hex(color))
            .fonts(ctx.sans())
    };
    let small = tokens.typography.small_pt;
    let (ink, muted) = (&tokens.palette.ink, &tokens.palette.muted);
    let line = |before: u32, after: u32| {
        Paragraph::new()
            .keep_next(true)
            .line_spacing(LineSpacing::new().before(before).after(after).line(260))
    };
    let card = |title: &str| {
        TableCell::new()
            .width(half as usize, WidthType::Dxa)
            .shading(
                Shading::new()
                    .shd_type(ShdType::Clear)
                    .fill(hex(&tokens.palette.card)),
            )
            .add_paragraph(line(100, 60).add_run(words(title, 10.0, ink).bold()))
    };
    let mut how = card(fix.0);
    for (index, step) in fix.1.iter().enumerate() {
        how = how.add_paragraph(
            line(0, 60)
                .indent(Some(240), Some(SpecialIndentType::Hanging(240)), None, None)
                .add_tab(
                    docx_rs::Tab::new()
                        .val(docx_rs::TabValueType::Left)
                        .pos(240),
                )
                .add_run(words(&(index + 1).to_string(), small, muted).add_tab())
                .add_run(words(step, small, ink)),
        );
    }
    if let Some(source) = source {
        how = how.add_paragraph(
            line(60, 60).add_hyperlink(
                docx_rs::Hyperlink::new(source.url.as_ref(), docx_rs::HyperlinkType::External)
                    .add_run(words(&source.title, 8.0, &tokens.palette.accent)),
            ),
        );
    }
    let between = TableCell::new()
        .width(widths[1] as usize, WidthType::Dxa)
        .add_paragraph(line(0, 0));
    let inset = (tokens.layout.table_inset_pt * TWIPS_PER_POINT).round() as usize;
    Table::new(vec![
        TableRow::new(vec![
            card(why.0).add_paragraph(line(0, 100).add_run(words(why.1, small, ink))),
            between,
            how,
        ])
        .cant_split(),
    ])
    .layout(TableLayoutType::Fixed)
    .width(ctx.usable_twips as usize, WidthType::Dxa)
    .set_grid(widths.iter().map(|w| *w as usize).collect())
    .set_borders(TableBorders::new().clear_all())
    .margins(TableCellMargins::new().margin(inset / 3, inset, inset / 3, inset))
}

/// The parts of a long report and their pages. Word would have to be asked to
/// work out page numbers, and asks the reader first, so each line is a link.
pub fn contents(ctx: &Ctx, parts: &[ContentsPart<'_>]) -> Table {
    let tokens = ctx.tokens;
    let widths = column_widths(&[45, 55], ctx.usable_twips);
    let cell = |width: u32, paragraph: Paragraph| {
        TableCell::new()
            .width(width as usize, WidthType::Dxa)
            .add_paragraph(paragraph)
    };
    let mut rows = Vec::new();
    for part in parts {
        rows.push(
            TableRow::new(vec![
                TableCell::new()
                    .grid_span(2)
                    .width(ctx.usable_twips as usize, WidthType::Dxa)
                    .add_paragraph(
                        Paragraph::new()
                            .keep_next(true)
                            .line_spacing(LineSpacing::new().before(200).after(60))
                            .add_run(
                                Run::new()
                                    .add_text(part.title.as_ref())
                                    .bold()
                                    .size(half_points(tokens.typography.h3_pt))
                                    .color(hex(&tokens.palette.primary))
                                    .fonts(ctx.sans()),
                            ),
                    ),
            ])
            .cant_split(),
        );
        for (index, item) in part.items.iter().enumerate() {
            let keep = index + 1 < part.items.len();
            let line = || {
                Paragraph::new()
                    .keep_next(keep)
                    .line_spacing(LineSpacing::new().before(20).after(20))
            };
            rows.push(
                TableRow::new(vec![
                    cell(
                        widths[0],
                        line().add_hyperlink(
                            docx_rs::Hyperlink::new(&item.target, docx_rs::HyperlinkType::Anchor)
                                .add_run(
                                    Run::new()
                                        .add_text(wrappable(&item.title))
                                        .size(half_points(tokens.typography.base_pt))
                                        .color(hex(&tokens.palette.accent))
                                        .fonts(ctx.sans()),
                                ),
                        ),
                    ),
                    cell(
                        widths[1],
                        line().add_run(
                            Run::new()
                                .add_text(wrappable(&item.detail))
                                .size(half_points(tokens.typography.small_pt))
                                .color(hex(&tokens.palette.muted))
                                .fonts(ctx.sans()),
                        ),
                    ),
                ])
                .cant_split(),
            );
        }
    }
    Table::new(rows)
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(widths.iter().map(|w| *w as usize).collect())
        .set_borders(TableBorders::new().clear_all())
        .margins(TableCellMargins::new().margin(20, 80, 20, 0))
}

/// Small labelled rule introducing a sub-block (Settings, Findings, Related).
pub fn sub_label(ctx: &Ctx, title: &str) -> Paragraph {
    Paragraph::new()
        .keep_next(true)
        .keep_lines(true)
        .add_run(
            Run::new()
                .add_text(title)
                .bold()
                .size(half_points(ctx.tokens.typography.base_pt))
                .color(hex(&ctx.tokens.palette.primary_dark))
                .fonts(ctx.sans()),
        )
        .line_spacing(LineSpacing::new().before(220).after(100))
}

/// The executive-summary statistics, laid out per the theme's `stat` strategy:
/// a single-row table of tinted or outlined cards, or plain label/value text.
pub fn stat_row(ctx: &Ctx, stats: &[(String, String)]) -> Vec<Paragraph> {
    stats
        .iter()
        .map(|(value, label)| {
            let mut figure = Run::new()
                .add_text(value)
                .size(half_points(ctx.tokens.typography.stat_value_pt))
                .color(hex(&ctx.tokens.palette.primary_dark))
                .fonts(ctx.serif());
            if ctx.tokens.typography.heading_weight > 500 {
                figure = figure.bold();
            }
            Paragraph::new()
                .line_spacing(LineSpacing::new().before(0).after(0).line(240))
                .add_run(figure)
                .add_run(Run::new().add_break(docx_rs::BreakType::TextWrapping))
                .add_run(
                    Run::new()
                        .add_text(label)
                        .size(half_points(ctx.tokens.typography.stat_label_pt))
                        .color(hex(&ctx.tokens.palette.muted))
                        .fonts(ctx.sans()),
                )
                .align(AlignmentType::Left)
        })
        .collect()
}

/// Wrap the stat paragraphs into the themed container.
pub fn stat_table(ctx: &Ctx, stats: &[(String, String)]) -> Table {
    let count = stats.len().max(1);
    let width = ctx.usable_twips / count as u32;
    let mut widths: Vec<u32> = (0..count).map(|_| width).collect();
    // Same rule as the data tables: the grid has to add up to the declared
    // table width, so the last column takes the integer-division remainder.
    if let Some(last) = widths.last_mut() {
        *last += ctx.usable_twips - width * count as u32;
    }
    let fill = match ctx.tokens.layout.stat {
        crate::report::theme::StatStyle::Card => Some(hex(&ctx.tokens.palette.primary_tint)),
        _ => None,
    };

    let cells = stat_row(ctx, stats)
        .into_iter()
        .enumerate()
        .map(|(index, paragraph)| {
            let mut cell = TableCell::new()
                .width(widths[index] as usize, WidthType::Dxa)
                .add_paragraph(paragraph);
            if let Some(fill) = &fill {
                cell = cell.shading(Shading::new().shd_type(ShdType::Clear).fill(fill.clone()));
            }
            cell
        })
        .collect();

    let inset = (ctx.tokens.layout.table_inset_pt * TWIPS_PER_POINT).round() as usize;
    let mut table = Table::new(vec![TableRow::new(cells)])
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(widths.iter().map(|w| *w as usize).collect())
        .margins(match ctx.tokens.layout.stat {
            // Nothing is drawn round bare figures, so they line up with the text.
            crate::report::theme::StatStyle::Bare => {
                TableCellMargins::new().margin(inset / 2, inset, inset, 0)
            }
            _ => TableCellMargins::new().margin(inset, inset, inset, inset),
        });

    table = match ctx.tokens.layout.stat {
        crate::report::theme::StatStyle::Bare => table.set_borders(TableBorders::with_empty()),
        crate::report::theme::StatStyle::Card => table.set_borders(
            TableBorders::with_empty().set(
                TableBorder::new(TableBorderPosition::Top)
                    .border_type(BorderType::Single)
                    .size(eighths(2.0))
                    .color(hex(&ctx.tokens.palette.accent)),
            ),
        ),
        crate::report::theme::StatStyle::Outline => {
            let color = hex(&ctx.tokens.palette.rule);
            let size = eighths(ctx.tokens.layout.rule_pt);
            let edge = |position| {
                TableBorder::new(position)
                    .border_type(BorderType::Single)
                    .size(size)
                    .color(color.clone())
            };
            table.set_borders(
                TableBorders::with_empty()
                    .set(edge(TableBorderPosition::Top))
                    .set(edge(TableBorderPosition::Bottom))
                    .set(edge(TableBorderPosition::Left))
                    .set(edge(TableBorderPosition::Right))
                    .set(edge(TableBorderPosition::InsideV)),
            )
        }
    };
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_length_twips_parses_every_supported_unit() {
        assert_eq!(length_twips("1in"), Some(1440));
        assert_eq!(length_twips("2cm"), Some(1134));
        assert_eq!(length_twips("25.4mm"), Some(1440));
        assert_eq!(length_twips("36pt"), Some(720));
        assert_eq!(length_twips(" 1 in "), Some(1440));
    }

    #[test]
    fn unit_length_twips_rejects_unusable_values() {
        assert_eq!(length_twips("2em"), None);
        assert_eq!(length_twips("wide"), None);
        assert_eq!(length_twips("-3cm"), None);
        assert_eq!(length_twips("2"), None);
    }

    #[test]
    fn unit_paper_twips_accepts_typst_paper_names() {
        assert_eq!(paper_twips("a4"), Some((11906, 16838)));
        assert_eq!(paper_twips("US-Letter"), Some((12240, 15840)));
        assert_eq!(paper_twips("presentation-16-9"), None);
    }

    #[test]
    fn unit_column_widths_sum_to_the_text_width() {
        let widths = column_widths(&[30, 10, 10], 9000);

        assert_eq!(widths.iter().sum::<u32>(), 9000);
        assert!(widths[0] > widths[1], "wider content should win more space");
    }

    #[test]
    fn unit_column_widths_handle_a_single_column() {
        let widths = column_widths(&[10], 9000);

        assert_eq!(widths, vec![9000]);
    }

    /// 914400 EMU to the inch, 72 points to the inch. Getting this wrong by the
    /// twips factor renders icons at 1/20th size, which is how it shipped once.
    #[test]
    fn unit_pt_to_emu_matches_the_ooxml_definition_of_a_point() {
        assert_eq!(pt_to_emu(72.0), 914_400);
        assert_eq!(pt_to_emu(25.2), 320_040);
        assert!(pt_to_emu(0.0) >= 1, "a zero-sized image is not renderable");
    }

    #[test]
    fn unit_twips_to_emu_matches_the_ooxml_definition_of_an_inch() {
        assert_eq!(twips_to_emu(1440), 914_400);
        // A4 text width at 2cm margins, i.e. what a full-width diagram gets.
        assert_eq!(twips_to_emu(11906 - 2268), 6_120_130);
    }

    #[test]
    fn unit_wrappable_offers_break_points_inside_arm_ids() {
        let wrapped = wrappable("/subscriptions/abc/resourceGroups/rg-app");

        assert!(wrapped.contains('\u{200B}'));
        assert_eq!(
            wrapped.replace('\u{200B}', ""),
            "/subscriptions/abc/resourceGroups/rg-app"
        );
    }
}
