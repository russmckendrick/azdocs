# Desktop design language

Estate Atlas combines a navy navigation frame with workspaces for inspecting
Azure inventory, diagrams and audit evidence. The isometric overview
summarises the snapshot. Explore uses Azure service icons, VNet and subnet
boundaries and routed connections to show the actual resource relationships.

The palette applies to the desktop app. PDF and DOCX use the selected
document theme. The [design sheet](design.html) is generated from
[styles.css](../../desktop/src/styles.css) and the marks manifest by
[build_design_sheet.py](tools/build_design_sheet.py).

## Frame

### Navigation frame

The navy toolbar keeps the azdocs mark beside the current workspace
name and a downward chevron. The wordmark folds away at compact widths.
On macOS the frame leaves room for the window controls.

[WorkspaceSwitcher](../../desktop/src/components/WorkspaceSwitcher.tsx)
groups destinations under Browse and Review. The search field accepts
workspace names and short descriptions. Names take priority. A quiet
selection fill and a check identify the current workspace. The return
symbol marks the first search match. A pinned sidebar uses the same
destinations and order. Overview keeps the full width for the atlas.

### Command bar

The central search field looks up stored resources. Tenant selection,
snapshot selection and Settings stay on the right. Opening a database,
collecting a snapshot and viewing keyboard shortcuts are available in the
switcher footer. The status bar identifies the local database and reports
snapshot and selection state.

## Modes

New installations default to Dark. Settings also offers Light and System.
An explicit choice sets `data-theme` on the document root. System follows
`prefers-color-scheme`. The choice persists under `azdocs-theme`. The
navigation frame stays navy in both themes. The atlas canvas, isometric
grid, island labels, group directory, detail dialogs and snapshot charts
follow the workspace theme. Workspace accents distinguish routes while row selections,
severity and graph colours keep their meaning across the app. Both dark
token blocks in the stylesheet must agree.

## Tokens

Values belong to `styles.css`; the generated [design sheet](design.html)
shows the light and dark swatches.

| Token | Role |
|---|---|
| `--az-canvas` | workspace ground — never pure white; `--az-canvas-glow` is the barely-there cool wash near the header |
| `--az-surface-1` … `-3` | cards and the command bar; raised controls; evidence blocks, tracks and chips |
| `--az-hover` / `--az-selected` | rows under the pointer; the selected row, tab, tree node or control |
| `--az-text-primary` / `-secondary` / `-muted` | headings, values and running text; supporting copy, icons and captions; placeholders and micro metadata |
| `--az-border` / `-subtle` / `-strong` | card and control boundaries; row separators; hover and focus boundaries |
| `--az-primary` (`-hover`, `-active`, `-soft`) | blue or cyan for links, selected navigation, series and focus |
| `--az-primary-fill` (`-hover`, `-active`) + `--az-on-primary` | filled buttons and their contrasting text |
| `--az-success` / `-warning` / `-danger` / `-info` / `-neutral` | signals, always paired with a word or icon |
| `--severity-high` … `-info` | the severity set, aliased onto the signals |
| `--az-resource` / `-governance` / `-relationship` | supporting accents: KPI tints for resources, tags and stored connections |
| `--az-sidebar` (`-elevated`, `-hover`, `-selected`, `-text`, `-text-strong`, `-muted`, `-border`, `-badge`, `-focus`) | the navigation frame |
| `--cat-*`, `--kind-*` | the category chart set and relationship kind classes |
| `--graph-*`, `--chart-*`, `--map-land` | the topology plate, chart grid and axis text, the understated map land |
| `--space-*`, `--r-*`, `--control-h*`, `--motion`, `--ease` | the 4px spacing scale in rem, radii, control heights, motion |

### Category / chart set

Fixed order, never cycled — the top slots of the app's Rust
`category_color()` set. Charts fold the tail into *Other*; type dots
elsewhere may use the full set. Check both mode palettes against their
surfaces and with colour-vision deficiency simulation when changing them;
labels must retain the meaning without colour. Only the storage slot changes
in dark. Relationship kind classes (`--kind-network` green, `structure`
blue, `data` violet, `identity` orange-red, `monitoring` amber) map onto the
same set.

### Severity

High = danger, medium = warning, low = info, info = neutral. Always
combine icon, colour and the word or count; the severity counts also exist
in text outside every chart. Rows referenced by open findings carry a
dagger (†) in every table.

## Type

Inter Variable is bundled from `@fontsource-variable/inter` and is the whole
interface face; machine values (ARM ids, subscription ids, hashes, raw
values) use the platform monospace stack with IBM Plex Mono served from
`data/fonts/` as the cross-platform fallback. The PDF keeps its own faces
(see [Fonts](themes.md#fonts)); IBM Plex Serif stays vendored in
`desktop/src/assets/fonts/` only because `src/report/pdf.rs` embeds it.

| Role | Size | Weight | Line height |
|---|---:|---:|---:|
| Page title | 24px | 650 | 1.2 |
| Section heading | 16px | 650 | 1.35 |
| Card heading | 14px | 600 | 1.3 |
| KPI value | 26px | 650 | 1.15, tabular numerals |
| Body | 13px | 400 | 1.4 |
| UI control | 12px | 500 | 1.4 |
| Secondary | 11px | 400 | 1.4 |
| Label | 11px | 600 | tracked `0.08em` caps |
| Mono | 11px | 400 | ARM ids, tags, deltas, query names |

The base scale uses 13px at 100%. The user can scale text and spacing
together up to 150% with the application zoom shortcuts. Graph geometry
uses canvas coordinates and has its own zoom controls.

## Structure

- **Spacing** uses a 4px base: `4 · 8 · 12 · 16 · 20 · 24 · 32 · 40 · 48`
  (`--space-1` … `--space-12`). Avoid arbitrary values unless a native
  control dictates them.
- **Radii**: 5px badges and chips, 7px inputs, buttons and dropdowns, 8px
  menus, 10px cards, 12px large panels, 14px dialogs. Pills only for true
  statuses, filters and tags.
- **Depth**: cards sit only slightly above the canvas — surface-1, one
  `--az-border` hairline, a 10px radius and a whisper of shadow in light
  (`--az-shadow-card`), none in dark. Menus and dialogs use
  `--az-shadow-pop`. Rules are 1px hairlines; there are no heavy ink rules.
- **Controls** are 32px tall by default (28px compact, 36px prominent), with
  a 7px radius, one hairline and 12–14px text. Dropdown menus use an 8px
  radius, 6px internal padding and 32–36px rows.
- **Motion** is subtle: 120–180ms with `cubic-bezier(.2,.8,.2,1)`, for
  panel opening, hover states, navigation selection, topology zoom and menu
  appearance. KPI values and charts are never animated on page entry; they
  ease only when their data changes. Reduced motion removes the animations.
- **Focus** is `2px solid` Azure blue with a 2px offset (`#2997ff` on the
  navy frame), never only a background change.

### One surface per route

The toolbar identifies the current workspace. Keep its page heading
available to screen readers and start the visible workspace with controls
or data. The panes meet at hairline dividers and scroll independently.

| Screen | Primary UI |
|---|---|
| Overview | Estate Atlas with optional snapshot details |
| Estate | Resources tab: subscription tree beside a resource table, whose columns follow one type's query when filtered to that type; Query results tab: category rail beside a query table |
| Explore | relationship canvas with a searchable group directory |
| Regions | rotatable globe and flat world map with a searchable directory, selected region details and a filtered link into Estate |
| Findings | severity ring, category filters, searchable list and evidence inspector |
| Governance | coverage ring and meters, searchable resource tags and recorded audit gaps |
| Changes | snapshot ledger and history chart, searchable comparison and related findings |
| Exports | deliverable picker, style and scope controls and a live export summary |
| Resource record | linear evidence sheet with compact header facts |

Estate keeps its hierarchy rail because scope is part of browsing; the rail
is part of the workspace (no borders — indentation carries the hierarchy,
counts align right), not a second application sidebar. A resource opens as a
dedicated evidence sheet: all stored properties, SKU, identity, tags,
findings, edge properties, ARM identifiers and provenance rendered without
tabs or truncation, through a shape-driven evidence renderer that presents
scalar and nested fields as compact property rows and collections as real
tables. Location, kind, finding, relationship and tag summaries occupy
compact header badges. Finding evidence sits alongside the list in wide windows and opens on demand in a narrow window.
Relationships navigate directly from groups to group maps and from resources
to their records; Back restores the preceding record or graph scope, while
breadcrumbs navigate the estate/group/resource hierarchy. Large collections
use labelled selectors and honest progressive batches; lists and tables own
their scroll area.

## Components

[Workspace controls](../../desktop/src/components/workspace-controls.tsx)
provide a search field that returns focus when cleared and segmented
controls. A page switch uses `aria-current`, while a layer, projection or
theme choice uses `aria-pressed`. Both use the same selected fill.

[ReviewRing](../../desktop/src/components/ReviewRing.tsx) draws the severity
mix on Overview and Findings and the tag coverage split on Governance.
The text in the centre uses the supplied total or stored percentage.
Filtering updates the arcs without animating the number. Findings counts
reflect the incoming selection, search and category before the local
severity filter applies.

[MetricStrip](../../desktop/src/components/MetricStrip.tsx) pairs each
change count with a reversible filter. Selecting a count leaves findings
and relationships visible. [HistoryChart](../../desktop/src/components/HistoryChart.tsx)
opens snapshot details on Overview and loads the selected snapshot in
Changes, where the ledger already lists individual captures.

[DetailDialog](../../desktop/src/components/DetailDialog.tsx) gives the
group directory and snapshot evidence the same heading, keyboard handling,
backdrop dismissal and focus behaviour. Hovering an atlas island and
focusing its label both highlight the corresponding group. Reduced motion
keeps the highlight and skips movement.

- **Buttons** come in three levels: primary (high contrast fill and label,
  one per surface, so nothing competes with *Collect snapshot*), secondary
  (bordered neutral, e.g. *Open data*) and tertiary (text with an arrow, e.g.
  *View inventory →*).
- **Tables** are clean and flat: 12px semibold muted headers, 48–56px rows,
  `--az-hover` under the pointer, `--az-selected` when selected, and never a
  rounded rectangle per row. The resource name cell stacks the Azure icon
  (20px), the name and the human-readable type; the raw Microsoft type
  appears on the record. The **Signals** column surfaces concrete counts
  (findings, relationships) with tooltips, or the subdued word *Quiet*.
- **Filters** occupy a dedicated row above a dataset as 36px selects; a
  *Clear filters* text action appears only once something is applied.
- **Search results** are a command palette: 8px radius, a tracked group
  heading, 36px rows, the active row in `--az-selected`.
- **Tag chips** are mono on `--az-surface-3` with a 5px radius; a missing
  required tag is a dashed danger outline. Header badges (location, kind,
  counts) share the 5px badge radius.
- **Evidence blocks** (stored JSON, ARM ids) are mono on `--az-surface-3`
  with a subtle hairline — never a dark backplate in light mode.
- **Tooltips** (native `title`, and the topology ribbon's own) cover
  truncated names, icon-only buttons, relationship types, chart points, Azure
  types and signal counts; essential information never lives only there.
- **Loading** uses skeletons that sketch the dashboard; **collection** shows
  real activity — stage, query progress, rows, failures and the latest query
  — in the collection dialog. **Empty** and **error** states stay technical:
  what happened, what was affected and whether the collected data remains
  usable, with no illustrations.

### Azure iconography

Official resource icons identify Azure entities everywhere in the workspace
and are never overpowering: 20px in table rows, 22px in cards and KPI
containers, 22–28px on the topology canvas, 32px on a record's header. UI
controls use Lucide outline icons; Fluent, Font Awesome, emoji and custom
cartoon icons are not mixed into the same context.

## Overview dashboard

The atlas has three layers for resource counts, findings and tag coverage.
The scene draws up to three islands with at most ten blocks each. Up to
three groups appear individually. Larger sets spanning two or three
subscriptions use one island per subscription. Other sets group by highest
recorded severity. The legend explains aggregation. Use the searchable
directory to inspect any group, including groups with no resources.
The scene and Estate tree read membership from the same snapshot summaries.

**Snapshot details** reveals the regional map, severity breakdown, resource
types, history, tag coverage, collection coverage, changes and priority
checks. The directory renders 40 results per page. Estate pages tree branches
in batches of 60 and loads resource rows progressively. Explore and Exports search the full eligible set before paging.

The subscription selector scopes current resource counts, findings, types,
regions and tag coverage. Relationship counts include connections touching
either endpoint in that scope. Findings without a resource remain estate-level
and cannot be assigned to a selected subscription. The following measures
explicitly retain whole-snapshot scope across all collected subscriptions:

- **Resource history** includes the same tenant's stored snapshots up to the
  selected snapshot, within 30 days, 90 days or all time. Running collections
  are excluded. Partial and failed collections stay visible as labelled gaps;
  neither the line nor its area fill connects across them. Only completed
  totals set the padded, automatically scaled axis. Ticks are distinct full
  localised integers, never rounded compact labels, and the left margin grows
  with their width. The scale need not start at zero; the visible axis and
  scope note make that clear. Collection scope may vary between snapshots.
- **Collection coverage** counts successful query runs against attempted runs
  by category. It measures collection evidence, not compliance.
- **Changes** use the stored comparison only when both snapshots are complete
  and belong to the same tenant. Additions, removals and property changes keep
  their separate counts; missing comparison evidence has an explicit empty state.

Tag coverage means resources with any tag. Required-tag compliance belongs in
Governance. Rust-provided percentages and governance verdicts remain
authoritative; the dashboard does not define thresholds or reround verdicts.

Atlas metrics, chart values, snapshot points and priority checks open a focused
native `dialog` (14px radius, `--az-shadow-pop`, a navy scrim). Its heading
names the selection and scope, the body shows matching stored records in
progressive batches, and the footer links to the exact result filters or
selected snapshot. Resource and relationship rows provide direct record or
neighbourhood navigation. The dialog has a labelled close button, native
focus containment, Escape and backdrop dismissal, and a scrolling body that
leaves the header and actions accessible. Result pages show the originating
selection, a return action and a clear-filter control.

Reduced motion skips optional movement and applies changes directly.

The implementation is in
[`EstateAtlas.tsx`](../../desktop/src/components/EstateAtlas.tsx),
[`atlas-model.ts`](../../desktop/src/components/atlas-model.ts),
[`OverviewView.tsx`](../../desktop/src/components/OverviewView.tsx),
[`DashboardModal.tsx`](../../desktop/src/components/DashboardModal.tsx),
[`dashboard-model.ts`](../../desktop/src/components/dashboard-model.ts) and
[`dashboard-motion.ts`](../../desktop/src/components/dashboard-motion.ts).
Result navigation follows
[`navigation-state.ts`](../../desktop/src/navigation-state.ts); all wording
continues to come from the typed [labels](labels.md).

The locations map shares the Regions view's shaded land, subtle geographic
grid and neutral water surface through `WorldMapBackdrop`; small uniform
Azure-blue markers retain their pulse and a fine persistent ring. It remains
a static overview with clickable markers and never becomes a heat map. The outline is Natural Earth's
1:110m land layer (public domain), simplified to about three thousand points
by `desktop/scripts/build-land-outline.mjs` into the generated
[`land-outline.ts`](../../desktop/src/components/land-outline.ts) and projected
at render time with the Natural Earth I projection in
[`world-map.ts`](../../desktop/src/components/world-map.ts). Region
coordinates come from `data/azure_regions.toml`, generated with the display
names by `cargo run --example update_azure_locations` from Microsoft's Azure
regions list and datacenter map (see
[Azure metadata](../development/azure-metadata.md)); they reach the desktop as
`azureMetadata.regions`. A region without coordinates is still counted in the
list beneath the map, and every marker has a tooltip, an accessible name and
opens the same detail dialog as the list. *Browse all regions* opens the
Regions page rather than a dialog listing every resource.

### Regions

The searchable directory, globe and inspector share a selection. The
directory ranks regions by resource count, separates unmapped locations
and lists the rest of the Azure catalogue alphabetically. The inspector
shows the selected region’s Azure metadata and resource mix. Both side
panels can collapse into drawers to preserve space on narrow windows.

The globe projects the bundled coastline with D3’s orthographic projection
and hides pins behind the horizon. The flat view uses Overview’s Natural
Earth projection. Both work offline. Moving the camera projects the pins
again while keeping labels and markers at a fixed size. The crosshair
returns to the selected region and reset restores the initial zoom.
Motion preferences apply to changes of viewpoint.

Pins stay on their published coordinates. Regions in use have solid markers
and count labels with leader lines. Other regions have hollow markers.
Labels move into free space around pins, giving the selection priority.
Where labels cannot fit, all regions remain available in the directory.
Pointer selection resolves the nearest marker centre within 12px, so
neighbours such as London and Cardiff remain selectable. Markers also
support keyboard activation.

### Query evidence disclosures

Query results keeps operational summaries and each query's recorded provenance in
native disclosures, collapsed until requested. Rust owns the summary analysis
and labelled wording; the frontend renders the supplied statuses, notes,
columns and cells. Evidence semantics, source limits and historical provenance
are documented in [Operational and access evidence](operational-evidence.md).

Expanded disclosures contain bounded scrolling panels (320px maximum height).
Long source URLs, query hashes and saved KQL wrap within the available width;
KQL retains its line breaks and mono face. The query record is keyboard
focusable and scrolls, and the outer workspace also scrolls when disclosures
exceed a short window. Preserve the raw table's minimum viewport (160px) so
opening provenance cannot collapse the ledger or make its footer unreachable.
These behaviours live in
[`InventoryView.tsx`](../../desktop/src/components/InventoryView.tsx) and the
inventory rules in [`styles.css`](../../desktop/src/styles.css).

### Map workspace

Explore pairs a collapsible, searchable navigator with a full-height
diagram. Search works across the snapshot before paging groups, resources
and connections. The group tree shows Azure service icons and the selected
group's members. Connections lists the logical connectors in the active
diagram. Selecting one frames its endpoints and isolates the path. Narrow
windows use a drawer to preserve the diagram width.

The diagram places large Azure icons above resource names. A blue outline
encloses the virtual network and a dashed boundary identifies the subnet.
Breadcrumbs keep subscription and group context above the diagram. A
floating toolbar provides focus, Fit all, zoom, path motion, lane reset and
help. The footer accounts for members, folds, aggregates and filter effects.

The initial camera shows a readable connected core rather than
indiscriminately fitting every secondary region. Estate entry also includes
collapsed subscription orientation bars; group entry includes connected
resources and external context but excludes the unconnected shelf;
neighbourhood entry includes the subject and its one-hop peers. Each scope
settles inward from a slightly wider opening frame. Fit all is always
available. Camera bounds adapt to graph level, target density, and viewport
size so sparse maps use the canvas instead of remaining artificially capped
below 1:1. Group and resource drill actions use Cytoscape's native viewport
animation for spatial continuity; reduced-motion mode applies the destination
camera immediately.

Estate layouts use responsive subscription grids plus compact collapsed lanes.
Group layouts prioritise contained and connected resources, place external
neighbours on boundary rails, and keep resources without drawn relationships
in a lower secondary region. Neighbourhood layouts centre the selected resource
with inbound relationships left, outbound right, and second hops in stable
outer columns. The group field labels its external context, connected-service
rail, and unconnected shelf, while connection-aware ordering keeps related
services aligned with the network core. Semantic zoom removes secondary copy
before primary labels and finally uses icon/count overview tiles; it never
scales text below 11px.

Keyboard focus, pointer hover, and the selected neighbourhood subject trace an
incident route in that priority order. Active connectors use deterministic
orthogonal channels and boundary anchor slots; unrelated graph content recedes
without disappearing. Every logical link owns an invisible source and target
port on the real node or compound-frame boundary. Ports on the same side are
ordered by the opposite endpoint's spatial position, clamped clear of corners,
and separated before Cytoscape draws the round-taxi route. This is what keeps
shared endpoints from collapsing into one trunk; direct logical-node edges are
not an acceptable fallback.

The paint stack is field → idle links → active links → relationship labels →
node labels and controls. Relationship text belongs to the active trace and is
a DOM overlay above every connector rather than Cytoscape edge paint. Opaque
token-backed plates sit beside the remote endpoint, use stable slots when
several links share it, avoid node and label obstacles, and resynchronise
through pan, zoom, drag, resize, and camera animation. Synthetic port ids never
participate in trace, counts, camera targets, navigation, or accessible
summaries. The independently announced route summary remains available to
assistive technology. Hidden windows, the pause control, and reduced-motion
preferences stop connector motion. The complete engineering and regression
contract is [Desktop map](../development/desktop-relationships.md).

One click and Enter share the same primary activation model: a group opens its
group map and a resource opens its resource record. A separate, visible
relationship-count action opens that resource's neighbourhood, with **R** as
its roving-keyboard shortcut. The resource record repeats that action as
**Explore N relationships**. Temporal Back restores the exact preceding record
or relationship scope; hierarchical breadcrumbs provide direct estate and
group exits. Aggregate tiles expand in place to list their members; there is no
topology drawer or double-click navigation. Graph labels form one roving Tab
stop with spatial arrow-key movement. The bottom rail says "N relationships
drawn as N connectors", because those are distinct measures and the sentence
says how they relate, and contains the relationship-kind legend (collapsed
behind a labelled control at compact widths). Failed refreshes retain and mark
the last successful graph as stale, with Retry and Revert actions and an
`aria-live` announcement.

## Settings layout

Settings uses the Changes split, not cards: a ruled tenant ledger beside the
editor, separated by a vertical hairline. Top-level areas are Tenants, Shared
defaults and Application, in the shared `view-tabs` control that Estate uses. Selected tabs and tenants use the
`--az-selected` fill; inputs use surface-1 so they stay distinct from the
canvas without becoming heavy in dark mode. Tenant Connection, Collection &
audit and Report branding are separate panels; selecting a tenant here changes
the editor, while the command bar's selector changes the active estate.
Identity and credentials share columns when the tenant editor has at least
720px of width and stack below that. At a window width of 760px or less, the
tenant list moves above the editor. Advanced typography and document geometry
stay expandable. Fields carry explicit labels and inherited or overridden
states; validation identifies invalid fields. All control text remains at
least 11px.

The form owns vertical scrolling inside the app workspace. Save/Discard lives
outside that scroll container so neither viewport height nor long branding
forms can hide it. Changing area, panel or tenant resets the form to its top.
Connection test progress and results use a native `dialog` with the shared
modal treatment. Application's System, Light and Dark labels are centred in
equal-width buttons within a compact, content-sized control; the selected
choice uses the quiet selected fill and exposes its pressed state.

The implementation is in
[`SettingsView.tsx`](../../desktop/src/components/SettingsView.tsx) and
[`SettingsConnectionDialog.tsx`](../../desktop/src/components/SettingsConnectionDialog.tsx).

## Accessibility

The target is WCAG 2.2 AA: body text at or above 4.5:1, large text at or
above 3:1, a visible focus state on every control, findings never conveyed
by colour alone, a text or tooltip equivalent for every chart, labelled
icon-only actions and targets of at least 32×32px. The one knowing
exception is the primary button: the specified Azure blue under a white
13px label measures about 4.3:1, marginally under AA; darken
`--az-primary-fill` to the hover shade if that ever needs to be strict.
