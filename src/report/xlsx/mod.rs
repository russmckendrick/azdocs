//! The Excel workbook: everything a snapshot recorded, a table for each kind
//! of thing, behind a first sheet of charts.

mod book;
mod summary;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Context;
use rust_xlsxwriter::{
    Chart, ChartFont, ChartFormat, ChartLegendPosition, ChartLine, ChartMarker, ChartMarkerType,
    ChartSolidFill, ChartType, DocProperties, Image, ObjectMovement, Workbook,
};

use super::branding::BrandingContext;
use super::dashboard::Dashboard;
use super::governance::tag_keys_by_use;
use super::theme::ThemeTokens;
use super::world_map::{self, View};
use super::{ReportContext, cell_to_string};
use crate::diagram::png;
use crate::labels::{Labels, fill};
use crate::model::azure_types::Family;
use crate::model::azure_values::display_location;
use crate::model::{Resource, azure_portal_url, thousands};
use book::{Book, Column, LEFT, Part, Tone, Value, color};

const SEVERITIES: [&str; 4] = ["high", "medium", "low", "info"];

/// Document properties from the snapshot, never from the clock. The
/// creation stamp is the snapshot's collection time, so writing the same
/// snapshot twice gives the same bytes; a workbook that changed its own
/// timestamp on every export defeated any checksum a reader kept.
fn document_properties(report: &ReportContext, branding: &BrandingContext) -> DocProperties {
    let created = chrono::DateTime::parse_from_rfc3339(&report.created_at)
        .map(|stamp| stamp.with_timezone(&chrono::Utc))
        .unwrap_or_default();
    let mut properties = DocProperties::new()
        .set_title(&branding.title)
        .set_subject(&report.snapshot_id)
        .set_author("azdocs")
        .set_creation_datetime(&created);
    if !branding.company.is_empty() {
        properties = properties.set_company(&branding.company);
    }
    properties
}

/// Write the workbook: a charted summary, then a sheet for each kind of thing
/// the snapshot holds, then the query results as they came.
pub fn write(
    report: &ReportContext,
    branding: &BrandingContext,
    resources: &[Resource],
    out_path: &Path,
) -> anyhow::Result<()> {
    let words = &branding.labels.report.xlsx;
    let mut workbook = Workbook::new();
    workbook.set_properties(&document_properties(report, branding));
    let mut book = Book::new(workbook, &branding.tokens, words)?;
    let dashboard = Dashboard::compose(report, branding);
    let sheets = Sheets {
        report,
        labels: &branding.labels,
        tokens: &branding.tokens,
        dashboard: &dashboard,
        by_id: resources.iter().map(|r| (r.id.as_str(), r)).collect(),
    };
    sheets.inventory(&mut book, resources)?;
    sheets.groups(&mut book)?;
    sheets.checks(&mut book)?;
    sheets.findings(&mut book)?;
    sheets.governance(&mut book, resources)?;
    sheets.services(&mut book)?;
    sheets.locations(&mut book)?;
    sheets.websites(&mut book)?;
    sheets.evidence(&mut book)?;
    sheets.changes(&mut book)?;
    sheets.trend(&mut book)?;
    sheets.provenance(&mut book)?;
    for category in &report.categories {
        sheets.category(&mut book, category)?;
    }
    summary::write(&mut book, report, branding, &dashboard)?;
    book.workbook
        .save(out_path)
        .with_context(|| format!("writing {}", out_path.display()))?;
    Ok(())
}

struct Sheets<'a> {
    report: &'a ReportContext,
    labels: &'a Labels,
    tokens: &'a ThemeTokens,
    dashboard: &'a Dashboard,
    by_id: BTreeMap<&'a str, &'a Resource>,
}

impl Sheets<'_> {
    fn severity(&self, index: usize) -> &str {
        let index = index.min(3);
        &self.labels.common.severity.get(SEVERITIES[index]).label
    }

    fn severity_cell(&self, index: usize) -> Value {
        Value::Tone(Tone::Severity(index), self.severity(index).to_owned())
    }

    /// A recorded severity, or the word as it is when it is none of ours.
    fn severity_named(&self, name: &str) -> Value {
        match SEVERITIES.iter().position(|known| *known == name) {
            Some(index) => self.severity_cell(index),
            None => Value::text(name),
        }
    }

    fn subscription(&self, id: &str) -> String {
        self.report
            .analysis
            .subscriptions
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_owned())
    }

    fn portal(&self, id: &str) -> Option<String> {
        azure_portal_url(&self.report.tenant_id, id)
    }

    fn inventory(&self, book: &mut Book, resources: &[Resource]) -> anyhow::Result<()> {
        let words = &self.labels.report.xlsx;
        let names = &words.inventory_columns;
        let mut found: BTreeMap<&str, usize> = BTreeMap::new();
        for finding in &self.report.findings {
            if let Some(id) = &finding.resource_id {
                *found.entry(id).or_default() += 1;
            }
        }
        let columns = [
            Column::new(&names.name, 38.0),
            Column::new(&names.service, 26.0),
            Column::new(&names.family, 13.0),
            Column::new(&names.resource_group, 32.0),
            Column::new(&names.subscription, 24.0),
            Column::new(&names.location, 16.0),
            Column::bar(&names.findings, 12.0),
            Column::new(&names.kind, 18.0),
            Column::new(&names.tags, 40.0),
            Column::new(&names.r#type, 44.0),
            Column::new(&names.subscription_id, 38.0),
            Column::new(&names.id, 80.0),
        ];
        let rows: Vec<Vec<Value>> = resources
            .iter()
            .map(|r| {
                vec![
                    Value::Link {
                        url: self.portal(&r.display_id),
                        text: r.name.clone(),
                    },
                    Value::text(crate::model::azure_types::display_name(&r.azure_type)),
                    Value::text(self.labels.report.families.name(Family::of(&r.azure_type))),
                    Value::text(r.resource_group.as_deref().unwrap_or_default()),
                    Value::text(self.subscription(&r.subscription_id)),
                    Value::text(
                        r.location
                            .as_deref()
                            .map(display_location)
                            .unwrap_or_default(),
                    ),
                    Value::count(found.get(r.id.as_str()).copied().unwrap_or_default()),
                    Value::text(r.kind.as_deref().unwrap_or_default()),
                    Value::text(tags(r)),
                    Value::code(&r.azure_type),
                    Value::code(&r.subscription_id),
                    Value::code(&r.display_id),
                ]
            })
            .collect();
        let mut page = book.page(
            &words.sheet_inventory,
            &words.sheet_inventory,
            &words.lead_inventory,
            Part::Estate,
        )?;
        page.table(Some("Inventory"), &columns, &rows)?;
        page.finish_list()?;
        Ok(())
    }

    fn groups(&self, book: &mut Book) -> anyhow::Result<()> {
        let labels = &self.labels.report;
        let words = &labels.infrastructure;
        let common = &self.labels.common.columns;
        let mut columns = vec![
            Column::new(&words.column_name, 44.0),
            Column::new(&common.subscription, 26.0),
            Column::bar(&words.column_resources, 14.0),
            Column::new(&words.column_mostly, 14.0),
            Column::figures(&labels.xlsx.types_column, 11.0),
            Column::figures(&words.column_connections, 12.0),
            Column::figures(&words.column_findings, 12.0),
        ];
        columns.extend((0..4).map(|index| Column::heat(self.severity(index), 10.0, index)));
        let rows: Vec<Vec<Value>> = self
            .report
            .insight
            .groups
            .iter()
            .map(|group| {
                let name = group.name.as_deref().unwrap_or(&words.no_group);
                let mostly = Family::ALL
                    .into_iter()
                    .rev()
                    .max_by_key(|family| group.mix[family.index()])
                    .map(|family| labels.families.name(family))
                    .unwrap_or_default();
                let url = group.name.as_ref().and_then(|name| {
                    self.portal(&format!(
                        "/subscriptions/{}/resourceGroups/{name}",
                        group.subscription_id
                    ))
                });
                let mut row = vec![
                    Value::Link {
                        url,
                        text: name.to_owned(),
                    },
                    Value::text(self.subscription(&group.subscription_id)),
                    Value::count(group.resources),
                    Value::text(mostly),
                    Value::count(group.types),
                    Value::count(group.connections),
                    Value::count(group.severities.iter().sum()),
                ];
                row.extend(group.severities.map(Value::count));
                row
            })
            .collect();
        let mut page = book.page(
            &common.resource_groups,
            &common.resource_groups,
            &labels.xlsx.lead_groups,
            Part::Estate,
        )?;
        page.table(None, &columns, &rows)?;
        page.finish_list()?;
        Ok(())
    }

    /// One row for each check that found something, with what to do.
    fn checks(&self, book: &mut Book) -> anyhow::Result<()> {
        let words = &self.labels.report.risk;
        let xlsx = &self.labels.report.xlsx;
        let columns = [
            Column::new(&words.column_severity, 11.0),
            Column::new(&words.column_check, 40.0),
            Column::bar(&words.column_count, 12.0),
            Column::bar(&words.column_affected, 12.0),
            Column::wrapped(&words.why, 62.0),
            Column::wrapped(&words.fix, 70.0),
            Column::new(&words.guidance, 34.0),
        ];
        let rows: Vec<Vec<Value>> = self
            .dashboard
            .checks
            .iter()
            .map(|check| {
                vec![
                    self.severity_cell(check.severity),
                    Value::text(&check.name),
                    Value::count(check.findings),
                    // Nothing to name is not the same as nothing affected.
                    check.affected.map_or(Value::Blank, Value::count),
                    Value::text(&check.why),
                    Value::text(&check.fix),
                    if check.source.starts_with("https://") {
                        Value::Link {
                            url: Some(check.source.clone()),
                            text: xlsx.guidance_link.clone(),
                        }
                    } else {
                        Value::Blank
                    },
                ]
            })
            .collect();
        let mut page = book.page(
            &xlsx.sheet_checks,
            &xlsx.sheet_checks,
            &xlsx.lead_checks,
            Part::Findings,
        )?;
        if rows.is_empty() {
            page.line(&words.none_lead)?;
            page.finish()?;
        } else {
            page.table(None, &columns, &rows)?;
            page.finish_list()?;
        }
        Ok(())
    }

    fn findings(&self, book: &mut Book) -> anyhow::Result<()> {
        let words = &self.labels.report.xlsx;
        let names = &words.findings_columns;
        let columns = [
            Column::new(&names.severity, 11.0),
            Column::new(&names.check, 40.0),
            Column::new(&names.title, 64.0),
            Column::new(&names.resource, 38.0),
            Column::new(&names.place, 32.0),
            Column::new(&names.subscription, 24.0),
            Column::new(&names.category, 15.0),
            Column::new(&names.query, 32.0),
            Column::new(&names.id, 80.0),
        ];
        let checks: BTreeMap<&str, &str> = self
            .dashboard
            .checks
            .iter()
            .map(|check| (check.query.as_str(), check.name.as_str()))
            .collect();
        let rows: Vec<Vec<Value>> = self
            .report
            .findings
            .iter()
            .map(|f| {
                let id = f.resource_id.as_deref().unwrap_or_default();
                let resource = self.by_id.get(id);
                let (name, place) = self.dashboard.subjects.get(id).cloned().unwrap_or_default();
                let subscription = resource
                    .map(|r| r.subscription_id.as_str())
                    .or_else(|| super::risk::subscription_of(id))
                    .map(|id| self.subscription(id))
                    .unwrap_or_default();
                vec![
                    self.severity_named(&f.severity),
                    Value::text(
                        checks
                            .get(f.query_name.as_str())
                            .copied()
                            .unwrap_or(&f.query_name),
                    ),
                    Value::text(&f.title),
                    if name.is_empty() {
                        Value::Blank
                    } else {
                        Value::Link {
                            url: resource.and_then(|r| self.portal(&r.display_id)),
                            text: name,
                        }
                    },
                    Value::text(place),
                    Value::text(subscription),
                    Value::text(&f.category),
                    Value::code(&f.query_name),
                    Value::code(resource.map_or(id, |r| r.display_id.as_str())),
                ]
            })
            .collect();
        let mut page = book.page(
            &words.sheet_findings,
            &words.sheet_findings,
            &words.lead_findings,
            Part::Findings,
        )?;
        page.table(Some("Findings"), &columns, &rows)?;
        page.finish_list()?;
        Ok(())
    }

    /// The same tables the report and the explorer draw, from the same
    /// analysis. Verdicts arrive already decided (`healthy`/`flagged`); this
    /// sheet only colours them.
    fn governance(&self, book: &mut Book, resources: &[Resource]) -> anyhow::Result<()> {
        let governance = &self.report.governance;
        let coverage = &self.report.tag_coverage;
        let columns = &self.labels.common.columns;
        let words = &self.labels.report.xlsx;
        let text = &self.labels.common.governance;
        let verdict = &self.labels.common.verdict;
        let mut page = book.page(
            &words.sheet_governance,
            &words.sheet_governance,
            &words.lead_governance,
            Part::Findings,
        )?;
        page.table(
            None,
            &[
                Column::share(&words.tag_coverage_percent, 44.0),
                Column::figures(&columns.distinct_keys, 26.0),
                Column::figures(&columns.non_compliant, 16.0),
            ],
            &[vec![
                share(coverage.tagged, coverage.tagged + coverage.untagged),
                Value::count(governance.distinct_keys),
                Value::count(governance.non_compliant),
            ]],
        )?;

        page.section(&text.coverage_by_key, "", 5)?;
        let keys: Vec<Vec<Value>> = tag_keys_by_use(resources)
            .iter()
            .map(|key| {
                vec![
                    Value::text(&key.key),
                    Value::count(key.count),
                    share(key.count, coverage.tagged),
                ]
            })
            .collect();
        if keys.is_empty() {
            page.line(&text.no_tags)?;
        } else {
            page.table(
                None,
                &[
                    Column::new(&columns.tag_key, 44.0),
                    Column::figures(&columns.resources, 26.0),
                    Column::share(&words.share_of_tagged_percent, 18.0),
                ],
                &keys,
            )?;
        }
        page.section(&text.coverage_by_subscription, &text.subscription_note, 5)?;
        let subscriptions: Vec<Vec<Value>> = governance
            .subscriptions
            .iter()
            .map(|subscription| {
                vec![
                    Value::text(&subscription.display_name),
                    Value::Share(f64::from(subscription.percent) / 100.0),
                    if subscription.healthy {
                        Value::Tone(Tone::Good, verdict.healthy.clone())
                    } else {
                        Value::Tone(Tone::Severity(1), verdict.below_threshold.clone())
                    },
                ]
            })
            .collect();
        page.table(
            None,
            &[
                Column::new(&columns.subscription, 44.0),
                Column::share(&words.tag_coverage_percent, 26.0),
                Column::new(&columns.status, 18.0),
            ],
            &subscriptions,
        )?;

        page.section(&text.least_compliant, "", 5)?;
        let groups: Vec<Vec<Value>> = governance
            .worst_groups
            .iter()
            .map(|group| {
                vec![
                    Value::text(&group.name),
                    Value::text(&group.subscription_name),
                    Value::count(group.resources),
                    if group.flagged {
                        Value::Tone(Tone::Severity(0), thousands(group.non_compliant))
                    } else {
                        Value::count(group.non_compliant)
                    },
                    Value::text(group.missed_tags.join(", ")),
                ]
            })
            .collect();
        if groups.is_empty() {
            page.line(&words.nothing)?;
        } else {
            page.table(
                None,
                &[
                    Column::new(&columns.resource_group, 44.0),
                    Column::new(&columns.subscription, 26.0),
                    Column::figures(&columns.resources, 18.0),
                    Column::figures(&columns.non_compliant, 16.0),
                    Column::new(&columns.missed_tags, 48.0),
                ],
                &groups,
            )?;
        }
        if governance.worst_groups_total > governance.worst_groups.len() {
            page.line(&fill(
                &text.worst_groups_note,
                &[
                    ("shown", &governance.worst_groups.len()),
                    ("total", &governance.worst_groups_total),
                ],
            ))?;
        }
        page.finish()?;
        Ok(())
    }

    fn services(&self, book: &mut Book) -> anyhow::Result<()> {
        let words = &self.labels.report.xlsx;
        let columns = &self.labels.common.columns;
        let names = &words.inventory_columns;
        let total = self.report.totals.resources;
        let rows: Vec<Vec<Value>> = self
            .report
            .type_counts
            .iter()
            .map(|service| {
                vec![
                    Value::text(&service.display),
                    Value::text(
                        self.labels
                            .report
                            .families
                            .name(Family::of(&service.azure_type)),
                    ),
                    Value::count(service.count),
                    share(service.count, total),
                    Value::code(&service.azure_type),
                ]
            })
            .collect();
        let mut page = book.page(
            &words.sheet_services,
            &words.sheet_services,
            &words.lead_services,
            Part::Estate,
        )?;
        page.table(
            None,
            &[
                Column::new(&names.service, 38.0),
                Column::new(&names.family, 16.0),
                Column::bar(&columns.resources, 16.0),
                Column::figures(&columns.share, 11.0),
                Column::new(&columns.azure_type, 60.0),
            ],
            &rows,
        )?;
        page.finish_list()?;
        Ok(())
    }

    /// Where resources are, with the reports' map beside the figures.
    fn locations(&self, book: &mut Book) -> anyhow::Result<()> {
        const MAP: f64 = 860.0;
        let words = &self.labels.report.xlsx;
        let names = &words.inventory_columns;
        let columns = &self.labels.common.columns;
        let total = self.report.totals.resources;
        let rows: Vec<Vec<Value>> = self
            .report
            .location_counts
            .iter()
            .map(|location| {
                vec![
                    Value::text(&location.display),
                    Value::count(location.count),
                    share(location.count, total),
                    Value::code(&location.name),
                ]
            })
            .collect();
        let mut page = book.page(
            &words.sheet_locations,
            &words.sheet_locations,
            &words.lead_locations,
            Part::Estate,
        )?;
        let top = page.row;
        let heads = [
            Column::new(&names.location, 24.0),
            Column::bar(&columns.resources, 16.0),
            Column::figures(&columns.share, 11.0),
            Column::new(&words.region_code, 20.0),
        ];
        page.table(None, &heads, &rows)?;
        let map = world_map::figure(
            &self.report.location_counts,
            &self.tokens.palette,
            View::Print,
            MAP,
        );
        if let Some(map) = map {
            let picture = Image::new_from_buffer(&png::from_svg(&map.svg, png::DEFAULT_SCALE)?)?
                .set_scale_to_size(map.width, map.height, false)
                .set_alt_text(&words.lead_locations)
                .set_object_movement(ObjectMovement::MoveButDontSizeWithCells);
            page.sheet
                .insert_image(top, LEFT + heads.len() as u16 + 1, &picture)?;
        }
        page.finish()?;
        Ok(())
    }

    fn websites(&self, book: &mut Book) -> anyhow::Result<()> {
        let websites = self.report.websites.rows(self.labels);
        if websites.is_empty() {
            return Ok(());
        }
        let columns = &self.labels.common.columns;
        let words = &self.labels.common.websites;
        let xlsx = &self.labels.report.xlsx;
        let web = |address: &str| address.starts_with("https://").then(|| address.to_owned());
        let rows: Vec<Vec<Value>> = websites
            .iter()
            .map(|website| {
                vec![
                    Value::text(&website.resource_name),
                    Value::Link {
                        url: web(&website.target),
                        text: website.target.clone(),
                    },
                    Value::text(&website.status),
                    website
                        .captured_stamp
                        .as_deref()
                        .map_or(Value::Blank, Value::time),
                    Value::text(website.final_url.as_deref().unwrap_or_default()),
                    Value::text(website.error.as_deref().unwrap_or_default()),
                ]
            })
            .collect();
        let mut page = book.page(
            &xlsx.sheet_websites,
            &xlsx.sheet_websites,
            &xlsx.lead_websites,
            Part::Estate,
        )?;
        page.table(
            None,
            &[
                Column::new(&columns.resource, 34.0),
                Column::new(&words.website, 56.0),
                Column::new(&columns.status, 24.0),
                Column::new(&words.capture_time, 20.0),
                Column::new(&words.final_url, 56.0),
                Column::new(&words.failure_detail, 50.0),
            ],
            &rows,
        )?;
        page.finish_list()?;
        Ok(())
    }

    fn evidence(&self, book: &mut Book) -> anyhow::Result<()> {
        const ACROSS: u16 = 6;
        let posture = &self.labels.report.posture;
        let mut page = book.page(
            &posture.sheet,
            &posture.sheet,
            &self.labels.report.xlsx.lead_evidence,
            Part::Evidence,
        )?;
        let tables = self.report.posture.tables(self.labels);
        for (evidence, figures) in tables.into_iter().zip(self.report.posture.figures()) {
            page.section(&evidence.title, &evidence.note, ACROSS)?;
            page.note(&evidence.status, ACROSS)?;
            if evidence.rows.is_empty() {
                page.row += 1;
                continue;
            }
            let numeric = |index: usize| {
                figures
                    .iter()
                    .any(|row| row.get(index).copied().flatten().is_some())
            };
            let columns: Vec<Column> = evidence
                .columns
                .iter()
                .enumerate()
                .map(|(index, title)| {
                    let width = if index == 0 { 40.0 } else { 26.0 };
                    if numeric(index) {
                        Column::figures(title, width)
                    } else {
                        Column::new(title, width)
                    }
                })
                .collect();
            let rows: Vec<Vec<Value>> = evidence
                .rows
                .iter()
                .zip(&figures)
                .map(|(row, figures)| {
                    row.iter()
                        .zip(figures)
                        .map(|(text, figure)| {
                            figure.map_or_else(|| Value::text(text), Value::Number)
                        })
                        .collect()
                })
                .collect();
            page.table(None, &columns, &rows)?;
        }
        page.finish()?;
        Ok(())
    }

    /// The full diff, uncapped: every changed field, finding, relationship and
    /// scope change, a table for each.
    fn changes(&self, book: &mut Book) -> anyhow::Result<()> {
        let Some(changes) = &self.report.changes else {
            return Ok(());
        };
        let columns = &self.labels.common.columns;
        let words = &self.labels.report.changes;
        let xlsx = &self.labels.report.xlsx;
        let links = &self.labels.report.links;
        let cover = &self.labels.common.cover;
        let added = || Value::Tone(Tone::Good, words.added_marker.clone());
        let removed = || Value::Tone(Tone::Severity(0), words.removed_marker.clone());

        let mut page = book.page(
            &xlsx.sheet_changes,
            &words.chapter,
            &xlsx.lead_changes,
            Part::Evidence,
        )?;
        let sides = [
            (&xlsx.side_before, &changes.base),
            (&xlsx.side_after, &changes.target),
        ]
        .map(|(side, snapshot)| {
            vec![
                Value::text(side),
                Value::code(&snapshot.id),
                Value::time(&snapshot.created_at),
                Value::text(&snapshot.status),
            ]
        });
        page.table(
            None,
            &[
                Column::new(&xlsx.side_column, 18.0),
                Column::new(&cover.snapshot, 40.0),
                Column::new(&cover.collected, 34.0),
                Column::new(&columns.status, 32.0),
            ],
            &sides,
        )?;

        let mut rows = Vec::new();
        let mut resource =
            |marker: Value, r: &crate::model::diff::ResourceRef, field: [String; 3]| {
                let mut row = vec![
                    marker,
                    Value::text(&r.name),
                    Value::text(crate::model::azure_types::display_name(&r.azure_type)),
                    Value::text(r.resource_group.as_deref().unwrap_or_default()),
                    Value::text(self.subscription(&r.subscription_id)),
                ];
                row.extend(field.map(Value::text));
                rows.push(row);
            };
        for r in &changes.resources.added {
            resource(added(), r, Default::default());
        }
        for r in &changes.resources.removed {
            resource(removed(), r, Default::default());
        }
        for change in &changes.resources.changed {
            for f in &change.fields {
                let field = if f.path.is_empty() {
                    f.field.as_str().to_owned()
                } else {
                    format!("{}.{}", f.field.as_str(), f.path)
                };
                resource(
                    Value::Tone(Tone::Severity(2), xlsx.changed.clone()),
                    &change.resource,
                    [
                        field,
                        cell_to_string(f.before.as_ref()),
                        cell_to_string(f.after.as_ref()),
                    ],
                );
            }
        }
        page.section(&columns.resources, "", 6)?;
        self.list(
            &mut page,
            &[
                Column::new(&xlsx.change_column, 18.0),
                Column::new(&columns.name, 40.0),
                Column::new(&columns.r#type, 34.0),
                Column::new(&columns.resource_group, 32.0),
                Column::new(&columns.subscription, 26.0),
                Column::new(&columns.field, 40.0),
                Column::new(&columns.before, 40.0),
                Column::new(&columns.after, 40.0),
            ],
            &rows,
        )?;

        let mut rows = Vec::new();
        for (tone, marker, findings) in [
            (Tone::Severity(0), &xlsx.found, &changes.findings.added),
            (Tone::Good, &xlsx.resolved, &changes.findings.resolved),
        ] {
            for f in findings {
                rows.push(vec![
                    Value::Tone(tone, marker.clone()),
                    Value::text(&f.title),
                    Value::code(&f.query_name),
                    self.severity_named(f.severity.as_str()),
                    Value::Blank,
                    Value::code(f.resource_id.as_deref().unwrap_or_default()),
                ]);
            }
        }
        // The severity column is as wide as a group's name above it, so the
        // empty one beside it is left out.
        for row in &mut rows {
            row.remove(4);
        }
        page.section(&columns.findings, "", 6)?;
        self.list(
            &mut page,
            &[
                Column::new(&xlsx.change_column, 18.0),
                Column::new(&columns.title, 40.0),
                Column::new(&columns.check, 34.0),
                Column::new(&columns.severity, 11.0),
                Column::new(&columns.resource, 26.0),
            ],
            &rows,
        )?;

        let mut rows = Vec::new();
        for (marker, edges) in [
            (&added as &dyn Fn() -> Value, &changes.edges.added),
            (&removed, &changes.edges.removed),
        ] {
            for e in edges {
                rows.push(vec![
                    marker(),
                    Value::code(&e.source_id),
                    Value::text(&e.kind),
                    Value::code(&e.target_id),
                ]);
            }
        }
        page.section(&words.relationships, "", 6)?;
        self.list(
            &mut page,
            &[
                Column::new(&xlsx.change_column, 18.0),
                Column::new(&links.source, 40.0),
                Column::new(&links.relationship, 34.0),
                Column::new(&links.target, 32.0),
            ],
            &rows,
        )?;

        let mut rows = Vec::new();
        for (marker, kind, ids) in [
            (
                &added as &dyn Fn() -> Value,
                &columns.subscription,
                &changes.subscriptions.added,
            ),
            (
                &removed,
                &columns.subscription,
                &changes.subscriptions.removed,
            ),
            (
                &added,
                &columns.resource_group,
                &changes.resource_groups.added,
            ),
            (
                &removed,
                &columns.resource_group,
                &changes.resource_groups.removed,
            ),
        ] {
            for id in ids {
                rows.push(vec![marker(), Value::text(id), Value::text(kind)]);
            }
        }
        page.section(&words.scope, "", 6)?;
        self.list(
            &mut page,
            &[
                Column::new(&xlsx.change_column, 18.0),
                Column::new(&columns.name, 40.0),
                Column::new(&columns.kind, 34.0),
            ],
            &rows,
        )?;
        page.finish()?;
        Ok(())
    }

    /// A table, or a line that says there is nothing to put in it.
    fn list(
        &self,
        page: &mut book::Page<'_>,
        columns: &[Column],
        rows: &[Vec<Value>],
    ) -> anyhow::Result<()> {
        if rows.is_empty() {
            page.line(&self.labels.report.xlsx.nothing)?;
        } else {
            page.table(None, columns, rows)?;
        }
        Ok(())
    }

    /// Every snapshot of this tenant, and what each one counted as a chart.
    fn trend(&self, book: &mut Book) -> anyhow::Result<()> {
        if self.report.changes.is_none() {
            return Ok(());
        }
        let columns = &self.labels.common.columns;
        let cover = &self.labels.common.cover;
        let words = &self.labels.report.changes;
        let xlsx = &self.labels.report.xlsx;
        let mut heads = vec![
            Column::new(&cover.collected, 20.0),
            Column::new(&columns.status, 14.0),
            Column::figures(&columns.subscriptions, 15.0),
            Column::figures(&columns.resources, 13.0),
            Column::figures(&columns.tagged, 11.0),
            Column::figures(&self.labels.report.links.title, 22.0),
            Column::figures(&columns.findings, 12.0),
        ];
        heads.extend((0..4).map(|index| Column::figures(self.severity(index), 10.0)));
        heads.push(Column::new(&cover.snapshot, 40.0));
        let rows: Vec<Vec<Value>> = self
            .report
            .trend
            .iter()
            .map(|point| {
                let mut row = vec![Value::time(&point.created_at), Value::text(&point.status)];
                row.extend(
                    [
                        point.subscriptions,
                        point.resources,
                        point.tagged,
                        point.edges,
                        point.findings,
                        point.high,
                        point.medium,
                        point.low,
                        point.info,
                    ]
                    .map(|count| Value::Number(count as f64)),
                );
                row.push(Value::code(&point.snapshot_id));
                row
            })
            .collect();
        let mut page = book.page(
            &xlsx.sheet_trend,
            &words.trend,
            &xlsx.lead_trend,
            Part::Evidence,
        )?;
        if let Some(body) = page.table(None, &heads, &rows)?
            && rows.len() > 1
        {
            let sheet = page.sheet.name();
            for (chart, column) in [
                (self.sizes(&sheet, body, &columns.resources), LEFT),
                (self.severities(&sheet, body, &columns.findings), LEFT + 6),
            ] {
                page.sheet.insert_chart(page.row, column, &chart)?;
            }
        }
        page.finish()?;
        Ok(())
    }

    fn trend_chart(&self, kind: ChartType, title: &str) -> Chart {
        let palette = &self.tokens.palette;
        let font = |size: f64, ink: &str| {
            let mut font = ChartFont::new();
            font.set_name(&self.tokens.typography.docx_sans)
                .set_size(size)
                .set_color(color(ink))
                .unset_bold();
            font
        };
        let mut chart = Chart::new(kind);
        chart.chart_area().set_format(
            ChartFormat::new()
                .set_solid_fill(ChartSolidFill::new().set_color(color(&palette.card)))
                .set_no_border(),
        );
        let mut bold = font(11.0, &palette.ink);
        bold.set_bold();
        chart.title().set_name(title).set_font(&bold);
        chart
            .x_axis()
            .set_num_format("d mmm")
            .set_text_axis(true)
            .set_font(&font(9.0, &palette.muted));
        chart
            .y_axis()
            .set_num_format("#,##0")
            .set_font(&font(9.0, &palette.muted))
            .set_format(ChartFormat::new().set_no_line())
            .set_major_gridlines_line(ChartLine::new().set_color(color(&palette.rule)));
        chart
            .legend()
            .set_position(ChartLegendPosition::Bottom)
            .set_font(&font(9.0, &palette.muted));
        chart.set_width(600).set_height(300);
        chart
    }

    fn sizes(&self, sheet: &str, (first, last): (u32, u32), title: &str) -> Chart {
        let bar = color(&self.tokens.palette.bar);
        let mut chart = self.trend_chart(ChartType::Line, title);
        chart
            .add_series()
            .set_categories((sheet, first, LEFT, last, LEFT))
            .set_values((sheet, first, LEFT + 3, last, LEFT + 3))
            .set_format(
                ChartFormat::new().set_line(ChartLine::new().set_color(bar).set_width(2.25)),
            )
            .set_marker(
                ChartMarker::new()
                    .set_type(ChartMarkerType::Circle)
                    .set_size(7)
                    .set_format(
                        ChartFormat::new()
                            .set_solid_fill(ChartSolidFill::new().set_color(bar))
                            .set_no_border(),
                    ),
            );
        chart.legend().set_hidden();
        chart.set_alt_text(title);
        chart
    }

    fn severities(&self, sheet: &str, (first, last): (u32, u32), title: &str) -> Chart {
        let palette = &self.tokens.palette;
        let severity = &palette.severity;
        let mut chart = self.trend_chart(ChartType::ColumnStacked, title);
        for (index, level) in [
            &severity.high,
            &severity.medium,
            &severity.low,
            &severity.info,
        ]
        .into_iter()
        .enumerate()
        {
            let column = LEFT + 7 + index as u16;
            chart
                .add_series()
                .set_name(self.severity(index))
                .set_categories((sheet, first, LEFT, last, LEFT))
                .set_values((sheet, first, column, last, column))
                .set_gap(60)
                .set_overlap(100)
                .set_format(
                    ChartFormat::new()
                        .set_solid_fill(ChartSolidFill::new().set_color(color(&level.mark)))
                        .set_border(ChartLine::new().set_color(color(&palette.card))),
                );
        }
        chart.set_alt_text(title);
        chart
    }

    /// One row for each query, with its scope, its sources and its text.
    fn provenance(&self, book: &mut Book) -> anyhow::Result<()> {
        let records = super::provenance::records(&self.report.analysis.query_runs, self.labels);
        if records.is_empty() {
            return Ok(());
        }
        let words = &self.labels.report.xlsx;
        let values = &self.labels.report.posture.values;
        // Not every query has a source, so the columns are the fields that any
        // of them has, in the order they first appear.
        let mut fields: Vec<&str> = Vec::new();
        for field in records.iter().flat_map(|record| &record.fields) {
            if !fields.contains(&field[0].as_str()) {
                fields.push(&field[0]);
            }
        }
        let mut columns = vec![Column::new(&values["query"], 40.0)];
        columns.extend(fields.iter().map(|field| Column::new(field, 30.0)));
        columns.push(Column::new(&words.kql_column, 100.0));
        let rows: Vec<Vec<Value>> = records
            .iter()
            .map(|record| {
                let mut row = vec![Value::text(&record.name)];
                row.extend(fields.iter().map(|wanted| {
                    record
                        .fields
                        .iter()
                        .find(|field| field[0] == **wanted)
                        .map_or(Value::Blank, |field| {
                            Value::code(field[1].replace('\n', ", "))
                        })
                }));
                row.push(Value::code(&record.kql));
                row
            })
            .collect();
        let mut page = book.page(
            &values["provenance"],
            &values["provenance"],
            &words.lead_provenance,
            Part::Evidence,
        )?;
        page.table(None, &columns, &rows)?;
        page.finish_list()?;
        Ok(())
    }

    fn category(&self, book: &mut Book, category: &super::Category) -> anyhow::Result<()> {
        let words = &self.labels.report.xlsx;
        let name = super::document::readable(self.labels, &category.name);
        // The suffix avoids collisions with the fixed sheets, such as a
        // category called "inventory": Excel ignores case in sheet names.
        let title = fill(&words.queries_sheet, &[("category", &name)]);
        let count = category.queries.len();
        let lead = fill(words.lead_queries.pick(count), &[("count", &count)]);
        let mut page = book.page(&title, &title, &lead, Part::Queries)?;
        for query in &category.queries {
            page.section(
                &super::document::readable(self.labels, &query.name),
                &query.description,
                6,
            )?;
            let rows: Vec<Vec<Value>> = query
                .rows
                .iter()
                .map(|row| {
                    query
                        .columns
                        .iter()
                        .map(|name| Value::json(row.get(name)))
                        .collect()
                })
                .collect();
            if rows.is_empty() {
                page.line(&words.nothing)?;
                continue;
            }
            let columns: Vec<Column> = query
                .columns
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    let width = rows
                        .iter()
                        .map(|row| row[index].width())
                        .chain([name.chars().count() + 3])
                        .max()
                        .unwrap_or_default();
                    // Ids and JSON can be hundreds of characters. Give them a
                    // useful width without letting one value take the sheet.
                    let width = (width + 2).clamp(12, 48) as f64;
                    let figures = rows
                        .iter()
                        .all(|row| matches!(row[index], Value::Number(_) | Value::Blank));
                    if figures {
                        Column::figures(name, width)
                    } else {
                        Column::new(name, width)
                    }
                })
                .collect();
            page.table(None, &columns, &rows)?;
        }
        page.finish()?;
        Ok(())
    }
}

/// A share in whole percent, as the reports and the app show it.
fn share(part: usize, whole: usize) -> Value {
    Value::Share(super::document::percent(part, whole) as f64 / 100.0)
}

/// Tags to read rather than to parse: the CSV has them as JSON.
fn tags(resource: &Resource) -> String {
    match &resource.tags {
        Some(serde_json::Value::Object(tags)) => {
            let mut pairs: Vec<String> = tags
                .iter()
                .map(|(key, value)| format!("{key}: {}", cell_to_string(Some(value))))
                .collect();
            pairs.sort_by_key(|pair| pair.to_lowercase());
            pairs.join(", ")
        }
        Some(other) => cell_to_string(Some(other)),
        None => String::new(),
    }
}
