//! The tools that write files.
//!
//! The export commands report progress on stdout, which here belongs to the
//! protocol. So each export is this same program run as its own command, and
//! what it prints becomes the answer.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Result, bail, ensure};

use super::{DiagramParams, IacParams, ReportParams, Session};

pub fn report(session: &Session, p: ReportParams) -> Result<String> {
    let mut args = options(&p.folder, "format", &p.format)?;
    push(&mut args, "report", p.report);
    if p.everything == Some(true) {
        args.push("--everything".into());
    }
    push(&mut args, "severity", p.severity);
    scope(&mut args, p.snapshot, p.subscription, p.resource_group);
    run(session, "report", args)
}

pub fn diagram(session: &Session, p: DiagramParams) -> Result<String> {
    ensure_absolute(&p.folder)?;
    let fans_out = matches!(p.diagram.as_str(), "vnets" | "resource-groups");
    let extension = match p.format.as_str() {
        "mermaid" => "mmd",
        other => other,
    };
    ensure!(
        extension.chars().all(|c| c.is_ascii_alphanumeric())
            && p.diagram
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '-'),
        "unknown diagram or format"
    );
    // `--out` is a file for one diagram and a folder for a set of them.
    let out = if fans_out {
        p.folder.join(&p.diagram)
    } else {
        p.folder.join(format!("azdocs-{}.{extension}", p.diagram))
    };
    std::fs::create_dir_all(&p.folder)?;
    let mut args = options(&out, "format", &p.format)?;
    push(&mut args, "type", Some(p.diagram));
    scope(&mut args, p.snapshot, p.subscription, p.resource_group);
    run(session, "diagram", args)
}

pub fn infrastructure(session: &Session, p: IacParams) -> Result<String> {
    let mut args = options(&p.folder, "format", &p.format)?;
    scope(&mut args, p.snapshot, p.subscription, p.resource_group);
    run(session, "iac", args)
}

/// An assistant starts the server from a folder of its own choosing, so a
/// relative path would put files where nobody looks.
fn ensure_absolute(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute(),
        "folder must be an absolute path, not {}",
        path.display()
    );
    Ok(())
}

fn options(out: &Path, name: &str, value: &str) -> Result<Vec<OsString>> {
    ensure_absolute(out)?;
    let mut args = vec![joined("out", out.as_os_str().to_owned())];
    push(&mut args, name, Some(value.to_owned()));
    Ok(args)
}

/// `--name=value` in one piece, so a value that starts with a dash stays a
/// value.
fn joined(name: &str, value: OsString) -> OsString {
    let mut arg = OsString::from(format!("--{name}="));
    arg.push(value);
    arg
}

fn push(args: &mut Vec<OsString>, name: &str, value: Option<String>) {
    args.extend(value.map(|value| joined(name, value.into())));
}

fn scope(
    args: &mut Vec<OsString>,
    snapshot: Option<String>,
    subscription: Option<String>,
    resource_group: Option<String>,
) {
    push(args, "snapshot", snapshot);
    push(args, "subscription", subscription);
    push(args, "resource-group", resource_group);
}

fn run(session: &Session, command: &str, args: Vec<OsString>) -> Result<String> {
    let mut process = Command::new(std::env::current_exe()?);
    process.arg("--no-color");
    if let Some(path) = &session.config {
        process.arg(joined("config", path.into()));
    }
    if let Some(path) = &session.db {
        process.arg(joined("db", path.into()));
    }
    if let Some(tenant) = &session.tenant {
        process.arg(joined("tenant", tenant.into()));
    }
    let output = process
        .arg(command)
        .args(args)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
