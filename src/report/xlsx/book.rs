//! What every sheet of the workbook shares: its styles, the heading at its
//! top, and tables that Excel can sort, filter and refer to by name.

use std::borrow::Cow;

use rust_xlsxwriter::{
    Color, ConditionalFormat2ColorScale, ConditionalFormatDataBar, ConditionalFormatFormula,
    ConditionalFormatType, Format, FormatAlign, FormatBorder, IgnoreError, Table, TableColumn, Url,
    Workbook, Worksheet, XlsxError,
};

use crate::labels::{Plural, XlsxLabels, fill};
use crate::model::thousands;
use crate::report::theme::color::Rgb;
use crate::report::theme::{TableStyle, ThemeTokens};

/// Excel refuses any cell text past this many characters, and
/// `rust_xlsxwriter` fails the whole save rather than the one cell. Query
/// rows carry JSON bags and policy definitions that can run far past it, so
/// every data-driven string goes through [`cell_text`] before it is written.
const EXCEL_CELL_LIMIT: usize = 32_767;

/// A sheet holds 65,530 links at most. The rest of a longer list is plain text.
const MOST_LINKS: usize = 65_000;
/// Longer addresses are refused, and refused links fail the save.
const LONGEST_LINK: usize = 2_000;

/// Column A is a margin, so nothing touches the edge of the window.
pub(super) const LEFT: u16 = 1;
/// The way back, the title, the sentence and the space under them.
pub(super) const HEADING_ROWS: u32 = 4;
pub(super) const ROW_HEIGHT: f64 = 18.0;

const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

/// A value bounded to what Excel will store; the snapshot keeps the rest.
pub(super) fn cell_text(value: &str) -> Cow<'_, str> {
    if value.chars().count() <= EXCEL_CELL_LIMIT {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(crate::model::truncate(value, EXCEL_CELL_LIMIT))
    }
}

/// `#rrggbb` from the theme as the packed integer `rust_xlsxwriter` wants.
/// The palette is validated on the way in, so a malformed value here would be
/// a bug rather than user input; fall back to black instead of panicking.
pub(super) fn color(hex: &str) -> Color {
    Color::RGB(u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0))
}

/// `hex` mixed into the paper, for a fill that text can sit on.
pub(super) fn tint(tokens: &ThemeTokens, hex: &str, share_of_paper: f32) -> Color {
    let paper = Rgb::parse(&tokens.palette.surface);
    match (Rgb::parse(hex), paper) {
        (Some(ink), Some(paper)) => color(&ink.mix(paper, share_of_paper).to_hex()),
        _ => color(hex),
    }
}

/// The formats, made once: Excel stores each one a single time however many
/// cells use it.
pub(super) struct Styles {
    pub base: Format,
    pub back: Format,
    pub title: Format,
    pub lead: Format,
    pub heading: Format,
    pub note: Format,
    header: Format,
    header_right: Format,
    header_filter: Format,
    text: Format,
    /// Words among figures, on the figures' side.
    text_right: Format,
    wrapped: Format,
    code: Format,
    link: Format,
    /// Whole numbers, and those with a fraction.
    number: Format,
    fraction: Format,
    share: Format,
    time: Format,
    tones: [Format; 5],
    band: Option<Format>,
    bar: Color,
    heat: [Color; 4],
    paper: Color,
}

/// A coloured cell. The first four are the finding severities, in order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Severity(usize),
    Good,
}

impl Styles {
    pub fn new(tokens: &ThemeTokens, time: &str) -> Self {
        let palette = &tokens.palette;
        let base = Format::new()
            .set_font_name(&tokens.typography.docx_sans)
            .set_font_size(10)
            .set_font_color(color(&palette.ink))
            .set_align(FormatAlign::VerticalCenter);
        let muted = base.clone().set_font_color(color(&palette.muted));
        let cell = base
            .clone()
            .set_align(FormatAlign::Left)
            .set_indent(1)
            .set_border_bottom(FormatBorder::Thin)
            .set_border_bottom_color(color(&palette.rule));
        let figure = cell.clone().set_align(FormatAlign::Right);
        let header = cell.clone().set_bold().set_font_size(9);
        let header = match tokens.layout.table {
            TableStyle::SolidHeader => header
                .set_background_color(color(&palette.primary))
                .set_font_color(color(&palette.on_primary)),
            TableStyle::Banded => header.set_background_color(color(&palette.primary_tint)),
            TableStyle::Card => header
                .set_background_color(color(&palette.card))
                .set_font_color(color(&palette.muted)),
        };
        let severity = &palette.severity;
        let levels = [
            &severity.high,
            &severity.medium,
            &severity.low,
            &severity.info,
        ];
        let filled = |fill: Color, text: &str| {
            cell.clone()
                .set_bold()
                .set_font_size(9)
                .set_indent(0)
                .set_align(FormatAlign::Center)
                .set_background_color(fill)
                .set_font_color(color(text))
        };
        let [high, medium, low, info] = levels.map(|level| filled(color(&level.fill), &level.text));
        let pass = &palette.status.pass;
        let on_pass = Rgb::parse(pass).map_or_else(
            || palette.ink.clone(),
            |pass| pass.mix(BLACK, 0.55).to_hex(),
        );
        let band = (tokens.layout.zebra_rows || tokens.layout.table == TableStyle::Banded)
            .then(|| Format::new().set_background_color(color(&palette.zebra)));
        Self {
            back: base.clone().set_font_color(color(&palette.accent)),
            title: base.clone().set_bold().set_font_size(20),
            lead: muted.clone(),
            heading: base.clone().set_bold().set_font_size(13),
            note: muted.clone().set_text_wrap().set_align(FormatAlign::Top),
            header_right: header.clone().set_align(FormatAlign::Right),
            // Clear of the button that opens the filter.
            header_filter: header.clone().set_align(FormatAlign::Right).set_indent(2),
            header,
            wrapped: cell.clone().set_text_wrap(),
            code: cell
                .clone()
                .set_font_size(9)
                .set_font_color(color(&palette.muted)),
            link: cell.clone().set_font_color(color(&palette.accent)),
            number: figure.clone().set_num_format("#,##0"),
            fraction: figure.clone().set_num_format("#,##0.00"),
            share: figure.clone().set_num_format("[=0]0%;[<0.005]\"<1%\";0%"),
            text_right: figure,
            time: cell.clone().set_num_format(time),
            text: cell.clone(),
            tones: [
                high,
                medium,
                low,
                info,
                filled(tint(tokens, pass, 0.84), &on_pass),
            ],
            band,
            bar: tint(tokens, &palette.bar, 0.68),
            heat: levels.map(|level| tint(tokens, &level.mark, 0.45)),
            paper: color(&palette.surface),
            base,
        }
    }

    fn tone(&self, tone: Tone) -> &Format {
        match tone {
            Tone::Severity(index) => &self.tones[index.min(3)],
            Tone::Good => &self.tones[4],
        }
    }
}

/// One cell of a table.
pub(super) enum Value {
    Blank,
    Text(String),
    /// Something a program reads: an id, a type, a hash.
    Code(String),
    Number(f64),
    /// From 0 to 1.
    Share(f64),
    Time(chrono::NaiveDateTime),
    Link {
        url: Option<String>,
        text: String,
    },
    Tone(Tone, String),
}

impl Value {
    pub fn text(value: impl Into<String>) -> Self {
        let value = value.into();
        if value.is_empty() {
            Self::Blank
        } else {
            Self::Text(value)
        }
    }

    pub fn code(value: impl Into<String>) -> Self {
        let value = value.into();
        if value.is_empty() {
            Self::Blank
        } else {
            Self::Code(value)
        }
    }

    pub fn count(value: usize) -> Self {
        Self::Number(value as f64)
    }

    /// A stored timestamp as a date Excel can sort, or as it is.
    pub fn time(stamp: &str) -> Self {
        match chrono::DateTime::parse_from_rfc3339(stamp) {
            // Excel keeps no more than milliseconds, and people read minutes.
            Ok(time) => Self::Time(
                chrono::DurationRound::duration_trunc(
                    time.naive_utc(),
                    chrono::TimeDelta::seconds(1),
                )
                .unwrap_or_else(|_| time.naive_utc()),
            ),
            Err(_) => Self::text(stamp),
        }
    }

    /// A value from a query result. Numbers stay numbers.
    pub fn json(value: Option<&serde_json::Value>) -> Self {
        match value.and_then(serde_json::Value::as_f64) {
            // Past this Excel rounds, which would change an id.
            Some(number) if number.abs() < 1e15 => Self::Number(number),
            _ => Self::text(crate::report::cell_to_string(value)),
        }
    }

    fn is_cut(&self) -> bool {
        match self {
            Self::Text(text) | Self::Code(text) | Self::Link { text, .. } => {
                text.len() > EXCEL_CELL_LIMIT && text.chars().count() > EXCEL_CELL_LIMIT
            }
            _ => false,
        }
    }

    /// Characters across, to size a column by.
    pub fn width(&self) -> usize {
        match self {
            Self::Blank => 0,
            Self::Text(text) | Self::Code(text) | Self::Link { text, .. } | Self::Tone(_, text) => {
                text.lines()
                    .map(|line| line.chars().count())
                    .max()
                    .unwrap_or_default()
            }
            Self::Number(_) | Self::Share(_) => 10,
            Self::Time(_) => 18,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shade {
    None,
    /// A bar behind each figure, as long as it is large.
    Bar,
    /// Shares, which all measure against the same whole.
    ShareBar,
    /// Darker where the count is higher, in a severity's colour.
    Heat(usize),
}

#[derive(Clone)]
pub(super) struct Column {
    title: String,
    width: f64,
    figures: bool,
    wraps: bool,
    shade: Shade,
}

impl Column {
    pub fn new(title: &str, width: f64) -> Self {
        Self {
            title: title.to_owned(),
            width,
            figures: false,
            wraps: false,
            shade: Shade::None,
        }
    }

    /// Holds figures, so its heading is on their side.
    pub fn figures(title: &str, width: f64) -> Self {
        Self {
            figures: true,
            ..Self::new(title, width)
        }
    }

    pub fn bar(title: &str, width: f64) -> Self {
        Self {
            shade: Shade::Bar,
            ..Self::figures(title, width)
        }
    }

    pub fn share(title: &str, width: f64) -> Self {
        Self {
            shade: Shade::ShareBar,
            ..Self::figures(title, width)
        }
    }

    pub fn heat(title: &str, width: f64, severity: usize) -> Self {
        Self {
            shade: Shade::Heat(severity.min(3)),
            ..Self::figures(title, width)
        }
    }

    /// Shows all of a long text, on as many lines as it takes.
    pub fn wrapped(title: &str, width: f64) -> Self {
        Self {
            wraps: true,
            ..Self::new(title, width)
        }
    }
}

/// What a sheet is about, which its tab's colour says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Estate,
    Findings,
    Evidence,
    Queries,
}

/// A sheet, as the summary lists it.
pub(super) struct Entry {
    pub sheet: String,
    pub note: String,
    pub rows: usize,
}

pub(super) struct Book {
    pub workbook: Workbook,
    pub styles: Styles,
    pub entries: Vec<Entry>,
    home: String,
    back: String,
    /// What to say under a table that Excel has no room for all of.
    cut: Plural,
    tabs: [Color; 4],
}

impl Book {
    /// A workbook whose first sheet is `home`, still empty.
    pub fn new(
        mut workbook: Workbook,
        tokens: &ThemeTokens,
        words: &XlsxLabels,
    ) -> Result<Self, XlsxError> {
        let home = sheet_name(&words.sheet_summary, &[]);
        let styles = Styles::new(tokens, &words.time_format);
        workbook.set_default_format(&styles.base, 18, 64)?;
        let palette = &tokens.palette;
        workbook
            .add_worksheet()
            .set_name(&home)?
            .set_tab_color(color(&palette.ink));
        Ok(Self {
            workbook,
            styles,
            entries: Vec::new(),
            back: fill(&words.back, &[("sheet", &words.sheet_summary)]),
            cut: words.cut.clone(),
            home,
            tabs: [
                color(&palette.bar),
                color(&palette.severity.high.mark),
                color(&palette.status.pass),
                color(&palette.muted),
            ],
        })
    }

    /// Add a sheet and write its heading.
    pub fn page(
        &mut self,
        name: &str,
        title: &str,
        lead: &str,
        part: Part,
    ) -> Result<Page<'_>, XlsxError> {
        let taken: Vec<&str> = std::iter::once(self.home.as_str())
            .chain(self.entries.iter().map(|entry| entry.sheet.as_str()))
            .collect();
        let name = sheet_name(name, &taken);
        self.entries.push(Entry {
            sheet: name.clone(),
            note: lead.to_owned(),
            rows: 0,
        });
        let styles = &self.styles;
        let sheet = self.workbook.add_worksheet();
        sheet
            .set_name(&name)?
            .set_tab_color(self.tabs[part as usize])
            .set_screen_gridlines(false)
            .set_default_row_height(ROW_HEIGHT)
            .set_landscape()
            .set_paper_size(9)
            .set_print_fit_to_pages(1, 0)
            .set_footer("&L&8&A&R&8&P / &N");
        sheet.set_column_width(0, 2)?;
        sheet
            .set_row_height(0, 22)?
            .set_row_height(1, 30)?
            .set_row_height(3, 10)?;
        sheet.write_url_with_format(
            0,
            LEFT,
            Url::new(sheet_link(&self.home)).set_text(&self.back),
            &styles.back,
        )?;
        sheet.write_with_format(1, LEFT, title, &styles.title)?;
        sheet.write_with_format(2, LEFT, lead, &styles.lead)?;
        let rows = match self.entries.last_mut() {
            Some(entry) => &mut entry.rows,
            // Pushed above.
            None => {
                return Err(XlsxError::ParameterError(
                    "a sheet lost its entry".to_owned(),
                ));
            }
        };
        Ok(Page {
            sheet,
            styles,
            row: HEADING_ROWS,
            rows,
            widths: Vec::new(),
            links: 0,
            cut: &self.cut,
        })
    }
}

/// A sheet being filled from the top.
pub(super) struct Page<'b> {
    pub sheet: &'b mut Worksheet,
    styles: &'b Styles,
    /// Where the next thing goes.
    pub row: u32,
    rows: &'b mut usize,
    widths: Vec<f64>,
    links: usize,
    cut: &'b Plural,
}

impl Page<'_> {
    /// A heading over the next table, and what to know about it.
    pub fn section(&mut self, title: &str, note: &str, across: u16) -> Result<(), XlsxError> {
        self.sheet.set_row_height(self.row, 26)?;
        self.sheet
            .write_with_format(self.row, LEFT, title, &self.styles.heading)?;
        self.row += 1;
        if !note.is_empty() {
            self.note(note, across)?;
        }
        Ok(())
    }

    /// A sentence across `across` columns, on as many lines as it takes.
    pub fn note(&mut self, note: &str, across: u16) -> Result<(), XlsxError> {
        let last = LEFT + across.max(2) - 1;
        // The widest the columns under it will be is not known yet, so a line
        // is taken to be about as long as reads well.
        let lines = note.chars().count().div_ceil(110).max(1);
        self.sheet
            .set_row_height(self.row, 4.0 + 13.5 * lines as f64)?;
        self.sheet
            .merge_range(self.row, LEFT, self.row, last, note, &self.styles.note)?;
        self.row += 1;
        Ok(())
    }

    /// One line on its own, for a table that has no rows.
    pub fn line(&mut self, words: &str) -> Result<(), XlsxError> {
        self.sheet
            .write_with_format(self.row, LEFT, words, &self.styles.lead)?;
        self.row += 2;
        Ok(())
    }

    /// Write a table and leave a blank row after it. Returns the rows its
    /// body takes, first and last, or None when it has none.
    pub fn table(
        &mut self,
        name: Option<&str>,
        columns: &[Column],
        rows: &[Vec<Value>],
    ) -> Result<Option<(u32, u32)>, XlsxError> {
        let head = self.row;
        let (first, last) = (head + 1, head + rows.len() as u32);
        for (index, column) in columns.iter().enumerate() {
            if index == self.widths.len() {
                self.widths.push(0.0);
            }
            // The heading, its padding and the button that opens the filter.
            let heading = column.title.chars().count() as f64 + 6.0;
            self.widths[index] = self.widths[index].max(column.width).max(heading.min(40.0));
        }
        for (offset, row) in rows.iter().enumerate() {
            let at = first + offset as u32;
            let mut lines = 1;
            for (index, (value, column)) in row.iter().zip(columns).enumerate() {
                self.cell(
                    at,
                    LEFT + index as u16,
                    value,
                    column,
                    // Excel runs a long text over the empty cells beside it.
                    matches!(row.get(index + 1), None | Some(Value::Blank)),
                )?;
                if column.wraps {
                    lines = lines.max(wrapped_lines(value.width(), column.width));
                }
            }
            if lines > 1 {
                self.sheet
                    .set_row_height(at, 6.0 + 13.0 * lines.min(30) as f64)?;
            }
        }
        *self.rows += rows.len();
        self.head(name, columns, head, last)?;
        self.row = last + 2;
        let cut = rows.iter().flatten().filter(|value| value.is_cut()).count();
        if cut > 0 {
            self.row = last + 1;
            self.line(&fill(
                self.cut.pick(cut),
                &[
                    ("count", &thousands(cut)),
                    ("limit", &thousands(EXCEL_CELL_LIMIT)),
                ],
            ))?;
            tracing::warn!(
                sheet = self.sheet.name(),
                values = cut,
                limit = EXCEL_CELL_LIMIT,
                "longer than an Excel cell can hold, so cut in the workbook"
            );
        }
        if rows.is_empty() {
            return Ok(None);
        }
        self.shade(columns, rows, first, last)?;
        // A version such as 18 is text on purpose.
        self.sheet.ignore_error_range(
            first,
            LEFT,
            last,
            LEFT + columns.len().max(1) as u16 - 1,
            IgnoreError::NumberStoredAsText,
        )?;
        Ok(Some((first, last)))
    }

    fn cell(
        &mut self,
        row: u32,
        column: u16,
        value: &Value,
        about: &Column,
        spills: bool,
    ) -> Result<(), XlsxError> {
        let styles = self.styles;
        let prose = |text: &str, plain: &Format| -> Format {
            if about.wraps {
                styles.wrapped.clone()
            } else if spills && text.chars().count() as f64 > about.width.max(8.0) {
                // The one alignment that stops at the edge of the cell.
                plain.clone().set_indent(0).set_align(FormatAlign::Fill)
            } else if about.figures {
                styles.text_right.clone()
            } else {
                plain.clone()
            }
        };
        match value {
            Value::Blank => self.sheet.write_blank(row, column, &styles.text)?,
            Value::Text(text) => self.sheet.write_string_with_format(
                row,
                column,
                cell_text(text).as_ref(),
                &prose(text, &styles.text),
            )?,
            Value::Code(text) => {
                let format = prose(text, &styles.code);
                self.sheet.write_string_with_format(
                    row,
                    column,
                    cell_text(text).as_ref(),
                    &format,
                )?
            }
            Value::Number(number) => {
                let format = if number.fract() == 0.0 {
                    &styles.number
                } else {
                    &styles.fraction
                };
                self.sheet
                    .write_number_with_format(row, column, *number, format)?
            }
            Value::Share(share) => {
                self.sheet
                    .write_number_with_format(row, column, *share, &styles.share)?
            }
            Value::Time(time) => {
                self.sheet
                    .write_datetime_with_format(row, column, time, &styles.time)?
            }
            Value::Link { url, text } => match url {
                Some(url) if self.links < MOST_LINKS && url.chars().count() <= LONGEST_LINK => {
                    self.links += 1;
                    self.sheet.write_url_with_format(
                        row,
                        column,
                        Url::new(url).set_text(cell_text(text).as_ref()),
                        &prose(text, &styles.link),
                    )?
                }
                _ => self.sheet.write_string_with_format(
                    row,
                    column,
                    cell_text(text).as_ref(),
                    &prose(text, &styles.text),
                )?,
            },
            Value::Tone(tone, text) => {
                self.sheet
                    .write_string_with_format(row, column, text, styles.tone(*tone))?
            }
        };
        Ok(())
    }

    /// The headings, as a table Excel knows about where it allows one: it
    /// needs a row, and headings that all differ.
    fn head(
        &mut self,
        name: Option<&str>,
        columns: &[Column],
        head: u32,
        last: u32,
    ) -> Result<(), XlsxError> {
        let styles = self.styles;
        // Three rows need no filter, and the buttons cover the headings.
        let filter = last - head > 4;
        let style = |column: &Column| {
            if column.figures && filter {
                &styles.header_filter
            } else if column.figures {
                &styles.header_right
            } else {
                &styles.header
            }
        };
        self.sheet.set_row_height(head, 24)?;
        let mut titles: Vec<String> = columns.iter().map(|c| c.title.to_lowercase()).collect();
        titles.sort_unstable();
        titles.dedup();
        let distinct = titles.len() == columns.len()
            && titles.iter().all(|title| {
                !title.trim().is_empty() && !title.contains('\n') && title.chars().count() <= 255
            });
        if last == head || !distinct {
            for (index, column) in columns.iter().enumerate() {
                self.sheet.write_string_with_format(
                    head,
                    LEFT + index as u16,
                    cell_text(&column.title).as_ref(),
                    style(column),
                )?;
            }
            return Ok(());
        }
        let headings: Vec<TableColumn> = columns
            .iter()
            .map(|column| {
                TableColumn::new()
                    .set_header(&column.title)
                    .set_header_format(style(column))
            })
            .collect();
        let mut table = Table::new()
            .set_columns(&headings)
            .set_style(rust_xlsxwriter::TableStyle::None)
            .set_autofilter(filter);
        if let Some(name) = name {
            table = table.set_name(name);
        }
        self.sheet
            .add_table(head, LEFT, last, LEFT + columns.len() as u16 - 1, &table)?;
        Ok(())
    }

    fn shade(
        &mut self,
        columns: &[Column],
        rows: &[Vec<Value>],
        first: u32,
        last: u32,
    ) -> Result<(), XlsxError> {
        // One scale for all the severities, or a few low findings would look
        // worse than many high ones.
        let hottest = rows
            .iter()
            .flat_map(|row| row.iter().zip(columns))
            .filter_map(|(value, column)| match (value, column.shade) {
                (Value::Number(count), Shade::Heat(_)) => Some(*count),
                _ => None,
            })
            .fold(1.0, f64::max);
        for (index, column) in columns.iter().enumerate() {
            let at = LEFT + index as u16;
            let bar = || {
                ConditionalFormatDataBar::new()
                    .set_fill_color(self.styles.bar)
                    .set_solid_fill(true)
                    .set_border_off(true)
                    .set_minimum(ConditionalFormatType::Number, 0)
            };
            match column.shade {
                Shade::None => {}
                Shade::Bar => {
                    self.sheet
                        .add_conditional_format(first, at, last, at, &bar())?;
                }
                Shade::ShareBar => {
                    let bar = bar().set_maximum(ConditionalFormatType::Number, 1);
                    self.sheet
                        .add_conditional_format(first, at, last, at, &bar)?;
                }
                Shade::Heat(severity) => {
                    let scale = ConditionalFormat2ColorScale::new()
                        .set_minimum(ConditionalFormatType::Number, 0)
                        .set_minimum_color(self.styles.paper)
                        .set_maximum(ConditionalFormatType::Number, hottest)
                        .set_maximum_color(self.styles.heat[severity]);
                    self.sheet
                        .add_conditional_format(first, at, last, at, &scale)?;
                }
            }
        }
        // A rule rather than a fill, so that the bands stay even when sorted.
        if let Some(band) = &self.styles.band {
            let rule = ConditionalFormatFormula::new()
                .set_rule("=MOD(ROW(),2)=0")
                .set_format(band);
            self.sheet.add_conditional_format(
                first,
                LEFT,
                last,
                LEFT + columns.len().max(1) as u16 - 1,
                &rule,
            )?;
        }
        Ok(())
    }

    /// Set the column widths, and keep the heading in view.
    pub fn finish(self) -> Result<(), XlsxError> {
        for (index, width) in self.widths.iter().enumerate() {
            self.sheet.set_column_width(LEFT + index as u16, *width)?;
        }
        self.sheet.set_freeze_panes(HEADING_ROWS, 0)?;
        self.sheet
            .set_selection(HEADING_ROWS, LEFT, HEADING_ROWS, LEFT)?;
        Ok(())
    }

    /// As [`Self::finish`], for a sheet with one table: its headings and the
    /// names down its left stay in view too.
    pub fn finish_list(self) -> Result<(), XlsxError> {
        self.sheet.set_repeat_rows(HEADING_ROWS, HEADING_ROWS)?;
        for (index, width) in self.widths.iter().enumerate() {
            self.sheet.set_column_width(LEFT + index as u16, *width)?;
        }
        self.sheet.set_freeze_panes(HEADING_ROWS + 1, LEFT + 1)?;
        let first = HEADING_ROWS + 1;
        self.sheet.set_selection(first, LEFT, first, LEFT)?;
        Ok(())
    }
}

/// How many lines a text of `characters` takes in a column `width` wide.
fn wrapped_lines(characters: usize, width: f64) -> usize {
    // Words do not fill a line, and a column's width counts digits, which are
    // a little wider than most letters.
    (characters as f64 / width.max(1.0)).ceil().max(1.0) as usize
}

/// A name Excel accepts for a sheet: up to 31 characters, none of the ones it
/// keeps for references, and unlike every other whatever the case.
fn sheet_name(name: &str, taken: &[&str]) -> String {
    const LONGEST: usize = 31;
    let clean: String = name
        .chars()
        .map(|ch| {
            if matches!(ch, '[' | ']' | ':' | '*' | '?' | '/' | '\\' | '\'') || ch.is_control() {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let clean = clean.trim();
    let clean = if clean.is_empty() { "-" } else { clean };
    let free = |candidate: &str| {
        !taken
            .iter()
            .any(|taken| taken.to_lowercase() == candidate.to_lowercase())
    };
    let short: String = clean.chars().take(LONGEST).collect();
    let mut candidate = short.trim_end().to_owned();
    let mut copy = 1;
    while !free(&candidate) {
        copy += 1;
        let suffix = format!(" ({copy})");
        let room = LONGEST - suffix.chars().count();
        let short: String = clean.chars().take(room).collect();
        candidate = format!("{}{suffix}", short.trim_end());
    }
    candidate
}

/// A link to the top of another sheet of this workbook.
pub(super) fn sheet_link(name: &str) -> String {
    format!("internal:'{}'!A1", name.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_cell_text_keeps_short_values_and_bounds_long_ones() {
        assert_eq!(cell_text("short"), "short");
        let long = "x".repeat(EXCEL_CELL_LIMIT + 5);
        let bounded = cell_text(&long);
        assert_eq!(bounded.chars().count(), EXCEL_CELL_LIMIT);
        assert!(bounded.ends_with('…'));
    }

    #[test]
    fn unit_sheet_names_are_ones_excel_takes() {
        assert_eq!(sheet_name("Cost [a/b]: why?", &[]), "Cost  a b   why");
        assert_eq!(sheet_name("???", &[]), "-");
        let long = "a query pack with a very long name";
        let first = sheet_name(long, &[]);
        let second = sheet_name(&long.to_uppercase(), &[&first]);
        assert_eq!(first.chars().count(), 31);
        assert!(second.chars().count() <= 31 && second.ends_with("(2)"));
    }

    #[test]
    fn unit_a_number_from_a_query_stays_a_number() {
        let number = serde_json::json!(12.5);
        let text = serde_json::json!("007");
        let id = serde_json::json!(12_345_678_901_234_567_890_u64);

        assert!(matches!(Value::json(Some(&number)), Value::Number(n) if n == 12.5));
        assert!(matches!(Value::json(Some(&text)), Value::Text(t) if t == "007"));
        assert!(matches!(Value::json(Some(&id)), Value::Text(_)));
        assert!(matches!(Value::json(None), Value::Blank));
    }
}
