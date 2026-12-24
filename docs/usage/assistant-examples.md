# Things to ask your assistant

[Usage](README.md) · [AI assistants](mcp.md) · [Getting started](getting-started.md)

Prompts that work with any assistant [connected to azdocs](mcp.md). Try them on
the [sample estate](getting-started.md#part-1-look-around-without-azure) first:
the names below come from it. Replace them with your own.

## Get your bearings

- Summarise our Azure estate. When was it collected, and did anything fail to
  collect?
- Which subscriptions hold the most resources, and which regions do we use?
- List the virtual networks and say which are hubs and which are spokes.

## Security review

- List the high-severity findings, grouped by check, and explain each in one
  sentence.
- Which findings are on things reachable from the internet?
- What would you fix first, and why? Say which findings you are basing that on.

## Change review

- What changed since the previous snapshot? Lead with anything that affects
  security or cost.
- Were any findings resolved? Are there new ones?
- Compare the oldest snapshot with the latest and describe how the estate grew.

On the sample, a good answer to the first points out that an SSH rule on
`nsg-build-dev-uks-001` was opened from one subnet to everywhere, a quarter-end
scale set went from 2 to 24 instances, two ERP virtual machines were made larger,
and the federation servers were removed.

## Before you change something

- What is connected to `vnet-hub-prod-uks-001`, two steps out?
- If we removed `vm-erp-prod-uks-001`, what else refers to it?
- Show me everything you know about `aks-platform-prod-uks-001`.

Connections are those azdocs can work out from stored settings. An empty answer
does not prove that nothing depends on a resource; traffic, application settings
and DNS can hide dependencies.

## Write it up

Exports need a full folder path.

- Write a findings report as a PDF to `/Users/me/Documents/azure`.
- Make a PowerPoint summary of the subscription "EUR IT Production".
- Draw the network diagram as draw.io and save it to `/Users/me/Documents/azure`.
- Export Terraform for `rg-erp-prod-uks-001` and list what I need to fill in.
- Draft a two-paragraph email for my manager about what changed this month. Do
  not send it.

## Get better answers

- **Say "using azdocs"** if the assistant has other Azure tools and you want the
  saved snapshot, not a live call.
- **Ask for the date.** A snapshot can be weeks old.
- **Ask what it could not see.** A check with no findings is not a pass if the
  query failed; `estate_summary` lists failures.
- **Ask for names and IDs**, so you can check the claim in the
  [desktop app](desktop.md) or the Azure Portal.
- **Narrow big questions** by subscription, resource group or severity, above all
  with a small local model.

Next: [CI](ci.md)
