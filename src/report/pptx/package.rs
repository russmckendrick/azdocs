//! The parts of a presentation file that say nothing about the estate: the
//! theme, the master and its layouts, the notes master and the bookkeeping
//! that ties them together.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use anyhow::Context;
use zip::write::SimpleFileOptions;

use super::shapes::{Rect, attr, emu, text};
use crate::report::theme::{ThemeTokens, Tone};

/// The slide in points: 16 by 9, as PowerPoint makes it.
pub(super) const SLIDE: (f64, f64) = (960.0, 540.0);
pub(super) const MARGIN: f64 = 48.0;

const NAMESPACES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const ROOT: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
const COLOR_MAP: &str = "bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"";

/// A kind of slide, for each tone that uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Layout {
    Cover(Tone),
    Headline(Tone),
    Charts(Tone),
}

/// Sizes and places every slide of a layout shares.
#[derive(Debug, Clone, Copy)]
pub(super) struct Frame {
    pub topic: Option<Rect>,
    pub title: Rect,
    pub title_pt: f64,
    pub lead: Rect,
    pub lead_pt: f64,
}

pub(super) const HEADLINE_PANEL: f64 = 312.0;
/// A cover title keeps clear of the artwork's sheets.
pub(super) const COVER_TITLE: f64 = 510.0;

pub(super) fn frame(layout: Layout, tokens: &ThemeTokens, cover_pt: f64) -> Frame {
    let title_pt = (f64::from(tokens.typography.h1_pt) * 1.17).round();
    let (x, width) = match layout {
        Layout::Cover(_) => {
            return Frame {
                topic: None,
                title: Rect::new(MARGIN, 150.0, COVER_TITLE, 210.0),
                title_pt: cover_pt,
                lead: Rect::new(MARGIN + 2.0, 368.0, 560.0, 48.0),
                lead_pt: 18.0,
            };
        }
        Layout::Headline(_) => (
            HEADLINE_PANEL + 36.0,
            SLIDE.0 - HEADLINE_PANEL - 36.0 - MARGIN,
        ),
        Layout::Charts(_) => (MARGIN, SLIDE.0 - 2.0 * MARGIN),
    };
    Frame {
        topic: Some(Rect::new(x, 30.0, width, 17.0)),
        title: Rect::new(x, 48.0, width, title_pt * 1.2),
        title_pt,
        lead: Rect::new(x, 48.0 + title_pt * 1.2 + 4.0, width, 20.0),
        lead_pt: 14.0,
    }
}

/// Pictures by what they show, so one used twice is stored once.
#[derive(Default)]
pub(super) struct Media {
    files: Vec<Vec<u8>>,
    by_key: BTreeMap<String, usize>,
}

impl Media {
    /// The part name of the picture called `key`, made on first use.
    pub fn add(
        &mut self,
        key: &str,
        make: impl FnOnce() -> anyhow::Result<Vec<u8>>,
    ) -> anyhow::Result<String> {
        let index = match self.by_key.get(key) {
            Some(index) => *index,
            None => {
                self.files.push(make()?);
                self.by_key.insert(key.to_owned(), self.files.len());
                self.files.len()
            }
        };
        Ok(format!("image{index}.png"))
    }
}

/// A slide's own part and what it refers to.
pub(super) struct SlidePart {
    pub layout: Layout,
    pub section: String,
    pub shapes: String,
    /// Media names, by the relationship id a shape uses.
    pub pictures: Vec<(String, String)>,
    pub notes: Vec<String>,
}

pub(super) struct Presentation<'a> {
    pub title: &'a str,
    pub company: &'a str,
    pub created_at: &'a str,
    pub cover_pt: f64,
    pub slides: Vec<SlidePart>,
    pub media: Media,
    /// What each layout is called in PowerPoint's own menus.
    pub layout_name: &'a dyn Fn(Layout) -> String,
}

/// The colours a reader can change in one place, in the order the file lists
/// them. A shape whose colour is one of these refers to it by name.
pub(super) fn scheme(tokens: &ThemeTokens, tone: Tone) -> [(&'static str, &'static str, &str); 12] {
    let palette = &tokens.palette;
    [
        ("dk1", "tx1", &palette.ink),
        ("lt1", "bg1", &palette.surface),
        ("dk2", "tx2", &palette.covers.tone(tone).bottom),
        ("lt2", "bg2", &palette.card),
        ("accent1", "accent1", &palette.bar),
        ("accent2", "accent2", &palette.series.network),
        ("accent3", "accent3", &palette.series.data),
        ("accent4", "accent4", &palette.series.identity),
        ("accent5", "accent5", &palette.series.integration),
        ("accent6", "accent6", &palette.series.monitoring),
        ("hlink", "hlink", &palette.accent),
        ("folHlink", "folHlink", &palette.muted),
    ]
}

impl Presentation<'_> {
    pub fn pack(self, tokens: &ThemeTokens, tone: Tone) -> anyhow::Result<Vec<u8>> {
        let mut layouts: Vec<Layout> = self.slides.iter().map(|slide| slide.layout).collect();
        layouts.sort();
        layouts.dedup();
        let mut media = self.media;
        let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
        let mut put =
            |name: String, xml: String| parts.push((name, (HEAD.to_owned() + &xml).into_bytes()));

        put("ppt/theme/theme1.xml".into(), theme(tokens, tone));
        put("ppt/theme/theme2.xml".into(), theme(tokens, tone));
        put(
            "ppt/slideMasters/slideMaster1.xml".into(),
            master(tokens, tone, layouts.len()),
        );
        let mut rels: Vec<(String, String)> = (1..=layouts.len())
            .map(|n| {
                (
                    "slideLayout".to_owned(),
                    format!("../slideLayouts/slideLayout{n}.xml"),
                )
            })
            .collect();
        rels.push(("theme".into(), "../theme/theme1.xml".into()));
        put(
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
            relationships(&rels),
        );

        for (index, layout) in layouts.iter().enumerate() {
            let art = match layout {
                Layout::Cover(tone) | Layout::Headline(tone) => tokens
                    .slide_art
                    .get(tone)
                    .map(|svg| {
                        media.add(&format!("art {}", tone.key()), || {
                            Ok(crate::diagram::png::from_svg(svg, 1.2)?)
                        })
                    })
                    .transpose()?,
                Layout::Charts(_) => None,
            };
            let name = (self.layout_name)(*layout);
            let n = index + 1;
            put(
                format!("ppt/slideLayouts/slideLayout{n}.xml"),
                layout_xml(*layout, &name, tokens, self.cover_pt, art.is_some()),
            );
            let mut rels = vec![(
                "slideMaster".to_owned(),
                "../slideMasters/slideMaster1.xml".to_owned(),
            )];
            rels.extend(art.map(|file| ("image".to_owned(), format!("../media/{file}"))));
            put(
                format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"),
                relationships(&rels),
            );
        }

        put("ppt/notesMasters/notesMaster1.xml".into(), notes_master());
        put(
            "ppt/notesMasters/_rels/notesMaster1.xml.rels".into(),
            relationships(&[("theme".into(), "../theme/theme2.xml".into())]),
        );

        for (index, slide) in self.slides.iter().enumerate() {
            let n = index + 1;
            put(
                format!("ppt/slides/slide{n}.xml"),
                format!(
                    "<p:sld {NAMESPACES}><p:cSld><p:spTree>{ROOT}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
                    slide.shapes
                ),
            );
            let at = layouts.iter().position(|l| *l == slide.layout).unwrap_or(0) + 1;
            let mut rels = vec![(
                "slideLayout".to_owned(),
                format!("../slideLayouts/slideLayout{at}.xml"),
            )];
            for (_, file) in &slide.pictures {
                rels.push(("image".into(), format!("../media/{file}")));
            }
            rels.push((
                "notesSlide".into(),
                format!("../notesSlides/notesSlide{n}.xml"),
            ));
            put(
                format!("ppt/slides/_rels/slide{n}.xml.rels"),
                relationships(&rels),
            );
            put(
                format!("ppt/notesSlides/notesSlide{n}.xml"),
                notes(&slide.notes),
            );
            put(
                format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"),
                relationships(&[
                    (
                        "notesMaster".into(),
                        "../notesMasters/notesMaster1.xml".into(),
                    ),
                    ("slide".into(), format!("../slides/slide{n}.xml")),
                ]),
            );
        }

        let count = self.slides.len();
        let mut rels = vec![(
            "slideMaster".to_owned(),
            "slideMasters/slideMaster1.xml".to_owned(),
        )];
        rels.extend((1..=count).map(|n| ("slide".to_owned(), format!("slides/slide{n}.xml"))));
        for (kind, target) in [
            ("notesMaster", "notesMasters/notesMaster1.xml"),
            ("presProps", "presProps.xml"),
            ("viewProps", "viewProps.xml"),
            ("theme", "theme/theme1.xml"),
            ("tableStyles", "tableStyles.xml"),
        ] {
            rels.push((kind.to_owned(), target.to_owned()));
        }
        put(
            "ppt/_rels/presentation.xml.rels".into(),
            relationships(&rels),
        );
        put("ppt/presentation.xml".into(), presentation(&self.slides));
        put(
            "ppt/presProps.xml".into(),
            format!("<p:presentationPr {NAMESPACES}/>"),
        );
        put(
            "ppt/viewProps.xml".into(),
            format!(
                "<p:viewPr {NAMESPACES}><p:normalViewPr><p:restoredLeft sz=\"15620\"/><p:restoredTop sz=\"84000\"/></p:normalViewPr></p:viewPr>"
            ),
        );
        put(
            "ppt/tableStyles.xml".into(),
            "<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}\"/>".into(),
        );
        put(
            "docProps/core.xml".into(),
            core(self.title, self.company, self.created_at),
        );
        put(
            "docProps/app.xml".into(),
            format!(
                "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>azdocs</Application><PresentationFormat>Widescreen</PresentationFormat><Slides>{count}</Slides><Notes>{count}</Notes><Company>{}</Company></Properties>",
                text(self.company)
            ),
        );
        put("_rels/.rels".into(), root_relationships());
        let types = content_types(
            &parts
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
        );

        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        // A fixed time, so one snapshot gives one file.
        let options = SimpleFileOptions::default()
            .last_modified_time(zip::DateTime::default())
            .compression_method(zip::CompressionMethod::Deflated);
        archive.start_file("[Content_Types].xml", options)?;
        archive.write_all(HEAD.as_bytes())?;
        archive.write_all(types.as_bytes())?;
        parts.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (name, bytes) in parts {
            archive.start_file(name, options)?;
            archive.write_all(&bytes)?;
        }
        for (index, bytes) in media.files.iter().enumerate() {
            archive.start_file(
                format!("ppt/media/image{}.png", index + 1),
                options.compression_method(zip::CompressionMethod::Stored),
            )?;
            archive.write_all(bytes)?;
        }
        Ok(archive
            .finish()
            .context("packing the presentation")?
            .into_inner())
    }
}

/// `rId1` and on, in the order given.
fn relationships(items: &[(String, String)]) -> String {
    let mut out = String::from(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (index, (kind, target)) in items.iter().enumerate() {
        let _ = write!(
            out,
            "<Relationship Id=\"rId{}\" Type=\"{RELATIONSHIPS}/{kind}\" Target=\"{target}\"/>",
            index + 1
        );
    }
    out + "</Relationships>"
}

fn root_relationships() -> String {
    format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{RELATIONSHIPS}/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"{RELATIONSHIPS}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    )
}

fn content_types(parts: &[&str]) -> String {
    const MAIN: &str = "application/vnd.openxmlformats-officedocument.presentationml";
    let mut out = String::from(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/>",
    );
    for part in parts {
        let kind = if part.ends_with(".rels") {
            continue;
        } else if part.starts_with("ppt/theme/") {
            "application/vnd.openxmlformats-officedocument.theme+xml".to_owned()
        } else if *part == "docProps/core.xml" {
            "application/vnd.openxmlformats-package.core-properties+xml".to_owned()
        } else if *part == "docProps/app.xml" {
            "application/vnd.openxmlformats-officedocument.extended-properties+xml".to_owned()
        } else if *part == "ppt/presentation.xml" {
            format!("{MAIN}.presentation.main+xml")
        } else {
            let file = part.rsplit('/').next().unwrap_or(part);
            let name = file
                .trim_end_matches(".xml")
                .trim_end_matches(|c: char| c.is_ascii_digit());
            format!("{MAIN}.{name}+xml")
        };
        let _ = write!(
            out,
            "<Override PartName=\"/{part}\" ContentType=\"{kind}\"/>"
        );
    }
    out + "</Types>"
}

fn core(title: &str, company: &str, created_at: &str) -> String {
    let created = chrono::DateTime::parse_from_rfc3339(created_at)
        .map(|at| at.to_utc().format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|_| "1980-01-01T00:00:00Z".to_owned());
    let creator = if company.is_empty() {
        "azdocs"
    } else {
        company
    };
    format!(
        "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{created}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{created}</dcterms:modified></cp:coreProperties>",
        text(title),
        text(creator),
    )
}

fn presentation(slides: &[SlidePart]) -> String {
    let mut ids = String::new();
    let mut sections: Vec<(&str, String)> = Vec::new();
    for (index, slide) in slides.iter().enumerate() {
        let id = 256 + index;
        let _ = write!(ids, "<p:sldId id=\"{id}\" r:id=\"rId{}\"/>", index + 2);
        let entry = format!("<p14:sldId id=\"{id}\"/>");
        match sections.last_mut() {
            Some((name, list)) if *name == slide.section => list.push_str(&entry),
            _ => sections.push((&slide.section, entry)),
        }
    }
    let sections: String = sections
        .iter()
        .enumerate()
        .map(|(index, (name, list))| {
            format!(
                "<p14:section name=\"{}\" id=\"{{00000000-0000-4000-8000-{:012X}}}\"><p14:sldIdLst>{list}</p14:sldIdLst></p14:section>",
                attr(name),
                index + 1
            )
        })
        .collect();
    let notes = slides.len() + 2;
    format!(
        "<p:presentation {NAMESPACES} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id=\"rId{notes}\"/></p:notesMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle>{}</p:defaultTextStyle><p:extLst><p:ext uri=\"{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}\"><p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">{sections}</p14:sectionLst></p:ext></p:extLst></p:presentation>",
        emu(SLIDE.0),
        emu(SLIDE.1),
        level("lvl1pPr", 14.0, "tx1", "+mn-lt", false, 0.0),
    )
}

/// One level of text, without a bullet.
fn level(name: &str, points: f64, color: &str, font: &str, bold: bool, tracking_em: f64) -> String {
    format!(
        "<a:{name} marL=\"0\" indent=\"0\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"100000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"0\"/></a:spcBef><a:buNone/><a:defRPr sz=\"{}\" b=\"{}\" kern=\"1200\" spc=\"{}\"><a:solidFill><a:schemeClr val=\"{color}\"/></a:solidFill><a:latin typeface=\"{font}\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:{name}>",
        (points * 100.0).round(),
        u8::from(bold),
        (points * tracking_em * 100.0).round(),
    )
}

/// The same style in a colour the theme has no name for. The theme's link
/// colours would do for some, but PowerPoint underlines text that uses them.
fn paint(style: String, hex: &str) -> String {
    let start = style.find("<a:solidFill>").unwrap_or(0);
    let end = style.find("</a:defRPr>").unwrap_or(0);
    let after = style[start..end]
        .find("</a:solidFill>")
        .map_or(start, |at| start + at + "</a:solidFill>".len());
    format!("{}{}{}", &style[..start], solid(hex), &style[after..])
}

/// Letters of a large title sit closer; Word and PowerPoint set the same face,
/// so both take the theme's value.
fn tracking(tokens: &ThemeTokens) -> f64 {
    f64::from(tokens.typography.title_tracking_em) * 0.7
}

/// A placeholder on a layout or the master, with the style of its text.
fn holder(
    id: u32,
    name: &str,
    kind: &str,
    at: Rect,
    anchor: &str,
    style: &str,
    prompt: &str,
) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr vert=\"horz\" wrap=\"square\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"{anchor}\"><a:normAutofit/></a:bodyPr><a:lstStyle>{style}</a:lstStyle>{prompt}</p:txBody></p:sp>",
        attr(name),
        at.xfrm("a"),
    )
}

fn prompt(name: &str) -> String {
    format!(
        "<a:p><a:r><a:rPr lang=\"en-GB\"/><a:t>{}</a:t></a:r></a:p>",
        text(name)
    )
}

const NUMBER: &str = "<a:p><a:fld id=\"{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}\" type=\"slidenum\"><a:rPr lang=\"en-GB\"/><a:t>‹#›</a:t></a:fld><a:endParaRPr lang=\"en-GB\"/></a:p>";

/// Where the line at the foot of a slide stands, and its number.
pub(super) fn footer(layout: Layout) -> (Rect, Rect) {
    let left = match layout {
        Layout::Headline(_) => HEADLINE_PANEL + 36.0,
        _ => MARGIN,
    };
    (
        Rect::new(left, 510.0, 460.0, 14.0),
        Rect::new(SLIDE.0 - MARGIN - 60.0, 510.0, 60.0, 14.0),
    )
}

fn master(tokens: &ThemeTokens, tone: Tone, layouts: usize) -> String {
    let at = frame(Layout::Charts(tone), tokens, 0.0);
    let (foot, number) = footer(Layout::Charts(tone));
    let muted = |style: String| paint(style, &tokens.palette.muted);
    let small = muted(level("lvl1pPr", 10.0, "tx1", "+mn-lt", false, 0.0));
    let end = small.replace("algn=\"l\"", "algn=\"r\"");
    let bold = tokens.typography.heading_weight >= 600;
    let ids: String = (0..layouts)
        .map(|n| {
            format!(
                "<p:sldLayoutId id=\"{}\" r:id=\"rId{}\"/>",
                2_147_483_649_u64 + n as u64,
                n + 1
            )
        })
        .collect();
    format!(
        "<p:sldMaster {NAMESPACES}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val=\"bg2\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{ROOT}{}{}{}{}</p:spTree></p:cSld><p:clrMap {COLOR_MAP}/><p:sldLayoutIdLst>{ids}</p:sldLayoutIdLst><p:hf hdr=\"0\" dt=\"0\"/><p:txStyles><p:titleStyle>{}</p:titleStyle><p:bodyStyle>{}</p:bodyStyle><p:otherStyle>{}</p:otherStyle></p:txStyles></p:sldMaster>",
        holder(
            2,
            "Title",
            "type=\"title\"",
            at.title,
            "t",
            "",
            &prompt("Title")
        ),
        holder(
            3,
            "Text",
            "type=\"body\" idx=\"1\"",
            at.lead,
            "t",
            "",
            &prompt("Text")
        ),
        holder(
            4,
            "Footer",
            "type=\"ftr\" sz=\"quarter\" idx=\"3\"",
            foot,
            "ctr",
            &small,
            "<a:p><a:endParaRPr lang=\"en-GB\"/></a:p>"
        ),
        holder(
            5,
            "Slide number",
            "type=\"sldNum\" sz=\"quarter\" idx=\"4\"",
            number,
            "ctr",
            &end,
            NUMBER
        ),
        level(
            "lvl1pPr",
            at.title_pt,
            "tx1",
            "+mj-lt",
            bold,
            tracking(tokens)
        ),
        muted(level("lvl1pPr", at.lead_pt, "tx1", "+mn-lt", false, 0.0)),
        level("lvl1pPr", 14.0, "tx1", "+mn-lt", false, 0.0),
    )
}

fn layout_xml(
    layout: Layout,
    name: &str,
    tokens: &ThemeTokens,
    cover_pt: f64,
    art: bool,
) -> String {
    let at = frame(layout, tokens, cover_pt);
    let on_band = &tokens.palette.on_band;
    let (background, shapes) = match layout {
        Layout::Cover(tone) => {
            let fill = if art {
                "<a:blipFill dpi=\"0\" rotWithShape=\"1\"><a:blip r:embed=\"rId2\"/><a:srcRect/><a:stretch><a:fillRect/></a:stretch></a:blipFill>".to_owned()
            } else {
                solid(&tokens.palette.covers.tone(tone).top)
            };
            let bold = tokens.typography.title_weight >= 600;
            (
                format!("<p:bg><p:bgPr>{fill}<a:effectLst/></p:bgPr></p:bg>"),
                holder(
                    2,
                    "Title",
                    "type=\"ctrTitle\"",
                    at.title,
                    "b",
                    &paint(
                        level(
                            "lvl1pPr",
                            at.title_pt,
                            "bg1",
                            "+mj-lt",
                            bold,
                            f64::from(tokens.typography.title_tracking_em),
                        ),
                        on_band,
                    )
                    .replace("<a:spcPct val=\"100000\"/>", "<a:spcPct val=\"90000\"/>"),
                    &prompt("Title"),
                ) + &holder(
                    3,
                    "Subtitle",
                    "type=\"subTitle\" idx=\"1\"",
                    at.lead,
                    "t",
                    &paint(
                        level("lvl1pPr", at.lead_pt, "bg1", "+mn-lt", false, 0.0),
                        on_band,
                    ),
                    &prompt("Subtitle"),
                ),
            )
        }
        Layout::Headline(tone) | Layout::Charts(tone) => {
            let mut shapes = String::new();
            if matches!(layout, Layout::Headline(_)) {
                let panel = Rect::new(0.0, 0.0, HEADLINE_PANEL, SLIDE.1);
                shapes.push_str(&if art {
                    // The part of the artwork that is dark at its foot.
                    let left = 0.335;
                    let shown = HEADLINE_PANEL / SLIDE.0;
                    format!(
                        "<p:pic><p:nvPicPr><p:cNvPr id=\"9\" name=\"Artwork\" descr=\"\"><a:extLst><a:ext uri=\"{{C183D7F6-B498-43B3-948B-1728B52AA6E4}}\"><adec:decorative xmlns:adec=\"http://schemas.microsoft.com/office/drawing/2017/decorative\" val=\"1\"/></a:ext></a:extLst></p:cNvPr><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr userDrawn=\"1\"/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/><a:srcRect l=\"{}\" r=\"{}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
                        (left * 100_000.0_f64).round(),
                        ((1.0 - left - shown) * 100_000.0).round(),
                        panel.xfrm("a"),
                    )
                } else {
                    format!(
                        "<p:sp><p:nvSpPr><p:cNvPr id=\"9\" name=\"Panel\"/><p:cNvSpPr/><p:nvPr userDrawn=\"1\"/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{}<a:ln><a:noFill/></a:ln></p:spPr></p:sp>",
                        panel.xfrm("a"),
                        solid(&tokens.palette.covers.tone(tone).top),
                    )
                });
            }
            shapes.push_str(&holder(
                2,
                "Title",
                "type=\"title\"",
                at.title,
                "t",
                "",
                &prompt("Title"),
            ));
            shapes.push_str(&holder(
                3,
                "Lead",
                "type=\"body\" idx=\"1\"",
                at.lead,
                "t",
                "",
                &prompt("Text"),
            ));
            if let Some(topic) = at.topic {
                shapes.push_str(&holder(
                    6,
                    "Topic",
                    "type=\"body\" sz=\"quarter\" idx=\"10\"",
                    topic,
                    "t",
                    &paint(
                        level("lvl1pPr", 12.0, "tx1", "+mn-lt", true, 0.0),
                        &tokens.palette.covers.tone(tone).top,
                    ),
                    &prompt("Topic"),
                ));
            }
            let (foot, number) = footer(layout);
            shapes.push_str(&holder(
                4,
                "Footer",
                "type=\"ftr\" sz=\"quarter\" idx=\"3\"",
                foot,
                "ctr",
                "",
                "<a:p><a:endParaRPr lang=\"en-GB\"/></a:p>",
            ));
            shapes.push_str(&holder(
                5,
                "Slide number",
                "type=\"sldNum\" sz=\"quarter\" idx=\"4\"",
                number,
                "ctr",
                "",
                NUMBER,
            ));
            (String::new(), shapes)
        }
    };
    let kind = if matches!(layout, Layout::Cover(_)) {
        "type=\"title\""
    } else {
        "userDrawn=\"1\""
    };
    format!(
        "<p:sldLayout {NAMESPACES} {kind} preserve=\"1\"><p:cSld name=\"{}\">{background}<p:spTree>{ROOT}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        attr(name)
    )
}

fn solid(hex: &str) -> String {
    format!(
        "<a:solidFill>{}</a:solidFill>",
        super::shapes::color(hex, 1.0, &[])
    )
}

fn notes_master() -> String {
    format!(
        "<p:notesMaster {NAMESPACES}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{ROOT}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\" idx=\"2\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"1143000\"/><a:ext cx=\"5486400\" cy=\"3086100\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln w=\"12700\"><a:solidFill><a:prstClr val=\"black\"/></a:solidFill></a:ln></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" sz=\"quarter\" idx=\"3\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"4400550\"/><a:ext cx=\"5486400\" cy=\"3600450\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\"/><a:lstStyle/>{}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMap {COLOR_MAP}/><p:notesStyle>{}</p:notesStyle></p:notesMaster>",
        prompt("Notes"),
        level("lvl1pPr", 12.0, "tx1", "+mn-lt", false, 0.0),
    )
}

fn notes(paragraphs: &[String]) -> String {
    let body: String = if paragraphs.is_empty() {
        "<a:p><a:endParaRPr lang=\"en-GB\"/></a:p>".to_owned()
    } else {
        paragraphs.iter().map(|line| prompt(line)).collect()
    };
    format!(
        "<p:notes {NAMESPACES}><p:cSld><p:spTree>{ROOT}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{body}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
    )
}

fn theme(tokens: &ThemeTokens, tone: Tone) -> String {
    let colors: String = scheme(tokens, tone)
        .iter()
        .map(|(slot, _, hex)| {
            format!(
                "<a:{slot}><a:srgbClr val=\"{}\"/></a:{slot}>",
                super::shapes::hex(hex)
            )
        })
        .collect();
    let font = |name: &str| {
        format!(
            "<a:latin typeface=\"{}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>",
            attr(name)
        )
    };
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = |width: u32| {
        format!(
            "<a:ln w=\"{width}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\">{fill}<a:prstDash val=\"solid\"/></a:ln>"
        )
    };
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{name}\"><a:themeElements><a:clrScheme name=\"{name}\">{colors}</a:clrScheme><a:fontScheme name=\"{name}\"><a:majorFont>{}</a:majorFont><a:minorFont>{}</a:minorFont></a:fontScheme><a:fmtScheme name=\"{name}\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        font(&tokens.typography.docx_serif),
        font(&tokens.typography.docx_sans),
        line(6350),
        line(12700),
        line(19050),
        name = attr(&tokens.title),
    )
}
