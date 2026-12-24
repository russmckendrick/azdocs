//! `azdocs sample`, run as somebody trying azdocs would run it.

use std::path::Path;
use std::process::{Command, Output};

fn azdocs(folder: &Path, args: &[&str]) -> Output {
    // An empty config, so whatever this computer is set up for stays out of it.
    std::fs::write(folder.join("azdocs.toml"), "").unwrap();
    Command::new(env!("CARGO_BIN_EXE_azdocs"))
        .current_dir(folder)
        .args(["--config", "azdocs.toml"])
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn sample_writes_a_database_other_commands_read() {
    let folder = tempfile::tempdir().unwrap();
    let wrote = azdocs(
        folder.path(),
        &["sample", "contoso.db", "--date", "2026-12-01"],
    );
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));

    let listed = azdocs(
        folder.path(),
        &[
            "--db",
            "contoso.db",
            "snapshots",
            "list",
            "--format",
            "json",
        ],
    );
    assert!(listed.status.success(), "{}", text(&listed.stderr));
    let snapshots: Vec<serde_json::Value> = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(snapshots.len(), 6);
    assert!(text(&listed.stdout).contains("2026-12-01T07:30:00Z"));
}

#[test]
fn sample_leaves_a_file_alone_when_it_is_already_there() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("mine.db"), "precious").unwrap();
    let refused = azdocs(folder.path(), &["sample", "mine.db"]);
    assert!(!refused.status.success());
    assert!(text(&refused.stderr).contains("already exists"));
    assert_eq!(
        std::fs::read_to_string(folder.path().join("mine.db")).unwrap(),
        "precious"
    );
}

#[test]
fn sample_notes_a_name_when_it_breaks_the_naming_rules() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("small.toml"),
        r#"
[estate]
company = "Fabrikam"
tenant_id = "00000000-0000-0000-0000-000000000001"
required_tags = []
[[subscriptions]]
key = "one"
name = "One"
management_group = "mg-one"
[[groups]]
name = "rg-web-prod-uks-001"
subscription = "one"
location = "uksouth"
[[groups.resources]]
type = "Microsoft.Network/virtualNetworks"
name = "network-web-prod-uks-001"
[[snapshots]]
key = "only"
days_ago = 0
notes = "The only one"
"#,
    )
    .unwrap();
    let wrote = azdocs(
        folder.path(),
        &["sample", "small.db", "--estate", "small.toml"],
    );
    assert!(wrote.status.success(), "{}", text(&wrote.stderr));
    let said = text(&wrote.stdout);
    assert!(said.contains("network-web-prod-uks-001"), "{said}");
    assert!(said.contains("Fabrikam"), "{said}");
}
