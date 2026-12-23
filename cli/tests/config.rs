//! `azdocs config show` as a user runs it, with an environment that must not
//! leak into named profiles or the output.

use azdocs::config::ConfigDocument;

const TENANT: &str = "11111111-1111-4111-8111-111111111111";
const CLIENT: &str = "22222222-2222-4222-8222-222222222222";

#[test]
fn unit_named_profiles_ignore_global_identity_overrides_and_exports_redact_secrets() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.toml");
    std::fs::write(
        &path,
        format!(
            "schema_version = 2\ndefault_tenant = \"acme\"\n\n[tenants.acme]\nname = \"Acme\"\n\
             tenant_id = \"{TENANT}\"\nclient_id = \"{CLIENT}\"\n"
        ),
    )
    .unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_azdocs"))
        .args(["--config", path.to_str().unwrap(), "config", "show"])
        .env("AZDOCS_TENANT_ID", CLIENT)
        .env("AZDOCS_CLIENT_ID", TENANT)
        .env("AZDOCS_CLIENT_SECRET", "never-export-environment-secret")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("never-export-environment-secret"));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["resolved"]["auth"]["tenant_id"], TENANT);
    assert_eq!(json["resolved"]["auth"]["client_id"], CLIENT);
}
#[test]
fn unit_legacy_runtime_environment_overrides_do_not_change_the_editable_document() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.toml");
    let raw = format!(
        "[auth]\ntenant_id='{TENANT}'\nclient_id='{CLIENT}'\nclient_secret='never-export-file-secret'\n"
    );
    std::fs::write(&path, &raw).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_azdocs"))
        .args(["--config", path.to_str().unwrap(), "config", "show"])
        .env("AZDOCS_TENANT_ID", CLIENT)
        .env("AZDOCS_CLIENT_SECRET", "never-export-environment-secret")
        .env_remove("AZDOCS_CLIENT_ID")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("never-export"));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["resolved"]["auth"]["tenant_id"], CLIENT);
    let document = ConfigDocument::load(Some(&path)).unwrap();
    let (migrated, _) = document.migration("acme", "Acme").unwrap();
    assert_eq!(migrated.tenants["acme"].tenant_id, TENANT);
    assert_eq!(std::fs::read_to_string(path).unwrap(), raw);
}
