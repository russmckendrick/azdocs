# Development

azdocs is a Cargo workspace: the library at the root, the program in `cli/`, and
the desktop window and website capture in `desktop/`. Install the
[source-build prerequisites](../usage/installation.md#from-source) first.
Run these commands from the repository root:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked                                  # library and command
cargo clippy --workspace --all-targets --features azdocs-cli/app,azdocs-cli/launcher --locked -- -D warnings
cargo test --workspace --features azdocs-cli/app --locked   # and the desktop app
cargo deny check                                     # cargo install cargo-deny --locked
```

Plain commands leave the desktop app out, so they need no graphics libraries.
CI uses the newest stable Rust, so a new release can fail Clippy on code that has not
changed. Run `rustup update stable` when CI reports a lint that you do not see.
Tests use synthetic fixtures and mocked HTTP; they do not need an Azure account.
Native credential and screenshot smoke tests are separate; see [Testing](testing.md).

For intentional golden changes, install `cargo-insta` with
`cargo install cargo-insta --locked`, then use `cargo insta review`.
Documentation checks are described in [Testing](testing.md).

| Page | Covers |
|---|---|
| [Architecture](architecture.md) | Modules, data flow, design decisions and offline boundaries |
| [Desktop app internals](gpui.md) | Running, profiling and maintaining the window; how one program is all three |
| [Map contract](desktop-relationships.md) | What a map must show, who owns which part, and how links are drawn |
| [Overview proposals](gpui-overview.html) | Interactive Azure service map, findings and subscription comparison studies |
| [Desktop review](gpui-review.md) | Findings, priorities and acceptance checks |
| [Website screenshots](website-screenshots.md) | Endpoint discovery, isolated native capture, saved evidence and offline exports |
| [Data model](data-model.md) | SQLite schema, migrations and snapshot diffing |
| [Azure display metadata](azure-metadata.md) | Friendly Azure values and the Microsoft refresh flow |
| [Testing](testing.md) | Test layers, fixture estate, goldens and documentation checks |
| [Contributing](contributing.md) | Recipes, style and crate gotchas |
| [Releasing](releasing.md) | Packaging, signing, GitHub Releases and Homebrew publishing |

Project policies: [Contributing](../../CONTRIBUTING.md),
[Security](../../SECURITY.md), [MIT licence](../../LICENSE) and
[Third-party notices](../../THIRD_PARTY_NOTICES.md).
