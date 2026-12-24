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

## Look at them

**Snapshots › Website screenshots** shows every website in the open snapshot.
Those without a picture are listed underneath, with the reason.

| To | Do this |
|---|---|
| Photograph everything | **Capture all websites** |
| Try the ones that failed | **Retry missing or failed** |
| See one full size | Double-click it; the arrows step through |
| Keep a copy | **Save PNG** |
| Take one again | **Refresh screenshot**; the old picture stays if it fails |

## Good to know

- Websites are visited one at a time, each given 30 seconds.
- They are reached from your computer, so internal sites work over a VPN.
- No cookies, sign-in or Azure credentials are sent. A sign-in or error page is
  saved as it appears, which is useful to know.
- Downloads, pop-ups and permission requests are refused.
- A picture can be newer than the snapshot's data; each shows when it was taken.
- It uses the web engine that comes with your system, so nothing extra is
  installed. Developers can read about the
  [capture pipeline](../development/website-screenshots.md).

## Which websites are found

| Service | Addresses used |
|---|---|
| Static Web Apps | Default and custom domains |
| App Service and slots | Default and bound host names, not the admin (Kudu) site |
| Application Gateway | Listener host names |
| Front Door (Classic, Standard, Premium) | Front-end, endpoint and custom domains |

Each is visited at `/`, with HTTPS unless it only listens on HTTP. Wildcard,
stopped and invalid addresses are listed as skipped. For Front Door, collect a new
snapshot in the app so that custom domains are found.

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
