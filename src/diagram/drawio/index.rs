//! The first sheet of a workbook: what is in it, and a way to each part.

use super::*;
use crate::report::theme::color::Rgb;

/// Everything the first sheet shows, ready to print.
pub struct Index<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    /// Up to four headline figures.
    pub facts: Vec<Fact<'a>>,
    /// Over the sheets about the whole estate, and over the groups.
    pub start_heading: &'a str,
    pub start: Vec<Start<'a>>,
    pub groups_heading: &'a str,
    pub groups: Vec<GroupCard<'a>>,
    pub look: Look<'a>,
}

pub struct Fact<'a> {
    pub value: String,
    pub label: &'a str,
}

/// A sheet about the whole estate.
pub struct Start<'a> {
    pub title: &'a str,
    pub note: String,
    /// The resource type whose glyph stands for it.
    pub azure_type: &'a str,
    pub sheet: usize,
}

/// One subscription and its groups.
pub struct GroupCard<'a> {
    pub title: &'a str,
    pub count: usize,
    pub rows: Vec<GroupRow<'a>>,
}

pub struct GroupRow<'a> {
    pub name: &'a str,
    pub count: usize,
    /// None for a group with nothing in it, which has no sheet.
    pub sheet: Option<usize>,
}

/// The theme's colours, as `#rrggbb`.
pub struct Look<'a> {
    /// Behind the title. Without it the band is one colour.
    pub art: Option<&'a str>,
    pub band: &'a str,
    pub surface: &'a str,
    pub rule: &'a str,
    pub ink: &'a str,
    pub muted: &'a str,
    pub accent: &'a str,
    pub bar: &'a str,
    pub track: &'a str,
}

const WIDTH: f64 = 1360.0;
const INNER: f64 = WIDTH - 2.0 * MARGIN;
const HERO: f64 = 236.0;
const GAP: f64 = 20.0;
const FACT: f64 = 92.0;
/// How far the figures stand up into the band above them.
const OVERLAP: f64 = 38.0;
const START: f64 = 76.0;
const CARD_HEAD: f64 = 52.0;
const ROW: f64 = 28.0;
const COLUMNS: usize = 3;
const INSET: f64 = 18.0;
/// The bar in a group's row, and the figure after it.
const BAR: f64 = 96.0;
const FIGURE: f64 = 34.0;

/// Where every group's card goes: each to the column that is shortest so far,
/// so that cards keep their order down the page and none leaves a hole.
fn places(groups: &[GroupCard<'_>], top: f64) -> (Vec<(f64, f64, f64, f64)>, f64) {
    let columns = COLUMNS.min(groups.len()).max(1);
    let width = (INNER - (columns - 1) as f64 * GAP) / columns as f64;
    let mut feet = vec![top; columns];
    let cards = groups
        .iter()
        .map(|group| {
            let height = CARD_HEAD + group.rows.len() as f64 * ROW + 14.0;
            let mut column = 0;
            for candidate in 1..columns {
                if feet[candidate] < feet[column] {
                    column = candidate;
                }
            }
            let at = (
                MARGIN + column as f64 * (width + GAP),
                feet[column],
                width,
                height,
            );
            feet[column] += height + GAP;
            at
        })
        .collect();
    let foot = feet.into_iter().fold(top, f64::max) - GAP;
    (cards, foot.max(top))
}

/// The band's artwork, cropped to its shape. draw.io stretches or shrinks a
/// picture to its cell; it does not crop one.
fn cropped(art: &str) -> String {
    let art = art
        .replacen(r#"width="1600""#, r#"width="100%""#, 1)
        .replacen(
            r#"height="900""#,
            r#"height="100%" preserveAspectRatio="xMidYMin slice""#,
            1,
        );
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HERO}" width="{WIDTH}" height="{HERO}">{art}</svg>"#
    )
}

pub(super) fn sheet(
    writer: &mut Writer<Vec<u8>>,
    name: (usize, &str),
    index: &Index<'_>,
    page: &Page<'_>,
) {
    let facts_top = HERO - OVERLAP;
    let start_top = facts_top + FACT + 34.0;
    let groups_top = if index.start.is_empty() {
        start_top
    } else {
        let rows = index.start.len().div_ceil(4) as f64;
        start_top + 34.0 + rows * (START + GAP) + 14.0
    };
    let (cards, foot) = places(&index.groups, groups_top + 34.0);
    diagram(writer, name, page, (WIDTH, foot + MARGIN), |writer| {
        let mut sheet = Sheet {
            writer,
            page,
            look: &index.look,
            next: 0,
        };
        sheet.band(index);
        sheet.facts(&index.facts, facts_top);
        if !index.start.is_empty() {
            sheet.heading(index.start_heading, start_top);
            sheet.start(&index.start, start_top + 34.0);
        }
        if !index.groups.is_empty() {
            sheet.heading(index.groups_heading, groups_top);
        }
        let most = index
            .groups
            .iter()
            .flat_map(|group| &group.rows)
            .map(|row| row.count)
            .max()
            .unwrap_or(0);
        for (group, at) in index.groups.iter().zip(cards) {
            sheet.group(group, at, most);
        }
    });
}

struct Sheet<'s, 'w> {
    writer: &'w mut Writer<Vec<u8>>,
    page: &'s Page<'s>,
    look: &'s Look<'s>,
    next: usize,
}

impl Sheet<'_, '_> {
    /// Ids are an `i{n}` family of their own, in the order things are drawn.
    fn id(&mut self) -> String {
        let id = self.page.id(&format!("i{}", self.next));
        self.next += 1;
        id
    }

    fn words(&mut self, words: &str, style: &str, parent: &str, at: (f64, f64, f64, f64)) {
        let id = self.id();
        text(self.writer, id, words, style, parent, at);
    }

    fn shape(
        &mut self,
        style: &str,
        parent: &str,
        link: Option<&str>,
        at: (f64, f64, f64, f64),
    ) -> String {
        let id = self.id();
        let cell = Cell {
            id: id.clone(),
            style,
            parent,
            link,
            ..Cell::default()
        };
        vertex(self.writer, &cell, at);
        id
    }

    fn card(&mut self, link: Option<&str>, at: (f64, f64, f64, f64)) -> String {
        let style = format!(
            "rounded=1;absoluteArcSize=1;arcSize=28;html=1;fillColor={};strokeColor={};",
            self.look.surface, self.look.rule
        );
        let layer = self.page.layer();
        self.shape(&style, &layer, link, at)
    }

    fn band(&mut self, index: &Index<'_>) {
        let layer = self.page.layer();
        let on = Rgb::parse(self.look.band)
            .map_or_else(|| "#FFFFFF".to_owned(), |band| band.readable_on().to_hex());
        let style = match self.look.art {
            Some(art) => format!(
                "shape=image;imageAspect=0;html=1;editable=0;{LOCKED}image={}",
                embedded(cropped(art).as_bytes())
            ),
            None => format!(
                "html=1;strokeColor=none;fillColor={};{LOCKED}",
                self.look.band
            ),
        };
        self.shape(&style, &layer, None, (0.0, 0.0, WIDTH, HERO));
        let mark = format!(
            "image;aspect=fixed;html=1;editable=0;{LOCKED}image={}",
            embedded(if on == "#ffffff" {
                crate::mark::on_dark_svg()
            } else {
                crate::mark::primary_svg()
            })
        );
        self.shape(&mark, &layer, None, (MARGIN, 34.0, 30.0, 30.0));
        let across = INNER * 0.62;
        for (words, size, weight, top, height) in [
            (index.title, 38.0, 1, 80.0, 48.0),
            (index.subtitle, 16.0, 0, 130.0, 24.0),
        ] {
            let size = trim_float(fit_font(words, size, across));
            self.words(
                words,
                &format!("align=left;fontSize={size};fontStyle={weight};fontColor={on};"),
                &layer,
                (MARGIN, top, across, height),
            );
        }
        if let Some(note) = self.page.note {
            self.words(
                note,
                &format!("align=left;fontSize=12;fontColor={on};"),
                &layer,
                (MARGIN + 42.0, 40.0, across, 18.0),
            );
        }
    }

    fn facts(&mut self, facts: &[Fact<'_>], top: f64) {
        let count = facts.len().max(1) as f64;
        let width = (INNER - (count - 1.0) * GAP) / count;
        for (index, fact) in facts.iter().enumerate() {
            let card = self.card(
                None,
                (MARGIN + index as f64 * (width + GAP), top, width, FACT),
            );
            let (ink, muted) = (self.look.ink, self.look.muted);
            self.words(
                &fact.value,
                &format!("align=left;fontSize=34;fontStyle=1;fontColor={ink};"),
                &card,
                (INSET, 14.0, width - 2.0 * INSET, 40.0),
            );
            self.words(
                fact.label,
                &format!("align=left;fontSize=13;fontColor={muted};"),
                &card,
                (INSET, 56.0, width - 2.0 * INSET, 20.0),
            );
        }
    }

    fn heading(&mut self, words: &str, top: f64) {
        let style = format!(
            "align=left;fontSize=18;fontStyle=1;fontColor={};",
            self.look.ink
        );
        let layer = self.page.layer();
        self.words(words, &style, &layer, (MARGIN, top, INNER, 24.0));
    }

    fn start(&mut self, start: &[Start<'_>], top: f64) {
        let across = start.len().min(4) as f64;
        let width = (INNER - (across - 1.0) * GAP) / across;
        for (index, item) in start.iter().enumerate() {
            let link = sheet_link(item.sheet);
            let at = (
                MARGIN + (index % 4) as f64 * (width + GAP),
                top + (index / 4) as f64 * (START + GAP),
                width,
                START,
            );
            let card = self.card(Some(&link), at);
            let glyph = format!(
                "image;aspect=fixed;html=1;editable=0;{LOCKED}image={}",
                icons::drawio_image(item.azure_type)
            );
            self.shape(&glyph, &card, Some(&link), (INSET, 21.0, 34.0, 34.0));
            let left = INSET + 34.0 + 14.0;
            for (words, style, y, height) in [
                (
                    item.title,
                    format!("fontSize=15;fontStyle=1;fontColor={};", self.look.accent),
                    17.0,
                    20.0,
                ),
                (
                    item.note.as_str(),
                    format!("fontSize=12;fontColor={};", self.look.muted),
                    39.0,
                    18.0,
                ),
            ] {
                self.linked(
                    words,
                    &style,
                    &card,
                    Some(&link),
                    (left, y, width - left - INSET, height),
                );
            }
        }
    }

    /// Words that go somewhere when clicked, as well as the card under them.
    fn linked(
        &mut self,
        words: &str,
        style: &str,
        parent: &str,
        link: Option<&str>,
        at: (f64, f64, f64, f64),
    ) {
        let size = style
            .split_once("fontSize=")
            .and_then(|(_, rest)| rest.split_once(';'))
            .and_then(|(size, _)| size.parse().ok())
            .unwrap_or(12.0);
        let shown = ellipsize(words, size, at.2);
        let style = format!(
            "text;html=1;align=left;verticalAlign=middle;spacing=0;whiteSpace=nowrap;\
             {style}{LOCKED}"
        );
        let cell = Cell {
            id: self.id(),
            value: &escape(&shown),
            style: &style,
            parent,
            link,
            tooltip: (shown != words).then_some(words),
        };
        vertex(self.writer, &cell, at);
    }

    fn group(&mut self, group: &GroupCard<'_>, at: (f64, f64, f64, f64), most: usize) {
        let width = at.2;
        let card = self.card(None, at);
        let look = self.look;
        let right = width - INSET;
        self.words(
            &ellipsize(group.title, 15.0, right - INSET - 2.0 * FIGURE),
            &format!("align=left;fontSize=15;fontStyle=1;fontColor={};", look.ink),
            &card,
            (INSET, 16.0, right - INSET - 2.0 * FIGURE, 22.0),
        );
        self.words(
            &crate::model::thousands(group.count),
            &format!(
                "align=right;fontSize=15;fontStyle=1;fontColor={};",
                look.ink
            ),
            &card,
            (right - 2.0 * FIGURE, 16.0, 2.0 * FIGURE, 22.0),
        );
        for (index, row) in group.rows.iter().enumerate() {
            let y = CARD_HEAD + index as f64 * ROW;
            let link = row.sheet.map(sheet_link);
            let color = if link.is_some() {
                look.accent
            } else {
                look.muted
            };
            let bar = right - FIGURE - BAR;
            self.linked(
                row.name,
                &format!("fontSize=12;fontColor={color};"),
                &card,
                link.as_deref(),
                (INSET, y, bar - INSET - 14.0, ROW),
            );
            let middle = y + ROW / 2.0 - 3.0;
            let style = |fill: &str| {
                format!(
                    "rounded=1;arcSize=50;html=1;strokeColor=none;fillColor={fill};editable=0;{LOCKED}"
                )
            };
            self.shape(&style(look.track), &card, None, (bar, middle, BAR, 6.0));
            if row.count > 0 {
                let share = row.count as f64 / most.max(1) as f64;
                let length = (BAR * share).max(6.0);
                self.shape(&style(look.bar), &card, None, (bar, middle, length, 6.0));
            }
            self.words(
                &crate::model::thousands(row.count),
                &format!("align=right;fontSize=12;fontColor={};", look.ink),
                &card,
                (right - FIGURE, y, FIGURE, ROW),
            );
        }
    }
}
