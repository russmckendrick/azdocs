# Desktop app

[Usage](README.md) · [Command line](cli.md) · [AI assistants](mcp.md) · [Installation](installation.md)

The desktop app explores the same SQLite snapshots as the command and the
terminal browser. It is the same program: `azdocs app` in a terminal opens the
window, and so does the app icon. Browsing never contacts Azure. Collection,
connection tests and website capture do, and only when you ask.

**Every resource in scope is represented on the map**: drawn as its own node,
folded into its host (network cards and disks into their VM, children into
their parent) or gathered into a ×N tile. Nothing is silently left out.

## Open it

[Install azdocs](installation.md), then open it from Finder, the Start menu or
your desktop's launcher, or from a terminal:

```sh
azdocs app                      # the configured database
azdocs app path/to/azdocs.db    # another one
azdocs --config acme.toml app   # another configuration
```

With no snapshot yet, the app starts on **Settings › Tenants**. Add a tenant, test
the connection, save, and choose **Collect snapshot**. The other places show the illustrative Contoso workspace without any of that.

## Find your way around

The sidebar has five places, and **Settings** at the bottom. A place with more
than one view shows them in a bar along the top, and reopens the view you used
last.

| Place | Views | Use it to |
|---|---|---|
| **Overview** | One page | See the totals, priority findings, trend and changes |
| **Estate** | List, Map, Regions | Browse resources and how they connect |
| **Review** | Findings, Tags, Changes | Work through the audit results |
| **Publish** | Reports and diagrams, Infrastructure as Code | Write files from the snapshot |
| **Snapshots** | Timeline, Collect snapshot, Collected data, Website screenshots | Collect, compare dates and read the stored rows |

The title bar shows the tenant and the date of the open snapshot. Select the
tenant to switch, open a database or manage tenants. Select the date to open
another snapshot, open this one in a second window, or collect a new one. A
warning sign appears beside **Find anything** when some queries failed.
**Hide sidebar** folds the sidebar to icons; narrow windows do this themselves.

**Find anything** searches views and resources together. Use Up, Down and Enter
to choose. Escape closes it and leaves your selection and filters alone. **List
matching resources** opens every match in the resource list.

Use Command on macOS or Control on other platforms. **Settings › Keyboard
shortcuts** lists the same keys.

| Key | Action |
|---|---|
| 1 through 5 | Overview, Estate, Review, Publish, Snapshots |
| Comma | Settings |
| K | Find anything |
| O | Choose a database |
| [ or ] | Go back or forward |
| N or W | Open a new window or close this window |
| A or C in the resource table | Select all filtered rows or copy the selection |

Control-Tab and Control-Shift-Tab step through the views of a place on every
platform.

Overview shows the totals, two priority findings, the trend, severity, changes,
tag coverage, largest groups and resource types. Select any of them to open the
matching records, or the query count to review collection coverage.

The trend plots resource and finding counts in independently scaled
series for up to 24 complete snapshots of the same tenant, ending at or
before the open snapshot. Each point represents a collection. Scope can vary
between collections. With fewer than two complete snapshots the regional map
takes that space. Without an earlier snapshot, the five most common resource
types take the place of the changes. **Snapshot details** covers the collection.

The search box on each list filters that list. The count bars in Findings,
List, Tags and Changes update with the search and scope. Select a bar to
narrow the list. The other bars keep their counts so you can switch
directly between filters. A resource can be both connected and untagged.

In **List**, open **Filters** to narrow the register by type,
location or tags. Closing the controls keeps the filters active.
**Clear filters** keeps the current subscription or group. Use the right
panel button to open the breakdown. **Resource tree** in the bar above opens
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
the full record in **List**. Open its **Connections** tab to see its neighbours.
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

## Workspaces

- On **Overview**, open a priority finding, select a total or severity, or compare added, changed and
  removed resources. The query count opens collection coverage on the timeline.
- In **Map**, expand two groups and follow a link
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
  The sample includes one comparison.
- In **Timeline**, open an earlier snapshot, follow the resource count and
  check which queries succeeded.
- In **Infrastructure as Code**, choose **Bicep**, **Terraform** or **Azure
  CLI** and browse every generated file inline in a full-bleed two-pane
  code workspace: file tree with line counts on the left, virtualised
  line-numbered syntax-highlighted code view on the right, live Subscription
  and Resource Group scope pickers, one-click **Copy** for the open file, and
  **Export** to write the full bundle to a folder (works in memory even on the
  sample estate).
- In **Reports and diagrams**, choose a document, workbook or diagram. Print formats (PDF and
  Word) show cover and table style previews using resolved local theme colours
  and artwork; the workbook and diagram hide document-style previews. A
  database is required to write files. The list and map supply an initial
  subscription or group when you come from them. Check the scope and severity before running. Text
  filters and selected rows do not restrict the exported files.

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

The arrows in the title bar and the mouse navigation buttons move
between visits, including changes of map scope.
The clock menu jumps back several visits. Each window remembers up to 40
visits, including table selections and filters, the network trace and camera,
and the Regions projection and zoom. A successful change of database or
snapshot clears that window’s trail.

**Open snapshot in new window** in the date menu, or **Window → New window**, opens
the current snapshot in the same view with independent navigation and selections. Choose another date
in one of them and put the windows side by side. Each title identifies the tenant and date. Appearance is shared.

Drag a divider in the List heading to resize adjacent columns.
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
the window can close. The app allows one active writer across its windows.
This guard covers the app only, not a command running in a terminal. Closing another idle window
leaves the active job alone.

**Settings › Appearance** controls per-window notifications.
Open **Settings › Diagnostics** to revisit a job.
The window keeps the last 12 results, including links to collected snapshots
and exported files. macOS asks for permission before the first one. Notifications omit paths, tenant names and result data.

## Settings

- Settings edits the shared [azdocs configuration](configuration.md). A change
  there also applies to the command. Some advanced branding overrides for a
  single tenant are edited in the TOML file.
- A new client secret goes straight into the operating system's credential
  store: Keychain, Windows Credential Manager or Secret Service. Stored secrets
  are never shown. Profiles for unattended use can name an environment variable
  instead.
- **Test connection** uses the draft without saving it. See
  [permission diagnostics](permissions.md).
- The first usable snapshot, newest first, opens by default. History and
  comparisons stay inside the selected tenant, and removing a tenant's profile
  keeps its snapshots.
- Collection and website screenshots are under **Snapshots**. Collection writes
  to the configured database. Website capture visits the
  endpoints found in the estate and saves [screenshots](website-screenshots.md)
  with the snapshot. Do not collect into one database from two places at once.
- Exports use saved evidence only, with your report branding, themes, fonts and
  [labels](../reference/labels.md). An export cannot be interrupted once a
  document has started.

Next: [Snapshots](snapshots.md)
