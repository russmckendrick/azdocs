//! The summary presentation: a package PowerPoint opens without repairing, and
//! slides that keep to their edges.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use azdocs::config::BrandingConfig;
use azdocs::report::branding::BrandingContext;
use azdocs::report::risk::{
    Advice, Assignment, Benchmark, Control, Notice, NoticeKind, Plan, Saving, Score,
};
use azdocs::report::{ReportContext, ReportDepth, ReportKind, pptx};

type Parts = BTreeMap<String, Vec<u8>>;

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

const KINDS: [ReportKind; 3] = [
    ReportKind::Infrastructure,
    ReportKind::Findings,
    ReportKind::Full,
];

/// The shared estate with everything a Findings slide can be about, in more
/// rows and longer names than fit.
fn crowded() -> ReportContext {
    let (mut report, _) = common::seeded_report(ReportDepth::Overview);
    let subscriptions: Vec<String> = report.analysis.subscriptions.keys().cloned().collect();
    let one = subscriptions[0].clone();
    let long =
        |n: usize| format!("Something with a name that goes on for quite a while, number {n}");
    let risk = &mut report.risk;
    risk.score = Some(Score {
        current: 21.5,
        max: 60.0,
        subscriptions: subscriptions.iter().cloned().collect(),
        controls: (0..14)
            .map(|n| Control {
                name: long(n),
                current: n as f64 / 4.0,
                max: 12.0,
                unhealthy: n,
            })
            .collect(),
    });
    risk.plans = (0..18)
        .map(|n| {
            let (on, off) = subscriptions.split_at(n % (subscriptions.len() + 1));
            Plan {
                name: format!("Plan{n}"),
                on: on.iter().cloned().collect(),
                off: off.iter().cloned().collect(),
            }
        })
        .collect();
    let outcomes: Vec<_> = subscriptions
        .iter()
        .map(|id| (id.clone(), [12, 7, 3]))
        .collect();
    risk.benchmark = Some(Benchmark {
        standard: "Microsoft-cloud-security-benchmark".to_owned(),
        subscriptions: outcomes.clone(),
    });
    risk.policy = outcomes;
    risk.assignments = (0..40)
        .map(|n| Assignment {
            role: long(n % 17),
            scope: format!("/subscriptions/{one}"),
            holder: None,
            principal: format!("principal-{n}"),
            kind: ["User", "Group", "ServicePrincipal"][n % 3].to_owned(),
            since: None,
        })
        .collect();
    risk.savings = (0..9)
        .map(|n| Saving {
            kind: "virtualmachines".to_owned(),
            sku: format!("Standard_D{n}s_v5"),
            problem: long(n),
            subscription_id: one.clone(),
            years: Some(3),
            yearly: 900.0 - n as f64,
            currency: "USD".to_owned(),
        })
        .collect();
    risk.offers = 30;
    risk.advice = (0..7)
        .map(|n| Advice {
            problem: long(n),
            impact: None,
            resource_id: format!("/subscriptions/{one}"),
        })
        .collect();
    let taken = chrono::DateTime::parse_from_rfc3339(&report.created_at)
        .unwrap()
        .date_naive();
    risk.notices = (0..20_u64)
        .map(|n| Notice {
            tracking_id: format!("T-{n}"),
            title: long(n as usize).repeat(3),
            service: Some("Key Vault".to_owned()),
            kind: NoticeKind::Retirement,
            date: (n > 0).then(|| taken + chrono::Days::new(n * 25)),
            subscriptions: BTreeSet::new(),
        })
        .collect();
    report
}

fn deck(kind: ReportKind, theme: &str) -> Vec<u8> {
    pptx::render(&crowded(), kind, &themed(theme)).unwrap()
}

fn deck_in(kind: ReportKind, branding: &BrandingContext) -> Vec<u8> {
    pptx::render(&crowded(), kind, branding).unwrap()
}

fn parts(bytes: &[u8]) -> Parts {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).unwrap();
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            (file.name().to_owned(), content)
        })
        .collect()
}

fn xml<'p>(parts: &'p Parts, name: &str) -> &'p str {
    std::str::from_utf8(&parts[name]).unwrap()
}

fn slides(parts: &Parts) -> Vec<&str> {
    (1..)
        .map_while(|n| parts.get(&format!("ppt/slides/slide{n}.xml")))
        .map(|part| std::str::from_utf8(part).unwrap())
        .collect()
}

/// Every value of `name="…"` in `xml`.
fn values<'x>(xml: &'x str, name: &str) -> Vec<&'x str> {
    xml.split(&format!(" {name}=\""))
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

#[test]
fn integration_every_part_is_well_formed_and_typed() {
    for kind in KINDS {
        let parts = parts(&deck(kind, "azure"));
        let types = xml(&parts, "[Content_Types].xml");
        for (name, bytes) in &parts {
            if name.ends_with(".png") {
                continue;
            }
            let mut reader = quick_xml::Reader::from_reader(bytes.as_slice());
            let mut buffer = Vec::new();
            loop {
                match reader.read_event_into(&mut buffer) {
                    Ok(quick_xml::events::Event::Eof) => break,
                    Ok(_) => buffer.clear(),
                    Err(error) => panic!("{name}: {error}"),
                }
            }
            if !name.ends_with(".rels") && name != "[Content_Types].xml" {
                assert!(types.contains(&format!("PartName=\"/{name}\"")), "{name}");
            }
        }
    }
}

#[test]
fn integration_every_relationship_leads_to_a_part_and_is_known() {
    for kind in KINDS {
        let parts = parts(&deck(kind, "azure"));
        for (name, bytes) in parts.iter().filter(|(name, _)| name.ends_with(".rels")) {
            let rels = std::str::from_utf8(bytes).unwrap();
            let folder = name.split("_rels/").next().unwrap();
            for target in values(rels, "Target") {
                let mut path: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
                for step in target.split('/') {
                    if step == ".." {
                        path.pop();
                    } else {
                        path.push(step);
                    }
                }
                assert!(parts.contains_key(&path.join("/")), "{name} -> {target}");
            }
            let owner = name.replace("_rels/", "").replace(".rels", "");
            if let Some(owner) = parts.get(&owner) {
                let ids: BTreeSet<_> = values(rels, "Id").into_iter().collect();
                let owner = std::str::from_utf8(owner).unwrap();
                for id in values(owner, "r:id")
                    .into_iter()
                    .chain(values(owner, "r:embed"))
                {
                    assert!(ids.contains(id), "{name} has no {id}");
                }
            }
        }
    }
}

#[test]
fn integration_every_slide_has_a_title_notes_and_ids_of_its_own() {
    for kind in KINDS {
        let parts = parts(&deck(kind, "azure"));
        let slides = slides(&parts);
        assert!(slides.len() >= 6, "{}", slides.len());
        for (index, slide) in slides.iter().enumerate() {
            assert!(
                slide.contains("type=\"title\"") || slide.contains("type=\"ctrTitle\""),
                "slide {} has no title",
                index + 1
            );
            assert!(!slide.contains("**"), "slide {}", index + 1);
            let notes = xml(
                &parts,
                &format!("ppt/notesSlides/notesSlide{}.xml", index + 1),
            );
            assert!(notes.contains("<a:t>"), "slide {}", index + 1);
            let ids: Vec<&str> = slide
                .split("<p:cNvPr id=\"")
                .skip(1)
                .filter_map(|rest| rest.split('"').next())
                .collect();
            let distinct: BTreeSet<_> = ids.iter().collect();
            assert_eq!(ids.len(), distinct.len(), "slide {}", index + 1);
        }
    }
}

#[test]
fn integration_every_chart_can_be_read_without_seeing_it() {
    for kind in KINDS {
        let parts = parts(&deck(kind, "azure"));
        let mut charts = 0;
        for slide in slides(&parts) {
            for group in slide.split("<p:nvGrpSpPr>").skip(2) {
                let head = group.split("/>").next().unwrap();
                let words = values(head, "descr");
                assert!(!words[0].trim().is_empty(), "{head}");
                charts += 1;
            }
        }
        assert!(charts > 6, "{charts}");
    }
}

#[test]
fn integration_nothing_is_placed_outside_a_slide() {
    for kind in KINDS {
        for (theme, branding) in [("azure", themed("azure"))]
            .into_iter()
            .chain(common::user_themes())
        {
            let parts = parts(&deck_in(kind, &branding));
            for (index, slide) in slides(&parts).into_iter().enumerate() {
                let cover = slide.contains("type=\"ctrTitle\"");
                let mut before = "";
                for place in slide.split("<a:off ") {
                    // A bar is stored upright and turned a quarter to the right.
                    let turned = before.ends_with("rot=\"5400000\">");
                    let first = before.is_empty();
                    before = place;
                    if first {
                        continue;
                    }
                    let number = |name: &str| -> i64 {
                        let padded = format!(" {place}");
                        values(&padded, name)[0].parse().unwrap()
                    };
                    let (x, y) = (number("x"), number("y"));
                    let (width, height) = (number("cx"), number("cy"));
                    let (x, y, width, height) = if turned {
                        (
                            x + (width - height) / 2,
                            y + (height - width) / 2,
                            height,
                            width,
                        )
                    } else {
                        (x, y, width, height)
                    };
                    assert!(
                        x >= 0 && y >= 0 && x + width <= 12_192_000 && y + height <= 6_858_000,
                        "{kind:?} {theme} slide {}: {x} {y} {width} {height}",
                        index + 1
                    );
                    // The band at the foot is the footer's, right of a headline.
                    let beside = x < 312 * 12_700;
                    assert!(
                        cover || beside && x + width < 330 * 12_700 || y + height <= 501 * 12_700,
                        "{kind:?} {theme} slide {} runs into its footer: {y} {height}",
                        index + 1
                    );
                }
            }
        }
    }
}

#[test]
fn integration_one_snapshot_always_gives_the_same_file() {
    let (report, _) = common::seeded_report(ReportDepth::Overview);
    let render = || pptx::render(&report, ReportKind::Infrastructure, &themed("azure")).unwrap();
    let first = render();
    // Longer than the two seconds an archive's own clock can tell apart.
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert!(first == render());
}

#[test]
fn integration_a_theme_without_artwork_still_has_covers() {
    let parts = parts(&deck_in(ReportKind::Full, &common::user_themes()[0].1));
    let cover = xml(&parts, "ppt/slideLayouts/slideLayout1.xml");
    assert!(cover.contains("<p:bg>") && cover.contains("<a:solidFill>"));
}

#[test]
fn integration_the_whole_estate_is_in_parts_behind_covers_of_their_own() {
    let parts = parts(&deck(ReportKind::Full, "azure"));
    let labels = themed("azure").labels.report;
    let presentation = xml(&parts, "ppt/presentation.xml");
    let sections: Vec<_> = presentation
        .split("<p14:section name=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(
        sections,
        [
            &labels.slides.whole,
            &labels.infrastructure.section,
            &labels.risk.section,
            &labels.slides.whole,
        ]
    );
    let covers = slides(&parts)
        .iter()
        .filter(|slide| slide.contains("type=\"ctrTitle\""))
        .count();
    assert_eq!(covers, 4);
}

#[test]
fn integration_findings_open_with_what_to_fix_and_say_how_in_the_notes() {
    let parts = parts(&deck(ReportKind::Findings, "azure"));
    let labels = themed("azure").labels.report;
    assert!(slides(&parts)[1].contains(&labels.risk.first));
    let (report, _) = common::seeded_report(ReportDepth::Overview);
    let notes = xml(&parts, "ppt/notesSlides/notesSlide2.xml");
    let explained = report
        .analysis
        .issues
        .iter()
        .filter_map(|issue| labels.checks.get(&issue.query_name))
        .filter(|check| notes.contains(check.action.as_str()))
        .count();
    assert!(explained > 0, "{notes}");
}

#[test]
fn integration_findings_have_a_slide_for_everything_collected() {
    let parts = parts(&deck(ReportKind::Findings, "azure"));
    let words = themed("azure").labels.report;
    let slides = slides(&parts);
    for topic in [
        &words.risk.first,
        &words.risk.affected_table,
        &words.risk.posture,
        &words.slides.policy_and_plans,
        &words.risk.roles_page,
        &words.risk.cost_page,
        &words.risk.coming,
    ] {
        let topic = topic.replace('\'', "&apos;");
        let found = slides
            .iter()
            .filter(|slide| slide.contains(&topic) || slide.contains(&topic.replace("&apos;", "'")))
            .count();
        assert!(found > 0, "{topic}");
    }
}

#[test]
fn integration_an_estate_with_little_collected_still_has_a_whole_deck() {
    let (report, _) = common::seeded_report(ReportDepth::Overview);
    for kind in KINDS {
        let bytes = pptx::render(&report, kind, &themed("azure")).unwrap();
        assert!(slides(&parts(&bytes)).len() >= 4, "{kind:?}");
    }
}

#[test]
fn integration_an_estate_without_findings_is_not_called_safe() {
    let (mut report, _) = common::seeded_report(ReportDepth::Overview);
    report.analysis.issues.clear();
    report.risk = azdocs::report::risk::Risk::default();
    let branding = themed("azure");
    let words = &branding.labels.report.risk;
    let bytes = pptx::render(&report, ReportKind::Findings, &branding).unwrap();
    let parts = parts(&bytes);
    let first = slides(&parts)[1];
    assert!(first.contains(&words.none) && first.contains(&words.none_lead));
}
