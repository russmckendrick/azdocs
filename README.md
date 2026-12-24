<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/marks/assets/azdocs-lockup-reversed.svg">
  <img src="docs/marks/assets/azdocs-lockup-primary.svg" alt="azdocs" width="420">
</picture>

### See what is in your Azure estate, what needs fixing, and how it all connects.

[Get started](docs/usage/getting-started.md) ·
[Documentation](docs/usage/README.md) ·
[Download](https://github.com/russmckendrick/azdocs/releases/latest) ·
[azdocs.cloud](https://azdocs.cloud)

</div>

![The azdocs overview: findings by severity, regions, resources and what changed](docs/images/app-overview.png)

azdocs reads your estate with **Reader access**, saves it on your computer, and
works from that copy. Explore it, report on it, draw it, or ask an AI assistant
about it, without going back to Azure.

| | |
|---|---|
| **[Explore](docs/usage/desktop.md)** | A desktop app with maps, findings, tags and history |
| **[Report](docs/usage/reports.md)** | PDF, Word, PowerPoint, Excel, HTML, Markdown and CSV |
| **[Draw](docs/usage/diagrams.md)** | Editable draw.io, Mermaid, SVG and PNG diagrams |
| **[Compare](docs/usage/snapshots.md)** | What was added, changed, removed and fixed |
| **[Ask](docs/usage/mcp.md)** | Connect Claude, Codex, Copilot, Grok Build and others |
| **[Rebuild](docs/usage/iac.md)** | Starter Bicep, Terraform and Azure CLI |

The pictures on this page are of **Contoso**, a made-up estate that comes with
azdocs.

## Install

macOS or Linux, with [Homebrew](https://brew.sh):

```sh
brew install --cask russmckendrick/tap/azdocs
```

Windows: run the installer from the
[latest release](https://github.com/russmckendrick/azdocs/releases/latest).
[Other ways to install](docs/usage/installation.md).

## Try it

Open the app before connecting anything, and it shows you Contoso. When you are
ready for your own estate, [connect to Azure](docs/usage/configuration.md), or
from a terminal:

```sh
azdocs init       # enter your service principal
azdocs collect    # save a snapshot
azdocs app        # explore it
```

## Good to know

- azdocs never changes anything in Azure.
- Your data stays on your computer. If you connect an AI assistant, what it reads
  goes to whoever runs its model.
- It reads configuration, not the contents of your storage, databases or vaults.
  An empty result is not proof that a control passed.

## Help and contributing

[FAQ](docs/usage/faq.md) ·
[Troubleshooting](docs/usage/troubleshooting.md) ·
[Report a problem](https://github.com/russmckendrick/azdocs/issues) ·
[Security](SECURITY.md) ·
[Contributing](CONTRIBUTING.md) ·
[Development](docs/development/README.md)

## Licence

[MIT](LICENSE). Bundled fonts, icons and adapted queries keep their own terms; see
[third-party notices](THIRD_PARTY_NOTICES.md). Azure icons are from
[Microsoft](https://learn.microsoft.com/en-us/azure/architecture/icons/). azdocs
is independent and not affiliated with or endorsed by Microsoft.

Inspired by [billybeckett/Audit-Azure](https://github.com/billybeckett/Audit-Azure),
[adrian207/Audit-Azure](https://github.com/adrian207/Audit-Azure),
[dswann101164/azure-enterprise-diagram-automation](https://github.com/dswann101164/azure-enterprise-diagram-automation)
and Thomas Thornton's [draw.io diagramming skill](https://thomasthornton.cloud/azure-diagram-agent-skill-with-draw-io-mcp/).
