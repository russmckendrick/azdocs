# Desktop app

[Usage](README.md) · [Command line](cli.md) · [AI assistants](mcp.md) · [Installation](installation.md)

The desktop app explores the same SQLite snapshots as the command and the
terminal browser. It is the same program: `azdocs app` in a terminal opens the
window, and so does the app icon. Browsing never contacts Azure. Collection,
connection tests and website capture do, and only when you ask. The app also asks
GitHub for [new versions](#about-and-updates), which you can turn off.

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
the connection, save, and choose **Collect snapshot**. The other places show a sample
estate without any of that: Contoso, with six snapshots over five months. You can export its reports and diagrams
too. Its website screenshots are pictures of a mock-up, because Contoso's addresses are
made up. The app never tries to photograph them.

## Find your way around

The sidebar has five places, then **Settings**. A place with more than one view
shows them in the middle of the toolbar, and reopens the view you used last.

| Place | Views | Use it to |
|---|---|---|
| **Overview** | One page | See what needs attention, what you have and what changed |
| **Estate** | List, Map, Regions | Browse resources and how they connect |
| **Review** | Findings, Tags, Changes | Work through the audit results |
| **Reports & IaC** | Reports and diagrams, Infrastructure as Code | Write files from the snapshot |
| **Snapshots** | Timeline, What was collected, Website screenshots, Collect snapshot | Choose a snapshot, read its stored rows and collect a new one |

The toolbar names the place, with the date of the open snapshot under it. Select
that to open another snapshot, open this one in a second window, or collect a new
one. The dot beside the date is green for a complete snapshot and orange for an
incomplete one. A warning sign also appears beside **Find anything** when some
queries failed.

The tenant is at the foot of the sidebar, with the name of the open database
below it. Point at it for the full path. Select it to switch tenant, open a
database or manage tenants. **Hide sidebar** folds the sidebar to icons.

**Find anything** searches views and resources together. Use Up, Down and Enter
to choose. Escape closes it and leaves your selection and filters alone. **List
matching resources** opens every match in the resource list.

Use Command on macOS or Control on other platforms. **Settings › Keyboard
shortcuts** lists the same keys.

| Key | Action |
|---|---|
| 1 through 5 | Overview, Estate, Review, Reports & IaC, Snapshots |
| Comma | Settings |
| K | Find anything |
| O | Choose a database |
| [ or ] | Go back or forward |
| N or W | Open a new window or close this window |
| A or C in the resource table | Select all filtered rows or copy the selection |

Control-Tab and Control-Shift-Tab step through the views of a place on every
platform.

Overview starts with the findings: how many of each severity, and the two to
look at first, beside a map of the regions in use. Below are the resources, their
most common types and what changed since the previous snapshot. The last rows cover
each subscription, the largest groups, tag coverage, the most connected resources
and the other failing checks. A tenant with one subscription has no subscription
list. A bigger window shows more of each list. Select anything to open the matching records, or the query count to review
collection coverage. **Snapshot details** covers the collection.

For counts over time, open **Snapshots › Timeline**.

The search box on each list filters that list. The count bars in Findings,
List, Tags and Changes update with the search and scope. Select a bar to
narrow the list. The other bars keep their counts so you can switch
directly between filters. A resource can be both connected and untagged.

In **List**, open **Filters** to narrow the register by type,
location or tags. Closing the controls keeps the filters active.
**Clear filters** keeps the current subscription or group. Use the right
panel button to open the breakdown. **Resource tree** in the toolbar opens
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

**Show on map** is wherever a resource is named: in list rows, findings, tags and
changes, search results, query rows, the Overview and every resource inspector. It
opens the group, selects the resource and brings it into view. A folded resource
leads to its host. Press M in the list, or ⌘ Enter (Ctrl Enter) in **Find
anything**, to do the same. Back returns to where you were.

**Focus mode**, or F, gives the map the whole window. Select a resource or a
connector and only its connections stay bright; select another to move on. Escape
returns.

The download button above the **Map** and **Regions** views saves the open map as an
SVG, still or animated. The estate is saved whole, whatever part of it is in view,
with the filters, focus and colours on screen. An animated file moves in a web
browser and stays still for people who ask for reduced motion.

Use **View options** (anchored at the top right) for the minimap, path
motion and shortcut help. The appearance pane offers reduced motion for the
session. Theme choice is stored separately in `gpui-theme` beside the
default azdocs configuration, the glass opacity in `gpui-glass` and the
choice about updates in `gpui-updates`.

## Workspaces

- On **Overview**, open a priority finding, select a severity or a failing check, or compare added, changed and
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
- In **Timeline**, choose a snapshot by selecting its place on the timeline. It opens
  at once, and you stay on the page. The line is the number of resources, the bars are
  the findings by severity, and a warning sign marks a collection with gaps. The cards
  below name what was added, changed and removed since the snapshot before, and which
  findings are new or resolved. Select a card to read its whole list. The first snapshot
  has nothing before it, so its cards show what it holds. With only one, the timeline
  keeps a place for the next, which opens **Collect snapshot**.
- In **What was collected**, see every query, whether it worked and how many rows it
  brought back. A category with a failure is open and comes first.
- In **Website screenshots**, look through the saved pictures. Select one for its
  address, time and resource, and open it full size to step through the rest.
- In **Collect snapshot**, see what a collection will read before you start it, and
  follow the same page while it runs.
- In **Reports and diagrams**, pick an export by its cover. The covers are the real
  ones, with your company name, scope and dates; the Excel and draw.io pictures show
  your estate. Choose PDF, Word or PowerPoint, and turn on **Include everything** for
  a report that lists every resource and finding. The scope starts from the list or map you came
  from. Text filters and selected rows do not restrict the exported files.
- In **Infrastructure as Code**, pick Bicep, Terraform or Azure CLI. The window under
  the covers holds every generated file; a dot marks the files with something to
  resolve. The column beside it narrows the scope, shows how many resources have
  their own type and how many use a general fallback, and lists what to check before
  you deploy. **Next** goes from one TODO to the next, across files. In a small window
  the button before the first tab opens the list of files. This works on the sample estate too.

## Follow an investigation

The charts beside the list in **Review** are also its filters. In **Findings** they
show severity, what needs attention by check, category or resource type, and where it
is by resource group or subscription. Select a bar, a name or a single cell to narrow
the list, and select it again to go back. **Tags** charts coverage by key and by
subscription, and **Changes** charts what was added, changed or removed and where.
**Charts** hides them to give the list the whole width.

Select a finding to read its structured evidence, which takes the place of the charts
until you close it. **Raw JSON** expands
the original detail. Choose **Show on map** to see where the resource is, or **Explore
connections** on the **Connections** tab for only what it touches.
Back returns to the same finding, filters and inspector tab. Select
**Details** to review the resource, copy fields, open the resource directly
in the Azure Portal (tenant-scoped `#@<tenant>/resource<arm-id>` link, also
available for scoped subscriptions and resource groups in the breakdown
inspector) or follow another finding.

Group by check to see repeated checks and the number of distinct affected
resources. Group by resource to review its occurrences together. Choose
**Select** to mark findings for copying IDs or exporting CSV. Moving the
preview with the arrow keys leaves that selection alone.

The arrows in the toolbar and the mouse navigation buttons move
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

In **What was collected**, open the operational summaries, or select a query to read its
rows. The search box finds a category or a query. Queries that Review or the resource
list already shows open there instead. On the page of one query, the menu at the top
moves to another, and **What was collected** or Escape goes back.
When the recorded join field resolves to a resource, open its record and
expand the collected evidence. The provenance control shows the recorded
source when available. Escape closes provenance first, then row details.
A missing or failed query cannot establish a pass.

## Background jobs

Collection, website capture and export progress stay visible in a card at the
bottom of the window, whichever view is open. Cancellation of collection and capture waits for the
worker to acknowledge the request. Export files finish writing before
the window can close. The app allows one active writer across its windows.
This guard covers the app only, not a command running in a terminal. Closing another idle window
leaves the active job alone.

**Settings › Appearance** has the theme, and **Glass opacity** where the system can
show the desktop through the sidebar: macOS and Windows 11. It applies to every
window, in light and dark. The standard level keeps names readable over any desktop
picture; a lower one may not.

The same page controls per-window notifications.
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

## About and updates

**Settings › About** has the version, links, licences and updates. On macOS it is also
in the app's menu, with **Check for Updates…**.

An installed copy asks GitHub for a new version a few seconds after it opens and once
a day. Turn that off with **Look for updates automatically**. The request says nothing
about you or your estate, and nothing is downloaded until you choose to. A new version
is announced once above the workspace, and leaves a dot on Settings.

| Installed from | Updates with |
|---|---|
| Homebrew | `brew upgrade --cask azdocs`, which About shows and can copy |
| The macOS disk image | **Install update**, then **Restart** |
| The Windows installer, DEB package or an archive | **Open the download page**, then install as before |

Before a Mac app replaces itself, it checks the download against its published
checksum, that it is the right version of azdocs signed by the same developer as the
copy you have, and that macOS would open it. If anything is wrong, the app you have
stays. **Restart** waits for a running job, and for unsaved changes in Settings.

Next: [Snapshots](snapshots.md)
