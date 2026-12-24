//! The typed shape of `data/labels/*.toml`. Every struct rejects unknown keys
//! and has no defaults: the built-in file is complete (a unit test proves it),
//! and a user file is deep-merged over it before deserialising, so a missing
//! key can only mean a hole in the built-in and a surplus key is a typo.
//!
//! Leaves are `String`, [`Plural`] or a flat string map — never `Option` or
//! `Vec` — so every key can be overridden on its own by a user file.

use serde::{Deserialize, Serialize};

/// Singular and plural forms of a noun that follows a count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plural {
    pub one: String,
    pub other: String,
}

impl Plural {
    /// The form for `count`: `one` for exactly one, `other` otherwise.
    pub fn pick(&self, count: usize) -> &str {
        if count == 1 { &self.one } else { &self.other }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Labels {
    pub meta: MetaLabels,
    pub common: CommonLabels,
    pub report: Box<ReportLabels>,
    pub diagram: DiagramLabels,
    pub cli: Box<CliLabels>,
    pub tui: TuiLabels,
    pub desktop: Box<DesktopLabels>,
    pub gpui: Box<GpuiLabels>,
}

/// Settings › About, and the app's updates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateLabels {
    pub about_menu: String,
    pub check_menu: String,
    pub tagline: String,
    pub source: String,
    pub releases: String,
    pub problem: String,
    pub licences: String,
    pub legal: String,
    pub heading: String,
    pub automatic: String,
    pub automatic_hint: String,
    pub not_installed: String,
    pub translocated: String,
    pub idle: String,
    pub checking: String,
    pub latest: String,
    pub available: String,
    pub found: String,
    pub waiting: String,
    pub downloading: String,
    pub megabytes: String,
    pub installing: String,
    pub ready: String,
    pub check_failed: String,
    pub install_failed: String,
    pub unsaved: String,
    pub look: String,
    pub install: String,
    pub again: String,
    pub restart: String,
    pub copy_command: String,
    pub open_download: String,
    pub notes: String,
    pub homebrew: String,
}

/// Snapshots › Collect snapshot in the desktop app.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectPageLabels {
    pub queries: String,
    pub succeeded: String,
    pub off: String,
    pub tenant: String,
    pub inventory: String,
    pub discovery: String,
    pub pictures: String,
}

/// Snapshots › Website screenshots in the desktop app.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryPageLabels {
    pub previous: String,
    pub next: String,
    pub attempted: String,
    pub sample: String,
}

/// Snapshots › Timeline in the desktop app.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelinePageLabels {
    pub older: String,
    pub newer: String,
    pub collected: String,
    pub queries: Plural,
    pub failed: Plural,
    pub nothing_changed: String,
    pub next: String,
    pub next_detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuiLabels {
    pub timeline_page: TimelinePageLabels,
    pub collect_page: CollectPageLabels,
    pub gallery_page: GalleryPageLabels,
    pub updates: UpdateLabels,
    pub publish: String,
    pub publish_before: String,
    pub snapshots: String,
    pub places: String,
    pub timeline: String,
    pub reports_view: String,
    pub next_view: String,
    pub previous_view: String,
    pub export_action: String,
    pub find_anything: String,
    pub client_secret: String,
    pub match_count: String,
    pub external_target: String,
    pub tag_overflow: String,
    pub reference_name: String,
    pub inactive_credential: String,
    pub open_latest: String,
    pub open_in_portal: String,
    pub operations: String,

    pub export_iac_title: String,
    pub iac: GpuiIacLabels,
    pub iac_presets: std::collections::BTreeMap<String, GpuiIacPresetLabels>,
    pub terms: std::collections::BTreeMap<String, String>,
    pub first_snapshot: String,
    pub baseline_help: String,
    pub expand_subscriptions: String,
    pub query_text: String,
    pub subscription_findings: String,

    pub secret_env_missing: String,
    pub secret_native_missing: String,
    pub tenant_reference_hint: String,
    pub collect_next: String,
    pub collection_setup: String,
    pub access_hint: String,
    pub setup_source: String,
    pub tenant_menu: String,
    pub snapshot_menu: String,

    pub group_totals: String,
    pub group_checks: String,
    pub no_gaps_recorded: String,
    pub no_comparison: String,
    pub change_scope: String,
    pub no_match_find: String,
    pub all_groups: String,
    pub source_scope: String,
    pub key_any: String,
    pub show_charts: String,
    pub filter_all: String,
    pub remove_filter: String,
    pub tag_have: String,
    pub tag_lack: String,
    pub key_total: String,
    pub chart_what: String,
    pub chart_where: String,
    pub chart_where_changed: String,
    pub chart_changes: String,
    pub chart_checks: String,
    pub chart_more: String,
    pub chart_fewer: String,
    pub chart_areas: String,
    pub chart_fields: String,
    pub chart_types: String,
    pub chart_groups: String,
    pub chart_no_type: String,
    pub chart_no_group: String,

    pub query_browser: String,
    pub map_options: String,
    pub fit_selection: String,
    pub fit_canvas: String,
    pub save_map: String,
    pub save_map_static: String,
    pub save_map_animated: String,
    pub map_file: String,
    pub map_saved: String,
    pub map_not_saved: String,
    pub focus_idle: String,

    pub recent_trend: String,
    pub affected: Plural,
    pub other_checks: String,
    pub failing_checks: Plural,
    pub occurrences: Plural,
    pub most_connected: String,
    pub type_count: Plural,
    pub relationship_count: Plural,
    pub by_subscription: String,
    pub subscription_line: String,
    pub untagged_count: Plural,
    pub common_types: String,
    pub collected_data: String,
    pub list: String,
    pub connections: String,
    pub tags_view: String,
    pub show_history: String,
    pub diagnostics: String,
    pub find_results: String,
    pub result_total: String,
    pub review_details: String,
    pub evidence: String,
    pub diff: String,
    pub show_map: String,
    pub recorded_changes: String,
    pub occurrence: String,
    pub by_check: String,
    pub by_resource: String,
    pub all_categories: String,
    pub all_severities: String,
    pub select_rows: String,
    pub review_empty: String,
    pub filter_empty: String,
    pub review_coverage: String,
    pub export_scope_hint: String,
    pub old_snapshot: String,
    pub missing_value: String,
    pub empty_value: String,
    pub present_key: String,
    pub tag_share: String,
    pub with_tags: String,
    pub recorded_requirements: String,
    pub no_resource: String,
    pub show_all_regions: String,
    pub all_changes: String,
    pub overview_note: String,
    pub show_tree: String,
    pub audit_gaps: String,
    pub baseline_only: String,
    pub changed_fields: String,
    pub scope_unfiltered: String,

    pub missing_tag_key: String,
    pub recorded_tag_gaps: String,
    pub intelligence: String,
    pub priority_review: String,
    pub priority_both: String,
    pub priority_many: String,
    pub priority_single: String,
    pub priority_total: String,
    pub priority_spread: String,
    pub priority_summary: String,
    pub since_date: String,
    pub comparison_error: String,
    pub review_gaps: String,
    pub gap_keys: String,
    pub brief_changes: Plural,
    pub brief_groups: String,
    pub brief_rule: String,
    pub brief_connected: Plural,
    pub capture_after: String,
    pub collect_detail: String,
    pub busy: String,
    pub saved: String,
    pub reduce_motion: String,
    pub glass_opacity: String,
    pub glass_opacity_hint: String,
    pub glass_opacity_reset: String,
    pub percent: String,
    pub frame_stats: String,
    pub reset_frame_stats: String,
    pub frame_rate: String,
    pub last_frame_rate: String,
    pub frame_drops: String,
    pub frame_gap: String,
    pub frame_unknown: String,
    pub frame_waiting: String,
    pub frame_draw: String,
    pub frame_detail: String,
    pub copy_rows: String,
    pub copy_rows_hint: String,
    pub resize_column: String,
    pub job_notify: String,
    pub job_notify_hint: String,
    pub job_finished: String,
    pub job_failed: String,
    pub job_stopping: String,
    pub job_wait: String,
    pub job_details: String,
    pub job_open_snapshot: String,
    pub new_window: String,
    pub compare_window: String,
    pub close_window: String,
    pub window_title: String,
    pub back: String,
    pub forward: String,
    pub window_menu: String,
    pub navigate_menu: String,
    pub title: String,
    pub brand: String,
    pub quit: String,
    pub open_failed: String,
    pub read_only: String,
    pub demo: String,
    pub filters: String,
    pub clear_filters: String,
    pub filter_rows: String,
    pub all_findings: String,
    pub estate_inventory: String,
    pub estate_split: String,
    pub estate_connected: String,
    pub estate_tree: String,
    pub estate_inspect: String,
    pub estate_focus: String,
    pub estate_filtered: String,
    pub estate_dock: String,
    pub copy: String,
}

/// Document-level facts that are not wording: the BCP 47 language tag the
/// HTML `lang` attribute and Typst hyphenation use.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetaLabels {
    pub lang: String,
}

// ------------------------------------------------------------------ common --

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommonLabels {
    pub snapshot_warnings: String,
    pub access: AccessLabels,
    pub websites: WebsiteLabels,
    pub subscription_scope: String,
    /// How a count and its noun are joined: `{count} {noun}`.
    pub counted: String,
    pub plurals: Plurals,
    pub severity: Severities,
    pub cover: CoverLabels,
    pub verdict: VerdictLabels,
    pub columns: ColumnLabels,
    pub governance: GovernanceLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plurals {
    pub resource: Plural,
    pub finding: Plural,
    pub relationship: Plural,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Severities {
    pub high: SeverityLabels,
    pub medium: SeverityLabels,
    pub low: SeverityLabels,
    pub info: SeverityLabels,
}

impl Severities {
    /// Labels for a stored severity key; unknown keys read as `info`, the
    /// same fallback the theme palette applies.
    pub fn get(&self, severity: &str) -> &SeverityLabels {
        match severity {
            "high" => &self.high,
            "medium" => &self.medium,
            "low" => &self.low,
            _ => &self.info,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeverityLabels {
    /// Inline, lowercase: "3 high".
    pub name: String,
    /// Stat and badge label: "High".
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverLabels {
    pub tenant: String,
    pub snapshot: String,
    pub collected: String,
    pub status: String,
    pub notes: String,
    pub logo_alt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerdictLabels {
    pub healthy: String,
    pub below_threshold: String,
    pub called_out: String,
    pub none: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnLabels {
    pub resource_group: String,
    pub subscription: String,
    pub subscriptions: String,
    pub resource_groups: String,
    pub resources: String,
    pub findings: String,
    pub non_compliant: String,
    pub missed_tags: String,
    pub tag_key: String,
    pub tag_coverage: String,
    pub distinct_keys: String,
    pub share: String,
    pub coverage: String,
    pub status: String,
    pub severity: String,
    pub title: String,
    pub category: String,
    pub check: String,
    pub resource: String,
    pub name: String,
    pub r#type: String,
    pub azure_type: String,
    pub kind: String,
    pub location: String,
    pub tags: String,
    pub count: String,
    pub metric: String,
    pub value: String,
    pub field: String,
    pub before: String,
    pub after: String,
    pub change: String,
    pub tagged: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GovernanceLabels {
    pub coverage_by_key: String,
    pub coverage_by_subscription: String,
    pub least_compliant: String,
    pub no_tags: String,
    pub subscription_note: String,
    pub key_share: String,
    pub non_compliant_sentence: String,
    pub top_keys_note: String,
    pub worst_groups_note: String,
}

// ------------------------------------------------------------------ report --

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportLabels {
    pub families: FamilyLabels,
    pub settings: SettingsLabels,
    pub document: DocumentLabels,
    pub infrastructure: Box<InfrastructureLabels>,
    pub risk: Box<RiskLabels>,
    pub slides: SlideLabels,
    /// `unknown` stands for a check from the user's own query pack.
    pub checks: std::collections::BTreeMap<String, AdviceLabels>,
    pub posture: PostureLabels,
    pub links: LinkLabels,
    pub summary: SummaryLabels,
    pub findings: FindingsLabels,
    pub governance: ReportGovernanceLabels,
    pub evidence: EvidenceLabels,
    pub pdf: PdfLabels,
    pub markdown: MarkdownLabels,
    pub changes: ChangesLabels,
    pub site: SiteLabels,
    pub html: HtmlLabels,
    pub xlsx: XlsxLabels,
    pub csv: CsvLabels,
}

/// What only the summary presentations say. The rest is the reports' wording.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlideLabels {
    /// Names of the slide layouts, in PowerPoint's own menus.
    pub layout_cover: String,
    pub layout_headline: String,
    pub layout_charts: String,
    pub subscriptions_title: String,
    pub in_groups: Plural,
    pub closing: Plural,
    pub closing_whole: String,
    pub closing_failed: Plural,
    pub rows_read: String,
    pub pictures: String,
    pub public_network: String,
    /// The presentation on both reports.
    pub whole: String,
    pub whole_subtitle: String,
    pub summary_title: String,
    pub updates_title: String,
    pub found_something: Plural,
    pub found_nothing: Plural,
    pub affected_title: Plural,
    pub policy_and_plans: String,
    pub policy_and_plans_title: String,
    pub policy_title: String,
    pub plans_title: String,
    pub plans: String,
    pub plan_on: String,
    pub plan_off: String,
    pub to_win_note: String,
    pub score_title: String,
    /// How a date is written where there is little room.
    pub day: String,
    pub best_offer: String,
    pub a_year: String,
    pub detail: String,
    pub detail_in: String,
}

/// Names for `model::azure_types::Family`, in its order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyLabels {
    pub compute: String,
    pub network: String,
    pub data: String,
    pub identity: String,
    pub integration: String,
    pub monitoring: String,
    pub other: String,
}

impl FamilyLabels {
    pub fn name(&self, family: crate::model::azure_types::Family) -> &str {
        use crate::model::azure_types::Family;
        match family {
            Family::Compute => &self.compute,
            Family::Network => &self.network,
            Family::Data => &self.data,
            Family::Identity => &self.identity,
            Family::Integration => &self.integration,
            Family::Monitoring => &self.monitoring,
            Family::Other => &self.other,
        }
    }
}

/// What every printed report shares: names, cover facts and dates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentLabels {
    pub infrastructure: String,
    pub infrastructure_subtitle: String,
    pub infrastructure_everything: String,
    pub findings: String,
    pub findings_subtitle: String,
    pub findings_everything: String,
    pub full: String,
    pub full_subtitle: String,
    pub full_everything: String,
    pub full_contents: String,
    pub summary: String,
    pub one_page: String,
    pub about_one_page: String,
    pub one_page_lead: String,
    pub one_page_clear: String,
    pub appendix: String,
    pub appendix_subtitle: String,
    pub register: String,
    pub register_lead: String,
    pub register_table_resource: String,
    pub register_table_type: String,
    pub register_table_region: String,
    pub register_table_findings: String,
    pub found: String,
    pub found_lead: String,
    pub found_table: String,
    pub prepared_for: String,
    pub collected: String,
    pub scope: String,
    pub scope_subscriptions: Plural,
    pub date: String,
    pub dated: String,
    pub showing: String,
    pub showing_everything: String,
    pub contents: String,
    pub nothing: String,
}

/// The settings of one resource, for the reports that print them all.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsLabels {
    pub region: String,
    pub kind: String,
    pub sku: String,
    pub identity: String,
    pub tags: String,
    pub connected: String,
    pub resource_id: String,
    pub yes: String,
    pub no: String,
    pub items: Plural,
    pub within: String,
    pub moment: String,
    /// Keyed by `label` in `data/reference_fields.toml`.
    pub fields: std::collections::BTreeMap<String, String>,
}

/// The Findings report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RiskLabels {
    pub section: String,
    pub detail_section: String,
    pub first: String,
    pub about_first: String,
    pub first_lead: Plural,
    pub checks: Plural,
    pub findings: Plural,
    pub resources: Plural,
    pub none: String,
    pub none_lead: String,
    pub failed: Plural,
    pub update_action: String,
    pub rebuild_action: String,
    pub update_detail: String,
    pub update_detail_busiest: String,
    pub action_kinds: String,
    pub action_kind: String,
    pub action_plain: String,
    pub by_severity: String,
    pub places: String,
    pub no_group: String,
    pub where_updates: Plural,
    pub by_check: String,
    pub by_check_note: String,
    pub posture: String,
    pub about_posture: String,
    pub posture_lead: String,
    pub posture_done: String,
    pub posture_missing: String,
    pub secure_score: String,
    pub points: String,
    pub policy_met: String,
    pub plans_on: String,
    pub of: String,
    pub to_win: String,
    pub to_win_note: String,
    pub unhealthy: Plural,
    pub benchmark_data: String,
    pub policy: String,
    pub passed: String,
    pub not_passed: String,
    pub not_assessed: String,
    pub met: String,
    pub not_met: String,
    pub exempt: String,
    pub access: String,
    pub about_access: String,
    pub access_lead: Plural,
    pub savings_lead: String,
    pub holders: String,
    pub roles: String,
    pub savings: String,
    pub savings_note: Plural,
    pub saving_name: String,
    pub saving_detail: String,
    pub years: Plural,
    pub advice: String,
    pub column_advice: String,
    pub column_impact: String,
    pub coming: String,
    pub about_coming: String,
    pub coming_lead: Plural,
    pub coming_soon: Plural,
    pub by_month: String,
    pub month: String,
    pub later: String,
    pub upcoming: String,
    pub passed_dates: String,
    pub passed_note: String,
    pub undated: String,
    pub column_date: String,
    pub column_change: String,
    pub column_type: String,
    pub retirement: String,
    pub maintenance: String,
    pub security: String,
    pub outage: String,
    pub advisory: String,
    pub every_check: String,
    pub about_every_check: String,
    pub every_check_lead: String,
    pub every_check_plain: String,
    pub column_check: String,
    pub column_severity: String,
    pub column_count: String,
    pub column_affected: String,
    pub severity_title: String,
    pub severity_lead: String,
    pub check_lead: String,
    pub check_lead_estate: String,
    pub affected: Plural,
    pub why: String,
    pub fix: String,
    pub guidance: String,
    pub own_check: String,
    pub affected_table: String,
    pub column_resource: String,
    pub column_subscription: String,
    pub column_found: String,
    pub asks_most: String,
    pub asks_where: String,
    pub asks_updates: Plural,
    pub asks_table: String,
    pub asks_first: String,
    pub asks_together: String,
    pub column_ask: String,
    pub column_on: String,
    pub plan_table: String,
    pub column_plan: String,
    pub column_off_in: String,
    pub column_on_in: String,
    pub role_table: String,
    pub column_holder: String,
    pub column_role: String,
    pub column_scope: String,
    pub column_since: String,
    pub times: String,
    pub subscription: String,
    pub management_group: String,
    pub tenant: String,
    pub identity: String,
    pub container_place: String,
    pub defender_plan: String,
    pub changes: String,
    pub about_changes: String,
    pub changes_lead: String,
    pub changes_none: String,
    pub changes_new: String,
    pub changes_gone: String,
    pub changes_table: String,
    pub column_new: String,
    pub column_gone: String,
    pub new_table: String,
    pub gone_table: String,
    pub by_resource: String,
    pub about_by_resource: String,
    pub by_resource_lead: String,
    pub missing_updates: String,
    pub score_page: String,
    pub about_score_page: String,
    pub score_page_lead: String,
    pub control_table: String,
    pub column_control: String,
    pub column_score: String,
    pub column_max: String,
    pub column_unhealthy: String,
    pub plan_table_full: String,
    pub defender_table: String,
    pub defender_table_note: String,
    pub column_healthy: String,
    pub column_not_applicable: String,
    pub benchmark_page: String,
    pub about_benchmark_page: String,
    pub benchmark_page_lead: String,
    pub column_passed_in: String,
    pub column_failed_in: String,
    pub column_not_in: String,
    pub policy_page: String,
    pub about_policy_page: String,
    pub policy_page_lead: String,
    pub policy_table: String,
    pub column_policy: String,
    pub column_met: String,
    pub column_not_met: String,
    pub column_exempt: String,
    pub assignment_table: String,
    pub column_assignment: String,
    pub column_enforced: String,
    pub enforced: String,
    pub not_enforced: String,
    pub exemption_table: String,
    pub column_exemption: String,
    pub column_category: String,
    pub column_area: String,
    pub column_expires: String,
    pub never: String,
    pub roles_page: String,
    pub about_roles_page: Plural,
    pub roles_page_lead: String,
    pub cost_page: String,
    pub about_cost_page: String,
    pub cost_page_lead: String,
    pub offer_table: String,
    pub column_offer: String,
    pub column_term: String,
    pub column_period: String,
    pub column_yearly: String,
    pub days: Plural,
    pub running_page: String,
    pub about_running_page: String,
    pub running_page_lead: String,
    pub backup_table: String,
    pub column_item: String,
    pub column_state: String,
    pub column_last_backup: String,
    pub job_table: String,
    pub job_note: String,
    pub column_operation: String,
    pub column_result: String,
    pub column_jobs: String,
    pub column_latest: String,
    pub health_table: String,
    pub change_table: String,
    pub column_when: String,
    pub column_what: String,
    pub column_by: String,
    pub collected: String,
    pub about_collected: String,
    pub collected_lead: String,
    pub queries: Plural,
    pub query_count: Plural,
    pub row_count: String,
    pub query_failed: String,
    pub query_table: String,
    pub query_note: String,
    pub query_note_elsewhere: String,
    pub column_query: String,
    pub column_rows: String,
    pub returned: String,
    pub returned_nothing: String,
    pub query_error: String,
    pub outcome_unknown: String,
    /// Keyed as Azure writes it.
    pub holder_kinds: std::collections::BTreeMap<String, String>,
    /// Keyed as Azure writes it.
    pub holder_kind: std::collections::BTreeMap<String, String>,
    /// Keyed as Azure writes it.
    pub reservations: std::collections::BTreeMap<String, String>,
    /// Keyed as Azure writes it.
    pub plans: std::collections::BTreeMap<String, String>,
    /// How a word in a query's or a benchmark's own name is written.
    pub terms: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkLabels {
    pub title: String,
    pub source: String,
    pub relationship: String,
    pub target: String,
}

/// What a check means and how to fix it, by query name.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdviceLabels {
    pub title: String,
    pub action: String,
    pub why: String,
    /// Steps, one sentence each.
    pub fix: String,
    /// A web page, or empty.
    pub source: String,
}

/// The Infrastructure report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfrastructureLabels {
    pub section: String,
    pub glance: String,
    pub glance_group: String,
    pub glance_region: String,
    pub resources: Plural,
    pub groups: Plural,
    pub connections: Plural,
    pub networks_count: Plural,
    pub composition: String,
    pub by_subscription: String,
    pub largest_groups: String,
    pub map: String,
    pub map_note: Plural,
    pub no_group: String,
    pub unknown: String,
    pub networks: String,
    pub networks_overlap: Plural,
    pub networks_clear: String,
    pub networks_single: String,
    pub address_space: String,
    pub address_space_note: String,
    pub column_network: String,
    pub column_allocated: String,
    pub column_overlaps: String,
    pub no_overlaps: String,
    pub subnets: Plural,
    pub peerings: Plural,
    pub more_ranges: String,
    pub overlap_pairs: String,
    pub endpoints: String,
    pub endpoints_note: String,
    pub connected: String,
    pub connected_lead: String,
    pub links: String,
    pub shared: String,
    pub shared_note: String,
    pub shared_detail: String,
    pub network_diagram: String,
    pub network_diagram_lead: String,
    pub compute: String,
    pub backup_missing: Plural,
    pub backup_all: String,
    pub backup_unknown: String,
    pub no_machines: String,
    pub machines: String,
    pub column_machine: String,
    pub column_size: String,
    pub column_system: String,
    pub column_state: String,
    pub column_backup: String,
    pub column_findings: String,
    pub backup_seen: String,
    pub backup_none: String,
    pub backup_not_checked: String,
    pub storage: String,
    pub tags: String,
    pub tags_detail: String,
    pub services: String,
    pub services_open: Plural,
    pub services_closed: String,
    pub applications: String,
    pub databases: String,
    pub column_application: String,
    pub column_database: String,
    pub column_kind: String,
    pub column_plan: String,
    pub databases_held: Plural,
    pub column_group: String,
    pub column_public: String,
    pub public_allowed: String,
    pub public_blocked: String,
    pub subscription_section: String,
    pub subscription_lead: String,
    pub tagged: String,
    pub findings: Plural,
    pub regions: String,
    pub group_table: String,
    pub column_name: String,
    pub column_mostly: String,
    pub column_resources: String,
    pub column_connections: String,
    pub group_table_note: String,
    pub study: String,
    pub study_links: Plural,
    pub websites: String,
    pub websites_lead: Plural,
    pub website_table: String,
    pub column_address: String,
    pub column_owner: String,
    pub column_picture: String,
    pub changes: String,
    pub changes_lead: String,
    pub changes_none: String,
    pub changes_added: String,
    pub changes_removed: String,
    pub changes_changed: String,
    pub added: String,
    pub removed: String,
    pub changed: String,
    pub column_resource: String,
    pub column_type: String,
    pub column_settings: String,
    pub about_glance: String,
    pub about_networks: String,
    pub about_connected: String,
    pub about_compute: String,
    pub about_services: String,
    pub about_websites: String,
    pub about_changes: String,
    pub about_subscription: Plural,
    pub detail_section: String,
    pub detail_networks: String,
    pub detail_networks_lead: String,
    pub detail_networks_about: Plural,
    pub subnet_table: String,
    pub column_subnet: String,
    pub column_range: String,
    pub column_in_use: String,
    pub column_security: String,
    pub subnet_table_note: String,
    pub peering_table: String,
    pub column_peer: String,
    pub column_forwarded: String,
    pub column_gateway: String,
    pub overlap_table: String,
    pub column_overlaps_with: String,
    pub rule_table: String,
    pub column_rule: String,
    pub column_access: String,
    pub inbound: String,
    pub outbound: String,
    pub allow: String,
    pub deny: String,
    pub column_name_only: String,
    pub column_from: String,
    pub column_to: String,
    pub column_ports: String,
    pub rule_table_note: String,
    pub any: String,
    pub address_table: String,
    pub column_ip: String,
    pub column_attached: String,
    pub not_attached: String,
    pub endpoint_table: String,
    pub column_endpoint: String,
    pub column_reaches: String,
    pub column_approval: String,
    pub detail_connections: String,
    pub detail_connections_lead: String,
    pub detail_connections_about: Plural,
    pub connection_table: String,
    pub column_relation: String,
    pub elsewhere: String,
    pub resources_section: String,
    pub resources_lead: String,
    pub resources_about: Plural,
    pub group_lead: Plural,
    /// Keyed by the replication part of the SKU, such as `LRS`.
    pub storage_copies: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SummaryLabels {
    pub chapter: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindingsLabels {
    pub chapter: String,
    pub empty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportGovernanceLabels {
    pub chapter: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceLabels {
    pub no_results: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfLabels {
    /// A Typst `counter.display` pattern, e.g. `1 / 1`.
    pub page_counter: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkdownLabels {
    pub title: String,
    pub back_to_index: String,
    pub summary: String,
    pub findings_by_severity: String,
    pub see: String,
    pub tag_coverage_line: String,
    pub key_share: String,
    pub subscription_note: String,
    pub resources_by_type: String,
    pub resources_by_location: String,
    pub sections: String,
    pub diagrams: String,
    pub diagram_note: String,
    pub subscription_link: String,
    pub subscription_title: String,
    pub id: String,
    pub state: String,
    pub resource_details: String,
    pub related: String,
    pub no_rows: String,
    pub no_resources: String,
    pub settings_omitted: String,
    pub website_image: String,
}

/// The "changes since the previous snapshot" chapter, shared by the print
/// documents, Markdown, HTML and the workbook.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangesLabels {
    pub chapter: String,
    pub intro: String,
    pub summary: String,
    pub none: String,
    pub added: String,
    pub removed: String,
    pub changed: String,
    pub new_findings: String,
    pub resolved_findings: String,
    pub relationships: String,
    pub scope: String,
    pub added_marker: String,
    pub removed_marker: String,
    pub row_limit: String,
    pub trend: String,
    pub trend_intro: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteLabels {
    pub index: String,
    pub findings: String,
    pub provenance: String,
    /// `{category}` is the query category a page lists.
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HtmlLabels {
    pub resources_by_type: String,
    pub collected: String,
    pub tenant: String,
    pub status: String,
    pub subscriptions: String,
    pub resource_groups: String,
    pub resources: String,
    pub findings: String,
    pub tag_coverage: String,
    pub distinct_keys: String,
    pub non_compliant: String,
    pub filter_placeholder: String,
    pub no_findings: String,
    pub share_of_tagged: String,
    pub subscriptions_heading: String,
    pub diagrams: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct XlsxLabels {
    pub sheet_summary: String,
    pub sheet_inventory: String,
    pub sheet_checks: String,
    pub sheet_findings: String,
    pub sheet_governance: String,
    pub sheet_services: String,
    pub sheet_locations: String,
    pub sheet_websites: String,
    pub sheet_changes: String,
    pub sheet_trend: String,
    pub sheet_data: String,
    pub queries_sheet: String,
    /// Under each sheet's title, and beside its name on the summary.
    pub lead_inventory: String,
    pub lead_groups: String,
    pub lead_checks: String,
    pub lead_findings: String,
    pub lead_governance: String,
    pub lead_services: String,
    pub lead_locations: String,
    pub lead_websites: String,
    pub lead_evidence: String,
    pub lead_changes: String,
    pub lead_trend: String,
    pub lead_provenance: String,
    pub lead_data: String,
    pub lead_queries: Plural,
    /// The link at the top of a sheet that leads to the first one.
    pub back: String,
    /// An Excel number format, for dates with a time.
    pub time_format: String,
    pub contents: String,
    pub about: String,
    pub rows: Plural,
    /// In place of a table with no rows.
    pub nothing: String,
    pub cut: Plural,
    pub high_findings: String,
    pub found_by: Plural,
    pub most_used: String,
    pub chart_label: String,
    pub gauge_reached: String,
    pub gauge_left: String,
    pub guidance_link: String,
    pub region_code: String,
    pub types_column: String,
    pub tag_coverage_percent: String,
    pub share_of_tagged_percent: String,
    pub kql_column: String,
    pub change_column: String,
    pub changed: String,
    pub side_column: String,
    pub side_before: String,
    pub side_after: String,
    pub found: String,
    pub resolved: String,
    pub inventory_columns: XlsxInventoryColumns,
    pub findings_columns: XlsxFindingsColumns,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct XlsxInventoryColumns {
    pub name: String,
    pub service: String,
    pub family: String,
    pub resource_group: String,
    pub subscription: String,
    pub location: String,
    pub findings: String,
    pub tags: String,
    pub kind: String,
    pub r#type: String,
    pub subscription_id: String,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct XlsxFindingsColumns {
    pub severity: String,
    pub check: String,
    pub title: String,
    pub resource: String,
    pub place: String,
    pub subscription: String,
    pub category: String,
    pub query: String,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsvLabels {
    pub inventory_columns: CsvInventoryColumns,
    pub findings_columns: CsvFindingsColumns,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsvInventoryColumns {
    pub id: String,
    pub name: String,
    pub r#type: String,
    pub kind: String,
    pub location: String,
    pub resource_group: String,
    pub subscription_id: String,
    pub tags: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CsvFindingsColumns {
    pub severity: String,
    pub category: String,
    pub check: String,
    pub title: String,
    pub resource_id: String,
}

// ----------------------------------------------------------------- diagram --

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramLabels {
    pub folded_suffix: String,
    pub hierarchy_title: String,
    pub tenant_node: String,
    pub resource_count: String,
    pub aggregate: String,
    pub other_resources: String,
    pub other_resources_sub: String,
    pub resources_title: String,
    pub network_title: String,
    pub connected_services: String,
    pub connected_services_sub: String,
    pub vnet_sheet: String,
    pub resource_group_sheet: String,
    pub resource_group_sheet_bare: String,
    pub not_in_vnet: Plural,
    pub nested_suffix: String,
    pub peerings_title: String,
    pub not_peered: Plural,
    pub peered: String,
    pub remote_vnet: String,
    pub legend: LegendLabels,
    pub workbook: WorkbookLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegendLabels {
    pub title: String,
    pub vnet: String,
    pub subnet: String,
    pub zone: String,
    pub aggregate: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkbookLabels {
    /// The first sheet, which links to the others.
    pub index: String,
    pub network: String,
    pub private_links: String,
    pub security_groups: String,
    pub regions: String,
    /// Above a sheet's title: one resource group, or the whole estate.
    pub group: String,
    pub estate: String,
    pub title: String,
    pub subtitle: String,
    /// Back to the index, and out to the Azure portal.
    pub back: String,
    pub portal: String,
    pub subscriptions: String,
    pub resource_groups: String,
    pub resources: String,
    pub networks: String,
    pub network_detail: String,
    pub private_detail: String,
    pub security_detail: String,
    pub regions_detail: String,
    pub network_note: Plural,
    pub private_note: Plural,
    pub security_note: Plural,
    pub regions_note: Plural,
    pub group_detail: Plural,
    /// Added to `group_detail` when a group has too many links to draw.
    pub group_links: Plural,
    pub address_use: String,
    /// Headings of the right-hand column.
    pub reached: String,
    pub groups: String,
    pub rules: Plural,
    pub subnet: String,
    /// A subnet with no security group, and a group nothing uses.
    pub no_group: String,
    pub unused: String,
    pub no_network: String,
    /// The far end of a link when this snapshot or scope leaves it out.
    pub elsewhere: String,
    /// One map label per region: `{region}` and `{count}`.
    pub region_note: String,
    /// Caption for locations with no place on the map, such as `global`:
    /// `{locations}` is their labels, comma separated.
    pub unplaced_note: String,
}

// --------------------------------------------------------------------- cli --

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliLabels {
    pub check: CheckLabels,
    pub collect: CollectLabels,
    pub diagram: CliDiagramLabels,
    pub iac: CliIacLabels,
    pub init: InitLabels,
    pub query: QueryLabels,
    pub report: CliReportLabels,
    pub sample: CliSampleLabels,
    pub snapshots: SnapshotsLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliIacLabels {
    pub bicep_written: String,
    pub terraform_written: String,
    pub azcli_written: String,
    pub nothing_to_write: String,
    pub caveat_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckLabels {
    pub config_ok: String,
    pub token_ok: String,
    pub visible_subscriptions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectLabels {
    pub all_subscriptions: String,
    pub some_subscriptions: String,
    pub collecting: String,
    pub snapshot_written: String,
    pub partial_hint: String,
    pub warnings_hint: String,
    pub failed_hint: String,
    pub cancelled_hint: String,
    pub no_subscriptions: String,
    pub dry_run_header: String,
    pub dry_run_columns: DryRunColumns,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DryRunColumns {
    pub name: String,
    pub category: String,
    pub kind: String,
    pub severity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliDiagramLabels {
    pub large_warning: String,
    pub written: String,
    pub sheet_written: String,
    pub nothing_to_write: String,
    pub skipping_mermaid: String,
    pub workbook_written: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitLabels {
    pub default_name: String,
    pub tenant_prompt: String,
    pub client_prompt: String,
    pub secret_prompt: String,
    pub wrote: String,
    pub next_step: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryLabels {
    pub rows_summary: String,
    pub user_queries_dir: String,
    pub no_rows: String,
    pub columns: QueryColumns,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryColumns {
    pub name: String,
    pub category: String,
    pub kind: String,
    pub severity: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliReportLabels {
    pub markdown_written: String,
    pub html_written: String,
    pub site_written: String,
    pub csv_written: String,
    pub csv_extra_written: String,
    pub xlsx_written: String,
    pub pdf_written: String,
    pub docx_written: String,
    pub pptx_written: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliSampleLabels {
    pub written: String,
    pub next_step: String,
    pub exists: String,
    pub misnamed: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotsLabels {
    pub none_yet: String,
    pub snapshot: String,
    pub created: String,
    pub tenant: String,
    pub status: String,
    pub tool: String,
    pub schema: String,
    pub interrupted: String,
    pub notes: String,
    pub nothing_to_prune: String,
    pub deleted: String,
    pub vacuumed: String,
    pub verify_ok: String,
    pub verify_problems: String,
    pub reconciled: String,
    pub columns: SnapshotColumns,
    pub run_columns: RunColumns,
    pub diff: DiffLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffLabels {
    pub summary: String,
    pub no_changes: String,
    pub section_resources: String,
    pub section_findings: String,
    pub section_edges: String,
    pub section_scope: String,
    pub added: String,
    pub removed: String,
    pub changed: String,
    pub new_finding: String,
    pub resolved: String,
    pub columns: DiffColumns,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffColumns {
    pub change: String,
    pub resource: String,
    pub field: String,
    pub before: String,
    pub after: String,
    pub severity: String,
    pub check: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotColumns {
    pub id: String,
    pub created: String,
    pub tenant: String,
    pub status: String,
    pub subscriptions: String,
    pub resources: String,
    pub findings: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunColumns {
    pub query: String,
    pub category: String,
    pub rows: String,
    pub dropped: String,
    pub ms: String,
    pub error: String,
}

// --------------------------------------------------------------------- tui --

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiLabels {
    pub panes: TuiPanes,
    pub keys: TuiKeys,
    pub fields: TuiFields,
    pub units: TuiUnits,
    pub messages: TuiMessages,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiPanes {
    pub snapshots: String,
    pub estate: String,
    pub resources: String,
    pub detail: String,
    pub findings: String,
    pub help: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiKeys {
    pub snapshots: String,
    pub estate: String,
    pub detail: String,
    pub filtering: String,
    pub filtered: String,
    pub findings: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiFields {
    pub name: String,
    pub r#type: String,
    pub kind: String,
    pub location: String,
    pub subscription: String,
    pub id: String,
    pub tags: String,
    pub related: String,
    pub properties: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiUnits {
    pub subscriptions: String,
    pub resources: String,
    pub findings: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiMessages {
    pub no_selection: String,
    pub load_failed: String,
    pub severity_filter: String,
    pub all_severities: String,
    pub following: String,
}

// ----------------------------------------------------------------- desktop --
//
// Typed here rather than in the desktop crate so one loader validates the
// whole user file and `azdocs check` can report a typo anywhere in it. Keep
// every leaf a `String`, a [`Plural`] or a `BTreeMap<String, String>`.

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopLabels {
    pub app: DesktopAppLabels,
    pub nav: DesktopNavLabels,
    pub shell: DesktopShellLabels,
    pub errors: DesktopErrorLabels,
    pub dialogs: DesktopDialogLabels,
    pub topology: Box<DesktopTopologyLabels>,
    pub overview: DesktopOverviewLabels,
    pub findings: DesktopFindingsLabels,
    pub history: DesktopHistoryLabels,
    pub inventory: DesktopInventoryLabels,
    pub settings: DesktopSettingsLabels,
    pub governance: DesktopGovernanceLabels,
    pub estate: DesktopEstateLabels,
    pub regions: DesktopRegionsLabels,
    pub record: DesktopRecordLabels,
    pub data_view: DesktopDataViewLabels,
    pub progressive: DesktopProgressiveLabels,
    pub exports: DesktopExportsLabels,
    pub backend: DesktopBackendLabels,
    pub collection: DesktopCollectionLabels,
    pub shortcuts: DesktopShortcutLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopCollectionLabels {
    pub scope: String,
    pub scope_detail: String,
    pub notes: String,
    pub notes_placeholder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopShortcutLabels {
    pub switch_workspace: String,
    pub open_workspace: String,
    pub title: String,
    pub close: String,
    pub search: String,
    pub help: String,
    pub zoom_in: String,
    pub zoom_out: String,
    pub zoom_reset: String,
    pub escape: String,
    pub mod_mac: String,
    pub mod_other: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopEstateLabels {
    pub resource_search: String,
    pub scope_search: String,
    pub breakdown: String,
    pub show_breakdown: String,
    pub hide_breakdown: String,
    pub types: String,
    pub locations: String,
    pub all: String,
    pub with_findings: String,
    pub linked: String,
    pub untagged: String,
    pub tagged: String,
    pub first_page: String,
    pub last_page: String,
    pub query_search: String,
    pub toggle_navigation: String,
    pub filter_type: String,
    pub filter_location: String,
    pub clear_search: String,
    pub tabs_aria: String,
    pub tab_resources: String,
    pub columns_aria: String,
    pub columns_summary: String,
    pub detail_missing: Plural,
    pub detail_empty: String,
    pub hierarchy_aria: String,
    pub title: String,
    pub summary: String,
    pub entire_estate: String,
    pub collapse: String,
    pub expand: String,
    pub no_stored_resources: String,
    pub inventory_aria: String,
    pub of_total: String,
    pub matching: String,
    pub type_filter_aria: String,
    pub all_types: String,
    pub location_filter_aria: String,
    pub all_locations: String,
    pub location_not_stored: String,
    pub location_global: String,
    pub sort_aria: String,
    pub sort_name: String,
    pub sort_type: String,
    pub sort_location: String,
    pub sort_findings: String,
    pub clear_filters: String,
    pub signals: String,
    pub list_aria: String,
    pub empty_title: String,
    pub empty_detail: String,
    pub quiet: String,
    pub tag_filter_aria: String,
    pub all_tags: String,
    pub tag_value_aria: String,
    pub any_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopRecordLabels {
    pub collected_title: String,
    pub collected_detail: String,
    pub loading_collected: String,
    pub no_collected: String,
    pub unknown_subscription: String,
    pub source_note: String,
    pub summary_aria: String,
    pub relationships: String,
    pub review_findings: String,
    pub explore_relationships: Plural,
    pub no_relationships: String,
    pub findings_title: String,
    pub findings_detail: String,
    pub finding_evidence: String,
    pub no_findings: String,
    pub context_title: String,
    pub context_detail: String,
    pub properties_title: String,
    pub properties_detail: String,
    pub properties: String,
    pub loading_properties: String,
    pub sku: String,
    pub identity: String,
    pub relationships_title: String,
    pub relationships_detail: String,
    pub outbound: String,
    pub inbound: String,
    pub relationship_evidence: String,
    pub no_relationship_rows: String,
    pub copy_id: String,
    pub copied: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopDataViewLabels {
    pub no_value: String,
    pub items: Plural,
    pub fields: Plural,
    pub stored_value: String,
    pub not_stored: String,
    pub no_items: String,
    pub no_fields: String,
    pub r#true: String,
    pub r#false: String,
    pub empty_string: String,
    pub item: String,
    pub value: String,
    pub items_path: String,
    pub col_item: String,
    pub col_field: String,
    pub col_stored_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopProgressiveLabels {
    pub show_more: String,
    pub loaded: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopExportsLabels {
    pub theme: String,
    pub everything: String,
    pub everything_detail: String,
    pub reports: String,
    pub workbooks: String,
    pub title: String,
    pub description: String,
    pub source_aria: String,
    pub snapshot: String,
    pub resources: String,
    pub legend: String,
    pub advanced_note: String,
    pub scope_title: String,
    pub scope_reset: String,
    pub ready: String,
    pub scope_subscription: String,
    pub scope_resource_group: String,
    pub scope_severity: String,
    pub scope_severity_option: String,
    pub scope_any: String,
    pub run_title: String,
    pub destination: String,
    pub not_selected: String,
    pub choose_folder: String,
    pub source: String,
    pub source_value: String,
    pub deliverable: String,
    pub format: String,
    pub access: String,
    pub access_value: String,
    pub generating: String,
    pub run_action: String,
    pub preview_action: String,
    pub choose_directory: String,
    pub exported: Plural,
    pub preparing: String,
    pub failed: String,
    pub incomplete: String,
    pub complete: String,
    pub preview_note: String,
    pub cancel: String,
    pub cancelled: String,
    pub open_folder: String,
    pub reveal: String,
    /// Keyed by the ids in the desktop app's `shell/tools.rs`.
    pub formats: std::collections::BTreeMap<String, ExportFormatLabels>,
    /// Keyed by the preset ids in the same file.
    pub presets: std::collections::BTreeMap<String, ExportPresetLabels>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportFormatLabels {
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuiIacLabels {
    pub files: String,
    pub show_files: String,
    pub hide_files: String,
    pub close_file: String,
    pub file_count: Plural,
    pub line_count: Plural,
    pub line: String,
    pub coverage: String,
    pub native: String,
    pub fallback: String,
    pub copy_file: String,
    pub checks: String,
    pub todos: Plural,
    pub next: String,
    pub nothing: String,
    pub nothing_detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuiIacPresetLabels {
    pub label: String,
    pub language: String,
    pub action: String,
    pub detail: String,
    pub includes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportPresetLabels {
    pub label: String,
    pub action: String,
    pub detail: String,
    pub includes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopOverviewLabels {
    pub atlas: DesktopAtlasLabels,
    pub dashboard: DesktopDashboardLabels,
    pub title: String,
    pub description: String,
    pub snapshot_stamp: String,
    pub resources: String,
    pub resource_groups: String,
    pub findings: String,
    pub tag_coverage: String,
    pub relationships: String,
    pub types_caption: String,
    pub growth_caption: String,
    pub location_not_stored: String,
    pub regions_caption: String,
    pub attention: String,
    pub estate_level: String,
    pub no_findings: String,
    pub review_all: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopAtlasLabels {
    pub eyebrow: String,
    pub name: String,
    pub menu: String,
    pub layer: String,
    pub tags: String,
    pub details: String,
    pub subscriptions: Plural,
    pub regions: Plural,
    pub resources: Plural,
    pub findings: Plural,
    pub tagged: String,
    pub high: String,
    pub other: String,
    pub none: String,
    pub marker: String,
    pub missing: String,
    pub aggregate_marker: String,
    pub aggregate_missing: String,
    pub group_search: String,
    pub previous: String,
    pub next: String,
    pub page: String,
    pub empty: String,
    pub by_risk: String,
    pub by_subscription: String,
    pub blocks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopDashboardLabels {
    pub collapse_sidebar: String,
    pub expand_sidebar: String,
    pub scope: String,
    pub all_subscriptions: String,
    pub audit: String,
    pub groups_context: Plural,
    pub high_context: String,
    pub tags_context: String,
    pub links_context: String,
    pub kpi_delta: String,
    pub delta_up: String,
    pub delta_down: String,
    pub history: String,
    pub history_note: String,
    pub history_empty: String,
    pub history_snapshots: Plural,
    pub history_incomplete: String,
    pub history_range: String,
    pub range_month: String,
    pub range_quarter: String,
    pub range_all: String,
    pub severity: String,
    pub types: String,
    pub regions: String,
    pub subscriptions: String,
    pub tags_note: String,
    pub coverage: String,
    pub coverage_note: String,
    pub coverage_count: String,
    pub coverage_empty: String,
    pub coverage_summary: Plural,
    pub coverage_gaps: String,
    pub changes: String,
    pub changes_note: String,
    pub changes_empty: String,
    pub baseline: String,
    pub changes_none: String,
    pub details: String,
    pub open_results: String,
    pub close: String,
    pub clear_filter: String,
    pub back: String,
    pub filter: String,
    pub empty: String,
    pub all_types: String,
    pub all_regions: String,
    pub all_queries: String,
    pub open_map: String,
    pub open_snapshot: String,
    pub open_governance: String,
    pub tagged: String,
    pub untagged: String,
    pub relationships_note: String,
    pub snapshot_note: String,
    pub query_result: Plural,
    pub query_failed: String,
    pub query_unknown: String,
    pub more: String,
    pub attention: String,
    pub check_count: Plural,
    pub show_all: String,
    pub recorded: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopFindingsLabels {
    pub title: String,
    pub description: String,
    pub severity_counts_aria: String,
    pub search: String,
    pub raw: String,
    pub summary: String,
    pub results: Plural,
    pub count: String,
    pub all_severities: String,
    pub list_aria: String,
    pub empty_title: String,
    pub empty_detail: String,
    pub estate_level: String,
    pub close_evidence: String,
    pub affected_resource: String,
    pub stored_evidence: String,
    pub no_detail: String,
    pub audit_context: String,
    pub query: String,
    pub category: String,
    pub snapshot: String,
    pub select_aria: String,
    pub select_all: String,
    pub selected: Plural,
    pub copy_ids: String,
    pub export_csv: String,
    pub copied: String,
    pub csv_saved: String,
    pub csv_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopHistoryLabels {
    pub title: String,
    pub description: String,
    pub source_stamp: String,
    pub captured: String,
    pub estate: String,
    pub findings: String,
    pub status: String,
    pub resources: String,
    pub subscriptions: String,
    pub audit_signals: String,
    pub what_changed: String,
    pub search: String,
    pub no_changes: String,
    pub snapshots: String,
    pub earliest: String,
    pub base: String,
    pub base_aria: String,
    pub base_option: String,
    pub target: String,
    pub comparing: String,
    pub added: String,
    pub changed: String,
    pub removed: String,
    pub no_older: String,
    pub health_summary: String,
    pub run_detail: String,
    pub fields: String,
    pub field_count: Plural,
    pub new_findings: String,
    pub resolved_findings: String,
    pub relationships_added: String,
    pub relationships_removed: String,
    pub no_field_changes: String,
    pub compare_failed: String,
    /// Keyed by change kind (`added`, `changed`, `removed`).
    pub kinds: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopInventoryLabels {
    pub summaries: String,
    pub provenance: String,
    pub provenance_missing: String,
    pub source: String,
    pub scope: String,
    pub subscriptions: String,
    pub all_visible: String,
    pub query_hash: String,
    pub source_reviewed: String,
    pub title: String,
    pub description: String,
    pub pack_unreadable: String,
    pub pack_failed: String,
    pub collected_stamp: String,
    pub empty_title: String,
    pub empty_detail: String,
    pub categories_aria: String,
    pub table: String,
    pub query_option: String,
    pub position: String,
    pub failed: String,
    pub reading: String,
    pub no_search_rows: String,
    pub no_rows: String,
    pub row_count: Plural,
    pub visible_of: String,
    pub matching: String,
    pub collected_in: String,
    pub rows_failed: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopSettingsLabels {
    pub editor: std::collections::BTreeMap<String, String>,
    pub title: String,
    pub description: String,
    pub appearance: String,
    pub theme: String,
    pub theme_detail: String,
    pub theme_aria: String,
    pub resolving: String,
    pub following_system: String,
    pub resolved_end: String,
    pub database: String,
    pub store: String,
    pub store_detail: String,
    pub open_another: String,
    pub snapshots_held: String,
    pub prune_hint: String,
    pub prune_command: String,
    pub snapshot_count: Plural,
    pub snapshot_range: String,
    pub collection: String,
    pub configuration: String,
    pub configuration_detail: String,
    pub credentials_found: String,
    pub credentials_missing: String,
    pub required_tags: String,
    pub required_tags_detail: String,
    pub none_configured: String,
    pub none_configured_key: String,
    pub active_snapshot: String,
    pub active_snapshot_detail: String,
    pub about: String,
    pub about_detail: String,
    pub docs: String,
    pub shortcuts: String,
    /// Keyed by theme preference (`system`, `light`, `dark`).
    pub theme_options: std::collections::BTreeMap<String, String>,
    /// Keyed by `Cloud::as_str` (`public`, `usgov`, `china`).
    pub cloud_options: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopGovernanceLabels {
    pub title: String,
    pub required_tags_from: String,
    pub not_enforced: String,
    pub governance_findings: String,
    pub search: String,
    pub tag_register: String,
    pub required: String,
    pub gaps: String,
    pub no_results: String,
    pub key_caption: String,
    pub subscription_caption: String,
    pub all_clear: String,
    pub worst_caption: String,
    pub open_group_findings: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopNavLabels {
    pub workspace: String,
    pub review: String,
    pub overview: String,
    pub estate: String,
    pub topology: String,
    pub regions: String,
    pub inventory: String,
    pub findings: String,
    pub governance: String,
    pub history: String,
    pub exports: String,
    pub settings: String,
    pub previous_view: String,
    pub resource: String,
    pub resource_group: String,
    pub neighbourhood: String,
    pub neighbourhood_of: String,
    pub back_to: String,
    pub high_findings_badge: String,
    pub switch_workspace: String,
    pub find_workspace: String,
    pub no_workspace: String,
    pub browse: String,
    pub pin: String,
    pub unpin: String,
    pub hints: DesktopWorkspaceHints,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopWorkspaceHints {
    pub overview: String,
    pub estate: String,
    pub topology: String,
    pub regions: String,
    pub findings: String,
    pub governance: String,
    pub history: String,
    pub exports: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopRegionsLabels {
    pub globe: String,
    pub map: String,
    pub projection: String,
    pub search: String,
    pub directory: String,
    pub active: String,
    pub other: String,
    pub no_matches: String,
    pub unmapped: String,
    pub recenter: String,
    pub globe_help: String,
    pub map_help: String,
    pub roam: String,
    pub pan: String,
    pub regional_share: String,
    pub share: String,
    pub inspect: String,
    pub paired_link: String,
    pub remaining: String,
    pub mapped: String,
    pub title: String,
    pub description: String,
    pub map_aria: String,
    pub legend_active: String,
    pub legend_quiet: String,
    pub column_region: String,
    pub column_geography: String,
    pub column_resources: String,
    pub column_share: String,
    pub open_region: String,
    pub unplaced: String,
    pub empty_title: String,
    pub empty_detail: String,
    pub map_controls_aria: String,
    pub zoom_in: String,
    pub zoom_out: String,
    pub zoom_reset: String,
    pub show_region: String,
    pub detail_aria: String,
    pub close: String,
    pub programmatic_name: String,
    pub physical_location: String,
    pub geography: String,
    pub coordinates: String,
    pub coordinate_format: String,
    pub north: String,
    pub south: String,
    pub east: String,
    pub west: String,
    pub availability_zones: String,
    pub zones_available: String,
    pub zones_unavailable: String,
    pub paired_region: String,
    pub opened: String,
    pub status: String,
    pub status_open: String,
    pub status_announced: String,
    pub data_residency: String,
    pub resources_here: String,
    pub open_resources: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopShellLabels {
    pub tagline: String,
    pub preview_badge: String,
    pub snapshot: String,
    pub snapshot_option: String,
    pub snapshot_picker: String,
    pub search_placeholder: String,
    pub search_aria: String,
    pub search_results: String,
    pub search_no_matches: String,
    pub shortcut_mac: String,
    pub shortcut_other: String,
    pub open_data: String,
    pub collect: String,
    pub collecting: String,
    pub collect_hint: String,
    pub configure_credentials: String,
    pub primary_navigation: String,
    pub preparing_collection: String,
    pub snapshot_stored: String,
    pub collected: String,
    pub collected_warnings: String,
    pub collection_cancelled: String,
    pub cancel_collection: String,
    pub source_note: String,
    pub dismiss: String,
    pub loading_title: String,
    pub loading_detail: String,
    pub empty_title: String,
    pub empty_detail: String,
    pub open_database: String,
    pub collect_first: String,
    pub status_aria: String,
    pub status_snapshot: String,
    pub status_none: String,
    pub status_resolving: String,
    pub status_selection: String,
    pub status_stored_relationships: String,
    pub status_export_ready: String,
    pub status_no_selection: String,
    pub version: String,
    pub shortcuts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopErrorLabels {
    pub generic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopDialogLabels {
    pub open_database_title: String,
    pub sqlite_filter: String,
    pub export_directory_title: String,
    pub save_file_title: String,
    pub preview_collecting: String,
    pub preview_exporting: String,
    pub collect_notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopAppLabels {
    pub window_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopTopologyLabels {
    pub browse: String,
    pub no_connections: String,
    pub search_objects: String,
    pub focus_resource: String,
    pub inspect_resource: String,
    pub map_view: String,
    pub show_browser: String,
    pub hide_browser: String,
    pub focus_core: String,
    pub architecture: String,
    pub neighbours: String,
    pub search_empty: String,
    pub other_group: String,
    pub scope_filter: String,
    pub group_matches: String,
    pub resource_matches: String,
    pub connection_list: String,
    pub connection_hint: String,
    pub choose_resource: String,
    pub select_prompt: String,
    pub reach_subtitle: String,
    pub group_subtitle: Plural,
    pub estate_subtitle: String,
    pub subscription_count: Plural,
    pub hops: Plural,
    pub unit_groups: String,
    pub unit_resources: String,
    pub include_unconnected_resources: String,
    pub include_unconnected_groups: String,
    pub neighbourhood_stage: String,
    pub no_selected_resource: String,
    pub group_stage: String,
    pub estate_stage: String,
    pub back: String,
    pub trail_aria: String,
    pub depth_aria: String,
    pub reach: String,
    pub unconnected: String,
    pub refresh_failed: String,
    pub error_title: String,
    pub error_previous: String,
    pub retry: String,
    pub revert: String,
    pub no_map_title: String,
    pub no_map_detail: String,
    pub building: String,
    pub status_aria: String,
    pub drawn_caption: String,
    pub building_short: String,
    pub cross_group: String,
    pub relationship: Plural,
    pub connector: Plural,
    pub drawn_as: String,
    pub stale: String,
    pub legend: String,
    pub legend_aria: String,
    /// Keyed by `describeCounts` kind.
    pub counts: std::collections::BTreeMap<String, String>,
    pub regions: TopologyRegionLabels,
    /// Keyed by the `kind_class` family names.
    pub kind_classes: std::collections::BTreeMap<String, String>,
    pub tools: TopologyToolLabels,
    pub graph: TopologyGraphLabels,
    pub graph_extra: TopologyGraphExtraLabels,
    pub nodes: TopologyNodeLabels,
    /// Keyed by `EdgeKind::as_str()`.
    pub edge_kinds: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyRegionLabels {
    pub external: String,
    pub services: String,
    pub unconnected: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyToolLabels {
    pub focus_mode: String,
    pub exit_focus: String,
    pub clear_trace: String,
    pub minimap: String,
    pub show_map: String,
    pub hide_map: String,
    pub zoom_level: String,
    pub line_hint: String,
    pub controls_aria: String,
    pub fit_all_aria: String,
    pub fit_all: String,
    pub zoom_in: String,
    pub zoom_in_tip: String,
    pub zoom_out: String,
    pub zoom_out_tip: String,
    pub motion_reduced_aria: String,
    pub motion_pause_aria: String,
    pub motion_play_aria: String,
    pub motion_reduced: String,
    pub motion_pause: String,
    pub motion_play: String,
    pub reset_lanes: String,
    pub lanes_default: String,
    pub help_aria: String,
    pub help: String,
    pub help_title: String,
    pub help_body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyGraphLabels {
    pub init_failed: String,
    pub layout_failed: String,
    pub resource_fallback: String,
    pub relationship_fallback: String,
    pub links: String,
    pub summary_none: String,
    pub summary_out_of_scope: String,
    pub summary_no_connectors: String,
    pub summary_connectors: String,
    pub connectors: Plural,
    pub connector_sentence: String,
    pub outbound: String,
    pub inbound: String,
    pub to: String,
    pub from: String,
    pub other_item: String,
    pub findings_suffix: Plural,
    pub findings_badge: String,
    pub lane_expanded: String,
    pub expand: String,
    pub vnet_card: String,
    pub subscription_collapsed: String,
    pub aggregate_groups: String,
    pub aggregate_resources: String,
    pub collapse: String,
    pub show: String,
    pub no_cross_group: String,
    pub unconnected_groups_aria: String,
    pub no_drawn_connectors: String,
    pub hops_away: Plural,
    pub open_record: String,
    pub external_card: String,
    pub group_card: String,
    pub resource_card: String,
    pub explore_hint: String,
    pub no_relationships_hint: String,
    pub explore_aria: String,
    pub no_relationships_aria: String,
    pub explore: String,
    pub no_relationships: String,
    pub nothing_title: String,
    pub nothing_detail: String,
}

/// Card and lane copy that arrived after the main graph table was laid out;
/// kept as its own table so an override file stays readable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyGraphExtraLabels {
    pub group_count: Plural,
    pub lane_summary: String,
    pub collapse_lane: String,
    pub member_group: String,
    pub members_aria: String,
    pub renderer_unavailable: String,
    pub renderer_retry_detail: String,
    pub renderer_retry: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyNodeLabels {
    pub group_resources: String,
    pub unconnected_groups: String,
    pub times_n: String,
    pub collapsed_subscription: String,
    pub links: Plural,
    pub attached_suffix: String,
    pub in_other_groups: String,
    pub in_group: String,
    pub label_times: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopBackendLabels {
    pub phases: BackendPhaseLabels,
    pub errors: BackendErrorLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackendPhaseLabels {
    pub loading_pack: String,
    pub running_queries: String,
    pub composing_reports: String,
    pub rendering_report: String,
    pub rendering_diagram: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackendErrorLabels {
    pub no_report_format: String,
    pub no_diagram_type: String,
    pub no_diagram_format: String,
    pub no_destination: String,
    pub destination_not_dir: String,
    pub unsupported_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebsiteLabels {
    pub website: String,
    pub capture_time: String,
    pub failure_detail: String,
    pub collect_again: String,
    pub stage_inventory: String,
    pub stage_discovery: String,
    pub stage_cancelled: String,
    pub stages: String,
    pub elapsed: String,
    pub finished: String,
    pub query_progress: String,
    pub count_progress: String,
    pub rows_count: String,
    pub saved_count: String,
    pub failed_count: String,
    pub remaining_count: String,
    pub current_url: String,
    pub latest_query: String,
    pub preparing: String,
    pub new_snapshot: String,
    pub collection_detail: String,
    pub saved_snapshot: String,
    pub saved_detail: String,
    pub close_collection: String,
    pub background_note: String,
    pub show_collection: String,
    pub title: String,
    pub detail: String,
    pub capture_all: String,
    pub retry_all: String,
    pub refresh: String,
    pub capture: String,
    pub cancel: String,
    pub view: String,
    pub save: String,
    pub close: String,
    pub empty: String,
    pub progress: String,
    pub complete: String,
    pub cancelled: String,
    pub discovering: String,
    pub capture_window: String,
    pub capture_preview: String,
    pub captured_at: String,
    pub attempted_at: String,
    pub final_url: String,
    pub renderer: String,
    pub no_image: String,
    pub missing_evidence: String,
    pub caption: String,
    pub previous_image: String,
    pub preview_only: String,
    pub saved: String,
    pub collect_note: String,
    pub states: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostureLabels {
    pub chapter: String,
    pub intro: String,
    pub unknown: String,
    pub status: String,
    pub sheet: String,
    pub values: std::collections::BTreeMap<String, String>,
    pub datasets: std::collections::BTreeMap<String, PostureDatasetLabels>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostureDatasetLabels {
    pub title: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessLabels {
    pub title: String,
    pub detail: String,
    pub checked: String,
    pub verdicts: std::collections::BTreeMap<String, String>,
    pub reasons: std::collections::BTreeMap<String, String>,
}
