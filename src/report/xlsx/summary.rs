//! The first sheet: headline figures, native charts of the comparisons the
//! reports draw, and a way to every other sheet. The charts read a sheet of
//! their own at the back, so anyone can copy or change them.

use rust_xlsxwriter::{
    Chart, ChartDataLabel, ChartDataLabelPosition, ChartFont, ChartFormat, ChartLayout,
    ChartLegendPosition, ChartLine, ChartPoint, ChartSolidFill, ChartType, Format, FormatAlign,
    FormatBorder, Image, ObjectMovement, Shape, ShapeFont, ShapeFormat, ShapeText,
    ShapeTextVerticalAlignment, Url, Worksheet, XlsxError,
};

use super::book::{Book, Column, LEFT, Part, Value, color, sheet_link};
use crate::diagram::png;
use crate::diagram::svg::escape;
use crate::labels::{Labels, fill};
use crate::model::thousands;
use crate::report::ReportContext;
use crate::report::branding::BrandingContext;
use crate::report::dashboard::{Amount, COLUMNS, Dashboard, Form, Plot, Section};
use crate::report::fonts::{Weight, cut, text_width};
use crate::report::theme::color::Rgb;
use crate::report::theme::{ThemeTokens, Tone};

/// One headline figure, and the space to the next, in pixels.
const CARD: u32 = 160;
const GAP: u32 = 16;
const MARGIN: u32 = 19;
const INNER: u32 = COLUMNS as u32 * CARD + (COLUMNS as u32 - 1) * GAP;
const WIDTH: u32 = INNER + 2 * MARGIN;
const HERO_ROWS: [u32; 5] = [30, 24, 48, 26, 40];
const CHART: u32 = 262;
const GAUGE: u32 = 176;
/// A chart's own margin.
const INSET: f64 = 16.0;
/// Under a chart's title.
const HEAD: f64 = 46.0;
/// Excel draws a 9 point letter this many pixels tall.
const LABEL: f64 = 12.0;

/// Where a plot's figures are on the chart data sheet.
struct Source {
    sheet: String,
    first: u32,
    last: u32,
}

/// The column a headline figure starts in, and a run of them ends in.
fn card_column(card: u16) -> u16 {
    LEFT + 2 * card
}

fn across(cards: u16) -> u32 {
    u32::from(cards) * CARD + u32::from(cards.saturating_sub(1)) * GAP
}

/// Write the sheet that the charts read, then the charts and everything
/// around them on the first sheet.
pub(super) fn write(
    book: &mut Book,
    report: &ReportContext,
    branding: &BrandingContext,
    dashboard: &Dashboard,
) -> anyhow::Result<()> {
    let labels = &branding.labels;
    let sources = data_sheet(book, dashboard, labels)?;
    let tokens = &branding.tokens;
    let entries = std::mem::take(&mut book.entries);
    let looks = Looks::new(tokens, &book.styles.base, &labels.report.xlsx.time_format);
    let sheet = book.workbook.worksheet_from_index(0)?;
    sheet
        .set_screen_gridlines(false)
        .set_paper_size(9)
        .set_print_fit_to_pages(1, 0)
        .set_footer("&L&8&A&R&8&P / &N");
    sheet.set_active(true);
    sheet.set_column_width_pixels(0, MARGIN)?;
    for card in 0..COLUMNS {
        sheet.set_column_width_pixels(card_column(card), CARD)?;
        if card + 1 < COLUMNS {
            sheet.set_column_width_pixels(card_column(card) + 1, GAP)?;
        }
    }
    sheet.set_column_width_pixels(card_column(COLUMNS - 1) + 1, MARGIN)?;

    let mut summary = Summary {
        sheet,
        looks: &looks,
        tokens,
        labels,
        row: 0,
    };
    summary.hero(branding, dashboard)?;
    let ways = summary.row;
    summary.row += 2;
    summary.measures(dashboard)?;
    let mut sources = sources.into_iter();
    for section in &dashboard.sections {
        summary.section(section, &mut sources)?;
    }
    let contents = summary.contents(&entries)?;
    summary.about(report, &branding.footer)?;
    summary.ways(ways, &entries, contents)?;
    book.entries = entries;
    Ok(())
}

/// Every chart's figures, a table each, in the order they are drawn.
fn data_sheet(
    book: &mut Book,
    dashboard: &Dashboard,
    labels: &Labels,
) -> Result<Vec<Source>, XlsxError> {
    let words = &labels.report.xlsx;
    let columns = &labels.common.columns;
    let mut page = book.page(
        &words.sheet_data,
        &words.sheet_data,
        &words.lead_data,
        Part::Evidence,
    )?;
    let sheet = page.sheet.name();
    let mut sources = Vec::new();
    let plots = dashboard
        .sections
        .iter()
        .flat_map(|section| section.rows.iter().flatten());
    for (_, plot) in plots {
        let named = |title: &str| Column::new(title, 36.0);
        let (heads, rows): (Vec<Column>, Vec<Vec<Value>>) = match &plot.form {
            Form::Parts(parts) => (
                vec![
                    named(&columns.name),
                    Column::figures(&columns.count, 14.0),
                    Column::new(&words.chart_label, 24.0),
                ],
                parts
                    .iter()
                    .map(|part| {
                        vec![
                            Value::text(&part.name),
                            Value::count(part.count),
                            Value::text(labelled(&part.name, part.count)),
                        ]
                    })
                    .collect(),
            ),
            Form::Bars(parts) => (
                vec![named(&columns.name), Column::figures(&columns.count, 14.0)],
                parts
                    .iter()
                    .map(|part| vec![Value::text(&part.name), Value::count(part.count)])
                    .collect(),
            ),
            Form::Stacks { names, series } => (
                std::iter::once(named(&words.chart_label))
                    .chain(series.iter().map(|s| Column::figures(&s.name, 14.0)))
                    .collect(),
                names
                    .iter()
                    .enumerate()
                    .map(|(row, name)| {
                        let total = series.iter().map(|s| s.counts[row]).sum();
                        std::iter::once(Value::text(labelled(name, total)))
                            .chain(series.iter().map(|s| Value::count(s.counts[row])))
                            .collect()
                    })
                    .collect(),
            ),
            Form::Gauge { share, .. } => (
                vec![named(&columns.name), Column::figures(&columns.share, 14.0)],
                vec![
                    vec![Value::text(&words.gauge_reached), Value::Share(*share)],
                    vec![Value::text(&words.gauge_left), Value::Share(1.0 - share)],
                ],
            ),
        };
        page.section(&plot.title, "", 3)?;
        // A plot always has a row, or it would not have been drawn.
        let (first, last) = page
            .table(None, &heads, &rows)?
            .unwrap_or((page.row, page.row));
        sources.push(Source {
            sheet: sheet.clone(),
            first,
            last,
        });
    }
    page.finish()?;
    Ok(sources)
}

fn labelled(name: &str, count: usize) -> String {
    format!("{name}  ·  {}", thousands(count))
}

struct Looks {
    way: Format,
    value: Format,
    alarm: Format,
    share: Format,
    label: Format,
    pad: Format,
    heading: Format,
    lead: Format,
    row: Format,
    row_link: Format,
    row_muted: Format,
    row_number: Format,
    row_time: Format,
    band: Format,
    band_title: Format,
}

impl Looks {
    fn new(tokens: &ThemeTokens, base: &Format, time: &str) -> Self {
        let palette = &tokens.palette;
        let card = base.clone().set_background_color(color(&palette.card));
        let value = card
            .clone()
            .set_bold()
            .set_font_size(26)
            .set_align(FormatAlign::Left)
            .set_indent(1)
            .set_num_format("#,##0");
        let row = base
            .clone()
            .set_border_bottom(FormatBorder::Thin)
            .set_border_bottom_color(color(&palette.rule));
        let link = color(&palette.accent);
        // What shows where a program drops the picture over these cells.
        let cover = &palette.covers.full.top;
        let on_cover = Rgb::parse(cover)
            .map_or_else(|| "#ffffff".to_owned(), |top| top.readable_on().to_hex());
        let band = base
            .clone()
            .set_background_color(color(cover))
            .set_font_color(color(&on_cover));
        Self {
            way: base
                .clone()
                .set_bold()
                .set_font_color(link)
                .set_align(FormatAlign::Center)
                .set_border(FormatBorder::Thin)
                .set_border_color(color(&palette.rule)),
            alarm: value
                .clone()
                .set_font_color(color(&palette.severity.high.text)),
            share: value.clone().set_num_format("[=0]0%;[<0.005]\"<1%\";0%"),
            value,
            label: card
                .clone()
                .set_font_color(color(&palette.muted))
                .set_align(FormatAlign::Top)
                .set_indent(1),
            pad: card,
            heading: base.clone().set_bold().set_font_size(16),
            lead: base.clone().set_font_color(color(&palette.muted)),
            row_time: row
                .clone()
                .set_align(FormatAlign::Left)
                .set_num_format(time),
            row_link: row.clone().set_font_color(link).set_bold(),
            row_muted: row.clone().set_font_color(color(&palette.muted)),
            row_number: row
                .clone()
                .set_align(FormatAlign::Right)
                .set_num_format("#,##0"),
            row,
            band_title: band.clone().set_bold().set_font_size(24),
            band,
        }
    }
}

struct Summary<'s> {
    sheet: &'s mut Worksheet,
    looks: &'s Looks,
    tokens: &'s ThemeTokens,
    labels: &'s Labels,
    row: u32,
}

impl Summary<'_> {
    fn height(&mut self, pixels: u32) -> Result<(), XlsxError> {
        self.sheet.set_row_height_pixels(self.row, pixels)?;
        Ok(())
    }

    /// The theme's artwork with the title on it. The same words are in the
    /// cells underneath, for a screen reader, a search and a program that
    /// leaves pictures out.
    fn hero(&mut self, branding: &BrandingContext, dashboard: &Dashboard) -> anyhow::Result<()> {
        let last = card_column(COLUMNS - 1) + 1;
        let above = if branding.company.is_empty() {
            dashboard.dated.clone()
        } else {
            format!("{}  ·  {}", branding.company, dashboard.dated)
        };
        for (row, pixels) in HERO_ROWS.into_iter().enumerate() {
            self.sheet.set_row_height_pixels(row as u32, pixels)?;
            // Short of the picture's edges, where a program that rounds sizes
            // would show a line of it.
            if row + 1 < HERO_ROWS.len() {
                for column in 0..last {
                    self.sheet
                        .write_blank(row as u32, column, &self.looks.band)?;
                }
            }
        }
        for (row, words, format) in [
            (1, above.as_str(), &self.looks.band),
            (2, &branding.title, &self.looks.band_title),
            (3, &dashboard.subtitle, &self.looks.band),
        ] {
            self.sheet.write_with_format(row, LEFT, words, format)?;
        }
        let height: u32 = HERO_ROWS.iter().sum();
        let svg = hero_svg(
            self.tokens,
            height,
            &above,
            &branding.title,
            &dashboard.subtitle,
        );
        let picture = Image::new_from_buffer(&png::from_svg(&svg, 2.0)?)?
            .set_scale_to_size(WIDTH, height, false)
            .set_decorative(true)
            .set_object_movement(ObjectMovement::MoveAndSizeWithCells);
        self.sheet.insert_image(0, 0, &picture)?;
        self.row = HERO_ROWS.len() as u32;
        self.height(14)?;
        self.row += 1;
        Ok(())
    }

    /// Links to the sheets people want first, and to the list of all of them.
    fn ways(
        &mut self,
        row: u32,
        entries: &[super::book::Entry],
        contents: u32,
    ) -> Result<(), XlsxError> {
        self.sheet.set_row_height_pixels(row, 28)?;
        self.sheet.set_row_height_pixels(row + 1, 14)?;
        let main = entries.iter().take(usize::from(COLUMNS) - 1);
        for (card, entry) in main.enumerate() {
            self.sheet.write_url_with_format(
                row,
                card_column(card as u16),
                Url::new(sheet_link(&entry.sheet)).set_text(&entry.sheet),
                &self.looks.way,
            )?;
        }
        let here = self.sheet.name().replace('\'', "''");
        self.sheet.write_url_with_format(
            row,
            card_column(COLUMNS - 1),
            Url::new(format!("internal:'{here}'!B{}", contents + 1))
                .set_text(&self.labels.report.xlsx.contents),
            &self.looks.way,
        )?;
        Ok(())
    }

    fn measures(&mut self, dashboard: &Dashboard) -> Result<(), XlsxError> {
        for pixels in [10, 42, 24, 8] {
            self.height(pixels)?;
            for card in 0..COLUMNS {
                self.sheet
                    .write_blank(self.row, card_column(card), &self.looks.pad)?;
            }
            self.row += 1;
        }
        let value = self.row - 3;
        for (card, measure) in dashboard.measures.iter().enumerate() {
            let column = card_column(card as u16);
            match measure.value {
                Amount::Count(count) => self.sheet.write_number_with_format(
                    value,
                    column,
                    count as f64,
                    if measure.alarming {
                        &self.looks.alarm
                    } else {
                        &self.looks.value
                    },
                )?,
                Amount::Share(share) => {
                    self.sheet
                        .write_number_with_format(value, column, share, &self.looks.share)?
                }
            };
            self.sheet
                .write_with_format(value + 1, column, &measure.label, &self.looks.label)?;
        }
        Ok(())
    }

    fn heading(&mut self, title: &str, lead: &str) -> Result<(), XlsxError> {
        self.height(24)?;
        self.row += 1;
        self.height(30)?;
        self.sheet
            .write_with_format(self.row, LEFT, title, &self.looks.heading)?;
        self.row += 1;
        if !lead.is_empty() {
            self.height(20)?;
            self.sheet
                .write_with_format(self.row, LEFT, lead, &self.looks.lead)?;
            self.row += 1;
        }
        self.height(8)?;
        self.row += 1;
        Ok(())
    }

    fn section(
        &mut self,
        section: &Section,
        sources: &mut impl Iterator<Item = Source>,
    ) -> Result<(), XlsxError> {
        self.heading(&section.title, &section.lead)?;
        for row in &section.rows {
            let gauges = row
                .iter()
                .all(|(_, plot)| matches!(plot.form, Form::Gauge { .. }));
            let height = if gauges { GAUGE } else { CHART };
            // One tall row holds the charts, so nothing can slip between them.
            self.height(height)?;
            let mut card = 0;
            for ((cards, plot), source) in row.iter().zip(&mut *sources) {
                self.plot(plot, &source, card, across(*cards), height)?;
                card += cards;
            }
            self.row += 1;
            self.height(GAP)?;
            self.row += 1;
        }
        Ok(())
    }

    fn plot(
        &mut self,
        plot: &Plot,
        source: &Source,
        card: u16,
        width: u32,
        height: u32,
    ) -> Result<(), XlsxError> {
        let draw = Draw {
            tokens: self.tokens,
            source,
            width: f64::from(width),
            height: f64::from(height),
        };
        let mut chart = match &plot.form {
            Form::Parts(parts) => draw.parts(parts),
            Form::Bars(parts) => draw.bars(parts),
            Form::Stacks { names, series } => draw.stacks(names, series),
            Form::Gauge { .. } => draw.gauge(),
        };
        draw.frame(&mut chart, &plot.title);
        chart
            .set_width(width)
            .set_height(height)
            .set_alt_text(described(plot))
            .set_object_movement(ObjectMovement::MoveButDontSizeWithCells);
        let column = card_column(card);
        self.sheet.insert_chart(self.row, column, &chart)?;
        if let Form::Gauge { share, detail } = &plot.form {
            let left = INSET as u32 + RING as u32 + 22;
            for (words, size, bold, top, tall) in [
                (percent(*share), 26.0, true, 66, 40),
                (detail.clone(), 10.0, false, 106, 26),
            ] {
                let ink = if bold {
                    &self.tokens.palette.ink
                } else {
                    &self.tokens.palette.muted
                };
                let mut font = ShapeFont::new()
                    .set_name(&self.tokens.typography.docx_sans)
                    .set_size(size)
                    .set_color(color(ink));
                if bold {
                    font = font.set_bold();
                }
                let text = Shape::textbox()
                    .set_text(words)
                    .set_font(&font)
                    .set_text_options(
                        &ShapeText::new()
                            .set_vertical_alignment(ShapeTextVerticalAlignment::Middle),
                    )
                    .set_format(&ShapeFormat::new().set_no_fill().set_no_line())
                    .set_width(width - left - 8)
                    .set_height(tall)
                    .set_object_movement(ObjectMovement::MoveButDontSizeWithCells);
                self.sheet
                    .insert_shape_with_offset(self.row, column, &text, left, top)?;
            }
        }
        Ok(())
    }

    /// Every sheet with what it holds. Returns the row its heading is on.
    fn contents(&mut self, entries: &[super::book::Entry]) -> Result<u32, XlsxError> {
        let words = &self.labels.report.xlsx;
        let top = self.row + 1;
        self.heading(&words.contents, "")?;
        let (notes, rows) = (card_column(2), card_column(COLUMNS - 1));
        for entry in entries {
            self.height(24)?;
            for column in LEFT..=rows {
                self.sheet.write_blank(self.row, column, &self.looks.row)?;
            }
            self.sheet.merge_range(
                self.row,
                LEFT,
                self.row,
                notes - 2,
                "",
                &self.looks.row_link,
            )?;
            self.sheet.write_url_with_format(
                self.row,
                LEFT,
                Url::new(sheet_link(&entry.sheet)).set_text(&entry.sheet),
                &self.looks.row_link,
            )?;
            self.sheet.merge_range(
                self.row,
                notes,
                self.row,
                rows - 2,
                &entry.note,
                &self.looks.row_muted,
            )?;
            let count = fill(
                words.rows.pick(entry.rows),
                &[("count", &thousands(entry.rows))],
            );
            self.sheet
                .write_with_format(self.row, rows, count, &self.looks.row_number)?;
            self.row += 1;
        }
        Ok(top)
    }

    fn about(&mut self, report: &ReportContext, footer: &str) -> Result<(), XlsxError> {
        let cover = &self.labels.common.cover;
        self.heading(&self.labels.report.xlsx.about, "")?;
        let notes = report.notes.clone().unwrap_or_default();
        for (label, value) in [
            (&cover.collected, &report.created_at),
            (&cover.status, &report.status),
            (&cover.tenant, &report.tenant_id),
            (&cover.snapshot, &report.snapshot_id),
            (&cover.notes, &notes),
        ] {
            if value.is_empty() {
                continue;
            }
            self.height(22)?;
            for column in LEFT..=card_column(COLUMNS - 1) {
                self.sheet.write_blank(self.row, column, &self.looks.row)?;
            }
            self.sheet
                .write_with_format(self.row, LEFT, label, &self.looks.row_muted)?;
            match Value::time(value) {
                Value::Time(time) => self.sheet.write_datetime_with_format(
                    self.row,
                    card_column(1),
                    time,
                    &self.looks.row_time,
                )?,
                _ => self.sheet.write_with_format(
                    self.row,
                    card_column(1),
                    super::book::cell_text(value).as_ref(),
                    &self.looks.row,
                )?,
            };
            self.row += 1;
        }
        if !footer.is_empty() {
            self.sheet
                .write_with_format(self.row + 1, LEFT, footer, &self.looks.lead)?;
        }
        Ok(())
    }
}

fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

/// A chart's words, for a reader who cannot see it.
fn described(plot: &Plot) -> String {
    /// Excel keeps no more than this.
    const MOST: usize = 250;
    let figures: Vec<String> = match &plot.form {
        Form::Parts(parts) | Form::Bars(parts) => parts
            .iter()
            .map(|part| format!("{} {}", part.name, thousands(part.count)))
            .collect(),
        Form::Stacks { names, series } => names
            .iter()
            .enumerate()
            .map(|(row, name)| {
                let total: usize = series.iter().map(|s| s.counts[row]).sum();
                format!("{name} {}", thousands(total))
            })
            .collect(),
        Form::Gauge { share, detail } => vec![percent(*share), detail.clone()],
    };
    let words = format!("{}: {}", plot.title, figures.join(", "));
    crate::model::truncate(&words, MOST)
}

/// Pixels across a gauge's ring.
const RING: f64 = 112.0;

/// One chart, styled from the theme. Positions are in pixels.
struct Draw<'d> {
    tokens: &'d ThemeTokens,
    source: &'d Source,
    width: f64,
    height: f64,
}

impl Draw<'_> {
    fn font(&self, size: f64, ink: &str) -> ChartFont {
        let mut font = ChartFont::new();
        font.set_name(&self.tokens.typography.docx_sans)
            .set_size(size)
            .set_color(color(ink))
            .unset_bold();
        font
    }

    fn filled(&self, hex: &str) -> ChartFormat {
        let mut format = ChartFormat::new();
        format
            .set_solid_fill(ChartSolidFill::new().set_color(color(hex)))
            .set_no_border();
        format
    }

    /// A part of something, with a thin line of paper around it.
    fn piece(&self, hex: &str) -> ChartFormat {
        let mut format = ChartFormat::new();
        format
            .set_solid_fill(ChartSolidFill::new().set_color(color(hex)))
            .set_border(
                ChartLine::new()
                    .set_color(color(&self.tokens.palette.card))
                    .set_width(1.25),
            );
        format
    }

    fn layout(&self, left: f64, top: f64, width: f64, height: f64) -> ChartLayout {
        ChartLayout::new()
            .set_offset(left / self.width, top / self.height)
            .set_dimensions(
                (width / self.width).clamp(0.01, 1.0),
                (height / self.height).clamp(0.01, 1.0),
            )
    }

    fn range(&self, column: u16) -> (&str, u32, u16, u32, u16) {
        let Source { sheet, first, last } = self.source;
        (sheet, *first, LEFT + column, *last, LEFT + column)
    }

    /// What every chart has: a panel, and its title at the top left.
    fn frame(&self, chart: &mut Chart, title: &str) {
        let palette = &self.tokens.palette;
        chart
            .chart_area()
            .set_format(&mut self.filled(&palette.card));
        chart
            .plot_area()
            .set_format(ChartFormat::new().set_no_fill().set_no_line());
        let mut font = self.font(11.0, &palette.ink);
        font.set_bold();
        chart
            .title()
            .set_name(title)
            .set_font(&font)
            .set_overlay(true)
            .set_layout(&ChartLayout::new().set_offset(INSET / self.width, 13.0 / self.height));
    }

    fn parts(&self, parts: &[crate::report::dashboard::Part]) -> Chart {
        let ring = (self.height - HEAD - INSET).min(self.width * 0.46);
        let top = HEAD + (self.height - HEAD - INSET - ring) / 2.0;
        let points: Vec<ChartPoint> = parts
            .iter()
            .map(|part| ChartPoint::new().set_format(&mut self.piece(&part.color)))
            .collect();
        let mut chart = Chart::new(ChartType::Doughnut);
        chart
            .add_series()
            .set_categories(self.range(2))
            .set_values(self.range(1))
            .set_points(&points);
        chart.set_hole_size(64);
        chart
            .plot_area()
            .set_layout(&self.layout(INSET, top, ring, ring));
        let left = INSET + ring + 18.0;
        let tall = (parts.len() as f64 * 22.0).min(self.height - HEAD - INSET);
        chart
            .legend()
            .set_position(ChartLegendPosition::Right)
            .set_font(&self.font(9.0, &self.tokens.palette.ink))
            .set_layout(&self.layout(
                left,
                HEAD + (self.height - HEAD - INSET - tall) / 2.0,
                self.width - left - 6.0,
                tall,
            ));
        chart
    }

    /// How far in the bars start, to leave room for the longest name.
    fn names<'n>(&self, names: impl Iterator<Item = &'n str>) -> f64 {
        let longest = names
            .map(|name| text_width(name, LABEL, Weight::Regular))
            .fold(0.0, f64::max);
        INSET + (longest + 10.0).min(self.width * 0.5)
    }

    /// Names down the left in the order given, and no scale: each bar has its
    /// figure.
    fn rows(&self, chart: &mut Chart, left: f64, right: f64, bottom: f64) {
        // The library names axes by where they are: the names go up the side.
        chart
            .y_axis()
            .set_reverse()
            .set_font(&self.font(9.0, &self.tokens.palette.ink))
            .set_format(ChartFormat::new().set_no_line().set_no_fill())
            .set_major_gridlines(false);
        chart.x_axis().set_hidden(true).set_major_gridlines(false);
        chart.plot_area().set_layout(&self.layout(
            left,
            HEAD,
            self.width - left - right,
            self.height - HEAD - bottom,
        ));
    }

    fn bars(&self, parts: &[crate::report::dashboard::Part]) -> Chart {
        let mut chart = Chart::new(ChartType::Bar);
        let points: Vec<ChartPoint> = parts
            .iter()
            .map(|part| ChartPoint::new().set_format(&mut self.filled(&part.color)))
            .collect();
        let first = parts
            .first()
            .map_or(self.tokens.palette.bar.as_str(), |part| &part.color);
        let mut label = ChartDataLabel::new();
        label
            .show_value()
            .set_position(ChartDataLabelPosition::OutsideEnd)
            .set_num_format("#,##0")
            .set_font(&self.font(9.0, &self.tokens.palette.muted));
        let series = chart
            .add_series()
            .set_categories(self.range(0))
            .set_values(self.range(1))
            .set_format(&mut self.filled(first))
            .set_gap(44)
            .set_data_label(&label);
        if parts.iter().any(|part| part.color != first) {
            series.set_points(&points);
        }
        chart.legend().set_hidden();
        let left = self.names(parts.iter().map(|part| part.name.as_str()));
        self.rows(&mut chart, left, 44.0, INSET);
        chart
    }

    fn stacks(&self, names: &[String], series: &[crate::report::dashboard::Series]) -> Chart {
        let mut chart = Chart::new(ChartType::BarStacked);
        // Each series is called what its column in the table is.
        for (index, each) in series.iter().enumerate() {
            chart
                .add_series()
                .set_name((
                    self.source.sheet.as_str(),
                    self.source.first - 1,
                    LEFT + index as u16 + 1,
                ))
                .set_categories(self.range(0))
                .set_values(self.range(index as u16 + 1))
                .set_format(&mut self.piece(&each.color))
                .set_gap(44)
                .set_overlap(100);
        }
        // Two rows of names in a narrow panel, one in a wide one.
        let needed: f64 = series
            .iter()
            .map(|s| 26.0 + text_width(&s.name, LABEL, Weight::Regular))
            .sum();
        let legend = 18.0 * (needed / (self.width - 2.0 * INSET)).ceil().clamp(1.0, 3.0);
        chart
            .legend()
            .set_position(ChartLegendPosition::Bottom)
            .set_font(&self.font(8.5, &self.tokens.palette.muted))
            .set_layout(&self.layout(
                INSET - 6.0,
                self.height - legend - 10.0,
                self.width - 2.0 * INSET + 12.0,
                legend,
            ));
        let rows: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(row, name)| labelled(name, series.iter().map(|s| s.counts[row]).sum()))
            .collect();
        let left = self.names(rows.iter().map(String::as_str));
        self.rows(&mut chart, left, INSET, legend + 18.0);
        chart
    }

    fn gauge(&self) -> Chart {
        let palette = &self.tokens.palette;
        let mut chart = Chart::new(ChartType::Doughnut);
        chart
            .add_series()
            .set_categories(self.range(0))
            .set_values(self.range(1))
            .set_points(&[
                ChartPoint::new().set_format(&mut self.filled(&palette.bar)),
                ChartPoint::new().set_format(&mut self.filled(&palette.bar_track)),
            ]);
        chart.set_hole_size(74);
        chart.legend().set_hidden();
        chart
            .plot_area()
            .set_layout(&self.layout(INSET, HEAD + 1.0, RING, RING));
        chart
    }
}

/// The band across the top as a picture, so it has the reports' own type.
fn hero_svg(tokens: &ThemeTokens, height: u32, above: &str, title: &str, subtitle: &str) -> String {
    let cover = &tokens.palette.covers.full.top;
    let on = Rgb::parse(cover).map_or_else(
        || "#ffffff".to_owned(),
        |cover| cover.readable_on().to_hex(),
    );
    let art = tokens.slide_art.get(&Tone::Full).map_or_else(
        || {
            format!(
                r#"<rect width="{WIDTH}" height="{height}" fill="{}"/>"#,
                escape(cover)
            )
        },
        |art| {
            art.replacen(r#"width="1600""#, &format!(r#"width="{WIDTH}""#), 1)
                .replacen(
                    r#"height="900""#,
                    &format!(r#"height="{height}" preserveAspectRatio="xMidYMin slice""#),
                    1,
                )
        },
    );
    let room = f64::from(INNER) * 0.6;
    let mut words = String::new();
    for (text, size, weight, face, y, opacity) in [
        (above, 12.0, 600, Weight::SemiBold, 47.0, 0.8),
        (title, 34.0, 800, Weight::Bold, 88.0, 1.0),
        (subtitle, 14.0, 400, Weight::Regular, 116.0, 0.9),
    ] {
        let needed = text_width(text, size, face);
        let size = size * (room / needed.max(1.0)).clamp(0.6, 1.0);
        let text = cut(text, size, face, room);
        words.push_str(&format!(
            r#"<text x="{MARGIN}" y="{y}" font-size="{size:.1}" font-weight="{weight}" fill="{on}" fill-opacity="{opacity}">{}</text>"#,
            escape(&text)
        ));
    }
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" width="{WIDTH}" height="{height}" font-family="Inter, Arial, sans-serif">{art}{words}</svg>"#
    )
}
