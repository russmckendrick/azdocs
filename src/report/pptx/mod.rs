//! Summary presentations for PowerPoint, written as OOXML without a template
//! or any other program.
//!
//! Text goes into the layouts' placeholders, colours refer to the theme and
//! every chart is made of shapes, so a deck can be restyled and edited like
//! one made by hand.

mod package;
mod shapes;

use super::branding::BrandingContext;
use super::deck::{Card, Cell, Deck, Fact, Frame, Row, Shot, Slide};
use super::figure;
use super::fonts::{Weight, text_width, wrap};
use super::theme::Tone;
use super::{ReportContext, ReportKind};
use package::{HEADLINE_PANEL, Layout, MARGIN, Media, Presentation, SLIDE, SlidePart};
use shapes::{Canvas, Rect, UNIT, Words};

/// Space between cards, and inside one.
const GAP: f64 = 16.0;
const PAD: f64 = 18.0;
/// Where the charts end, above the footer.
const FOOT: f64 = 496.0;

/// The summary of one report, as a presentation.
pub fn render(
    report: &ReportContext,
    kind: ReportKind,
    branding: &BrandingContext,
) -> anyhow::Result<Vec<u8>> {
    let deck = Deck::compose(report, kind, branding);
    let tokens = &branding.tokens;
    let tone = deck.slides.first().map_or(Tone::Full, |slide| slide.tone);
    let mut writer = Writer {
        branding,
        cover_pt: cover_size(&deck, f64::from(tokens.typography.title_pt) * 1.1),
        footer: &deck.footer,
        scheme: package::scheme(tokens, tone)
            .iter()
            // PowerPoint underlines text in a link's colour.
            .filter(|(slot, ..)| !matches!(*slot, "hlink" | "folHlink"))
            .map(|(_, name, hex)| (*name, shapes::hex(hex)))
            .collect(),
        media: Media::default(),
    };
    let slides = deck
        .slides
        .iter()
        .enumerate()
        .map(|(index, slide)| writer.slide(slide, index + 1))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let labels = &branding.labels.report;
    let part = |tone: Tone| match tone {
        Tone::Infrastructure => &labels.infrastructure.section,
        Tone::Findings => &labels.risk.section,
        Tone::Full => &labels.slides.whole,
        Tone::Appendix => &labels.document.appendix,
    };
    let layout_name = |layout: Layout| match layout {
        Layout::Cover(tone) => format!("{} · {}", labels.slides.layout_cover, part(tone)),
        Layout::Headline(tone) => format!("{} · {}", labels.slides.layout_headline, part(tone)),
        Layout::Charts(tone) => format!("{} · {}", labels.slides.layout_charts, part(tone)),
    };
    Presentation {
        title: &deck.title,
        company: &deck.company,
        created_at: &deck.created_at,
        cover_pt: writer.cover_pt,
        slides,
        media: writer.media,
        layout_name: &layout_name,
    }
    .pack(tokens, tone)
}

/// The largest size at which every cover title takes two lines at most.
fn cover_size(deck: &Deck, largest: f64) -> f64 {
    let width = package::COVER_TITLE - 10.0;
    let mut size = largest;
    for slide in &deck.slides {
        if matches!(slide.frame, Frame::Cover { .. }) {
            while size > 30.0
                && (wrap(&slide.title, size, Weight::Bold, width, 9).len() > 2
                    || slide
                        .title
                        .split_whitespace()
                        .any(|word| text_width(word, size, Weight::Bold) > width))
            {
                size -= 2.0;
            }
        }
    }
    size.round()
}

struct Writer<'a> {
    branding: &'a BrandingContext,
    cover_pt: f64,
    footer: &'a str,
    scheme: Vec<(&'static str, String)>,
    media: Media,
}

impl Writer<'_> {
    fn slide(&mut self, slide: &Slide, number: usize) -> anyhow::Result<SlidePart> {
        let layout = match slide.frame {
            Frame::Cover { .. } => Layout::Cover(slide.tone),
            Frame::Headline { .. } => Layout::Headline(slide.tone),
            Frame::Charts { .. } | Frame::Photographs { .. } => Layout::Charts(slide.tone),
        };
        let tokens = &self.branding.tokens;
        let at = package::frame(layout, tokens, self.cover_pt);
        let mut canvas = Canvas::new(&mut self.media, self.scheme.clone());
        if let Frame::Cover { facts } = &slide.frame {
            canvas.placeholder("type=\"ctrTitle\"", "Title", None, &slide.title);
            // A sentence is set smaller than a name, to stay on one line and
            // clear of the artwork.
            let lines_at =
                |size: f64| wrap(&slide.title, size, Weight::Bold, package::COVER_TITLE, 9).len();
            let mut size = self.cover_pt;
            while size > 44.0 && lines_at(size) > lines_at(44.0) {
                size -= 1.0;
            }
            if size < self.cover_pt {
                canvas.resize_last(size);
            }
            if !slide.lead.is_empty() {
                canvas.placeholder("type=\"subTitle\" idx=\"1\"", "Subtitle", None, &slide.lead);
            }
            cover(&mut canvas, self.branding, slide.tone, facts)?;
        } else {
            canvas.placeholder(
                "type=\"body\" sz=\"quarter\" idx=\"10\"",
                "Topic",
                None,
                &slide.topic,
            );
            let lines_at =
                |size: f64| wrap(&slide.title, size, Weight::Bold, at.title.width, 3).len();
            // A slightly smaller title beats a second line with one word on it.
            let mut size = at.title_pt;
            while size > at.title_pt * 0.88 && lines_at(size) > lines_at(at.title_pt * 0.88) {
                size -= 0.5;
            }
            let lines = lines_at(size);
            let line = size * 1.2;
            let title = Rect {
                height: line * lines as f64,
                ..at.title
            };
            canvas.placeholder(
                "type=\"title\"",
                "Title",
                (lines > 1).then_some(title),
                &slide.title,
            );
            if size < at.title_pt {
                canvas.resize_last(size);
            }
            let mut top = title.y + title.height + 4.0;
            if !slide.lead.is_empty() {
                let lines = wrap(&slide.lead, at.lead_pt, Weight::Regular, at.lead.width, 2).len();
                let lead = Rect::new(
                    at.lead.x,
                    top,
                    at.lead.width,
                    at.lead_pt * 1.25 * lines as f64,
                );
                canvas.placeholder("type=\"body\" idx=\"1\"", "Lead", Some(lead), &slide.lead);
                top += lead.height + 2.0;
            }
            let body = Rect::new(at.title.x, top + 12.0, at.title.width, FOOT - top - 12.0);
            match &slide.frame {
                Frame::Headline { figure, rest, rows } => {
                    headline(&mut canvas, self.branding, figure, rest);
                    charts(&mut canvas, self.branding, body, rows)?;
                }
                Frame::Charts { rows } => charts(&mut canvas, self.branding, body, rows)?,
                Frame::Photographs { shots } => {
                    photographs(&mut canvas, self.branding, body, shots)?;
                }
                Frame::Cover { .. } => {}
            }
            canvas.placeholder(
                "type=\"ftr\" sz=\"quarter\" idx=\"3\"",
                "Footer",
                None,
                self.footer,
            );
            canvas.slide_number(number);
        }
        Ok(SlidePart {
            layout,
            section: slide.section.clone(),
            shapes: canvas.xml,
            pictures: canvas.pictures,
            notes: std::iter::once(format!("{}. {}", slide.title, slide.lead).trim().to_owned())
                .chain(slide.notes.iter().cloned())
                .collect(),
        })
    }
}

fn cover(
    canvas: &mut Canvas<'_>,
    branding: &BrandingContext,
    tone: Tone,
    facts: &[Fact],
) -> anyhow::Result<()> {
    let palette = &branding.tokens.palette;
    let mark = std::str::from_utf8(crate::mark::on_dark_svg())?;
    canvas.picture(
        "mark",
        "azdocs",
        Rect::new(MARGIN - 4.0, 40.0, 44.0, 44.0),
        0.0,
        None,
        "",
        || Ok(crate::diagram::png::from_svg_transparent(mark, 0.25)?),
    )?;
    if facts.is_empty() {
        return Ok(());
    }
    const TOP: f64 = 442.0;
    const WIDTH: f64 = 600.0;
    canvas.rect(
        "Rule",
        Rect::new(MARGIN + 2.0, TOP, WIDTH, 0.75),
        0.0,
        &palette.covers.tone(tone).sheet_3,
        0.8,
    );
    let step = WIDTH / facts.len() as f64;
    for (index, fact) in facts.iter().enumerate() {
        canvas.words(
            &fact.label,
            Rect::new(
                MARGIN + 2.0 + step * index as f64,
                TOP + 14.0,
                step - 12.0,
                40.0,
            ),
            &[
                plain(&fact.label, 11.0, &palette.on_band),
                strong(&fact.value, 15.0, &palette.on_band),
            ],
        );
    }
    Ok(())
}

fn plain<'t>(value: &'t str, size: f64, color: &'t str) -> Words<'t> {
    Words {
        value,
        size,
        bold: false,
        color,
        tracking: 0.0,
    }
}

fn strong<'t>(value: &'t str, size: f64, color: &'t str) -> Words<'t> {
    Words {
        bold: true,
        ..plain(value, size, color)
    }
}

/// The one figure a slide is about, on the artwork at its left.
fn headline(canvas: &mut Canvas<'_>, branding: &BrandingContext, figure: &Fact, rest: &[Fact]) {
    let tokens = &branding.tokens;
    let ink = &tokens.palette.on_band;
    let width = HEADLINE_PANEL - 2.0 * 36.0;
    let size = (96.0 * width / text_width(&figure.value, 96.0, Weight::Bold))
        .min(96.0)
        .floor();
    const LINE: f64 = 26.0;
    let foot = SLIDE.1 - 44.0 - LINE * rest.len() as f64;
    let top = foot - 24.0 - 22.0 - size * 1.05;
    canvas.words(
        &figure.label,
        Rect::new(36.0, top, width + 20.0, size * 1.15),
        &[Words {
            tracking: f64::from(tokens.typography.title_tracking_em),
            ..strong(&figure.value, size, ink)
        }],
    );
    canvas.words(
        &figure.label,
        Rect::new(38.0, foot - 24.0 - 18.0, width, 24.0),
        &[plain(&figure.label, 18.0, ink)],
    );
    for (index, fact) in rest.iter().enumerate() {
        let y = foot + LINE * index as f64;
        let value = Rect::new(38.0, y, 72.0, 22.0);
        canvas.words(&fact.label, value, &[strong(&fact.value, 17.0, ink)]);
        canvas.words(
            &fact.label,
            Rect::new(38.0 + 76.0, y + 2.5, width - 76.0, 20.0),
            &[plain(&fact.label, 14.0, ink)],
        );
    }
}

/// How much room something can do with: the least it can be cut to at all,
/// the least that still says enough, what it takes, and the most it can fill.
#[derive(Debug, Clone, Copy)]
struct Needs {
    floor: f64,
    least: f64,
    natural: f64,
    most: f64,
}

impl Needs {
    fn total(items: &[Self]) -> Self {
        let gaps = GAP * items.len().saturating_sub(1) as f64;
        Self {
            floor: items.iter().map(|n| n.floor).sum::<f64>() + gaps,
            least: items.iter().map(|n| n.least).sum::<f64>() + gaps,
            natural: items.iter().map(|n| n.natural).sum::<f64>() + gaps,
            most: items.iter().map(|n| n.most).sum::<f64>() + gaps,
        }
    }
}

/// Divide `room` between things stacked with gaps, so that they fill it.
fn divide(room: f64, items: &[Needs]) -> Vec<f64> {
    let total = Needs::total(items);
    let blend = |from: fn(&Needs) -> f64, to: fn(&Needs) -> f64, low: f64, high: f64| {
        let share = if high > low {
            ((room - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        items
            .iter()
            .map(|n| from(n) + (to(n) - from(n)) * share)
            .collect::<Vec<_>>()
    };
    // Too little for all of them to say enough: the first keeps its place, as
    // the one the slide is about.
    if room < total.least {
        let mut spare = (room - total.floor).max(0.0);
        return items
            .iter()
            .map(|n| {
                let more = (n.least - n.floor).min(spare);
                spare -= more;
                n.floor + more
            })
            .collect();
    }
    if room < total.natural {
        return blend(|n| n.least, |n| n.natural, total.least, total.natural);
    }
    let mut heights = blend(|n| n.natural, |n| n.most, total.natural, total.most);
    let over = (room - total.most).max(0.0);
    let filled: f64 = heights.iter().sum();
    for height in &mut heights {
        *height += over * *height / filled.max(1.0);
    }
    heights
}

fn card_needs(branding: &BrandingContext, card: &Card, width: f64) -> Needs {
    let inner = (width - 2.0 * PAD) / UNIT;
    let [floor, least, natural, most] =
        figure::extent(&branding.tokens, card, inner).map(|units| units * UNIT + 2.0 * PAD);
    Needs {
        floor,
        least,
        natural,
        most,
    }
}

fn charts(
    canvas: &mut Canvas<'_>,
    branding: &BrandingContext,
    body: Rect,
    rows: &[Row],
) -> anyhow::Result<()> {
    let widths = |row: &Row| -> Vec<f64> {
        let room = body.width - GAP * row.len().saturating_sub(1) as f64;
        let whole: f64 = row.iter().map(|cell| cell.share).sum();
        row.iter().map(|cell| room * cell.share / whole).collect()
    };
    let stacked = |cell: &Cell, width: f64| -> Vec<Needs> {
        cell.cards
            .iter()
            .map(|card| card_needs(branding, card, width))
            .collect()
    };
    let needs: Vec<Needs> = rows
        .iter()
        .map(|row| {
            row.iter()
                .zip(widths(row))
                .map(|(cell, width)| Needs::total(&stacked(cell, width)))
                .reduce(|a, b| Needs {
                    floor: a.floor.max(b.floor),
                    least: a.least.max(b.least),
                    natural: a.natural.max(b.natural),
                    most: a.most.max(b.most),
                })
                .unwrap_or(Needs {
                    floor: 0.0,
                    least: 0.0,
                    natural: 0.0,
                    most: 0.0,
                })
        })
        .collect();
    let mut top = body.y;
    for (row, height) in rows.iter().zip(divide(body.height, &needs)) {
        let mut left = body.x;
        for (cell, width) in row.iter().zip(widths(row)) {
            let mut y = top;
            for (card, height) in cell.cards.iter().zip(divide(height, &stacked(cell, width))) {
                draw_card(canvas, branding, card, Rect::new(left, y, width, height))?;
                y += height + GAP;
            }
            left += width + GAP;
        }
        top += height + GAP;
    }
    Ok(())
}

fn draw_card(
    canvas: &mut Canvas<'_>,
    branding: &BrandingContext,
    card: &Card,
    at: Rect,
) -> anyhow::Result<()> {
    let tokens = &branding.tokens;
    let palette = &tokens.palette;
    let radius = f64::from(tokens.layout.radius_pt) * 1.35;
    canvas.card(at, radius, &palette.surface, &palette.ink);
    let words = &branding.labels.report.document.showing;
    let inside = at.inside(PAD);
    let drawing = figure::fit(
        tokens,
        &palette.surface,
        card,
        (inside.width / UNIT, inside.height / UNIT),
        &|shown, total| crate::labels::fill(words, &[("shown", &shown), ("total", &total)]),
    );
    let name = card
        .iter()
        .map(|panel| panel.title.as_str())
        .find(|title| !title.is_empty())
        .unwrap_or_default();
    canvas.chart(name, &figure::words(card), inside, &drawing.marks)
}

/// The first photograph large, and the rest beside it.
fn photographs(
    canvas: &mut Canvas<'_>,
    branding: &BrandingContext,
    body: Rect,
    shots: &[Shot],
) -> anyhow::Result<()> {
    let palette = &branding.tokens.palette;
    const CAPTION: f64 = 38.0;
    let places: Vec<Rect> = match shots.len() {
        0 => return Ok(()),
        1 => vec![Rect::new(body.x, body.y, body.width, body.height - CAPTION)],
        2 => {
            let width = (body.width - GAP) / 2.0;
            (0..2)
                .map(|n| {
                    Rect::new(
                        body.x + (width + GAP) * f64::from(n),
                        body.y,
                        width,
                        (body.height - CAPTION).min(width * 0.72),
                    )
                })
                .collect()
        }
        count => {
            let beside = (count - 1) as f64;
            let step = (body.height + 8.0) / beside;
            let small = step - 8.0 - CAPTION;
            let narrow = (small * 1.6).clamp(150.0, 270.0);
            let mut places = vec![Rect::new(
                body.x,
                body.y,
                body.width - narrow - GAP * 1.5,
                body.height - CAPTION,
            )];
            places.extend((0..count - 1).map(|n| {
                Rect::new(
                    body.x + body.width - narrow,
                    body.y + step * n as f64,
                    narrow,
                    small,
                )
            }));
            places
        }
    };
    let edge = format!(
        "<a:ln w=\"6350\"><a:solidFill>{}</a:solidFill></a:ln>",
        shapes::color(&palette.rule, 1.0, &[])
    );
    for (index, (shot, at)) in shots.iter().zip(places).enumerate() {
        let Ok(picture) = image::load_from_memory(&shot.png) else {
            tracing::warn!(site = %shot.caption, "skipping corrupt website image");
            continue;
        };
        canvas.picture(
            &format!("site {index} {}", shot.caption),
            &shot.caption,
            at,
            f64::from(branding.tokens.layout.radius_pt),
            Some((picture.width(), picture.height())),
            &edge,
            || Ok(shot.png.clone()),
        )?;
        canvas.words(
            &shot.caption,
            Rect::new(at.x, at.y + at.height + 6.0, at.width, CAPTION - 8.0),
            &[
                strong(&shot.caption, 12.0, &palette.ink),
                plain(&shot.detail, 11.0, &palette.muted),
            ],
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(floor: f64) -> Needs {
        Needs {
            floor,
            least: floor + 60.0,
            natural: floor + 100.0,
            most: floor + 160.0,
        }
    }

    #[test]
    fn unit_divide_fills_the_room_whatever_it_is() {
        let items = [needs(40.0), needs(80.0)];
        for room in [136.0, 180.0, 256.0, 300.0, 336.0, 420.0, 456.0, 700.0] {
            let heights = divide(room, &items);
            let filled = heights.iter().sum::<f64>() + GAP;
            assert!((filled - room).abs() < 0.01, "{room}: {heights:?}");
        }
    }

    #[test]
    fn unit_divide_gives_the_first_its_place_when_room_is_short() {
        let heights = divide(200.0, &[needs(40.0), needs(80.0)]);
        assert_eq!(heights, [100.0, 84.0]);
    }
}
