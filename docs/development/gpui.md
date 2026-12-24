# Desktop app internals

[Development](README.md) · [Using the app](../usage/desktop.md) · [Map contract](desktop-relationships.md) · [Review notes](gpui-review.md)

The window is a library, [desktop/gpui](../../desktop/gpui/), drawn with
[GPUI](https://gpui.rs) through GPUI Kit. It is not a program of its own: the
`azdocs` program in [cli/](../../cli/) includes it behind the `app` feature.

## Run locally

Use the [source build prerequisites](../usage/installation.md#from-source).

```sh
cargo run --locked -p azdocs-cli --features app -- app
cargo run --locked -p azdocs-cli --features app -- app /path/to/azdocs.db
```

On macOS, build the bundle to try what Finder does:

```sh
FEATURES=dev-stats ./scripts/bundle-macos.sh debug
open target/bundle/azdocs.app
```

Quit the app before rebuilding: `open` brings a running copy forward.

## How one program is all three

| Started by | What runs |
|---|---|
| Finder, the Dock or `open` | `Info.plist` sets `AZDOCS_LAUNCH=app`; `main` sees it, clears it and opens the window |
| `azdocs app` inside a bundle | Hands over to that bundle with `open`, so the terminal comes back and a running app is reused. With `--config`, `--db` or a path it opens the window itself, since `open` cannot carry them |
| `azdocs app` elsewhere | Opens the window in this process |
| Windows Start menu | `azdocs-launcher.exe`, which starts `azdocs.exe app` without a console window |
| `azdocs mcp` | The [MCP server](../usage/mcp.md) |
| The window, to photograph a website | `azdocs capture-host`, hidden from help; see [website screenshots](website-screenshots.md) |

The window and the webview both need the main thread, so `main` handles those
modes before it starts the async runtime the other commands use.

## Diagnose animation stutter

Build with the `dev-stats` feature to include GPUI’s frame profiler, for
example `cargo run --locked -p azdocs-cli --features dev-stats -- app`. Released
builds leave the profiling controls out. The overlay starts hidden. No
timing data leaves the process.

Use **Settings › Diagnostics**, the app menu or **Command Shift P** to cycle
between compact, detailed and hidden. The readout is a thin line under the
workspace, so it leaves the window controls accessible. Use **Command Shift 0** to clear
the sample before repeating a gesture. Other platforms use Control in place
of Command.

| Reading | How to interpret it |
|---|---|
| FPS | Rate of new frames submitted by this window. GPUI records when each submission finishes. FPS divides the number of intervals by their elapsed time over up to one second of motion. |
| Last | No new qualifying intervals in the last 200 ms sample. The result stays visible so you can read it after a short zoom. |
| ≈ dropped | Estimated refresh slots missed during motion. A 50 ms gap at 60 Hz represents about two missed slots. The meter carries fractional timing differences across a burst to reduce jitter. |
| Hz | Display refresh rate reported to GPUI. An unknown rate leaves drops unavailable. Adaptive displays may report their maximum, so intentional changes in refresh rate can appear as misses. |
| Max gap | Longest measured gap between submissions since reset. Useful for a single hitch in an otherwise fast animation. |
| Draw, P90, P99 and Max | Latest sampled CPU draw time and the 90th percentile, 99th percentile and maximum of up to 1,000 recent draw times in milliseconds. |
| Frames | New submissions observed while the meter is open, including isolated draws. This count survives a timing reset. |

The [meter](../../desktop/gpui/src/shell/pacing.rs) samples GPUI’s foreground
journal five times a second. It measures active animation intervals and
closely spaced input-driven redraws. Idle gaps and re-submission of an
unchanged scene do not count. Hiding the meter ends the session. A change
in the reported refresh rate starts fresh pacing counters. GPUI does not
report final compositor scan-out, so the drop count is an estimate.

For a quick check, open Regions, reset, zoom twice and let the globe settle.
Compare **Max gap** with **Max** draw. A high gap alongside short draws calls
for checking scheduling, submission and display cadence. Long draws warrant
profiling layout and paint. Repeat the same gesture with the meter hidden
to check whether instrumentation affects the result.

For a repeatable CPU comparison, run the following.

```sh
cargo test --locked -p azdocs-gpui --features dev-stats unit_workspace_frame_probe -- --ignored --nocapture
```

The probe uses the Contoso fixture at 1380 × 750 and names each
[view](../usage/desktop.md#find-your-way-around) as it draws it. Compare the same machine, window size and build profile.

## Maintain and verify

The group and topology builders (`src/topology/`), governance analysis and map
projection come from the library. The app adds layout and drawing:
[`shell/maps/explore/layout.rs`](../../desktop/gpui/src/shell/maps/explore/layout.rs)
places diagrams and `route.rs` beside it routes connectors. Colours come from
[`tokens.css`](../../desktop/gpui/assets/tokens.css), read at start-up. The
app uses the system typeface on macOS and Windows and the embedded Inter
elsewhere; the Azure artwork and the label pack are embedded too.

With no database open, [`sample_estate.rs`](../../desktop/gpui/src/sample_estate.rs) renders
[Contoso](../reference/sample-estate.md) into a temporary file, dated this morning, and removes
it when the app quits. From there it is an ordinary database. `Estate::path` is `None`
for it, which stops what would need a file of the user's or a real website.
The app's tests open `tests/fixtures/estate.json` in its place.

```sh
cargo clippy --locked -p azdocs-gpui --all-targets -- -D warnings
cargo test --locked -p azdocs-gpui
```

GPUI Kit is pinned to an exact version because GPUI's API still moves. Read its
release notes, then run the app as well as the tests after changing it.
