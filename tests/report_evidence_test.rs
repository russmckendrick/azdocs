mod common;

use std::io::Read;

use azdocs::model::{Finding, QueryRun, Severity};
use azdocs::report::branding::BrandingContext;
use azdocs::report::{ReportContext, ReportDepth, ReportKind, docx, pdf};
use azdocs::store::Store;
use quick_xml::events::Event;
use serde_json::json;

fn word_xml(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

fn table_rows(xml: &str) -> Vec<Vec<String>> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => match e.name().as_ref() {
                "w:tr" => row.clear(),
                "w:tc" => cell.clear(),
                "w:t" => in_text = true,
                _ => {}
            },
            Event::Text(e) if in_text => cell.push_str(e.as_ref()),
            Event::End(e) => match e.name().as_ref() {
                "w:t" => in_text = false,
                "w:tc" => row.push(cell.replace('\u{200b}', "")),
                "w:tr" => rows.push(std::mem::take(&mut row)),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    rows
}

#[test]
fn printed_reports_count_repeated_findings_without_repeating_them() {
    let store = Store::open_in_memory().unwrap();
    let snapshot = common::seed_estate(&store);
    let resource_id = store.resources(&snapshot).unwrap()[0].id.clone();
    let mut findings = Vec::new();
    for (severity, id, count) in [
        (Severity::High, Some(resource_id.clone()), 124),
        (Severity::Low, Some(resource_id), 3),
        (Severity::Info, None, 2),
        (
            Severity::Medium,
            Some(
                "/subscriptions/missing/resourcegroups/missing/providers/example/type/absent"
                    .into(),
            ),
            4,
        ),
    ] {
        findings.extend((0..count).map(|_| Finding {
            query_name: "repeat_review".into(),
            category: "custom".into(),
            severity,
            resource_id: id.clone(),
            title: "original repetitive finding".into(),
            detail: Some(json!({"raw_finding_payload": "evidence".repeat(1000)})),
        }));
    }
    store.insert_findings(&snapshot, &findings).unwrap();
    let report = ReportContext::build(&store, &snapshot).unwrap();
    let branding = BrandingContext::default();
    let xml = word_xml(
        &docx::render(
            &report,
            ReportKind::Full,
            ReportDepth::Overview,
            &branding,
            &[],
        )
        .unwrap(),
    );
    let register = xml.split("w:name=\"found\"").nth(1).unwrap();
    let start = register.find("<w:tbl>").unwrap();
    let end = register.find("</w:tbl>").unwrap() + "</w:tbl>".len();
    let rows = table_rows(&register[start..end]);
    let rows: Vec<_> = rows
        .iter()
        .filter(|row| row[0].to_lowercase().contains("repeat review"))
        .collect();
    assert_eq!(rows.len(), 1, "one row for the check");
    assert_eq!(rows[0][1], findings.len().to_string());
    for expected in ["×127", "absent ×4"] {
        assert!(rows[0][2].contains(expected), "{expected} in {:?}", rows[0]);
    }
    assert!(!xml.contains("raw_finding_payload"));
    // Nothing in the wording explains a check of the user's own, so one of its
    // findings stands as the example.
    let said = xml.matches("original repetitive finding").count();
    assert!(said <= 3, "said {said} times");
    assert!(store.findings(&snapshot).unwrap().iter().any(|finding| {
        finding
            .detail
            .as_ref()
            .is_some_and(|detail| detail.get("raw_finding_payload").is_some())
    }));
}

#[test]
fn printed_reports_leave_out_catalogues_and_say_what_was_not_collected() {
    let store = Store::open_in_memory().unwrap();
    let snapshot = common::seed_estate(&store);
    let rows = vec![
        json!({
            "raw_catalogue_payload": "policy definition ".repeat(1000),
            "documentation": "https://example.com/policy",
        });
        2048
    ];
    store
        .insert_query_results(&snapshot, "legacy_catalogue", &rows)
        .unwrap();
    let mut report = ReportContext::build(&store, &snapshot).unwrap();
    report.analysis.query_runs = [
        ("completed", Some(5), None),
        ("empty", Some(0), None),
        (
            "failed",
            None,
            Some("Collection permission denied".to_owned()),
        ),
        ("unknown", None, None),
    ]
    .into_iter()
    .map(|(name, count, error)| QueryRun {
        provenance: None,
        query_name: name.into(),
        category: "custom".into(),
        row_count: count,
        duration_ms: None,
        error,
        rows_dropped: None,
    })
    .collect();
    let branding = BrandingContext::default();
    let xml = word_xml(
        &docx::render(
            &report,
            ReportKind::Full,
            ReportDepth::Everything,
            &branding,
            &[],
        )
        .unwrap(),
    );
    assert!(
        !xml.contains("raw_catalogue_payload"),
        "catalogues must not enter the print composition"
    );
    let (bytes, _) = pdf::render(
        &report,
        ReportKind::Full,
        ReportDepth::Everything,
        &branding,
        &[],
    )
    .unwrap();
    let document = lopdf::Document::load_mem(&bytes).unwrap();
    let pages: Vec<_> = document.get_pages().keys().copied().collect();
    let text = document.extract_text(&pages).unwrap();
    for content in [&xml, &text] {
        let content = content.replace('\u{200b}', "");
        let content = content.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(!content.contains("raw_catalogue_payload"));
        let words = &branding.labels.report.risk;
        for outcome in [
            &words.returned,
            &words.returned_nothing,
            &words.query_error,
            &words.outcome_unknown,
        ] {
            assert!(content.contains(outcome.as_str()), "{outcome}");
        }
        assert!(content.contains("Collection permission denied"));
        // A long name may wrap, which text taken from a page shows as a space.
        let unbroken = content.replace(' ', "");
        for resource in report.analysis.resources.values() {
            let name = resource.name.replace(' ', "");
            assert!(unbroken.contains(&name), "{name}");
        }
    }
    assert!(
        pages.len() < 50,
        "a small estate must not expand with its provider catalogue"
    );
    assert_eq!(
        store.query_results(&snapshot, "legacy_catalogue").unwrap(),
        rows
    );
}
