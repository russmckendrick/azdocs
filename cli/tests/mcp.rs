#![cfg(feature = "mcp")]

//! The MCP server as a client sees it: the real program, spoken to in JSON-RPC
//! over its stdin and stdout.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use azdocs::store::Store;
use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    dir: tempfile::TempDir,
    next: u64,
}

impl Client {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("estate.db");
        common::seed_history(&Store::open(&db).unwrap());
        let config = dir.path().join("azdocs.toml");
        std::fs::write(&config, "").unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_azdocs"))
            .arg("--config")
            .arg(&config)
            .arg("--db")
            .arg(&db)
            .arg("mcp")
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut client = Self {
            stdin: child.stdin.take(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
            dir,
            next: 0,
        };
        let hello = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"},
            }),
        );
        assert_eq!(hello["serverInfo"]["name"], "azdocs");
        client.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn write(&mut self, message: &Value) {
        writeln!(self.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert_ne!(
                self.stdout.read_line(&mut line).unwrap(),
                0,
                "server hung up"
            );
            let message: Value = serde_json::from_str(&line).expect("stdout is only JSON-RPC");
            if message["id"] == id {
                assert!(message["error"].is_null(), "{message}");
                return message["result"].clone();
            }
        }
    }

    fn raw(&mut self, tool: &str, arguments: Value) -> (bool, String) {
        let result = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        (
            result["isError"] == true,
            result["content"][0]["text"].as_str().unwrap().to_owned(),
        )
    }

    /// Call a tool that should work; returns its JSON.
    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let (failed, text) = self.raw(tool, arguments);
        assert!(!failed, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    /// Call a tool that should refuse; returns why.
    fn refused(&mut self, tool: &str, arguments: Value) -> String {
        let (failed, text) = self.raw(tool, arguments);
        assert!(failed, "{text}");
        text
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn files(folder: &Path) -> usize {
    std::fs::read_dir(folder).map_or(0, |entries| {
        entries
            .map(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() { files(&path) } else { 1 }
            })
            .sum()
    })
}

#[test]
fn unit_tools_say_whether_they_only_read_when_listed() {
    let mut client = Client::new();
    let listed = client.request("tools/list", json!({}));
    let (reads, writes): (Vec<_>, Vec<_>) = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .partition(|tool| tool["annotations"]["readOnlyHint"] == true);
    let names = |tools: Vec<&Value>| {
        let mut names: Vec<_> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names(reads),
        [
            "compare_snapshots",
            "estate_summary",
            "get_resource",
            "list_findings",
            "list_snapshots",
            "search_resources",
            "trace_connections"
        ]
    );
    assert_eq!(
        names(writes),
        ["export_diagram", "export_infrastructure", "export_report"]
    );
}

#[test]
fn unit_summary_counts_the_latest_snapshot_when_none_is_named() {
    let mut client = Client::new();
    let snapshots = client.call("list_snapshots", json!({}));
    assert_eq!(snapshots["total"], 2);
    let summary = client.call("estate_summary", json!({}));
    assert_eq!(summary["snapshot"]["id"], snapshots["snapshots"][0]["id"]);
    assert_eq!(
        summary["previous_snapshot"],
        snapshots["snapshots"][1]["id"]
    );
    assert_eq!(summary["resources"], snapshots["snapshots"][0]["resources"]);
    assert_eq!(summary["subscriptions"].as_array().unwrap().len(), 2);
}

#[test]
fn unit_search_gives_the_total_when_the_list_is_cut() {
    let mut client = Client::new();
    let all = client.call("search_resources", json!({"subscription": "Production"}));
    let total = all["total"].as_u64().unwrap();
    assert!(total > 1);
    let first = client.call(
        "search_resources",
        json!({"subscription": "Production", "limit": 1}),
    );
    assert_eq!(first["total"], total);
    assert_eq!(first["returned"], 1);
    let second = client.call(
        "search_resources",
        json!({"subscription": "Production", "limit": 1, "offset": 1}),
    );
    assert_eq!(second["resources"][0], all["resources"][1]);
}

#[test]
fn unit_resource_reports_connections_and_can_be_traced_when_named() {
    let mut client = Client::new();
    let found = client.call(
        "search_resources",
        json!({"azure_type": "compute/virtualmachines"}),
    );
    let name = found["resources"][0]["name"].clone();
    let resource = client.call("get_resource", json!({"resource": name}));
    assert_eq!(resource["id"], found["resources"][0]["id"]);
    assert!(!resource["connections"].as_array().unwrap().is_empty());
    let near = client.call(
        "trace_connections",
        json!({"resource": resource["id"], "depth": 1}),
    );
    let far = client.call(
        "trace_connections",
        json!({"resource": resource["id"], "depth": 4}),
    );
    let reached = |trace: &Value| trace["resources"].as_array().unwrap().len();
    assert!(reached(&near) > 1);
    assert!(reached(&far) > reached(&near));
    assert_eq!(far["complete"], true);
}

#[test]
fn unit_findings_keep_only_severe_ones_when_a_severity_is_given() {
    let mut client = Client::new();
    let all = client.call("list_findings", json!({}));
    let high = client.call("list_findings", json!({"severity": "high"}));
    assert_eq!(high["total"], all["by_severity"]["high"]);
    assert!(high["total"].as_u64() < all["total"].as_u64());
    assert!(
        client
            .refused("list_findings", json!({"severity": "urgent"}))
            .contains("urgent")
    );
}

#[test]
fn unit_compare_uses_the_previous_snapshot_when_none_is_named() {
    let mut client = Client::new();
    let changes = client.call("compare_snapshots", json!({}));
    assert!(changes["resources_added"]["total"].as_u64().unwrap() > 0);
    assert!(changes["resources_changed"]["total"].as_u64().unwrap() > 0);
}

#[test]
fn unit_exports_write_files_and_keep_stdout_clean_when_asked() {
    let mut client = Client::new();
    let folder = client.path("exports");
    let (failed, text) = client.raw("export_report", json!({"folder": folder, "format": "md"}));
    assert!(!failed, "{text}");
    assert!(text.contains("exports"), "{text}");
    let reports = files(&folder);
    assert!(reports > 0);
    let (failed, text) = client.raw(
        "export_diagram",
        json!({"folder": folder, "diagram": "network", "format": "svg"}),
    );
    assert!(!failed, "{text}");
    assert_eq!(files(&folder), reports + 1);
    let (failed, text) = client.raw(
        "export_infrastructure",
        json!({"folder": folder, "format": "bicep"}),
    );
    assert!(!failed, "{text}");
    assert!(files(&folder.join("bicep")) > 0);
    // The stream still speaks JSON-RPC after commands that print.
    client.call("list_snapshots", json!({}));
}

#[test]
fn unit_a_report_export_takes_the_report_it_should_be() {
    let mut client = Client::new();
    let folder = client.path("exports");
    let (failed, text) = client.raw(
        "export_report",
        json!({"folder": folder, "format": "pptx", "report": "findings", "everything": true}),
    );
    assert!(!failed, "{text}");
    assert!(folder.join("findings-summary.pptx").exists(), "{text}");
    assert!(
        client
            .refused(
                "export_report",
                json!({"folder": folder, "format": "pdf", "report": "assessment"})
            )
            .contains("assessment")
    );
}

#[test]
fn unit_export_refuses_a_relative_folder_or_an_unknown_format() {
    let mut client = Client::new();
    assert!(
        client
            .refused("export_report", json!({"folder": "out", "format": "md"}))
            .contains("absolute")
    );
    let folder = client.path("exports");
    assert!(
        client
            .refused("export_report", json!({"folder": folder, "format": "rtf"}))
            .contains("rtf")
    );
}

#[test]
fn unit_unknown_resource_is_refused_with_a_way_forward() {
    let mut client = Client::new();
    assert!(
        client
            .refused("get_resource", json!({"resource": "no-such-thing"}))
            .contains("search_resources")
    );
}
