# Desktop app

[Usage](README.md) · [Getting started](getting-started.md) · [AI assistants](mcp.md) · [Installation](installation.md)

The desktop app is the easiest way to use azdocs. Open it from Finder, the Start
menu or your launcher, or run `azdocs app`.

![The Overview](../images/app-overview.png)

> [!TIP]
> Before you connect to Azure, the app shows **Contoso**, a made-up estate. Click
> anything; you cannot break it. Every picture here is of Contoso.

The app works from snapshots saved on your computer. It only goes online when you
test a connection, collect, capture website screenshots or
[check for updates](#about-and-updates).

## Connect and collect

1. Open **Settings › Tenants** and add a tenant. [Connect to Azure](configuration.md)
   shows where the three values come from.
2. Choose **Test connection**. It tells you which subscriptions are visible.
3. Choose **Save changes**.
4. Choose **Collect snapshot**, check what will be read, and start.

The secret is kept in your system's own password store, not in a file.

## Find your way around

| Place | What you do there |
|---|---|
| **Overview** | See what needs attention, what you have and what changed |
| **Estate** | Browse resources as a **List**, a **Map** or by **Regions** |
| **Review** | Work through **Findings**, **Tags** and **Changes** |
| **Reports & IaC** | Write reports, diagrams and infrastructure code |
| **Snapshots** | Look back over time, see what was collected, collect again |
| **Settings** | Tenants, branding, appearance, updates |

- **Find anything** (⌘K, or Ctrl K) searches views and resources together.
- The **date** under the page title is the snapshot you are looking at. Select it
  to open an older one, or to open a second window and compare them.
- The **tenant** is at the foot of the sidebar. Select it to switch.
- The back and forward arrows retrace your steps, filters and all.

## See how things connect

**Estate › Map** starts with your subscriptions. Choose a resource group to open
it, and keep several open to follow links between them.

![A resource group on the map, with an app's connections picked out](../images/app-map.png)

| To | Do this |
|---|---|
| See what one resource touches | Select it, then **Focus mode** (F) |
| Read its settings without leaving the map | **Details** |
| Open its full record | **Inspect resource** |
| Hide anything that links to nothing | **Connected only** |
| Jump to the map from anywhere else | **Show on map** (M in the list) |
| Put the map in a document | The download button, for a still or moving SVG |

Network cards and disks are shown with their virtual machine, and similar
unlinked resources share a ×N tile. Nothing is left out.

## Fix what is wrong

**Review › Findings** lists everything azdocs flagged, most severe first. The
charts beside the list are also filters: select a bar to narrow it, and again to
go back.

![The findings list with its charts](../images/app-findings.png)

## Follow an investigation

Select a finding to see the evidence behind it, the resource it is on and what
that resource connects to.

![A failed backup job, with the stored evidence](../images/app-finding.png)

- **Show on map** puts it in context.
- **Details** shows the resource, and can open it in the Azure Portal.
- **Group by check** shows how widespread a problem is.
- **Select** ticks several rows, to copy their IDs or export a CSV.

**Review › Tags** shows which resources lack the tags you require, and
**Review › Changes** compares this snapshot with an earlier one.

## Look back

**Snapshots › Timeline** shows resources and findings over time. Select a date to
open that snapshot; the cards underneath list what changed.

![Six snapshots on the timeline](../images/app-timeline.png)

The other views here are **What was collected** (every query and whether it
worked), **[Website screenshots](website-screenshots.md)** and **Collect
snapshot**.

## Export

**Reports & IaC** shows the real covers of your reports. Pick one, choose PDF,
Word or PowerPoint, narrow the scope if you like, and save.

![Choosing a report](../images/app-reports.png)

**Include everything** lists every resource and finding. It makes a much longer
document. More on each choice in [reports](reports.md), [diagrams](diagrams.md)
and [Infrastructure as Code](iac.md).

## Keyboard shortcuts

Use ⌘ on a Mac and Ctrl elsewhere. **Settings › Keyboard shortcuts** lists them.

| Keys | Action |
|---|---|
| ⌘1 to ⌘5 | Overview, Estate, Review, Reports & IaC, Snapshots |
| ⌘K | Find anything |
| ⌘[ and ⌘] | Back and forward |
| ⌘O | Open a database |
| ⌘N and ⌘W | New window, close window |
| ⌘, | Settings |
| Ctrl Tab | Next view in the current place |
| M, F | In the list: show on map. On the map: focus mode |

## Settings

- **Tenants**: one for each Azure directory you look after. They share one
  database, and their history stays separate.
- **Branding**: your company name, colour and logo on reports.
- **Appearance**: light, dark or follow the system; how see-through the sidebar is
  (macOS and Windows 11); notifications.
- **Diagnostics**: recent jobs and their results.

The app and the command share the same [settings file](../reference/configuration-file.md).

## Long jobs

Collecting, capturing and exporting show a card at the bottom of the window, so
you can keep working. You can cancel a collection or a capture. Do not collect
into one database from two places at once.

## About and updates

**Settings › About** has the version, licences and updates.

The app asks GitHub for a new version shortly after it opens and once a day. The
request says nothing about you or your estate, and nothing downloads until you
ask. Turn it off with **Look for updates automatically**.

| Installed with | To update |
|---|---|
| Homebrew | `brew upgrade --cask azdocs` |
| The macOS disk image | **Install update**, then **Restart** |
| The Windows installer, a DEB package or an archive | **Open the download page**, then install as before |

A Mac app checks a download's checksum and signature before replacing itself. If
anything is wrong, your current copy stays.

Next: [Snapshots](snapshots.md)
