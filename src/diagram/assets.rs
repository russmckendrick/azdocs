//! Prebuilt diagram bundle for report emitters: overviews (hierarchy and
//! network) and one summarised picture per resource group, each rendered
//! once as SVG and once as Mermaid text. Markdown embeds both, the HTML site
//! and single-file HTML the SVG, the PDF the SVG through Typst, and the DOCX
//! rasterises the same SVG to PNG at embed time.
//!
//! The per-VNet fan-out is never built here: no report consumes it, and
//! `azdocs diagram` renders it on demand.

use crate::error::DiagramError;
use crate::labels::DiagramLabels;
use crate::store::Store;

use super::graph::{DiagramScope, EstateGraph};
use super::page::DiagramDetail;
use super::{mermaid, svg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramAssetKind {
    Hierarchy,
    Network,
    /// One resource group, summarised to fit a share of the page.
    ResourceGroup,
}

#[derive(Debug)]
pub struct DiagramAsset {
    /// Unique across the whole set — safe as a file stem.
    pub slug: String,
    pub title: String,
    pub kind: DiagramAssetKind,
    pub svg: String,
    /// The same graph as Mermaid text, for hosts that render it natively.
    pub mermaid: String,
    /// Set on [`DiagramAssetKind::ResourceGroup`] assets: the
    /// `<subscription id>/<group name>` key its report section is filed under.
    /// Group names repeat across subscriptions, so the name alone will not do.
    pub group_key: Option<String>,
}

/// Ceiling on per-group diagrams, and the default of `[report]
/// max_group_diagrams` for the printed reports. Exceeding it is logged, never
/// silent.
pub const MAX_GROUP_DIAGRAMS: usize = 60;

/// Build the overview diagrams for a snapshot, rendered to SVG. Empty graphs
/// (e.g. the network view of a VNet-less estate) are omitted.
pub fn build_overviews(
    store: &Store,
    snapshot_id: &str,
    scope: &DiagramScope,
    labels: &DiagramLabels,
) -> Result<Vec<DiagramAsset>, DiagramError> {
    let mut assets = Vec::new();
    let mut push = |slug: &str, kind: DiagramAssetKind, graph: &EstateGraph| {
        if !graph.nodes.is_empty() {
            assets.push(DiagramAsset {
                slug: slug.to_owned(),
                title: graph.title.clone(),
                kind,
                svg: svg::render(graph, labels),
                mermaid: mermaid::render(graph, labels),
                group_key: None,
            });
        }
    };

    let hierarchy = EstateGraph::hierarchy(store, snapshot_id, scope, labels)?;
    push("hierarchy", DiagramAssetKind::Hierarchy, &hierarchy);
    let network = EstateGraph::network(store, snapshot_id, scope, labels)?;
    push("network", DiagramAssetKind::Network, &network);

    assets.extend(group_summaries(store, snapshot_id, scope, labels)?);
    Ok(assets)
}

/// The groups worth a picture and the peered networks, for the printed
/// reports. Everything takes in each group whose picture would say more than
/// its list does, largest first, up to `cap`.
pub fn build_studies(
    store: &Store,
    snapshot_id: &str,
    scope: &DiagramScope,
    labels: &DiagramLabels,
    insight: &crate::report::insight::Insight,
    depth: crate::report::ReportDepth,
    cap: usize,
) -> Result<Vec<DiagramAsset>, DiagramError> {
    /// Fewer resources, or fewer types of them, are a list rather than a
    /// picture.
    const FEWEST: (usize, usize) = (5, 3);
    let everything = depth == crate::report::ReportDepth::Everything;
    let wanted: Vec<&str> = insight
        .groups
        .iter()
        .filter(|group| {
            group.drawn || (everything && group.resources >= FEWEST.0 && group.types >= FEWEST.1)
        })
        .map(|group| group.key.as_str())
        .collect();
    if wanted.len() > cap {
        tracing::warn!(
            total = wanted.len(),
            cap,
            "too many resource groups to draw; the rest are listed without a diagram"
        );
    }
    let studied: std::collections::BTreeSet<&str> = wanted.into_iter().take(cap).collect();
    let mut groups =
        EstateGraph::per_resource_group(store, snapshot_id, scope, DiagramDetail::Summary, labels)?;
    groups.retain(|named| {
        !named.graph.nodes.is_empty()
            && named
                .group_key
                .as_deref()
                .is_some_and(|key| studied.contains(key))
    });
    let mut assets: Vec<_> = groups.iter().map(|named| summary(named, labels)).collect();
    let peerings = EstateGraph::peered(store, snapshot_id, scope, labels)?;
    if !peerings.edges.is_empty() {
        assets.push(DiagramAsset {
            slug: "peerings".to_owned(),
            title: peerings.title.clone(),
            kind: DiagramAssetKind::Network,
            svg: svg::render_for(&peerings, DiagramDetail::Summary, labels),
            mermaid: mermaid::render_for(&peerings, DiagramDetail::Summary, labels),
            group_key: None,
        });
    }
    Ok(assets)
}

fn summary(named: &super::graph::NamedGraph, labels: &DiagramLabels) -> DiagramAsset {
    DiagramAsset {
        slug: format!("rg-{}", named.slug),
        title: named.sheet_name.clone(),
        kind: DiagramAssetKind::ResourceGroup,
        svg: svg::render_for(&named.graph, DiagramDetail::Summary, labels),
        mermaid: mermaid::render_for(&named.graph, DiagramDetail::Summary, labels),
        group_key: named.group_key.clone(),
    }
}

/// One summarised diagram for each resource group, for the docs tree and site.
fn group_summaries(
    store: &Store,
    snapshot_id: &str,
    scope: &DiagramScope,
    labels: &DiagramLabels,
) -> Result<Vec<DiagramAsset>, DiagramError> {
    let cap = MAX_GROUP_DIAGRAMS;
    let mut assets = Vec::new();
    // One summarised diagram per resource group. The estate-wide view cannot
    // show 294 resources on a page at any readable size, but a group at a time
    // can — with its resources aggregated by type, which is what keeps each
    // one inside a share of the sheet.
    let groups =
        EstateGraph::per_resource_group(store, snapshot_id, scope, DiagramDetail::Summary, labels)?;
    if groups.len() > cap {
        tracing::warn!(
            total = groups.len(),
            cap,
            "too many resource groups to diagram individually; the remainder \
             are reported without a diagram"
        );
    }
    for named in groups.iter().take(cap) {
        if named.graph.nodes.is_empty() {
            continue;
        }
        assets.push(summary(named, labels));
    }
    Ok(assets)
}
