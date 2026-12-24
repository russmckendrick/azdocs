# Changelog

Notable changes to azdocs. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/). Release notes for GitHub Releases
are cut from the Unreleased section at tag time; see
[releasing](docs/development/releasing.md#cut-the-release-notes).

## [Unreleased]

## [1.0.0] - 2026-12-24

See [docs/releases/1.0.0.md](docs/releases/1.0.0.md).

### Added

- One program for everything. `azdocs` is now the desktop app (`azdocs app`), the
  command and an MCP server (`azdocs mcp`) in a single executable.
- `azdocs mcp` lets AI assistants search stored snapshots, follow connections,
  list findings, compare snapshots and write exports. It cannot reach Azure or
  read credentials.
- **Settings › Appearance › Glass opacity** sets how much of the desktop shows
  through the sidebar.
- Infrastructure as Code: starter Bicep, Terraform and Azure CLI files from a
  snapshot, with `azdocs iac` and in the desktop app.
- A new sample estate, Contoso, modelled on Microsoft's own fictional company: about 340
  resources in 14 subscriptions across seven regions, with an AI platform, containers,
  data, desktops and six snapshots. The desktop app opens it when there is no database,
  and exports reports and diagrams from it. `azdocs sample` writes it as a database. It is
  described in two files, so new Azure services are easy to add.
- A timeline in **Snapshots**. It draws resources and findings over time, and selecting a
  date opens that snapshot, with cards naming what changed since the one before.
- A gallery of website screenshots, with each one full size to step through. Contoso's
  websites have pictures too.
- **Show on map** wherever the desktop app names a resource. It opens the group,
  selects the resource and brings it into view.
- **Focus mode** gives the map the whole window and keeps only the connections of
  what is selected bright.
- The estate map and Regions can be saved as an SVG, still or animated.
- Charts in **Review**, beside the list. Findings, Tags and Changes each show how
  much, what and where, and selecting a bar or a cell filters the list.
- Three printed reports in place of one. **Infrastructure** says what is deployed, where
  it runs and how it connects. **Findings** says what to fix first and how. The **full**
  report has both, with a summary in front and lists behind. Choose with
  `azdocs report --report infrastructure|findings|full`. Each has its own cover, and
  charts on nearly every page.
- PowerPoint: `azdocs report --format pptx` writes a summary deck of the same report,
  with real text, shapes and speaker notes to edit.
- `azdocs report --everything` prints every resource, connection, finding and piece of
  evidence, with nothing cut.
- **Settings › About**, with the version, links, licences and updates. The app asks
  GitHub for a new version when it opens and once a day, unless you turn that off. A
  Mac app from the disk image can then replace itself, Homebrew copies show the
  command, and Windows and Linux open the download page.

### Changed

- The PDF, Word, Excel, HTML and draw.io files have the desktop app's look: white pages,
  grey panels, bold headings and colour kept for data.
- The Excel workbook opens on a summary with native charts and links to every sheet, and
  every table can be sorted and filtered.
- The draw.io workbook opens on an index that links to every sheet. It has new sheets for
  private links and security groups, a link to each resource group in the portal, and
  clearer network and resource group drawings.
- **Reports & IaC** in the desktop app shows the real covers of your reports, and pictures of
  the workbook and diagrams, to choose from.
- **Snapshots** in the desktop app is redrawn. **What was collected** replaces Collected
  data: every query in one list, failures first, each leading to its rows. **Collect
  snapshot** shows what will be read, then fills in as it is.
- The Overview and Reports & IaC fill a large window. The Overview shows more of each
  list, and the covers get bigger.
- **Infrastructure as Code** in the desktop app shows the code on each cover, how many
  resources need a general fallback, and a list of what to resolve before you deploy.
- `azdocs report --format all` includes PowerPoint.
- The PDF is set in Inter. Word and PowerPoint use Arial.
- A new logo: three snapshots leaning into an A, with a warm dot for the finding
  they share. It is in the app icons, reports and draw.io files.
- The desktop app is now native, drawn with GPUI, and replaces the Tauri version.
  Snapshots, configuration and stored secrets carry over.
- The desktop app has five places, Overview, Estate, Review, Reports & IaC and Snapshots,
  each with its views in one bar.
- The desktop app has a new, native look: a see-through sidebar, one toolbar in
  place of the title bar, view bar and status bar, the system typeface, and light
  and dark modes that apply to the whole window. The sidebar is Liquid Glass on
  macOS 26 and later.
- The tenant menu is at the foot of the sidebar, with the open database under it.
  The snapshot menu is under the title.
- The Overview shows each figure once. It adds resources, findings and tag coverage
  by subscription, the most connected resources, and the other failing checks. The
  snapshot trend is only in Timeline now.
- Connectors on the estate map go round cards and names and keep apart from each
  other, and linked cards sit closer together.
- Lists in **Review** fit more rows. Each finding and change shows its resource group
  and subscription in a column, and the filters take two rows.
- **Find anything** searches views and resources together and replaces the
  workspace menu.
- Collecting and website screenshots have moved from Settings to Snapshots.
- Command or Control 1 to 5 now open the five places.
- Homebrew has one cask, `azdocs`, in place of the formula and the
  `azdocs-desktop` cask. Existing installs are moved on upgrade.
- The Windows installer puts `azdocs` on `PATH`.
- Installing from source is `cargo install --path cli`.

### Removed

- The Field Report theme. A configuration with `theme = "field-report"` stops
  `azdocs report` with an error that names the themes there are; remove the line. The
  desktop app uses the built-in theme.
- Theme settings that only the old reports used: `cover = "editorial"`,
  `table = "hairline"`, `pdf_use_docx_fonts`, `running_header`, `divider_pages`,
  `reference_scale`, `reference_table_borders` and `reference_table_inset_pt`. A custom
  theme that still has one of them does not load.
- The assessment and the separate technical reference. `--include-reference` still works
  and does what `--everything` does. In a custom wording file, `[report.assessment]` and
  `[report.type_index]` have made way for the sections of the new reports.
- `[report] max_figure_nodes` no longer does anything. It is still accepted.
- The Windows setup `.exe`, and the Linux AppImage and RPM packages. Use the MSI,
  the DEB or the new archive.
- Editing some advanced branding overrides for a single tenant in the app. They
  still work from the TOML file.

### Fixed

- The two high-severity checks for network rules open to the internet missed any rule
  with a single address or port, because Azure sends an empty list beside it. Collect a
  new snapshot to see what they find; saved ones keep their findings.
- Writing a report could end the program on Windows, which gave it a smaller stack
  than macOS and Linux do.
- Website screenshots could fail on Linux before the page had begun to load.
- On Windows, a site that answers with an error page is now photographed, as on
  macOS, instead of being recorded as a failure.

### Security

- Libraries with published security notices are updated, among them the ones for
  TLS, SQLite and website screenshots.

## [0.4.1] - 2026-09-23

### Changed

- Windows releases are signed with a Certum Open Source code-signing
  certificate through SimplySign, replacing the unused Azure Trusted Signing
  path. The desktop app executable and its uninstaller are now signed along
  with the setup executable and MSI, and the CLI's `azdocs.exe` is signed too.

## [0.4.0] - 2026-09-22

### Added

- Azure document theme, now the default for PDF, Word and HTML exports: the
  desktop's navy and Azure blue in print, with a gradient cover, banded
  tables, card stats and the desktop's severity, service-family and map
  colours. Field Report remains available and gains a paper-gradient cover.
- Theme-driven cover artwork (`layout.cover_background`, an A4 SVG filled from
  the resolved palette) and figure colours (`bar`/`bar_track`,
  `[palette.series]`, `[palette.map]`).
- Resource-locations world map at the start of the PDF and Word Regional
  concentration section, with marker area following resource count.
- Regions sheet in the draw.io workbook with editable, non-overlapping label
  pills.
- Document style picker on the desktop Exports page, previewing each theme's
  cover and body page.
- VM and Arc machine records list their extensions, and Estate filtered to
  either machine type offers them as columns.

### Changed

- Estate and Inventory are one desktop section: Estate filtered to a type can
  show the matching inventory query's columns, each resource record lists
  every query row that names it, and the remaining queries live under a
  Query results tab.
- Overview gains compact KPI tiles with movement since the previous snapshot,
  priority checks beside the severity chart, tag-key coverage and a single
  collection-coverage strip.
- Exports and Settings adopt the same uncarded ledger layout as Changes,
  Findings and Governance.

### Fixed

- Crowded Overview map markers (such as UK South and UK West) are spread
  apart with leader lines instead of hiding each other.
- The findings badge in the navigation names its count as high-severity.

## [0.3.0] - 2026-09-22

### Added

- Regions explorer with an interactive world map, Azure region metadata,
  resource counts, zoom controls and region details.
- Overview resource-history chart with selectable snapshots, clearer date
  labels and markers that remain usable when collections are close together.
- Collection `warnings` status for complete inventory with failed finding
  checks. These snapshots remain available through `latest` and history;
  missing audit evidence remains recorded, and `--fail-on partial` still
  returns a non-zero exit code for warnings.
- Inline website capture previews in the collection panel, using an isolated
  native child webview without opening another window.

### Changed

- Desktop layout with a navy navigation frame, denser data views, Inter
  typography, restrained selection fills and consistent light/dark tokens.
- Overview and Regions share the world-map backdrop; Overview keeps a static
  summary while Regions provides the interactive exploration controls.
- Collection progress groups inventory, endpoint discovery and screenshots,
  with compact permission results and expandable collection options.
- Dependabot groups updates and limits concurrent routine pull requests.

### Fixed

- Region map clicks select the nearest marker when hit areas overlap.
- The unused managed identity check uses an Azure Resource Graph-supported
  join, and nested API errors retain the underlying query diagnostics.
- Dropped inventory rows mark a collection partial instead of complete.

## [0.2.0] - 2026-09-19

### Added

- Snapshot lifecycle: heartbeat and reconciliation of abandoned collects,
  `cancelled` status, read-only opens for every explorer and export path,
  `snapshots delete/prune/verify`, `--fail-on`, `--dry-run`, `--quiet`,
  `--format json` on `check`, `snapshots list/show/verify` and `query list`,
  `init --secret-env`, `NO_COLOR`.
- Bounded retries with jitter for Entra, Resource Graph and ARM, configurable
  under `[collect.retry]`; sovereign clouds through `cloud`.
- Field-level snapshot comparison (`snapshots diff` as table, Markdown or
  JSON) with a noise list in `data/diff_ignore.toml`, a snapshot trend, and
  cancellation of a running collect from the CLI (Ctrl-C) and the desktop.
- 34 new queries: edge services, container platforms, monitoring and
  security checks; relationships for NAT gateways, firewalls, VPN gateways
  and connections, container apps, flexible servers, disk encryption sets,
  availability sets, application security groups, scale sets and backup
  vaults; resource-group and subscription tag audits.
- Report scoping (`--subscription`, `--resource-group`, `--severity`),
  diagrams in Markdown and HTML with Mermaid source, legends in every
  diagram format, a derived dark palette per theme, a "changes since the
  previous snapshot" chapter and trend, website evidence in the assessment,
  honest caps under `[report]`, and broader CSV/XLSX exports.
- Desktop: reads off the main thread, on-demand comparison and resource
  detail, cancel and scope for collection, cancel and reveal for exports,
  findings multi-select with copy and CSV, field-level history, tag facet,
  remembered filters, About and keyboard shortcuts, text scaling, single
  instance, window state, clipboard and file-manager commands.
- Fixture with every relationship kind and an older sibling snapshot;
  command-layer, TUI and desktop component tests; TUI keys overlay,
  severity floor and relationship following.
- CI gates for dependency policy, frontend audit, licence notices, the
  minimum Rust version, musl targets and coverage; pinned actions; SBOMs
  and build-provenance attestations on release assets; optional Windows
  Trusted Signing; Dependabot, CODEOWNERS and issue and PR templates.

### Changed

- Implicit `latest` and the "previous snapshot" resolve only to complete or
  partial snapshots.
- Excel cell text is bounded to Excel's limit rather than failing the
  workbook; workbook document properties come from the snapshot, the PDF's
  document id from the snapshot and document kind, and the DOCX's
  relationship part is written in id order. Markdown, HTML, CSV, XLSX and
  DOCX exports of one snapshot are byte-identical run to run; the PDF's
  content is identical but typst-pdf numbers its font and image objects
  from hash maps, so its bytes can differ between processes.
- Desktop type and spacing are rem-based; only the referenced icons and
  fonts are bundled.

## [0.1.1] - 2026-09-13

Softer Azure desktop theme and clearer Settings surfaces. See
[docs/releases/0.1.1.md](docs/releases/0.1.1.md).

## [0.1.0] - 2026-09-12

First public release: CLI, TUI and desktop explorer. See
[docs/releases/0.1.0.md](docs/releases/0.1.0.md).

[Unreleased]: https://github.com/russmckendrick/azdocs/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/russmckendrick/azdocs/compare/v0.4.1...v1.0.0
[0.4.1]: https://github.com/russmckendrick/azdocs/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/russmckendrick/azdocs/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/russmckendrick/azdocs/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/russmckendrick/azdocs/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/russmckendrick/azdocs/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/russmckendrick/azdocs/releases/tag/v0.1.0
