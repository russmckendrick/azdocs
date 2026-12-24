//! draw.io files: one picture on a sheet of its own, or a workbook of them.
//!
//! Every sheet has the same furniture. A heading names it, the drawing hangs
//! below with room on every side, and the foot carries the mark, the key and
//! the date of the snapshot.

mod index;

use quick_xml::events::{BytesDecl, BytesStart, Event};
use quick_xml::writer::Writer;

use super::callouts::{self, Callout, Placed};
use super::graph::{EdgeStyle, EstateGraph, Node, NodeKind, has_aggregates, legend_kinds};
use super::icons;
use super::layout::{self, Placement};
use super::page::{DiagramDetail, Rung};
use super::route;
use super::svg::{self, EDGE_LABEL, LINK, ROW_INSET, TEXT_PRIMARY, TEXT_SECONDARY, escape};
use super::text::{ellipsize, fit_font, fit_lines, text_width};
use crate::labels::DiagramLabels;

pub use index::{Fact, GroupCard, GroupRow, Index, Look, Start};

/// Guard against a cycle in the parent chain; real graphs nest three deep.
const MAX_DEPTH: usize = 8;

/// Gap between a container's left edge and its stencil, and between a header
/// and the container's right edge.
const HEADER_INSET: f64 = 12.0;

/// Room around everything on a sheet. draw.io starts a second page for
/// anything drawn left of or above the first one.
const MARGIN: f64 = 40.0;
/// From the top of the sheet to the drawing.
const HEADING: f64 = 128.0;
/// From the foot of the drawing to the foot of the sheet.
const FOOT: f64 = 88.0;
/// Wide enough for the heading beside its links, and for the key.
const NARROWEST: f64 = 820.0;
/// The mark's blue, for what can be clicked.
const ACCENT: &str = "#0754BD";
/// Nothing on the furniture is dragged about by accident.
const LOCKED: &str = "movable=0;resizable=0;deletable=0;connectable=0;";

/// A draw.io file: its sheets in tab order.
pub struct Book<'a> {
    pub sheets: Vec<Sheet<'a>>,
    /// At the foot of every sheet: when the snapshot was taken.
    pub note: Option<&'a str>,
}

/// One sheet and its tab.
pub struct Sheet<'a> {
    pub tab: &'a str,
    pub body: Body<'a>,
}

pub enum Body<'a> {
    Index(Index<'a>),
    Graph(Heading<'a>, &'a EstateGraph),
    Image(Heading<'a>, ImageSheet<'a>),
}

/// The words above a drawing.
#[derive(Clone, Copy, Default)]
pub struct Heading<'a> {
    pub eyebrow: Option<&'a str>,
    pub title: &'a str,
    pub detail: Option<&'a str>,
    /// The subject's own page in the Azure portal.
    pub portal: Option<&'a str>,
}

/// A sheet that is a picture rather than a graph, such as the
/// resource-locations map: the SVG as one image cell, each label an editable
/// pill placed beside its point, and an optional caption beneath.
pub struct ImageSheet<'a> {
    pub svg: &'a str,
    pub width: f64,
    pub height: f64,
    /// In placement priority: earlier labels get the nearer spots.
    pub labels: &'a [ImageLabel],
    pub caption: Option<&'a str>,
    pub colors: LabelColors<'a>,
}

/// A label for one point of an image sheet, in the image's pixels.
pub struct ImageLabel {
    pub text: String,
    pub x: f64,
    pub y: f64,
    /// Clearance around the point that no label may cover.
    pub radius: f64,
}

/// `#rrggbb` colours for an image sheet's pills, caption and leader lines.
pub struct LabelColors<'a> {
    pub fill: &'a str,
    pub stroke: &'a str,
    pub text: &'a str,
    pub muted: &'a str,
}

/// Render the graph as a single-sheet draw.io `mxfile` at the default detail.
pub fn render(graph: &EstateGraph, labels: &DiagramLabels) -> String {
    render_for(graph, DiagramDetail::default(), labels)
}

/// Render one sheet at a given detail level. Containers are swimlanes with
/// children parented to them at relative coordinates, and edges follow the
/// path [`super::route`] picked.
pub fn render_for(graph: &EstateGraph, detail: DiagramDetail, labels: &DiagramLabels) -> String {
    let heading = Heading {
        title: &graph.title,
        ..Heading::default()
    };
    let book = Book {
        sheets: vec![Sheet {
            tab: &graph.title,
            body: Body::Graph(heading, graph),
        }],
        note: None,
    };
    // The empty prefix keeps single-sheet cell ids `n{i}`/`e{i}`; the id scheme
    // is frozen even though the geometry under it is not.
    render_file(&book, false, detail, labels)
}

/// Render several sheets as one `mxfile` workbook. Sheet ids are `azdocs-{i}`;
/// cell ids are prefixed `s{i}-` so they are file-wide unique.
pub fn render_book(book: &Book<'_>, detail: DiagramDetail, labels: &DiagramLabels) -> String {
    render_file(book, true, detail, labels)
}

/// What a sheet needs to know about the file it is in.
struct Page<'a> {
    prefix: String,
    detail: DiagramDetail,
    labels: &'a DiagramLabels,
    note: Option<&'a str>,
    /// Which sheet lists the others, unless it is this one.
    index: Option<usize>,
}

impl Page<'_> {
    fn id(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }

    /// The layer that everything on the sheet belongs to.
    fn layer(&self) -> String {
        self.id("1")
    }
}

/// Where a click on another sheet's name goes.
fn sheet_link(index: usize) -> String {
    format!("data:page/id,azdocs-{index}")
}

fn render_file(
    book: &Book<'_>,
    prefixed: bool,
    detail: DiagramDetail,
    labels: &DiagramLabels,
) -> String {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);

    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
        .expect("writing to Vec cannot fail");

    let contents = book
        .sheets
        .iter()
        .position(|sheet| matches!(sheet.body, Body::Index(_)));
    let mut mxfile = BytesStart::new("mxfile");
    mxfile.push_attribute(("host", "azdocs"));
    mxfile.push_attribute(("type", "device"));
    with_element(&mut writer, mxfile, |writer| {
        for (index, sheet) in book.sheets.iter().enumerate() {
            let page = Page {
                prefix: if prefixed {
                    format!("s{index}-")
                } else {
                    String::new()
                },
                detail,
                labels,
                note: book.note,
                index: contents.filter(|&contents| contents != index),
            };
            let name = (index, sheet.tab);
            match &sheet.body {
                Body::Index(contents) => index::sheet(writer, name, contents, &page),
                Body::Graph(heading, graph) => graph_sheet(writer, name, heading, graph, &page),
                Body::Image(heading, image) => image_sheet(writer, name, heading, image, &page),
            }
        }
    });

    String::from_utf8(writer.into_inner()).expect("writer emits UTF-8")
}

/// One tab. The page is sized to the drawing rather than the drawing to a
/// sheet of paper: this is the editable artefact, and the svg and png exports
/// are the print ones.
fn diagram(
    writer: &mut Writer<Vec<u8>>,
    (index, tab): (usize, &str),
    page: &Page<'_>,
    (width, height): (f64, f64),
    body: impl FnOnce(&mut Writer<Vec<u8>>),
) {
    let mut diagram = BytesStart::new("diagram");
    diagram.push_attribute(("name", tab));
    diagram.push_attribute(("id", format!("azdocs-{index}").as_str()));
    with_element(writer, diagram, |writer| {
        let mut model = BytesStart::new("mxGraphModel");
        let (width, height) = (trim_float(width.ceil()), trim_float(height.ceil()));
        for (key, value) in [
            ("dx", "1000"),
            ("dy", "800"),
            ("grid", "0"),
            ("gridSize", "10"),
            ("guides", "1"),
            ("tooltips", "1"),
            ("connect", "1"),
            ("arrows", "1"),
            ("fold", "1"),
            ("page", "1"),
            ("pageScale", "1"),
            ("pageWidth", width.as_str()),
            ("pageHeight", height.as_str()),
            ("math", "0"),
            ("shadow", "0"),
        ] {
            model.push_attribute((key, value));
        }
        with_element(writer, model, |writer| {
            with_element(writer, BytesStart::new("root"), |writer| {
                empty_cell(writer, &[("id", page.id("0").as_str())]);
                empty_cell(
                    writer,
                    &[
                        ("id", page.layer().as_str()),
                        ("parent", page.id("0").as_str()),
                    ],
                );
                body(writer);
            });
        });
    });
}

fn graph_sheet(
    writer: &mut Writer<Vec<u8>>,
    name: (usize, &str),
    heading: &Heading<'_>,
    graph: &EstateGraph,
    page: &Page<'_>,
) {
    let rung = layout::rung(graph);
    let depths = depths(graph);
    let placements = layout::layout_for(graph, page.detail);
    // Routing works in page coordinates; draw.io child geometry is relative to
    // the parent, so the two live side by side here.
    let absolute = layout::absolutize(graph, &placements);
    let routes = route::route(graph, &absolute, &rung);
    let bounds = svg::bounds(graph, &absolute, &routes);
    // A connector that escapes above or left of the boxes has a negative
    // corner, and the whole drawing moves to bring it onto the sheet.
    let origin = (MARGIN - bounds.x, HEADING - bounds.y);
    let width = (bounds.width + 2.0 * MARGIN).max(NARROWEST);
    let foot = HEADING + bounds.height;
    diagram(writer, name, page, (width, foot + FOOT), |writer| {
        heading_cells(writer, heading, width, page);
        for (offset, node) in graph.nodes.iter().enumerate() {
            // Chrome decays with nesting depth, and layout already reserved
            // the decayed band: declaring the undecayed one put a nested
            // container's children inside its own title.
            let metrics = rung.at_depth(depths[offset]);
            let mut placement = placements[offset];
            if node.parent.is_none() {
                placement.x += origin.0;
                placement.y += origin.1;
            }
            node_cells(writer, graph, offset, &placement, &metrics, page);
        }
        // Only routed edges are drawn: `route` drops the containment ones,
        // which draw.io rendered as a line from a container to its own child.
        for routed in &routes {
            edge_cell(writer, graph, routed, &absolute, &rung, origin, page);
        }
        foot_cells(
            writer,
            &legend_entries(graph, page.labels),
            foot,
            width,
            page,
        );
    });
}

/// A cell with a box of its own. One that can be clicked is wrapped in the
/// object draw.io keeps links on, which then carries the id and the label.
#[derive(Default)]
struct Cell<'a> {
    id: String,
    /// HTML, so anything from the estate goes through [`escape`] first.
    value: &'a str,
    style: &'a str,
    parent: &'a str,
    link: Option<&'a str>,
    tooltip: Option<&'a str>,
}

fn vertex(
    writer: &mut Writer<Vec<u8>>,
    cell: &Cell<'_>,
    (x, y, width, height): (f64, f64, f64, f64),
) {
    let write = |writer: &mut Writer<Vec<u8>>, named: bool| {
        let mut element = BytesStart::new("mxCell");
        if named {
            element.push_attribute(("id", cell.id.as_str()));
            element.push_attribute(("value", cell.value));
        }
        element.push_attribute(("style", cell.style));
        element.push_attribute(("parent", cell.parent));
        element.push_attribute(("vertex", "1"));
        with_element(writer, element, |writer| {
            let mut geometry = BytesStart::new("mxGeometry");
            geometry.push_attribute(("x", trim_float(x).as_str()));
            geometry.push_attribute(("y", trim_float(y).as_str()));
            geometry.push_attribute(("width", trim_float(width).as_str()));
            geometry.push_attribute(("height", trim_float(height).as_str()));
            geometry.push_attribute(("as", "geometry"));
            writer
                .write_event(Event::Empty(geometry))
                .expect("writing to Vec cannot fail");
        });
    };
    if cell.link.is_none() && cell.tooltip.is_none() {
        write(writer, true);
        return;
    }
    let mut object = BytesStart::new("UserObject");
    object.push_attribute(("label", cell.value));
    for (key, value) in [("tooltip", cell.tooltip), ("link", cell.link)] {
        if let Some(value) = value {
            object.push_attribute((key, value));
        }
    }
    object.push_attribute(("id", cell.id.as_str()));
    with_element(writer, object, |writer| write(writer, false));
}

/// A line of text that is part of the sheet rather than of the drawing.
fn text(
    writer: &mut Writer<Vec<u8>>,
    id: String,
    words: &str,
    style: &str,
    parent: &str,
    at: (f64, f64, f64, f64),
) {
    let style =
        format!("text;html=1;verticalAlign=middle;spacing=0;whiteSpace=nowrap;{style}{LOCKED}");
    let cell = Cell {
        id,
        value: &escape(words),
        style: &style,
        parent,
        ..Cell::default()
    };
    vertex(writer, &cell, at);
}

/// An SVG as a style value. draw.io reads `data:image/svg+xml,<base64>`: the
/// usual `;base64` would end the style there.
fn embedded(svg: &[u8]) -> String {
    use base64::Engine as _;
    format!(
        "data:image/svg+xml,{}",
        base64::engine::general_purpose::STANDARD.encode(svg)
    )
}

/// What the sheet shows, top left, and the ways off it, top right.
fn heading_cells(writer: &mut Writer<Vec<u8>>, heading: &Heading<'_>, width: f64, page: &Page<'_>) {
    const TITLE: f64 = 24.0;
    const BUTTON: f64 = 28.0;
    let layer = page.layer();
    let back = page.index.map(sheet_link);
    let words = &page.labels.workbook;
    let mut right = width - MARGIN;
    for (id, label, link) in [
        ("back", &words.back, back.as_deref()),
        ("portal", &words.portal, heading.portal),
    ] {
        let Some(link) = link else {
            continue;
        };
        let across = (text_width(label, 12.0) + 32.0).ceil();
        right -= across;
        let style = format!(
            "rounded=1;absoluteArcSize=1;arcSize=16;html=1;whiteSpace=nowrap;fillColor=#FFFFFF;\
             strokeColor=#D2D2D7;fontColor={ACCENT};fontSize=12;{LOCKED}"
        );
        let cell = Cell {
            id: page.id(id),
            value: &escape(label),
            style: &style,
            parent: &layer,
            link: Some(link),
            ..Cell::default()
        };
        vertex(writer, &cell, (right, MARGIN + 12.0, across, BUTTON));
        right -= 10.0;
    }
    let room = right - MARGIN - 10.0;
    if let Some(eyebrow) = heading.eyebrow {
        text(
            writer,
            page.id("eyebrow"),
            eyebrow,
            &format!("align=left;fontSize=12;fontStyle=1;fontColor={ACCENT};"),
            &layer,
            (MARGIN, MARGIN - 8.0, room, 16.0),
        );
    }
    let size = fit_font(heading.title, TITLE, room / 1.07);
    text(
        writer,
        page.id("title"),
        heading.title,
        &format!(
            "align=left;fontSize={};fontStyle=1;fontColor={TEXT_PRIMARY};",
            trim_float(size)
        ),
        &layer,
        (MARGIN, MARGIN + 10.0, room, 32.0),
    );
    if let Some(detail) = heading.detail {
        text(
            writer,
            page.id("detail"),
            detail,
            &format!("align=left;fontSize=13;fontColor={TEXT_SECONDARY};"),
            &layer,
            (MARGIN, MARGIN + 44.0, width - 2.0 * MARGIN, 20.0),
        );
    }
}

/// Size of the azdocs stamp on each sheet. The glyph is square.
const STAMP_SIZE: f64 = 24.0;

/// The mark, the key and the date, along the foot of the sheet.
fn foot_cells(
    writer: &mut Writer<Vec<u8>>,
    key: &[(&'static str, &'static str, String)],
    top: f64,
    width: f64,
    page: &Page<'_>,
) {
    const SWATCH: (f64, f64) = (20.0, 12.0);
    const WORDMARK: f64 = 13.0;
    let layer = page.layer();
    let top = top + 30.0;
    // The glyph is the image and the word is the cell's *label*: the
    // ready-made lockup carries its wordmark as outlines, and 4.7KB of them on
    // every sheet more than doubled a 54-sheet workbook.
    let style = format!(
        "image;aspect=fixed;html=1;points=[];editable=0;{LOCKED}\
         labelPosition=right;align=left;verticalLabelPosition=middle;\
         verticalAlign=middle;spacingLeft=6;fontSize={WORDMARK};fontStyle=1;\
         fontColor={ACCENT};image={}",
        embedded(crate::mark::primary_svg())
    );
    let mark = Cell {
        id: page.id("mark"),
        value: "azdocs",
        style: &style,
        parent: &layer,
        ..Cell::default()
    };
    vertex(writer, &mark, (MARGIN, top, STAMP_SIZE, STAMP_SIZE));

    // Ids of the key are an `l{i}` family of their own: the frozen
    // `n{i}`/`e{i}` scheme is untouched.
    let mut x = MARGIN + STAMP_SIZE + text_width("azdocs", WORDMARK) * 1.1 + 40.0;
    for (index, (fill, stroke, caption)) in key.iter().enumerate() {
        let style = format!(
            "rounded=1;absoluteArcSize=1;arcSize=6;html=1;whiteSpace=nowrap;fillColor={fill};\
             strokeColor={stroke};labelPosition=right;align=left;verticalLabelPosition=middle;\
             verticalAlign=middle;spacingLeft=6;fontSize=11;fontColor={TEXT_SECONDARY};{LOCKED}"
        );
        let swatch = Cell {
            id: page.id(&format!("l{index}")),
            value: &escape(caption),
            style: &style,
            parent: &layer,
            ..Cell::default()
        };
        let y = top + (STAMP_SIZE - SWATCH.1) / 2.0;
        vertex(writer, &swatch, (x, y, SWATCH.0, SWATCH.1));
        x += SWATCH.0 + text_width(caption, 11.0) + 34.0;
    }
    if let Some(note) = page.note {
        // Room for any date, so that sheets do not shift with the day.
        let across = (text_width(note, 11.0) + 8.0).max(260.0);
        text(
            writer,
            page.id("note"),
            note,
            &format!("align=right;fontSize=11;fontColor={TEXT_SECONDARY};"),
            &layer,
            (width - MARGIN - across, top, across, STAMP_SIZE),
        );
    }
}

const LABEL_HEIGHT: f64 = 22.0;
const LABEL_FONT: f64 = 12.0;
/// Space between a point's clearance and its label.
const LABEL_GAP: f64 = 4.0;
const CAPTION_HEIGHT: f64 = 22.0;

fn label_width(text: &str) -> f64 {
    (text_width(text, LABEL_FONT) + 20.0).ceil()
}

fn place_labels(image: &ImageSheet<'_>) -> Vec<Placed> {
    let callouts: Vec<Callout> = image
        .labels
        .iter()
        .map(|label| Callout {
            x: label.x,
            y: label.y,
            radius: label.radius,
            width: label_width(&label.text),
            height: LABEL_HEIGHT,
        })
        .collect();
    callouts::place(&callouts, LABEL_GAP, (image.width, image.height))
}

fn image_sheet(
    writer: &mut Writer<Vec<u8>>,
    name: (usize, &str),
    heading: &Heading<'_>,
    image: &ImageSheet<'_>,
    page: &Page<'_>,
) {
    let placed = place_labels(image);
    let colors = &image.colors;
    let layer = page.layer();
    let foot = HEADING
        + image.height
        + image
            .caption
            .map_or(0.0, |_| LABEL_GAP * 2.0 + CAPTION_HEIGHT);
    let width = (image.width + 2.0 * MARGIN).max(NARROWEST);
    diagram(writer, name, page, (width, foot + FOOT), |writer| {
        heading_cells(writer, heading, width, page);
        // Locked, so dragging a label never moves the map from under it.
        let style = format!(
            "image;html=1;aspect=fixed;imageAspect=1;editable=0;{LOCKED}image={}",
            embedded(image.svg.as_bytes())
        );
        let picture = Cell {
            id: page.id("image"),
            style: &style,
            parent: &layer,
            ..Cell::default()
        };
        vertex(
            writer,
            &picture,
            (MARGIN, HEADING, image.width, image.height),
        );
        // Leaders before pills, so every pill is drawn over its line.
        let leader = format!(
            "endArrow=none;html=1;strokeColor={};strokeWidth=1;",
            colors.muted
        );
        for (offset, (label, spot)) in image.labels.iter().zip(&placed).enumerate() {
            if !spot.leader {
                continue;
            }
            let r = spot.rect;
            leader_cell(
                writer,
                &page.id(&format!("leader{offset}")),
                &layer,
                &leader,
                (MARGIN + label.x, HEADING + label.y),
                (
                    MARGIN + label.x.clamp(r.x, r.x + r.width),
                    HEADING + label.y.clamp(r.y, r.y + r.height),
                ),
            );
        }
        let pill = format!(
            "rounded=1;arcSize=50;whiteSpace=nowrap;html=1;fontSize={LABEL_FONT};\
             fillColor={};strokeColor={};fontColor={};",
            colors.fill, colors.stroke, colors.text
        );
        for (offset, (label, spot)) in image.labels.iter().zip(&placed).enumerate() {
            let r = spot.rect;
            let cell = Cell {
                id: page.id(&format!("label{offset}")),
                value: &escape(&label.text),
                style: &pill,
                parent: &layer,
                ..Cell::default()
            };
            vertex(
                writer,
                &cell,
                (MARGIN + r.x, HEADING + r.y, r.width, r.height),
            );
        }
        if let Some(caption) = image.caption {
            text(
                writer,
                page.id("caption"),
                caption,
                &format!(
                    "align=left;fontSize={LABEL_FONT};fontColor={};",
                    colors.muted
                ),
                &layer,
                (
                    MARGIN,
                    HEADING + image.height + LABEL_GAP * 2.0,
                    image.width,
                    CAPTION_HEIGHT,
                ),
            );
        }
        foot_cells(writer, &[], foot, width, page);
    });
}

/// A free-standing line from `from` to `to`.
fn leader_cell(
    writer: &mut Writer<Vec<u8>>,
    id: &str,
    parent: &str,
    style: &str,
    from: (f64, f64),
    to: (f64, f64),
) {
    let mut cell = BytesStart::new("mxCell");
    cell.push_attribute(("id", id));
    cell.push_attribute(("style", style));
    cell.push_attribute(("parent", parent));
    cell.push_attribute(("edge", "1"));
    with_element(writer, cell, |writer| {
        let mut geometry = BytesStart::new("mxGeometry");
        geometry.push_attribute(("relative", "1"));
        geometry.push_attribute(("as", "geometry"));
        with_element(writer, geometry, |writer| {
            point(writer, from, Some("sourcePoint"));
            point(writer, to, Some("targetPoint"));
        });
    });
}

fn point(writer: &mut Writer<Vec<u8>>, (x, y): (f64, f64), role: Option<&str>) {
    let mut point = BytesStart::new("mxPoint");
    point.push_attribute(("x", trim_float(x).as_str()));
    point.push_attribute(("y", trim_float(y).as_str()));
    if let Some(role) = role {
        point.push_attribute(("as", role));
    }
    writer
        .write_event(Event::Empty(point))
        .expect("writing to Vec cannot fail");
}

fn with_element<F>(writer: &mut Writer<Vec<u8>>, start: BytesStart<'_>, body: F)
where
    F: FnOnce(&mut Writer<Vec<u8>>),
{
    let name = start.name().as_ref().to_owned();
    writer
        .write_event(Event::Start(start))
        .expect("writing to Vec cannot fail");
    body(writer);
    writer
        .write_event(Event::End(quick_xml::events::BytesEnd::new(name)))
        .expect("writing to Vec cannot fail");
}

fn empty_cell(writer: &mut Writer<Vec<u8>>, attributes: &[(&str, &str)]) {
    let mut cell = BytesStart::new("mxCell");
    for attribute in attributes {
        cell.push_attribute(*attribute);
    }
    writer
        .write_event(Event::Empty(cell))
        .expect("writing to Vec cannot fail");
}

/// Does this node contain anything? Decides swimlane versus plain box, and
/// with it where the stencil and the label sit.
fn has_children(graph: &EstateGraph, index: usize) -> bool {
    graph.nodes.iter().any(|n| n.parent == Some(index))
}

fn node_cells(
    writer: &mut Writer<Vec<u8>>,
    graph: &EstateGraph,
    index: usize,
    placement: &Placement,
    rung: &Rung,
    page: &Page<'_>,
) {
    let node = &graph.nodes[index];
    let parent = node
        .parent
        .map_or_else(|| page.layer(), |parent| page.id(&format!("n{parent}")));
    match &node.kind {
        NodeKind::Resource { azure_type } => {
            let link = graph.links.get(&index).map(String::as_str);
            resource_cell(
                writer, index, node, azure_type, link, placement, rung, &parent, page,
            );
        }
        NodeKind::Subnet => band_cells(writer, graph, index, placement, rung, &parent, page),
        _ if has_children(graph, index) => {
            band_cells(writer, graph, index, placement, rung, &parent, page);
        }
        _ => box_cell(writer, index, node, placement, rung, &parent, page),
    }
}

/// A line of a leaf's label in a size and colour of its own.
fn small(value: &str, size: f64) -> String {
    format!(
        r#"<span style="font-size:{}px;color:{TEXT_SECONDARY}">{}</span>"#,
        trim_float(size),
        escape(value)
    )
}

/// `<br>`, not a newline: XML normalises a literal newline inside an attribute
/// value to a space, so the break between a resource's name and its type was
/// dropped and draw.io wrapped the run-on.
fn stacked(name: &str, sublabel: Option<&str>, size: f64) -> String {
    match sublabel {
        Some(sublabel) => format!("{}<br>{}", escape(name), small(sublabel, size)),
        None => escape(name),
    }
}

#[allow(clippy::too_many_arguments)]
fn resource_cell(
    writer: &mut Writer<Vec<u8>>,
    index: usize,
    node: &Node,
    azure_type: &str,
    link: Option<&str>,
    placement: &Placement,
    rung: &Rung,
    parent: &str,
    page: &Page<'_>,
) {
    let picture = icons::drawio_image(azure_type);
    let sublabel_px = rung.label_px - 2.0;
    let (room, font, lines) = if rung.beside {
        let room = placement.width - 3.0 * ROW_INSET - rung.icon;
        let font = fit_font(&node.label, rung.label_px, room);
        (room, font, vec![ellipsize(&node.label, font, room)])
    } else {
        let (font, lines) = fit_label(&node.label, placement.width, rung);
        (placement.width - 4.0, font, lines)
    };
    let name = lines.concat();
    // A name breaks where the layout counted on it breaking. A browser breaks
    // after a hyphen without being told, but not after the dots of a DNS zone.
    let markup = lines
        .iter()
        .map(|line| escape(line))
        .collect::<Vec<_>>()
        .join("<wbr>");
    let sublabel = node
        .sublabel
        .as_deref()
        .map(|sublabel| ellipsize(sublabel, sublabel_px, room));
    let value = match &sublabel {
        Some(sublabel) => format!("{markup}<br>{}", small(sublabel, sublabel_px)),
        None => markup,
    };
    let font = trim_float(font);
    let (style, at) = if rung.beside {
        // The glyph is centred in its slot and the slot's remaining width is
        // the label's.
        let size = trim_float(rung.icon);
        (
            format!(
                "shape=label;rounded=1;absoluteArcSize=1;arcSize=14;html=1;whiteSpace=nowrap;\
                 fillColor=#FFFFFF;strokeColor=#DCDCE0;align=left;verticalAlign=middle;\
                 spacingLeft={};fontSize={font};fontColor={TEXT_PRIMARY};imageAlign=left;\
                 imageVerticalAlign=middle;imageWidth={size};imageHeight={size};image={picture};",
                trim_float(rung.icon + ROW_INSET)
            ),
            (placement.x, placement.y, placement.width, placement.height),
        )
    } else {
        // `labelWidth` is the slot, not the glyph. The label hangs below the
        // cell, so without it draw.io wraps a name to the icon's own width.
        (
            format!(
                "image;aspect=fixed;html=1;points=[];align=center;fontSize={font};\
                 fontColor={TEXT_PRIMARY};labelPosition=center;verticalLabelPosition=bottom;\
                 verticalAlign=top;whiteSpace=wrap;labelWidth={};image={picture};",
                trim_float(placement.width - 4.0)
            ),
            (
                placement.x + ((placement.width - rung.icon) / 2.0).round(),
                placement.y + 4.0,
                rung.icon,
                rung.icon,
            ),
        )
    };
    let cell = Cell {
        id: page.id(&format!("n{index}")),
        value: &value,
        style: &style,
        parent,
        link,
        tooltip: (name != node.label).then_some(node.label.as_str()),
    };
    vertex(writer, &cell, at);
}

/// A name in the lines its tile has room for: smaller before it is cut, and
/// whole where it can be.
fn fit_label(value: &str, width: f64, rung: &Rung) -> (f64, Vec<String>) {
    let (font, lines) = fit_lines(value, rung.label_px, width - 8.0, rung.wrap_lines);
    // Wrapping drops the space at the end of a line, which the label needs.
    if lines.concat() == value || lines.last().is_some_and(|line| line.ends_with('…')) {
        (font, lines)
    } else {
        (font, vec![value.to_owned()])
    }
}

/// A container: its name in a band at the top, after the glyph for its kind,
/// and its range or count at the end of that line or on the next.
#[allow(clippy::too_many_arguments)]
fn band_cells(
    writer: &mut Writer<Vec<u8>>,
    graph: &EstateGraph,
    index: usize,
    placement: &Placement,
    rung: &Rung,
    parent: &str,
    page: &Page<'_>,
) {
    let node = &graph.nodes[index];
    let empty = !has_children(graph, index);
    let (fill, stroke) = container_palette(&node.kind);
    // The same figure layout reserved. Declaring the rung's constant instead
    // ruled the band through the first row whenever a header took two lines.
    let band = if empty {
        placement.height
    } else {
        layout::title_band_for(node, placement.width, rung)
    };
    let font = rung.container_label_px;
    let fits = empty || layout::header_fits(node, placement.width, rung);
    // A swimlane ignores an `image=` in its own style, so the glyph is a cell
    // in the band: `h{i}`, which leaves the frozen node ids alone.
    let line = if fits { band } else { font + 14.0 };
    let glyph = icons::header_style(&node.kind).map(|(style, aspect)| {
        let height = font + 3.0;
        (style, height * aspect, height)
    });
    let start = HEADER_INSET + glyph.as_ref().map_or(0.0, |(_, width, _)| width + 7.0);
    let end = placement.width - HEADER_INSET;
    let range = node
        .sublabel
        .as_deref()
        .map(|range| (range, text_width(range, font - 1.0) + 4.0));
    let name_end = match range {
        Some((_, width)) if fits => end - width - 8.0,
        _ => end,
    };
    // An empty subnet is a strip, and quieter than one with something in it.
    let weight = if empty { 1.0 } else { 1.07 };
    let size = fit_font(&node.label, font, (name_end - start) / weight);
    let radius = match node.kind {
        NodeKind::Subnet => 14,
        NodeKind::Vnet | NodeKind::Zone => 20,
        _ => 28,
    };
    let look = format!(
        "rounded=1;absoluteArcSize=1;arcSize={radius};html=1;whiteSpace=wrap;fillColor={fill};\
         strokeColor={stroke};align=left;spacingLeft={};fontSize={};fontStyle={};fontColor={};",
        trim_float(start - 4.0),
        trim_float(size),
        u8::from(!empty),
        if node.kind == NodeKind::Zone {
            TEXT_SECONDARY
        } else {
            TEXT_PRIMARY
        },
    );
    let style = if empty {
        format!("{look}verticalAlign=middle;")
    } else {
        format!(
            "swimlane;startSize={};horizontal=1;collapsible=0;swimlaneLine=0;\
             swimlaneFillColor={fill};{look}{}",
            trim_float(band),
            if fits {
                "verticalAlign=middle;"
            } else {
                "verticalAlign=top;spacingTop=3;"
            },
        )
    };
    let id = page.id(&format!("n{index}"));
    let cell = Cell {
        id: id.clone(),
        value: &escape(&node.label),
        style: &style,
        parent,
        ..Cell::default()
    };
    vertex(
        writer,
        &cell,
        (placement.x, placement.y, placement.width, placement.height),
    );
    if let Some((style, width, height)) = glyph {
        let cell = Cell {
            id: page.id(&format!("h{index}")),
            style: &style,
            parent: &id,
            ..Cell::default()
        };
        vertex(
            writer,
            &cell,
            (HEADER_INSET, (line - height) / 2.0, width, height),
        );
    }
    if let Some((range, width)) = range {
        let quiet = format!(
            "fontSize={};fontColor={TEXT_SECONDARY};",
            trim_float(fit_font(range, font - 1.0, end - start))
        );
        let (align, at) = if fits {
            ("align=right;", (end - width, 0.0, width, band))
        } else {
            (
                "align=left;",
                (start - 2.0, font + 9.0, end - start, font + 4.0),
            )
        };
        text(
            writer,
            page.id(&format!("c{index}")),
            range,
            &format!("{align}{quiet}"),
            &id,
            at,
        );
    }
}

/// A container that stands for one drawn elsewhere: a peering stub, or a group
/// in the estate's hierarchy.
fn box_cell(
    writer: &mut Writer<Vec<u8>>,
    index: usize,
    node: &Node,
    placement: &Placement,
    rung: &Rung,
    parent: &str,
    page: &Page<'_>,
) {
    let (fill, stroke) = container_palette(&node.kind);
    let glyph = icons::header_style(&node.kind).map(|(style, aspect)| {
        let height = (rung.title_band + 4.0).min(placement.height - 8.0);
        (style, height * aspect, height)
    });
    let start = HEADER_INSET + glyph.as_ref().map_or(0.0, |(_, width, _)| width + 8.0);
    let lines = super::text::stub_label_lines(
        placement.height,
        rung.container_label_px,
        node.sublabel.is_some(),
    );
    let (font, _) = fit_lines(
        &node.label,
        rung.container_label_px,
        placement.width - start - HEADER_INSET,
        lines,
    );
    let style = format!(
        "rounded=1;absoluteArcSize=1;arcSize=20;html=1;whiteSpace=wrap;fillColor={fill};\
         strokeColor={stroke};verticalAlign=middle;align=left;spacingLeft={};spacingRight=4;\
         fontSize={};fontColor={TEXT_PRIMARY};",
        trim_float(start - 4.0),
        trim_float(font),
    );
    let id = page.id(&format!("n{index}"));
    let cell = Cell {
        id: id.clone(),
        value: &stacked(
            &node.label,
            node.sublabel.as_deref(),
            rung.container_label_px - 2.0,
        ),
        style: &style,
        parent,
        ..Cell::default()
    };
    vertex(
        writer,
        &cell,
        (placement.x, placement.y, placement.width, placement.height),
    );
    if let Some((style, width, height)) = glyph {
        let cell = Cell {
            id: page.id(&format!("h{index}")),
            style: &style,
            parent: &id,
            ..Cell::default()
        };
        vertex(
            writer,
            &cell,
            (
                HEADER_INSET,
                (placement.height - height) / 2.0,
                width,
                height,
            ),
        );
    }
}

/// Depth of every node in the containment tree, for the metrics that decay
/// with nesting.
fn depths(graph: &EstateGraph) -> Vec<usize> {
    graph
        .nodes
        .iter()
        .map(|node| {
            let mut depth = 0;
            let mut parent = node.parent;
            // Bounded like `route`'s walk: a cycle would otherwise hang here.
            while let Some(index) = parent {
                depth += 1;
                if depth > MAX_DEPTH {
                    break;
                }
                parent = graph.nodes[index].parent;
            }
            depth
        })
        .collect()
}

/// The same key the SVG draws: `(fill, stroke, caption)` per container kind
/// present, then the count convention. Empty for a graph with nothing to
/// explain.
fn legend_entries(
    graph: &EstateGraph,
    labels: &DiagramLabels,
) -> Vec<(&'static str, &'static str, String)> {
    let mut entries: Vec<_> = legend_kinds(graph)
        .into_iter()
        .map(|kind| {
            let (fill, stroke) = container_palette(&kind);
            let caption = svg::legend_words(&kind, labels);
            (fill, stroke, caption.to_owned())
        })
        .collect();
    if has_aggregates(graph) {
        entries.push((
            "#FFFFFF",
            "#D2D2D7",
            format!("×N — {}", labels.legend.aggregate),
        ));
    }
    entries
}

pub(crate) fn container_palette(kind: &NodeKind) -> (&'static str, &'static str) {
    match kind {
        NodeKind::Tenant => ("#FFFFFF", "#D2D2D7"),
        NodeKind::Subscription => ("#F5F5F7", "#D2D2D7"),
        NodeKind::ResourceGroup => ("#F5F5F7", "#DCDCE0"),
        NodeKind::Vnet => ("#EAF3FE", "#8CC0F8"),
        NodeKind::Subnet => ("#FFFFFF", "#CFDDEE"),
        NodeKind::Zone => ("#FFFFFF", "#DCDCE0"),
        NodeKind::Resource { .. } => ("#FFFFFF", "#606065"),
    }
}

/// `exitX`/`exitY`/`entryX`/`entryY` for one end, from the side and the
/// distance along it that [`route`] chose. `drop` carries the end past a label
/// that hangs below its glyph.
fn anchor_style(prefix: &str, (side, along): (route::Side, f64), drop: f64) -> String {
    let (x, y) = side.fractions(along);
    format!(
        "{prefix}X={};{prefix}Y={};{prefix}Dx=0;{prefix}Dy={};{prefix}Perimeter=0;",
        fraction(x),
        fraction(y),
        trim_float(drop)
    )
}

/// Shared semantic peering colours. An unrecorded state cannot imply failure.
pub(crate) fn peering_color(label: Option<&str>) -> &'static str {
    match label.map(str::to_ascii_lowercase).as_deref() {
        Some("connected") => "#248A3D",
        Some("disconnected" | "initiated") => "#C0000E",
        _ => TEXT_SECONDARY,
    }
}

/// One connector, on the path every other format draws.
///
/// Its bends are written down. Left to draw.io's own router a line ran through
/// the names of what was in its way, and off the top of the sheet. A reader who
/// moves a box keeps the bends and can drag them, or clear them from the menu.
fn edge_cell(
    writer: &mut Writer<Vec<u8>>,
    graph: &EstateGraph,
    routed: &route::EdgeRoute,
    absolute: &[Placement],
    rung: &Rung,
    origin: (f64, f64),
    page: &Page<'_>,
) {
    let edge = &graph.edges[routed.edge];
    let (stroke, end) = match edge.style {
        EdgeStyle::Solid => (TEXT_SECONDARY, "endArrow=block;endSize=4;endFill=1;"),
        EdgeStyle::Dashed => (peering_color(edge.label.as_deref()), "endArrow=none;"),
        EdgeStyle::Association => (LINK, "endArrow=none;"),
    };
    let drop = |node: usize, side: route::Side| {
        let tile = !graph.nodes[node].kind.is_container() && !rung.beside;
        if tile && side == route::Side::Bottom {
            absolute[node].height - 4.0 - rung.icon
        } else {
            0.0
        }
    };
    let style = format!(
        "edgeStyle=orthogonalEdgeStyle;rounded=1;html=1;{end}strokeColor={stroke};\
         strokeWidth=1.5;fontSize={EDGE_LABEL};fontColor={TEXT_SECONDARY};\
         labelBackgroundColor=none;{}{}",
        anchor_style(
            "exit",
            routed.source_anchor,
            drop(edge.source, routed.source_anchor.0)
        ),
        anchor_style(
            "entry",
            routed.target_anchor,
            drop(edge.target, routed.target_anchor.0)
        ),
    );
    let mut cell = BytesStart::new("mxCell");
    cell.push_attribute(("id", page.id(&format!("e{}", routed.edge)).as_str()));
    if let Some(label) = &edge.label {
        cell.push_attribute(("value", escape(label).as_str()));
    }
    cell.push_attribute(("style", style.as_str()));
    // Cross-container edges live on the root layer; draw.io resolves the
    // endpoints by cell id.
    cell.push_attribute(("parent", page.layer().as_str()));
    cell.push_attribute(("source", page.id(&format!("n{}", edge.source)).as_str()));
    cell.push_attribute(("target", page.id(&format!("n{}", edge.target)).as_str()));
    cell.push_attribute(("edge", "1"));
    with_element(writer, cell, |writer| {
        let mut geometry = BytesStart::new("mxGeometry");
        geometry.push_attribute(("relative", "1"));
        geometry.push_attribute(("as", "geometry"));
        let bends = &routed.points[1..routed.points.len() - 1];
        let label = edge.label.as_ref().and(routed.label_at);
        if bends.is_empty() && label.is_none() {
            writer
                .write_event(Event::Empty(geometry))
                .expect("writing to Vec cannot fail");
            return;
        }
        with_element(writer, geometry, |writer| {
            if !bends.is_empty() {
                let mut points = BytesStart::new("Array");
                points.push_attribute(("as", "points"));
                with_element(writer, points, |writer| {
                    for &(x, y) in bends {
                        point(writer, (x + origin.0, y + origin.1), None);
                    }
                });
            }
            // draw.io measures a label from the middle of its line, and the
            // route gives the text's baseline.
            if let Some((x, y)) = label {
                let middle = midpoint(&routed.points);
                let lift = EDGE_LABEL * 0.35;
                point(writer, (x - middle.0, y - lift - middle.1), Some("offset"));
            }
        });
    });
}

/// Halfway along a path.
fn midpoint(points: &[(f64, f64)]) -> (f64, f64) {
    let length = |pair: &[(f64, f64)]| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
    let mut left = points.windows(2).map(length).sum::<f64>() / 2.0;
    for pair in points.windows(2) {
        let step = length(pair);
        if step > 0.0 && left <= step {
            let share = left / step;
            return (
                pair[0].0 + (pair[1].0 - pair[0].0) * share,
                pair[0].1 + (pair[1].1 - pair[0].1) * share,
            );
        }
        left -= step;
    }
    points.first().copied().unwrap_or_default()
}

fn trim_float(value: f64) -> String {
    if (value.round() - value).abs() < 0.01 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

/// A place along a side. One decimal would move the end of a line several
/// pixels on a wide box, and put a kink where it should run straight.
fn fraction(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> DiagramLabels {
        crate::labels::Labels::default().diagram
    }

    fn map_sheet<'a>(labels: &'a [ImageLabel], caption: Option<&'a str>) -> ImageSheet<'a> {
        ImageSheet {
            svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            width: 1200.0,
            height: 600.0,
            labels,
            caption,
            colors: LabelColors {
                fill: "#ffffff",
                stroke: "#d6e1eb",
                text: "#14233a",
                muted: "#53677e",
            },
        }
    }

    fn point(text: &str, x: f64, y: f64) -> ImageLabel {
        ImageLabel {
            text: text.to_owned(),
            x,
            y,
            radius: 8.0,
        }
    }

    #[test]
    fn unit_image_sheet_follows_the_graph_sheets_with_the_next_ids() {
        let graph = graph(1);
        let points = [point("UK South · 3", 580.0, 150.0)];

        let sheet = |tab, body| Sheet { tab, body };
        let book = Book {
            sheets: vec![
                sheet("Network", Body::Graph(Heading::default(), &graph)),
                sheet(
                    "Regions",
                    Body::Image(
                        Heading::default(),
                        map_sheet(&points, Some("Not on the map: Global · 1")),
                    ),
                ),
            ],
            note: None,
        };
        let xml = render_book(&book, DiagramDetail::Full, &labels());

        assert!(xml.contains(r#"name="Regions" id="azdocs-1""#), "{xml}");
        assert!(xml.contains(r#"id="s1-image""#));
        assert!(xml.contains("image=data:image/svg+xml,"));
        assert!(xml.contains(r#"id="s1-label0" value="UK South · 3""#));
        assert!(xml.contains(r#"id="s1-caption" value="Not on the map: Global · 1""#));
    }

    #[test]
    fn unit_labels_sit_beside_their_point_when_there_is_room() {
        let points = [point("UK South · 3", 580.0, 150.0)];

        let placed = place_labels(&map_sheet(&points, None));

        let rect = placed[0].rect;
        assert!(!placed[0].leader);
        assert_eq!(rect.x, 580.0 + 8.0 + LABEL_GAP, "to the right");
        assert_eq!(rect.y + rect.height / 2.0, 150.0, "centred on the point");
    }

    #[test]
    fn unit_crowded_labels_never_overlap_each_other_or_a_point() {
        // A northern-Europe cluster, as close as the real regions sit.
        let points = [
            point("UK South · 255", 580.0, 150.0),
            point("West Europe · 11", 600.0, 140.0),
            point("Sweden Central · 2", 610.0, 110.0),
            point("North Europe · 4", 570.0, 135.0),
        ];
        let sheet = map_sheet(&points, None);

        let placed = place_labels(&sheet);

        for (a, first) in placed.iter().enumerate() {
            assert!(first.rect.inside(sheet.width, sheet.height));
            for second in &placed[a + 1..] {
                assert!(!first.rect.overlaps(&second.rect), "label {a} overlaps");
            }
            for p in &points {
                let clearance = callouts::Rect::around(p.x, p.y, p.radius);
                assert!(!first.rect.overlaps(&clearance), "label {a} covers a point");
            }
        }
    }

    #[test]
    fn unit_a_label_at_the_right_edge_turns_inward() {
        let points = [point("East US · 2", 1195.0, 300.0)];

        let placed = place_labels(&map_sheet(&points, None));

        assert!(placed[0].rect.x + placed[0].rect.width <= 1200.0);
    }
    use crate::diagram::graph::LayoutMode;
    use crate::diagram::graph::{DiagEdge, Node};

    /// A VNet holding one subnet with `leaves` resources in it, plus a second
    /// VNet, so there is something for the layout to place side by side.
    fn graph(leaves: usize) -> EstateGraph {
        let mut nodes = vec![
            Node {
                label: "vnet-app".into(),
                sublabel: None,
                kind: NodeKind::Vnet,
                parent: None,
            },
            Node {
                label: "snet-a-very-long-subnet-name".into(),
                sublabel: Some("10.1.0.0/24".into()),
                kind: NodeKind::Subnet,
                parent: Some(0),
            },
            Node {
                label: "vnet-hub".into(),
                sublabel: None,
                kind: NodeKind::Vnet,
                parent: None,
            },
        ];
        for index in 0..leaves {
            nodes.push(Node {
                label: format!("vm-{index:03}"),
                sublabel: Some("Virtual Machine".into()),
                kind: NodeKind::Resource {
                    azure_type: "microsoft.compute/virtualmachines".into(),
                },
                parent: Some(1),
            });
        }
        EstateGraph {
            title: "test".into(),
            nodes,
            edges: Vec::new(),
            layout: LayoutMode::default(),
            ..EstateGraph::default()
        }
    }

    fn page_width(xml: &str) -> f64 {
        let rest = xml.split_once("pageWidth=\"").expect("a page width").1;
        rest.split_once('"')
            .expect("a closing quote")
            .0
            .parse()
            .expect("a numeric page width")
    }

    /// The emitter laid out at the A4 *portrait* text column (680px) while
    /// declaring an A4 *landscape* page, so every sheet was a narrow ribbon
    /// with half the page blank beside it.
    #[test]
    fn unit_a_full_detail_sheet_is_wider_than_a_summary_one() {
        let graph = graph(4);

        let summary = page_width(&render_for(&graph, DiagramDetail::Summary, &labels()));
        let full = page_width(&render_for(&graph, DiagramDetail::Full, &labels()));

        assert!(
            full > summary,
            "full {full} did not exceed summary {summary}"
        );
    }

    #[test]
    fn unit_the_page_is_sized_to_the_drawing_rather_than_to_a4() {
        let wide = page_width(&render_for(&graph(24), DiagramDetail::Full, &labels()));

        assert!(wide > 1169.0, "still clipped to A4 landscape: {wide}");
    }

    /// Without wrapping, draw.io lays a swimlane title out on one line at any
    /// width, so neighbouring subnet titles printed over each other.
    #[test]
    fn unit_container_titles_wrap() {
        let xml = render_for(&graph(2), DiagramDetail::Full, &labels());

        for style in xml
            .split("style=\"")
            .skip(1)
            .filter(|s| s.starts_with("swimlane"))
        {
            assert!(style.contains("whiteSpace=wrap;"), "unwrapped: {style}");
        }
    }

    /// A fixed 64px glyph was taller than a whole dense slot, so its label ran
    /// over the row beneath it.
    #[test]
    fn unit_the_glyph_never_outgrows_its_layout_slot() {
        let xml = render_for(&graph(64), DiagramDetail::Full, &labels());
        let rung = layout::rung(&graph(64));

        // Container header icons are `image;` cells too, so match the
        // resource stencil rather than the first image in the document.
        let icon = xml
            .split("azure2/compute/")
            .skip(1)
            .filter_map(|cell| cell.split_once("height=\"")?.1.split_once('"'))
            .map(|(value, _)| value.parse::<f64>().expect("a numeric height"))
            .next()
            .expect("a resource cell");

        assert_eq!(icon, rung.icon);
        assert!(icon <= rung.leaf_height, "{icon} overflows the slot");
    }

    #[test]
    fn unit_edges_anchor_to_the_side_the_router_chose() {
        let mut graph = graph(2);
        graph.edges.push(DiagEdge {
            source: 3,
            target: 4,
            label: None,
            style: EdgeStyle::Solid,
        });

        let xml = render_for(&graph, DiagramDetail::Full, &labels());

        let style = xml
            .split("style=\"")
            .find(|s| s.starts_with("edgeStyle"))
            .expect("an edge cell");
        assert!(style.contains("exitX="), "no exit anchor: {style}");
        assert!(style.contains("entryX="), "no entry anchor: {style}");
    }

    /// draw.io drew a containment edge as a line from a container to a box
    /// already inside it. `route` drops them; the emitter follows.
    #[test]
    fn unit_a_containment_edge_is_not_drawn() {
        let mut graph = graph(1);
        graph.edges.push(DiagEdge {
            source: 1,
            target: 3,
            label: None,
            style: EdgeStyle::Solid,
        });

        let xml = render_for(&graph, DiagramDetail::Full, &labels());

        assert!(
            !xml.contains("edge=\"1\""),
            "drew a containment edge: {xml}"
        );
    }

    /// A swimlane ignores an `image=` in its own style, so the stencil is a
    /// child cell — one that must not renumber the frozen `n{i}` scheme.
    #[test]
    fn unit_a_container_carries_its_stencil_without_taking_a_node_id() {
        let xml = render_for(&graph(2), DiagramDetail::Full, &labels());

        assert!(
            xml.contains("azure2/networking/Virtual_Networks.svg"),
            "no vnet stencil: {xml}"
        );
        assert!(xml.contains("id=\"h0\""), "stencil took a node id: {xml}");
        assert!(xml.contains("id=\"n0\""), "node id was renumbered: {xml}");
    }

    /// The band draw.io declares has to be the one layout reserved. Too small
    /// and a wrapped header prints across the content; too large and the
    /// divider is ruled through the first row of children — draw.io places a
    /// swimlane's children by their own geometry, whatever `startSize` says.
    #[test]
    fn unit_no_swimlane_rules_its_divider_through_a_child() {
        // A long name and a CIDR, which is the pair that wraps in a narrow
        // column and was printing below the band.
        let mut graph = graph(6);
        graph.nodes[1].label = "snet-n4-corp-dwh-shared-dev-uks".into();
        graph.nodes[1].sublabel = Some("10.221.41.64/26".into());
        let xml = render_for(&graph, DiagramDetail::Full, &labels());

        let mut bands: Vec<(String, f64)> = Vec::new();
        let mut children: Vec<(String, f64)> = Vec::new();
        for cell in xml.split("<mxCell ").skip(1) {
            let id = field(cell, "id=\"").expect("an id");
            if let Some(style) = cell.split_once("style=\"").map(|(_, rest)| rest)
                && style.starts_with("swimlane")
                && let Some(size) = field(cell, "startSize=")
            {
                bands.push((
                    id.clone(),
                    size.trim_end_matches(';').parse().expect("a band"),
                ));
            }
            // `h{i}` and `c{i}` are the glyph and the range, which sit *in* the
            // band by design.
            if !id.starts_with(['h', 'c'])
                && let (Some(parent), Some(y)) = (field(cell, "parent=\""), field(cell, "y=\""))
            {
                children.push((parent, y.parse().expect("a y")));
            }
        }

        assert!(!bands.is_empty(), "no swimlane rendered: {xml}");
        for (id, band) in &bands {
            for (parent, y) in &children {
                if parent == id {
                    assert!(
                        *y >= *band,
                        "child at y={y} sits inside {id}'s {band}px band"
                    );
                }
            }
        }
    }

    /// Read `key`'s value up to the next `"` or `;`, whichever ends it.
    fn field(cell: &str, key: &str) -> Option<String> {
        let rest = cell.split_once(key)?.1;
        let end = rest.find(['"', ';']).unwrap_or(rest.len());
        Some(rest[..end].to_owned())
    }

    #[test]
    fn unit_every_sheet_carries_the_product_mark() {
        let xml = render_for(&graph(2), DiagramDetail::Full, &labels());

        assert!(xml.contains("value=\"azdocs\""), "no wordmark: {xml}");
        assert!(xml.contains("image=data:image/svg+xml,"), "no glyph: {xml}");
    }

    /// The stamp sits below the drawing, so the page has to grow to hold it.
    #[test]
    fn unit_the_page_makes_room_for_the_stamp() {
        let graph = graph(24);
        let placements =
            layout::absolutize(&graph, &layout::layout_for(&graph, DiagramDetail::Full));
        let content = placements
            .iter()
            .map(|p| p.y + p.height)
            .fold(0.0_f64, f64::max);

        let xml = render_for(&graph, DiagramDetail::Full, &labels());
        let height: f64 = xml
            .split_once("pageHeight=\"")
            .expect("a page height")
            .1
            .split_once('"')
            .expect("a closing quote")
            .0
            .parse()
            .expect("a numeric page height");

        assert!(
            height > HEADING + content + STAMP_SIZE,
            "stamp clipped: {height}"
        );
    }

    /// XML normalises a literal newline inside an attribute value to a space,
    /// so a `\n` between a resource's name and its type never reached draw.io
    /// as a break — it silently became a run-on that word-wrapped.
    #[test]
    fn unit_a_leaf_label_breaks_between_its_name_and_its_type() {
        let xml = render_for(&graph(2), DiagramDetail::Full, &labels());

        assert!(xml.contains("&lt;br&gt;"), "no line break emitted: {xml}");
        for value in xml
            .split("value=\"")
            .skip(1)
            .filter_map(|v| v.split_once('"'))
        {
            assert!(
                !value.0.contains('\n'),
                "raw newline in an attribute: {:?}",
                value.0
            );
        }
    }

    /// draw.io wraps a name at the slot's width and never stops, so a long one
    /// ran to five lines and printed over the tiles beneath it.
    #[test]
    fn unit_a_long_name_is_capped_to_the_room_under_its_glyph() {
        for rung in [
            crate::diagram::page::COMFORTABLE,
            crate::diagram::page::COMPACT,
            crate::diagram::page::DENSE,
        ] {
            let (font, lines) = fit_label(
                "AzureBackup_vm-mongodb-surveil-prod-uks-001_8566620548315644073",
                rung.leaf_width,
                &rung,
            );
            let room = rung.leaf_height - rung.icon - 4.0;

            assert!(lines.len() <= rung.wrap_lines, "{lines:?} at {}", rung.name);
            assert!(
                lines.len() as f64 * font * 1.25 + rung.label_px <= room,
                "{lines:?} overruns {room}px at {}",
                rung.name
            );
        }
    }

    /// Nothing in a browser breaks a line at the dots of a DNS zone.
    #[test]
    fn unit_a_name_without_hyphens_is_told_where_to_break() {
        let mut graph = graph(1);
        graph.nodes[3].label = "privatelink.database.windows.net".into();
        let filler = graph.nodes[3].parent;
        for _ in 0..20 {
            graph.nodes.push(Node {
                label: "vm".into(),
                sublabel: None,
                kind: NodeKind::Resource {
                    azure_type: "microsoft.compute/virtualmachines".into(),
                },
                parent: filler,
            });
        }

        let xml = render_for(&graph, DiagramDetail::Summary, &labels());

        assert!(
            xml.contains("privatelink.database.&lt;wbr&gt;windows.net"),
            "{xml}"
        );
    }

    /// Text from the estate is markup to draw.io unless it is escaped.
    #[test]
    fn unit_names_cannot_add_markup() {
        let mut graph = graph(1);
        graph.nodes[0].label = "<b>R&D</b>".into();

        let xml = render_for(&graph, DiagramDetail::Full, &labels());

        assert!(!xml.contains("value=\"&lt;b&gt;"), "{xml}");
        assert!(xml.contains("&amp;lt;b&amp;gt;R&amp;amp;D"), "{xml}");
    }

    #[test]
    fn unit_a_tile_with_a_portal_page_links_to_it() {
        let mut graph = graph(1);
        graph
            .links
            .insert(3, "https://portal.azure.com/#resource/x".into());

        let xml = render_for(&graph, DiagramDetail::Full, &labels());

        assert!(
            xml.contains(r#"link="https://portal.azure.com/#resource/x" id="n3""#),
            "{xml}"
        );
    }

    /// The page floor was A4 landscape, so a short sheet filled a third of it
    /// and the drawing sat along the top of an empty rectangle. Width still
    /// spans the canvas — layout justifies to it — but height must not.
    #[test]
    fn unit_the_page_hugs_a_short_drawing() {
        let xml = render_for(&graph(2), DiagramDetail::Full, &labels());
        let height: f64 = xml
            .split_once("pageHeight=\"")
            .expect("a page height")
            .1
            .split_once('"')
            .expect("a closing quote")
            .0
            .parse()
            .expect("a numeric page height");

        assert!(height < 826.0, "still floored at A4 landscape: {height}");
    }
}
