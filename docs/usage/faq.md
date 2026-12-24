# Frequently asked questions

## Does azdocs change anything in Azure?

No. Collection uses Azure Resource Graph and a few read-only ARM calls with a
Reader identity; there is no write path. See
[permission diagnostics](permissions.md).

## Do reports need network access?

No. Every report, diagram and the desktop explorer read the local SQLite
snapshot only. Collection and website capture are the only steps that go
online. See [reports](reports.md).

## Why does `latest` skip a snapshot I can see in the list?

`latest` and "the previous snapshot" resolve only to `complete` or `partial`
snapshots. A `failed`, `cancelled` or still-`running` snapshot has to be named
by id. See [snapshots](snapshots.md).

## The report says "Showing 20 of 300 rows". Where is the rest?

Reports stop tables at `[report] max_evidence_rows` and say so. Export with
`--everything` to print every row; the CSV and Excel exports and the snapshot
database also hold everything. See
[reports › include everything](reports.md#include-everything).

## A finding names a resource that is not in the inventory. Is that a bug?

No. Some checks report on subscriptions, assessments or resources outside the
collected scope; the report keeps them as unresolved occurrences rather than
dropping evidence. See [collecting](collecting.md).

## The diff calls every resource "changed". Why?

Azure rewrites some properties on every read. The built-in noise list in
`data/diff_ignore.toml` covers the usual ones; add estate-specific paths in
`<config dir>/azdocs/diff_ignore.toml`. See [snapshots](snapshots.md#diffing-estates-over-time).

## Can I run it against Azure Government or Azure China?

Yes: set `cloud = "usgov"` or `cloud = "china"` in the configuration or a
tenant profile. See [configuration](../reference/configuration-file.md#sovereign-clouds).

## Where does my client secret go?

Into the OS credential store, or nowhere at all when a profile references an
environment variable. It is never written to the configuration file by
`init` or the desktop. See [configuration](configuration.md) and
[data on disk](data-and-uninstall.md).

## Windows says "Windows protected your PC" when I run the installer

SmartScreen builds trust in each new file as people download it, so even a signed
installer can be flagged for a few days after a release. A release note says if a
build is unsigned. Verify the checksum or attestation and choose *More info › Run
anyway*. See [installation](installation.md#windows-smartscreen).

## Do I need a desktop to use it?

No. The command, the [terminal browser](tui.md) and every export work on a server
or over SSH. Only the desktop window and website screenshots need a graphical
session.

## Can one installation handle several customers?

Yes. Add a named tenant for each. Their history stays separate in one database, or
use `--db` to keep a file for each. See [configuration](configuration.md).

## Which AI assistants work with it?

Any that can run a local [MCP](https://modelcontextprotocol.io/) server. See
[AI assistants](mcp.md) for setup in the common ones, including how to keep
everything on your own machine with a local model.

## Does azdocs send my data to an AI service?

No. azdocs sends nothing to any AI service. If *you* connect an assistant, what it
reads goes to whoever runs that assistant's model. See [AI assistants](mcp.md).

## How often should I collect?

As often as you want to see change. Monthly suits reporting; before and after a
big change suits review. Old snapshots can be [pruned](snapshots.md#deleting-and-pruning).

## How do I remove everything?

See [data on disk and uninstalling](data-and-uninstall.md).

Next: [Troubleshooting](troubleshooting.md)
