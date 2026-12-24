//! The pictures the app shows of each export before it is written.

mod common;

use azdocs::report::branding::BrandingContext;
use azdocs::report::preview::{self, Paper, Subject};
use azdocs::report::{ReportContext, ReportDepth, ReportKind};
use azdocs::store::Store;

const KINDS: [ReportKind; 3] = [
    ReportKind::Full,
    ReportKind::Infrastructure,
    ReportKind::Findings,
];

fn branded() -> BrandingContext {
    BrandingContext {
        company: "Contoso Ltd".into(),
        ..BrandingContext::default()
    }
}

const SUBJECT: Subject<'static> = Subject {
    created_at: "2026-02-03T04:05:06Z",
    subscriptions: 2,
};

#[test]
fn unit_a_cover_says_what_the_report_it_stands_for_says() {
    let branding = branded();
    let words = &branding.labels.report.document;
    for (kind, title, everything) in [
        (ReportKind::Full, &words.full, &words.full_everything),
        (
            ReportKind::Infrastructure,
            &words.infrastructure,
            &words.infrastructure_everything,
        ),
        (
            ReportKind::Findings,
            &words.findings,
            &words.findings_everything,
        ),
    ] {
        let svg = preview::cover(
            &branding,
            kind,
            ReportDepth::Everything,
            Paper::Pdf,
            SUBJECT,
        );
        // Either can run over more than one line.
        for word in title
            .split_whitespace()
            .chain(everything.split_whitespace())
        {
            assert!(svg.contains(word), "{kind:?}: {word}");
        }
        for fact in ["Contoso Ltd", "3 February 2026", "2 subscriptions"] {
            assert!(svg.contains(fact), "{kind:?}: {fact}");
        }
    }
}

#[test]
fn unit_every_report_has_a_cover_of_its_own_in_every_theme() {
    let themes = common::user_themes().map(|(_, branding)| branding);
    for branding in themes.into_iter().chain([BrandingContext::default()]) {
        for paper in [Paper::Pdf, Paper::Word, Paper::PowerPoint] {
            let covers = KINDS
                .map(|kind| preview::cover(&branding, kind, ReportDepth::Overview, paper, SUBJECT));
            for svg in &covers {
                azdocs::diagram::png::from_svg(svg, 0.2).unwrap();
            }
            assert!(covers[0] != covers[1] && covers[1] != covers[2]);
        }
    }
}

#[test]
fn unit_a_workbook_is_shown_with_the_estates_own_figures_and_names() {
    let store = Store::open_in_memory().unwrap();
    let id = common::seed_estate(&store);
    let report = ReportContext::build(&store, &id).unwrap();
    let branding = BrandingContext::default();

    let sheet = preview::workbook(&report, &branding);
    let scope = Default::default();
    let drawing = preview::diagrams(&store, &id, &scope, &branding).unwrap();

    assert!(sheet.contains(&format!(">{}</text>", report.totals.resources)));
    assert!(drawing.contains("vnet-hub"));
    for svg in [sheet, drawing] {
        azdocs::diagram::png::from_svg(&svg, 0.2).unwrap();
    }
}

#[test]
#[ignore = "writes pictures for manual review; run with --ignored"]
fn writes_every_picture() {
    let out = std::path::PathBuf::from(std::env::var_os("AZDOCS_PREVIEW_OUT").unwrap());
    let store = Store::open(std::path::Path::new(
        &std::env::var_os("AZDOCS_PREVIEW_DB").unwrap(),
    ))
    .unwrap();
    let id = store.list_snapshots().unwrap()[0].snapshot.id.clone();
    let report = ReportContext::build_for_desktop(&store, &id).unwrap();
    let branding = branded();
    let subject = Subject {
        created_at: &report.created_at,
        subscriptions: report.totals.subscriptions,
    };
    let write = |name: &str, svg: &str| {
        let started = std::time::Instant::now();
        let png = azdocs::diagram::png::from_svg(svg, 1.0).unwrap();
        println!("{name}: {:?}", started.elapsed());
        std::fs::write(out.join(name), png).unwrap();
    };
    for (index, kind) in KINDS.into_iter().enumerate() {
        for paper in [Paper::Pdf, Paper::Word, Paper::PowerPoint] {
            let svg = preview::cover(&branding, kind, ReportDepth::Overview, paper, subject);
            write(&format!("{index}-{paper:?}.png"), &svg);
        }
    }
    write("excel.png", &preview::workbook(&report, &branding));
    let scope = Default::default();
    let svg = preview::diagrams(&store, &id, &scope, &branding).unwrap();
    write("drawio.png", &svg);
}
