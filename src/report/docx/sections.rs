//! Exhaustive DOCX rendering of the semantic print-document block stream.

use std::collections::HashMap;

use docx_rs::{
    AlignmentType, BorderType, BreakType, Docx, FieldCharType, Footer, HeightRule, InstrNUMPAGES,
    InstrPAGE, InstrText, LineSpacing, LineSpacingType, Paragraph, Pic, RelativeFromHType,
    RelativeFromVType, Run, Shading, ShdType, Table, TableBorder, TableBorderPosition,
    TableBorders, TableCell, TableCellMargins, TableLayoutType, TableRow, VAlignType, WidthType,
};

use super::style::{self, Ctx, half_points, hex, pt_to_emu, twips_to_emu};
use crate::diagram::assets::DiagramAsset;
use crate::mark;
use crate::report::branding::BrandingContext;
use crate::report::document::{
    Block, Cover, GalleryItem, ParagraphStyle, Statistic, TextRun, TextStyle,
};
use crate::report::fonts::{Weight, text_width};
use crate::report::theme::color::Rgb;
use crate::report::theme::{CoverStyle, TableStyle, Tone};

/// Who the report is for, the day it describes, and which report this is: the
/// foot of every page behind a poster cover.
fn quiet_footer(cover: &Cover<'_>, ctx: &Ctx) -> Footer {
    let small = |text: &str| {
        Run::new()
            .add_text(text)
            .size(half_points(7.5))
            .color(hex(&ctx.tokens.palette.muted))
            .fonts(ctx.sans())
    };
    let side = ctx.usable_twips * 3 / 10;
    let widths = [side, ctx.usable_twips - 2 * side, side];
    let page = Paragraph::new()
        .align(AlignmentType::Right)
        .add_run(small(&format!("{}   ", cover.name)))
        .add_run(small("").add_field_char(FieldCharType::Begin, false))
        .add_run(small("").add_instr_text(InstrText::PAGE(InstrPAGE::new())))
        .add_run(small("").add_field_char(FieldCharType::End, false));
    let cells = [
        Paragraph::new().add_run(small(&cover.company)),
        Paragraph::new()
            .align(AlignmentType::Center)
            .add_run(small(&cover.dated)),
        page,
    ];
    Footer::new().add_table(
        Table::new(vec![TableRow::new(
            cells
                .into_iter()
                .zip(widths)
                .map(|(paragraph, width)| {
                    TableCell::new()
                        .width(width as usize, WidthType::Dxa)
                        .add_paragraph(paragraph)
                })
                .collect(),
        )])
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(widths.iter().map(|width| *width as usize).collect())
        .set_borders(TableBorders::with_empty())
        .margins(TableCellMargins::new().margin(0, 0, 0, 0)),
    )
}

pub fn footer(cover: &Cover<'_>, branding: &BrandingContext, ctx: &Ctx) -> Footer {
    if ctx.tokens.layout.cover == CoverStyle::Poster {
        return quiet_footer(cover, ctx);
    }
    let mut left_text = branding.footer.clone();
    if !branding.company.is_empty() {
        left_text.push_str(" · ");
        left_text.push_str(&branding.company);
    }
    let size = half_points(ctx.tokens.typography.stat_label_pt);
    let color = hex(&ctx.tokens.palette.muted);
    let left = Paragraph::new().add_run(
        Run::new()
            .add_text(left_text)
            .size(size)
            .color(color.clone())
            .fonts(ctx.sans()),
    );
    let right = Paragraph::new()
        .align(AlignmentType::Right)
        .add_run(Run::new().add_field_char(FieldCharType::Begin, false))
        .add_run(Run::new().add_instr_text(InstrText::PAGE(InstrPAGE::new())))
        .add_run(Run::new().add_field_char(FieldCharType::End, false))
        .add_run(
            Run::new()
                .add_text(" / ")
                .size(size)
                .color(color)
                .fonts(ctx.sans()),
        )
        .add_run(Run::new().add_field_char(FieldCharType::Begin, false))
        .add_run(Run::new().add_instr_text(InstrText::NUMPAGES(InstrNUMPAGES::new())))
        .add_run(Run::new().add_field_char(FieldCharType::End, false));
    Footer::new().add_table(chrome_table(ctx, left, right))
}

fn chrome_table(ctx: &Ctx, left: Paragraph, right: Paragraph) -> Table {
    let left_width = ctx.usable_twips * 2 / 3;
    let widths = [left_width, ctx.usable_twips - left_width];
    Table::new(vec![TableRow::new(vec![
        TableCell::new()
            .width(widths[0] as usize, WidthType::Dxa)
            .add_paragraph(left),
        TableCell::new()
            .width(widths[1] as usize, WidthType::Dxa)
            .add_paragraph(right),
    ])])
    .layout(TableLayoutType::Fixed)
    .width(ctx.usable_twips as usize, WidthType::Dxa)
    .set_grid(widths.iter().map(|width| *width as usize).collect())
    .set_borders(
        TableBorders::with_empty().set(
            TableBorder::new(TableBorderPosition::Top)
                .border_type(BorderType::Single)
                .size((ctx.tokens.layout.rule_pt * 8.0).round().max(1.0) as usize)
                .color(hex(&ctx.tokens.palette.rule)),
        ),
    )
    .margins(TableCellMargins::new().margin(30, 0, 30, 0))
}

pub fn cover(mut docx: Docx, ctx: &Ctx, cover: &Cover<'_>, branding: &BrandingContext) -> Docx {
    let page_filling_table = matches!(
        ctx.tokens.layout.cover,
        CoverStyle::Block | CoverStyle::Poster
    );
    // A page-anchored picture in a hairline paragraph opening the cover is
    // how Word draws artwork behind one page; mod.rs moves it behind the text.
    // Not the first-page header, which Word greys out on screen, and not a
    // table cell, where Word positions it by the cell whatever layoutInCell
    // says.
    if let Some(art) = cover_art(ctx) {
        docx = docx.add_paragraph(anchor_paragraph().add_run(art));
    }
    match ctx.tokens.layout.cover {
        CoverStyle::Band => {
            docx = docx.add_table(cover_band(ctx));
            if let Some(mark) = product_mark_picture(ctx, cover, false) {
                docx = docx.add_paragraph(cover_identity(mark, AlignmentType::Left));
            }
            if let Some(logo) = logo_picture(branding, ctx) {
                docx = docx.add_paragraph(cover_identity(logo, AlignmentType::Left));
            }
            docx = add_cover_text(docx, ctx, cover, AlignmentType::Left, false);
        }
        CoverStyle::Poster => {
            docx = docx.add_table(poster_cover(
                ctx,
                (&cover.title, &cover.subtitle),
                &cover.facts,
                product_mark_picture(ctx, cover, true),
                logo_picture(branding, ctx),
            ));
        }
        CoverStyle::Block => {
            docx = docx.add_table(block_cover(
                ctx,
                cover,
                product_mark_picture(ctx, cover, true),
                logo_picture(branding, ctx),
            ));
        }
    }
    if page_filling_table {
        docx
    } else {
        docx.add_paragraph(page_break())
    }
}

/// The sheet that opens a part: the poster cover without the facts, in the
/// part's own artwork, or a quiet title page in a theme without posters.
fn opener(mut docx: Docx, ctx: &Ctx, tone: Tone, title: &str, subtitle: &str) -> Docx {
    let ctx = &Ctx { tone, ..*ctx };
    if ctx.tokens.layout.cover == CoverStyle::Poster {
        let mut anchor = anchor_paragraph().page_break_before(true);
        if let Some(art) = cover_art(ctx) {
            anchor = anchor.add_run(art);
        }
        return docx.add_paragraph(anchor).add_table(poster_cover(
            ctx,
            (title, subtitle),
            &[],
            None,
            None,
        ));
    }
    docx = docx.add_paragraph(
        Paragraph::new()
            .page_break_before(true)
            .align(AlignmentType::Center)
            .line_spacing(
                LineSpacing::new()
                    .before(ctx.usable_height_twips / 3)
                    .after(300),
            )
            .add_run(
                Run::new()
                    .add_text(title)
                    .size(half_points(ctx.tokens.typography.title_pt))
                    .color(hex(&ctx.tokens.palette.ink))
                    .fonts(ctx.serif()),
            ),
    );
    docx.add_paragraph(cover_subtitle(ctx, subtitle, AlignmentType::Center, false))
}

/// The band or block fill, or none when cover artwork is drawn behind it.
fn band_shading(ctx: &Ctx) -> Option<Shading> {
    ctx.art().is_none().then(|| {
        Shading::new()
            .shd_type(ShdType::Clear)
            .fill(hex(&ctx.tokens.palette.band))
    })
}

fn shaded(cell: TableCell, shading: Option<Shading>) -> TableCell {
    match shading {
        Some(shading) => cell.shading(shading),
        None => cell,
    }
}

/// The theme's cover artwork as a picture anchored to the page corner: the
/// whole sheet for block and poster covers, the strip above the band's
/// lower edge for a band cover.
fn cover_art(ctx: &Ctx) -> Option<Run> {
    let svg = ctx.art()?;
    let (page_width, page_height) = ctx.page_twips;
    let height = match ctx.tokens.layout.cover {
        CoverStyle::Block | CoverStyle::Poster => page_height,
        CoverStyle::Band => {
            let margin = page_height.saturating_sub(ctx.usable_height_twips) / 2;
            margin + (ctx.tokens.layout.cover_band_pt * 20.0).round() as u32
        }
    };
    let png = crate::diagram::png::from_svg(&sliced_art(svg, page_width, height)?, 1.0)
        .map_err(|error| tracing::warn!(%error, "skipping unrenderable cover artwork"))
        .ok()?;
    Some(
        Run::new().add_image(
            Pic::new(&png)
                .size(twips_to_emu(page_width), twips_to_emu(height))
                .floating()
                .overlapping()
                .relative_from_h(RelativeFromHType::Page)
                .relative_from_v(RelativeFromVType::Page)
                .offset_x(0)
                .offset_y(0),
        ),
    )
}

/// Nest the A4 artwork in an SVG of the target size, cropped from the top, so
/// a band strip shows the artwork's head rather than a squashed sheet. Twelve
/// twips to the pixel is 120 dpi: plenty for soft artwork, a third of the bytes
/// of print resolution.
fn sliced_art(svg: &str, width_twips: u32, height_twips: u32) -> Option<String> {
    let start = svg.find("<svg")?;
    let tag_end = start + svg[start..].find('>')?;
    let (width, height) = (
        f64::from(width_twips) / 12.0,
        f64::from(height_twips) / 12.0,
    );
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\">\
         <svg{attrs} x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" preserveAspectRatio=\"xMidYMin slice\">{body}</svg>",
        attrs = strip_size(&svg[start + 4..tag_end]),
        body = &svg[tag_end + 1..],
    ))
}

/// Drop `width`/`height` from an `<svg>` tag's attributes so the nesting
/// element sizes it; `viewBox` and namespaces stay.
fn strip_size(attrs: &str) -> String {
    let mut out = String::with_capacity(attrs.len());
    let mut rest = attrs;
    while let Some(index) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        out.push_str(&rest[..index]);
        rest = &rest[index..];
        let name_end = rest
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        let value_end = rest[name_end..]
            .find('"')
            .and_then(|open| {
                let open = name_end + open + 1;
                rest[open..].find('"').map(|close| open + close + 1)
            })
            .unwrap_or(rest.len());
        if name != "width" && name != "height" {
            out.push_str(&rest[..value_end]);
        }
        rest = &rest[value_end..];
    }
    out.push_str(rest);
    out
}

fn cover_band(ctx: &Ctx) -> Table {
    let row = TableRow::new(vec![
        shaded(
            TableCell::new().width(ctx.usable_twips as usize, WidthType::Dxa),
            band_shading(ctx),
        )
        .add_paragraph(Paragraph::new()),
    ])
    .row_height(ctx.tokens.layout.cover_band_pt * 20.0)
    .height_rule(HeightRule::Exact);
    Table::new(vec![row])
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(vec![ctx.usable_twips as usize])
        .set_borders(TableBorders::with_empty())
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
}

/// Artwork over the whole sheet, the mark at its head and a title as large as
/// its longest word allows at its foot.
fn poster_cover(
    ctx: &Ctx,
    (title, subtitle): (&str, &str),
    facts: &[Statistic<'_>],
    product_mark: Option<Run>,
    logo: Option<Run>,
) -> Table {
    /// Two lines of facts and the rule above them.
    const FACTS_TWIPS: u32 = 1300;
    const MARK_TWIPS: u32 = 1400;
    let paper = hex(&ctx.tokens.palette.on_band);
    let count = facts.len().max(1);
    let columns = vec![ctx.usable_twips as usize / count; count];
    let full_width = |cell: TableCell| {
        shaded(
            cell.grid_span(count)
                .width(ctx.usable_twips as usize, WidthType::Dxa),
            band_shading(ctx),
        )
    };
    let row = |cells: Vec<TableCell>, height: u32| {
        TableRow::new(cells)
            .row_height(height as f32)
            .height_rule(HeightRule::Exact)
    };

    let head = full_width(TableCell::new()).add_paragraph(match product_mark {
        Some(mark) => cover_identity(mark, AlignmentType::Left),
        None => Paragraph::new(),
    });

    let mut body = full_width(TableCell::new()).vertical_align(VAlignType::Bottom);
    if let Some(logo) = logo {
        body = body.add_paragraph(cover_identity(logo, AlignmentType::Left));
    }
    let typography = &ctx.tokens.typography;
    let room = f64::from(ctx.usable_twips) / 20.0;
    let widest = title
        .split_whitespace()
        .map(|word| text_width(word, f64::from(typography.title_pt), Weight::Bold))
        .fold(1.0, f64::max);
    let title_pt = typography.title_pt * (room / widest).min(1.0) as f32;
    body = body.add_paragraph(
        Paragraph::new()
            .line_spacing(
                LineSpacing::new()
                    .line_rule(LineSpacingType::Exact)
                    .line((title_pt * 20.0) as i32)
                    .before(0)
                    .after(200),
            )
            .add_run(
                Run::new()
                    .add_text(title)
                    .size(half_points(title_pt))
                    .bold()
                    .character_spacing(
                        (title_pt * typography.title_tracking_em * 20.0).round() as i32
                    )
                    .color(&paper)
                    .fonts(ctx.serif()),
            ),
    );
    if !subtitle.is_empty() {
        body = body.add_paragraph(cover_subtitle(ctx, subtitle, AlignmentType::Left, true));
    }

    // The PDF's line lets the cover show through. A border here has to be one
    // solid colour, so it is what that comes to at the foot of the sheet.
    let palette = &ctx.tokens.palette;
    let foot = &palette.covers.tone(ctx.tone).bottom;
    let rule = match (Rgb::parse(foot), Rgb::parse(&palette.on_band)) {
        (Some(foot), Some(ink)) => foot.mix(ink, 0.38).to_hex(),
        _ => palette.on_band.clone(),
    };
    let facts = facts
        .iter()
        .map(|fact| {
            let run = |text: &str, points: f32| {
                Run::new()
                    .add_text(text)
                    .size(half_points(points))
                    .color(&paper)
                    .fonts(ctx.sans())
            };
            shaded(
                TableCell::new().width(columns[0], WidthType::Dxa),
                band_shading(ctx),
            )
            // A cell given one border otherwise takes black ones on the rest.
            .clear_all_border()
            .set_border(
                docx_rs::TableCellBorder::new(docx_rs::TableCellBorderPosition::Top)
                    .border_type(BorderType::Single)
                    .size(6)
                    .color(hex(&rule)),
            )
            .add_paragraph(
                Paragraph::new()
                    .line_spacing(LineSpacing::new().before(180).after(20))
                    .add_run(run(&fact.label, 9.0)),
            )
            .add_paragraph(
                Paragraph::new()
                    .line_spacing(LineSpacing::new().before(0).after(0))
                    .add_run(run(&fact.value, 12.0).bold()),
            )
        })
        .collect::<Vec<_>>();
    let title_height = ctx
        .usable_height_twips
        .saturating_sub(style::TABLE_TRAILING_PARAGRAPH_TWIPS)
        .saturating_sub(ARTWORK_BLOCK_ALLOWANCE_TWIPS)
        .saturating_sub(MARK_TWIPS + FACTS_TWIPS);
    let mut rows = vec![row(vec![head], MARK_TWIPS), row(vec![body], title_height)];
    if !facts.is_empty() {
        rows.push(row(facts, FACTS_TWIPS));
    }
    Table::new(rows)
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(columns)
        .set_borders(TableBorders::with_empty())
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
}

fn block_cover(
    ctx: &Ctx,
    cover: &Cover<'_>,
    product_mark: Option<Run>,
    logo: Option<Run>,
) -> Table {
    let mut cell = shaded(
        TableCell::new()
            .width(ctx.usable_twips as usize, WidthType::Dxa)
            .vertical_align(VAlignType::Center),
        band_shading(ctx),
    );
    if let Some(product_mark) = product_mark {
        cell = cell.add_paragraph(cover_identity(product_mark, AlignmentType::Center));
    }
    if let Some(logo) = logo {
        cell = cell.add_paragraph(cover_identity(logo, AlignmentType::Center));
    }
    cell = cell.add_paragraph(cover_title(ctx, cover, AlignmentType::Center, true));
    if !cover.subtitle.is_empty() {
        cell = cell.add_paragraph(cover_subtitle(
            ctx,
            &cover.subtitle,
            AlignmentType::Center,
            true,
        ));
    }
    if !cover.company.is_empty() {
        cell = cell.add_paragraph(cover_company(
            ctx,
            &cover.company,
            AlignmentType::Center,
            true,
        ));
    }
    cell = cell.add_paragraph(cover_metadata(ctx, cover, AlignmentType::Center, true));

    let row = TableRow::new(vec![cell])
        .row_height(
            ctx.usable_height_twips
                .saturating_sub(style::TABLE_TRAILING_PARAGRAPH_TWIPS)
                .saturating_sub(if ctx.art().is_some() {
                    ARTWORK_BLOCK_ALLOWANCE_TWIPS
                } else {
                    0
                }) as f32,
        )
        .height_rule(HeightRule::Exact);
    Table::new(vec![row])
        .layout(TableLayoutType::Fixed)
        .width(ctx.usable_twips as usize, WidthType::Dxa)
        .set_grid(vec![ctx.usable_twips as usize])
        .set_borders(TableBorders::with_empty())
        .margins(TableCellMargins::new().margin(180, 300, 180, 300))
}

fn add_cover_text(
    mut docx: Docx,
    ctx: &Ctx,
    cover: &Cover<'_>,
    align: AlignmentType,
    reversed: bool,
) -> Docx {
    docx = docx.add_paragraph(cover_title(ctx, cover, align, reversed));
    if !cover.subtitle.is_empty() {
        docx = docx.add_paragraph(cover_subtitle(ctx, &cover.subtitle, align, reversed));
    }
    if !cover.company.is_empty() {
        docx = docx.add_paragraph(cover_company(ctx, &cover.company, align, reversed));
    }
    docx.add_paragraph(cover_metadata(ctx, cover, align, reversed))
}

fn cover_identity(run: Run, align: AlignmentType) -> Paragraph {
    Paragraph::new()
        .align(align)
        .line_spacing(LineSpacing::new().after(160))
        .add_run(run)
}

fn cover_title(ctx: &Ctx, cover: &Cover<'_>, align: AlignmentType, reversed: bool) -> Paragraph {
    Paragraph::new()
        .align(align)
        .line_spacing(LineSpacing::new().before(160).after(240))
        .add_run(
            Run::new()
                .add_text(cover.title.as_ref())
                .size(half_points(ctx.tokens.typography.title_pt))
                .bold()
                .color(hex(if reversed {
                    &ctx.tokens.palette.on_band
                } else {
                    &ctx.tokens.palette.primary
                }))
                .fonts(ctx.serif()),
        )
}

fn cover_subtitle(ctx: &Ctx, subtitle: &str, align: AlignmentType, reversed: bool) -> Paragraph {
    Paragraph::new()
        .align(align)
        .line_spacing(LineSpacing::new().after(140))
        .add_run(
            Run::new()
                .add_text(subtitle)
                .size(half_points(ctx.tokens.typography.subtitle_pt))
                .color(hex(if reversed {
                    &ctx.tokens.palette.on_band
                } else {
                    &ctx.tokens.palette.muted
                }))
                .fonts(ctx.sans()),
        )
}

fn cover_company(ctx: &Ctx, company: &str, align: AlignmentType, reversed: bool) -> Paragraph {
    Paragraph::new()
        .align(align)
        .line_spacing(LineSpacing::new().after(280))
        .add_run(
            Run::new()
                .add_text(company)
                .size(half_points(ctx.tokens.typography.subtitle_pt))
                .color(hex(if reversed {
                    &ctx.tokens.palette.on_band
                } else {
                    &ctx.tokens.palette.ink
                }))
                .fonts(ctx.sans()),
        )
}

fn cover_metadata(ctx: &Ctx, cover: &Cover<'_>, align: AlignmentType, reversed: bool) -> Paragraph {
    let color = hex(if reversed {
        &ctx.tokens.palette.on_band
    } else {
        &ctx.tokens.palette.muted
    });
    let size = half_points(ctx.tokens.typography.small_pt);
    let label = |text: &str| {
        Run::new()
            .add_text(text)
            .size(size)
            .color(color.clone())
            .fonts(ctx.sans())
    };
    let value = |text: &str| {
        Run::new()
            .add_text(style::wrappable(text))
            .size(size)
            .color(color.clone())
            .fonts(ctx.mono())
    };
    let words = &ctx.labels.common.cover;
    Paragraph::new()
        .align(align)
        .line_spacing(LineSpacing::new().before(160))
        .add_run(label(&format!("{} ", words.tenant)))
        .add_run(value(&cover.tenant))
        .add_run(label(&format!(" · {} ", words.snapshot)))
        .add_run(value(&cover.snapshot))
        .add_run(label(&format!(" · {} ", words.collected)))
        .add_run(label(&cover.collected))
        .add_run(label(&format!(" · {} ", words.status)))
        .add_run(label(&cover.status))
}

/// Height of the paragraph that carries cover artwork: a hairline, so it
/// barely moves the content it sits above.
const ANCHOR_PARAGRAPH_TWIPS: u32 = 20;

/// What a block cover gives up to the artwork's paragraph. Far more than the
/// paragraph's nominal height, because Word's rounding pushed a block trimmed
/// by exactly that onto page two; over artwork the block is unfilled, so its
/// height only centres the text and half an inch is invisible.
const ARTWORK_BLOCK_ALLOWANCE_TWIPS: u32 = 720;

fn anchor_paragraph() -> Paragraph {
    Paragraph::new().line_spacing(
        LineSpacing::new()
            .line_rule(LineSpacingType::Exact)
            .line(ANCHOR_PARAGRAPH_TWIPS as i32)
            .before(0)
            .after(0),
    )
}

pub fn page_break() -> Paragraph {
    Paragraph::new()
        .line_spacing(
            LineSpacing::new()
                .line_rule(LineSpacingType::Exact)
                .line(20)
                .before(0)
                .after(0),
        )
        .add_run(Run::new().size(2).add_break(BreakType::Page))
}

pub fn render(mut docx: Docx, ctx: &Ctx, blocks: &[Block<'_>], assets: &[DiagramAsset]) -> Docx {
    let assets_by_slug: HashMap<&str, &DiagramAsset> = assets
        .iter()
        .map(|asset| (asset.slug.as_str(), asset))
        .collect();

    for (block_index, block) in blocks.iter().enumerate() {
        match block {
            Block::Page {
                id,
                section,
                title,
                lead,
            } => {
                docx = docx.add_paragraph(style::eyebrow(ctx, section));
                docx = docx.add_paragraph(
                    style::title(ctx, 1, title)
                        .add_bookmark_start(block_index + 1000, id)
                        .add_bookmark_end(block_index + 1000),
                );
                if !lead.is_empty() {
                    docx = docx.add_paragraph(rich_paragraph(ctx, ParagraphStyle::Body, lead));
                }
            }
            Block::Opener {
                tone,
                title,
                subtitle,
            } => docx = opener(docx, ctx, *tone, title, subtitle),
            Block::Picture {
                id,
                title,
                lead,
                note,
                slug,
            } => {
                // The title and its line of text stay with the picture, so it
                // gets what they leave of the page.
                const ABOVE_TWIPS: u32 = 1700;
                let room = ctx.usable_height_twips.saturating_sub(ABOVE_TWIPS);
                let picture = slug.as_ref().and_then(|slug| {
                    let asset = assets_by_slug.get(slug.as_ref()).or_else(|| {
                        tracing::warn!(slug = %slug, "print document references a missing diagram");
                        None
                    })?;
                    svg_run(ctx, &asset.slug, &asset.svg, &asset.title, room)
                });
                if picture.is_none() && slug.is_some() {
                    continue;
                }
                let mut heading = style::title(ctx, 2, title);
                if !id.is_empty() {
                    heading = heading
                        .add_bookmark_start(block_index + 1000, id)
                        .add_bookmark_end(block_index + 1000);
                }
                if picture.is_none() {
                    // It follows records rather than starting a page.
                    heading =
                        heading.line_spacing(LineSpacing::new().before(280).after(80).line(240));
                }
                docx = docx.add_paragraph(heading);
                if !lead.is_empty() {
                    docx = docx.add_paragraph(
                        rich_paragraph(
                            ctx,
                            ParagraphStyle::Body,
                            &[crate::report::document::normal(lead.as_ref())],
                        )
                        .keep_next(true),
                    );
                }
                if !note.is_empty() {
                    docx = docx.add_paragraph(
                        rich_paragraph(
                            ctx,
                            ParagraphStyle::Muted,
                            &[crate::report::document::normal(note.as_str())],
                        )
                        .keep_next(true),
                    );
                }
                if let Some(picture) = picture {
                    docx = docx.add_paragraph(
                        Paragraph::new()
                            .line_spacing(LineSpacing::new().before(0).after(140).line(240))
                            .add_run(picture),
                    );
                }
            }
            Block::Actions { items } => {
                docx = docx.add_table(style::actions(ctx, items, |azure_type| {
                    icon_run_sized(ctx, azure_type, 22.0)
                }));
                docx = docx.add_paragraph(style::gap());
            }
            Block::Check {
                id,
                color,
                title,
                lead,
                why_title,
                why,
                fix_title,
                steps,
                source,
            } => {
                docx = docx
                    .add_paragraph(
                        style::check_title(ctx, title, color)
                            .add_bookmark_start(block_index + 1000, id)
                            .add_bookmark_end(block_index + 1000),
                    )
                    .add_paragraph(
                        rich_paragraph(ctx, ParagraphStyle::Body, lead)
                            .line_spacing(LineSpacing::new().before(0).after(110))
                            .keep_next(true),
                    )
                    .add_table(style::advice(
                        ctx,
                        (why_title, why),
                        (fix_title, steps),
                        source.as_ref(),
                    ))
                    .add_paragraph(style::gap().keep_next(true));
            }
            Block::Contents { parts } => {
                docx = docx.add_table(style::contents(ctx, parts));
            }
            Block::Record {
                id,
                icon,
                name,
                detail,
                settings,
                wide,
            } => {
                docx = docx.add_table(style::record(
                    ctx,
                    &style::RecordContent {
                        bookmark: block_index + 1000,
                        id,
                        name,
                        detail,
                        settings,
                        wide,
                    },
                    icon_run_sized(ctx, icon, ctx.tokens.typography.base_pt * 1.4),
                ));
                docx = docx.add_paragraph(style::gap());
            }
            Block::Gallery { items } => {
                if let Some(table) = gallery(ctx, items) {
                    docx = docx.add_table(table);
                    docx = docx.add_paragraph(style::gap());
                }
            }
            Block::Figure { slug, svg, alt } => {
                if let Some(run) = svg_run(ctx, slug, svg, alt, ctx.usable_height_twips) {
                    docx = docx.add_paragraph(
                        Paragraph::new()
                            .line_spacing(LineSpacing::new().before(0).after(140).line(240))
                            .add_run(run),
                    );
                }
            }
            Block::Statistics { items } => {
                let stats: Vec<(String, String)> = items
                    .iter()
                    .map(|item| (item.value.to_string(), item.label.to_string()))
                    .collect();
                docx = docx.add_table(style::stat_table(ctx, &stats));
            }
            Block::Table {
                style: _,
                title,
                note,
                keep_together,
                columns,
                rows,
                links,
                marks,
                details,
            } => {
                let carded = ctx.tokens.layout.table == TableStyle::Card;
                if !title.is_empty() && !carded {
                    docx = docx.add_paragraph(style::sub_label(ctx, title));
                }
                docx = docx.add_table(style::data_table(
                    ctx,
                    &style::TableContent {
                        title: if carded { title } else { "" },
                        note: if carded { note } else { "" },
                        columns,
                        rows,
                        links,
                        marks,
                        details,
                        keep_together: *keep_together,
                    },
                    |azure_type| {
                        icon_run_sized(ctx, azure_type, ctx.tokens.typography.table_pt * 1.2)
                    },
                ));
                if !note.is_empty() && !carded {
                    docx = docx.add_paragraph(rich_paragraph(
                        ctx,
                        ParagraphStyle::Muted,
                        &[crate::report::document::normal(note.as_ref())],
                    ));
                }
            }
            Block::EmptyState { text } => {
                docx = docx.add_paragraph(style::empty_state(ctx, text));
            }
        }
        // Word merges adjacent tables unless a paragraph separates them.
        // Keep each website's evidence visibly distinct, as it is in the PDF.
        // A card needs that space after it whatever comes next.
        let is_table = |block: &Block<'_>| matches!(block, Block::Table { .. });
        if is_table(block)
            && blocks.get(block_index + 1).is_some_and(|next| {
                is_table(next)
                    || (ctx.tokens.layout.table == TableStyle::Card
                        && !matches!(next, Block::Page { .. } | Block::Opener { .. }))
            })
        {
            docx = docx.add_paragraph(style::gap());
        }
    }
    docx
}

/// Photographs two to a row, each over its caption.
fn gallery(ctx: &Ctx, items: &[GalleryItem<'_>]) -> Option<Table> {
    const GUTTER: u32 = 200;
    let half = ctx.usable_twips / 2;
    let widths = [half, ctx.usable_twips - half];
    let cells: Vec<TableCell> = items
        .iter()
        .filter_map(|item| {
            let decoded = image::load_from_memory(item.png)
                .map_err(|error| tracing::warn!(%error, "skipping corrupt website image"))
                .ok()?;
            let width = twips_to_emu(half - GUTTER);
            let height = (f64::from(width) * f64::from(decoded.height())
                / f64::from(decoded.width()))
            .round() as u32;
            let small = |text: &str, color: &str| {
                Run::new()
                    .add_text(style::wrappable(text))
                    .size(half_points(8.0))
                    .color(hex(color))
                    .fonts(ctx.sans())
            };
            let palette = &ctx.tokens.palette;
            Some(
                TableCell::new()
                    .width(half as usize, WidthType::Dxa)
                    .add_paragraph(
                        Paragraph::new()
                            .keep_next(true)
                            .add_run(Run::new().add_image(Pic::new(item.png).size(width, height))),
                    )
                    .add_paragraph(
                        Paragraph::new()
                            .line_spacing(LineSpacing::new().before(40).after(160))
                            .add_run(small(&item.caption, &palette.ink).bold())
                            .add_run(small("", &palette.ink).add_break(BreakType::TextWrapping))
                            .add_run(small(&item.detail, &palette.muted)),
                    ),
            )
        })
        .collect();
    if cells.is_empty() {
        return None;
    }
    let mut rows = Vec::new();
    let mut cells = cells.into_iter();
    while let Some(first) = cells.next() {
        let second = cells.next().unwrap_or_else(|| {
            TableCell::new()
                .width(widths[1] as usize, WidthType::Dxa)
                .add_paragraph(Paragraph::new())
        });
        rows.push(TableRow::new(vec![first, second]).cant_split());
    }
    Some(
        Table::new(rows)
            .layout(TableLayoutType::Fixed)
            .width(ctx.usable_twips as usize, WidthType::Dxa)
            .set_grid(widths.iter().map(|width| *width as usize).collect())
            .set_borders(TableBorders::with_empty())
            .margins(TableCellMargins::new().margin(0, 0, 0, 0)),
    )
}

fn rich_paragraph(ctx: &Ctx, paragraph_style: ParagraphStyle, runs: &[TextRun<'_>]) -> Paragraph {
    let size = match paragraph_style {
        ParagraphStyle::Body => ctx.tokens.typography.base_pt,
        ParagraphStyle::Muted => ctx.tokens.typography.small_pt,
    };
    let after = match paragraph_style {
        ParagraphStyle::Body => 180,
        ParagraphStyle::Muted => 140,
    };
    let mut paragraph = Paragraph::new().line_spacing(
        LineSpacing::new()
            // Word's automatic multiplier includes the font's extra leading.
            // Use the theme's point-based baseline distance, allowing Word to
            // expand a line for taller glyphs rather than clipping them.
            .line_rule(LineSpacingType::AtLeast)
            .line((size * ctx.tokens.typography.line_height * 20.0).round() as i32)
            .after(after),
    );
    for text_run in runs {
        let mut run = Run::new()
            .add_text(if text_run.style == TextStyle::Mono {
                style::wrappable(&text_run.text)
            } else {
                text_run.text.to_string()
            })
            .size(half_points(size))
            .color(hex(match paragraph_style {
                ParagraphStyle::Body => &ctx.tokens.palette.ink,
                ParagraphStyle::Muted => &ctx.tokens.palette.muted,
            }));
        run = match text_run.style {
            TextStyle::Normal => run.fonts(ctx.sans()),
            TextStyle::Strong => run.bold().fonts(ctx.sans()),
            TextStyle::Mono => run.fonts(ctx.mono()),
        };
        paragraph = paragraph.add_run(run);
    }
    paragraph
}

fn logo_picture(branding: &BrandingContext, ctx: &Ctx) -> Option<Run> {
    let logo = branding.logo.as_ref()?;
    let png = if logo.extension == "svg" {
        let svg = std::str::from_utf8(&logo.bytes).ok()?;
        crate::diagram::png::from_svg(svg, crate::diagram::png::DEFAULT_SCALE)
            .map_err(|error| tracing::warn!(%error, "skipping unrenderable branding logo"))
            .ok()?
    } else {
        logo.bytes.clone()
    };
    let decoded = image::load_from_memory(&png)
        .map_err(|error| tracing::warn!(%error, "skipping undecodable branding logo"))
        .ok()?;
    let (width, height) = image::GenericImageView::dimensions(&decoded);
    if width == 0 || height == 0 {
        return None;
    }
    let max_width_emu = twips_to_emu(ctx.usable_twips / 3);
    let max_height_emu = twips_to_emu(1134);
    let scale = f64::min(
        f64::from(max_width_emu) / f64::from(width),
        f64::from(max_height_emu) / f64::from(height),
    );
    let emu = |value: u32| (f64::from(value) * scale).round().max(1.0) as u32;
    Some(Run::new().add_image(Pic::new(&png).size(emu(width), emu(height))))
}

fn product_mark_picture(ctx: &Ctx, cover: &Cover<'_>, on_dark: bool) -> Option<Run> {
    if !cover.product_mark {
        return None;
    }
    let svg = if on_dark {
        mark::on_dark_svg()
    } else {
        mark::primary_svg()
    };
    let svg = std::str::from_utf8(svg).ok()?;
    // LibreOffice loses subsequent cover text after a transparent image inside
    // an exactly sized, filled table cell. Give the dark-cover variant an
    // opaque matte matching the cell; the light covers can retain transparency.
    // Over cover artwork the cell is unfilled, and a flat matte would show as
    // a box on the artwork, so the mark keeps its transparency there.
    let dark_svg = (on_dark && ctx.art().is_none())
        .then(|| svg_on_background(svg, &hex(&ctx.tokens.palette.band)));
    let png = if let Some(dark_svg) = dark_svg {
        crate::diagram::png::from_svg(&dark_svg?, 0.25)
    } else {
        crate::diagram::png::from_svg_transparent(svg, 0.25)
    }
    .map_err(|error| tracing::warn!(%error, "skipping unrenderable azdocs product mark"))
    .ok()?;
    image::load_from_memory(&png)
        .map_err(|error| tracing::warn!(%error, "skipping undecodable azdocs product mark"))
        .ok()?;
    let side = pt_to_emu(48.0);
    Some(Run::new().add_image(Pic::new(&png).size(side, side)))
}

fn svg_on_background(svg: &str, fill: &str) -> Option<String> {
    let svg_start = svg.find("<svg")?;
    let tag_end = svg_start + svg[svg_start..].find('>')? + 1;
    let (head, tail) = svg.split_at(tag_end);
    Some(format!(
        "{head}<rect width=\"100%\" height=\"100%\" fill=\"#{fill}\"/>{tail}"
    ))
}

/// An Azure icon on whatever it stands on, `points` high.
fn icon_run_sized(_ctx: &Ctx, azure_type: &str, points: f32) -> Option<Run> {
    let svg = String::from_utf8(crate::diagram::icons::svg_bytes(azure_type)).ok()?;
    let png =
        crate::diagram::png::from_svg_transparent(&svg, crate::diagram::png::DEFAULT_SCALE).ok()?;
    image::load_from_memory(&png).ok()?;
    let side = pt_to_emu(points);
    Some(Run::new().add_image(Pic::new(&png).size(side, side)))
}

/// A drawing as wide as the text column, or narrower when it would otherwise
/// be taller than `room`.
fn svg_run(ctx: &Ctx, slug: &str, svg: &str, _alt: &str, room: u32) -> Option<Run> {
    let png = crate::diagram::png::from_svg(svg, crate::diagram::png::DEFAULT_SCALE)
        .map_err(|error| tracing::warn!(%slug, %error, "skipping unrenderable drawing"))
        .ok()?;
    let decoded = image::load_from_memory(&png).ok()?;
    let (width, height) = image::GenericImageView::dimensions(&decoded);
    if width == 0 || height == 0 {
        return None;
    }
    let (width, height) = (f64::from(width), f64::from(height));
    let scale = (f64::from(twips_to_emu(ctx.usable_twips)) / width)
        .min(f64::from(twips_to_emu(room)) / height);
    Some(Run::new().add_image(Pic::new(&png).size(
        (width * scale).round() as u32,
        (height * scale).round() as u32,
    )))
}
