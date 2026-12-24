# Collecting a snapshot

```sh
azdocs collect
```

Runs the selected query pack, including user overrides, and stores the results
as a new snapshot. With no filters, every loaded query runs; see the
[query reference](../reference/queries.md) for the built-in catalogue:

```mermaid
flowchart LR
    signin[Sign in] --> check[Check permissions] --> query[Run the queries] --> link[Work out how<br/>resources connect] --> save[(Snapshot)]
```

A typical run looks like this:

```sh
azdocs check                               # can the identity see what you expect?
azdocs collect --dry-run                   # which queries and subscriptions?
azdocs collect --notes "quarter-end review"
azdocs snapshots show latest               # rows, timings and errors per query
```

Choose a configured profile with `--tenant <reference>`. Collection performs the shared
[permission preflight](permissions.md) before live execution. Authentication
failures stop collection; broader-grant or incomplete-coverage warnings are
advisory. Each snapshot belongs to the selected tenant in the shared database.

Desktop collection then discovers website endpoints, supplements Front Door
evidence through ARM, and captures website screenshots. This stage has separate
progress and outcomes; the CLI does not capture websites. See
[Website screenshots](website-screenshots.md).

## Scoping and tuning

```sh
azdocs collect --subscriptions <id>,<id>       # specific subscriptions
azdocs collect --categories networking,security   # see the list below
azdocs collect --queries all_resources         # only named queries
azdocs collect --skip-queries orphaned_resources
azdocs collect --concurrency 2                 # gentler on ARG quota
azdocs collect --notes "pre-migration baseline"
azdocs collect --dry-run                       # show the plan; contacts nothing
azdocs collect --quiet --fail-on partial       # pipeline-friendly
```

`--subscriptions` values must be subscription UUIDs and `--concurrency` must be
between 1 and 64, the same rules the config file enforces. A credential that
can see no subscriptions stops before a snapshot is created.

The categories are `ai`, `analytics`, `arc`, `avd`, `compliance`, `compute`,
`cost`, `databases`, `governance`, `identity`, `integration`, `inventory`,
`monitoring`, `networking`, `operations`, `resilience`, `security` and
`storage`. `azdocs query list --category security` shows what each one runs.

Filters apply to the query pack; they do not automatically add dependency
queries. For example, omitting `all_resources` leaves the typed resource inventory
empty and limits derived relationships, required-tag checks and resource views.
Omitting `subscriptions` or `resource_groups` also reduces stored scope metadata.
For a full estate report, collect the complete pack.

## What Resource Graph cannot see

ARG indexes control-plane resources. Diagnostic settings, resource locks,
budgets, SQL auditing and TDE, blob soft-delete, Key Vault contents and the
full activity log are extension or data-plane objects it does not return, so no
query in the pack can check them and no report should be read as proving them.
See the [query reference](../reference/queries.md#blind-spots).

## Required-tag audit scope

`[audit] required_tags` is checked on every resource, on every resource group
(`tag_resource_groups`, default `true`) and optionally on subscriptions
(`tag_subscriptions`, default `false`). Group and subscription findings carry
the scope's ARM id and appear as estate-level findings in reports.

## Snapshot status

| Status | Meaning |
|---|---|
| `complete` | Every query succeeded |
| `warnings` | Inventory collected, but one or more finding checks failed; their evidence is unavailable |
| `partial` | An inventory query failed or inventory rows could not be ingested; the rest of the data is usable |
| `failed` | Everything failed, or the collect was abandoned and reconciled on a later open |
| `cancelled` | Stopped on request (Ctrl-C, or the desktop's Cancel) before every query ran; what finished is kept |

`complete`, `warnings` and `partial` snapshots resolve as `latest`. Per-query results
(row counts, rows ingest could not shape, durations, errors) are recorded —
inspect with `azdocs snapshots show <id>`. `--fail-on` decides which outcome
makes the command exit non-zero; see the [CLI reference](cli.md#exit-codes).

## Throttling

Resource Graph allows short bursts, then throttles. azdocs paces itself from
the quota headers ARG returns and honours `Retry-After` on 429s, so
`ARG throttled (429); backing off` warnings during collect are normal — the
throttled query fails if it exhausts its retries. Other query errors can also
produce warnings or a partial snapshot according to the missing evidence; if every selected query fails, the snapshot is failed.

Finding failures are never interpreted as passed checks. Their errors and exact
queries remain in collection coverage and snapshot details. `--fail-on partial`
retains strict behaviour and exits non-zero for warnings too. Existing snapshots
keep the status recorded when they were collected.

## Common recipes

| You want to | Run |
|---|---|
| Collect one tenant of several | `azdocs --tenant acme collect` |
| Refresh only the security checks | `azdocs collect --categories inventory,security` |
| Keep each customer in its own database | `azdocs --db acme.db --tenant acme collect` |
| Be gentle with a very large tenant | `azdocs collect --concurrency 2` |
| Fail a pipeline if anything was missed | `azdocs collect --quiet --fail-on partial` |

Keep `inventory` in a filtered run: without it there are no resources for the
findings, diagrams and required-tag checks to refer to.

Next: [Explore it](desktop.md) or [export reports](reports.md)
