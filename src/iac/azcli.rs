//! Offline Azure CLI (Bash) script emitter.
//!
//! Writes:
//! - `azcli/deploy.sh` (top-level runner setting subscriptions, creating
//!   resource groups, and sourcing per-RG scripts)
//! - `azcli/rg_<name>.sh` (one script per resource group)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::error::IacError;
use crate::iac::{
    IacContext, IacExportSummary, IacResource, IacResourceGroup, arm_resource_name,
    curated_api_version, rg_prefixed_stem,
};
use crate::model::short_name;

/// Render Azure CLI scripts in memory (`azcli/deploy.sh` and per-group scripts).
pub fn render(ctx: &IacContext) -> Result<super::GeneratedBundle, IacError> {
    let mut bundle = super::GeneratedBundle {
        total_resources: ctx.total_resources,
        ..Default::default()
    };

    let has_vms = ctx
        .all_resource_groups()
        .flat_map(|rg| rg.resources.iter())
        .any(|r| r.resource.azure_type == "microsoft.compute/virtualmachines");

    bundle.files.push(super::GeneratedFile {
        path: "azcli/deploy.sh".to_owned(),
        content: render_deploy(ctx, has_vms),
    });

    let mut fallback_types: BTreeSet<String> = BTreeSet::new();
    for rg in ctx.all_resource_groups() {
        let (script, native, fallback) = render_rg_script(ctx, rg, &mut fallback_types)?;
        bundle.native_resources += native;
        bundle.fallback_resources += fallback;
        bundle.files.push(super::GeneratedFile {
            path: format!("azcli/{}.sh", rg_prefixed_stem(&rg.file_slug)),
            content: script,
        });
    }

    if has_vms {
        bundle.notes.push(
            "VM creation requires VM_ADMIN_PASSWORD (or SSH keys) in the environment; set it before running deploy.sh.".to_owned(),
        );
    }
    if !fallback_types.is_empty() {
        bundle.notes.push(format!(
            "{} resource(s) exported via `az resource create` fallback across {} type(s).",
            bundle.fallback_resources,
            fallback_types.len()
        ));
    }

    Ok(bundle)
}

/// Emit Azure CLI scripts under `<out_root>/azcli/`.
pub fn write(ctx: &IacContext, out_root: &Path) -> Result<IacExportSummary, IacError> {
    super::write_bundle(&render(ctx)?, out_root)
}

fn render_deploy(ctx: &IacContext, has_vms: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#!/usr/bin/env bash");
    let _ = writeln!(out, "set -euo pipefail");
    let _ = writeln!(out);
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
    let _ = writeln!(
        out,
        "# Review all commands and supply required write-only credentials before running."
    );
    let _ = writeln!(out);
    if has_vms {
        let _ = writeln!(
            out,
            "# TODO: export VM_ADMIN_PASSWORD before running (or update VM commands to use --generate-ssh-keys)."
        );
        let _ = writeln!(
            out,
            ": \"${{VM_ADMIN_PASSWORD:?Set VM_ADMIN_PASSWORD before running deploy.sh}}\""
        );
        let _ = writeln!(out);
    }
    let _ = writeln!(
        out,
        "SCRIPT_DIR=\"$(cd \"$(dirname \"${{BASH_SOURCE[0]}}\")\" && pwd)\""
    );
    let _ = writeln!(out);

    for sub in &ctx.subscriptions {
        let _ = writeln!(
            out,
            "# Subscription: {} ({})",
            sub.display_name, sub.subscription_id
        );
        let _ = writeln!(
            out,
            "az account set --subscription {}",
            shell_quote(&sub.subscription_id)
        );
        let _ = writeln!(out);
        for rg in &sub.resource_groups {
            let mut cmd = format!(
                "az group create --name {} --location {}",
                shell_quote(&rg.name),
                shell_quote(&rg.location)
            );
            append_tags(&mut cmd, &rg.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(
                out,
                "source \"${{SCRIPT_DIR}}/{}.sh\"",
                rg_prefixed_stem(&rg.file_slug)
            );
            let _ = writeln!(out);
        }
    }

    out
}

fn render_rg_script(
    ctx: &IacContext,
    rg: &IacResourceGroup,
    fallback_types: &mut BTreeSet<String>,
) -> Result<(String, usize, usize), IacError> {
    let mut out = String::new();
    let _ = writeln!(out, "#!/usr/bin/env bash");
    let _ = writeln!(out, "set -euo pipefail");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "# Resource group: {} (subscription: {})",
        rg.name, rg.subscription_id
    );
    let _ = writeln!(out, "# Snapshot: {}", ctx.snapshot_id);
    let _ = writeln!(out);

    let mut native = 0usize;
    let mut fallback = 0usize;

    for res in &rg.resources {
        let is_native = emit_command(&mut out, rg, res)?;
        if is_native {
            native += 1;
        } else {
            fallback += 1;
            fallback_types.insert(res.resource.azure_type.clone());
        }
    }

    Ok((out, native, fallback))
}

fn emit_command(
    out: &mut String,
    rg: &IacResourceGroup,
    res: &IacResource,
) -> Result<bool, IacError> {
    let rg_q = shell_quote(&rg.name);
    let name_q = shell_quote(&res.resource.name);
    let loc = res
        .resource
        .location
        .as_deref()
        .filter(|l| !l.is_empty())
        .unwrap_or(&rg.location);
    let loc_q = shell_quote(loc);
    let props = res.resource.properties.as_ref();

    match res.resource.azure_type.as_str() {
        "microsoft.network/virtualnetworks" => {
            let prefixes: Vec<String> = props
                .and_then(|p| p.pointer("/addressSpace/addressPrefixes"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(shell_quote)
                .collect();
            let mut cmd = format!(
                "az network vnet create --resource-group {rg_q} --name {name_q} --location {loc_q}"
            );
            if !prefixes.is_empty() {
                let _ = write!(cmd, " --address-prefixes {}", prefixes.join(" "));
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");

            if let Some(subnets) = props
                .and_then(|p| p.get("subnets"))
                .and_then(Value::as_array)
            {
                for subnet in subnets {
                    let Some(s_name) = subnet.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let s_props = subnet.get("properties");
                    let mut s_prefixes: Vec<String> = s_props
                        .and_then(|p| p.get("addressPrefixes"))
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(shell_quote)
                        .collect();
                    if s_prefixes.is_empty()
                        && let Some(single) = s_props
                            .and_then(|p| p.get("addressPrefix"))
                            .and_then(Value::as_str)
                    {
                        s_prefixes.push(shell_quote(single));
                    }
                    let mut scmd = format!(
                        "az network vnet subnet create --resource-group {rg_q} --vnet-name {name_q} --name {}",
                        shell_quote(s_name)
                    );
                    if !s_prefixes.is_empty() {
                        let _ = write!(scmd, " --address-prefixes {}", s_prefixes.join(" "));
                    }
                    let _ = writeln!(out, "{scmd}");
                }
            }
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.network/virtualnetworks/subnets" => {
            let vnet_name = parent_name_from_id(&res.resource.display_id, "virtualnetworks")
                .unwrap_or_else(|| "vnet".to_owned());
            let prefix = props
                .and_then(|p| p.get("addressPrefix"))
                .and_then(Value::as_str)
                .unwrap_or("10.0.0.0/24");
            let _ = writeln!(
                out,
                "az network vnet subnet create --resource-group {rg_q} --vnet-name {} --name {name_q} --address-prefixes {}",
                shell_quote(&vnet_name),
                shell_quote(prefix)
            );
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.network/networksecuritygroups" => {
            let mut cmd = format!(
                "az network nsg create --resource-group {rg_q} --name {name_q} --location {loc_q}"
            );
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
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
            let mut cmd = format!(
                "az network public-ip create --resource-group {rg_q} --name {name_q} --location {loc_q} --sku {} --allocation-method {}",
                shell_quote(sku),
                shell_quote(alloc)
            );
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.network/networkinterfaces" => {
            let first_cfg = props
                .and_then(|p| p.get("ipConfigurations"))
                .and_then(Value::as_array)
                .and_then(|a| a.first());
            let subnet_id = first_cfg
                .and_then(|c| c.pointer("/properties/subnet/id"))
                .and_then(Value::as_str);
            let pip_id = first_cfg
                .and_then(|c| c.pointer("/properties/publicIPAddress/id"))
                .and_then(Value::as_str);
            let mut cmd = format!(
                "az network nic create --resource-group {rg_q} --name {name_q} --location {loc_q}"
            );
            if let Some(subnet) = subnet_id {
                let _ = write!(cmd, " --subnet {}", shell_quote(subnet));
            }
            if let Some(pip) = pip_id {
                let _ = write!(cmd, " --public-ip-address {}", shell_quote(pip));
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.compute/virtualmachines" => {
            let vm_size = props
                .and_then(|p| p.pointer("/hardwareProfile/vmSize"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_B2s");
            let admin_user = props
                .and_then(|p| p.pointer("/osProfile/adminUsername"))
                .and_then(Value::as_str)
                .unwrap_or("azureuser");
            let nics: Vec<String> = props
                .and_then(|p| p.pointer("/networkProfile/networkInterfaces"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|n| n.get("id").and_then(Value::as_str))
                .map(shell_quote)
                .collect();
            let _ = writeln!(
                out,
                "# TODO: confirm --image and authentication (uses VM_ADMIN_PASSWORD from environment)."
            );
            let mut cmd = format!(
                "az vm create --resource-group {rg_q} --name {name_q} --location {loc_q} --size {} --admin-username {} --admin-password \"${{VM_ADMIN_PASSWORD:?Set VM_ADMIN_PASSWORD}}\"",
                shell_quote(vm_size),
                shell_quote(admin_user)
            );
            if !nics.is_empty() {
                let _ = write!(cmd, " --nics {}", nics.join(" "));
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.storage/storageaccounts" => {
            let sku = res
                .resource
                .sku
                .as_ref()
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_LRS");
            let kind = res.resource.kind.as_deref().unwrap_or("StorageV2");
            let min_tls = props
                .and_then(|p| p.get("minimumTlsVersion"))
                .and_then(Value::as_str)
                .unwrap_or("TLS1_2");
            let mut cmd = format!(
                "az storage account create --resource-group {rg_q} --name {name_q} --location {loc_q} --sku {} --kind {} --min-tls-version {}",
                shell_quote(sku),
                shell_quote(kind),
                shell_quote(min_tls)
            );
            if let Some(allow_pub) = props
                .and_then(|p| p.get("allowBlobPublicAccess"))
                .and_then(Value::as_bool)
            {
                let _ = write!(cmd, " --allow-blob-public-access {allow_pub}");
            }
            if let Some(shared_key) = props
                .and_then(|p| p.get("allowSharedKeyAccess"))
                .and_then(Value::as_bool)
            {
                let _ = write!(cmd, " --allow-shared-key-access {shared_key}");
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.keyvault/vaults" => {
            let sku = props
                .and_then(|p| p.pointer("/sku/name"))
                .and_then(Value::as_str)
                .unwrap_or("standard");
            let mut cmd = format!(
                "az keyvault create --resource-group {rg_q} --name {name_q} --location {loc_q} --sku {}",
                shell_quote(sku)
            );
            if props
                .and_then(|p| p.get("enablePurgeProtection"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                cmd.push_str(" --enable-purge-protection true");
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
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
            let is_linux = res
                .resource
                .kind
                .as_deref()
                .is_some_and(|k| k.to_ascii_lowercase().contains("linux"))
                || props
                    .and_then(|p| p.get("reserved"))
                    .and_then(Value::as_bool)
                    == Some(true);
            let mut cmd = format!(
                "az appservice plan create --resource-group {rg_q} --name {name_q} --location {loc_q} --sku {}",
                shell_quote(sku)
            );
            if is_linux {
                cmd.push_str(" --is-linux");
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.web/sites" => {
            let plan = props
                .and_then(|p| p.get("serverFarmId"))
                .and_then(Value::as_str)
                .map(short_name)
                .unwrap_or("app-service-plan");
            let mut cmd = format!(
                "az webapp create --resource-group {rg_q} --name {name_q} --plan {}",
                shell_quote(plan)
            );
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        "microsoft.containerservice/managedclusters" => {
            let pool = props
                .and_then(|p| p.get("agentPoolProfiles"))
                .and_then(Value::as_array)
                .and_then(|a| a.first());
            let node_count = pool
                .and_then(|p| p.get("count"))
                .and_then(Value::as_u64)
                .unwrap_or(1);
            let vm_size = pool
                .and_then(|p| p.get("vmSize"))
                .and_then(Value::as_str)
                .unwrap_or("Standard_D2s_v5");
            let mut cmd = format!(
                "az aks create --resource-group {rg_q} --name {name_q} --location {loc_q} --node-count {node_count} --node-vm-size {} --generate-ssh-keys",
                shell_quote(vm_size)
            );
            if let Some(ver) = props
                .and_then(|p| p.get("kubernetesVersion"))
                .and_then(Value::as_str)
            {
                let _ = write!(cmd, " --kubernetes-version {}", shell_quote(ver));
            }
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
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
            let mut cmd = format!(
                "az monitor log-analytics workspace create --resource-group {rg_q} --workspace-name {name_q} --location {loc_q} --sku {} --retention-time {retention}",
                shell_quote(sku)
            );
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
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
            let mut cmd = format!(
                "az acr create --resource-group {rg_q} --name {name_q} --location {loc_q} --sku {}",
                shell_quote(sku)
            );
            append_tags(&mut cmd, &res.tags);
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(true)
        }
        _ => {
            let (canonical_type, api_version, _) =
                curated_api_version(&res.resource.azure_type, &res.resource.display_id);
            let arm_name = arm_resource_name(&res.resource);
            let props_json = if res.cleaned_properties.is_null() {
                "{}".to_owned()
            } else {
                serde_json::to_string(&res.cleaned_properties)?
            };
            let _ = writeln!(
                out,
                "# Generic ARM fallback for {} (API {})",
                canonical_type, api_version
            );
            let cmd = format!(
                "az resource create --resource-group {rg_q} --name {} --resource-type {} --location {loc_q} --api-version {} --properties {}",
                shell_quote(&arm_name),
                shell_quote(&canonical_type),
                shell_quote(api_version),
                shell_quote(&props_json)
            );
            let _ = writeln!(out, "{cmd}");
            let _ = writeln!(out);
            Ok(false)
        }
    }
}

fn append_tags(cmd: &mut String, tags: &BTreeMap<String, String>) {
    if tags.is_empty() {
        return;
    }
    cmd.push_str(" --tags");
    for (k, v) in tags {
        let _ = write!(cmd, " {}", shell_quote(&format!("{k}={v}")));
    }
}

fn parent_name_from_id(display_id: &str, segment_lower: &str) -> Option<String> {
    let parts: Vec<&str> = display_id.split('/').collect();
    for pair in parts.windows(2) {
        if pair[0].eq_ignore_ascii_case(segment_lower) && !pair[1].is_empty() {
            return Some(pair[1].to_owned());
        }
    }
    None
}

/// Strictly POSIX single-quote an arbitrary string for safe inclusion in a
/// Bash command line.
pub fn shell_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_shell_quote_escapes_single_quotes_and_metacharacters() {
        assert_eq!(shell_quote("simple"), "'simple'");
        assert_eq!(shell_quote("it's $(rm -rf /)"), "'it'\\''s $(rm -rf /)'");
    }
}
