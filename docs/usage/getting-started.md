# Getting started

[Usage](README.md) · [Installation](installation.md) · [Connect to Azure](configuration.md)

Try azdocs on a made-up company first, then point it at your own estate.
[Install it](installation.md) before you start.

## Part 1: look around without Azure

The sample estate is **Contoso**: about 340 resources in 14 subscriptions, with
six snapshots over five months. Nothing in it is real and nothing is contacted.

### In the desktop app

Open azdocs before you have configured a tenant. The app starts on **Settings ›
Tenants**; choose any other place in the sidebar and you are looking at Contoso.

1. **Overview** shows what needs attention. Select a high-severity finding.
2. **Estate › Map** shows how things connect. Choose a resource group by name.
3. **Snapshots › Timeline** shows the estate growing. Select an earlier date.
4. **Reports & IaC** draws the covers of the reports you can export.

![The Overview, showing Contoso](../images/app-overview.png)

### In a terminal

```sh
azdocs sample contoso.db
```

It prints the tenant ID to use with the database. Every command then works as it
would on your own estate:

```sh
azdocs --db contoso.db --tenant 3f1c8a52-7d0e-4b6a-9c25-0e6d4b1f7a90 snapshots list
```

```text
id         created (UTC)      tenant     status     subs   resources   findings
5a1e3b2c   2026-12-24 07:30   3f1c8a52   complete   14     337         60
90a0415e   2026-11-19 07:30   3f1c8a52   complete   14     340         63
bd18aa9c   2026-10-22 07:30   3f1c8a52   complete   13     299         81
…
```

The dates count back from the day you create the file, and the IDs on your
machine may differ. Now try a report and a comparison:

```sh
azdocs --db contoso.db --tenant 3f1c8a52-7d0e-4b6a-9c25-0e6d4b1f7a90 report --format pdf
azdocs --db contoso.db --tenant 3f1c8a52-7d0e-4b6a-9c25-0e6d4b1f7a90 snapshots diff 90a0415e latest
```

The report is written to `output/report.pdf`. The comparison shows, among other
things, that someone opened SSH to the internet on a build network, two ERP
servers were made bigger and a pair of federation servers were removed.

## Part 2: your own estate

### 1. Create a read-only service principal

With the Azure CLI, signed in as someone who may create applications and assign
roles:

```sh
az ad sp create-for-rbac --name azdocs-reader --role Reader \
    --scopes /subscriptions/<subscription-id>
```

Keep the `tenant`, `appId` and `password` it prints. To cover many subscriptions
at once, use a management group as the scope. No Azure CLI? Create an app
registration and a client secret in the Azure Portal, then assign it **Reader**.

### 2. Connect

In the desktop app, fill in **Settings › Tenants**, choose **Test connection**,
then **Save changes**. In a terminal:

```sh
azdocs init
azdocs check
```

### 3. Collect

In the app, choose **Collect snapshot**. In a terminal:

```sh
azdocs collect
```

### 4. Use it

```sh
azdocs app                               # explore
azdocs report --format all               # every report format, into ./output
azdocs diagram --type workbook           # one draw.io file of everything
claude mcp add --scope user azdocs -- azdocs mcp   # or another assistant
```

Collect again next week or next month, and [compare](snapshots.md).

Next: [Connect to Azure](configuration.md)
