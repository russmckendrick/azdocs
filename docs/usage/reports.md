# Reports

```text
azdocs report --format md|html|csv|xlsx|pdf|docx|pptx|all [--report infrastructure|findings|full] [--everything]
              [--theme <name>] [--snapshot <id|latest>] [--out <dir>]
              [--subscription <id>] [--resource-group <name>] [--severity high|medium|low|info]
```

Reports are generated from the stored snapshot — no network access, no
external tools (PDF, Word, PowerPoint and Excel are written natively; no
Chromium, no Pandoc, no Office). Everything lands under `./output/` by default:

| Format | Output | Contents |
|---|---|---|
| `pdf`, `docx` | `output/report.pdf`, `output/report.docx` | One of three [printed reports](#the-three-reports), to share or to edit in Word |
| `pptx` | `output/summary.pptx` | The main points of the same report as slides, to present or edit |
| `xlsx` | `output/azdocs.xlsx` | An [Excel workbook](#the-excel-workbook) with every row, behind a first sheet of charts |
| `html` | `output/report.html` + `output/docs-html/` | Single self-contained report (overview diagrams inlined as SVG) **and** a multi-page HTML site |
| `md` | `output/docs/` | Markdown docs tree (works in any Git host or wiki) with overview and per-group diagrams as SVG plus Mermaid source under `docs/diagrams/` |
| `csv` | `output/inventory.csv`, `output/findings.csv`, `output/queries/<category>/<query>.csv`, `output/governance-*.csv`, `output/posture/<dataset>.csv` | Flat exports: every recorded query row, the governance analysis and each operational evidence table, uncapped |

The desktop app shows each of these as its real cover under
[Reports & IaC](desktop.md).

Use `--tenant <reference-or-tenant-id>` to select the estate. Explicit snapshot
IDs remain usable offline without credentials; a supplied tenant selection
enforces ownership. See [tenant history](snapshots.md#tenant-isolation).

## Which one should I send?

| Reader | Command |
|---|---|
| A manager who wants the headlines | `azdocs report --format pptx` |
| An engineer working through fixes | `azdocs report --format xlsx` or `--format pdf --report findings` |
| A customer or auditor wanting the whole picture | `azdocs report --format pdf` |
| Someone who will edit and add their own words | `azdocs report --format docx` |
| A wiki or Git repository | `azdocs report --format md` |
| A script or a data tool | `azdocs report --format csv` |

Put your own name on any of them with [`[branding]`](configuration.md#branding):

```toml
[branding]
company = "Contoso"
title = "Azure Estate Review"
primary_color = "#0078d4"
logo = "logo.png"
```

## Scoping

`--subscription`, `--resource-group` and `--severity` narrow every format to
one part of the estate, the same way `azdocs diagram` does. The filter is
applied once, right after the snapshot is read, so composition, figures,
studies, findings, evidence tables and screenshots all describe the same
subset. A scoped document describes its scope, not the estate: subscription
comparisons and group studies are drawn from what is in scope.

- `--subscription <id>` keeps one subscription. Findings that name no stored
  resource are kept when their id lies under that subscription.
- `--resource-group <name>` keeps one group (case-insensitive; combine with
  `--subscription` when the name repeats). Estate-level findings are dropped.
- `--severity <level>` keeps findings at that severity or higher; a
  `--severity high` PDF is a findings-led brief. Resources are untouched.

The desktop's **Reports & IaC** page offers the same three controls.

```sh
azdocs report --format pdf --resource-group rg-erp-prod-uks-001 --out ./erp
azdocs report --format docx --subscription <id> --severity high --out ./urgent
```

## Changes since the previous snapshot

When the tenant has an earlier usable snapshot, every format describes what
differs from it: resources added, removed and changed field by field, new and
resolved findings, relationships and scope that appeared or disappeared, and a
trend table over the last twelve usable snapshots. The PDF and Word reports
print it on a page of its own, PowerPoint on a slide, Markdown and HTML as a
section, the workbook as `Changes` and `Trend` sheets. The comparison is the one `azdocs snapshots diff` makes; see
[snapshots](snapshots.md#diffing-estates-over-time) for what is ignored as noise.

## The three reports

`--report` picks what the PDF, Word and PowerPoint files are about:

| Report | Files | What it answers |
|---|---|---|
| `infrastructure` | `infrastructure-report.pdf`, `.docx`, `infrastructure-summary.pptx` | What is deployed, where it runs and how it connects |
| `findings` | `findings-report.pdf`, `.docx`, `findings-summary.pptx` | What needs attention, in the order to fix it |
| `full` (default) | `report.pdf`, `.docx`, `summary.pptx` | Both in one document, with every resource and finding listed behind |

```sh
azdocs report --format pdf --report findings
azdocs report --format docx --report infrastructure --subscription <id>
azdocs report --format pptx                       # the summary deck of the full report
```

The **Infrastructure** report opens with the estate at a glance, then networks
and their address space, connections, compute and backup, data and other
services, each subscription with its largest groups, websites, and what changed.

The **Findings** report opens with what to fix first and where, then scores from
Microsoft's own services, access, savings, what is about to change or retire,
and one entry for each check with why it matters and how to fix it.

The **full** report puts a summary in front of both, each behind a sheet in its
own colour, and an appendix for looking things up.

Every page leads with a sentence that says what its charts show. The PDF, the
Word document and the slides are composed once, so a figure is the same in all
three. Charts are vectors in the PDF and native shapes in PowerPoint.

### Include everything

By default a table stops at `[report] max_evidence_rows` (20) and says how many
rows it left out. `--everything` cuts nothing:

```sh
azdocs report --format pdf --everything                        # report-full.pdf
azdocs report --format docx --report findings --everything     # findings-report-full.docx
```

It adds every network, connection and resource with its settings to the
Infrastructure report, and every finding by resource, with the evidence behind the
scores, to the Findings report. The files have `-full` in their names, so they sit
beside the short ones. It is much longer, and grows with the estate. It does not
change the slides or the data formats, which are a summary and complete already.

**Read it before sharing it.** Passwords, keys, scripts and definitions are never
printed, but the complete reports name the people who hold roles and are the
administrators of resources.

### Observed, not proven

An absent answer is never shown as a pass. Tag presence is separate from
required-tag compliance, and the 60% tag threshold is a descriptive indicator, not
a standard. Monitoring and recovery resources show what is set up; they do not
prove delivery, successful backups or a tested recovery. The last page lists which
queries succeeded, which were empty and which failed.

### Word and PowerPoint

The contents page in Word is a list of links, without page numbers: Word would have
to be asked to work those out, and it stops to ask the reader first. The PDF has both.
The PDF embeds its fonts; Word and PowerPoint use the ones installed, and page breaks
can differ from the PDF.

Slides use layouts, placeholders and theme colours, so a deck can be restyled in
PowerPoint like one made by hand. Each slide has speaker notes.

## The Excel workbook

`azdocs.xlsx` opens on a **Summary** sheet with the headline figures, native Excel
charts and links to every other sheet. Behind it are Inventory, Resource groups,
What to fix, Findings, Governance, Services, Locations, Websites, Operational evidence,
Changes and Trend (when there is an earlier snapshot), Query provenance with the executed
queries, one sheet for each query category, and the data behind the charts. Every table is an Excel table that can be
sorted, filtered and referred to by name. Nothing is cut. The query sheets hold
what Azure returned, which can include the email addresses of a few people.

## Document design

One document theme ships built in: `azure`, the desktop app in print, with white
pages, quiet grey panels, colour kept for data, and a cover in a colour of its own
for each report.

`[branding]` supplies the company name, title, brand colour, logo and footer. Themes
are TOML data, so an organisation can add its own document system, including A4 and
widescreen cover artwork. Select a theme with `[branding] theme`, for one run with
`--theme <name>`, or on the desktop's Reports & IaC page, which shows a **Style** picker
once there is more than one. See [reference/themes.md](../reference/themes.md).

## The docs tree

```
output/docs/
├── index.md                     # estate summary: counts, types, locations, tag coverage
├── findings.md                  # all findings grouped by severity
├── networking.md  compute.md  … # per-category query result tables
├── subscriptions/<name>.md      # per-subscription inventory by resource group
└── resources/<sub>/<rg>.md      # per-resource detail pages
```

`index.md` embeds the estate hierarchy and network overview; each resource-group
page opens with its summarised diagram. Every figure is written twice under
`docs/diagrams/`: `<slug>.svg` for the image link and `<slug>.mmd` for the
Mermaid source, which the page also inlines in a fenced block so GitHub and
most wikis render it natively.

The **detail pages** are the deep end: one section per resource with settings
flattened from its properties, warning callouts for findings on that resource,
and related-resource links derived from the relationship edges. The Markdown and
HTML docs tree draws at most 60 groups; the rest keep their page without a picture.

## The HTML report

`output/report.html` is one self-contained file (inline CSS/JS, dark-mode
aware) with the overview diagrams inlined as SVG, severity badges and
client-side table filtering — suitable for email or SharePoint. `output/docs-html/`
is the docs tree as static HTML with navigation.

## Operational evidence and provenance

Operational and compliance summaries are computed once from the snapshot and
shared by Markdown, HTML/site, Excel, PDF, Word and PowerPoint. They distinguish source states,
missing evaluations and evidence age without requesting new Azure data.

Exports do not create a separate `query-provenance.json` file. Exact executed
queries and settings, including failed attempts, remain in the snapshot database.
HTML exposes expandable query definitions; Markdown/site adds a query-provenance
page; Excel adds a provenance sheet. The PDF and Word reports summarise collection
outcomes without printing query definitions.
Old snapshots do not acquire invented provenance from today's query pack.

See [operational evidence](../reference/operational-evidence.md) for Microsoft
sources, retention windows and review thresholds.

Next: [Diagrams](diagrams.md)
