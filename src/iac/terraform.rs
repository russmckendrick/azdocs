//! Offline Terraform (HCL) emitter.
//!
//! Writes:
//! - `terraform/versions.tf` (`azurerm` + `azapi` providers)
//! - `terraform/variables.tf` (input variables & sensitive placeholders)
//! - `terraform/main.tf` (locals + `azurerm_resource_group` blocks)
//! - `terraform/rg_<name>.tf` (one file per resource group)
//! - `terraform/imports.tf` (Terraform 1.5+ `import` blocks using `display_id`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::error::IacError;
use crate::iac::{
    IacContext, IacExportSummary, IacResource, IacResourceGroup, UniqueIdentifiers, clean_identity,
    curated_api_version, rg_prefixed_stem,
};
use crate::model::{normalize_arm_id, short_name};

#[derive(Debug, Clone)]
struct ImportEntry {
    address: String,
    id: String,
}

#[derive(Debug, Default, Clone, Copy)]
struct SecretVars {
    vm_admin_password: bool,
    sql_admin_password: bool,
}

impl SecretVars {
    fn scan(ctx: &IacContext) -> Self {
        let mut s = Self::default();
        for rg in ctx.all_resource_groups() {
            for res in &rg.resources {
                match res.resource.azure_type.as_str() {
                    "microsoft.compute/virtualmachines" => s.vm_admin_password = true,
                    "microsoft.sql/servers" => s.sql_admin_password = true,
                    _ => {}
                }
            }
        }
        s
    }
}

/// Render Terraform configuration in memory (`terraform/versions.tf`,
/// `terraform/variables.tf`, `terraform/main.tf`, per-RG `.tf` files, and
/// `terraform/imports.tf`).
pub fn render(ctx: &IacContext) -> Result<super::GeneratedBundle, IacError> {
    let mut bundle = super::GeneratedBundle {
        total_resources: ctx.total_resources,
        ..Default::default()
    };

    let secrets = SecretVars::scan(ctx);

    bundle.files.push(super::GeneratedFile {
        path: "terraform/versions.tf".to_owned(),
        content: render_versions(ctx),
    });
    bundle.files.push(super::GeneratedFile {
        path: "terraform/variables.tf".to_owned(),
        content: render_variables(ctx, secrets),
    });

    let mut imports: Vec<ImportEntry> = Vec::new();
    bundle.files.push(super::GeneratedFile {
        path: "terraform/main.tf".to_owned(),
        content: render_main(ctx, &mut imports),
    });

    // Pre-index Terraform resource addresses by lowercased ARM id so native
    // resources in the same estate can reference parent/peer addresses cleanly.
    let mut address_by_id: BTreeMap<String, String> = BTreeMap::new();
    for rg in ctx.all_resource_groups() {
        for res in &rg.resources {
            let tf_type = terraform_type_for(res);
            address_by_id.insert(res.resource.id.clone(), format!("{tf_type}.{}", res.ident));
        }
    }

    let mut subnet_idents = UniqueIdentifiers::default();
    let mut fallback_types: BTreeSet<String> = BTreeSet::new();

    for rg in ctx.all_resource_groups() {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "# Resource group: {} (subscription: {})",
            rg.name, rg.subscription_id
        );
        let _ = writeln!(out, "# Snapshot: {}", ctx.snapshot_id);
        let _ = writeln!(out);

        for res in &rg.resources {
            let is_native = emit_resource(
                &mut out,
                rg,
                res,
                &address_by_id,
                &mut subnet_idents,
                &mut imports,
            )?;
            if is_native {
                bundle.native_resources += 1;
            } else {
                bundle.fallback_resources += 1;
                fallback_types.insert(res.resource.azure_type.clone());
            }
        }

        bundle.files.push(super::GeneratedFile {
            path: format!("terraform/{}.tf", rg_prefixed_stem(&rg.file_slug)),
            content: out,
        });
    }

    bundle.files.push(super::GeneratedFile {
        path: "terraform/imports.tf".to_owned(),
        content: render_imports(ctx, &imports),
    });

    if secrets.vm_admin_password || secrets.sql_admin_password {
        bundle.notes.push(
            "Write-only credentials (VM/SQL admin passwords) are not stored in Azure Resource Graph; supply TF_VAR_* values before applying.".to_owned(),
        );
    }
    if !fallback_types.is_empty() {
        bundle.notes.push(format!(
            "{} resource(s) exported via azapi_resource fallback across {} type(s).",
            bundle.fallback_resources,
            fallback_types.len()
        ));
    }

    Ok(bundle)
}

/// Emit Terraform configuration under `<out_root>/terraform/`.
pub fn write(ctx: &IacContext, out_root: &Path) -> Result<IacExportSummary, IacError> {
    super::write_bundle(&render(ctx)?, out_root)
}

fn terraform_type_for(res: &IacResource) -> &'static str {
    match res.resource.azure_type.as_str() {
        "microsoft.network/virtualnetworks" => "azurerm_virtual_network",
        "microsoft.network/virtualnetworks/subnets" => "azurerm_subnet",
        "microsoft.network/networksecuritygroups" => "azurerm_network_security_group",
        "microsoft.network/publicipaddresses" => "azurerm_public_ip",
        "microsoft.network/networkinterfaces" => "azurerm_network_interface",
        "microsoft.compute/virtualmachines" => {
            if is_windows_vm(res) {
                "azurerm_windows_virtual_machine"
            } else {
                "azurerm_linux_virtual_machine"
            }
        }
        "microsoft.compute/disks" => "azurerm_managed_disk",
        "microsoft.storage/storageaccounts" => "azurerm_storage_account",
        "microsoft.keyvault/vaults" => "azurerm_key_vault",
        "microsoft.web/serverfarms" => "azurerm_service_plan",
        "microsoft.web/sites" => {
            if is_linux_web_app(res) {
                "azurerm_linux_web_app"
            } else {
                "azurerm_windows_web_app"
            }
        }
        "microsoft.sql/servers" => "azurerm_mssql_server",
        "microsoft.sql/servers/databases" => "azurerm_mssql_database",
        "microsoft.containerservice/managedclusters" => "azurerm_kubernetes_cluster",
        "microsoft.containerregistry/registries" => "azurerm_container_registry",
        "microsoft.operationalinsights/workspaces" => "azurerm_log_analytics_workspace",
        "microsoft.network/privateendpoints" => "azurerm_private_endpoint",
        "microsoft.network/privatednszones" => "azurerm_private_dns_zone",
        _ => "azapi_resource",
    }
}

fn is_windows_vm(res: &IacResource) -> bool {
    let props = res.resource.properties.as_ref();
    let has_win_cfg = props
        .and_then(|p| p.pointer("/osProfile/windowsConfiguration"))
        .is_some();
    let os_type = props
        .and_then(|p| p.pointer("/storageProfile/osDisk/osType"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    has_win_cfg || os_type.eq_ignore_ascii_case("windows")
}

fn is_linux_web_app(res: &IacResource) -> bool {
    res.resource
        .kind
        .as_deref()
        .is_some_and(|k| k.to_ascii_lowercase().contains("linux"))
}

fn render_versions(ctx: &IacContext) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Generated offline by azdocs from snapshot {}",
        ctx.snapshot_id
    );
    let _ = writeln!(
        out,
        "# Tenant: {} | Collected: {}",
        ctx.tenant_id, ctx.created_at
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "terraform {{");
    let _ = writeln!(out, "  required_version = \">= 1.5.0\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "  required_providers {{");
    let _ = writeln!(out, "    azurerm = {{");
    let _ = writeln!(out, "      source  = \"hashicorp/azurerm\"");
    let _ = writeln!(out, "      version = \"~> 4.0\"");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    azapi = {{");
    let _ = writeln!(out, "      source  = \"azure/azapi\"");
    let _ = writeln!(out, "      version = \"~> 2.0\"");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "provider \"azurerm\" {{");
    let _ = writeln!(out, "  features {{}}");
    let _ = writeln!(out, "  subscription_id = var.subscription_id");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "provider \"azapi\" {{}}");
    out
}

fn render_variables(ctx: &IacContext, secrets: SecretVars) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Input variables for snapshot {}", ctx.snapshot_id);
    let _ = writeln!(out);
    let default_sub = ctx
        .subscriptions
        .first()
        .map(|s| s.subscription_id.as_str())
        .unwrap_or_default();
    let _ = writeln!(out, "variable \"subscription_id\" {{");
    let _ = writeln!(out, "  type        = string");
    let _ = writeln!(out, "  description = \"Target Azure subscription ID\"");
    if !default_sub.is_empty() {
        let _ = writeln!(out, "  default     = {}", hcl_string(default_sub));
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "variable \"tenant_id\" {{");
    let _ = writeln!(out, "  type        = string");
    let _ = writeln!(out, "  description = \"Azure Entra tenant ID\"");
    let _ = writeln!(out, "  default     = {}", hcl_string(&ctx.tenant_id));
    let _ = writeln!(out, "}}");

    if secrets.vm_admin_password {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "# TODO: supply via TF_VAR_vm_admin_password or replace with SSH key authentication."
        );
        let _ = writeln!(out, "variable \"vm_admin_password\" {{");
        let _ = writeln!(out, "  type        = string");
        let _ = writeln!(
            out,
            "  description = \"Administrator password for exported VMs (write-only in Azure)\""
        );
        let _ = writeln!(out, "  sensitive   = true");
        let _ = writeln!(out, "  default     = null");
        let _ = writeln!(out, "}}");
    }

    if secrets.sql_admin_password {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "# TODO: supply via TF_VAR_sql_admin_password or switch to Entra-only authentication."
        );
        let _ = writeln!(out, "variable \"sql_admin_password\" {{");
        let _ = writeln!(out, "  type        = string");
        let _ = writeln!(
            out,
            "  description = \"Administrator password for exported Azure SQL Servers (write-only in Azure)\""
        );
        let _ = writeln!(out, "  sensitive   = true");
        let _ = writeln!(out, "  default     = null");
        let _ = writeln!(out, "}}");
    }

    out
}

fn render_main(ctx: &IacContext, imports: &mut Vec<ImportEntry>) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Generated offline by azdocs from snapshot {}",
        ctx.snapshot_id
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "locals {{");
    let _ = writeln!(
        out,
        "  azdocs_snapshot_id = {}",
        hcl_string(&ctx.snapshot_id)
    );
    let _ = writeln!(out, "  azdocs_tenant_id   = {}", hcl_string(&ctx.tenant_id));
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    for sub in &ctx.subscriptions {
        let _ = writeln!(
            out,
            "# Subscription: {} ({})",
            sub.display_name, sub.subscription_id
        );
        for rg in &sub.resource_groups {
            let _ = writeln!(
                out,
                "resource \"azurerm_resource_group\" \"{}\" {{",
                rg.ident
            );
            let _ = writeln!(out, "  name     = {}", hcl_string(&rg.name));
            let _ = writeln!(out, "  location = {}", hcl_string(&rg.location));
            write_tags(&mut out, &rg.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);

            imports.push(ImportEntry {
                address: format!("azurerm_resource_group.{}", rg.ident),
                id: rg.display_id.clone(),
            });
        }
    }

    out
}

fn render_imports(ctx: &IacContext, imports: &[ImportEntry]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Terraform 1.5+ import blocks generated offline from snapshot {}",
        ctx.snapshot_id
    );
    let _ = writeln!(
        out,
        "# Review each target address and run `terraform plan -generate-config-out=...` or `terraform plan` to reconcile state."
    );
    let _ = writeln!(out);
    for entry in imports {
        let _ = writeln!(out, "import {{");
        let _ = writeln!(out, "  to = {}", entry.address);
        let _ = writeln!(out, "  id = {}", hcl_string(&entry.id));
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }
    out
}

/// Emit one resource into `out`. Returns `true` when emitted as a curated
/// native `azurerm_*` resource and `false` when emitted via `azapi_resource`.
fn emit_resource(
    out: &mut String,
    rg: &IacResourceGroup,
    res: &IacResource,
    address_by_id: &BTreeMap<String, String>,
    subnet_idents: &mut UniqueIdentifiers,
    imports: &mut Vec<ImportEntry>,
) -> Result<bool, IacError> {
    let rg_ref = format!("azurerm_resource_group.{}.name", rg.ident);
    let loc_expr = location_expr(res, rg);
    let props = res.resource.properties.as_ref();

    match res.resource.azure_type.as_str() {
        "microsoft.network/virtualnetworks" => {
            let _ = writeln!(
                out,
                "resource \"azurerm_virtual_network\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let prefixes = str_list(props.and_then(|p| p.pointer("/addressSpace/addressPrefixes")));
            let prefixes = if prefixes.is_empty() {
                vec!["10.0.0.0/16".to_owned()]
            } else {
                prefixes
            };
            let _ = writeln!(
                out,
                "  address_space       = {}",
                hcl_string_list(&prefixes)
            );
            let dns = str_list(props.and_then(|p| p.pointer("/dhcpOptions/dnsServers")));
            if !dns.is_empty() {
                let _ = writeln!(out, "  dns_servers         = {}", hcl_string_list(&dns));
            }
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);

            imports.push(ImportEntry {
                address: format!("azurerm_virtual_network.{}", res.ident),
                id: res.resource.display_id.clone(),
            });

            // Emit child subnets as separate `azurerm_subnet` resources.
            if let Some(subnets) = props
                .and_then(|p| p.get("subnets"))
                .and_then(Value::as_array)
            {
                for subnet in subnets {
                    let Some(s_name) = subnet.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let s_ident = subnet_idents.allocate(&format!("{}_{}", res.ident, s_name));
                    let s_props = subnet.get("properties");
                    let mut s_prefixes = str_list(s_props.and_then(|p| p.get("addressPrefixes")));
                    if s_prefixes.is_empty()
                        && let Some(single) = s_props
                            .and_then(|p| p.get("addressPrefix"))
                            .and_then(Value::as_str)
                    {
                        s_prefixes.push(single.to_owned());
                    }
                    let _ = writeln!(out, "resource \"azurerm_subnet\" \"{s_ident}\" {{");
                    let _ = writeln!(out, "  name                 = {}", hcl_string(s_name));
                    let _ = writeln!(out, "  resource_group_name  = {rg_ref}");
                    let _ = writeln!(
                        out,
                        "  virtual_network_name = azurerm_virtual_network.{}.name",
                        res.ident
                    );
                    if !s_prefixes.is_empty() {
                        let _ = writeln!(
                            out,
                            "  address_prefixes     = {}",
                            hcl_string_list(&s_prefixes)
                        );
                    }
                    let _ = writeln!(out, "}}");
                    let _ = writeln!(out);

                    if let Some(s_id) = subnet.get("id").and_then(Value::as_str) {
                        imports.push(ImportEntry {
                            address: format!("azurerm_subnet.{s_ident}"),
                            id: s_id.to_owned(),
                        });
                    }
                }
            }
            Ok(true)
        }
        "microsoft.network/virtualnetworks/subnets" => {
            let vnet_name = parent_name_from_id(&res.resource.display_id, "virtualnetworks")
                .unwrap_or_else(|| "vnet".to_owned());
            let mut prefixes = str_list(props.and_then(|p| p.get("addressPrefixes")));
            if prefixes.is_empty()
                && let Some(single) = props
                    .and_then(|p| p.get("addressPrefix"))
                    .and_then(Value::as_str)
            {
                prefixes.push(single.to_owned());
            }
            let _ = writeln!(out, "resource \"azurerm_subnet\" \"{}\" {{", res.ident);
            let _ = writeln!(
                out,
                "  name                 = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  resource_group_name  = {rg_ref}");
            let _ = writeln!(out, "  virtual_network_name = {}", hcl_string(&vnet_name));
            if !prefixes.is_empty() {
                let _ = writeln!(
                    out,
                    "  address_prefixes     = {}",
                    hcl_string_list(&prefixes)
                );
            }
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_subnet.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.network/networksecuritygroups" => {
            let _ = writeln!(
                out,
                "resource \"azurerm_network_security_group\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            if let Some(rules) = props
                .and_then(|p| p.get("securityRules"))
                .and_then(Value::as_array)
            {
                for rule in rules {
                    let r_name = rule.get("name").and_then(Value::as_str).unwrap_or("rule");
                    let rp = rule.get("properties");
                    let priority = rp
                        .and_then(|p| p.get("priority"))
                        .and_then(Value::as_u64)
                        .unwrap_or(100);
                    let direction = rp
                        .and_then(|p| p.get("direction"))
                        .and_then(Value::as_str)
                        .unwrap_or("Inbound");
                    let access = rp
                        .and_then(|p| p.get("access"))
                        .and_then(Value::as_str)
                        .unwrap_or("Allow");
                    let protocol = rp
                        .and_then(|p| p.get("protocol"))
                        .and_then(Value::as_str)
                        .unwrap_or("*");
                    let src_port = rp
                        .and_then(|p| p.get("sourcePortRange"))
                        .and_then(Value::as_str)
                        .unwrap_or("*");
                    let dst_port = rp
                        .and_then(|p| p.get("destinationPortRange"))
                        .and_then(Value::as_str)
                        .unwrap_or("*");
                    let src_prefix = rp
                        .and_then(|p| p.get("sourceAddressPrefix"))
                        .and_then(Value::as_str)
                        .unwrap_or("*");
                    let dst_prefix = rp
                        .and_then(|p| p.get("destinationAddressPrefix"))
                        .and_then(Value::as_str)
                        .unwrap_or("*");

                    let _ = writeln!(out);
                    let _ = writeln!(out, "  security_rule {{");
                    let _ = writeln!(
                        out,
                        "    name                       = {}",
                        hcl_string(r_name)
                    );
                    let _ = writeln!(out, "    priority                   = {priority}");
                    let _ = writeln!(
                        out,
                        "    direction                  = {}",
                        hcl_string(direction)
                    );
                    let _ = writeln!(
                        out,
                        "    access                     = {}",
                        hcl_string(access)
                    );
                    let _ = writeln!(
                        out,
                        "    protocol                   = {}",
                        hcl_string(protocol)
                    );
                    let _ = writeln!(
                        out,
                        "    source_port_range          = {}",
                        hcl_string(src_port)
                    );
                    let _ = writeln!(
                        out,
                        "    destination_port_range     = {}",
                        hcl_string(dst_port)
                    );
                    let _ = writeln!(
                        out,
                        "    source_address_prefix      = {}",
                        hcl_string(src_prefix)
                    );
                    let _ = writeln!(
                        out,
                        "    destination_address_prefix = {}",
                        hcl_string(dst_prefix)
                    );
                    let _ = writeln!(out, "  }}");
                }
            }
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_network_security_group.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.network/publicipaddresses" => {
            let sku = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("Standard");
            let alloc = props
                .and_then(|p| p.get("publicIPAllocationMethod"))
                .and_then(Value::as_str)
                .unwrap_or(if sku.eq_ignore_ascii_case("basic") {
                    "Dynamic"
                } else {
                    "Static"
                });
            let _ = writeln!(out, "resource \"azurerm_public_ip\" \"{}\" {{", res.ident);
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  allocation_method   = {}", hcl_string(alloc));
            let _ = writeln!(out, "  sku                 = {}", hcl_string(sku));
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_public_ip.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.network/networkinterfaces" => {
            let _ = writeln!(
                out,
                "resource \"azurerm_network_interface\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            if let Some(configs) = props
                .and_then(|p| p.get("ipConfigurations"))
                .and_then(Value::as_array)
            {
                for (idx, cfg) in configs.iter().enumerate() {
                    let cfg_name = cfg
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("ipconfig{}", idx + 1));
                    let cp = cfg.get("properties");
                    let alloc = cp
                        .and_then(|p| p.get("privateIPAllocationMethod"))
                        .and_then(Value::as_str)
                        .unwrap_or("Dynamic");
                    let _ = writeln!(out);
                    let _ = writeln!(out, "  ip_configuration {{");
                    let _ = writeln!(
                        out,
                        "    name                          = {}",
                        hcl_string(&cfg_name)
                    );
                    if let Some(subnet_id) = cp
                        .and_then(|p| p.pointer("/subnet/id"))
                        .and_then(Value::as_str)
                    {
                        let _ = writeln!(
                            out,
                            "    subnet_id                     = {}",
                            hcl_string(subnet_id)
                        );
                    }
                    let _ = writeln!(
                        out,
                        "    private_ip_address_allocation = {}",
                        hcl_string(alloc)
                    );
                    if let Some(pip_id) = cp
                        .and_then(|p| p.pointer("/publicIPAddress/id"))
                        .and_then(Value::as_str)
                    {
                        let pip_expr = address_by_id
                            .get(&normalize_arm_id(pip_id))
                            .map(|addr| format!("{addr}.id"))
                            .unwrap_or_else(|| hcl_string(pip_id));
                        let _ = writeln!(out, "    public_ip_address_id          = {pip_expr}");
                    }
                    let _ = writeln!(out, "  }}");
                }
            }
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_network_interface.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.compute/virtualmachines" => {
            let win = is_windows_vm(res);
            let tf_type = if win {
                "azurerm_windows_virtual_machine"
            } else {
                "azurerm_linux_virtual_machine"
            };
            let vm_size = props
                .and_then(|p| p.pointer("/hardwareProfile/vmSize"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_B2s");
            let admin_user = props
                .and_then(|p| p.pointer("/osProfile/adminUsername"))
                .and_then(Value::as_str)
                .unwrap_or("azureuser");
            let nic_ids: Vec<String> = props
                .and_then(|p| p.pointer("/networkProfile/networkInterfaces"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|n| n.get("id").and_then(Value::as_str))
                .map(|id| {
                    address_by_id
                        .get(&normalize_arm_id(id))
                        .map(|addr| format!("{addr}.id"))
                        .unwrap_or_else(|| hcl_string(id))
                })
                .collect();

            let _ = writeln!(
                out,
                "# TODO: confirm admin_username, admin_password/SSH key, and source_image_reference before applying."
            );
            let _ = writeln!(out, "resource \"{tf_type}\" \"{}\" {{", res.ident);
            let _ = writeln!(
                out,
                "  name                  = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location              = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name   = {rg_ref}");
            let _ = writeln!(out, "  size                  = {}", hcl_string(vm_size));
            let _ = writeln!(out, "  admin_username        = {}", hcl_string(admin_user));
            let _ = writeln!(out, "  admin_password        = var.vm_admin_password");
            if !win {
                let _ = writeln!(out, "  disable_password_authentication = false");
            }
            let _ = writeln!(out, "  network_interface_ids = [{}]", nic_ids.join(", "));
            let caching = props
                .and_then(|p| p.pointer("/storageProfile/osDisk/caching"))
                .and_then(Value::as_str)
                .unwrap_or("ReadWrite");
            let storage_type = props
                .and_then(|p| p.pointer("/storageProfile/osDisk/managedDisk/storageAccountType"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_LRS");
            let _ = writeln!(out);
            let _ = writeln!(out, "  os_disk {{");
            let _ = writeln!(out, "    caching              = {}", hcl_string(caching));
            let _ = writeln!(
                out,
                "    storage_account_type = {}",
                hcl_string(storage_type)
            );
            let _ = writeln!(out, "  }}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("{tf_type}.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.compute/disks" => {
            let sku = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_LRS");
            let size_gb = props
                .and_then(|p| p.get("diskSizeGB"))
                .and_then(Value::as_u64)
                .unwrap_or(64);
            let _ = writeln!(
                out,
                "resource \"azurerm_managed_disk\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                 = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location             = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name  = {rg_ref}");
            let _ = writeln!(out, "  storage_account_type = {}", hcl_string(sku));
            let _ = writeln!(out, "  create_option        = \"Empty\"");
            let _ = writeln!(out, "  disk_size_gb         = {size_gb}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_managed_disk.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.storage/storageaccounts" => {
            let sku_name = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_LRS");
            let (tier, repl) = sku_name.split_once('_').unwrap_or(("Standard", "LRS"));
            let kind = res.resource.kind.as_deref().unwrap_or("StorageV2");
            let min_tls = props
                .and_then(|p| p.get("minimumTlsVersion"))
                .and_then(Value::as_str)
                .unwrap_or("TLS1_2");
            let https_only = props
                .and_then(|p| p.get("supportsHttpsTrafficOnly"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let _ = writeln!(
                out,
                "resource \"azurerm_storage_account\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                          = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location                      = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name           = {rg_ref}");
            let _ = writeln!(
                out,
                "  account_kind                  = {}",
                hcl_string(kind)
            );
            let _ = writeln!(
                out,
                "  account_tier                  = {}",
                hcl_string(tier)
            );
            let _ = writeln!(
                out,
                "  account_replication_type      = {}",
                hcl_string(repl)
            );
            let _ = writeln!(
                out,
                "  min_tls_version               = {}",
                hcl_string(min_tls)
            );
            let _ = writeln!(out, "  https_traffic_only_enabled    = {https_only}");
            if let Some(allow_pub) = props
                .and_then(|p| p.get("allowBlobPublicAccess"))
                .and_then(Value::as_bool)
            {
                let _ = writeln!(out, "  allow_nested_items_to_be_public = {allow_pub}");
            }
            if let Some(shared_key) = props
                .and_then(|p| p.get("allowSharedKeyAccess"))
                .and_then(Value::as_bool)
            {
                let _ = writeln!(out, "  shared_access_key_enabled     = {shared_key}");
            }
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_storage_account.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.keyvault/vaults" => {
            let sku = props
                .and_then(|p| p.pointer("/sku/name"))
                .and_then(Value::as_str)
                .unwrap_or("standard");
            let purge = props
                .and_then(|p| p.get("enablePurgeProtection"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let pub_access = props
                .and_then(|p| p.get("publicNetworkAccess"))
                .and_then(Value::as_str)
                .map(|v| !v.eq_ignore_ascii_case("disabled"))
                .unwrap_or(true);
            let _ = writeln!(out, "resource \"azurerm_key_vault\" \"{}\" {{", res.ident);
            let _ = writeln!(
                out,
                "  name                          = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location                      = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name           = {rg_ref}");
            let _ = writeln!(out, "  tenant_id                     = var.tenant_id");
            let _ = writeln!(out, "  sku_name                      = {}", hcl_string(sku));
            let _ = writeln!(out, "  purge_protection_enabled      = {purge}");
            let _ = writeln!(out, "  public_network_access_enabled = {pub_access}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_key_vault.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.web/serverfarms" => {
            let sku = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("B1");
            let os_type = if res
                .resource
                .kind
                .as_deref()
                .is_some_and(|k| k.to_ascii_lowercase().contains("linux"))
                || props
                    .and_then(|p| p.get("reserved"))
                    .and_then(Value::as_bool)
                    == Some(true)
            {
                "Linux"
            } else {
                "Windows"
            };
            let _ = writeln!(
                out,
                "resource \"azurerm_service_plan\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  os_type             = {}", hcl_string(os_type));
            let _ = writeln!(out, "  sku_name            = {}", hcl_string(sku));
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_service_plan.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.web/sites" => {
            let tf_type = if is_linux_web_app(res) {
                "azurerm_linux_web_app"
            } else {
                "azurerm_windows_web_app"
            };
            let plan_expr = props
                .and_then(|p| p.get("serverFarmId"))
                .and_then(Value::as_str)
                .map(|id| {
                    address_by_id
                        .get(&normalize_arm_id(id))
                        .map(|addr| format!("{addr}.id"))
                        .unwrap_or_else(|| hcl_string(id))
                })
                .unwrap_or_else(|| "\"# TODO: set service_plan_id\"".to_owned());
            let https_only = props
                .and_then(|p| p.get("httpsOnly"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let _ = writeln!(out, "resource \"{tf_type}\" \"{}\" {{", res.ident);
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  service_plan_id     = {plan_expr}");
            let _ = writeln!(out, "  https_only          = {https_only}");
            let _ = writeln!(out, "  site_config {{}}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("{tf_type}.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.sql/servers" => {
            let version = props
                .and_then(|p| p.get("version"))
                .and_then(Value::as_str)
                .unwrap_or("12.0");
            let admin_login = props
                .and_then(|p| p.get("administratorLogin"))
                .and_then(Value::as_str)
                .unwrap_or("sqladmin");
            let pub_access = props
                .and_then(|p| p.get("publicNetworkAccess"))
                .and_then(Value::as_str)
                .map(|v| !v.eq_ignore_ascii_case("disabled"))
                .unwrap_or(false);
            let _ = writeln!(
                out,
                "# TODO: supply administrator_login_password via var.sql_admin_password or configure Entra-only auth."
            );
            let _ = writeln!(
                out,
                "resource \"azurerm_mssql_server\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                          = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location                      = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name           = {rg_ref}");
            let _ = writeln!(
                out,
                "  version                       = {}",
                hcl_string(version)
            );
            let _ = writeln!(
                out,
                "  administrator_login           = {}",
                hcl_string(admin_login)
            );
            let _ = writeln!(
                out,
                "  administrator_login_password  = var.sql_admin_password"
            );
            let _ = writeln!(out, "  public_network_access_enabled = {pub_access}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_mssql_server.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.sql/servers/databases" => {
            let server_id_lower = res
                .resource
                .id
                .split_once("/databases/")
                .map(|(s, _)| s.to_owned());
            let server_expr = server_id_lower
                .as_deref()
                .and_then(|id| address_by_id.get(id))
                .map(|addr| format!("{addr}.id"))
                .unwrap_or_else(|| {
                    hcl_string(
                        res.resource
                            .display_id
                            .split_once("/databases/")
                            .map(|(s, _)| s)
                            .unwrap_or_default(),
                    )
                });
            let sku = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .or_else(|| {
                    props
                        .and_then(|p| p.get("currentServiceObjectiveName"))
                        .and_then(Value::as_str)
                });
            let _ = writeln!(
                out,
                "resource \"azurerm_mssql_database\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(out, "  name      = {}", hcl_string(&res.resource.name));
            let _ = writeln!(out, "  server_id = {server_expr}");
            if let Some(sku_name) = sku {
                let _ = writeln!(out, "  sku_name  = {}", hcl_string(sku_name));
            }
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_mssql_database.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.containerservice/managedclusters" => {
            let k8s_version = props
                .and_then(|p| p.get("kubernetesVersion"))
                .and_then(Value::as_str);
            let dns_prefix = props
                .and_then(|p| p.get("dnsPrefix"))
                .and_then(Value::as_str)
                .unwrap_or(&res.resource.name);
            let pool = props
                .and_then(|p| p.get("agentPoolProfiles"))
                .and_then(Value::as_array)
                .and_then(|arr| arr.first());
            let pool_name = pool
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("default");
            let node_count = pool
                .and_then(|p| p.get("count"))
                .and_then(Value::as_u64)
                .unwrap_or(1);
            let vm_size = pool
                .and_then(|p| p.get("vmSize"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_D2s_v5");
            let _ = writeln!(
                out,
                "resource \"azurerm_kubernetes_cluster\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  dns_prefix          = {}", hcl_string(dns_prefix));
            if let Some(ver) = k8s_version {
                let _ = writeln!(out, "  kubernetes_version  = {}", hcl_string(ver));
            }
            let _ = writeln!(out);
            let _ = writeln!(out, "  default_node_pool {{");
            let _ = writeln!(out, "    name       = {}", hcl_string(pool_name));
            let _ = writeln!(out, "    node_count = {node_count}");
            let _ = writeln!(out, "    vm_size    = {}", hcl_string(vm_size));
            let _ = writeln!(out, "  }}");
            let _ = writeln!(out);
            let _ = writeln!(out, "  identity {{");
            let _ = writeln!(out, "    type = \"SystemAssigned\"");
            let _ = writeln!(out, "  }}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_kubernetes_cluster.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.containerregistry/registries" => {
            let sku = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("Standard");
            let admin_enabled = props
                .and_then(|p| p.get("adminUserEnabled"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let _ = writeln!(
                out,
                "resource \"azurerm_container_registry\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  sku                 = {}", hcl_string(sku));
            let _ = writeln!(out, "  admin_enabled       = {admin_enabled}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_container_registry.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.operationalinsights/workspaces" => {
            let sku = props
                .and_then(|p| p.pointer("/sku/name"))
                .and_then(Value::as_str)
                .unwrap_or("PerGB2018");
            let retention = props
                .and_then(|p| p.get("retentionInDays"))
                .and_then(Value::as_u64)
                .unwrap_or(30);
            let _ = writeln!(
                out,
                "resource \"azurerm_log_analytics_workspace\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  sku                 = {}", hcl_string(sku));
            let _ = writeln!(out, "  retention_in_days   = {retention}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_log_analytics_workspace.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.network/privateendpoints" => {
            let subnet_id = props
                .and_then(|p| p.pointer("/subnet/id"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let conn = props
                .and_then(|p| p.get("privateLinkServiceConnections"))
                .and_then(Value::as_array)
                .and_then(|a| a.first());
            let target_id = conn
                .and_then(|c| c.pointer("/properties/privateLinkServiceId"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let target_expr = address_by_id
                .get(&normalize_arm_id(target_id))
                .map(|addr| format!("{addr}.id"))
                .unwrap_or_else(|| hcl_string(target_id));
            let _ = writeln!(
                out,
                "resource \"azurerm_private_endpoint\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  location            = {loc_expr}");
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            let _ = writeln!(out, "  subnet_id           = {}", hcl_string(subnet_id));
            let _ = writeln!(out);
            let _ = writeln!(out, "  private_service_connection {{");
            let _ = writeln!(
                out,
                "    name                           = {}",
                hcl_string(&format!("{}-conn", res.resource.name))
            );
            let _ = writeln!(out, "    private_connection_resource_id = {target_expr}");
            let _ = writeln!(out, "    is_manual_connection           = false");
            let _ = writeln!(out, "  }}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_private_endpoint.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        "microsoft.network/privatednszones" => {
            let _ = writeln!(
                out,
                "resource \"azurerm_private_dns_zone\" \"{}\" {{",
                res.ident
            );
            let _ = writeln!(
                out,
                "  name                = {}",
                hcl_string(&res.resource.name)
            );
            let _ = writeln!(out, "  resource_group_name = {rg_ref}");
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azurerm_private_dns_zone.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(true)
        }
        _ => {
            // Fallback: emit `azapi_resource` so 100% of resources are exported.
            let (canonical_type, api_version, _) =
                curated_api_version(&res.resource.azure_type, &res.resource.display_id);
            let mut body = serde_json::Map::new();
            if let Some(kind) = res.resource.kind.as_deref().filter(|k| !k.is_empty()) {
                body.insert("kind".to_owned(), Value::String(kind.to_owned()));
            }
            if let Some(sku) = res.resource.sku.as_ref().filter(|v| !v.is_null()) {
                body.insert("sku".to_owned(), sku.clone());
            }
            if let Some(identity) = res.resource.identity.as_ref().and_then(clean_identity) {
                body.insert("identity".to_owned(), identity);
            }
            if !res.cleaned_properties.is_null() {
                body.insert("properties".to_owned(), res.cleaned_properties.clone());
            }

            let parent_expr = azapi_parent_expr(res, rg, address_by_id);

            let _ = writeln!(out, "# Fallback azapi_resource for {}", canonical_type);
            let _ = writeln!(out, "resource \"azapi_resource\" \"{}\" {{", res.ident);
            let _ = writeln!(
                out,
                "  type      = {}",
                hcl_string(&format!("{canonical_type}@{api_version}"))
            );
            let _ = writeln!(out, "  name      = {}", hcl_string(&res.resource.name));
            let _ = writeln!(out, "  parent_id = {parent_expr}");
            if let Some(loc) = res.resource.location.as_deref().filter(|l| !l.is_empty()) {
                let _ = writeln!(out, "  location  = {}", hcl_string(loc));
            }
            if !body.is_empty() {
                let json_body = serde_json::to_string_pretty(&Value::Object(body))?;
                let _ = writeln!(out, "  body = jsonencode({json_body})");
            }
            write_tags(out, &res.tags, 2);
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
            imports.push(ImportEntry {
                address: format!("azapi_resource.{}", res.ident),
                id: res.resource.display_id.clone(),
            });
            Ok(false)
        }
    }
}

fn azapi_parent_expr(
    res: &IacResource,
    rg: &IacResourceGroup,
    address_by_id: &BTreeMap<String, String>,
) -> String {
    // If this is a child resource (e.g. `.../privateDnsZones/z/virtualNetworkLinks/l`),
    // point `parent_id` at the parent resource's Terraform address when present.
    let segments: Vec<&str> = res.resource.id.split('/').collect();
    if segments.len() >= 11 {
        let parent_id = segments[..segments.len() - 2].join("/");
        if let Some(addr) = address_by_id.get(&parent_id) {
            return format!("{addr}.id");
        }
    }
    format!("azurerm_resource_group.{}.id", rg.ident)
}

fn location_expr(res: &IacResource, rg: &IacResourceGroup) -> String {
    match res.resource.location.as_deref().filter(|l| !l.is_empty()) {
        Some(loc) if loc.eq_ignore_ascii_case(&rg.location) => {
            format!("azurerm_resource_group.{}.location", rg.ident)
        }
        Some(loc) => hcl_string(loc),
        None => format!("azurerm_resource_group.{}.location", rg.ident),
    }
}

fn parent_name_from_id(display_id: &str, segment_lower: &str) -> Option<String> {
    let parts: Vec<&str> = display_id.split('/').collect();
    for pair in parts.windows(2) {
        if pair[0].eq_ignore_ascii_case(segment_lower) && !pair[1].is_empty() {
            return Some(pair[1].to_owned());
        }
    }
    Some(short_name(display_id).to_owned())
}

fn str_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn hcl_string_list(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|s| hcl_string(s)).collect();
    format!("[{}]", inner.join(", "))
}

fn write_tags(out: &mut String, tags: &BTreeMap<String, String>, indent: usize) {
    if tags.is_empty() {
        return;
    }
    let pad = " ".repeat(indent);
    let inner = " ".repeat(indent + 2);
    let _ = writeln!(out, "{pad}tags = {{");
    for (k, v) in tags {
        let _ = writeln!(out, "{inner}{} = {}", hcl_string(k), hcl_string(v));
    }
    let _ = writeln!(out, "{pad}}}");
}

/// Format an HCL double-quoted string literal, escaping `\`, `"`, control
/// characters, and template interpolation markers `${` / `%{`.
pub(crate) fn hcl_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("$$"),
            '%' if chars.peek() == Some(&'{') => out.push_str("%%"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_hcl_string_escapes_quotes_backslashes_and_templates() {
        assert_eq!(hcl_string("hello"), "\"hello\"");
        assert_eq!(hcl_string("a\"b\\c${d}%{e}"), "\"a\\\"b\\\\c$${d}%%{e}\"");
    }
}
