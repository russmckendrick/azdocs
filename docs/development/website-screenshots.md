# Website screenshot pipeline

```mermaid
flowchart LR
    ARG[Stored resource properties] --> discover[Rust endpoint discovery]
    ARM[Read-only Front Door domains and routes] --> evidence[Separate management evidence]
    evidence --> discover
    discover --> store[(SQLite snapshot)]
    store --> coordinator["azdocs capture-host<br/>one address at a time"]
    coordinator --> native[Isolated native webview]
    native --> store
    store --> preview[On-demand desktop PNG]
    store --> context[ReportContext]
    context --> offline[Offline HTML / site / PDF / DOCX]
```

`src/collect/websites.rs` owns deterministic discovery and `WebsiteManagement`.
Pagination targets must remain on the management origin and within the requested
resource path before any bearer token is attached. HTTP redirects are disabled;
429/5xx retries are bounded. Management evidence lives outside ARG query runs.

Migration 3 appends snapshot-owned endpoint associations, management evidence and
URL-keyed capture records. SQL stays in `src/store/websites.rs`. Successful fields
and PNG bytes are updated together; failed attempts update only attempt fields.
Foreign keys cascade snapshot deletion. Startup marks abandoned running records
interrupted. The desktop loads one PNG at a time on demand. Normal report construction loads stored bytes once.

A webview needs a process's main thread, and the desktop window already has its
own. So the window starts this same program again as `azdocs capture-host`, a
command hidden from help. The request is one line of JSON on stdin; closing stdin
cancels it; the summary is one line of JSON on stdout.

[`cli/src/app/capture.rs`](../../cli/src/app/capture.rs) picks the addresses and
saves the results. It refuses any address that was not discovered in the snapshot.
[`desktop/capture/`](../../desktop/capture/) takes the pictures and knows nothing
about azdocs: it owns the deadline, readiness, isolation and platform code, using
`tao` and `wry`. macOS uses `WKWebView.takeSnapshot`, Windows uses WebView2
`CapturePreview`, Linux uses WebKitGTK in an off-screen window. Wry's macOS
callbacks depend on its own navigation delegate, so the restrictive capture
delegate evaluates scripts through WebKit directly.

Every page is private and opens blank, so the policies are in place before any
remote code runs. Permission prompts, sign-in dialogs, client certificates,
downloads, new windows and non-web addresses are refused.

`src/report/websites.rs` supplies resource associations, galleries and raster
blocks. The shared `PrintDocument::reference` owns screenshot placement; PDF and
DOCX use the same block with column-sized proportional images. The assessment
path does not emit these blocks. Every export remains offline.

`src/report/metadata.rs` selects operational settings using
`data/reference_fields.toml` and emits shared `MetadataGroup` rows. Both native
renderers use a fixed one-third/two-thirds column grid and spanning section
headings. Website links use the same column
alignment and full, wrapping URLs after the resource's screenshot gallery.

## Verification

In a graphical session on each supported desktop system:

```sh
cargo test --locked -p azdocs-cli --features app --test capture -- --ignored
# Headless Linux CI uses a virtual display:
xvfb-run -a cargo test --locked -p azdocs-cli --features app --test capture -- --ignored
```

The test serves a local site to the real program and checks painted pixels, a
delayed image, JavaScript, a redirect, an HTTP error page, clean cookies,
cancellation, and that an unknown address is refused. CI runs it on macOS,
Windows and Linux. No Azure credentials are needed.

For manual acceptance, check that keyboard focus remains in the original app,
exercise TLS/DNS failures and VPN sites, and verify preview/refresh/save/cancel
at 1440 × 900 and the minimum 960 × 590 window in both themes. Windows and Linux
must be checked on those systems; a macOS build does not establish either.
