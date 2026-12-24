//! Self-contained SVG rendering of an `EstateGraph`: shares the draw.io
//! layout (via `absolutize`) and palette so both emitters agree on shape,
//! with icons embedded as data URIs so the file needs no external assets.

use super::text::*;
use std::fmt::Write as _;

use super::drawio::container_palette;
use super::graph::{DiagEdge, EdgeStyle, EstateGraph, NodeKind, has_aggregates, legend_kinds};
use super::icons;
use super::layout::{self, Placement};
use super::page::{A4_PORTRAIT, DiagramDetail, PageFraction, Rung};
use super::route;
use crate::labels::DiagramLabels;

const MARGIN: f64 = 16.0;
/// Vertical room above the content for the diagram title, on the exports that
/// draw one ([`DiagramDetail::shows_title`]).
const TITLE_BAND: f64 = 40.0;
/// Corner radius on connectors. Matches what draw.io's own `rounded=1` draws,
/// so the two emitters finally agree.
const CORNER: f64 = 8.0;
/// Size of the words on a connector.
pub(super) const EDGE_LABEL: f64 = 10.0;
/// Either side of a row's glyph.
pub(super) const ROW_INSET: f64 = 12.0;
/// Room below the content for the border-convention key.
const LEGEND_BAND: f64 = 26.0;
/// The vendored face first: the PNG rasteriser and the DOCX embed both load
/// `data/fonts` before system fonts, so a font-less container still draws
/// labels; browsers fall through to the platform stack.
const FONT: &str = "Inter, Arial, Helvetica, sans-serif";
pub(super) const TEXT_PRIMARY: &str = "#1D1D1F";
pub(super) const TEXT_SECONDARY: &str = "#606065";
/// Private links and security groups: lines that say who uses what.
pub(super) const LINK: &str = "#15A58E";

/// Render the graph as a standalone SVG document.
pub fn render(graph: &EstateGraph, labels: &DiagramLabels) -> String {
    render_for(graph, DiagramDetail::default(), labels)
}

/// Render at a given detail level. A summary is snapped to a share of an A4
/// page; a full export keeps whatever canvas its content needs.
pub fn render_for(graph: &EstateGraph, detail: DiagramDetail, labels: &DiagramLabels) -> String {
    let rung = layout::rung(graph);
    let placements = layout::absolutize(graph, &layout::layout_for(graph, detail));
    let routes = route::route(graph, &placements, &rung);
    // Routes escape past a node edge, so the canvas has to include them or the
    // viewBox stops matching what the rasteriser draws.
    let content = bounds(graph, &placements, &routes);
    let (content_width, content_height) = (content.width, content.height);

    // A report diagram is the width of the text column, full stop: the layout
    // has already justified its rows to the page width, so the width decides
    // the scale and the height simply follows the content. Snapping the height
    // up to a fixed share of the sheet instead — as this used to — meant the
    // height, not the width, set the scale, and every diagram ended up a
    // shrunken block adrift in white space.
    // In a report the page already gives the figure its margins, and the panels
    // around it run the full width of the column. Only the border needs room.
    let side = if detail.snaps_to_page() { 1.0 } else { MARGIN };
    let top_band = if detail.shows_title() {
        TITLE_BAND
    } else {
        side
    };
    // A graph with no boundaries to explain — a resource neighbourhood — gets
    // no key, so it must not pay for the band either.
    let keys = legend_entries(graph, labels);
    let legend_band = if keys.is_empty() { 0.0 } else { LEGEND_BAND };
    let width = if detail.snaps_to_page() {
        A4_PORTRAIT.width
    } else {
        content_width + 2.0 * side
    };
    let inner_width = width - 2.0 * side;
    // The one thing the content may not do is outgrow the sheet; past that it
    // scales down, which is the only case that leaves a horizontal margin.
    let ceiling = A4_PORTRAIT.height - top_band - legend_band - side;
    let scale = if detail.snaps_to_page() {
        (inner_width / content_width).min(ceiling / content_height)
    } else {
        1.0
    };
    let height = (top_band + content_height * scale + legend_band + side).round();
    // Centre horizontally; the content hangs from the top so the title band
    // and the legend keep their fixed positions on the canvas.
    // `content.x`/`content.y` are zero or negative: subtracting them brings an
    // upward- or leftward-escaping connector back inside the canvas.
    let offset_x = side + (inner_width - content_width * scale) / 2.0 - content.x * scale;
    let offset_y = top_band - content.y * scale;

    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="{FONT}" data-page-fraction="{f}">"#,
        w = fmt(width),
        h = fmt(height),
        f = if detail.snaps_to_page() {
            PageFraction::for_height(height).label()
        } else {
            "full"
        },
    );
    let _ = writeln!(
        out,
        r#"  <rect width="{}" height="{}" fill="white"/>"#,
        fmt(width),
        fmt(height)
    );
    out.push_str(concat!(
        "  <defs>\n",
        "    <marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" ",
        "markerWidth=\"6\" markerHeight=\"6\" orient=\"auto-start-reverse\">\n",
        "      <path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"#606065\"/>\n",
        "    </marker>\n",
        "  </defs>\n",
    ));
    if detail.shows_title() {
        let _ = writeln!(
            out,
            r#"  <text x="{}" y="28" font-size="18" font-weight="700" fill="{TEXT_PRIMARY}">{}</text>"#,
            fmt(side),
            escape(&graph.title),
        );
    }
    let _ = writeln!(
        out,
        r#"  <g transform="translate({},{}) scale({:.4})">"#,
        fmt(offset_x),
        fmt(offset_y),
        scale,
    );

    // Containers first, outermost first whatever order they were added in,
    // then edges, then icons — so edges run under icons but over containers.
    let mut containers: Vec<usize> = (0..graph.nodes.len())
        .filter(|&index| graph.nodes[index].kind.is_container())
        .collect();
    containers.sort_by_key(|&index| depth(graph, index));
    for index in containers {
        container(&mut out, graph, index, &placements[index], &rung);
    }
    for routed in &routes {
        edge_line(&mut out, &graph.edges[routed.edge], routed);
    }
    for (index, node) in graph.nodes.iter().enumerate() {
        if let NodeKind::Resource { azure_type } = &node.kind {
            resource_icon(&mut out, node, azure_type, &placements[index], &rung);
        }
    }

    out.push_str("  </g>\n");
    // The legend is canvas furniture, so it is drawn outside the scaled group
    // and stays the same size whatever the content had to shrink to.
    legend(&mut out, graph, &keys, height, labels);

    out.push_str("</svg>\n");
    out
}

/// How many containers a node sits inside.
fn depth(graph: &EstateGraph, index: usize) -> usize {
    std::iter::successors(graph.nodes[index].parent, |&parent| {
        graph.nodes[parent].parent
    })
    // A cycle in the parent chain must not hang the export.
    .take(graph.nodes.len())
    .count()
}

/// Boundaries this graph actually uses: `(fill, stroke, label)`. A simple
/// diagram is not captioned with boundaries it does not draw.
fn legend_entries<'a>(
    graph: &EstateGraph,
    labels: &'a DiagramLabels,
) -> Vec<(&'static str, &'static str, &'a str)> {
    legend_kinds(graph)
        .into_iter()
        .map(|kind| {
            let (fill, stroke) = container_palette(&kind);
            (fill, stroke, legend_words(&kind, labels))
        })
        .collect()
}

/// Caption for a container kind.
pub(crate) fn legend_words<'a>(kind: &NodeKind, labels: &'a DiagramLabels) -> &'a str {
    match kind {
        NodeKind::Vnet => &labels.legend.vnet,
        NodeKind::Subnet => &labels.legend.subnet,
        NodeKind::Zone => &labels.legend.zone,
        _ => "",
    }
}

/// Key to the boundaries, plus the count convention.
fn legend(
    out: &mut String,
    graph: &EstateGraph,
    entries: &[(&str, &str, &str)],
    canvas_height: f64,
    labels: &DiagramLabels,
) {
    if entries.is_empty() {
        return;
    }

    let y = canvas_height - 10.0;
    let mut x = 1.0;
    for (fill, stroke, label) in entries {
        let _ = writeln!(
            out,
            r#"    <rect x="{}" y="{}" width="18" height="11" rx="3" fill="{fill}" stroke="{stroke}"/>"#,
            fmt(x),
            fmt(y - 9.0),
        );
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="10" fill="{TEXT_SECONDARY}">{}</text>"#,
            fmt(x + 24.0),
            fmt(y),
            escape(label),
        );
        x += 24.0 + text_width(label, 10.0) + 20.0;
    }
    // The count convention only needs explaining when a tile actually carries one.
    if has_aggregates(graph) {
        let _ = writeln!(
            out,
            r##"    <text x="{}" y="{}" font-size="10" fill="{TEXT_SECONDARY}"><tspan fill="{TEXT_PRIMARY}" font-weight="600">×N</tspan>  {}</text>"##,
            fmt(x),
            fmt(y),
            escape(&labels.legend.aggregate),
        );
    }
}

/// Extent of everything drawn, as a rectangle rather than a size.
///
/// A connector that escapes up or left of the content — often the only clear
/// channel between two boxes sharing a row — runs at a negative coordinate.
/// Measuring the maximum alone left it outside the viewBox; the title band
/// happened to absorb the overhang at the top, so only a leftward escape
/// actually clipped, and then silently, in the PDF, DOCX and HTML that take
/// their diagrams from this SVG. Measuring both corners makes it a guarantee
/// rather than a coincidence. A connector's label counts too: one that runs
/// along the top was printed over the title.
pub(super) fn bounds(
    graph: &EstateGraph,
    placements: &[Placement],
    routes: &[route::EdgeRoute],
) -> Placement {
    let mut left = 0.0_f64;
    let mut top = 0.0_f64;
    let mut right = 0.0_f64;
    let mut bottom = 0.0_f64;
    for p in placements {
        left = left.min(p.x);
        top = top.min(p.y);
        right = right.max(p.x + p.width);
        bottom = bottom.max(p.y + p.height);
    }
    for routed in routes {
        for (x, y) in &routed.points {
            left = left.min(*x);
            top = top.min(*y);
            right = right.max(*x);
            bottom = bottom.max(*y);
        }
        if let Some((x, y)) = routed.label_at
            && let Some(label) = &graph.edges[routed.edge].label
        {
            let half = text_width(label, EDGE_LABEL) / 2.0;
            left = left.min(x - half);
            top = top.min(y - EDGE_LABEL);
            right = right.max(x + half);
            bottom = bottom.max(y + 3.0);
        }
    }
    Placement {
        x: left,
        y: top,
        width: (right - left).max(360.0).ceil(),
        height: (bottom - top).max(120.0).ceil(),
    }
}

fn container(
    out: &mut String,
    graph: &EstateGraph,
    index: usize,
    placement: &Placement,
    rung: &Rung,
) {
    let node = &graph.nodes[index];
    let (fill, stroke) = container_palette(&node.kind);
    // Told apart by fill and depth, as panels are in the app. Corners tighten
    // inwards so nested ones stay parallel.
    let radius = match node.kind {
        NodeKind::Subnet => 7.0,
        NodeKind::Vnet | NodeKind::Zone => 10.0,
        _ => 14.0,
    };
    let _ = writeln!(
        out,
        r#"    <rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{fill}" stroke="{stroke}"/>"#,
        fmt(placement.x),
        fmt(placement.y),
        fmt(placement.width),
        fmt(placement.height),
        fmt(radius),
    );
    let has_children = graph.nodes.iter().any(|n| n.parent == Some(index));
    let font = rung.container_label_px;
    // An empty subnet is a strip: name left, CIDR right, the same reading
    // order as a populated one. Centring it would imply content that isn't there.
    if !has_children && node.kind == NodeKind::Subnet {
        let baseline = placement.y + placement.height / 2.0 + font / 2.0 - 1.0;
        let band_end = placement.x + placement.width - 12.0;
        let reserved = node
            .sublabel
            .as_deref()
            .map_or(0.0, |value| text_width(value, font - 1.0) + 12.0);
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{}" fill="{TEXT_PRIMARY}">{}</text>"#,
            fmt(placement.x + 12.0),
            fmt(baseline),
            fmt(font),
            escape(&ellipsize(
                &node.label,
                font,
                placement.width - 24.0 - reserved
            )),
        );
        if let Some(sublabel) = &node.sublabel {
            let _ = writeln!(
                out,
                r#"    <text x="{}" y="{}" font-size="{}" text-anchor="end" fill="{TEXT_SECONDARY}">{}</text>"#,
                fmt(band_end),
                fmt(baseline),
                fmt(font - 1.0),
                escape(sublabel),
            );
        }
        return;
    }

    if !has_children {
        // A resource-group tile or peering stub: a plain box with its name
        // centred. The name is wrapped and clipped to the box — Azure group
        // names run to forty characters, and drawn as one unbroken line they
        // ran clean across their neighbours.
        let center_x = placement.x + placement.width / 2.0;
        let (font, lines) = fit_lines(
            &node.label,
            font,
            placement.width - 16.0,
            stub_label_lines(placement.height, font, node.sublabel.is_some()),
        );
        let line_height = font + 2.0;
        // Centre the whole block — name lines plus the count beneath them.
        let block =
            lines.len() as f64 * line_height + if node.sublabel.is_some() { font } else { 0.0 };
        let mut baseline = placement.y + (placement.height - block) / 2.0 + font;
        for line in &lines {
            let _ = writeln!(
                out,
                r#"    <text x="{}" y="{}" font-size="{}" text-anchor="middle" fill="{TEXT_PRIMARY}">{}</text>"#,
                fmt(center_x),
                fmt(baseline),
                fmt(font),
                escape(line),
            );
            baseline += line_height;
        }
        if let Some(sublabel) = &node.sublabel {
            let _ = writeln!(
                out,
                r#"    <text x="{}" y="{}" font-size="{}" text-anchor="middle" fill="{TEXT_SECONDARY}">{}</text>"#,
                fmt(center_x),
                fmt(baseline - 2.0),
                fmt(font - 2.0),
                escape(sublabel),
            );
        }
        return;
    }

    // Populated containers label top-left, the way the Azure reference
    // topologies do — a centred header competes with the content beneath it.
    // The band reads "[icon] name .......... CIDR"; the icon says the kind.
    let mut cursor = placement.x + 12.0;
    let baseline = placement.y + font + 8.0;
    let colour = container_label_colour(&node.kind);
    let band_end = placement.x + placement.width - 12.0;

    if let Some(glyph) = header_icon(&node.kind) {
        let size = font + 3.0;
        let _ = writeln!(
            out,
            r#"    <image x="{}" y="{}" width="{}" height="{}" href="{}"/>"#,
            fmt(cursor),
            fmt(baseline - size + 2.0),
            fmt(size),
            fmt(size),
            icons::svg_data_uri(glyph),
        );
        cursor += size + 7.0;
    }
    // The range or count sits at the far right of the band when both fit, and
    // on a line of its own when they do not. Neither is cut to make room for
    // the other: a range with its end missing says nothing.
    let beside = layout::header_fits(node, placement.width, rung);
    let name_end = match &node.sublabel {
        Some(value) if beside => band_end - text_width(value, font - 1.0) - 12.0,
        _ => band_end,
    };
    // The name shrinks to stay whole before it is allowed to be cut: a
    // subscription band is narrow in an estate-wide diagram, and
    // "node4-datawareho…" tells a reader less than the same name two points
    // smaller.
    let name_font = fit_font(&node.label, font, name_end - cursor);
    let _ = writeln!(
        out,
        r#"    <text x="{}" y="{}" font-size="{}" font-weight="600" fill="{colour}">{}</text>"#,
        fmt(cursor),
        fmt(baseline),
        fmt(name_font),
        escape(&ellipsize(&node.label, name_font, name_end - cursor)),
    );
    let Some(sublabel) = &node.sublabel else {
        return;
    };
    let size = fit_font(sublabel, font - 1.0, band_end - cursor);
    let (x, y, anchor) = if beside {
        (band_end, baseline, r#" text-anchor="end""#)
    } else {
        (cursor, baseline + font + 3.0, "")
    };
    let _ = writeln!(
        out,
        r#"    <text x="{}" y="{}" font-size="{}"{anchor} fill="{TEXT_SECONDARY}">{}</text>"#,
        fmt(x),
        fmt(y),
        fmt(size),
        escape(&ellipsize(sublabel, size, band_end - cursor)),
    );
}

/// Azure glyph shown at the head of a container band, or `None` where the
/// reference topologies show none (a subnet is identified by its border).
fn header_icon(kind: &NodeKind) -> Option<&'static str> {
    match kind {
        NodeKind::ResourceGroup => Some("microsoft.resources/resourcegroups"),
        NodeKind::Vnet => Some("microsoft.network/virtualnetworks"),
        NodeKind::Subscription => Some("microsoft.resources/subscriptions"),
        _ => None,
    }
}

fn container_label_colour(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Zone => TEXT_SECONDARY,
        _ => TEXT_PRIMARY,
    }
}

fn resource_icon(
    out: &mut String,
    node: &super::graph::Node,
    azure_type: &str,
    placement: &Placement,
    rung: &Rung,
) {
    if rung.beside {
        row(out, node, azure_type, placement, rung);
        return;
    }
    let center_x = placement.x + placement.width / 2.0;
    let icon = route::visual_box(placement, true, rung);
    let _ = writeln!(
        out,
        r#"    <image x="{}" y="{}" width="{}" height="{}" href="{}"/>"#,
        fmt(icon.x),
        fmt(icon.y),
        fmt(icon.width),
        fmt(icon.height),
        icons::svg_data_uri(azure_type),
    );
    let (font, lines) = fit_lines(
        &node.label,
        rung.label_px,
        placement.width - 8.0,
        rung.wrap_lines,
    );
    let line_height = font + 2.0;
    let mut line_y = icon.y + icon.height + rung.label_px + 3.0;
    for line in lines {
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{}" text-anchor="middle" fill="{TEXT_PRIMARY}">{}</text>"#,
            fmt(center_x),
            fmt(line_y),
            fmt(font),
            escape(&line),
        );
        line_y += line_height;
    }
    // The sublabel carries the count for an aggregate tile and the resource
    // name for a singleton; it is clipped to the slot so a long Azure name
    // cannot bleed across its neighbours.
    if let Some(sublabel) = &node.sublabel {
        let font = rung.label_px - 2.0;
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{}" text-anchor="middle" fill="{TEXT_SECONDARY}">{}</text>"#,
            fmt(center_x),
            fmt(line_y),
            fmt(font),
            escape(&ellipsize(sublabel, font, placement.width - 4.0)),
        );
    }
}

/// A resource as a row: the glyph, then the name over the type.
fn row(
    out: &mut String,
    node: &super::graph::Node,
    azure_type: &str,
    placement: &Placement,
    rung: &Rung,
) {
    let _ = writeln!(
        out,
        r##"    <rect x="{}" y="{}" width="{}" height="{}" rx="7" fill="#FFFFFF" stroke="#DCDCE0"/>"##,
        fmt(placement.x),
        fmt(placement.y),
        fmt(placement.width),
        fmt(placement.height),
    );
    let _ = writeln!(
        out,
        r#"    <image x="{}" y="{}" width="{}" height="{}" href="{}"/>"#,
        fmt(placement.x + ROW_INSET),
        fmt(placement.y + (placement.height - rung.icon) / 2.0),
        fmt(rung.icon),
        fmt(rung.icon),
        icons::svg_data_uri(azure_type),
    );
    let x = placement.x + 2.0 * ROW_INSET + rung.icon;
    let room = placement.x + placement.width - ROW_INSET - x;
    let font = fit_font(&node.label, rung.label_px, room);
    let middle = placement.y + placement.height / 2.0;
    let _ = writeln!(
        out,
        r#"    <text x="{}" y="{}" font-size="{}" fill="{TEXT_PRIMARY}">{}</text>"#,
        fmt(x),
        fmt(middle - 2.0),
        fmt(font),
        escape(&ellipsize(&node.label, font, room)),
    );
    if let Some(sublabel) = &node.sublabel {
        let font = rung.label_px - 2.0;
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{}" fill="{TEXT_SECONDARY}">{}</text>"#,
            fmt(x),
            fmt(middle + 13.0),
            fmt(font),
            escape(&ellipsize(sublabel, font, room)),
        );
    }
}

fn edge_line(out: &mut String, edge: &DiagEdge, routed: &route::EdgeRoute) {
    let (stroke, marker) = match edge.style {
        EdgeStyle::Solid => (TEXT_SECONDARY, r##" marker-end="url(#arrow)""##),
        EdgeStyle::Dashed => (super::drawio::peering_color(edge.label.as_deref()), ""),
        EdgeStyle::Association => (LINK, ""),
    };
    let _ = writeln!(
        out,
        r#"    <path d="{}" fill="none" stroke="{stroke}" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round"{marker}/>"#,
        route::svg_path(&routed.points, CORNER),
    );
    if let Some(label) = &edge.label
        && let Some((x, y)) = routed.label_at
    {
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{EDGE_LABEL}" text-anchor="middle" fill="{TEXT_SECONDARY}">{}</text>"#,
            fmt(x),
            fmt(y),
            escape(label),
        );
    }
}

pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn fmt(value: f64) -> String {
    if (value.round() - value).abs() < 0.01 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> DiagramLabels {
        crate::labels::Labels::default().diagram
    }
    use crate::diagram::graph::LayoutMode;
    use crate::diagram::graph::Node;

    #[test]
    fn escape_covers_xml_metacharacters() {
        assert_eq!(escape(r#"a<b>&"c""#), "a&lt;b&gt;&amp;&quot;c&quot;");
    }

    #[test]
    fn unit_wrap_label_leaves_a_short_name_on_one_line() {
        assert_eq!(
            wrap_label("short", &crate::diagram::page::COMFORTABLE),
            vec!["short"]
        );
    }

    /// Chunking by character count split type names mid-word
    /// ("Log Analytics W" / "orkspace"); breaks belong at separators.
    #[test]
    fn unit_wrap_label_breaks_at_word_boundaries_when_the_name_is_long() {
        assert_eq!(
            wrap_label(
                "Log Analytics Workspace",
                &crate::diagram::page::COMFORTABLE
            ),
            vec!["Log Analytics", "Workspace"]
        );
    }

    #[test]
    fn unit_wrap_label_breaks_hyphenated_names_after_the_hyphen() {
        let lines = wrap_label(
            "a-very-long-resource-name",
            &crate::diagram::page::COMFORTABLE,
        );

        assert!(
            lines.iter().all(|line| line.len() <= 16),
            "over budget: {lines:?}"
        );
        assert!(lines[0].ends_with('-'), "split mid-token: {lines:?}");
    }

    /// Two resource groups whose names differ only in the suffix printed as
    /// the same tile, because the label was cut without being marked and
    /// nothing then tried a smaller size.
    #[test]
    fn unit_a_name_shrinks_to_stay_whole_before_it_is_cut() {
        let (font, lines) = fit_lines("rg-n4-corp-dwh-logicapps-prod", 11.0, 80.0, 2);

        assert!(font < 11.0, "kept the full size and cut instead");
        assert_eq!(lines.concat(), "rg-n4-corp-dwh-logicapps-prod");
    }

    #[test]
    fn unit_a_name_too_long_for_any_size_is_marked_as_cut() {
        let (_, lines) = fit_lines("averyveryverylongunbreakabletoken", 11.0, 40.0, 1);

        assert!(lines[0].ends_with('…'), "cut silently: {lines:?}");
    }

    /// The band is for the name; a count that wanted more room than was left
    /// used to be printed straight over it.
    #[test]
    fn unit_a_header_name_and_its_count_never_share_the_same_pixels() {
        let graph = EstateGraph {
            title: String::new(),
            nodes: vec![
                Node {
                    label: "node4-datawarehouse".into(),
                    sublabel: Some("137 resources".into()),
                    kind: NodeKind::Subscription,
                    parent: None,
                },
                Node {
                    label: "rg".into(),
                    sublabel: None,
                    kind: NodeKind::ResourceGroup,
                    parent: Some(0),
                },
            ],
            edges: vec![],
            layout: LayoutMode::default(),
            ..EstateGraph::default()
        };

        let svg = render(&graph, &labels());

        assert!(svg.contains(">node4-datawarehouse<"), "name cut: {svg}");
        assert!(svg.contains(">137 resources<"), "count cut: {svg}");
    }

    #[test]
    fn unit_ellipsize_marks_a_name_it_had_to_cut() {
        let cut = ellipsize("an-extremely-long-resource-name", 11.0, 60.0);

        assert!(cut.ends_with('…') && cut.len() < 31, "got {cut:?}");
    }

    /// The sizing contract: a report diagram is exactly the width of the text
    /// column and never taller than the sheet, whatever the estate throws at it.
    #[test]
    fn unit_render_spans_the_page_width_and_never_outgrows_the_sheet() {
        for count in [1, 5, 20, 60] {
            let mut nodes = vec![Node {
                label: "rg".into(),
                sublabel: None,
                kind: NodeKind::ResourceGroup,
                parent: None,
            }];
            nodes.extend((0..count).map(|index| Node {
                label: format!("resource-{index}"),
                sublabel: None,
                kind: NodeKind::Resource {
                    azure_type: "microsoft.storage/storageaccounts".into(),
                },
                parent: Some(0),
            }));
            let graph = EstateGraph {
                title: "t".into(),
                nodes,
                edges: vec![],
                layout: LayoutMode::default(),
                ..EstateGraph::default()
            };

            let svg = render(&graph, &labels());

            let (width, height) = viewbox(&svg);
            assert_eq!(
                width,
                crate::diagram::page::A4_PORTRAIT.width,
                "{count} resources produced a {width}px canvas"
            );
            assert!(
                height <= crate::diagram::page::A4_PORTRAIT.height,
                "{count} resources produced a {height}px canvas, taller than the sheet"
            );
        }
    }

    /// The content is drawn at the width it was laid out for, so the drawing
    /// reaches the canvas edges instead of floating in the middle of it.
    #[test]
    fn unit_render_leaves_no_horizontal_slack_around_the_content() {
        let mut nodes = vec![Node {
            label: "rg".into(),
            sublabel: None,
            kind: NodeKind::ResourceGroup,
            parent: None,
        }];
        nodes.extend((0..13).map(|index| Node {
            label: format!("resource-{index}"),
            sublabel: None,
            kind: NodeKind::Resource {
                azure_type: "microsoft.storage/storageaccounts".into(),
            },
            parent: Some(0),
        }));
        let graph = EstateGraph {
            title: "t".into(),
            nodes,
            edges: vec![],
            layout: LayoutMode::default(),
            ..EstateGraph::default()
        };

        let svg = render(&graph, &labels());

        assert!(
            svg.contains(r#"transform="translate(1,"#),
            "content is inset past the margin: {svg}"
        );
    }

    #[test]
    fn unit_a_report_diagram_has_no_title_but_a_standalone_export_does() {
        let graph = EstateGraph {
            title: "estate".into(),
            nodes: vec![Node {
                label: "rg".into(),
                sublabel: None,
                kind: NodeKind::ResourceGroup,
                parent: None,
            }],
            edges: vec![],
            layout: LayoutMode::default(),
            ..EstateGraph::default()
        };

        assert!(!render_for(&graph, DiagramDetail::Summary, &labels()).contains(">estate<"));
        assert!(render_for(&graph, DiagramDetail::Full, &labels()).contains(">estate<"));
    }

    /// First and last numbers of the `viewBox`.
    fn viewbox(svg: &str) -> (f64, f64) {
        let attribute = svg
            .split_once(r#"viewBox="0 0 "#)
            .and_then(|(_, rest)| rest.split_once('"'))
            .expect("rendered SVG carries a viewBox");
        let mut parts = attribute.0.split_whitespace();
        let width = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let height = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        (width, height)
    }

    #[test]
    fn render_embeds_icons_and_escapes_labels() {
        let graph = EstateGraph {
            title: "t & t".into(),
            nodes: vec![
                Node {
                    label: "rg".into(),
                    sublabel: None,
                    kind: NodeKind::ResourceGroup,
                    parent: None,
                },
                Node {
                    label: "vm \"one\"".into(),
                    sublabel: Some("Virtual Machine".into()),
                    kind: NodeKind::Resource {
                        azure_type: "microsoft.compute/virtualmachines".into(),
                    },
                    parent: Some(0),
                },
            ],
            edges: vec![],
            layout: LayoutMode::default(),
            ..EstateGraph::default()
        };

        let svg = render_for(&graph, DiagramDetail::Full, &labels());

        assert!(svg.contains("t &amp; t"), "title escaped: {svg}");
        assert!(
            svg.contains("data:image/svg+xml;base64,"),
            "icon embedded: {svg}"
        );
        assert!(svg.contains("vm &quot;one&quot;"), "label escaped: {svg}");
    }

    /// A connector routed left of the content used to be cut off by the
    /// viewBox: the canvas was measured from the origin, not from the
    /// drawing's own top-left corner.
    #[test]
    fn unit_a_connector_left_of_the_content_stays_on_the_canvas() {
        let routes = [route::EdgeRoute {
            points: vec![(-40.0, 10.0), (-40.0, 90.0)],
            label_at: None,
            edge: 0,
            source_anchor: (route::Side::Left, 0.5),
            target_anchor: (route::Side::Left, 0.5),
        }];
        let placements = [Placement {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 200.0,
        }];

        let content = bounds(&EstateGraph::default(), &placements, &routes);

        assert_eq!(content.x, -40.0);
        assert_eq!(content.width, 440.0);
    }

    /// The words on a line along the top were printed over the title.
    #[test]
    fn unit_a_label_above_the_content_stays_on_the_canvas() {
        let graph = EstateGraph {
            edges: vec![DiagEdge {
                source: 0,
                target: 0,
                label: Some("Connected".into()),
                style: EdgeStyle::Dashed,
            }],
            ..EstateGraph::default()
        };
        let routes = [route::EdgeRoute {
            points: vec![(10.0, -8.0), (90.0, -8.0)],
            label_at: Some((50.0, -14.0)),
            edge: 0,
            source_anchor: (route::Side::Top, 0.5),
            target_anchor: (route::Side::Top, 0.5),
        }];

        let content = bounds(&graph, &[], &routes);

        assert_eq!(content.y, -14.0 - EDGE_LABEL);
    }
}
