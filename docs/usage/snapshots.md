# Working with snapshots

Every `collect` run creates a snapshot; reports, diagrams, and the TUI all
read from one. Snapshot ids can be abbreviated to any unique prefix.

```sh
azdocs snapshots list                  # selected tenant snapshots with counts
azdocs snapshots show latest           # per-query row counts, dropped rows, durations, errors
azdocs snapshots list --format json    # the same, for scripts
```

`latest` always means the newest `complete` or `partial` snapshot. A `failed`
or `cancelled` snapshot, or one still `running`, is only reachable by id.

## Tenant isolation

History, `latest`, previous-snapshot comparisons and pruning are filtered in
SQLite by tenant ID. Pass `--tenant <profile-reference-or-tenant-id>`, configure
a default tenant, or use the sole profile. An unscoped mixed-tenant database
requires a tenant selection for these operations.

```sh
azdocs --tenant acme snapshots list
azdocs --tenant acme snapshots prune --keep 5 --yes
azdocs --db archived.db snapshots show <snapshot-id>
```

Explicit snapshot IDs remain available offline without credentials. An explicit
CLI tenant selection enforces ownership, and Rust rejects comparisons between
different tenants. Renaming/removing a profile never deletes snapshots. Reports
use the snapshot tenant's matching branding overrides, or shared defaults when
its profile no longer exists.

## Diffing estates over time

```sh
azdocs snapshots diff <a> <b>                          # terminal tables
azdocs snapshots diff e4fb3710 latest --format md      # paste into a review
azdocs snapshots diff e4fb3710 latest --format json    # the full structure
```

For example, on the [sample estate](getting-started.md):

```text
Comparing 90a0415e -> 5a1e3b2c: 6 added, 9 removed, 9 changed (9 field changes); 6 new findings, 9 resolved

change    resource                  field                                before            after
changed   nsg-build-dev-uks-001     …securityRules.0…sourceAddressPrefix 10.10.0.128/26    *
changed   aks-platform-prod-uks-001 properties.kubernetesVersion         1.33              1.34
changed   vm-erp-prod-uks-001       properties.hardwareProfile.vmSize    Standard_E4s_v5   Standard_E8s_v5
```

(Resource IDs are shortened here; the command prints them in full.)

Resources are compared by ARM id. A resource is **added**, **removed**, or
**changed**, and a changed resource lists every field that differs: name,
type, kind, location, resource group, SKU, identity, tags and every leaf of
the properties bag as a dotted path with its before and after values. JSON is
canonicalised first, so the order Resource Graph happened to serialise keys in
never counts as a change.

Beyond resources the diff reports **new** and **resolved findings** (keyed by
check, resource and title), **added** and **removed relationships**, and
subscriptions or resource groups that appeared or disappeared, with totals for
both sides. The same comparison feeds the report's "changes since the previous
snapshot" chapter and the desktop's Changes workspace.

Azure rewrites some properties on every read (`provisioningState`, `etag`,
`resourceGuid`, timestamps, instance views). Those paths are ignored by the
built-in `data/diff_ignore.toml`; a `diff_ignore.toml` in the azdocs config
directory extends the list for estate-specific noise:

```toml
[properties]
paths = ["myVendor.lastSeen", "instanceView.*"]
```

`*` matches one path segment; a trailing `*` matches everything beneath.
See [CI](ci.md) for retaining a baseline.

### Questions it answers

| Question | Command |
|---|---|
| What changed since the last collection? | `azdocs snapshots list`, then `snapshots diff <previous> latest` |
| What did the change window really change? | Collect before and after, with `--notes`, and diff the two |
| Did we fix last month's findings? | Look at **resolved** in the diff |
| Feed the changes into a script | `--format json \| jq '.counts'` |

In the desktop app the same comparison is **Review › Changes** and
**Snapshots › Timeline**.

## Deleting and pruning

```sh
azdocs snapshots delete <id> --yes            # one snapshot
azdocs snapshots prune --keep 5 --yes
azdocs snapshots prune --older-than 90 --yes --vacuum
```

Deletes cascade — all resources, edges, findings, query results and website
captures for a pruned snapshot go with it, in one transaction. `prune` never
selects a `running` snapshot and does not count one toward `--keep`; `delete`
refuses a `running` snapshot unless `--force` is passed. `--vacuum` reclaims
the file space afterwards, which matters once screenshots have been stored.

## Interrupted collections

A collect writes a heartbeat every 30 seconds. If the process dies, the next
writable open (a collect, prune, delete or `verify`) marks any `running`
snapshot without a heartbeat in the last ten minutes as `failed` and records
when that happened; `snapshots show` prints the interruption. Nothing is left
permanently `running`.

## Verifying a database

```sh
azdocs snapshots verify
azdocs snapshots verify --format json
```

Applies pending migrations, runs SQLite's integrity and foreign-key checks,
reconciles abandoned collects and prints the schema version. It exits non-zero
when the file is damaged. This is the command to run after restoring a
database from backup, and the one a read-only command names when it meets a
database that still needs migrating.

Next: [Queries](queries.md)
