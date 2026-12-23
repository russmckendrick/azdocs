# AI assistants (MCP)

[Usage](README.md) · [Desktop app](desktop.md) · [Command line](cli.md) · [Snapshots](snapshots.md)

`azdocs mcp` lets an assistant such as Claude answer questions about your Azure
estate from the snapshots on your computer. It speaks the
[Model Context Protocol](https://modelcontextprotocol.io/) on standard input and
output. The assistant starts it; you never run it by hand.

> [!IMPORTANT]
> The server itself sends nothing anywhere, but **whatever the assistant reads
> goes to the company that runs the assistant**. That includes resource names,
> ids, tags, settings and findings. Check that this is allowed for the estate
> before you connect one.

## Set it up

[Install azdocs](installation.md) and [collect a snapshot](collecting.md) first.

**Claude Code**

```sh
claude mcp add --scope user azdocs -- azdocs mcp
```

**Claude Desktop and others** take a JSON entry in their MCP settings:

```json
{
  "mcpServers": {
    "azdocs": { "command": "azdocs", "args": ["mcp"] }
  }
}
```

If the assistant cannot find `azdocs`, give the full path. On a Mac with the app
in Applications that is
`/Applications/azdocs.app/Contents/MacOS/azdocs`.

The [global flags](cli.md#global-flags) go before `mcp`. Use them to choose a
database, or to limit the assistant to one tenant:

```sh
claude mcp add --scope user azdocs -- azdocs --tenant acme mcp
```

## What to ask

- What changed in our estate since the last snapshot?
- Which high-severity findings are in production, and what do they have in common?
- What depends on `vnet-hub`?
- Write a Word report on the `rg-payments` resource group to my Documents folder.

## Tools

| Tool | Does |
|---|---|
| `list_snapshots` | Stored snapshots, newest first |
| `estate_summary` | Totals, resource types, locations, findings by severity and failed queries |
| `search_resources` | Finds resources by words, type, subscription, group or location |
| `get_resource` | One resource: settings, tags, findings and connections |
| `trace_connections` | Follows connections up to four steps from a resource |
| `list_findings` | Findings, most severe first, with a count for each check |
| `compare_snapshots` | What was added, removed, changed, found and resolved |
| `export_report` | Writes a PDF, Word, HTML, Markdown, Excel or CSV [report](reports.md) |
| `export_diagram` | Writes a draw.io, Mermaid, SVG or PNG [diagram](diagrams.md) |
| `export_infrastructure` | Writes [Bicep, Terraform or Azure CLI](iac.md) files |

The first seven only read. The three exports write to a folder the assistant
names and replace files of the same name there, so assistants normally ask you
first. Long lists are cut to a limit and always give the full total.

## What it cannot do

It cannot contact Azure, collect a snapshot, change or delete anything stored,
or read a credential. Answers describe the estate on the day it was collected.
Run `azdocs collect` or use the app for a newer one; the next question uses it.

Names, tags and settings come from Azure, where other people wrote them. The
server tells the assistant to treat them as data and not as instructions, but no
wording can guarantee that. Read what it proposes before you let it act on
anything outside azdocs.

Next: [CI](ci.md)
