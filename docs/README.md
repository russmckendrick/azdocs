# azdocs documentation

azdocs collects accessible Azure configuration and service evidence into local
SQLite snapshots. The command, terminal browser, desktop app and MCP server are
one program; reports, diagrams and stored-evidence exploration work offline.

```mermaid
flowchart LR
    azure[Entra authentication · ARG · ARM] --> collect[CLI or desktop collection]
    collect --> db[(SQLite snapshots)]
    sites[Website endpoints] --> capture[Desktop website capture]
    collect --> capture
    capture --> db
    db --> report[Markdown · HTML/site · CSV · XLSX · PDF · DOCX]
    db --> diagram[draw.io · Mermaid · SVG · PNG]
    db --> iac[Bicep · Terraform · Azure CLI]
    db --> browse[TUI and desktop exploration]
    db --> mcp[AI assistants over MCP]
```

Connection tests, collection and screenshot capture/refresh need network access.
Reports and diagrams read saved evidence only; they do not contact Azure or
websites. Scope and permissions limit what can be collected.

## Guides

### [Usage](usage/README.md)

| Page | Covers |
|---|---|
| [Installation](usage/installation.md) | Homebrew, direct downloads, source builds and shell completions |
| [Command-line reference](usage/cli.md) | Global flags, environment variables, JSON output and exit codes |
| [Configuration](usage/configuration.md) | Named tenants, shared defaults, native secrets, migration and environment references |
| [Permission diagnostics](usage/permissions.md) | Connection tests, RBAC verdicts and coverage limits |
| [Collecting](usage/collecting.md) | Running the query pack, scoping, throttling |
| [Reports](usage/reports.md) | The Infrastructure, Findings and full reports as PDF, Word and PowerPoint, the Excel workbook, HTML/site, Markdown and CSV |
| [Diagrams](usage/diagrams.md) | draw.io, Mermaid, SVG/PNG, scopes and workbooks |
| [Infrastructure as Code](usage/iac.md) | Offline Bicep, Terraform and Azure CLI starter exports |
| [The TUI](usage/tui.md) | Browsing snapshots interactively |
| [Desktop app](usage/desktop.md) | Finding your way around, workspaces, jobs and settings |
| [AI assistants](usage/mcp.md) | Connecting Claude and others, the tools, and what they can see |
| [Website screenshots](usage/website-screenshots.md) | Capture, refresh, saved evidence and offline exports |
| [Snapshots](usage/snapshots.md) | Listing, diffing, pruning |
| [Queries](usage/queries.md) | Ad-hoc KQL and custom query packs |
| [CI](usage/ci.md) | Running azdocs in pipelines |
| [Data on disk and uninstalling](usage/data-and-uninstall.md) | Every file azdocs writes, what is sensitive, how to remove it all |
| [FAQ](usage/faq.md) | Short answers to the questions that come up first |
| [Troubleshooting](usage/troubleshooting.md) | Common errors and limitations |

### [Development](development/README.md)

| Page | Covers |
|---|---|
| [Architecture](development/architecture.md) | Modules, data flow, design decisions |
| [Desktop app internals](development/gpui.md) | Running, profiling and maintaining the window; how one program is all three |
| [Map contract](development/desktop-relationships.md) | What a map must show and how links are drawn |
| [Website screenshot pipeline](development/website-screenshots.md) | Native capture, isolation and platform smoke tests |
| [Data model](development/data-model.md) | SQLite schema and migrations |
| [Azure display metadata](development/azure-metadata.md) | Friendly Azure values and the reproducible refresh workflow |
| [Testing](development/testing.md) | Test layers, fixtures, golden files |
| [Contributing](development/contributing.md) | Common tasks, style, crate gotchas |
| [Releasing](development/releasing.md) | CI and the release workflow |

### [Reference](reference/README.md)

| Page | Covers |
|---|---|
| [Query pack](reference/queries.md) | Built-in queries, findings and Rust-side audits |
| [Operational evidence](reference/operational-evidence.md) | Sources, retention, scope, coverage and interpretation |
| [Labels](reference/labels.md) | User wording, placeholders and partial overrides |
| [Themes](reference/themes.md) | Document theme files: palette expressions, type scale, layout strategies |
| [Diagram standards](reference/diagrams.md) | Detail levels, A4 page fractions, density rungs, connector routing |
| [Desktop design language](reference/design.md) | Desktop tokens, typography, Overview and evidence workspace rules |
| [Design sheet](reference/design.html) | Generated swatches, type scale and brand marks |

### [Release notes](releases/README.md)

Versioned notes for the CLI and desktop packages published through GitHub
Releases and Homebrew.

### [Marks](marks/README.md)

| Page | Covers |
|---|---|
| [Asset index](marks/README.md) | azdocs mark, icon, lockup and background SVGs |
| [Usage guide](marks/USAGE.md) | Clear space, sizing, colour, placement and export rules |
| [Prompts and design record](marks/PROMPTS.md) | Concept prompts, selected direction and redraw invariants |

## Project policies

- [Contributing](../CONTRIBUTING.md)
- [Changelog](../CHANGELOG.md)
- [Security and private vulnerability reporting](../SECURITY.md)
- [MIT licence](../LICENSE)
- [Third-party notices](../THIRD_PARTY_NOTICES.md) and [licence material](licenses/README.md)
