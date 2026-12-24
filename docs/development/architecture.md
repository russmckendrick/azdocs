# Architecture

A Cargo workspace with one lockfile and one target directory:

| Package | Is |
|---|---|
| `azdocs` (root) | The library: everything except the way in |
| `azdocs-cli` (`cli/`) | The one program, `azdocs`. Its `mcp` feature is on by default; `app` adds the desktop window |
| `azdocs-gpui` (`desktop/gpui/`) | The desktop window, as a library |
| `azdocs-capture` (`desktop/capture/`) | A URL in, a picture out, through the system's webview. Knows nothing about azdocs |

The program is a package of its own because the window depends on the library:
a program in the root package could not depend on the window as well.

## Dependency flow

Strictly one-way:

```mermaid
flowchart TD
    cli[cli.rs<br/>clap surface] --> commands[commands/*]
    commands --> collect[collect/*]
    commands --> report[report/*]
    commands --> diagram[diagram/*]
    commands --> tui[tui/*]
    desktop[desktop/gpui<br/>azdocs app] --> store
    desktop --> collect
    desktop --> topology[topology/*<br/>map meaning]
    mcp[cli/src/mcp<br/>azdocs mcp] --> store
    collect --> arg[arg/*<br/>Resource Graph client]
    arg --> auth[auth/*<br/>TokenProvider]
    collect --> store[(store/*<br/>SQLite)]
    report --> store
    diagram --> store
    tui --> store
    collect --> qp[querypack/*]
    store --- model[model/*]
    report --> context[ReportContext]
    context --> print[PrintDocument<br/>PDF + DOCX composition]
    print --> pdf[Typst PDF renderer]
    print --> docx[OOXML DOCX renderer]
```

The load-bearing rule: **report, diagram, TUI and MCP code read only from
SQLite, never the network.** Stored-evidence exploration and exports work offline, which enables
golden-file testing and air-gapped report generation. Desktop connection tests,
collection and website capture are explicit online paths; see
[Website screenshots](website-screenshots.md).

## The collect pipeline

```mermaid
flowchart LR
    qp[Query pack<br/>TOML, embedded] --> runner[Bounded-concurrency<br/>runner]
    runner -->|rows| ingest[ingest.rs<br/>route to tables]
    ingest --> db[(SQLite)]
    db --> extract[extractors.rs<br/>edges from properties]
    db --> audit[audit.rs<br/>required-tags findings]
    extract --> db
    audit --> db
```

## Module map

| Path | Purpose |
|---|---|
| `src/cli.rs` | The whole clap surface — the contract for every command |
| `src/topology/` | View-ready relationship graphs for the desktop maps: estate lanes, group drill-in with folding, ×N aggregation, ghost stubs for other groups and bounded neighbourhoods, with honest drawn/folded/aggregated counts. `groups.rs` decides group membership |
| `src/iac/` | Bicep, Terraform and Azure CLI emitters |
| `cli/src/` | `main.rs` picks the mode and runs commands; `app/` opens the window and hosts website capture; `mcp/` is the protocol, the questions (`estate.rs`) and the exports (`export.rs`) |
| `src/update.rs` | Finding a newer release on GitHub, checking its disk image and replacing a Mac app. Used by the desktop app only |
| `src/config.rs`, `src/config/` | Resolved runtime settings, versioned editable documents, inheritance, atomic conflict-checked TOML edits and native secret-store abstraction (`deny_unknown_fields`) |
| `src/auth/` | `TokenProvider`, cached OAuth2 credentials flow and shared advisory Azure RBAC diagnostics |
| `src/arg/` | ARG client: `$skipToken` pagination, 429 backoff, quota-header pacing |
| `src/querypack/` | `QueryDef` TOML model; built-ins embedded, user `queries.d/` merged by name |
| `src/labels/` | Every user-facing string, typed from `data/labels/en.toml`; user files deep-merged by name |
| `src/store/` | All SQL. Versioned migrations, snapshot-scoped tables, cascade delete |
| `src/model/` | Plain data types + `azure_types.rs` display names |
| `src/collect/` | Runner, `ingest.rs`, `extractors.rs`, `audit.rs`, and website endpoint discovery / Front Door enrichment in `websites.rs` |
| `src/report/` | `ReportContext` → all report data. `insight.rs` and `risk.rs` work out the comparisons; `compose/` lays them out as the pages of the three reports, their slides and the workbook's first sheet; `figure/` draws the charts; `pdf.rs`, `docx/`, `pptx/` and `xlsx/` write the files; `preview.rs` draws the covers the desktop shows. Markdown, HTML, site and CSV read `ReportContext` directly. Styled outputs use `BrandingContext`. `governance.rs` owns the tag thresholds and the analysis applying them, shared with the desktop. |
| `src/diagram/` | `EstateGraph` builders (incl. per-VNet/per-RG fan-out) → `page` (A4 fractions, density rungs) → `layout` (measure/justify) → `route` (orthogonal connectors) → mermaid / drawio (single + workbook) / svg / png emitters |
| `src/tui/` | ratatui browse; `App` is a pure state machine, `ui.rs` renders it |
| `desktop/gpui/` | The desktop window: `data.rs` loads a snapshot, `shell/` is the frame and workspaces, `shell/maps/` lays out and draws maps. See [app internals](gpui.md) |
| `desktop/capture/` | Isolated webview screenshots for macOS, Windows and Linux. See [Website screenshots](website-screenshots.md) |

## Design decisions

**ARM ids are lowercased at every join.** ARG returns inconsistent casing
across queries; every key id goes through `model::normalize_arm_id`, original
casing kept in `display_id`. Skipping this creates phantom duplicate
resources — the classic Azure inventory bug.

**Edges are derived in Rust, not queried.** `collect/extractors.rs` walks the
already-stored properties JSON: per-type handlers for the network/compute
chain (VNet → subnets/peerings/route tables, NIC → subnet/NSG/ASG/VM, private
endpoint → target, load balancer and application gateway → backend NICs or
scale sets, NAT gateway, Azure Firewall and its policy, VPN/ExpressRoute
gateways and connections, VMSS, AKS, App Service, Container Apps, flexible
servers, disk → encryption set → key vault, storage and key-vault network ACLs)
plus two generic passes that apply to every resource — child types link to the
ARM parent their id nests under, and `identity.userAssignedIdentities` links to
the managed identity. `extract_all` adds the one cross-resource edge (VMSS →
AKS cluster by tag and node resource group) and `evidence_edges` reads stored
`backup_protected_items` rows for vault → VM. Zero extra API calls, and
extraction itself is an offline Rust post-pass.

**Auth stays hand-rolled behind `TokenProvider`.** The client-credentials flow is
one POST. `azure_identity` was rejected for API churn and unneeded surface.
The `TokenProvider` trait (static dispatch) keeps it swappable and testable.

**Queries are data, not code.** A new audit check is a TOML file. Routing in
`collect/ingest.rs`: the three core inventory queries fill typed tables, other
inventory rows land in `query_results` for report tables, finding rows become
`findings`. Display names, themes and labels follow the same rule: embedded
TOML, user overrides from the config dir, no branch on a name in Rust.

**One graph, many emitters.** Diagram builders produce a single `EstateGraph`
(typed nodes with parent containment + styled edges); the Mermaid and draw.io
emitters both consume it. Report emitters share one `ReportContext`.

**A report is composed once.** `report/compose/` decides what goes on which page, and
nothing else: figures come from `insight.rs` and `risk.rs`, words from the labels, looks
from the theme. It makes an ordered `PrintDocument` for the PDF and Word, and a `Deck`
for PowerPoint, from the same panels. The Typst, OOXML and presentation backends render
those blocks and only differ in native layout. `ReportKind` picks the report and
`ReportDepth` whether tables are cut; the Findings and Infrastructure reports are also
the two halves of the full one.

**Charts are drawn once.** `report/figure` has a closed set of forms, and draws each as
marks. The PDF embeds them as SVG vectors, Word gets a picture of the same drawing, and
PowerPoint gets each mark as a shape that can be edited. Excel is the exception: it has
native charts over a sheet of their data.

**What is never printed is data.** `data/reference_fields.toml` names the settings worth
reading first and what must never appear, such as keys, scripts and provider catalogues.
Other settings follow under a name made from their path. Full data remains in SQLite and
the data exports.

**Resource diagrams have one renderer.** `diagram/assets.rs` picks which graphs a report
shows and renders them through the established `page`, `layout`, `route`, `icons`, `svg`
and `png` modules. Fix geometry and label fitting there, never in a report.

**A judgement is computed once, and travels as a verdict.** Tag governance is
the worked example: `report/governance.rs` holds `HEALTHY_TAG_COVERAGE_PERCENT`
and `FLAGGED_NON_COMPLIANT_SHARE` *and* the analysis that applies them, over the
stored `missing_required_tags` findings rather than whatever `required_tags`
happens to say today. `ReportContext.governance` renders the print and Markdown
Governance chapter; the desktop's Tags workspace calls the same analysis. Both
use the `healthy` and `flagged` verdicts, not the thresholds, so no surface can
keep its own copy of the rule.

**The MCP server is a reader.** Its tools open the database read-only for each
call. Exports run this same program as a child command, because the export
commands print progress on stdout and there stdout belongs to the protocol. No
tool reaches `collect`, `auth` or the secret store. Keep it that way: an assistant
can be steered by text in the estate it is reading.

## Tenant configuration boundary

```mermaid
flowchart LR
    settings[Desktop Settings / config CLI] --> doc[ConfigDocument: editable values + revision]
    doc --> resolved[Config: selected tenant + inherited defaults]
    resolved -->|online only| secret[SecretStore: native store / explicit env reference]
    secret --> provider[TokenProvider]
    provider --> diagnostic[Shared ARM permission diagnostic]
    resolved --> store[Store: central tenant filter]
    store --> offline[ReportContext / diagrams / TUI / desktop / MCP]
```

`SettingsValues` is secret-free and sparse override structs preserve absent vs
explicit-empty list semantics. `ConfigDocument` owns raw comments and legacy
secrets, does not implement Debug, and sanitises parse errors. Runtime resolution
never reads the secret store. Only live operations resolve credentials.
`SecretStore` is injectable in tests; the native implementation uses keyring 4's `v1` API feature.
Config writes stage and verify new secret entries, lock/recheck file revisions,
write a protected backup, and atomically replace TOML. Failed writes roll back
new entries. Previous entries remain usable by backups and copied configs.

Settings, summaries, validation errors and diagnostics are redacted. The desktop
clears a secret field after use, and no new credential is written to TOML or logs.

`Store::with_tenant` owns filtering for history, latest, comparison and deletion.
Cross-tenant comparisons are rejected even when explicit IDs are supplied.
Snapshot rows remain unchanged; profile references are not historical keys.
Reporting resolves branding against the snapshot's tenant profile and defaults
when that profile is absent. All SQL remains under `src/store/`.

Collection and capture copy their config, tenant and database context before they
start, and exports do the same, so switching tenant cannot redirect running work.
