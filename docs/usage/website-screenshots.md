# Website screenshots

Collecting a snapshot in the desktop app automatically captures the initial page of websites associated
with Static Web Apps, App Service, Application Gateways and Azure Front Door.
The images are saved in the selected SQLite snapshot. Capture progress and
failures are separate from Azure's complete/partial collection outcome.

## In short

1. Open the desktop app and choose a snapshot.
2. Go to **Snapshots › Website screenshots**.
3. Choose **Capture all websites**.
4. Export any report: the pictures go with it.

Capture visits your websites from your computer, so they will see the request,
and pages behind a sign-in show the sign-in page. Only capture estates you are
allowed to probe.

## Capture and review

**Snapshots › Website screenshots** is a gallery of every website in the open snapshot,
with the ones that have no picture under those that do. Select a picture for its address,
capture time and resource. **View full image**, or a double-click, enlarges it; the arrows
step to the next one and Escape closes it. **Save PNG** writes the original 1440 × 900
image using the system save dialog. **Refresh screenshot** replaces an image
only after a successful capture. A resource's own **Website screenshots** section shows
the same pictures.

**Capture all websites** and **Retry missing or failed** are at the foot of the gallery,
for the open snapshot. **Collect snapshot** can do the same at the end of a collection.
You can leave either page while work continues. Requests are sequential, with a 30-second deadline per URL,
document readiness and a two-second settling period. Live feedback shows completed queries, stored rows, collection stages, elapsed time,
and the current URL with saved/failed/remaining counts. The completion summary
stays in the dialog until the next collection. The capture time can be later
than the Azure audit time. A failed or cancelled refresh retains the previous PNG,
its original capture time and final URL, alongside the latest attempt outcome.
An interrupted batch is marked when the database next opens.

Capture uses the machine's network access, including internal sites reachable
through a VPN. Sessions start without existing browser cookies or sign-in state.
No sign-in automation or Azure credentials are supplied to websites. A rendered
login page, access-denied page or HTTP error page is useful evidence and is saved;
DNS, certificate, navigation and timeout failures are recorded separately.
Downloads, popups, device permission requests and non-HTTP(S) navigation are denied.

Screenshots use the web engine that comes with your system (WebKit on macOS,
WebView2 on Windows, WebKitGTK on Linux), so no browser or driver is installed.
How capture is isolated is described for developers in the
[capture pipeline](../development/website-screenshots.md).

## Which endpoints are included

| Service | Evidence |
|---|---|
| Static Web Apps | Default hostname and stored custom domains |
| App Service and deployment slots | Default hostname and bound hostnames; SCM/Kudu excluded |
| Application Gateway | Listener hostnames, explicit HTTP/HTTPS protocol and frontend port |
| Front Door Classic | Frontend hostnames and enabled routing-rule protocols |
| Front Door Standard/Premium | Default endpoint hostnames, custom domains and route associations |

Captures use `/`, prefer HTTPS, and use HTTP for explicitly HTTP-only listeners
or routes. Duplicate URLs share one PNG per snapshot while keeping all resource
associations. Wildcard/unnamed listeners, stopped or disabled endpoints, invalid
hostnames and missing evidence remain visible as skipped records.

Desktop collection supplements Front Door Resource Graph properties with
paginated read-only management API requests for custom domains and routes. It
reuses the configured token provider and Reader access. Responses and lookup
failures are stored separately from ARG results. Older snapshots can capture
hostnames already present in their evidence; collecting a fresh snapshot is
necessary to discover missing Front Door domain evidence.

## Offline exports

HTML embeds PNG bytes in the self-contained report. The HTML site writes local
`websites/*.png` assets and associates galleries with resource-group pages.
The **Infrastructure** and **full** reports have a websites section with the saved
screenshots, in PDF, Word and PowerPoint. Each picture carries its address and when it
was captured, and websites without a picture are listed. Excel has a Websites sheet.

Exporters read stored evidence only; they never contact Azure or websites.
The CLI has no capture command, but it can export screenshots saved by the desktop.
The sample estate has pictures of a mock-up of each website. The addresses are made up, so
the app will not photograph them. See [the sample estate](../development/sample-estate.md#websites).
