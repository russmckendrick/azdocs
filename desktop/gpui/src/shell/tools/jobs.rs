use super::*;
use azdocs::{
    cli::{DiagramArgs, DiagramFormat, DiagramType, ReportArgs},
    collect::{self, CollectRequest},
    commands,
    config::{Config, secrets::NativeSecretStore},
    querypack::QueryPack,
};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[derive(Clone, Default)]
pub(super) struct Export {
    pub(super) preset: Preset,
    pub destination: Option<PathBuf>,
    pub theme: Option<String>,
    pub reference: bool,
    pub subscription: Option<usize>,
    pub group: Option<usize>,
    pub severity: Option<SeverityArg>,
}
impl Export {
    pub fn write(
        self,
        e: &Estate,
        doc: &ConfigDocument,
        w: &Labels,
        cancel: &CancelToken,
    ) -> anyhow::Result<Outcome> {
        let snap = e.snapshot();
        let d = &w.desktop.exports;
        let dir = self.destination.context(d.choose_directory.clone())?;
        let path = e
            .path
            .as_ref()
            .context(w.desktop.shell.open_database.clone())?;
        let store = Store::open_read_only(path)?.with_tenant(Some(&snap.tenant));
        let mut config = doc.for_snapshot(&snap.tenant)?;
        let group = self.group.map(|i| &e.groups[i]);
        let sub = group
            .map(|g| g.subscription.clone())
            .or_else(|| self.subscription.map(|i| e.subscriptions[i].id.clone()));
        let group = group.map(|g| g.name.clone());
        if cancel.is_cancelled() {
            return Ok(Outcome::Stopped(d.cancelled.clone()));
        }
        let outputs = if let Some(format) = self.preset.report() {
            let args = ReportArgs {
                snapshot: snap.id.clone(),
                format,
                include_reference: self.reference && self.preset.supports_reference(),
                theme: self.theme,
                out: Some(dir),
                subscription: sub,
                resource_group: group,
                severity: self.severity,
            };
            commands::report::run_with_outputs(
                &config,
                doc.source.as_deref().and_then(|p| p.parent()),
                &store,
                &args,
            )?
        } else {
            let kind = DiagramType::Workbook;
            let format = DiagramFormat::Drawio;
            if let Some(theme) = self.theme {
                config.branding.theme = theme;
            }
            let tokens = azdocs::report::branding::theme_tokens(&config.branding)?;
            let args = DiagramArgs {
                snapshot: snap.id.clone(),
                diagram_type: kind,
                format,
                subscription: sub,
                resource_group: group,
                out: Some(commands::diagram::default_output_path(&dir, kind, format)),
            };
            commands::diagram::run_with_outputs(&store, &args, w, &tokens)?
        };
        Ok(Outcome::Files(outputs))
    }
}
pub(super) fn save(
    doc: &ConfigDocument,
    values: SettingsValues,
    secrets: BTreeMap<String, String>,
    migrate: bool,
) -> anyhow::Result<Outcome> {
    let path = doc
        .source
        .clone()
        .unwrap_or_else(azdocs::config::default_config_path);
    let next = doc.save(
        &path,
        &doc.revision,
        values,
        &secrets,
        migrate,
        &NativeSecretStore,
    )?;
    Ok(Outcome::Document(Arc::new(next)))
}

pub(super) fn check(config: Config, w: &Labels) -> anyhow::Result<Outcome> {
    let provider = commands::token_provider(&config)?;
    let check = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(azdocs::auth::diagnostics::inspect(
            commands::http_client(&config),
            &provider,
            &config.collect.subscriptions,
            config.cloud,
        ))?;
    Ok(Outcome::Message(connection_summary(&check, w)))
}

fn connection_summary(check: &azdocs::auth::diagnostics::ConnectionCheck, w: &Labels) -> String {
    let editor = &w.desktop.settings.editor;
    let access = &w.common.access;
    let n = check.subscriptions.len();
    let count = azdocs::labels::fill(
        w.desktop.overview.atlas.subscriptions.pick(n),
        &[("count", &n)],
    );
    let mut lines = vec![format!(
        "{} · {} · {}",
        editor["authenticated"],
        count,
        access.verdicts[check.verdict.as_str()]
    )];
    for issue in &check.issues {
        let message = &access.reasons[issue.kind.as_str()];
        lines.push(if issue.scope.is_empty() {
            message.clone()
        } else {
            format!("{message}  {}", issue.scope)
        });
    }
    lines.join("\n")
}

pub(super) fn collect(
    config: Config,
    w: &Labels,
    cancel: CancelToken,
    progress: &Progress,
    auto_capture: bool,
) -> anyhow::Result<Outcome> {
    let provider = commands::token_provider(&config)?;
    let tenant_id = config.credentials()?.tenant_id;
    let queries = QueryPack::load()?.all().into_iter().cloned().collect();
    let path = config.storage.db_path.clone();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let snap = runtime.block_on(async {
        let store = Store::open(&path)?;
        let client = Arc::new(commands::arg_client(&config, provider));
        let summary = collect::run_with_progress(
            &store,
            client,
            CollectRequest {
                tenant_id,
                queries,
                subscriptions: config.collect.subscriptions.clone(),
                concurrency: config.collect.concurrency,
                notes: Some(w.desktop.dialogs.collect_notes.clone()),
                audit: config.audit.clone(),
                quiet: true,
                cancel: cancel.clone(),
            },
            |p| {
                let _ = progress.try_send(format!(
                    "{}  {} / {}  ·  {}  {}",
                    w.common.websites.query_progress,
                    p.completed,
                    p.total,
                    w.common.websites.rows_count,
                    p.rows
                ));
            },
        )
        .await?;
        if summary.status.is_usable() && !cancel.is_cancelled() {
            let _ = progress.try_send(w.common.websites.discovering.clone());
            let rows = store.resources(&summary.snapshot_id)?;
            let evidence = collect::websites::WebsiteManagement::new(
                commands::token_provider(&config)?,
                config.cloud,
            )?
            .enrich(&rows)
            .await;
            let urls = collect::websites::discover(&rows, &evidence);
            store.save_website_inventory(&summary.snapshot_id, &urls, &evidence)?;
        }
        Ok::<_, anyhow::Error>(summary)
    })?;
    if snap.status == azdocs::model::SnapshotStatus::Cancelled {
        return Ok(Outcome::Stopped(
            w.desktop.shell.collection_cancelled.clone(),
        ));
    }
    use azdocs::model::SnapshotStatus;
    anyhow::ensure!(
        snap.status.is_usable(),
        "{}",
        w.desktop.overview.dashboard.query_failed
    );
    let mut msg = azdocs::labels::fill(
        if snap.status == SnapshotStatus::Warnings {
            &w.desktop.shell.collected_warnings
        } else {
            &w.desktop.shell.collected
        },
        &[
            ("rows", &snap.rows_ingested),
            ("failed", &snap.queries_failed),
            ("status", &snap.status.as_str()),
        ],
    );
    let mut status = Completion::Done;
    if auto_capture && !cancel.is_cancelled() {
        let _ = progress.try_send(w.common.websites.capture_preview.clone());
        let (summary, capture_status) = capture(&path, &snap.snapshot_id, false, None, &cancel, w)
            .unwrap_or_else(|e| (e.to_string(), Completion::Warning));
        msg.push(' ');
        msg.push_str(&summary);
        status = capture_status;
    }
    if snap.status != SnapshotStatus::Complete && status == Completion::Done {
        status = Completion::Warning;
    }
    Ok(Outcome::Collected(
        Source {
            path: Some(path),
            snapshot: Some(snap.snapshot_id),
        },
        msg,
        status,
    ))
}

pub(super) fn capture(
    path: &std::path::Path,
    id: &str,
    retry: bool,
    url: Option<String>,
    cancel: &CancelToken,
    w: &Labels,
) -> anyhow::Result<(String, Completion)> {
    let name = format!("gpui_capture{}", std::env::consts::EXE_SUFFIX);
    let mut helper = std::env::current_exe()?.with_file_name(&name);
    if !helper.is_file() && cfg!(debug_assertions) {
        helper = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/debug/examples")
            .join(name);
    }
    let mut process = Command::new(helper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context(w.gpui.capture_helper.clone())?;
    let mut pipe = process.stdin.take();
    let request = serde_json::json!([path,{"snapshotId":id,"urls":url.into_iter().collect::<Vec<_>>(),"retryOnly":retry}]);
    if let Some(stream) = pipe.as_mut() {
        writeln!(stream, "{request}")?;
    }
    while process.try_wait()?.is_none() {
        if cancel.is_cancelled() {
            pipe.take();
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    let out = process.wait_with_output()?;
    let t = &w.common.websites;
    anyhow::ensure!(out.status.success(), "{}", t.failure_detail);
    let summary: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    if summary["cancelled"] == true {
        return Ok((t.cancelled.clone(), Completion::Stopped));
    }
    if let Some(error) = summary["error"].as_str() {
        anyhow::bail!("{error}")
    }
    let status = if summary["failed"].as_u64().unwrap_or(0) > 0 {
        Completion::Warning
    } else {
        Completion::Done
    };
    Ok((
        azdocs::labels::fill(
            &t.complete,
            &[
                ("captured", &summary["captured"]),
                ("failed", &summary["failed"]),
                ("skipped", &summary["skipped"]),
            ],
        ),
        status,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn unit_connection_result_uses_readable_counts_and_reports_only_actual_issues() {
        use azdocs::auth::diagnostics::{
            AccessIssue, AccessIssueKind, ConnectionCheck, PermissionVerdict, VisibleSubscription,
        };
        let w = Labels::builtin().unwrap();
        let mut check = ConnectionCheck {
            checked_at: String::new(),
            subscriptions: vec![VisibleSubscription {
                id: String::new(),
                name: String::new(),
            }],
            inaccessible_subscriptions: vec![],
            verdict: PermissionVerdict::ReadOnly,
            grants: vec![],
            issues: vec![],
        };
        let clean = connection_summary(&check, &w);
        assert_eq!(clean.lines().count(), 1);
        assert!(clean.contains("1 subscription ·"));
        assert!(!clean.contains("[]"));
        check.subscriptions.push(check.subscriptions[0].clone());
        check.issues.push(AccessIssue {
            kind: AccessIssueKind::ConditionalGrant,
            scope: "scope-1".into(),
        });
        let warning = connection_summary(&check, &w);
        assert!(warning.contains("2 subscriptions"));
        assert!(warning.contains(&w.common.access.reasons["conditional_grant"]));
        assert!(warning.contains("scope-1"));
    }

    #[core::prelude::v1::test]
    #[ignore = "requires an explicitly supplied local snapshot"]
    fn integration_all_presets_export_an_existing_snapshot_offline() {
        let path = PathBuf::from(std::env::var_os("AZDOCS_GPUI_TEST_DB").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let labels = Labels::builtin().unwrap();
        let estate = Estate::load(
            Source {
                path: Some(path),
                snapshot: None,
            },
            &labels,
        )
        .unwrap();
        let doc = ConfigDocument::load(None).unwrap();
        for preset in Preset::ALL {
            let export = Export {
                preset,
                destination: Some(dir.path().to_owned()),
                ..Default::default()
            };
            let Outcome::Files(outputs) = export
                .write(&estate, &doc, &labels, &CancelToken::default())
                .unwrap()
            else {
                panic!()
            };
            assert!(outputs.iter().any(|p| p.starts_with(dir.path())
                && p.metadata().unwrap().len() > 0
                && p.extension().unwrap().to_string_lossy()
                    == labels.gpui.export_extensions[preset.id()].trim_start_matches('.')));
        }
    }

    #[core::prelude::v1::test]
    #[ignore = "requires the gpui_capture helper and a graphical session"]
    fn unit_capture_saves_a_png_when_given_a_local_snapshot_endpoint() {
        use azdocs::model::websites::{EndpointStatus, WebsiteEndpoint};
        use std::{io::Read, net::TcpListener};
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut conn in server.incoming().flatten() {
                let _ = conn.read(&mut [0; 4096]);
                let _ = conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<h1>Snapshot</h1>");
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("capture.db");
        let store = Store::open(&path).unwrap();
        let snap = store.create_snapshot("test", None).unwrap();
        store
            .set_snapshot_status(&snap.id, azdocs::model::SnapshotStatus::Complete)
            .unwrap();
        store
            .save_website_inventory(
                &snap.id,
                &[WebsiteEndpoint {
                    resource_id: "/test/site".into(),
                    resource_name: "test".into(),
                    source: "/".into(),
                    hostname: Some("127.0.0.1".into()),
                    url: Some(url.clone()),
                    status: EndpointStatus::Ready,
                }],
                &[],
            )
            .unwrap();
        drop(store);
        let (result, _) = capture(
            &path,
            &snap.id,
            false,
            Some(url),
            &CancelToken::default(),
            &Labels::builtin().unwrap(),
        )
        .unwrap();
        let rows = Store::open_read_only(&path)
            .unwrap()
            .website_captures(&snap.id, true)
            .unwrap();
        assert_eq!(rows.len(), 1, "{result}");
        assert!(
            rows[0].png.starts_with(b"\x89PNG\r\n\x1a\n"),
            "{result} {:?}",
            rows[0].error
        );
    }

    #[core::prelude::v1::test]
    fn unit_export_writes_workbooks_and_documents_from_read_only_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.db");
        let store = Store::open(&path).unwrap();
        let snap = store.create_snapshot("test", None).unwrap();
        let row=azdocs::collect::ingest::resource_from_row(&serde_json::json!({"id":"/subscriptions/test/resourcegroups/rg/providers/microsoft.compute/virtualmachines/sample","type":"microsoft.compute/virtualmachines","subscriptionId":"test","resourceGroup":"rg","name":"sample","location":"uksouth"})).unwrap();
        store.insert_resources(&snap.id, &[row]).unwrap();
        store
            .set_snapshot_status(&snap.id, azdocs::model::SnapshotStatus::Complete)
            .unwrap();
        drop(store);
        let before = std::fs::read(&path).unwrap();
        let w = Labels::builtin().unwrap();
        let e = Estate::load(
            Source {
                path: Some(path.clone()),
                snapshot: None,
            },
            &w,
        )
        .unwrap();
        let doc = ConfigDocument::parse("", None).unwrap();
        for preset in Preset::ALL {
            let job = Export {
                preset,
                destination: Some(dir.path().to_owned()),
                ..Default::default()
            };
            let Outcome::Files(files) = job.write(&e, &doc, &w, &CancelToken::default()).unwrap()
            else {
                panic!()
            };
            assert!(!files.is_empty());
            for file in files {
                assert!(file.starts_with(dir.path()));
                assert!(file.metadata().unwrap().len() > 0);
            }
        }
        assert_eq!(before, std::fs::read(path).unwrap());
    }
}
