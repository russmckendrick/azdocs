//! The workbook's own promises: charts that read figures on its last sheet,
//! links that land, and figures Excel can add up. How it looks is checked by
//! eye, with `tests/report_preview.rs`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use azdocs::report::branding::BrandingContext;
use azdocs::report::{ReportContext, xlsx};
use azdocs::store::Store;
use quick_xml::Reader;
use quick_xml::events::Event;

/// A written workbook, taken apart.
struct Written {
    parts: BTreeMap<String, Vec<u8>>,
    /// Sheet names in order.
    sheets: Vec<String>,
    strings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Cell {
    Number(f64),
    Text(String),
}

impl Written {
    fn new(seed: impl Fn(&Store) -> String) -> Self {
        Self::styled(&BrandingContext::default(), seed)
    }

    fn styled(branding: &BrandingContext, seed: impl Fn(&Store) -> String) -> Self {
        let store = Store::open_in_memory().unwrap();
        let id = seed(&store);
        let report = ReportContext::build(&store, &id).unwrap();
        let resources = store.resources(&id).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("azdocs.xlsx");
        xlsx::write(&report, branding, &resources, &out).unwrap();
        let file = std::fs::File::open(&out).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut parts = BTreeMap::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            parts.insert(entry.name().to_owned(), bytes);
        }
        let mut written = Self {
            parts,
            sheets: Vec::new(),
            strings: Vec::new(),
        };
        written.sheets = attributes(&written.part("xl/workbook.xml"), "sheet", "name");
        written.strings = texts(&written.part("xl/sharedStrings.xml"), "si");
        written
    }

    fn part(&self, name: &str) -> String {
        String::from_utf8(self.parts[name].clone()).unwrap()
    }

    fn sheet(&self, name: &str) -> String {
        let index = self.sheets.iter().position(|sheet| sheet == name);
        let index = index.unwrap_or_else(|| panic!("no sheet called {name}: {:?}", self.sheets));
        self.part(&format!("xl/worksheets/sheet{}.xml", index + 1))
    }

    /// Every cell of a sheet that holds something, by its address.
    fn cells(&self, sheet: &str) -> BTreeMap<String, Cell> {
        let xml = self.sheet(sheet);
        let mut reader = Reader::from_str(&xml);
        let (mut cells, mut at, mut shared) = (BTreeMap::new(), String::new(), false);
        let mut value = false;
        loop {
            match reader.read_event().unwrap() {
                Event::Eof => return cells,
                Event::Start(tag) if tag.name().as_ref() == "c" => {
                    at = attribute(&tag, "r").unwrap();
                    shared = attribute(&tag, "t").as_deref() == Some("s");
                }
                Event::Start(tag) => value = tag.name().as_ref() == "v",
                Event::End(_) => value = false,
                Event::Text(text) if value => {
                    let number: f64 = text.parse().unwrap();
                    let cell = if shared {
                        Cell::Text(self.strings[number as usize].clone())
                    } else {
                        Cell::Number(number)
                    };
                    cells.insert(at.clone(), cell);
                }
                _ => {}
            }
        }
    }

    /// The address of the first cell with this text.
    fn find(&self, sheet: &str, text: &str) -> String {
        self.cells(sheet)
            .into_iter()
            .find(|(_, cell)| *cell == Cell::Text(text.to_owned()))
            .unwrap_or_else(|| panic!("{sheet} has no cell saying {text:?}"))
            .0
    }
}

fn attribute(tag: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
    tag.attributes()
        .flatten()
        .find(|attribute| attribute.key.as_ref() == name)
        .map(|attribute| {
            quick_xml::escape::unescape(&attribute.value)
                .unwrap()
                .into_owned()
        })
}

/// One attribute of every element called `element`.
fn attributes(xml: &str, element: &str, name: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let mut found = Vec::new();
    loop {
        match reader.read_event().unwrap() {
            Event::Eof => return found,
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == element => {
                found.extend(attribute(&tag, name));
            }
            _ => {}
        }
    }
}

/// The text inside every element called `element`.
fn texts(xml: &str, element: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let (mut found, mut current) = (Vec::new(), None::<String>);
    loop {
        match reader.read_event().unwrap() {
            Event::Eof => return found,
            Event::Start(tag) if tag.name().as_ref() == element => {
                current = Some(String::new());
            }
            Event::Empty(tag) if tag.name().as_ref() == element => {
                found.push(String::new());
            }
            Event::End(tag) if tag.name().as_ref() == element => {
                found.extend(current.take());
            }
            Event::Text(text) => {
                if let Some(current) = &mut current {
                    current.push_str(&text);
                }
            }
            Event::GeneralRef(name) => {
                if let Some(current) = &mut current {
                    let entity = format!("&{};", &*name);
                    current.push_str(&quick_xml::escape::unescape(&entity).unwrap());
                }
            }
            _ => {}
        }
    }
}

/// `'A sheet'!$B$7:$B$9` as its sheet, column and rows.
fn range(formula: &str) -> (String, String, u32, u32) {
    let (sheet, cells) = formula.rsplit_once('!').unwrap();
    let mut ends = cells.split(':').map(|end| {
        let mut parts = end.trim_start_matches('$').split('$');
        let column = parts.next().unwrap().to_owned();
        (column, parts.next().unwrap().parse::<u32>().unwrap())
    });
    let (column, first) = ends.next().unwrap();
    let last = ends.next().map_or(first, |(_, last)| last);
    (
        sheet.trim_matches('\'').replace("''", "'"),
        column,
        first,
        last,
    )
}

#[test]
fn unit_every_chart_reads_cells_that_hold_its_figures() {
    let written = Written::new(common::seed_history);
    let charts: Vec<&String> = written
        .parts
        .keys()
        .filter(|name| name.starts_with("xl/charts/chart"))
        .collect();
    assert!(charts.len() >= 8, "only {} charts", charts.len());

    let mut plotted = 0;
    for chart in charts {
        let xml = written.part(chart);
        for values in xml.split("<c:val>").skip(1) {
            let formula = texts(values.split("</c:val>").next().unwrap(), "c:f").remove(0);
            let (sheet, column, first, last) = range(&formula);
            let cells = written.cells(&sheet);
            for row in first..=last {
                let cell = cells.get(&format!("{column}{row}"));
                assert!(
                    matches!(cell, Some(Cell::Number(_))),
                    "{chart} reads {formula}, where row {row} holds {cell:?}"
                );
                plotted += 1;
            }
        }
    }
    assert!(plotted > 30);
}

#[test]
fn unit_every_link_between_sheets_lands_on_a_sheet() {
    let written = Written::new(common::seed_history);
    let mut reached = BTreeSet::new();
    for index in 1..=written.sheets.len() {
        let xml = written.part(&format!("xl/worksheets/sheet{index}.xml"));
        for location in attributes(&xml, "hyperlink", "location") {
            // The part of a web address after its `#` is kept here as well.
            let Some((sheet, _)) = location.rsplit_once('!') else {
                continue;
            };
            let sheet = sheet.trim_matches('\'').replace("''", "'");
            assert!(written.sheets.contains(&sheet), "{location} leads nowhere");
            reached.insert(sheet);
        }
    }
    // The list on the first sheet leaves none out.
    assert_eq!(reached.len(), written.sheets.len());
}

#[test]
fn unit_the_first_sheet_shows_the_counts_of_the_snapshot() {
    let store = Store::open_in_memory().unwrap();
    let id = common::seed_estate(&store);
    let report = ReportContext::build(&store, &id).unwrap();
    let written = Written::new(common::seed_estate);

    let cells = written.cells("Summary");

    let figures: Vec<f64> = cells
        .values()
        .filter_map(|cell| match cell {
            Cell::Number(number) => Some(*number),
            Cell::Text(_) => None,
        })
        .collect();
    for count in [
        report.totals.resources,
        report.totals.resource_groups,
        report.totals.findings,
        report.risk.severities[0],
    ] {
        assert!(figures.contains(&(count as f64)), "{count} is missing");
    }
}

#[test]
fn unit_a_resource_links_to_the_portal_and_counts_its_findings() {
    let written = Written::new(common::seed_estate);
    let at = written.find("Inventory", "stprodapp01");
    let row = at.trim_start_matches('B');

    let findings = written.cells("Inventory").remove(&format!("H{row}"));

    assert!(
        matches!(findings, Some(Cell::Number(count)) if count >= 1.0),
        "{findings:?}"
    );
    let index = written
        .sheets
        .iter()
        .position(|s| s == "Inventory")
        .unwrap()
        + 1;
    let links = written.part(&format!("xl/worksheets/_rels/sheet{index}.xml.rels"));
    assert!(
        attributes(&links, "Relationship", "Target")
            .iter()
            .any(|url| url.starts_with("https://portal.azure.com/")),
        "{links}"
    );
}

#[test]
fn unit_a_capture_keeps_its_time_when_the_picture_stays_in_the_store() {
    let written = Written::new(|store| {
        let id = common::seed_estate(store);
        common::seed_website_evidence(store, &id);
        id
    });

    let at = written.find("Websites", "Captured");
    let captured: Vec<Cell> = written
        .cells("Websites")
        .into_iter()
        .filter(|(address, _)| address.starts_with('E'))
        .map(|(_, cell)| cell)
        .collect();

    assert!(!at.is_empty());
    assert!(
        captured.iter().any(|cell| matches!(cell, Cell::Number(_))),
        "no date in {captured:?}"
    );
}

#[test]
fn unit_themes_give_the_workbook_different_colours() {
    let styles = |branding: &BrandingContext| {
        Written::styled(branding, common::seed_estate).part("xl/styles.xml")
    };
    let looks: BTreeSet<String> = common::user_themes()
        .iter()
        .map(|(_, branding)| styles(branding))
        .chain([styles(&BrandingContext::default())])
        .collect();
    assert_eq!(looks.len(), 3);
}
