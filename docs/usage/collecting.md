# Collecting a snapshot

[Usage](README.md) · [Connect to Azure](configuration.md) · [Snapshots](snapshots.md)

A **snapshot** is a copy of your estate as it was at one moment: resources,
settings, findings and how things connect. Everything else in azdocs works from
snapshots, so collect again whenever you want newer information.

## Collect

In the desktop app, choose **Collect snapshot**. In a terminal:

```sh
azdocs collect
```

A small estate takes a minute or two; a large one takes longer.

```mermaid
flowchart LR
    signin[Sign in] --> check[Check permissions] --> query[Ask Azure] --> link[Work out how<br/>things connect] --> save[(Snapshot)]
```

azdocs reads only. It asks Azure Resource Graph, Azure's search service for your
resources, a set of questions called the [query pack](../reference/queries.md).

## Check the result

```sh
azdocs snapshots show latest
```

| Status | Meaning | What to do |
|---|---|---|
| `complete` | Everything worked | Nothing |
| `warnings` | Resources are complete, but some checks could not run | Read the errors; those checks say nothing either way |
| `partial` | Some resources are missing | Look at the errors and collect again |
| `failed` | Nothing usable | See [troubleshooting](troubleshooting.md) |
| `cancelled` | You stopped it | Collect again when ready |

Reports and the app use the newest snapshot that is `complete`, `warnings` or
`partial`. In the app, **Snapshots › What was collected** shows the same detail.

## Collect less

```sh
azdocs collect --dry-run                                 # show the plan, contact nothing
azdocs collect --subscriptions <id>,<id>                 # some subscriptions
azdocs collect --categories inventory,security           # some kinds of check
azdocs collect --skip-queries orphaned_resources         # everything but one
azdocs collect --notes "before the migration"            # label it
```

The categories are `ai`, `analytics`, `arc`, `avd`, `compliance`, `compute`,
`cost`, `databases`, `governance`, `identity`, `integration`, `inventory`,
`monitoring`, `networking`, `operations`, `resilience`, `security` and
`storage`.

Always keep `inventory` in the list: it is the resources themselves. Without it
the findings, diagrams and tag checks have nothing to refer to. For a full report,
collect everything.

## Required tags

azdocs flags resources and resource groups missing the tags you require, by
default `environment` and `owner`. Change them in Settings, or in
[the configuration file](../reference/configuration-file.md):

```toml
[audit]
required_tags = ["environment", "owner", "costcenter"]
tag_resource_groups = true    # the default
tag_subscriptions = false     # the default
```

An empty list turns the check off.

## What it cannot see

Resource Graph holds configuration, not contents. It does not show diagnostic
settings, resource locks, budgets, SQL auditing and encryption, blob soft delete,
what is inside a Key Vault, or the full activity log. No report should be read as
proving anything about those. See [blind spots](../reference/queries.md#blind-spots).

## Throttling

Azure limits how fast it can be asked. `throttled (429); backing off` messages are
normal: azdocs slows down and tries again. On a very large estate,
`--concurrency 2` asks more gently.

## Websites

A collection from the desktop app can also
[photograph your websites](website-screenshots.md). The command does not.

Next: [Explore it](desktop.md) or [export reports](reports.md)
