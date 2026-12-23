mod common;

use std::fs;
use std::path::Path;

use azdocs::cli::{IacArgs, IacFormat};
use azdocs::commands;
use azdocs::iac::{IacContext, azcli, bicep, terraform};
use azdocs::labels::Labels;
use azdocs::report::ReportScope;
use azdocs::store::Store;

fn seeded() -> (Store, String) {
    let store = Store::open_in_memory().unwrap();
    let id = common::seed_estate(&store);
    (store, id)
}

fn iac_insta_settings(snapshot_id: &str) -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    // Snapshot IDs are UUIDs (hex digits and hyphens), safe as literal regexes.
    settings.add_filter(snapshot_id, "[snapshot-id]");
    settings.add_filter(
        r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})",
        "[timestamp]",
    );
    settings
}

fn read_tree(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    if !dir.is_dir() {
        return;
    }
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_files(base, &path, out);
        } else {
            let rel = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let content = fs::read_to_string(&path).unwrap();
            out.push((rel, content));
        }
    }
}

#[test]
fn integration_iac_exports_are_deterministic_across_runs() {
    let (store, id) = seeded();
    let ctx = IacContext::build(&store, &id, &ReportScope::default()).unwrap();

    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();

    bicep::write(&ctx, dir_a.path()).unwrap();
    terraform::write(&ctx, dir_a.path()).unwrap();
    azcli::write(&ctx, dir_a.path()).unwrap();

    bicep::write(&ctx, dir_b.path()).unwrap();
    terraform::write(&ctx, dir_b.path()).unwrap();
    azcli::write(&ctx, dir_b.path()).unwrap();

    assert_eq!(read_tree(dir_a.path()), read_tree(dir_b.path()));
}

#[test]
fn integration_bicep_emits_valid_structure_and_matches_golden() {
    let (store, id) = seeded();
    let ctx = IacContext::build(&store, &id, &ReportScope::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let summary = bicep::write(&ctx, dir.path()).unwrap();
    assert!(summary.total_resources > 0);
    assert!(
        summary
            .written_files
            .contains(&dir.path().join("bicep/main.bicep"))
    );
    assert!(
        summary
            .written_files
            .contains(&dir.path().join("bicep/main.bicepparam"))
    );

    let main_bicep = fs::read_to_string(dir.path().join("bicep/main.bicep")).unwrap();
    assert!(main_bicep.contains("targetScope = 'subscription'"));
    assert!(main_bicep.contains("@secure()\nparam vmAdminPassword string"));
    assert!(main_bicep.contains("@secure()\nparam sqlAdminPassword string"));

    let rg_app = fs::read_to_string(dir.path().join("bicep/modules/rg_app.bicep")).unwrap();
    assert!(rg_app.contains("targetScope = 'resourceGroup'"));
    assert!(rg_app.contains("Microsoft.Compute/virtualMachines@2024-07-01"));
    assert!(rg_app.contains("dependsOn: ["));
    assert!(rg_app.contains("// TODO: supply osProfile.adminUsername"));
    assert!(!rg_app.contains("provisioningState"));

    iac_insta_settings(&id).bind(|| {
        insta::assert_snapshot!("iac_bicep_main", main_bicep);
    });
}

#[test]
fn integration_terraform_emits_native_and_azapi_with_imports_and_matches_golden() {
    let (store, id) = seeded();
    let ctx = IacContext::build(&store, &id, &ReportScope::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let summary = terraform::write(&ctx, dir.path()).unwrap();
    assert!(summary.native_resources > 0);
    assert!(summary.fallback_resources > 0);
    assert_eq!(
        summary.native_resources + summary.fallback_resources,
        summary.total_resources
    );

    let versions = fs::read_to_string(dir.path().join("terraform/versions.tf")).unwrap();
    assert!(versions.contains("hashicorp/azurerm"));
    assert!(versions.contains("azure/azapi"));

    let main_tf = fs::read_to_string(dir.path().join("terraform/main.tf")).unwrap();
    assert!(main_tf.contains("resource \"azurerm_resource_group\""));

    let rg_app = fs::read_to_string(dir.path().join("terraform/rg_app.tf")).unwrap();
    assert!(rg_app.contains("resource \"azurerm_virtual_network\""));
    assert!(rg_app.contains("resource \"azurerm_subnet\""));
    assert!(rg_app.contains("resource \"azurerm_linux_virtual_machine\""));
    assert!(rg_app.contains("resource \"azurerm_storage_account\""));
    assert!(rg_app.contains("resource \"azurerm_key_vault\""));
    assert!(rg_app.contains("resource \"azurerm_mssql_server\""));
    assert!(rg_app.contains("resource \"azurerm_mssql_database\""));
    assert!(rg_app.contains("resource \"azurerm_kubernetes_cluster\""));
    assert!(rg_app.contains("resource \"azurerm_log_analytics_workspace\""));
    assert!(rg_app.contains("resource \"azurerm_private_endpoint\""));
    // Non-native types (e.g. AVD host pool) fall back to azapi_resource.
    assert!(rg_app.contains("resource \"azapi_resource\""));

    let imports_tf = fs::read_to_string(dir.path().join("terraform/imports.tf")).unwrap();
    assert!(imports_tf.contains("import {"));
    assert!(imports_tf.contains("/subscriptions/sub-prod/resourceGroups/rg-app/providers/Microsoft.Storage/storageAccounts/stprodapp01"));

    iac_insta_settings(&id).bind(|| {
        insta::assert_snapshot!("iac_terraform_main", main_tf);
    });
}

#[test]
fn integration_azcli_emits_quoted_scripts_and_matches_golden() {
    let (store, id) = seeded();
    let ctx = IacContext::build(&store, &id, &ReportScope::default()).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let summary = azcli::write(&ctx, dir.path()).unwrap();
    assert!(summary.native_resources > 0);
    assert!(summary.fallback_resources > 0);

    let deploy = fs::read_to_string(dir.path().join("azcli/deploy.sh")).unwrap();
    assert!(deploy.starts_with("#!/usr/bin/env bash\nset -euo pipefail\n"));
    assert!(deploy.contains("az account set --subscription 'sub-prod'"));
    assert!(deploy.contains("az group create --name 'rg-app'"));
    assert!(deploy.contains("VM_ADMIN_PASSWORD:?"));

    let rg_app = fs::read_to_string(dir.path().join("azcli/rg_app.sh")).unwrap();
    assert!(rg_app.contains("az network vnet create"));
    assert!(rg_app.contains("az vm create"));
    assert!(rg_app.contains("az storage account create"));
    assert!(rg_app.contains("az keyvault create"));
    assert!(rg_app.contains("az aks create"));
    assert!(rg_app.contains("az resource create"));

    iac_insta_settings(&id).bind(|| {
        insta::assert_snapshot!("iac_azcli_deploy", deploy);
    });
}

#[test]
fn integration_iac_command_respects_subscription_and_group_scope() {
    let (store, id) = seeded();
    let dir = tempfile::tempdir().unwrap();
    let labels = Labels::builtin().unwrap();

    let args = IacArgs {
        snapshot: id,
        format: IacFormat::All,
        subscription: Some("sub-dev".to_owned()),
        resource_group: Some("rg-dev".to_owned()),
        out: Some(dir.path().to_path_buf()),
    };

    let outputs = commands::iac::run_with_outputs(&store, &args, &labels).unwrap();
    assert!(!outputs.is_empty());

    let main_bicep = fs::read_to_string(dir.path().join("bicep/main.bicep")).unwrap();
    assert!(main_bicep.contains("rg-dev"));
    assert!(!main_bicep.contains("rg-app"));
    assert!(!main_bicep.contains("rg-network"));

    let rg_dev_tf = fs::read_to_string(dir.path().join("terraform/rg_dev.tf")).unwrap();
    assert!(rg_dev_tf.contains("azurerm_service_plan"));
    assert!(rg_dev_tf.contains("azurerm_linux_web_app"));
}
