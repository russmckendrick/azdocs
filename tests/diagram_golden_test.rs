mod common;

use std::collections::HashSet;

use azdocs::diagram::graph::NamedGraph;
use azdocs::diagram::page::DiagramDetail;
use azdocs::diagram::workbook::Workbook;
use azdocs::diagram::{DiagramScope, EstateGraph, drawio, mermaid, png, svg};
use azdocs::error::StoreError;
use azdocs::labels::{DiagramLabels, Labels};
use azdocs::report::theme::ThemeTokens;
use azdocs::store::Store;
use quick_xml::events::Event;

fn labels() -> DiagramLabels {
    Labels::default().diagram
}

fn seeded() -> (Store, String) {
    let store = Store::open_in_memory().unwrap();
    let id = common::seed_estate(&store);
    (store, id)
}

/// Base64 icon payloads are opaque; collapse them so SVG goldens stay
/// reviewable and survive icon-art changes.
fn svg_insta_settings() -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    settings.add_filter(
        r"data:image/svg\+xml;base64,[A-Za-z0-9+/=]+",
        "data:image/svg+xml;base64,[icon]",
    );
    settings
}

fn workbook_xml(store: &Store, id: &str) -> String {
    let (labels, tokens) = (Labels::default(), ThemeTokens::default());
    Workbook::build(store, id, &DiagramScope::default(), &labels, &tokens)
        .unwrap()
        .render()
}

/// draw.io files embed SVGs without the usual `;base64`.
fn drawio_insta_settings() -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    settings.add_filter(
        r"data:image/svg\+xml,[A-Za-z0-9+/=]+",
        "data:image/svg+xml,[image]",
    );
    // The seeded snapshot is taken as the test runs.
    settings.add_filter(
        r"Snapshot \d+ \w+ \d{4}, \d{2}:\d{2} UTC",
        "Snapshot [time]",
    );
    settings
}

#[test]
fn mermaid_outputs_match_golden_files() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();

    for (name, graph) in [
        (
            "hierarchy",
            EstateGraph::hierarchy(&store, &id, &DiagramScope::default(), &labels()).unwrap(),
        ),
        (
            "resources",
            EstateGraph::resources(&store, &id, &scope, &labels()).unwrap(),
        ),
        (
            "network",
            EstateGraph::network(&store, &id, &scope, &labels()).unwrap(),
        ),
    ] {
        insta::assert_snapshot!(
            format!("mermaid_{name}"),
            mermaid::render(&graph, &labels())
        );
    }
}

#[test]
fn drawio_outputs_match_golden_files() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();

    for (name, graph) in [
        (
            "hierarchy",
            EstateGraph::hierarchy(&store, &id, &DiagramScope::default(), &labels()).unwrap(),
        ),
        (
            "resources",
            EstateGraph::resources(&store, &id, &scope, &labels()).unwrap(),
        ),
        (
            "network",
            EstateGraph::network(&store, &id, &scope, &labels()).unwrap(),
        ),
    ] {
        drawio_insta_settings().bind(|| {
            insta::assert_snapshot!(
                format!("drawio_{name}"),
                drawio::render_for(&graph, DiagramDetail::Full, &labels())
            );
        });
    }
}

fn assert_unique_resolving_ids(xml: &str) {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut ids = HashSet::new();
    let mut references = Vec::new();
    loop {
        match reader.read_event().expect("well-formed XML") {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e)
                if matches!(e.name().as_ref(), "mxCell" | "UserObject") =>
            {
                for attribute in e.attributes().map(Result::unwrap) {
                    let value = attribute.value.into_owned();
                    match attribute.key.as_ref() {
                        "id" => {
                            assert!(ids.insert(value.clone()), "duplicate id {value}");
                        }
                        "parent" | "source" | "target" => references.push(value),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    for reference in references {
        assert!(ids.contains(&reference), "dangling reference {reference}");
    }
}

#[test]
fn drawio_xml_is_well_formed_with_unique_resolving_ids() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();
    let xml = drawio::render_for(
        &EstateGraph::network(&store, &id, &scope, &labels()).unwrap(),
        DiagramDetail::Full,
        &labels(),
    );

    assert_unique_resolving_ids(&xml);
}

#[test]
fn workbook_xml_has_file_wide_unique_resolving_ids() {
    let (store, id) = seeded();

    assert_unique_resolving_ids(&workbook_xml(&store, &id));
}

#[test]
fn workbook_matches_golden_file() {
    let (store, id) = seeded();

    drawio_insta_settings().bind(|| {
        insta::assert_snapshot!("drawio_workbook", workbook_xml(&store, &id));
    });
}

/// Values of `key` in every element called `name`.
fn attributes(xml: &str, name: &str, key: &str) -> Vec<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut found = Vec::new();
    loop {
        match reader.read_event().expect("well-formed XML") {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == name => {
                found.extend(
                    e.attributes()
                        .map(Result::unwrap)
                        .filter(|attribute| attribute.key.as_ref() == key)
                        .map(|attribute| attribute.value.into_owned()),
                );
            }
            _ => {}
        }
    }
    found
}

#[test]
fn workbook_index_leads_to_every_other_sheet_and_back() {
    let (store, id) = seeded();
    let xml = workbook_xml(&store, &id);
    let sheets: HashSet<String> = attributes(&xml, "diagram", "id").into_iter().collect();
    let index = xml.split("</diagram>").next().unwrap().to_owned() + "</diagram></mxfile>";
    let target = |link: &String| link.strip_prefix("data:page/id,").map(str::to_owned);

    let reached: HashSet<String> = attributes(&index, "UserObject", "link")
        .iter()
        .filter_map(target)
        .collect();
    let every: Vec<String> = attributes(&xml, "UserObject", "link")
        .iter()
        .filter_map(target)
        .collect();

    assert_eq!(reached.len(), sheets.len() - 1, "a sheet has no way in");
    assert!(
        every.iter().all(|link| sheets.contains(link)),
        "a dead link"
    );
    let back = every.iter().filter(|link| *link == "azdocs-0").count();
    assert_eq!(back, sheets.len() - 1, "a sheet has no way back");
}

/// draw.io opens a second page for anything above or left of the first one,
/// which put half a blank sheet over the network.
#[test]
fn workbook_draws_nothing_off_the_top_or_the_left() {
    let (store, id) = seeded();
    let xml = workbook_xml(&store, &id);

    for (element, key) in [
        ("mxPoint", "x"),
        ("mxPoint", "y"),
        ("mxGeometry", "x"),
        ("mxGeometry", "y"),
    ] {
        // A label's own offset is measured from its line, so it can be either.
        let xml = xml
            .lines()
            .filter(|line| !line.contains(r#"as="offset""#))
            .collect::<Vec<_>>()
            .join("\n");
        for value in attributes(&xml, element, key) {
            assert!(
                value.parse::<f64>().unwrap() >= 0.0,
                "{element} {key}={value}"
            );
        }
    }
}

#[test]
fn workbook_has_a_row_for_every_private_endpoint_and_security_group() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();
    let resources = store.resources(&id).unwrap();
    let named = |azure_type: &str| -> HashSet<String> {
        resources
            .iter()
            .filter(|r| r.azure_type == azure_type)
            .map(|r| r.name.clone())
            .collect()
    };

    for (graph, azure_type) in [
        (
            EstateGraph::private_links(&store, &id, &scope, &labels()).unwrap(),
            "microsoft.network/privateendpoints",
        ),
        (
            EstateGraph::security_groups(&store, &id, &scope, &labels()).unwrap(),
            "microsoft.network/networksecuritygroups",
        ),
    ] {
        let wanted = named(azure_type);
        let drawn: HashSet<String> = graph.nodes.iter().map(|node| node.label.clone()).collect();

        assert!(!wanted.is_empty(), "the estate has none: {azure_type}");
        assert!(wanted.is_subset(&drawn), "missing from {drawn:?}");
        assert!(!graph.edges.is_empty(), "nothing joined: {azure_type}");
    }
}

#[test]
fn svg_outputs_match_golden_files() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();

    svg_insta_settings().bind(|| {
        for (name, graph) in [
            (
                "hierarchy",
                EstateGraph::hierarchy(&store, &id, &DiagramScope::default(), &labels()).unwrap(),
            ),
            (
                "resources",
                EstateGraph::resources(&store, &id, &scope, &labels()).unwrap(),
            ),
            (
                "network",
                EstateGraph::network(&store, &id, &scope, &labels()).unwrap(),
            ),
        ] {
            insta::assert_snapshot!(format!("svg_{name}"), svg::render(&graph, &labels()));
        }
    });
}

#[test]
fn svg_fan_out_graphs_match_golden_files() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();
    let vnets = EstateGraph::per_vnet(&store, &id, &scope, &labels()).unwrap();
    let groups =
        EstateGraph::per_resource_group(&store, &id, &scope, DiagramDetail::Full, &labels())
            .unwrap();

    // Named groups rather than the first by slug: the AKS node group sorts
    // ahead of rg-app, and rg-app is the picture worth reviewing.
    let vnet = vnets.iter().find(|v| v.slug == "vnet-app").unwrap();
    let group = groups.iter().find(|g| g.slug == "rg-app").unwrap();
    svg_insta_settings().bind(|| {
        insta::assert_snapshot!(
            format!("svg_vnet_{}", vnet.slug),
            svg::render(&vnet.graph, &labels())
        );
        insta::assert_snapshot!(
            format!("svg_rg_{}", group.slug),
            svg::render(&group.graph, &labels())
        );
    });
}

#[test]
fn fan_out_builders_are_deterministic_with_sorted_slugs() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();

    type FanOut =
        fn(&Store, &str, &DiagramScope, &DiagramLabels) -> Result<Vec<NamedGraph>, StoreError>;
    let per_group: FanOut = |store, id, scope, labels| {
        EstateGraph::per_resource_group(store, id, scope, DiagramDetail::Full, labels)
    };
    for build in [EstateGraph::per_vnet as FanOut, per_group] {
        let first = build(&store, &id, &scope, &labels()).unwrap();
        let second = build(&store, &id, &scope, &labels()).unwrap();

        assert!(!first.is_empty(), "fixture estate produces fan-out graphs");
        let slugs: Vec<&str> = first.iter().map(|n| n.slug.as_str()).collect();
        let mut sorted = slugs.clone();
        sorted.sort();
        assert_eq!(slugs, sorted, "slugs are sorted");
        assert_eq!(
            slugs.len(),
            slugs.iter().collect::<HashSet<_>>().len(),
            "slugs are unique"
        );
        assert_eq!(
            first.len(),
            second.len(),
            "same graphs across identical builds"
        );
        for (a, b) in first.iter().zip(&second) {
            assert_eq!(a.slug, b.slug);
            assert_eq!(a.sheet_name, b.sheet_name);
            assert_eq!(
                svg::render(&a.graph, &labels()),
                svg::render(&b.graph, &labels())
            );
        }
    }
}

fn viewbox_size(svg_text: &str) -> (f32, f32) {
    let start = svg_text.find("viewBox=\"").expect("viewBox present") + "viewBox=\"".len();
    let end = svg_text[start..].find('"').expect("closing quote") + start;
    let parts: Vec<f32> = svg_text[start..end]
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    (parts[2], parts[3])
}

fn png_ihdr_size(png_bytes: &[u8]) -> (u32, u32) {
    assert!(
        png_bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "PNG signature"
    );
    let width = u32::from_be_bytes(png_bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png_bytes[20..24].try_into().unwrap());
    (width, height)
}

#[test]
fn png_renders_every_graph_at_twice_the_svg_size() {
    let (store, id) = seeded();
    let scope = DiagramScope::default();

    let mut graphs = vec![
        EstateGraph::hierarchy(&store, &id, &DiagramScope::default(), &labels()).unwrap(),
        EstateGraph::resources(&store, &id, &scope, &labels()).unwrap(),
        EstateGraph::network(&store, &id, &scope, &labels()).unwrap(),
        EstateGraph::peerings(&store, &id, &scope, &labels()).unwrap(),
    ];
    graphs.extend(
        EstateGraph::per_vnet(&store, &id, &scope, &labels())
            .unwrap()
            .into_iter()
            .map(|n| n.graph),
    );
    graphs.extend(
        EstateGraph::per_resource_group(&store, &id, &scope, DiagramDetail::Full, &labels())
            .unwrap()
            .into_iter()
            .map(|n| n.graph),
    );

    for graph in &graphs {
        let svg_text = svg::render(graph, &labels());
        let (svg_width, svg_height) = viewbox_size(&svg_text);
        let png_bytes = png::from_svg(&svg_text, 2.0).unwrap();

        assert!(!png_bytes.is_empty());
        let (width, height) = png_ihdr_size(&png_bytes);
        assert_eq!(width, (svg_width * 2.0) as u32, "{}", graph.title);
        assert_eq!(height, (svg_height * 2.0) as u32, "{}", graph.title);
    }
}

#[test]
fn network_graph_places_vm_in_subnet_not_nic() {
    let (store, id) = seeded();
    let graph = EstateGraph::network(&store, &id, &DiagramScope::default(), &labels()).unwrap();

    let labels: Vec<&str> = graph.nodes.iter().map(|n| n.label.as_str()).collect();
    assert!(
        labels.contains(&"vm-app-01") && !labels.contains(&"vm-app-01-nic"),
        "labels: {labels:?}"
    );
}

#[test]
fn network_graph_deduplicates_bidirectional_peering() {
    let (store, id) = seeded();
    let graph = EstateGraph::network(&store, &id, &DiagramScope::default(), &labels()).unwrap();

    let peerings = graph
        .edges
        .iter()
        .filter(|e| e.label.as_deref() == Some("Connected"))
        .count();
    assert_eq!(peerings, 1);
}

#[test]
fn resources_graph_scopes_to_subscription() {
    let (store, id) = seeded();
    let scope = DiagramScope {
        subscription: Some("sub-dev".to_owned()),
        resource_group: None,
    };

    let graph = EstateGraph::resources(&store, &id, &scope, &labels()).unwrap();

    let labels: Vec<&str> = graph.nodes.iter().map(|n| n.label.as_str()).collect();
    assert!(
        labels.contains(&"web-dev") && !labels.contains(&"vm-app-01"),
        "labels: {labels:?}"
    );
}
