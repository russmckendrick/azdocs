# Testing

```sh
cargo test --locked                 # library and command; HTTP uses local mocks
cargo test --locked -p azdocs-gpui  # the desktop window, without opening one
cargo test --test collect_test      # one integration suite
cargo insta review                  # accept intended golden changes
INSTA_UPDATE=always cargo test      # regenerate all goldens (eyeball the diff!)
```

## Layers

```mermaid
flowchart TD
    subgraph mocked["HTTP mocked (wiremock)"]
        auth_t[token flow]
        arg_t[pagination, 429/5xx retry]
    end
    subgraph fixtures["Fixture-driven (in-memory SQLite)"]
        ingest_t[ingest + store]
        extract_t[edge extractors]
    end
    subgraph golden["Golden files (insta)"]
        report_t[report pages]
        diagram_t[mermaid + drawio + SVG/PNG]
    end
    tui_t[TUI TestBackend buffers]
```

| Layer | Approach | Where |
|---|---|---|
| HTTP (auth, ARG) | wiremock: token flow, `$skipToken` chains, 429/5xx | `tests/arg_client_test.rs` |
| Ingest/store | Fixture JSON → in-memory SQLite → assertions | `tests/collect_test.rs` |
| Edge extractors | Pure-function tests incl. adversarial inputs (nulls, mixed-case ids, cross-sub peerings) | `src/collect/extractors.rs` |
| Reports/diagrams | insta goldens from the fixture estate | `tests/report_golden_test.rs`, `tests/diagram_golden_test.rs` |
| draw.io XML | Structural re-parse: well-formed, unique ids, resolving refs | `tests/diagram_golden_test.rs` |
| Diagram geometry | Summary canvases obey the page-width/height budget; every connector segment is axis-aligned; routes are deterministic | `src/diagram/svg.rs`, `src/diagram/route.rs`, `src/diagram/page.rs` |
| TUI | `TestBackend` buffer snapshots + key-event sequences | `tests/tui_test.rs` |
| Maps | Pure-function tests over a synthetic 1,000-resource estate: drawn + folded + aggregated always equals total, deterministic output, fan-out folding, scope filters counted | `src/topology/mod.rs` |
| Desktop window | GPUI's test platform: opens the workspaces, clicks, types and checks what is shown and laid out | `desktop/gpui/src/shell/tests.rs`, `desktop/gpui/src/explorer/tests.rs` |
| The sample estate | Contoso rendered, then read back: names, references, addresses and history | `tests/sample_estate_test.rs`, `tests/sample_kql_test.rs`, `cli/tests/sample_command.rs` |
| The sample's websites | Contoso's pages built from their content file, served locally and photographed again; needs a graphical session | `cli/tests/sample_websites.rs` (ignored by default) |
| The program | The real executable: config output, and the MCP server spoken to in JSON-RPC | `cli/tests/config.rs`, `cli/tests/mcp.rs` |
| Website capture | The real executable photographing a local site; needs a graphical session | `cli/tests/capture.rs` (ignored by default) |
| Updates | Release answers, downloads and checksums against a local server, and replacing an unsigned app. Two ignored tests ask GitHub, and install a copy of a signed app named by `AZDOCS_SIGNED_APP` | `src/update.rs` |

What to check by eye on a map is in the
[map contract](desktop-relationships.md#tests-and-review).

## The fixture estate

`tests/common/mod.rs` seeds the canonical estate every golden test renders:
two subscriptions, peered hub/spoke VNets with a firewall, VPN gateway,
NAT gateway and private DNS zone, a VM with NIC, public IP, availability
set and customer-managed disk encryption, an application gateway in front
of it, a storage account and key vault with VNet rules, a private endpoint
→ SQL server with a database child, AKS with its node scale set in the
managed node group, a PostgreSQL flexible server, a Container Apps
environment, monitoring plumbing (data collection rule, Application
Insights, metric alert, backup vault) and a web app on its plan carrying a
user-assigned identity. One row per finding query is stored, so every
check the Findings report explains has an occurrence.

`seed_estate` writes that estate as one snapshot. `seed_history` first
writes an **older sibling** (no private endpoint or SQL server yet, a
smaller VM, public blob access still off, a test disk that has since gone)
so the report goldens carry a real "changes since the previous snapshot"
section and a two-point trend. `tests/extractor_coverage_test.rs` fails
if the fixture ever stops producing one of the thirteen edge kinds or if
the history stops describing that change set.

**When you add a feature, extend the fixture so goldens exercise it**, then
regenerate and review. `cargo insta` is optional; without it, write every
new golden at once and read the diffs before accepting:

```sh
INSTA_FORCE_PASS=1 INSTA_UPDATE=new cargo test --test report_golden_test --test diagram_golden_test
git diff --no-index tests/snapshots/x.snap tests/snapshots/x.snap.new   # the diff IS the review
for f in tests/snapshots/*.snap.new; do mv "$f" "${f%.new}"; done
```

The Markdown golden covers every page `render_pages` emits, so a new
category or resource group cannot ship unreviewed; the site, CSV and
workbook-structure goldens sit beside it.

## Rules for stable goldens

- Sort every output collection (by name, then id).
- Volatile values (snapshot uuids, timestamps) are normalised by insta filters
  in the test setup — extend the filters rather than embedding volatility.

## Configuration and tenant regression tests

- `tests/configuration_test.rs`: comment preservation, external revision conflicts,
  migration/backups, rollback on secret failures, redaction, inheritance and paths.
- `tests/tenant_store_test.rs`: mixed-tenant latest/history/deletion, explicit
  offline snapshot IDs and cross-tenant comparison rejection.
- `tests/permission_diagnostics_test.rs`: mocked Reader/custom roles, mixed grants,
  per-block exclusions, data-plane grants, inherited/group/narrower scopes,
  conditions, pagination, partial failures, throttling and authentication errors.
- `tests/credential_store_test.rs`: ignored by default; writes, verifies and
  deletes an isolated UUID entry in the native store. It never uses user secrets.

```sh
cargo test --test credential_store_test -- --ignored
```

Run native storage smoke tests on each supported OS with an unlocked native
store. Linux needs a session D-Bus and Secret Service (for example GNOME Keyring).
CI exercises these separately from the offline suite.

Settings review covers 1440×900 and 980×680, light and dark modes, first-run and
invalid-file states, draft testing, inherited/empty overrides, Save/Discard,
keyboard focus and scrolling all the way to advanced branding fields. The
header and action bar must remain reachable and no real secret may be captured.

Config changes should not change report goldens unless report content was intended.

## Documentation

Python 3.11+ is required for the documentation checker. From the repository root:

```sh
python3 docs/development/tools/check_docs.py
python3 docs/development/tools/build_design_sheet.py --check
```

The checker validates local Markdown/HTML links and anchors, parses TOML examples,
and compares the query catalogue's names, counts and category chart with the
actual TOML pack. It is offline; it does not claim external URLs or live KQL were
tested. CI runs both documentation checks on Linux.
