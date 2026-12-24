//! Offline Bicep template emitter.
//!
//! Writes:
//! - `bicep/main.bicep` (subscription-scoped entry point)
//! - `bicep/modules/<rg>.bicep` (one module per resource group)
//! - `bicep/main.bicepparam` (starter parameters file)

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::error::IacError;
use crate::iac::{
    IacContext, IacExportSummary, IacResource, IacResourceGroup, arm_resource_name, clean_identity,
    curated_api_version,
};

/// Which write-only secret parameters a resource group needs.
#[derive(Debug, Default, Clone, Copy)]
struct SecretNeeds {
    vm_admin_password: bool,
    sql_admin_password: bool,
    postgres_admin_password: bool,
}

impl SecretNeeds {
    fn for_group(rg: &IacResourceGroup) -> Self {
        let mut needs = Self::default();
        for res in &rg.resources {
            match res.resource.azure_type.as_str() {
                "microsoft.compute/virtualmachines" => needs.vm_admin_password = true,
                "microsoft.sql/servers" => needs.sql_admin_password = true,
                "microsoft.dbforpostgresql/flexibleservers"
                | "microsoft.dbformysql/flexibleservers" => needs.postgres_admin_password = true,
                _ => {}
            }
        }
        needs
    }

    fn merge(&mut self, other: Self) {
        self.vm_admin_password |= other.vm_admin_password;
        self.sql_admin_password |= other.sql_admin_password;
        self.postgres_admin_password |= other.postgres_admin_password;
    }

    fn any(self) -> bool {
        self.vm_admin_password || self.sql_admin_password || self.postgres_admin_password
    }
}

/// Render Bicep templates in memory (`bicep/main.bicep`, `bicep/main.bicepparam`,
/// and `bicep/modules/<rg>.bicep`).
pub fn render(ctx: &IacContext) -> super::GeneratedBundle {
    let mut bundle = super::GeneratedBundle {
        total_resources: ctx.total_resources,
        ..Default::default()
    };

    let mut global_secrets = SecretNeeds::default();
    let mut group_secrets: Vec<(&IacResourceGroup, SecretNeeds)> = Vec::new();
    for rg in ctx.all_resource_groups() {
        let needs = SecretNeeds::for_group(rg);
        global_secrets.merge(needs);
        group_secrets.push((rg, needs));
    }

    bundle.files.push(super::GeneratedFile {
        path: "bicep/main.bicep".to_owned(),
        content: render_main(ctx, global_secrets),
    });
    bundle.files.push(super::GeneratedFile {
        path: "bicep/main.bicepparam".to_owned(),
        content: render_bicepparam(ctx, global_secrets),
    });

    let mut fallback_types: BTreeSet<String> = BTreeSet::new();
    for (rg, needs) in group_secrets {
        let (module_src, native, fallback) = render_module(ctx, rg, needs, &mut fallback_types);
        bundle.native_resources += native;
        bundle.fallback_resources += fallback;
        bundle.files.push(super::GeneratedFile {
            path: format!("bicep/modules/{}.bicep", rg.file_slug),
            content: module_src,
        });
    }

    if global_secrets.any() {
        bundle.notes.push(
            "Write-only secrets (VM/database admin passwords) are not stored in Azure Resource Graph; supply @secure() parameters before deployment.".to_owned(),
        );
    }
    if !fallback_types.is_empty() {
        bundle.notes.push(format!(
            "{} resource(s) used the fallback API version (2023-01-01); verify API versions for: {}",
            bundle.fallback_resources,
            fallback_types.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if ctx.subscriptions.len() > 1 {
        bundle.notes.push(format!(
            "Snapshot spans {} subscriptions; main.bicep targets one subscription per deployment — scope with --subscription for per-subscription deployments.",
            ctx.subscriptions.len()
        ));
    }

    bundle
}

/// Emit Bicep templates under `<out_root>/bicep/`.
pub fn write(ctx: &IacContext, out_root: &Path) -> Result<IacExportSummary, IacError> {
    super::write_bundle(&render(ctx), out_root)
}

fn render_main(ctx: &IacContext, secrets: SecretNeeds) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated offline by azdocs from snapshot {}",
        ctx.snapshot_id
    );
    let _ = writeln!(
        out,
        "// Tenant: {} | Collected: {}",
        ctx.tenant_id, ctx.created_at
    );
    let _ = writeln!(
        out,
        "// Starter Bicep template — review TODO comments, write-only secrets, and API versions before deploying."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "targetScope = 'subscription'");
    let _ = writeln!(out);

    write_secure_params(&mut out, secrets);

    for sub in &ctx.subscriptions {
        let _ = writeln!(
            out,
            "// Subscription: {} ({})",
            sub.display_name, sub.subscription_id
        );
        for rg in &sub.resource_groups {
            let needs = SecretNeeds::for_group(rg);
            if rg.location_inferred {
                let _ = writeln!(
                    out,
                    "// TODO: confirm location for resource group '{}' (inferred from resources)",
                    rg.name
                );
            }
            let _ = writeln!(
                out,
                "resource {} 'Microsoft.Resources/resourceGroups@2024-03-01' = {{",
                rg.ident
            );
            let _ = writeln!(out, "  name: {}", bicep_string(&rg.name));
            let _ = writeln!(out, "  location: {}", bicep_string(&rg.location));
            if !rg.tags.is_empty() {
                let _ = writeln!(out, "  tags: {{");
                for (k, v) in &rg.tags {
                    let _ = writeln!(out, "    {}: {}", bicep_key(k), bicep_string(v));
                }
                let _ = writeln!(out, "  }}");
            }
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);

            let _ = writeln!(
                out,
                "module {}_resources './modules/{}.bicep' = {{",
                rg.ident, rg.file_slug
            );
            let _ = writeln!(
                out,
                "  name: {}",
                bicep_string(&format!("deploy-{}", rg.file_slug))
            );
            let _ = writeln!(out, "  scope: {}", rg.ident);
            let _ = writeln!(out, "  params: {{");
            let _ = writeln!(out, "    location: {}.location", rg.ident);
            if needs.vm_admin_password {
                let _ = writeln!(out, "    vmAdminPassword: vmAdminPassword");
            }
            if needs.sql_admin_password {
                let _ = writeln!(out, "    sqlAdminPassword: sqlAdminPassword");
            }
            if needs.postgres_admin_password {
                let _ = writeln!(out, "    postgresAdminPassword: postgresAdminPassword");
            }
            let _ = writeln!(out, "  }}");
            let _ = writeln!(out, "}}");
            let _ = writeln!(out);
        }
    }

    out
}

fn render_bicepparam(ctx: &IacContext, secrets: SecretNeeds) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated offline by azdocs from snapshot {}",
        ctx.snapshot_id
    );
    let _ = writeln!(out, "using './main.bicep'");
    let _ = writeln!(out);
    if secrets.any() {
        let _ = writeln!(
            out,
            "// TODO: supply write-only secrets via Key Vault or environment variables before deploying."
        );
        if secrets.vm_admin_password {
            let _ = writeln!(
                out,
                "// param vmAdminPassword = readEnvironmentVariable('VM_ADMIN_PASSWORD')"
            );
        }
        if secrets.sql_admin_password {
            let _ = writeln!(
                out,
                "// param sqlAdminPassword = readEnvironmentVariable('SQL_ADMIN_PASSWORD')"
            );
        }
        if secrets.postgres_admin_password {
            let _ = writeln!(
                out,
                "// param postgresAdminPassword = readEnvironmentVariable('POSTGRES_ADMIN_PASSWORD')"
            );
        }
    } else {
        let _ = writeln!(out, "// No required parameters detected for this scope.");
    }
    out
}

fn render_module(
    ctx: &IacContext,
    rg: &IacResourceGroup,
    secrets: SecretNeeds,
    fallback_types: &mut BTreeSet<String>,
) -> (String, usize, usize) {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Resource group: {} (subscription: {})",
        rg.name, rg.subscription_id
    );
    let _ = writeln!(out, "// Snapshot: {}", ctx.snapshot_id);
    let _ = writeln!(out);
    let _ = writeln!(out, "targetScope = 'resourceGroup'");
    let _ = writeln!(out);
    let _ = writeln!(out, "param location string = resourceGroup().location");
    let _ = writeln!(out);

    write_secure_params(&mut out, secrets);

    let mut native = 0usize;
    let mut fallback = 0usize;

    for res in &rg.resources {
        let (canonical_type, api_version, is_curated) =
            curated_api_version(&res.resource.azure_type, &res.resource.display_id);
        if is_curated {
            native += 1;
        } else {
            fallback += 1;
            fallback_types.insert(canonical_type.clone());
            let _ = writeln!(
                out,
                "// TODO: verify API version for {} (used fallback {})",
                canonical_type, api_version
            );
        }

        write_secret_todo_comment(&mut out, res);

        let _ = writeln!(
            out,
            "resource {} '{}@{}' = {{",
            res.ident, canonical_type, api_version
        );
        let arm_name = arm_resource_name(&res.resource);
        let _ = writeln!(out, "  name: {}", bicep_string(&arm_name));

        if let Some(loc) = res.resource.location.as_deref().filter(|l| !l.is_empty()) {
            if loc.eq_ignore_ascii_case(&rg.location) {
                let _ = writeln!(out, "  location: location");
            } else {
                let _ = writeln!(out, "  location: {}", bicep_string(loc));
            }
        }

        if let Some(kind) = res.resource.kind.as_deref().filter(|k| !k.is_empty()) {
            let _ = writeln!(out, "  kind: {}", bicep_string(kind));
        }

        if let Some(sku) = res.resource.sku.as_ref().filter(|v| !v.is_null()) {
            let _ = write!(out, "  sku: ");
            write_bicep_value(&mut out, sku, 2);
            let _ = writeln!(out);
        }

        if let Some(identity) = res.resource.identity.as_ref().and_then(clean_identity) {
            let _ = write!(out, "  identity: ");
            write_bicep_value(&mut out, &identity, 2);
            let _ = writeln!(out);
        }

        if !res.tags.is_empty() {
            let _ = writeln!(out, "  tags: {{");
            for (k, v) in &res.tags {
                let _ = writeln!(out, "    {}: {}", bicep_key(k), bicep_string(v));
            }
            let _ = writeln!(out, "  }}");
        }

        if !res.cleaned_properties.is_null() {
            let _ = write!(out, "  properties: ");
            write_bicep_value(&mut out, &res.cleaned_properties, 2);
            let _ = writeln!(out);
        }

        if !res.depends_on.is_empty() {
            let _ = writeln!(out, "  dependsOn: [");
            for dep in &res.depends_on {
                let _ = writeln!(out, "    {dep}");
            }
            let _ = writeln!(out, "  ]");
        }

        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    (out, native, fallback)
}

fn write_secure_params(out: &mut String, secrets: SecretNeeds) {
    if !secrets.any() {
        return;
    }
    let _ = writeln!(
        out,
        "// TODO: write-only credentials are not returned by Azure Resource Graph; supply values via Key Vault or parameters."
    );
    if secrets.vm_admin_password {
        let _ = writeln!(out, "@secure()");
        let _ = writeln!(out, "param vmAdminPassword string");
        let _ = writeln!(out);
    }
    if secrets.sql_admin_password {
        let _ = writeln!(out, "@secure()");
        let _ = writeln!(out, "param sqlAdminPassword string");
        let _ = writeln!(out);
    }
    if secrets.postgres_admin_password {
        let _ = writeln!(out, "@secure()");
        let _ = writeln!(out, "param postgresAdminPassword string");
        let _ = writeln!(out);
    }
}

fn write_secret_todo_comment(out: &mut String, res: &IacResource) {
    match res.resource.azure_type.as_str() {
        "microsoft.compute/virtualmachines" => {
            let _ = writeln!(
                out,
                "// TODO: supply osProfile.adminUsername and osProfile.adminPassword (vmAdminPassword) or SSH public key"
            );
        }
        "microsoft.sql/servers" => {
            let _ = writeln!(
                out,
                "// TODO: supply administratorLogin and administratorLoginPassword (sqlAdminPassword)"
            );
        }
        "microsoft.dbforpostgresql/flexibleservers" | "microsoft.dbformysql/flexibleservers" => {
            let _ = writeln!(
                out,
                "// TODO: supply administratorLogin and administratorLoginPassword (postgresAdminPassword)"
            );
        }
        _ => {}
    }
}

/// Format a Bicep single-quoted string literal, escaping `\`, `'`, and `${`.
pub(crate) fn bicep_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

fn bicep_key(key: &str) -> String {
    let valid_bare = !key.is_empty()
        && key
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid_bare {
        key.to_owned()
    } else {
        bicep_string(key)
    }
}

fn write_bicep_value(out: &mut String, value: &Value, indent: usize) {
    let pad = " ".repeat(indent);
    let inner_pad = " ".repeat(indent + 2);
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let _ = write!(out, "{n}");
        }
        Value::String(s) => out.push_str(&bicep_string(s)),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for item in items {
                out.push_str(&inner_pad);
                write_bicep_value(out, item, indent + 2);
                out.push('\n');
            }
            out.push_str(&pad);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for k in keys {
                if let Some(v) = map.get(k) {
                    let _ = write!(out, "{inner_pad}{}: ", bicep_key(k));
                    write_bicep_value(out, v, indent + 2);
                    out.push('\n');
                }
            }
            out.push_str(&pad);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_bicep_string_escapes_quotes_backslashes_and_interpolation() {
        assert_eq!(bicep_string("hello"), "'hello'");
        assert_eq!(bicep_string("it's ${var}\\x"), "'it\\'s \\${var}\\\\x'");
    }
}
