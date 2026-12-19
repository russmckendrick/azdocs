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

Use Command on macOS or Control on other platforms.

| Key | Action |
|---|---|
| J | Search workspaces, pin navigation or open data |
| K | Search all resources in the snapshot |
| O | Choose a database |
| [ or ] | Go back or forward between workspaces |
| N or W | Open a new window or close this window |
| A or C in the Estate table | Select all filtered rows or copy the selection |
| 1 through 4 | Overview, Estate, Explore, Regions |
| 5 through 8 | Findings, Governance, Changes, Exports |
| 9 | Query results |
| Comma | Settings |

Choose a resource group in Estate and use **Explore** to open the group diagram.
In Explore, use the left navigator to find a resource, or click a connection
badge to follow a neighbourhood. Click a resource icon for its record.
Select a connector or use **Connections** to trace it. Arrow keys move between
nodes, Enter opens the record, R follows relationships and 0 refits the core.
The floating controls include the minimap and path motion. The appearance pane
offers reduced motion for the session. Theme choice is stored separately in
`gpui-theme` beside the default azdocs configuration.

## Follow an investigation

Open a finding, select the affected resource and open Explore. The arrows
beside the switcher and the mouse navigation buttons move between visits.
The clock menu jumps back several visits. Each window remembers up to 40
visits, including table selections and filters, the Explore trace and camera,
and the Regions projection and zoom. A successful change of database or
snapshot clears that window’s trail.

Use the window button beside the date to choose a snapshot in another
window. **Window → New window** opens the current snapshot in the same
workspace with independent navigation and selections. Drag the windows
side by side. Each title identifies the tenant and date. Appearance is shared.

Drag a divider in the Estate heading to resize adjacent columns.
Double-click a divider to reset that layout. Shift-click or Shift with
the arrow keys extends a range. Command-click on macOS or Control-click
elsewhere toggles individual rows. **Copy rows** includes column names,
group, location, finding and relationship counts, and the display ID in
tab-separated form. Only visible matches are copied, in the current sort order.

In Query results, open the operational summaries or inspect a stored row.
When the recorded join field resolves to a resource, open its record and
expand the collected evidence. The provenance control shows the recorded
source when available. A missing or failed query cannot establish a pass.

## Background jobs

Collection, website capture and export progress stay visible across
workspace changes. Cancellation of collection and capture waits for the
worker to acknowledge the request. Export files finish writing before
the window can close. GPUI allows one active writer across its windows.
This guard covers this app process only. Closing another idle window
leaves the active job alone.

**Settings → Appearance** offers per-window notifications and **View job**.
The window keeps the last 12 results, including links to collected snapshots
and exported files. The macOS development bundle needs notification permission
for native delivery. Notifications omit paths, tenant names and result data.

## Compare the workspaces

Use the same tenant and snapshot in both clients. These interactions work
with the illustrative workspace.

- Overview opens Estate Intelligence for the whole snapshot. The headline
  names a subscription only when every finding at the highest recorded
  severity maps to it. Open a priority resource or select a severity to see
  all matching findings. The date opens snapshot details.
- Select Added, Changed or Removed to compare resources with the previous
  snapshot for the same tenant. The tag panel counts resources with any tag
  and shows missing keys from the recorded audit. Open a resource for its
  evidence. The group panel shows the three largest groups.
- Choose **Estate Atlas** to open Cloud districts. Select a subscription to
  narrow the scene. Use the back arrow to return to the review. Drag to orbit,
  Shift-drag to pan, and scroll or pinch to zoom. Click the crosshair beside
  a district to focus it. With the scene focused, use the arrow keys to orbit,
  plus and minus to zoom and 0 to reset. Pause stops the moving lights and
  connection pulses. The system reduced-motion setting also skips camera easing.
- Open the summary beside the tenant name for the group directory, severity
  breakdown and tag coverage. Select a single service to inspect it. Beyond ten
  resources per district the view groups services by ARM type. If there are
  more than ten types, the nine largest keep their own models and the remaining
  resources share a cluster of buildings. Each ×N is a resource count.
  In a single resource group, select a counted service to filter Estate by
  that type. For a mixed cluster, use the district label to choose a group.
- Select a severity to open the matching Findings in the current scope.
  The Findings layer shows each group's severity mix. A resource can have
  several findings, so the affected resource count can be lower.
- In Tags, compare the least-covered keys or choose any recorded key from
  the menu. The map shows which resources have that key. Open a group with
  gaps to list its missing resources in Estate. **Recorded tag gaps** lists
  the required keys reported missing at collection time, independently of
  the selected key. Use Back to return to the same layer and key.
- In Estate, follow a subscription breadcrumb, sort the register and page
  through the breakdown. Query results groups stored tables by category.
  Select a row to inspect all fields, including the ARM ID when available.
- In Regions, drag the globe to rotate it, zoom, or switch to Map. Select a
  pin or a directory entry to focus it. Follow the paired region and choose
  **Open resources** to filter Estate by location. GPUI uses the full offline
  Azure region catalogue. The Tauri browser fixture lists a smaller sample.
- In Findings, compare Summary and Raw JSON for the same finding. Governance
  separates tag presence from the missing required tags recorded in the audit.
- In Changes, compare the snapshot counts and expand a changed resource to
  see its previous and current values. The demo has one recorded comparison.
- In Exports, select a style and check the run summary. The cover and table
  samples use resolved local theme colours and cover artwork. They illustrate
  the style without generating a report.

## Diagnose animation stutter

The local macOS bundle includes GPUI’s frame profiler. For a Cargo launch
use `cargo run --locked --features dev-stats` in `desktop/gpui`. Builds without
that feature omit the profiling controls. The overlay starts hidden. No
timing data leaves the process.

Use **Settings → Appearance**, the app menu or **Command Shift P** to cycle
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
tokens and embeds Inter, Azure artwork and the label pack. The Atlas and
diagram layout functions run in an embedded QuickJS context with JSON arguments.
No Vite server or internet connection is needed at runtime.

Regenerate the committed assets after changes to the preview fixture, Inter,
Atlas model, topology layout or connector geometry.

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
The globe uses native canvas drawing and layered SVG artwork. Cloud districts
uses a depth-tested 3D mesh built from the Atlas groups and snapshot edges.
The native macOS renderer imports Metal frames through CoreVideo. Windows and
Linux use wgpu with one offscreen frame in flight. Both use the same WGSL
shader. Set `AZDOCS_GPUI_RENDERER=wgpu` on macOS to exercise the portable
path. If GPU setup fails, Overview retains the SVG Atlas. Services without a
custom mesh use the bundled Azure icon mapping, including its generic fallback.
Run the adapter test from `desktop/gpui` with
`cargo test --locked unit_portable_districts_render_all_layers -- --ignored`.
Camera motion, hover effects and panel transitions are implemented in GPUI.
Export writes
cannot be interrupted once the emitter starts. Distribution, signing and
cross-platform packaging remain with the Tauri build.
