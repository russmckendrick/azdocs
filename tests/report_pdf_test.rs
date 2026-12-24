mod common;

use std::collections::BTreeMap;

use azdocs::diagram::assets::DiagramAsset;
use azdocs::report::branding::BrandingContext;
use azdocs::report::{ReportContext, ReportDepth, ReportKind, pdf};

/// Typst rendering shares process-global state, so two `pdf::render` calls on
/// different threads can interleave through it. Every real invocation is its
/// own process, so that is not a product concern — but it does mean the
/// byte-identity assertion below cannot race its sibling tests. Serialise
/// every render in this binary rather than weaken what is asserted.
static RENDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn render_locked(
    report: &ReportContext,
    depth: ReportDepth,
    branding: &BrandingContext,
    diagrams: &[DiagramAsset],
) -> (Vec<u8>, Vec<String>) {
    let _guard = RENDER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    pdf::render(report, ReportKind::Full, depth, branding, diagrams).unwrap()
}

fn seeded() -> (ReportContext, Vec<DiagramAsset>) {
    common::seeded_report(ReportDepth::Overview)
}

fn extract_all_text(bytes: &[u8]) -> (usize, String) {
    let document = lopdf::Document::load_mem(bytes).unwrap();
    let pages: Vec<u32> = document.get_pages().keys().copied().collect();
    let text = document.extract_text(&pages).unwrap();
    (pages.len(), text)
}

#[test]
fn pdf_contains_title_findings_and_resource_group_text() {
    let (report, diagrams) = seeded();

    let branding = BrandingContext::default();
    let (bytes, _) = render_locked(&report, ReportDepth::Overview, &branding, &diagrams);

    let (page_count, text) = extract_all_text(&bytes);
    assert!(page_count >= 3, "expected >= 3 pages, got {page_count}");
    assert!(
        text.contains(&branding.labels.report.document.full),
        "title missing"
    );
    assert!(
        text.contains(&branding.labels.report.risk.first),
        "findings heading missing"
    );
    assert!(text.contains("rg-app"), "resource group name missing");
}

/// What the catalogue's names stand for. Typst writes them as one flat list.
fn named_destinations(document: &lopdf::Document) -> BTreeMap<Vec<u8>, lopdf::Object> {
    let resolve = |object| document.dereference(object).unwrap().1;
    let Ok(names) = document.catalog().unwrap().get(b"Names") else {
        return BTreeMap::new();
    };
    let destinations = resolve(names).as_dict().unwrap().get(b"Dests").unwrap();
    resolve(destinations)
        .as_dict()
        .unwrap()
        .get(b"Names")
        .and_then(lopdf::Object::as_array)
        .unwrap()
        .chunks(2)
        .map(|pair| {
            let target = resolve(&pair[1]);
            let target = target
                .as_dict()
                .map_or(target, |named| resolve(named.get(b"D").unwrap()));
            (pair[0].as_str().unwrap().to_vec(), target.clone())
        })
        .collect()
}

#[test]
fn pdf_resource_links_resolve_to_document_pages() {
    let (report, diagrams) = common::seeded_report(ReportDepth::Everything);
    let branding = BrandingContext::default();
    let (bytes, _) = render_locked(&report, ReportDepth::Everything, &branding, &diagrams);
    let document = lopdf::Document::load_mem(&bytes).unwrap();
    let pages: std::collections::BTreeSet<_> = document.get_pages().into_values().collect();
    let names = named_destinations(&document);
    let mut internal_links = 0;
    for object in document.objects.values() {
        let Ok(dict) = object.as_dict() else { continue };
        if dict.get(b"Subtype").and_then(lopdf::Object::as_name).ok() != Some(b"Link") {
            continue;
        }
        let destination = if let Ok(action) = dict.get(b"A").and_then(lopdf::Object::as_dict) {
            if action.get(b"S").and_then(lopdf::Object::as_name).ok() != Some(b"GoTo") {
                continue;
            }
            action.get(b"D").ok()
        } else {
            // Typst 0.15 writes internal annotation targets directly as
            // `/Dest`; older releases wrapped them in a `/GoTo` action.
            dict.get(b"Dest").ok()
        };
        let Some(destination) = destination else {
            continue;
        };
        let (_, destination) = document.dereference(destination).unwrap();
        // A heading is named once and its links give only the name.
        let destination = match destination.as_str() {
            Ok(name) => names
                .get(name)
                .unwrap_or_else(|| panic!("{} leads nowhere", String::from_utf8_lossy(name))),
            Err(_) => destination,
        };
        let parts = destination.as_array().unwrap();
        let target = parts[0].as_reference().unwrap();
        assert!(pages.contains(&target), "link points outside this PDF");
        internal_links += 1;
    }
    assert!(
        internal_links >= report.analysis.resources.len(),
        "resources must link to one another"
    );
}

/// Unresolved findings still need their complete scope: a short resource name
/// alone could misattribute a finding to a similarly named stored resource.
#[test]
fn pdf_wraps_unresolved_finding_ids_instead_of_clipping_them() {
    let (mut report, diagrams) = seeded();
    let id = "/subscriptions/sub-missing/resourcegroups/rg-missing/providers/microsoft.desktopvirtualization/hostpools/hp-missing";
    report.analysis.issues[0].occurrences[0].resource_id = Some(id.into());

    // The affected resources are what the back of the report goes through.
    report.analysis.issues[0].resource_ids.insert(id.into());

    let branding = BrandingContext::default();
    let (bytes, _) = render_locked(&report, ReportDepth::Everything, &branding, &diagrams);

    let (_, text) = extract_all_text(&bytes);
    let stripped: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{200b}')
        .collect();
    assert!(
        stripped.contains(id),
        "full ARM id should be present, wrapped rather than truncated"
    );
}
