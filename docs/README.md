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
    db --> report[Markdown · HTML/site · CSV · XLSX · PDF · DOCX · PPTX]
    db --> diagram[draw.io · Mermaid · SVG · PNG]
    db --> iac[Bicep · Terraform · Azure CLI]
    db --> browse[TUI and desktop exploration]
    db --> mcp[AI assistants over MCP]
```

Connection tests, collection and screenshot capture/refresh need network access.
Reports and diagrams read saved evidence only; they do not contact Azure or
websites. Scope and permissions limit what can be collected.

## Using azdocs

Start with [getting started](usage/getting-started.md), which needs no Azure
subscription for its first half.

| Section | Pages |
|---|---|
| Set up | [Installation](usage/installation.md) · [Connect to Azure](usage/configuration.md) · [Permission diagnostics](usage/permissions.md) · [Collecting](usage/collecting.md) |
| Explore | [Desktop app](usage/desktop.md) · [Terminal browser](usage/tui.md) · [Snapshots](usage/snapshots.md) · [Website screenshots](usage/website-screenshots.md) |
| Export | [Reports](usage/reports.md) · [Diagrams](usage/diagrams.md) · [Infrastructure as Code](usage/iac.md) |
| AI assistants | [Set up an assistant](usage/mcp.md) · [Things to ask](usage/assistant-examples.md) |
| Automate | [Command line](usage/cli.md) · [Queries](usage/queries.md) · [CI](usage/ci.md) |
| Help | [FAQ](usage/faq.md) · [Troubleshooting](usage/troubleshooting.md) · [Data on disk and uninstalling](usage/data-and-uninstall.md) |

The [usage index](usage/README.md) is arranged by what you want to do.

## [Reference](reference/README.md): look up and customise

| Page | Covers |
|---|---|
| [The configuration file](reference/configuration-file.md) | Every setting and how secrets are kept |
| [Query pack](reference/queries.md) | Built-in queries, findings and Rust-side audits |
| [Operational evidence](reference/operational-evidence.md) | Sources, retention, scope, coverage and interpretation |
| [Themes](reference/themes.md) | How report documents look |
| [Labels](reference/labels.md) | How azdocs words things, and overriding it |

## [Development](development/README.md): work on azdocs itself

Only needed if you are changing the code. Architecture, testing, releasing, the
diagram and desktop design standards and the sample estate's data are all there.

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
