# Usage

The path from installation to a documented estate:

```mermaid
flowchart LR
    sp[Create read-only<br/>service principal] --> init[azdocs init]
    init --> check[azdocs check]
    check --> collect[azdocs collect]
    collect --> out{Explore}
    out --> report[azdocs report --format all]
    out --> diagram[azdocs diagram --type network]
    out --> iac[azdocs iac --format all]
    out --> browse[azdocs browse]
    out --> desktop["azdocs app"]
    out --> mcp["azdocs mcp"]
```

1. [Install](installation.md) the binary
2. [Configure](configuration.md) a read-only service principal
3. [Collect](collecting.md) a snapshot
4. Explore in the [desktop app](desktop.md), export [reports](reports.md),
   [diagrams](diagrams.md), and [Infrastructure as Code](iac.md), or [browse](tui.md) interactively.
   Let an [AI assistant](mcp.md) answer questions from it
5. [Diff snapshots](snapshots.md) over time, extend the [query pack](queries.md), wire it into [CI](ci.md)

No Azure subscription to hand? [`azdocs sample`](cli.md#sample) writes a made-up estate to explore.

Capture [website screenshots](website-screenshots.md) from the desktop and include them in offline exports.

The [command-line reference](cli.md) lists global flags, environment variables,
machine-readable output and exit codes.

Stuck? See the [FAQ](faq.md) and [troubleshooting](troubleshooting.md).
[Data on disk and uninstalling](data-and-uninstall.md) lists every file
azdocs writes and how to remove it.

See [permission diagnostics](permissions.md) for connection tests and the limits of read-only RBAC evidence.
