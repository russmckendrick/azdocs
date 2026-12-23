## What changed

<!-- One paragraph: the behaviour before, the behaviour after, and why. -->

## Checks run

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets --features azdocs-cli/app --locked -- -D warnings`
- [ ] `cargo test --workspace --features azdocs-cli/app --locked` (goldens reviewed, not regenerated blindly)
- [ ] `cargo deny check`
- [ ] `python3 docs/development/tools/check_docs.py`

## Notes for the reviewer

<!-- Golden diffs worth a look, a live-tenant check that cannot run in CI, a decision that needs a second opinion. -->
