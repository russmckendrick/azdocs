//! The printed reports in both formats, over the shared fixture.

mod common;

use std::collections::BTreeSet;
use std::io::Read;

use azdocs::config::BrandingConfig;
use azdocs::diagram::assets::DiagramAsset;
use azdocs::labels::Labels;
use azdocs::report::branding::BrandingContext;
use azdocs::report::theme::ThemePack;
use azdocs::report::{ReportContext, ReportDepth, ReportKind, docx, pdf};

const KINDS: [ReportKind; 3] = [
    ReportKind::Infrastructure,
    ReportKind::Findings,
    ReportKind::Full,
];
const DEPTHS: [ReportDepth; 2] = [ReportDepth::Overview, ReportDepth::Everything];

/// Typst rendering shares process-global state; see `report_pdf_test.rs`.
static RENDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn seeded(depth: ReportDepth) -> (ReportContext, Vec<DiagramAsset>) {
    common::seeded_report(depth)
}

fn themed(theme: &str) -> BrandingContext {
    BrandingContext::resolve(
        &BrandingConfig {
            theme: theme.to_owned(),
            ..BrandingConfig::default()
        },
        None,
    )
    .unwrap()
}

fn word(kind: ReportKind, depth: ReportDepth) -> Vec<u8> {
    let (report, diagrams) = seeded(depth);
    docx::render(&report, kind, depth, &themed("azure"), &diagrams).unwrap()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut content = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    content
}

/// The Word file's text, without the invisible break points in long names.
fn document(kind: ReportKind, depth: ReportDepth) -> String {
    part(&word(kind, depth), "word/document.xml").replace('\u{200b}', "")
}

fn assert_in_order(document: &str, titles: &[String]) {
    let mut from = 0;
    for title in titles {
        let at = document[from..]
            .find(&format!(">{title}<"))
            .unwrap_or_else(|| panic!("no page titled {title:?} after byte {from}"));
        from += at;
    }
}

#[test]
fn printed_pdf_compiles_without_warnings_in_every_theme() {
    let _guard = RENDER.lock().unwrap_or_else(|p| p.into_inner());

    for depth in DEPTHS {
        let (report, diagrams) = seeded(depth);
        let pack = ThemePack::builtin().unwrap();
        let builtin = pack.names().into_iter().map(|name| (name, themed(name)));
        for (name, branding) in builtin.chain(common::user_themes()) {
            for kind in KINDS {
                let (bytes, warnings) =
                    pdf::render(&report, kind, depth, &branding, &diagrams).unwrap();

                assert!(
                    warnings.is_empty(),
                    "{name}, {kind:?}, {depth:?}: {warnings:?}"
                );
                assert!(bytes.starts_with(b"%PDF"), "{name}, {kind:?}, {depth:?}");
            }
        }
    }
}

#[test]
fn printed_pdf_is_the_same_bytes_twice() {
    let branding = themed("azure");
    let _guard = RENDER.lock().unwrap_or_else(|p| p.into_inner());

    for depth in DEPTHS {
        let (report, diagrams) = seeded(depth);
        for kind in KINDS {
            let render = || {
                pdf::render(&report, kind, depth, &branding, &diagrams)
                    .unwrap()
                    .0
            };

            assert_eq!(render(), render(), "{kind:?}, {depth:?}");
        }
    }
}

#[test]
fn printed_word_links_all_lead_somewhere() {
    for kind in KINDS {
        for depth in DEPTHS {
            let document = document(kind, depth);
            let bookmarks: BTreeSet<&str> = document
                .split("<w:bookmarkStart")
                .skip(1)
                .filter_map(|tag| tag.split("w:name=\"").nth(1)?.split('"').next())
                .collect();
            let targets: BTreeSet<&str> = document
                .split("w:anchor=\"")
                .skip(1)
                .filter_map(|rest| rest.split('"').next())
                .collect();

            let lost: Vec<_> = targets.difference(&bookmarks).collect();
            assert!(
                lost.is_empty(),
                "{kind:?}, {depth:?}: nothing is named {lost:?}"
            );
            assert!(
                depth == ReportDepth::Overview || !targets.is_empty(),
                "{kind:?} in full links nowhere"
            );
        }
    }
}

#[test]
fn printed_pdf_and_word_hold_the_same_pages() {
    let _guard = RENDER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let bare = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && *c != '\u{200b}')
            .collect()
    };
    for kind in KINDS {
        for depth in DEPTHS {
            let (report, diagrams) = seeded(depth);
            let (bytes, _) =
                pdf::render(&report, kind, depth, &themed("azure"), &diagrams).unwrap();
            let pdf = lopdf::Document::load_mem(&bytes).unwrap();
            let pages: Vec<u32> = pdf.get_pages().keys().copied().collect();
            let printed = bare(&pdf.extract_text(&pages).unwrap());

            let word = document(kind, depth);
            let titles: Vec<String> = word
                .split("w:pStyle w:val=\"Heading1\"")
                .skip(1)
                .map(|rest| {
                    let paragraph = rest.split("</w:p>").next().unwrap();
                    paragraph
                        .split("<w:t")
                        .skip(1)
                        .filter_map(|run| run.split('>').nth(1)?.split('<').next())
                        .collect()
                })
                .collect();
            assert!(titles.len() > 3, "{kind:?}, {depth:?}: {titles:?}");
            for title in titles {
                let title = title.replace("&amp;", "&");
                assert!(
                    printed.contains(&bare(&title)),
                    "{kind:?}, {depth:?}: the PDF has no {title:?}"
                );
            }
        }
    }
}

#[test]
fn printed_overview_has_no_records() {
    for kind in KINDS {
        let document = document(kind, ReportDepth::Overview);

        assert!(!document.contains("w:name=\"resource-"), "{kind:?}");
        assert!(!document.contains("w:name=\"affected-"), "{kind:?}");
    }
}

#[test]
fn printed_overview_has_contents_when_it_holds_both_reports() {
    for kind in KINDS {
        let document = document(kind, ReportDepth::Overview);

        assert_eq!(
            document.contains(">Contents<"),
            kind == ReportKind::Full,
            "{kind:?}"
        );
    }
}

#[test]
fn printed_word_file_opens_without_a_question() {
    for kind in KINDS {
        let bytes = word(kind, ReportDepth::Overview);

        // Word asks before it updates fields, so the file has none to update.
        let settings = part(&bytes, "word/settings.xml");
        assert!(!settings.contains("updateFields"), "{settings}");
        assert!(settings.contains("<w:hideSpellingErrors />"), "{settings}");
        assert!(!part(&bytes, "word/document.xml").contains("w:dirty"));
    }
}

#[test]
fn printed_word_cover_draws_one_rule_and_no_boxes() {
    let document = document(ReportKind::Infrastructure, ReportDepth::Overview);
    let cover = &document[..document.find("</w:tbl>").expect("the cover table")];

    let cells: Vec<&str> = cover.split("<w:tcBorders>").skip(1).collect();
    assert!(!cells.is_empty(), "the facts carry the rule above them");
    for cell in cells {
        let borders = &cell[..cell.find("</w:tcBorders>").unwrap()];
        for side in ["left", "right", "bottom"] {
            assert!(
                !borders.contains(&format!("<w:{side} w:val=\"single\"")),
                "a box round the facts: {borders}"
            );
        }
    }
}

#[test]
fn infrastructure_has_every_page_in_order() {
    let words = Labels::default().report.infrastructure;

    assert_in_order(
        &document(ReportKind::Infrastructure, ReportDepth::Overview),
        &[
            words.glance,
            words.networks,
            words.connected,
            words.compute,
            words.services,
        ],
    );
}

#[test]
fn full_infrastructure_describes_every_resource_and_connection() {
    let (report, _) = seeded(ReportDepth::Everything);
    let document = document(ReportKind::Infrastructure, ReportDepth::Everything);

    let bookmarks = document.matches("w:name=\"resource-").count();
    assert_eq!(bookmarks, report.analysis.resources.len());
    for resource in report.analysis.resources.values() {
        assert!(document.contains(&resource.name), "{}", resource.name);
    }
    let words = Labels::default().report.infrastructure;
    for title in [words.detail_networks, words.detail_connections] {
        assert!(document.contains(&format!(">{title}<")), "{title}");
    }
}

#[test]
fn findings_has_every_page_in_order() {
    let words = Labels::default().report.risk;

    assert_in_order(
        &document(ReportKind::Findings, ReportDepth::Overview),
        &[
            words.first,
            words.every_check,
            words.why,
            words.affected_table,
        ],
    );
}

#[test]
fn findings_explains_every_check_that_found_something() {
    let (report, _) = seeded(ReportDepth::Overview);
    let labels = Labels::default().report;
    let document = document(ReportKind::Findings, ReportDepth::Overview);

    for (index, issue) in report.analysis.issues.iter().enumerate() {
        assert!(
            document.contains(&format!("w:name=\"check-{index}\"")),
            "{} has no entry",
            issue.query_name
        );
        let check = labels
            .checks
            .get(&issue.query_name)
            .unwrap_or_else(|| panic!("{} has no words", issue.query_name));
        assert!(document.contains(&xml(&check.title)), "{}", check.title);
        assert!(document.contains(&xml(&check.why)), "{}", check.why);
    }
}

#[test]
fn full_findings_lists_everything_found_on_each_resource() {
    let (report, _) = seeded(ReportDepth::Everything);
    let labels = Labels::default().report;
    let document = document(ReportKind::Findings, ReportDepth::Everything);

    let affected: BTreeSet<&String> = report
        .analysis
        .issues
        .iter()
        .flat_map(|issue| &issue.resource_ids)
        .collect();
    let records: Vec<&str> = document.split("w:name=\"affected-").skip(1).collect();
    assert_eq!(records.len(), affected.len());
    for (index, id) in affected.iter().enumerate() {
        let record = records
            .iter()
            .find(|record| record.starts_with(&format!("{index}\"")))
            .unwrap_or_else(|| panic!("no record for {id}"));
        for issue in &report.analysis.issues {
            if !issue.resource_ids.contains(*id) {
                continue;
            }
            let title = xml(&labels.checks[&issue.query_name].title);
            let passed_on = azdocs::report::risk::passes_on_verdicts(issue);
            assert!(passed_on || record.contains(&title), "{title} on {id}");
        }
    }
}

#[test]
fn full_findings_accounts_for_every_query() {
    let (report, _) = seeded(ReportDepth::Everything);
    let words = Labels::default().report.risk;
    let document = document(ReportKind::Findings, ReportDepth::Everything);

    let collected = document
        .rsplit(&format!(">{}<", words.query_table))
        .next()
        .unwrap();
    let outcomes: usize = [
        &words.returned,
        &words.returned_nothing,
        &words.query_error,
        &words.outcome_unknown,
    ]
    .into_iter()
    .map(|outcome| collected.matches(&format!(">{outcome}<")).count())
    .sum();
    assert_eq!(outcomes, report.analysis.query_runs.len());
}

#[test]
fn both_reports_open_each_part_with_artwork_behind_the_words() {
    for depth in DEPTHS {
        let document = document(ReportKind::Full, depth);

        // The cover, then infrastructure, findings and the appendix.
        assert_eq!(document.matches("behindDoc=\"1\"").count(), 4, "{depth:?}");
        let words = Labels::default().report;
        assert_in_order(
            &document,
            &[
                words.document.full,
                words.document.one_page,
                words.infrastructure.section,
                words.infrastructure.glance,
                words.risk.section,
                words.risk.first,
                words.document.appendix,
            ],
        );
    }
}

#[test]
fn both_reports_list_every_resource_once_at_the_back() {
    let (report, _) = seeded(ReportDepth::Overview);
    let document = document(ReportKind::Full, ReportDepth::Overview);

    let register = document
        .split("w:name=\"resources\"")
        .nth(1)
        .and_then(|rest| rest.split("w:name=\"found\"").next())
        .expect("the resource register");
    let mut names: Vec<&str> = report
        .analysis
        .resources
        .values()
        .map(|resource| resource.name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    for name in names {
        let expected = report
            .analysis
            .resources
            .values()
            .filter(|resource| resource.name == name)
            .count();
        let printed = register.matches(&format!(">{}<", xml(name))).count();
        assert_eq!(printed, expected, "{name}");
    }
}

#[test]
fn both_reports_list_every_check_that_found_something_at_the_back() {
    let (report, _) = seeded(ReportDepth::Overview);
    let labels = Labels::default().report;
    let document = document(ReportKind::Full, ReportDepth::Overview);

    let register = document
        .split("w:name=\"found\"")
        .nth(1)
        .and_then(|rest| rest.split("w:name=\"collected\"").next())
        .expect("the findings register");
    for (index, issue) in report.analysis.issues.iter().enumerate() {
        let title = xml(&labels.checks[&issue.query_name].title);
        assert!(register.contains(&title), "{title}");
        assert!(
            register.contains(&format!("w:anchor=\"check-{index}\"")),
            "{title} leads to its explanation"
        );
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
