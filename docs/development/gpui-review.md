# Native app review

[Development](README.md) · [Run GPUI](gpui.md) · [Tauri desktop](../usage/desktop.md) · [Design](../reference/design.md)

## Native milestone

Keep Tauri as the distribution build while the native comparison app undergoes
live collection, large-estate rendering and cross-platform validation. See
[the local guide](gpui.md#follow-an-investigation) for controls and workflows.

| Area | Implemented in GPUI | Next validation |
|---|---|---|
| Investigation history | Per-window Back, Forward and recent visits. Restore filters, selections, tables, map cameras and traces. Clear history on successful source change. | Repeat long investigations across mixed DPI displays. |
| Estate table | Resize, reset, range and individual selection, spreadsheet copy and virtual rows. | Check keyboard and assistive technology with a large real inventory. |
| Snapshot comparison | Open another usable snapshot in a separate window. The tenant and date appear in its title. | Compare snapshots from multiple tenants with similar resource names. |
| Jobs | Cross-window write guard, close and quit protection, visible progress, cooperative collection and capture cancellation, opt-in notifications and result history. | Verify live Azure cancellation and macOS notification delivery on a clean machine. |
| Evidence and performance | Shared operational summaries, row to resource navigation, collected evidence, indexed query search and a cached virtual Explore directory. | Measure end-to-end typing, memory and camera frame gaps on large real estates. |

The local Estate model probe measured median search times of 0.20 ms for
1,000 synthetic resources and 2.03 ms for 10,000. Clearing took 0.08 and
0.80 ms respectively over 30 samples. This excludes event dispatch, layout,
paint and presentation. Run the probe in `desktop/gpui` on the target machine.

```sh
cargo test --locked unit_filter_times_search_clear_and_scope_on_large_estates -- --ignored --nocapture
```

The native Overview opens with Estate Intelligence. It highlights priority
findings, resource changes and tag gaps. Estate Atlas remains available for
spatial exploration and subscription filtering. The [three original proposals](gpui-overview.html)
remain available offline with the illustrative Contoso data.

## Workspace findings

| Area | What works today | Next useful improvement |
|---|---|---|
| [Shell](../../desktop/gpui/src/shell.rs) | Keyboard workspace switcher, pinned navigation, native file picker and persisted theme | Add File, Edit, View and Help menus backed by the same actions. Add a searchable shortcut list, drag-to-open SQLite files and opt-in recent files with Clear Recent. Restore window bounds and panel widths within the visible display. |
| [Overview](../../desktop/gpui/src/shell/maps/atlas.rs) | Snapshot review with severity filters and an on-demand Estate Atlas | Give the focused island the same emphasis as hover. Make the group directory searchable by subscription and group. Test duplicate group names so opening a group always uses its ID. |
| [Estate](../../desktop/gpui/src/explorer/table.rs) | Virtualised table and tree, resizable columns, multi-selection and TSV copy | Add selectable detail fields. Offer query-specific columns for a single resource type. Preserve the current scroll anchor on resize. |
| [Explore](../../desktop/gpui/src/shell/maps/explore.rs) | Shared layout, Azure artwork, connector tracing, keyboard movement and minimap | Group aggregates currently list resource members. Use group IDs to open the group first. Make Focus hide the surrounding chrome and restore it with Escape. On layout failure mark the retained scene stale and offer Revert alongside Retry. Preserve [routing and counting rules](desktop-relationships.md). |
| [Regions](../../desktop/gpui/src/shell/maps/regions.rs) | Offline globe and map, animated camera, region search and drill-through | Add cursor-centred trackpad pinch, a short camera history and independently collapsible panels. Verify adjacent pins, label collisions, reduced motion and interrupted zoom at minimum width. |
| [Findings](../../desktop/gpui/src/shell/review.rs) | Filtered review, multi-selection and summary or raw evidence | Add a saved filter for each repeated review, keyboard next/previous and a copyable evidence selection with explicit scope. Keep any local review notes separate from the immutable audit facts. |
| [Governance](../../desktop/gpui/src/shell/review.rs) | Shared Rust verdicts and required-tag gaps | Visually separate current configuration from recorded audit evidence. Open the exact affected resources from each gap. Test an older snapshot after changing the required tags. |
| [Changes](../../desktop/gpui/src/shell/review/history.rs) | Same-tenant baselines and field, relationship and finding differences | Compare before and after in aligned columns. Open a removed resource in its baseline snapshot. Keep the baseline visible when one side is partial. |
| [Exports](../../desktop/gpui/src/shell/tools/jobs.rs) | Offline emitters, theme specimens and Reveal in Finder | Add an output conflict preview and per-file progress. Stage writes before offering cancellation during emission. Verify a failed run cannot replace a good output with a partial file. |
| [Query results](../../desktop/gpui/src/queries.rs) | Category navigation, operational summaries, provenance and resource links | Add sortable columns. Retain recorded KQL and evidence status when switching tables. |
| [Settings](../../desktop/gpui/src/shell/tools/settings.rs) | Native credential storage, redacted diagnostics and connection checks | Complete tenant branding overrides, show inherited values, remember motion preference and expose the last check with its timestamp. Keep secret values out of diagnostics and restored UI state. |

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
