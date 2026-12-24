# azdocs

Audits an Azure estate via Azure Resource Graph (read-only service principal),
stores snapshots in SQLite, and exports reports/diagrams offline. **One program**
is the desktop app (`azdocs app`), the command and an MCP server (`azdocs mcp`). Full docs: [docs/](docs/README.md) — usage/, development/, reference/
(GitHub-style: folder READMEs as indexes, Mermaid diagrams; keep that format).

## Commands

A Cargo workspace with one lockfile and one `target/`: the library (`azdocs`, at
the root), the program (`azdocs-cli`, in `cli/`), the window (`azdocs-gpui`, in
`desktop/gpui`) and website capture (`azdocs-capture`, in `desktop/capture`).
Plain commands cover the library and the program without the window.

```sh
cargo test                                        # library + command, no Azure/network needed
cargo test -p azdocs-gpui                         # the desktop window
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --features azdocs-cli/app,azdocs-cli/launcher --locked -- -D warnings
cargo fmt --all --check
cargo insta review                                # accept intended golden-output changes
INSTA_UPDATE=always cargo test                    # regenerate all goldens (then eyeball the diff)
cargo run -- <subcommand>                         # check/collect need real credentials
cargo run -p azdocs-cli --features app -- app     # run the desktop app
./scripts/bundle-macos.sh debug                   # target/bundle/azdocs.app, as Finder opens it
```

CI gates on fmt + clippy `-D warnings` + tests across Linux/macOS/Windows, for the
library and command and separately for the desktop app, plus a real website capture.
The library and command build on Rust 1.92; the desktop app needs 1.100 (GPUI).

### Lints

Run fmt and **both** Clippy commands before committing. The first covers the library and
the command; only the second sees the window, website capture and the Windows launcher.

- **CI uses the newest stable Rust**, because `rust-toolchain.toml` says `stable`. A new
  release comes every six weeks and can bring new lints, so a branch that passed yesterday can fail
  with nothing changed. Compare `rustc --version` with the version in the job's log
  before looking for a cause in the code. An older local Rust cannot show the failure;
  `rustup update stable` can, but ask before updating someone's machine.
- **One lint hides the rest.** Clippy runs before the tests and stops at the first crate
  that fails. The tests and website capture on that system are then skipped, not passed, and lints
  in the crates that depend on it are not reported yet. Say so when reporting a red run.
- When a new lint appears, look for the same pattern in every crate, not only at the line
  CI names.
- Rust 1.101 added two that are easy to trip: nothing may follow a file's last test
  module, so put `mod tests` at the end, and a fallback that is a plain value is `map_or`
  or `unwrap_or`, not a closure.

A graphify knowledge graph of this repo lives in `graphify-out/` (gitignored).
For architecture or "what calls/uses X" questions, `/graphify query` it before
grepping; when rebuilding, exclude `data/icons/` (700+ stock SVGs).

## Architecture (one-way dependency flow)

```
cli/ (program: commands, app, mcp) → desktop/gpui → azdocs library
commands → collect / report / diagram / iac / tui → store / model ← arg / auth
```

- **The program is its own package** because the window depends on the library. Put
  logic in the library; `cli/` only chooses a mode and hosts it.

- **report/diagram/iac/tui/mcp read ONLY from SQLite, never the network.** Never break
  this — it's what makes offline export and golden-file testing work.
- All SQL lives in `src/store/`. Migrations are append-only strings in
  `store/schema.rs`; never edit an existing migration.
- `ReportContext` (`src/report/mod.rs`) is built once from the store and
  consumed by every report emitter; emitters never query the store directly.
- Diagrams: builders in `diagram/graph.rs` produce `EstateGraph`s (single or
  per-VNet/per-RG fan-out), consumed by the mermaid, drawio (single sheet +
  workbook), and svg emitters; png rasterises the svg. Layout math in
  `diagram/layout.rs` (measure then justify), page geometry in `diagram/page.rs`,
  orthogonal connector routing in `diagram/route.rs`. `diagram/assets.rs` feeds
  diagrams to the reports — overviews and one summarised graph per resource
  group (capped by `[report] max_group_diagrams`, default `MAX_GROUP_DIAGRAMS`),
  each rendered once as SVG and once as Mermaid; truncation always logged.
  Every emitter keys its legend off `graph::legend_kinds`. drawio legend cells
  use their own `l{i}` id family, so the frozen `n{i}`/`e{i}` scheme is untouched.
  Full standards: [docs/development/diagrams.md](docs/development/diagrams.md).
- Report emitters: md/csv plus the themed set — html/site/xlsx, pdf (embedded
  Typst, `templates/typst/`), docx (`report/docx/`) and pptx (`report/pptx/`, our own
  OOXML writer). The themed ones take `&BrandingContext` (`report/branding.rs`), which
  carries the resolved `ThemeTokens`. md and csv stay deliberately unstyled.

## Non-negotiable invariants

- **Lowercase ARM ids for all join keys** (via `model::normalize_arm_id`);
  original casing lives in `display_id`. ARG returns inconsistent casing —
  skipping this creates phantom duplicate resources.
- **Edges and config-driven audits are Rust post-passes**
  (`collect/extractors.rs`, `collect/audit.rs`), never extra ARG queries.
- **Deterministic output everywhere** (sort by name/id): golden tests and
  `$skipToken` pagination both depend on it.
- KQL queries that can paginate must end `| order by id asc`. Never name a
  projected column `count` (KQL reserved word → ARG HTTP 400).
- Auth stays hand-rolled behind the `TokenProvider` trait (static dispatch);
  do not introduce `azure_identity`.
- Config structs use `deny_unknown_fields`; keep it that way so typos fail.
- **Diagrams are sized for A4 portrait, not for their content.** A summary
  diagram is exactly the width of the text column and no taller than the sheet
  (`diagram::page`); `PX_PER_MM` is 4.0 so a layout pixel is exactly 0.25mm.
  The width sets the scale, so every diagram in a report prints its labels at
  the same size. Never let a diagram grow *wider* to fit its content — that is
  the defect this replaced, and it made every label unreadable once scaled to
  the page. Report diagrams carry no title band: the section heading above and
  the figure caption below already name them (`DiagramDetail::shows_title`).
- **Connectors are orthogonal and anchored on boundaries**, never straight
  centre-to-centre; containment edges are not drawn at all. Sides and channels
  are picked by scoring a fixed set of candidates against the other boxes —
  closed-form, no path search, because a report renders hundreds of diagrams.

## Queries are data

Built-in query pack = TOML files in `queries/<category>/`, embedded via
`include_dir`. New audit check = new TOML file (kind `finding` requires
`severity`), not Rust. Routing of rows to tables is in `collect/ingest.rs`:
`all_resources`/`subscriptions`/`resource_groups` fill typed tables, other
inventory rows go to `query_results`, findings to `findings`. Resource
display names are data too: `data/display_names.toml` (embedded), user
overrides at `<config dir>/azdocs/display_names.toml`. Region
names and coordinates too: `data/azure_locations.toml` and
`data/azure_regions.toml`, generated from Microsoft's published lists by
`cargo run --example update_azure_locations`.

## Themes are data

Same split as the queries, for document design. `data/themes/*.toml` supply
**values** — palette expressions over the two `[branding]` colours, a type
scale, and a choice from a closed set of layout strategies (`cover`, `table`,
`stat`). Each emitter implements every strategy once and branches only on
those values. **A new theme is a new TOML file; there must be no branch
anywhere on a theme's name.** User overrides live in
`<config dir>/azdocs/themes/`, merged by file stem.

- `report/theme/mod.rs` parses and resolves; `theme/color.rs` holds the colour
  maths and the `lighten/darken/mix/readable_on` expression language.
- `docs/reference/labels.md` documents the sibling pattern for wording.
- Anything drawn on top of a brand colour must go through `readable_on`, or a
  pale `primary_color` produces white-on-white.
- One built-in, `azure` (the desktop palette in print). `common::user_themes` in the
  tests covers the strategies it does not use. Cover artwork is data too:
  `layout.cover_background` names an A4 SVG and `slide_background` a 16:9 one in
  `data/themes/backgrounds/` (user: `themes/backgrounds/`) whose
  `{{palette_field}}` placeholders `ThemePack::resolve` fills, once per `Tone`: each
  report has a cover in its own `[palette.covers.*]`. PDF places it
  as page background (every cover strategy); DOCX rasterises it into a page-anchored picture in
  the cover's first body paragraph (never a header — Word greys headers out on
  screen) and `docx/mod.rs` flips that anchor to `behindDoc`.
- `report/preview.rs` draws the covers the desktop's Reports & IaC page shows. It uses the
  export's own words, artwork and figures, but repeats the placing: change a cover, change
  it there too.
- Figure colours are theme data as well: `bar`/`bar_track`, `[palette.series]`
  (one per service family) and `[palette.map]` (the world map, shared by the
  reports and the draw.io workbook's Regions sheet via `report::world_map`
  and `report::location_counts`). Print uses `View::Print` (the desktop's
  crop); the workbook uses `View::Globe` and places label pills with
  `diagram/callouts.rs`, a fixed candidate order with no overlap. The defaults are quiet greys.
- The PDF uses the bundled Inter and IBM Plex Mono (`data/fonts`, OFL). DOCX and PPTX
  name Arial and Courier New, because neither can embed a font.

## Labels are data

The third instance of the pattern, for wording. `data/labels/en.toml` holds
every user-facing string — report headings and columns, diagram legends, CLI
progress lines, TUI labels, the desktop's copy — typed by `src/labels/schema.rs`
(`deny_unknown_fields`, no defaults). `[branding] labels` names the set; a
partial `<config dir>/azdocs/labels/<name>.toml` is deep-merged over the
built-in. **No user-facing literal in Rust or the templates**;
name a key. `{snake_case}` placeholders are filled by `labels::fill`; plurals are `{ one, other }` tables. Exempt:
clap `///` help, MCP tool descriptions, thiserror messages, `[branding] title`/`footer`.

- `BrandingContext.labels` reaches every report emitter; diagram builders,
  the TUI and commands take it explicitly. No global in the library.
- The desktop app reads `common`, `desktop` and `gpui`. `desktop.topology.edge_kinds` must name every `EdgeKind`.
- The built-in wording must reproduce today's output byte for byte: a wording
  change is a golden change, reviewed through the snapshots.

## The sample is data

`data/sample/contoso.toml` describes a company's estate and its history;
`data/sample/services.toml` says what Azure returns for each service. `src/sample/`
renders them into an ordinary database by running the real query pack over them
offline (`src/sample/kql/`), so **a finding in the sample is always worked out, never
typed in**. The desktop app opens it when there is no database, and `azdocs sample`
writes it to a file. Full guide: [docs/development/sample-estate.md](docs/development/sample-estate.md).

- A new Azure service is an entry in each file, with Microsoft's abbreviation as its
  `prefix`. Names follow the Cloud Adoption Framework; a test checks them.
- A query using KQL the offline reader lacks fails `tests/sample_kql_test.rs`. Extend
  the reader to match Azure; do not simplify the query for it.
- `data/sample/websites/` holds Contoso's website pictures and what they are made from:
  `content.toml` (every page's words) and `page.html` (the look). Edit those, then run
  `cli/tests/sample_websites.rs` (`#[ignore]`d) to photograph them again.
- In the app `Estate::path` is `None` for the sample. Never let it photograph
  websites: the addresses are made up and may belong to someone.

## Report structure

Three printed reports, picked by `ReportKind` (`--report`): **Infrastructure** (what is
deployed and how it connects), **Findings** (what to fix, in order) and **Full** (both
behind a summary, with an appendix). `ReportDepth` (`--everything`) decides whether
tables are cut; what it adds comes from `compose/register.rs` and `compose/evidence.rs`.

- `report/insight.rs` and `report/risk.rs` work out every figure once. No wording in
  them, and an absent answer stays absent: `None` is never a pass.
- `report/compose/` decides what goes on which page, and nothing else. It makes the
  `PrintDocument` for PDF and DOCX, the `Deck` for PPTX and the first sheet of the XLSX,
  so they cannot disagree about a figure.
- `report/figure/` draws the charts, a closed set of forms, from theme colours. SVG in the
  PDF, a picture of the same in Word, shapes in PowerPoint. Excel has native charts.
- `data/reference_fields.toml` selects the settings read first and what must **never** be
  printed: secrets, scripts, provider catalogues. Labels are in `report.settings.fields`.
- Every cut is stated on the page. Do not interpret missing evidence as a passed control.
- Word must open without asking to update fields (`docx/mod.rs::settings`), so its
  contents page is links without page numbers.

Exports do not create a separate provenance JSON file; exact queries and scope
remain in SQLite, with embedded provenance views in the data-oriented formats.

**Use the shared diagram libraries.** `diagram/assets.rs` picks the graphs a report
shows and renders them using the same `page`, `layout`, `route`, `icons`, `svg` and
`png` pipeline as existing diagrams. `diagram/workbook.rs` decides the draw.io
workbook's sheets. Resources and connections get no report-specific SVG renderer,
geometry, connector router, palette, text wrapper or substitute card system. Correct
shared components and their tests when a figure fails the standards. Split complex graphs; never shrink labels to
make an inventory picture fit. Generate only the assets used by selected exports.

## Diagram detail levels

The two consumers of a diagram want opposite things, and one flag
(`page::DiagramDetail`) settles it. `Summary` — the report path
(`diagram/assets.rs` → pdf/docx/html) — aggregates resources by type into
`×N` tiles at a fixed page width, with content-driven height capped by the page budget. `Full` — the
`azdocs diagram` CLI — draws every resource on a natural 1400px-wide canvas.
Adding a consumer means picking a level, not adding a branch.

Density rungs (`comfortable`/`compact`/`dense`) are chosen once per graph from
its box count, so one resource type is never drawn at two sizes in a picture.
Chrome decays with nesting depth; fonts and leaf sizes never do.

## Desktop design

[docs/development/design.md](docs/development/design.md) is the only description of how the
desktop app looks. Read it before changing anything visible, and do not restate its
rules here or in another file: copies are how they drift.

- `desktop/gpui/assets/tokens.css` is the **only** place a colour value is written
  down. `theme.rs` parses it at start-up.
- `docs/development/design.html` is **generated** from `tokens.css` and
  `docs/marks/manifest.json` by `docs/development/tools/build_design_sheet.py`. Re-run
  the script after changing a token. It fails if the two dark blocks disagree.
- Shared parts are in `components.rs`; the glass behind the sidebar is in `glass.rs`.
- `shell/places.rs` holds the five places and their views, and `shell/find.rs` finds
  them by name. A new view joins a place.

## One program, several modes

`cli/src/main.rs` handles `app` and `capture-host` before it starts the async
runtime, because the window and the webview each need the main thread.

- **Finder and the Dock** start the same executable. `Info.plist` sets
  `AZDOCS_LAUNCH=app` through `LSEnvironment`; `main` reads and clears it first.
  Children must not inherit it.
- **MCP stdout is JSON-RPC and nothing else.** Export commands print progress, so
  the MCP export tools run this program as a child and return what it prints. Never
  `println!` in `cli/src/mcp/`.
- **The MCP server never reaches Azure, the secret store or a delete.** An assistant
  can be steered by text in the estate it reads. Adding a tool that acts is a product
  decision (see PRODUCT.md), not a convenience.
- **Updates** are the desktop app's only. `src/update.rs` finds, checks and installs a
  release; `desktop/gpui/src/updates.rs` holds where that has got to. It finds files by
  the names `release.yml` gives them, so a renamed disk image or checksum stops updates
  for everyone already on an older version. Never loosen a check in `check_app`.
- **Website capture** is `azdocs capture-host`, started by the window. Keep
  `desktop/capture` free of azdocs types, so it can be type-checked for other
  systems on its own.
- Windows: `azdocs.exe` is a console program, so the Start menu opens
  `azdocs-launcher.exe`, which starts it without a console.
- Never change the bundle identifier `dev.azdocs.desktop` or the MSI upgrade code:
  they are how a new version finds the old one.

## Desktop maps

`src/topology/` builds the relationship graphs; the app lays them out and draws
them. The invariant, enforced by unit tests over a synthetic 1,000-resource estate:
**drawn + folded + aggregated == total, never a silent cap**. NICs/disks fold into
their VM and child types into their ARM parent; unlinked resources aggregate into
×N shelf tiles; at estate level groups with no cross-group edge share one ×N tile
per subscription; other groups' neighbours appear as ghost "external" stubs;
anything a filter hides is counted in `counts.hidden_by_filter`. Edge kinds map to
filter families via the exhaustive `kind_class` match — a new `EdgeKind` forces a
classification. Subnets are not resource rows, so `topology/endpoints.rs` collapses
subnet-ended edges onto the owning VNet.

**Group membership is the library's too.** `src/topology/groups.rs` decides which
resource group a resource belongs to, including making up a group when the snapshot
has no row for one, and names a group-less resource with the
`common.subscription_scope` label. Never decide it again in the app.

**So is the governance analysis.** `src/report/governance.rs` owns the tag
thresholds *and* the analysis applying them. It reads the stored
`missing_required_tags` findings, not today's `required_tags`, so a snapshot always
describes the estate as it was audited. Surfaces draw its **verdicts** (`healthy`,
`flagged`), never the raw thresholds.

Read `docs/development/desktop-relationships.md` before changing how a map is laid
out or drawn: orthogonal connectors on boundary ports, one port per link per end
ordered by the opposite endpoint, connection-aware rails, and a first view without
the unconnected shelf.

## Testing layout

- `tests/common/mod.rs` — canonical fixture estate (2 subs, peered VNets,
  VM+NIC+PIP, findings, private endpoint). Extend it when adding features so
  goldens exercise them.
- `tests/arg_client_test.rs` — wiremock (token, pagination, 429/5xx).
- `tests/report_golden_test.rs`, `tests/diagram_golden_test.rs` — insta
  goldens + drawio structural re-parse (unique ids, resolving refs).
- `tests/report_pdf_test.rs` / `report_docx_test.rs` — no snapshots: the PDF is
  checked by compiling every theme with zero Typst warnings, extracting text
  with lopdf and re-rendering for byte equality; the DOCX by unzipping and
  matching the OOXML parts. Both assert themes differ in *layout*, not just
  colour.
- `tests/report_slides_test.rs` and `report_covers_test.rs` — the decks' OOXML parts, and
  the covers the desktop shows. Open a changed DOCX, PPTX or XLSX in Office as well: a
  file can be valid and still look wrong there.
- `tests/report_preview.rs` — `#[ignore]`d; writes every theme in every format
  to `output/preview/<theme>/` for eyeballing:
  `cargo test --test report_preview -- --ignored --nocapture`.
- `tests/sample_estate_test.rs` — Contoso as a customer would read it. The desktop app's
  tests use a small fixture instead, so editing Contoso does not break them.
- `tests/tui_test.rs` — ratatui `TestBackend` buffers; `tui::App` is a pure
  state machine, test it via `handle_key` sequences.
- Extractor/audit unit tests live next to the code with adversarial JSON.
- `cli/tests/` runs the real program: `mcp.rs` speaks JSON-RPC to it, `capture.rs`
  (`#[ignore]`d, needs a graphical session) photographs a local website.

## Crate gotchas (already fought, don't refight)

- reqwest 0.13: TLS feature is `rustls` (not `rustls-tls`).
- comfy-table 8: `load_style`, not `load_preset`.
- ratatui 0.30: `ratatui::init()`/`restore()`, crossterm at
  `ratatui::crossterm`, `TestBackend` in `ratatui::backend`.
- serde_json `preserve_order` feature is load-bearing (column order).
- rusqlite stays `bundled`; Excel sheet names are case-insensitive/31-char
  (category sheets are suffixed `" queries"` for this reason).
- typst/typst-layout/typst-pdf/typst-assets are pinned to the same minor (0.15); the World
  impl in `report/pdf.rs` derives today()/timestamps and the document id from
  the snapshot so PDF bytes stay deterministic within a process for a fixed
  snapshot, theme and font files. Across processes typst-pdf orders font and
  image objects from `HashMap`s, so bytes can differ while content does not;
  do not promise cross-process PDF byte identity.
- docx-rs numbers hyperlinks, pictures, bookmarks and paragraphs from
  process-global counters: a second render in one process gets higher ids.
  `report/docx/mod.rs` sorts the relationship part so separate processes
  produce identical bytes; in-process tests compare modulo those numbers.
  Bundled fallback faces live in `data/fonts`; typst-assets' two families stay loaded
  behind it purely as a glyph fallback, and font-book insertion order is
  load-bearing.
- resvg and usvg are lockstep-released — always bump them together.
- drawio's **id scheme** is frozen: single-sheet cells stay bare n{i}/e{i} with
  sheet id `azdocs-0`, workbook sheets prefix ids `s{i}-`. Geometry is not —
  any layout change moves every `<mxGeometry>`, and that is reviewed through
  the goldens rather than forbidden.

- gpui-kit is pinned exactly and brings the GPUI it was made for. Windows open
  asynchronously: `open_window` returns a `Task`, and dropping it cancels the window.
- GPUI background work runs on system threads with about 512 KB of stack on macOS;
  overflowing one ends the app. Wrap anything that loads labels or a snapshot, or
  writes a report, in `work::deep`. Ordinary tests miss this: their threads have 2 MB.
- `data/fonts-pdf` is apart from `data/fonts` because font-book insertion order
  matters and everything in `data/fonts` is loaded.

## The website

azdocs.cloud is a separate repository, `azdocs-cloud`. Its Contoso pictures, reports and
downloads are exported and photographed on a Mac and uploaded from there; GitHub only
builds the site, because its Macs have no Retina screen. After a release, follow
[releasing](docs/development/releasing.md#publish-the-website).

## Paths & outputs

- Config/db live in platform dirs (`directories::ProjectDirs` — on macOS
  `~/Library/Application Support/azdocs/`); overridable with `--config`/`--db`.
- All exports default under `./output/` (gitignored). `azdocs.toml` uses native secret references or explicit environment references;
  legacy files and protected migration backups may contain plaintext secrets.
  Local configs, backups and `azdocs.db` must never be committed.
- User query overrides: `<config dir>/azdocs/queries.d/*.toml`, merged over
  built-ins by name; user themes: `<config dir>/azdocs/themes/*.toml`, merged
  by file stem.

## Style

- thiserror enums per layer (`error.rs`); `anyhow` only at the CLI boundary.
- No `unwrap`/`expect` outside tests (except statically-infallible cases with
  a message saying why).
- Comments explain *why*/constraints only; tests are named
  `unit_does_x_when_y` with one behaviour per test.
