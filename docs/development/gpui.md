# GPUI comparison app

[Development](README.md) · [Desktop explorer](../usage/desktop.md) · [Map layout](desktop-relationships.md) · [Native app review](gpui-review.md)

The native GPUI client lives in [desktop/gpui](../../desktop/gpui/). It has its own
Cargo workspace, lockfile, build directory and macOS bundle identifier. The
existing Tauri app remains the release target. Both apps can run side by side.

## Run locally

Use the [source build prerequisites](../usage/installation.md). From the repository root
choose the illustrative Contoso workspace or pass a SQLite database.

```sh
cargo run --locked --manifest-path desktop/gpui/Cargo.toml
cargo run --locked --manifest-path desktop/gpui/Cargo.toml -- /path/to/azdocs.db
```

On macOS, build a local development bundle including the website capture host.

```sh
sh desktop/gpui/bundle-macos.sh
open "desktop/gpui/target/debug/azdocs GPUI.app"
```

Relaunch after rebuilding. For the [Tauri comparison](../usage/desktop.md#run-from-a-source-checkout)
start the original app with `pnpm run tauri dev` in `desktop/`. The browser
preview and GPUI use the same illustrative estate. To compare a real snapshot,
open the same database and check both the tenant and the date.

## Navigate

Open a snapshot to start on **Dashboard**. The shell uses a single 44 px
dark-navy title bar paired with a collapsible dark-navy left sidebar
(toggleable from the title bar and automatically tucked away on narrow
windows). The sidebar groups every workspace in one place: **Dashboard** at
the top, **Browse** (**Resources**, **Connections**, **Regions**,
**Collected data**), **Review** (**Findings**, **Tags**, **Changes**) with
live count pills, and **Open data** / **Collect snapshot** actions in the
footer.

Select a total, severity or resource type on the Dashboard to open the
matching records. Select the query count to review collection coverage.
**Findings** opens on the highest-severity occurrence. **Changes** compares
the open snapshot with an earlier snapshot of the same tenant. The number
beside Changes counts changed, added and removed resources. Findings and
relationships have separate lists.

Select the tenant in the title bar to switch tenants, open a database, start
a collection or jump to tenant and website settings. Use the date to switch
snapshots. **Resource tree** (when in Resources or Connections),
**Find**, **Export** and **Settings** live on the right of the title bar;
sheet views (**Export** and **Settings**) and deep jumps show a return
button beside them that restores your previous view.

Use Command on macOS or Control on other platforms. **Settings → Keyboard
shortcuts** lists the workspace keys.

| Key | Action |
|---|---|
| J | Search workspaces or start a data task |
| K | Find a resource anywhere in this snapshot |
| O | Choose a database |
| [ or ] | Go back or forward |
| N or W | Open a new window or close this window |
| A or C in the resource table | Select all filtered rows or copy the selection |
| 1 through 4 | Dashboard, List, Connections, Regions |
| 5 through 8 | Findings, Tags, Changes, Export |
| 9 | Collected data |
| Comma | Settings |

The dashboard plots resource and finding counts in independently scaled
series for up to 24 complete snapshots of the same tenant, ending at or
before the open snapshot. Each point represents a collection. Scope can vary
between collections. With fewer than two complete snapshots the regional map
takes that space. Without an earlier snapshot, the five most common resource
types appear beside tag coverage and the three largest groups.

The search box on each list filters that list. The count bars in Findings,
List, Tags and Changes update with the search and scope. Select a bar to
narrow the list. The other bars keep their counts so you can switch
directly between filters. A resource can be both connected and untagged.

**Find** opens a floating command palette over the current workspace with
Up/Down/Enter keyboard selection. Escape cancels it without changing your
selection or filters. Select a result to inspect it, or show all matches in
the resource table.

In **Resources** (List), open **Filters** to narrow the register by type,
location or tags. Closing the controls keeps the filters active.
**Clear filters** keeps the current subscription or group. Use the right
panel button to open the breakdown. **Resource tree** in the title bar opens
the hierarchy on demand. The list and map share the tree’s search, scroll
position, expanded branches and selection.

Choose a subscription or resource group by name to select it. Use its
chevron to expand or collapse the branch, or click the heading on the
map. Several groups can stay open together. Expanded groups use a
widescreen layout — subnets pack side by side inside virtual networks,
standalone services flow across 2–5 columns, collapsed sibling groups stack
beside expanded ones, and resource labels wrap up to two lines — while
cross-group connectors route orthogonally around intervening group boxes
instead of cutting across them. A cross-group link ends on the neighbouring
group until you expand it, then follows the resource inside. **Connected
only** hides groups without cross-group links and the isolated resources in
the remaining groups.

Select a resource to see details below the map. A folded disk or network
interface highlights its host while the panel identifies the selected
attachment. Follow a peer in the panel, use the branch button for a one-
or two-hop neighbourhood, toggle **Details** for an in-place slide-in
resource inspector beside the map, or choose **Inspect resource** to open
the full record in **List**. Switch to **Connections** to see its neighbours.
Resource filters narrow the list while the map keeps the surrounding
network visible. Canvas nodes show hover tooltips and severity-coloured
finding badges; legend family filters narrow both the canvas and the
**Connections** sidebar list.

Select a connector or use **Connections** to trace it. Arrow keys move
between nodes, Enter opens the record, R follows relationships and 0
refits the core. Back restores the previous map and camera.
Use **View options** (anchored at the top right) for the minimap, path
motion and shortcut help. The appearance pane offers reduced motion for the
session. Theme choice is stored separately in `gpui-theme` beside the
default azdocs configuration.

## Follow an investigation

Select a finding to read its structured evidence. **Raw JSON** expands
the original detail. Switch to **Connections** and choose **Show on map**.
Back returns to the same finding, filters and inspector tab. Select
**Details** to review the resource, copy fields, open the resource directly
in the Azure Portal (tenant-scoped `#@<tenant>/resource<arm-id>` link, also
available for scoped subscriptions and resource groups in the breakdown
inspector) or follow another finding.

Group by check to see repeated checks and the number of distinct affected
resources. Group by resource to review its occurrences together. Choose
**Select** to mark findings for copying IDs or exporting CSV. Moving the
preview with the arrow keys leaves that selection alone.

The arrows beside the switcher and the mouse navigation buttons move
between visits, including changes of map scope.
The clock menu jumps back several visits. Each window remembers up to 40
visits, including table selections and filters, the network trace and camera,
and the Regions projection and zoom. A successful change of database or
snapshot clears that window’s trail.

Use the window button beside the date to choose a snapshot in another
window. **Window → New window** opens the current snapshot in the same
workspace with independent navigation and selections. Drag the windows
side by side. Each title identifies the tenant and date. Appearance is shared.

Drag a divider in the Inventory heading to resize adjacent columns.
Double-click a divider to reset that layout. Shift-click or Shift with
the arrow keys extends a range. Command-click on macOS or Control-click
elsewhere toggles individual rows. **Copy rows** includes column names,
group, location, finding and relationship counts, and the display ID in
tab-separated form. Only visible matches are copied, in the current sort order.

In **Collected data**, open the operational summaries or inspect a stored row.
Use the category button to search for a category or query.
When the recorded join field resolves to a resource, open its record and
expand the collected evidence. The provenance control shows the recorded
source when available. Escape closes provenance first, then row details.
A missing or failed query cannot establish a pass.

## Background jobs

Collection, website capture and export progress stay visible across
workspace changes. Cancellation of collection and capture waits for the
worker to acknowledge the request. Export files finish writing before
the window can close. GPUI allows one active writer across its windows.
This guard covers this app process only. Closing another idle window
leaves the active job alone.

**Settings → Appearance** controls per-window notifications.
Open **Settings → Diagnostics** to revisit a job.
The window keeps the last 12 results, including links to collected snapshots
and exported files. The macOS development bundle needs notification permission
for native delivery. Notifications omit paths, tenant names and result data.

## Compare the workspaces

Use the same tenant and snapshot in both clients. These interactions work
with the illustrative workspace.

- Open **Dashboard**. Inspect a priority finding, select a severity
  or compare added, changed and removed resources. Snapshot details shows
  collection coverage. The three largest resource groups link to the list.
- In **Connections**, expand two groups and follow a link
  between their resources. Verify Back restores scope and camera.
- In **Regions**, browse the 3-column layout: full-height directory on the
  left (showing active regions, unmapped locations and all unused Azure
  regions by default), interactive globe/map in the centre with hover
  tooltips on every pin, and a full-height inspector on the right with
  region findings, clickable resource types, paired region and Azure metadata.
  Toggle **All Azure regions** to hide unoccupied locations.
- In **Tags**, compare any-tag coverage with coverage of each key among
  tagged resources. Use Has and Missing to inspect complementary sets.
  Recorded gaps come from the audit at collection. Today's configured
  keys are in Settings.
- In **Changes**, choose a baseline. Select a resource to see dated values
  side by side or switch to findings, relationships, groups or subscriptions.
  **Snapshot history** shows the trend and query health. The sample includes
  one comparison.
- In **Export**, choose a format and style. The cover and table samples use
  resolved local theme colours and artwork. A database is required to write
  files. The list and map supply an initial subscription or group. Check the
  scope and severity before running. Text filters and selected rows do not
  restrict the exported report.

## Diagnose animation stutter

The local macOS bundle includes GPUI’s frame profiler. For a Cargo launch
use `cargo run --locked --features dev-stats` in `desktop/gpui`. Builds without
that feature omit the profiling controls. The overlay starts hidden. No
timing data leaves the process.

Use **Settings → Diagnostics**, the app menu or **Command Shift P** to cycle
between compact, detailed and hidden. The readout uses the bottom status bar
so it leaves the window controls accessible. Use **Command Shift 0** to clear
the sample before repeating a gesture. Other platforms use Control in place
of Command.

| Reading | How to interpret it |
|---|---|
| FPS | Rate of new frames submitted by this window. GPUI records when each submission finishes. FPS divides the number of intervals by their elapsed time over up to one second of motion. |
| Last | No new qualifying intervals in the last 200 ms sample. The result stays visible so you can read it after a short zoom. |
| ≈ dropped | Estimated refresh slots missed during motion. A 50 ms gap at 60 Hz represents about two missed slots. The meter carries fractional timing differences across a burst to reduce jitter. |
| Hz | Display refresh rate reported to GPUI. An unknown rate leaves drops unavailable. Adaptive displays may report their maximum, so intentional changes in refresh rate can appear as misses. |
| Max gap | Longest measured gap between submissions since reset. Useful for a single hitch in an otherwise fast animation. |
| Draw, P90, P99 and Max | Latest sampled CPU draw time and the 90th percentile, 99th percentile and maximum of up to 1,000 recent draw times in milliseconds. |
| Frames | New submissions observed while the meter is open, including isolated draws. This count survives a timing reset. |

The [meter](../../desktop/gpui/src/shell/pacing.rs) samples GPUI’s foreground
journal five times a second. It measures active animation intervals and
closely spaced input-driven redraws. Idle gaps and re-submission of an
unchanged scene do not count. Hiding the meter ends the session. A change
in the reported refresh rate starts fresh pacing counters. GPUI does not
report final compositor scan-out, so the drop count is an estimate.

For a quick check, open Regions, reset, zoom twice and let the globe settle.
Compare **Max gap** with **Max** draw. A high gap alongside short draws calls
for checking scheduling, submission and display cadence. Long draws warrant
profiling layout and paint. Repeat the same gesture with the meter hidden
to check whether instrumentation affects the result.

For a repeatable CPU comparison, run the following in `desktop/gpui`.

```sh
cargo test --locked --features dev-stats unit_workspace_frame_probe -- --ignored --nocapture
```

The probe uses the Contoso fixture at 1380 × 750. Workspace numbers follow
the keyboard shortcuts above. Each plus sign represents another zoom step
in Regions. Compare the same machine, window size and build profile.

## Data boundaries

- Browsing opens SQLite read-only. The first usable snapshot in newest-first
  order opens by default. The snapshot picker includes other usable snapshots.
  Comparison history stays within the selected tenant.
- Reports and diagram workbooks use the offline Rust emitters. Choose a real
  database and an output folder to generate files.
- Settings uses the shared azdocs configuration and native credential store.
  Saving changes or migrating legacy credentials affects other azdocs clients.
  Test connection and collection contact Azure only on request. Collection writes
  to the configured database. Website capture visits discovered endpoints and
  stores evidence in SQLite. Avoid concurrent collection or capture on the same
  database while comparing clients.
- The GPUI window draws the interface. Website capture runs the separate
  `gpui_capture` Tauri helper to reuse the [isolated native renderer](website-screenshots.md).
  For a source build, run `cargo build --locked -p azdocs-desktop --example gpui_capture`
  at the repository root before taking screenshots.

## Maintain and verify

The Rust group and topology builders, endpoint normalisation, governance
analysis and map projection are shared. GPUI reads the desktop stylesheet
tokens and embeds Inter, Azure artwork and the label pack. Diagram layout
and orthogonal boundary-port routing run natively in Rust
([`shell/maps/explore/layout.rs`](../../desktop/gpui/src/shell/maps/explore/layout.rs))
with no embedded JavaScript runtime or internet connection needed at runtime.

Regenerate the committed assets after changes to the preview fixture or
bundled Inter fonts.

```sh
cd desktop
pnpm install --frozen-lockfile
cd gpui
node assets/refresh.mjs
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --features dev-stats
```

With the capture helper built and a graphical session available, run
`cargo test --locked unit_capture_saves_a_png -- --ignored` in `desktop/gpui`.
It serves a loopback page and checks the stored PNG in a temporary database.

## Comparison scope

This is a development build. The resource inspector, history charts, map
interactions and settings forms differ from the Tauri implementation. Some
advanced tenant branding overrides remain editable only in Tauri or TOML.
The native diagnostics file omits cached connection checks.
The globe uses native canvas drawing and layered SVG artwork.
Camera motion, hover effects and panel transitions are implemented in GPUI.
Export writes
cannot be interrupted once the emitter starts. Distribution, signing and
cross-platform packaging remain with the Tauri build.
