# Infrastructure as Code (IaC)

[Usage](README.md) · [Command-line reference](cli.md) · [Reports](reports.md) · [Diagrams](diagrams.md)

`azdocs iac` exports starter Infrastructure-as-Code templates from a stored
SQLite snapshot. Like reports and diagrams, it runs **entirely offline** — it
never contacts Azure.

```mermaid
flowchart LR
    db[(SQLite snapshot)] --> ir[IacContext<br/>clean · sort · sanitize]
    ir --> bicep[bicep/<br/>main.bicep · modules/*.bicep · main.bicepparam]
    ir --> tf[terraform/<br/>versions.tf · variables.tf · main.tf · rg_*.tf · imports.tf]
    ir --> azcli[azcli/<br/>deploy.sh · rg_*.sh]
```

![Terraform for the sample estate, with what to resolve before deploying](../images/app-terraform.png)

## Quick start

Export all three formats from the latest snapshot into `./output/`:

```sh
azdocs iac
```

Choose a single format, narrow the scope, or pick an output directory:

```sh
azdocs iac --format bicep --out ./iac-out
azdocs iac --format terraform --subscription <sub-id>
azdocs iac --format azcli --subscription <sub-id> --resource-group rg-app
azdocs iac --snapshot <snapshot-id> --format all --out ./exports
```

The same offline engine is in the desktop app, under **Reports & IaC › Infrastructure as
Code**. It shows every file before you save it, how many resources needed a general
fallback, and each TODO to resolve before you deploy.

## A worked example

Suppose you want Terraform for one resource group that was built by hand:

```sh
azdocs iac --format terraform --resource-group rg-erp-prod-uks-001 --out ./erp
cd erp/terraform
terraform init
terraform plan      # read it carefully; do not apply yet
```

Treat the files as a **first draft**. Work through every `TODO`, supply the
secrets azdocs cannot read, and expect the first plan to show differences. The
export note tells you how many resources used a native resource type and how many
fell back to `azapi_resource`.

An assistant with file access can help tidy the draft. It should not run
`apply` without you.

## Generated folder layouts

### Bicep (`bicep/`)

```text
bicep/
├── main.bicep              # targetScope = 'subscription', resource groups & module calls
├── main.bicepparam         # Starter parameters file with @secure() placeholders
└── modules/
    └── <resource-group>.bicep   # targetScope = 'resourceGroup', topologically ordered resources
```

- Uses a curated API version table for common Azure providers (`Microsoft.Network`,
  `Microsoft.Compute`, `Microsoft.Storage`, `Microsoft.KeyVault`, `Microsoft.Web`,
  `Microsoft.Sql`, `Microsoft.ContainerService`, `Microsoft.OperationalInsights`,
  `Microsoft.App`, `Microsoft.DBforPostgreSQL`, etc.).
- Unmapped resource types fall back to `2023-01-01` with an explicit
  `// TODO: verify API version` comment.
- Intra-group dependencies derived from stored relationships are emitted as
  `dependsOn` arrays.

### Terraform (`terraform/`)

```text
terraform/
├── versions.tf             # hashicorp/azurerm (~> 4.0) + azure/azapi (~> 2.0)
├── variables.tf            # subscription_id, tenant_id, and sensitive password stubs
├── main.tf                 # locals + azurerm_resource_group blocks
├── rg_<name>.tf            # One file per resource group, topologically ordered
└── imports.tf              # Terraform 1.5+ import blocks using original ARM display_id
```

Curated native `azurerm_*` resources are emitted for:

| Azure resource type | Terraform resource |
|---|---|
| Resource Group | `azurerm_resource_group` |
| Virtual Network & Subnets | `azurerm_virtual_network`, `azurerm_subnet` |
| Network Security Group | `azurerm_network_security_group` |
| Public IP Address | `azurerm_public_ip` |
| Network Interface | `azurerm_network_interface` |
| Virtual Machine (Linux / Windows) | `azurerm_linux_virtual_machine` / `azurerm_windows_virtual_machine` |
| Managed Disk | `azurerm_managed_disk` |
| Storage Account | `azurerm_storage_account` |
| Key Vault | `azurerm_key_vault` |
| App Service Plan | `azurerm_service_plan` |
| Web App (Linux / Windows) | `azurerm_linux_web_app` / `azurerm_windows_web_app` |
| SQL Server & Database | `azurerm_mssql_server`, `azurerm_mssql_database` |
| AKS Cluster | `azurerm_kubernetes_cluster` |
| Container Registry | `azurerm_container_registry` |
| Log Analytics Workspace | `azurerm_log_analytics_workspace` |
| Private Endpoint | `azurerm_private_endpoint` |
| Private DNS Zone | `azurerm_private_dns_zone` |

Every other ARM resource type is exported as an `azapi_resource` block with its
cleaned ARM body so 100% of resources in scope are represented and included in
`imports.tf`.

### Azure CLI (`azcli/`)

```text
azcli/
├── deploy.sh               # #!/usr/bin/env bash, set -euo pipefail, az account set, az group create
└── rg_<name>.sh            # Per-resource-group provisioning script sourced by deploy.sh
```

- Curated `az <service> create` commands are emitted for Virtual Networks,
  Subnets, NSGs, Public IPs, NICs, Virtual Machines, Storage Accounts, Key
  Vaults, App Service Plans, Web Apps, AKS Clusters, Log Analytics Workspaces,
  and Container Registries.
- Every other ARM resource type falls back to `az resource create` with the
  cleaned JSON properties.
- All shell arguments are strictly POSIX single-quoted.

## Offline & write-only caveats

Azure Resource Graph does not store or return write-only secrets or runtime
credentials. Before deploying or importing exported templates:

1. **Supply write-only secrets**: VM admin passwords / SSH keys and SQL or
   PostgreSQL admin passwords are emitted as `@secure()` Bicep parameters,
   `sensitive = true` Terraform variables, or `${VAR:?}` Bash environment
   checks with `TODO` comments.
2. **Review read-only fields**: `azdocs` recursively strips known computed ARM
   fields (`provisioningState`, `resourceGuid`, `etag`, `uniqueId`,
   `timeCreated`, `principalId`, `tenantId`, `primaryEndpoints`,
   `privateEndpointConnections`, etc.), but provider-specific computed fields
   on less common resource types may still need trimming before `what-if` or
   `terraform plan`.
3. **Validate before applying**: Always run `az deployment sub what-if`,
   `terraform plan`, or review `azcli/deploy.sh` against a non-production
   subscription first.
4. **Multi-subscription snapshots**: Use `--subscription <id>` when targeting
   single-subscription Bicep deployments or Terraform state files.
