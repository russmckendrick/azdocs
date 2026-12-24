mod common;

use azdocs::{
    model::websites::{CaptureStatus, CapturedWebsite},
    report::{
        ReportContext, ReportDepth, ReportKind, branding::BrandingContext, docx, html, pdf, site,
    },
    store::Store,
};
use std::io::{Cursor, Read};

fn seeded() -> (Store, String, Vec<u8>) {
    let store = Store::open_in_memory().unwrap();
    let id = common::seed_estate(&store);
    let png = common::seed_website_evidence(&store, &id);
    (store, id, png)
}

#[test]
fn html_and_site_embed_saved_evidence_and_retain_failed_refreshes_offline() {
    let (store, id, png) = seeded();
    let url = "https://web-dev.azurewebsites.net/";
    store
        .record_website_attempt(
            &id,
            url,
            CaptureStatus::Failed,
            Some("DNS failure <script>alert(1)</script>"),
        )
        .unwrap();
    let report = ReportContext::build(&store, &id).unwrap();
    let branding = BrandingContext::default();
    let html = html::render(&report, &branding, &[]).unwrap();
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("2026-09-12T10:00:00Z"));
    assert!(html.contains("DNS failure &lt;script&gt;"));
    assert!(!html.contains("DNS failure <script>"));
    assert_eq!(html, html::render(&report, &branding, &[]).unwrap());
    let dir = tempfile::tempdir().unwrap();
    site::write(&report, &branding, &[], dir.path()).unwrap();
    assert_eq!(
        std::fs::read(dir.path().join("websites/website-0.png")).unwrap(),
        png
    );
    let index = std::fs::read_to_string(dir.path().join("index.html")).unwrap();
    let resource =
        std::fs::read_to_string(dir.path().join("resources/development/rg-dev.html")).unwrap();
    assert!(index.contains("src=\"websites/website-0.png\""));
    assert!(resource.contains("src=\"../../websites/website-0.png\""));
    assert!(
        ReportContext::build_for_desktop(&store, &id)
            .unwrap()
            .websites
            .captures[url]
            .png
            .is_empty()
    );
}

#[test]
fn printed_reports_show_the_photograph_and_link_to_the_site() {
    let (store, id, png) = seeded();
    let url = "https://web-dev.azurewebsites.net/";
    let report = ReportContext::build(&store, &id).unwrap();
    let branding = BrandingContext::default();
    let title = &branding.labels.report.infrastructure.websites;

    for kind in [ReportKind::Infrastructure, ReportKind::Full] {
        let (bytes, _) = pdf::render(&report, kind, ReportDepth::Overview, &branding, &[]).unwrap();
        let document = lopdf::Document::load_mem(&bytes).unwrap();
        let pages: Vec<_> = document.get_pages().keys().copied().collect();
        assert!(
            document
                .extract_text(&pages)
                .unwrap()
                .contains(title.as_str())
        );
        assert!(
            document
                .objects
                .values()
                .any(|value| value.as_stream().is_ok_and(|stream| stream
                    .dict
                    .get(b"Width")
                    .and_then(lopdf::Object::as_i64)
                    .ok()
                    == Some(1440))),
            "{kind:?}: the PDF has no photograph"
        );
        assert!(
            document.objects.values().any(|object| {
                object
                    .as_dict()
                    .ok()
                    .and_then(|dict| dict.get(b"A").ok())
                    .and_then(|action| action.as_dict().ok())
                    .and_then(|action| action.get(b"URI").ok())
                    .and_then(|uri| uri.as_str().ok())
                    == Some(url.as_bytes())
            }),
            "{kind:?}: the PDF has no link to the site"
        );

        let bytes = docx::render(&report, kind, ReportDepth::Overview, &branding, &[]).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut part = |name: &str| {
            let mut content = String::new();
            archive
                .by_name(name)
                .unwrap()
                .read_to_string(&mut content)
                .unwrap();
            content
        };
        assert!(part("word/document.xml").contains(title.as_str()));
        assert!(part("word/_rels/document.xml.rels").contains(url));
        assert!(
            (0..archive.len()).any(|index| {
                let mut bytes = Vec::new();
                let mut file = archive.by_index(index).unwrap();
                file.read_to_end(&mut bytes).unwrap();
                bytes == png
            }),
            "{kind:?}: the Word file has no photograph"
        );
    }
}

#[test]
fn printed_report_keeps_the_older_photograph_and_its_date_when_a_refresh_fails() {
    let (store, id, png) = seeded();
    store
        .record_website_attempt(
            &id,
            "https://web-dev.azurewebsites.net/",
            CaptureStatus::Failed,
            Some("DNS failure"),
        )
        .unwrap();
    let report = ReportContext::build(&store, &id).unwrap();
    let branding = BrandingContext::default();

    let bytes = docx::render(
        &report,
        ReportKind::Infrastructure,
        ReportDepth::Overview,
        &branding,
        &[],
    )
    .unwrap();

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("12 September 2026"), "when it was taken");
    assert!(xml.contains(&branding.labels.common.websites.states["failed"]));
    assert!((0..archive.len()).any(|index| {
        let mut bytes = Vec::new();
        let mut file = archive.by_index(index).unwrap();
        file.read_to_end(&mut bytes).unwrap();
        bytes == png
    }));
}

#[test]
fn captured_fixture_survives_a_cancelled_attempt_with_original_timestamp() {
    let (store, id, png) = seeded();
    let url = "https://web-dev.azurewebsites.net/";
    store
        .record_website_attempt(&id, url, CaptureStatus::Cancelled, None)
        .unwrap();
    let saved = store.website_captures(&id, true).unwrap().remove(0);
    assert_eq!(saved.png, png);
    assert_eq!(saved.captured_at.as_deref(), Some("2026-09-12T10:00:00Z"));
    assert_eq!(saved.status, CaptureStatus::Cancelled);
    store
        .save_website_capture(
            &id,
            url,
            &CapturedWebsite {
                final_url: url.into(),
                captured_at: "2026-09-13T10:00:00Z".into(),
                renderer: "fixture".into(),
                png: png.clone(),
            },
        )
        .unwrap();
    assert_eq!(store.website_png(&id, url).unwrap(), Some(png));
}
