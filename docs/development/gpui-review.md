# Desktop review

[Development](README.md) · [App internals](gpui.md) · [Using the app](../usage/desktop.md) · [Design](../reference/design.md)

## Still to validate

The native app is the only desktop app. These areas are built and still need
checking with live collections, large estates and on every platform. See
[the guide](../usage/desktop.md#follow-an-investigation) for how they work.

| Area | Implemented | Next validation |
|---|---|---|
| Investigation history | Per-window Back, Forward and recent visits. Restore filters, selections, tables, map cameras and traces. Clear history on successful source change. | Repeat long investigations across mixed DPI displays. |
| Estate table | Resize, reset, range and individual selection, spreadsheet copy and virtual rows. | Check keyboard and assistive technology with a large real inventory. |
| Snapshot comparison | Open another usable snapshot in a separate window. The tenant and date appear in its title. | Compare snapshots from multiple tenants with similar resource names. |
| Jobs | Cross-window write guard, close and quit protection, visible progress, cooperative collection and capture cancellation, opt-in notifications and result history. | Verify live Azure cancellation and macOS notification delivery on a clean machine. |
| Navigation shell | Full-height, see-through sidebar (Overview, Estate, Review, Reports & IaC, Snapshots, Settings, and the tenant at the foot) that folds to icons, one 52 px toolbar with the views of the open place, and one Cmd/Ctrl+K palette for views and resources. Liquid Glass on macOS 26 and later ([glass.rs](../../desktop/gpui/src/glass.rs) puts the system view under the one GPUI draws in), blurred on earlier macOS, Mica on Windows 11, opaque elsewhere. The opacity of the tint is a setting. | On Windows, check Mica, the caption buttons and Segoe UI. On Linux, check the opaque sidebar and Inter. Check sidebar contrast over real wallpapers, and the blur on macOS 15 or earlier. |
| Evidence and performance | Shared operational summaries, inline query provenance disclosures, collapsible syntax-highlighted monospace ARM JSON, native Rust widescreen diagram layout & obstacle-avoiding orthogonal port routing (no JS VM), canvas connector hit-testing, viewport node culling, indexed query search and a cached virtual Explore directory. | Measure end-to-end typing, memory and camera frame gaps on large real estates. |

The local Estate model probe measured median search times of 0.20 ms for
1,000 synthetic resources and 2.03 ms for 10,000. Clearing took 0.08 and
0.80 ms respectively over 30 samples. This excludes event dispatch, layout,
paint and presentation. Run the probe on the target machine.

```sh
cargo test --locked -p azdocs-gpui unit_filter_times_search_clear_and_scope_on_large_estates -- --ignored --nocapture
```

The native app opens a snapshot on Overview. The earlier
[overview proposals](gpui-overview.html) remain available offline with
the illustrative Contoso data.

## Workspace findings

| Area | Interaction to verify |
|---|---|
| [Places and views](../../desktop/gpui/src/shell/places.rs) | Toggle the left sidebar, open a second window, cancel Find and use Back and Forward independently in each window. |
| [Overview](../../desktop/gpui/src/shell/maps/overview.rs) | Check the page on a first snapshot, with one subscription and with no findings. Each figure appears once. Select a severity, a failing check or a resource type and check the filtered count. Open a priority finding and verify its exact occurrence. |
| [Findings](../../desktop/gpui/src/shell/review.rs) | Select bars and cells in the charts and compare each number with the list. Group by resource or check, drill into occurrences and verify the marked set stays separate from the preview. |
| [Resource register](../../desktop/gpui/src/explorer/table.rs) | Resize columns, narrow a group, select a range and paste the TSV into a spreadsheet. |
| [Map](../../desktop/gpui/src/shell/maps/explore.rs) | Follow a linked resource to the map, trace an edge via canvas click, inspect a resource in-place via the slide-in drawer, filter by legend family and use Back to restore the camera. |
| [Regions](../../desktop/gpui/src/shell/maps/regions.rs) | Browse active, unmapped and unused Azure regions in the 3-column layout, hover pins in dense clusters, follow a paired region and drill into resource types. |
| [Tags](../../desktop/gpui/src/shell/review/tags.rs) | Verify key presence, missing keys and recorded audit gaps separately on a snapshot taken before a change of configuration. |
| [Changes](../../desktop/gpui/src/shell/review/history.rs) | Compare dated values, check removed fields and open the earlier snapshot in another window. |
| [Timeline](../../desktop/gpui/src/shell/timeline.rs) | Choose snapshots with the mouse and the keyboard, on a tenant with one snapshot and with dozens. Compare each count of changes with the list it opens. |
| [What was collected](../../desktop/gpui/src/shell/timeline/collected.rs) | Check that failures come first on a partial snapshot. Search, open [one query's rows](../../desktop/gpui/src/queries.rs), review provenance and open resources only for rows with reliable joins. |
| [Website screenshots](../../desktop/gpui/src/shell/tools/gallery.rs) | Step through enlarged pictures, save one, refresh one and retry the failures on a real estate. |
| [Collect snapshot](../../desktop/gpui/src/shell/tools/collect.rs) | Follow a real collection to the end, cancel one, and leave the page and come back. |
| [Reports & IaC](../../desktop/gpui/src/shell/tools.rs) | Confirm each cover in PDF, Word and PowerPoint, Include everything, group and subscription scope, destination and generated files. In Infrastructure as Code: each language, the file list open and closed, Next, Copy file and an export. |
| [Settings](../../desktop/gpui/src/shell/tools/settings.rs) | Verify unsaved edit protection when leaving for Collect snapshot or Website screenshots, motion preferences and redacted diagnostics. |

## Native capabilities to build next

- **Quick inspection.** Space previews a selected resource from a table,
  finding or map. Escape returns focus to the originating row. A context
  menu can copy its display ID, open its neighbourhood or pin it for comparison.
- **Performance diagnostics.** Add a short, opt-in local timeline of draw,
  layout, submission gaps and input latency by workspace. A copy action
  should include build profile, scale and refresh rate while excluding
  resource names, file paths and query contents. Investigate a separate
  graphics engine only if traces still show a rendering bottleneck.

## Release checks

The [GPUI workspace](../../desktop/gpui/Cargo.toml) has a separate lockfile.
Add explicit CI jobs for both feature configurations, shared-label checks and
asset regeneration. Run the same synthetic snapshot through both clients and
compare inventory totals, graph counts, tag verdicts, query evidence and
export scope. Include light, dark, system, keyboard-only, larger text,
reduced motion and a 960 × 590 window.

Before distributing GPUI, test the bundled website capture helper on a clean
machine, exercise offline browsing without it, and verify signing, updates
and rollback on each target. Keep the [capture boundary](website-screenshots.md)
and read-only browsing guarantees intact.
