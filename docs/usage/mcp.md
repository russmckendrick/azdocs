# AI assistants (MCP)

[Usage](README.md) · [Things to ask](assistant-examples.md) · [Command line](cli.md) · [Snapshots](snapshots.md)

`azdocs mcp` lets an AI assistant answer questions about your Azure estate from
the snapshots on your computer. It speaks the
[Model Context Protocol](https://modelcontextprotocol.io/) (MCP) on standard
input and output, so it works with any client that can start a local MCP server.
The assistant starts it; you do not run it by hand.

```mermaid
flowchart LR
    you[You] --> assistant[Your assistant]
    assistant <-->|MCP, on your computer| azdocs[azdocs mcp]
    azdocs --> db[(Snapshots)]
    assistant <--> model[The model<br/>hosted or local]
```

> [!IMPORTANT]
> The server itself sends nothing anywhere, but **whatever the assistant reads
> goes to whoever runs its model**. That includes resource names, IDs, tags,
> settings and findings. Check that this is allowed for the estate before you
> connect a hosted assistant, or [use a local model](#lm-studio-with-a-local-model).

## Before you start

1. [Install azdocs](installation.md).
2. [Collect a snapshot](collecting.md), or write the
   [sample estate](getting-started.md#part-1-look-around-without-azure) to try it
   safely.
3. Check it works: `azdocs snapshots list`.

## Set up your assistant

Every client needs the same two things: the command `azdocs` and the argument
`mcp`. Most take this JSON:

```json
{
  "mcpServers": {
    "azdocs": { "command": "azdocs", "args": ["mcp"] }
  }
}
```

| Client | Where it goes |
|---|---|
| [Claude Code](#claude-code) | A command |
| [Claude Desktop](#claude-desktop) | `claude_desktop_config.json` |
| [OpenAI Codex and the ChatGPT desktop app](#openai-codex-and-the-chatgpt-desktop-app) | `~/.codex/config.toml` |
| [GitHub Copilot in VS Code](#github-copilot-in-vs-code) | `.vscode/mcp.json` |
| [GitHub Copilot CLI](#github-copilot-cli) | `~/.copilot/mcp-config.json` |
| [Grok Build](#grok-build-formerly-cursor) | A command, or `~/.cursor/mcp.json` |
| [Gemini CLI and Antigravity](#gemini-cli-and-antigravity) | `settings.json` or `mcp_config.json` |
| [Windsurf / Devin Desktop](#windsurf--devin-desktop) | `~/.config/devin/mcp_config.json` |
| [Zed](#zed) | Zed's settings file |
| [opencode](#opencode) | `opencode.json` |
| [Goose](#goose) | `config.yaml` |
| [LM Studio](#lm-studio-with-a-local-model) | `~/.lmstudio/mcp.json` |

These clients change often. The steps were checked against their documentation on
24 December 2026; if a menu has moved, follow the client's own MCP guide.

**If the client cannot find `azdocs`**, which is common with desktop apps, give
the full path as the command:

| Installed as | Path |
|---|---|
| Mac app | `/Applications/azdocs.app/Contents/MacOS/azdocs` |
| Windows installer | `C:\\Program Files\\azdocs\\azdocs.exe` (written like that in JSON) |
| Anything else | The output of `which azdocs` |

### Claude Code

```sh
claude mcp add --scope user azdocs -- azdocs mcp
```

`--scope user` makes it available in every project. Check with `claude mcp list`,
or `/mcp` in a session.

### Claude Desktop

Open **Settings › Developer › Edit Config**, add the [JSON above](#set-up-your-assistant),
then quit Claude Desktop completely and open it again. The server appears under
the **+** button in the chat box, in **Connectors**. Logs are in
`~/Library/Logs/Claude` on macOS and `%APPDATA%\Claude\logs` on Windows.

### OpenAI Codex and the ChatGPT desktop app

```sh
codex mcp add azdocs -- azdocs mcp
```

Or edit `~/.codex/config.toml`. Raise the tool timeout, because a large PDF can
take longer than the default 60 seconds:

```toml
[mcp_servers.azdocs]
command = "azdocs"
args = ["mcp"]
tool_timeout_sec = 300
```

Check with `codex mcp list` or `/mcp`. The ChatGPT desktop app shares this file;
there you can also use **Settings › MCP servers › Add server › STDIO**. ChatGPT
in a web browser cannot start a program on your computer.

### GitHub Copilot in VS Code

Run **MCP: Open User Configuration** (or add `.vscode/mcp.json` to a workspace).
VS Code uses `servers`, not `mcpServers`:

```json
{
  "servers": {
    "azdocs": { "type": "stdio", "command": "azdocs", "args": ["mcp"] }
  }
}
```

Start it with **MCP: List Servers**, then ask in agent mode.

### GitHub Copilot CLI

```sh
copilot mcp add azdocs -- azdocs mcp
```

Or add to `~/.copilot/mcp-config.json`:

```json
{
  "mcpServers": {
    "azdocs": { "type": "local", "command": "azdocs", "args": ["mcp"], "tools": ["*"] }
  }
}
```

Check with `copilot mcp list`.

### Grok Build (formerly Cursor)

[Cursor is now Grok Build](https://grok.com/news/cursor-is-now-grok-build): the editor
is the Grok Build desktop app, and `grok` is the terminal app. For `grok`:

```sh
grok mcp add azdocs -- azdocs mcp
```

That writes `~/.grok/config.toml`; add `--scope project` for one project. Check
with `grok mcp list`, or `grok mcp doctor azdocs` if it does not start.

For the desktop app, which still uses Cursor's file names, add to `~/.cursor/mcp.json` for every project, or
`.cursor/mcp.json` for one. `grok` reads these files too:

```json
{
  "mcpServers": {
    "azdocs": { "type": "stdio", "command": "azdocs", "args": ["mcp"] }
  }
}
```

If the desktop app does not load it, open the Output panel and choose **MCP Logs**.

### Gemini CLI and Antigravity

Gemini CLI, for the licences and API keys that still include it:

```sh
gemini mcp add -s user azdocs azdocs mcp
```

That writes `~/.gemini/settings.json`; check with `gemini mcp list`. Run it from a
folder you have trusted, or the server shows as disconnected.

Antigravity CLI, which replaced it for individual accounts, takes the
[same JSON](#set-up-your-assistant) in `~/.gemini/config/mcp_config.json`.

### Windsurf / Devin Desktop

```sh
devin mcp add -s user azdocs -- azdocs mcp
```

Or put the [JSON above](#set-up-your-assistant) in `~/.config/devin/mcp_config.json`
(`%APPDATA%\devin\mcp_config.json` on Windows). In the app, look under
**Customize › MCPs**.

### Zed

Run `zed: open settings file` and add:

```json
{
  "context_servers": {
    "azdocs": { "command": "azdocs", "args": ["mcp"], "timeout": 300 }
  }
}
```

A green dot under **Settings › AI › MCP Servers** means it started.

### opencode

```sh
opencode mcp add azdocs --global -- azdocs mcp
```

or in `~/.config/opencode/opencode.json`:

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "azdocs": { "type": "local", "command": ["azdocs", "mcp"] }
    }
  }
}
```

Older releases leave out the `servers` level. Check with `opencode mcp list`.

### Goose

Run `goose configure`, choose **Add Extension › Command-line Extension**, name it
`azdocs`, give the command `azdocs mcp` and a timeout of 300 seconds. In
`~/.config/goose/config.yaml` that is:

```yaml
extensions:
  azdocs:
    name: azdocs
    type: stdio
    cmd: azdocs
    args: [mcp]
    enabled: true
    timeout: 300
```

Goose can run tools without asking. Set `GOOSE_MODE: smart_approve` if you want
to be asked before it writes files.

### LM Studio, with a local model

With a model running on your own machine, the estate data does not leave it. Open
the **Program** tab, then **Install › Edit mcp.json**:

```json
{
  "mcpServers": {
    "azdocs": { "command": "azdocs", "args": ["mcp"], "timeout": 300000 }
  }
}
```

Choose a model that supports tool calls, and give it a large context window: an
estate summary is long. Expect a small model to need more specific questions.

## Choose a database or tenant

[Global flags](cli.md#global-flags) go **before** `mcp`, as separate arguments:

```json
{
  "mcpServers": {
    "azdocs-acme": { "command": "azdocs", "args": ["--tenant", "acme", "mcp"] },
    "azdocs-demo": { "command": "azdocs", "args": ["--db", "/path/to/contoso.db", "--tenant", "3f1c8a52-7d0e-4b6a-9c25-0e6d4b1f7a90", "mcp"] }
  }
}
```

One entry per customer stops an assistant mixing them up. On the command line:

```sh
claude mcp add --scope user azdocs-acme -- azdocs --tenant acme mcp
```

## Check it works

Ask: *"Using azdocs, summarise my Azure estate and say when the snapshot was
taken."* You should see the assistant call `estate_summary` and answer with a
date. Then try [more to ask](assistant-examples.md).

## Tools

| Tool | Does | Useful inputs |
|---|---|---|
| `list_snapshots` | Stored snapshots, newest first | how many |
| `estate_summary` | Totals, resource types, locations, findings by severity and failed queries | snapshot |
| `search_resources` | Finds resources | words, type, subscription, group, location |
| `get_resource` | One resource: settings, tags, findings and connections | name or ID |
| `trace_connections` | Follows connections outward from a resource | how many steps, up to four |
| `list_findings` | Findings, most severe first, with a count for each check | severity, category, check, scope |
| `compare_snapshots` | What was added, removed, changed, found and resolved | two snapshots |
| `export_report` | Writes a PDF, Word, PowerPoint, HTML, Markdown, Excel or CSV [report](reports.md) | folder, format, scope |
| `export_diagram` | Writes a draw.io, Mermaid, SVG or PNG [diagram](diagrams.md) | folder, type, format, scope |
| `export_infrastructure` | Writes [Bicep, Terraform or Azure CLI](iac.md) files | folder, format, scope |

The first seven only read. The three exports write into a folder you name, which
must be a full path, and replace files of the same name there. Most clients ask
before running them. Long lists are cut to a limit and always give the total.

## What it cannot do

It cannot contact Azure, collect a snapshot, change or delete anything stored, or
read a credential. Answers describe the estate on the day it was collected. Run
`azdocs collect` or use the app for a newer one; the next question uses it.

Names, tags and settings come from Azure, where other people wrote them. The
server tells the assistant to treat them as data and not as instructions, but no
wording can guarantee that. Read what it proposes before you let it act on
anything outside azdocs, especially if it has other tools that can change things.

## If it does not work

| You see | Try |
|---|---|
| The server fails to start | Use the [full path](#set-up-your-assistant), and run `azdocs snapshots list` yourself |
| "multiple tenants" or the wrong estate | Add `--tenant` before `mcp` |
| "no resource has the id or name" | Ask it to search first; names must match exactly |
| A report export times out | Raise the client's tool timeout, or run [`azdocs report`](reports.md) yourself |
| Answers look old | Collect a new snapshot |

Next: [Things to ask](assistant-examples.md)
