//! Shapes on one slide, in points. Charts arrive as the marks the printed
//! reports draw and leave as shapes, so they stay sharp at any size and can be
//! edited or recoloured in PowerPoint.

use std::fmt::Write as _;

use super::package::Media;
use crate::report::figure::{Anchor, LEADER, Mark, TRACK};
use crate::report::fonts::{Weight, text_width};

/// Points to a drawing unit. The reports print a unit at 0.71 points; a slide
/// is read from further away.
pub(super) const UNIT: f64 = 1.1;

/// How far below the top of its line a letter's baseline is, in ems. Office
/// takes it from the font; this is Arial's, and close for its neighbours.
const ASCENT: f64 = 0.905;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn inside(self, by: f64) -> Self {
        Self::new(
            self.x + by,
            self.y + by,
            self.width - 2.0 * by,
            self.height - 2.0 * by,
        )
    }

    pub fn xfrm(self, namespace: &str) -> String {
        format!("<{namespace}:xfrm>{}</{namespace}:xfrm>", self.place())
    }

    fn place(self) -> String {
        format!(
            "<a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>",
            emu(self.x),
            emu(self.y),
            emu(self.width.max(0.0)),
            emu(self.height.max(0.0))
        )
    }
}

pub(super) fn emu(points: f64) -> i64 {
    (points * 12_700.0).round() as i64
}

pub(super) fn text(value: &str) -> String {
    value
        .chars()
        // Control characters are not allowed in XML at all.
        .filter(|c| !c.is_control() || matches!(c, '\t'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn attr(value: &str) -> String {
    text(value).replace('"', "&quot;")
}

pub(super) fn hex(color: &str) -> String {
    color.trim_start_matches('#').to_ascii_uppercase()
}

/// Names a scheme colour when `value` is one, so changing the theme in
/// PowerPoint changes the charts too.
pub(super) fn color(value: &str, opacity: f64, scheme: &[(&'static str, String)]) -> String {
    let value = hex(value);
    let (tag, name) = match scheme.iter().find(|(_, hex)| *hex == value) {
        Some((name, _)) => ("schemeClr", (*name).to_owned()),
        None => ("srgbClr", value),
    };
    if opacity < 1.0 {
        format!(
            "<a:{tag} val=\"{name}\"><a:alpha val=\"{}\"/></a:{tag}>",
            (opacity * 100_000.0).round()
        )
    } else {
        format!("<a:{tag} val=\"{name}\"/>")
    }
}

/// Words in one style.
#[derive(Debug, Clone)]
pub(super) struct Words<'a> {
    pub value: &'a str,
    pub size: f64,
    pub bold: bool,
    pub color: &'a str,
    pub tracking: f64,
}

pub(super) struct Canvas<'m> {
    pub xml: String,
    /// Relationship id and media name. The first relationship is the layout.
    pub pictures: Vec<(String, String)>,
    media: &'m mut Media,
    scheme: Vec<(&'static str, String)>,
    next: u32,
}

impl<'m> Canvas<'m> {
    pub fn new(media: &'m mut Media, scheme: Vec<(&'static str, String)>) -> Self {
        Self {
            xml: String::new(),
            pictures: Vec::new(),
            media,
            scheme,
            next: 2,
        }
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn color(&self, value: &str, opacity: f64) -> String {
        color(value, opacity, &self.scheme)
    }

    fn fill(&self, value: &str, opacity: f64) -> String {
        format!("<a:solidFill>{}</a:solidFill>", self.color(value, opacity))
    }

    /// Fill in one of the layout's placeholders. `at` moves it from where the
    /// layout has it.
    pub fn placeholder(&mut self, kind: &str, name: &str, at: Option<Rect>, value: &str) {
        let id = self.id();
        let place = at.map(|at| at.xfrm("a")).unwrap_or_default();
        let _ = write!(
            self.xml,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr>{place}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-GB\" noProof=\"1\"/><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
            attr(name),
            text(value),
        );
    }

    /// Set the text just placed at a size of its own.
    pub fn resize_last(&mut self, points: f64) {
        const RUN: &str = "<a:rPr lang=\"en-GB\"";
        if let Some(at) = self.xml.rfind(RUN) {
            self.xml.insert_str(
                at + RUN.len(),
                &format!(" sz=\"{}\"", (points * 100.0).round()),
            );
        }
    }

    pub fn slide_number(&mut self, number: usize) {
        let id = self.id();
        let _ = write!(
            self.xml,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Slide number\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldNum\" sz=\"quarter\" idx=\"4\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}\" type=\"slidenum\"><a:rPr lang=\"en-GB\"/><a:t>{number}</a:t></a:fld><a:endParaRPr lang=\"en-GB\"/></a:p></p:txBody></p:sp>",
        );
    }

    /// Paragraphs in a box of their own.
    pub fn words(&mut self, name: &str, at: Rect, lines: &[Words<'_>]) {
        self.boxed(name, at, "l", true, lines);
    }

    fn boxed(&mut self, name: &str, at: Rect, align: &str, wrap: bool, lines: &[Words<'_>]) {
        let id = self.id();
        let paragraphs: String = lines
            .iter()
            .map(|line| {
                format!(
                    "<a:p><a:pPr algn=\"{align}\"/><a:r><a:rPr lang=\"en-GB\" sz=\"{}\" b=\"{}\" spc=\"{}\" noProof=\"1\">{}</a:rPr><a:t>{}</a:t></a:r></a:p>",
                    (line.size * 100.0).round(),
                    u8::from(line.bold),
                    (line.size * line.tracking * 100.0).round(),
                    self.fill(line.color, 1.0),
                    text(line.value),
                )
            })
            .collect();
        let _ = write!(
            self.xml,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"{}\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" rtlCol=\"0\" anchor=\"t\"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>",
            attr(name),
            at.xfrm("a"),
            if wrap { "square" } else { "none" },
        );
    }

    /// A shape with a fill. `adjust` is the preset's own setting.
    #[allow(clippy::too_many_arguments)] // One call per kind of shape.
    fn preset(
        &mut self,
        name: &str,
        preset: &str,
        adjust: &str,
        at: Rect,
        turn: i64,
        fill: &str,
        rest: &str,
    ) {
        let id = self.id();
        let turn = if turn == 0 {
            String::new()
        } else {
            format!(" rot=\"{turn}\"")
        };
        let _ = write!(
            self.xml,
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm{turn}>{}</a:xfrm><a:prstGeom prst=\"{preset}\"><a:avLst>{adjust}</a:avLst></a:prstGeom>{fill}{rest}</p:spPr></p:sp>",
            attr(name),
            at.place(),
        );
    }

    pub fn rect(&mut self, name: &str, at: Rect, radius: f64, fill: &str, opacity: f64) {
        let fill = self.fill(fill, opacity);
        let (preset, adjust) = rounded(at, radius);
        self.preset(name, preset, &adjust, at, 0, &fill, NO_LINE);
    }

    /// The panel charts stand on: a sheet lying on the slide.
    pub fn card(&mut self, at: Rect, radius: f64, fill: &str, shade: &str) {
        let shadow = format!(
            "{NO_LINE}<a:effectLst><a:outerShdw blurRad=\"{}\" dist=\"{}\" dir=\"5400000\" algn=\"t\" rotWithShape=\"0\">{}</a:outerShdw></a:effectLst>",
            emu(18.0),
            emu(4.0),
            self.color(shade, 0.09),
        );
        let fill = self.fill(fill, 1.0);
        let (preset, adjust) = rounded(at, radius);
        self.preset("Card", preset, &adjust, at, 0, &fill, &shadow);
    }

    /// A picture, cropped from the right and the foot to fill `at`.
    #[allow(clippy::too_many_arguments)] // As above.
    pub fn picture(
        &mut self,
        key: &str,
        alt: &str,
        at: Rect,
        radius: f64,
        size: Option<(u32, u32)>,
        rest: &str,
        make: impl FnOnce() -> anyhow::Result<Vec<u8>>,
    ) -> anyhow::Result<()> {
        let file = self.media.add(key, make)?;
        let relation = match self.pictures.iter().find(|(_, name)| *name == file) {
            Some((id, _)) => id.clone(),
            None => {
                let id = format!("rId{}", self.pictures.len() + 2);
                self.pictures.push((id.clone(), file));
                id
            }
        };
        let crop = size.map_or(String::new(), |(width, height)| {
            let wanted = at.width / at.height;
            let has = f64::from(width) / f64::from(height);
            let part = |share: f64| ((1.0 - share) * 100_000.0).round() as i64;
            if has > wanted {
                // Take as much from each side.
                let side = part(wanted / has) / 2;
                format!(" l=\"{side}\" r=\"{side}\"")
            } else {
                format!(" b=\"{}\"", part(has / wanted))
            }
        });
        let id = self.id();
        let (preset, adjust) = rounded(at, radius);
        let _ = write!(
            self.xml,
            "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture\" descr=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{relation}\"/><a:srcRect{crop}/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst=\"{preset}\"><a:avLst>{adjust}</a:avLst></a:prstGeom>{rest}</p:spPr></p:pic>",
            attr(alt),
            at.xfrm("a"),
        );
        Ok(())
    }

    /// A chart, as one group that a screen reader hears as `alt`.
    pub fn chart(&mut self, name: &str, alt: &str, at: Rect, marks: &[Mark]) -> anyhow::Result<()> {
        let id = self.id();
        let _ = write!(
            self.xml,
            "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"{id}\" name=\"{}\" descr=\"{}\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm>{place}{}</a:xfrm></p:grpSpPr>",
            attr(name),
            attr(alt),
            at.place()
                .replace("a:off", "a:chOff")
                .replace("a:ext", "a:chExt"),
            place = at.place(),
        );
        for mark in marks {
            self.mark(at, mark)?;
        }
        self.xml.push_str("</p:grpSp>");
        Ok(())
    }

    fn mark(&mut self, origin: Rect, mark: &Mark) -> anyhow::Result<()> {
        let rect = |x: f64, y: f64, width: f64, height: f64| {
            Rect::new(
                origin.x + x * UNIT,
                origin.y + y * UNIT,
                width * UNIT,
                height * UNIT,
            )
        };
        match mark {
            Mark::Text {
                x,
                y,
                size,
                weight,
                fill,
                anchor,
                value,
            } => {
                let points = size * UNIT;
                let width = text_width(value, *size, *weight) + 2.0;
                let (left, align) = match anchor {
                    Anchor::Start => (*x, "l"),
                    Anchor::Middle => (x - width / 2.0, "ctr"),
                    Anchor::End => (x - width, "r"),
                };
                let at = rect(left, y - size * ASCENT, width, size * 1.2);
                self.boxed(
                    value,
                    at,
                    align,
                    false,
                    &[Words {
                        value,
                        size: points,
                        bold: *weight != Weight::Regular,
                        color: fill,
                        tracking: 0.0,
                    }],
                );
            }
            Mark::Rect {
                x,
                y,
                width,
                height,
                radius,
                fill,
                opacity,
            } => self.rect(
                "Shape",
                rect(*x, *y, *width, *height),
                radius * UNIT,
                fill,
                *opacity,
            ),
            Mark::Bar {
                x,
                y,
                length,
                thick,
                radius,
                fill,
                opacity,
            } => {
                // The preset rounds its two top corners, so it stands on end
                // and is turned a quarter to the right.
                let lying = rect(*x, *y, *length, *thick);
                let (cx, cy) = (lying.x + lying.width / 2.0, lying.y + lying.height / 2.0);
                let standing = Rect::new(
                    cx - lying.height / 2.0,
                    cy - lying.width / 2.0,
                    lying.height,
                    lying.width,
                );
                let short = lying.width.min(lying.height).max(0.01);
                let adjust = format!(
                    "<a:gd name=\"adj1\" fmla=\"val {}\"/><a:gd name=\"adj2\" fmla=\"val 0\"/>",
                    (radius * UNIT / short * 100_000.0).round().min(50_000.0)
                );
                let fill = self.fill(fill, *opacity);
                self.preset(
                    "Bar",
                    "round2SameRect",
                    &adjust,
                    standing,
                    5_400_000,
                    &fill,
                    NO_LINE,
                );
            }
            Mark::Ring {
                cx,
                cy,
                radius,
                stroke,
                share,
                color,
            } => {
                let at = rect(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
                let line = |canvas: &Self, opacity: f64| {
                    format!(
                        "<a:ln w=\"{}\" cap=\"rnd\">{}<a:round/></a:ln>",
                        emu(stroke * UNIT),
                        canvas.fill(color, opacity)
                    )
                };
                let track = line(self, TRACK);
                self.preset("Whole", "ellipse", "", at, 0, "<a:noFill/>", &track);
                let whole = line(self, 1.0);
                if *share >= 1.0 {
                    self.preset("Share", "ellipse", "", at, 0, "<a:noFill/>", &whole);
                } else if *share > 0.0 {
                    // Clockwise from the top, in sixty-thousandths of a degree.
                    let end = ((270.0 + 360.0 * share) % 360.0 * 60_000.0).round();
                    let adjust = format!(
                        "<a:gd name=\"adj1\" fmla=\"val 16200000\"/><a:gd name=\"adj2\" fmla=\"val {end}\"/>"
                    );
                    self.preset("Share", "arc", &adjust, at, 0, "<a:noFill/>", &whole);
                }
            }
            Mark::Line { from, to, color } => {
                let id = self.id();
                let at = rect(
                    from.0.min(to.0),
                    from.1.min(to.1),
                    (from.0 - to.0).abs(),
                    (from.1 - to.1).abs(),
                );
                let turned = if (from.0 < to.0) == (from.1 < to.1) {
                    ""
                } else {
                    " flipV=\"1\""
                };
                let _ = write!(
                    self.xml,
                    "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"{id}\" name=\"Line\"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm{turned}>{}</a:xfrm><a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom><a:ln w=\"{}\">{}</a:ln></p:spPr></p:cxnSp>",
                    at.place(),
                    emu(LEADER * UNIT),
                    self.fill(color, 1.0),
                );
            }
            Mark::Map {
                x,
                y,
                width,
                height,
                svg,
            } => self.picture(
                &format!("map {width} {svg}"),
                "",
                rect(*x, *y, *width, *height),
                0.0,
                None,
                "",
                || Ok(crate::diagram::png::from_svg_transparent(svg, 2.5)?),
            )?,
            Mark::Icon {
                x,
                y,
                size,
                azure_type,
            } => self.picture(
                &format!("icon {azure_type}"),
                "",
                rect(*x, *y, *size, *size),
                0.0,
                None,
                "",
                || icon(azure_type),
            )?,
        }
        Ok(())
    }
}

/// The stock icon, large enough for any size a slide shows it at.
fn icon(azure_type: &str) -> anyhow::Result<Vec<u8>> {
    let framed = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"128\" height=\"128\"><image width=\"128\" height=\"128\" href=\"{}\"/></svg>",
        crate::diagram::icons::svg_data_uri(azure_type)
    );
    Ok(crate::diagram::png::from_svg_transparent(&framed, 1.0)?)
}

const NO_LINE: &str = "<a:ln><a:noFill/></a:ln>";

fn rounded(at: Rect, radius: f64) -> (&'static str, String) {
    let short = at.width.min(at.height);
    if radius <= 0.0 || short <= 0.0 {
        return ("rect", String::new());
    }
    (
        "roundRect",
        format!(
            "<a:gd name=\"adj\" fmla=\"val {}\"/>",
            (radius / short * 100_000.0).round().min(50_000.0)
        ),
    )
}
