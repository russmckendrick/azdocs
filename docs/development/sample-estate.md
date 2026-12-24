# The sample estate

The desktop app opens on Contoso when there is no database yet, and
`azdocs sample` writes the same estate to a file. Contoso is Microsoft's own
fictional company: headquarters in Paris, offices in every region, and
subscriptions split by region and purpose. It has about 340 resources in 14
subscriptions, and six snapshots that begin with a hurried migration.

It is described in two data files. No Rust changes are needed to edit them.

| File | Says |
|---|---|
| [`data/sample/contoso.toml`](../../data/sample/contoso.toml) | What the company has, where, and how that changed |
| [`data/sample/services.toml`](../../data/sample/services.toml) | What Azure returns for each service unless the estate says otherwise |
| [`data/sample/websites/content.toml`](../../data/sample/websites/content.toml) | What each of its websites says |

```mermaid
flowchart LR
    estate[contoso.toml] --> render[src/sample/]
    services[services.toml] --> render
    render --> tables[Resource Graph's tables<br/>one set for each snapshot]
    pack[queries/] --> kql
    tables --> kql[src/sample/kql/]
    kql --> ingest[The usual ingest,<br/>edges and audits]
    ingest --> db[(An ordinary database)]
```

Nobody types a finding in. The renderer makes the rows Azure Resource Graph
would return, and a small offline reader of KQL runs the real
[query pack](../reference/queries.md) over them. A storage account that allows public access
gets its finding because the query found it, so a new query applies to the
sample the day it is added.

## Look at a change

```sh
azdocs sample contoso.db --estate data/sample/contoso.toml
azdocs app contoso.db
```

`--estate` reads the file as it is now, with no rebuild. `--date 2026-12-01` dates
the newest snapshot; the others count back from it. `services.toml` is built in, so
a change there needs `cargo run -- sample contoso.db`.

## Add a service

1. Add its type to `services.toml` with sensible, secure settings. `prefix` is the
   abbreviation Microsoft gives its names.
2. Use it in a group in `contoso.toml`.
3. Give it a name in `data/display_names.toml` and an icon in
   `data/icon_mapping.toml`, if it has none.
4. Run `cargo test --test sample_estate_test`.

```toml
# services.toml
[types."Microsoft.Search/searchServices"]
prefix = "srch"
sku = { name = "standard" }
properties = { publicNetworkAccess = "Disabled", replicaCount = 3 }

# contoso.toml, under its [[groups]]
[[groups.resources]]
type = "Microsoft.Search/searchServices"
name = "srch-knowledge-prod-sdc-001"
```

Settings in the estate are laid over the ones in `services.toml`. `"(unset)"`
removes one. Things that always come together, such as a virtual machine with its
disk and network card, are a `part`: `vm`, `spoke`, `pep` or `private_dns`.

## Placeholders

| Write | For |
|---|---|
| `{name}`, `{location}`, `{group}` | The resource's own, or a parameter of its part, set or `each` |
| `{id:vnet-hub-prod-uks-001}` | The ARM id of another resource. A name that does not exist is an error |
| `{group:…}`, `{subscription:…}` | The id of a resource group or subscription |
| `{uuid:any words}`, `{hash:any words}` | An id that is the same every time for the same words |
| `{date:19}` | A date, in days from the newest snapshot |
| `{taken:-1.5}` | A date, in days from the snapshot it is in |

Use dates in this form. A certificate that expires in `{date:19}` is always about to
expire, whenever the sample is opened.

## Change the history

The estate as written is the newest snapshot. Each `[[snapshots]]` entry says what
was different before it:

```toml
[[snapshots]]
key = "private-access"
days_ago = 63
notes = "Databases, storage and key vaults moved behind private endpoints"
adds = ["pep-*", "privatelink.*"]        # the first snapshot to have these
removes = ["group:rg-support-*"]         # the one before was the last to have these
failed = { resource_health = "…" }       # a query that failed, and what Azure said

[[snapshots.was]]                        # how these were until this snapshot
match = ["stwebprod*", "kv-*-prod-*"]
properties = { publicNetworkAccess = "Enabled" }
```

`*` stands for any text. `group:`, `subscription:` and `type:` match those instead of
a name. A pattern in `was` leaves child resources alone: `vm-web-*` is the machines and
not their extensions, which `vm-web-*/*` matches. A pattern that matches nothing is an
error, so a rename cannot quietly undo part of the story.

`[[records]]` holds rows of Resource Graph's other tables: policy, Defender,
role assignments, Advisor, backup and service health.

## Websites

Each web address in the estate has a page: the public site, the shop in three
currencies, its staging slots, and the development and test sites. The words are in
`content.toml`, one `[[pages]]` entry for each address. `page.html`, beside it, draws
them in the desktop app's own colours, which it reads from `tokens.css`.

The sample carries a picture of each in `data/sample/websites/pictures/`. After changing
the words or the look, photograph them again on a Mac, or on Windows or Linux with a
desktop session:

```sh
cargo test -p azdocs-cli --features app --test sample_websites -- --ignored
```

It builds the pages, serves them from this machine and photographs them with
`azdocs capture-host`, as the app does for a real estate. No page is ever published, and
nothing asks the real addresses, which may belong to someone.

A new web address in `contoso.toml` needs a page too. The tests fail until it has a
picture.

## The website

[azdocs.cloud](https://azdocs.cloud) shows Contoso and nothing else. Its build compiles
azdocs, writes the sample and exports what each page needs: reports, workbooks, code,
the database, [the network and photographs of the app](gpui.md#drive-the-app-from-a-script),
and answers from the MCP server.
A change here therefore reaches the site the next time it is built.

The site names a few resources, such as `nsg-build-dev-uks-001`. If one of them goes, or a
setting it describes takes another value, the site's build stops and says which. The
fix is in `src/data/story.json` in the website's repository.

## Names

Names follow the Cloud Adoption Framework: type, workload, environment, region and
instance, as in `vnet-finance-prod-uks-001`, with
[Microsoft's abbreviations](https://learn.microsoft.com/azure/cloud-adoption-framework/ready/azure-best-practices/resource-abbreviations)
and Azure Backup's region codes. `azdocs sample` notes any name that begins otherwise.

## What the tests check

[`tests/sample_estate_test.rs`](../../tests/sample_estate_test.rs) reads the rendered
database. It checks that:

- the estate grows while its findings fall, with something left at every severity
- every name follows the framework and every type has a name and an icon
- every id refers to a resource in the same snapshot
- no two networks overlap and no two network cards share an address
- two renders with the same date are the same

[`tests/sample_kql_test.rs`](../../tests/sample_kql_test.rs) checks that every built-in
query runs offline. Its ignored test compares the offline reader with a real
collection. It prints query names and counts, never what is in them:

```sh
AZDOCS_COMPARE_DB=path/to/azdocs.db cargo test --test sample_kql_test -- --ignored --nocapture
```

A query that uses KQL the reader does not know fails that first test and names the
part it could not read. Add it in [`src/sample/kql/`](../../src/sample/kql/).

The desktop app's own tests use a small estate of their own,
`desktop/gpui/tests/fixtures/estate.json`, so that editing Contoso does not break them.
