# Using azdocs

azdocs reads your Azure estate with a read-only service principal, saves what it
finds as a **snapshot** on your computer, and then works entirely from that
snapshot: you can explore it, report on it, draw it and ask an AI assistant
about it, all without going back to Azure.

```mermaid
flowchart LR
    sp[Create a read-only<br/>service principal] --> connect[Connect azdocs]
    connect --> collect[Collect a snapshot]
    collect --> explore[Explore<br/>desktop app or terminal]
    collect --> export[Export<br/>reports, diagrams, IaC]
    collect --> ask[Ask<br/>your AI assistant]
    collect --> compare[Collect again<br/>and compare]
```

## Start here

- **[Getting started](getting-started.md)**: a short tour with a made-up estate,
  then your own. No Azure subscription is needed for the first half.
- [Install](installation.md)
- [Connect to Azure](configuration.md)
- [Collect a snapshot](collecting.md)

## I want to…

| Task | Go to |
|---|---|
| Click through the estate and see how things connect | [Desktop app](desktop.md) |
| Browse a snapshot over SSH | [Terminal browser](tui.md) |
| Send someone a PDF, Word, PowerPoint or Excel report | [Reports](reports.md) |
| Get an editable network diagram | [Diagrams](diagrams.md) |
| Start writing Bicep or Terraform for what already exists | [Infrastructure as Code](iac.md) |
| Ask questions in plain English | [AI assistants](mcp.md) and [things to ask](assistant-examples.md) |
| Find out what changed since last month | [Snapshots](snapshots.md) |
| Add my own check | [Queries](queries.md) |
| Run it on a schedule | [CI](ci.md) |
| Capture what the websites look like | [Website screenshots](website-screenshots.md) |

## Look things up

| Page | Covers |
|---|---|
| [Command line](cli.md) | Every command, global flags, environment variables, JSON output, exit codes |
| [Permission diagnostics](permissions.md) | What the connection test tells you, and what it cannot |
| [Data on disk and uninstalling](data-and-uninstall.md) | Every file azdocs writes and how to remove it |
| [FAQ](faq.md) | Short answers to common questions |
| [Troubleshooting](troubleshooting.md) | Error messages and limitations |

To change what azdocs looks for or how its documents look, see the
[reference](../reference/README.md). To work on azdocs itself, see
[development](../development/README.md).
