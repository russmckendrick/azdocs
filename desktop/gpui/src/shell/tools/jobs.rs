use super::collect::{Collecting, Stage, Step};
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
    pub(super) paper: Paper,
    pub destination: Option<PathBuf>,
    pub theme: Option<String>,
    pub everything: bool,
    pub subscription: Option<usize>,
    pub group: Option<usize>,
    pub severity: Option<SeverityArg>,
}
impl Export {
    /// The subscription and the group by name, as the exporters take them.
    pub fn scope(&self, e: &Estate) -> (Option<String>, Option<String>) {
        let group = self.group.map(|i| &e.groups[i]);
        let subscription = group
            .map(|g| g.subscription.clone())
            .or_else(|| self.subscription.map(|i| e.subscriptions[i].id.clone()));
        (subscription, group.map(|g| g.name.clone()))
    }

    pub fn write(
        self,
        e: &Estate,
        doc: &ConfigDocument,
        w: &Labels,
        cancel: &CancelToken,
    ) -> anyhow::Result<Outcome> {
        let snap = e.snapshot();
        let d = &w.desktop.exports;
        let (sub, group) = self.scope(e);
        let dir = self.destination.context(d.choose_directory.clone())?;
        let store = Store::open_read_only(&e.database)?.with_tenant(Some(&snap.tenant));
        let mut config = doc.for_snapshot(&snap.tenant)?;
        if cancel.is_cancelled() {
            return Ok(Outcome::Stopped(d.cancelled.clone()));
        }
        let outputs = if self.preset != Preset::Diagram {
            let (report, format) = match self.preset.report() {
                Some(report) => (report, self.paper.format()),
                // The workbook holds all of it, so there is nothing to choose.
                None => (PrintedReport::Full, ReportFormat::Xlsx),
            };
            let args = ReportArgs {
                report,
                everything: self.everything
                    && self.preset.report().is_some()
                    && self.paper.holds_everything(),
                snapshot: snap.id.clone(),
                format,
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
    let at = std::cell::RefCell::new(Collecting::default());
    let say = |text: String, stage: Stage| {
        let mut at = at.borrow_mut();
        at.stage = stage;
        let _ = progress.try_send(Step {
            text,
            collecting: Some(at.clone()),
        });
    };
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
                let text = format!(
                    "{}  {} / {}  ·  {}  {}",
                    w.common.websites.query_progress,
                    p.completed,
                    p.total,
                    w.common.websites.rows_count,
                    p.rows
                );
                *at.borrow_mut() = Collecting {
                    stage: Stage::Inventory,
                    done: p.completed,
                    total: p.total,
                    rows: p.rows,
                    failed: p.failed,
                    latest: p.latest_query,
                };
                say(text, Stage::Inventory);
            },
        )
        .await?;
        if summary.status.is_usable() && !cancel.is_cancelled() {
            say(w.common.websites.discovering.clone(), Stage::Discovery);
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
        say(w.common.websites.capture_preview.clone(), Stage::Pictures);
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
    // The same program in another mode: a webview needs its own main thread.
    let mut process = Command::new(std::env::current_exe()?)
        .arg("capture-host")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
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
    use crate::work::{deep, tests::on_a_system_thread};

    /// Each report as each kind of file, and the workbooks.
    fn every_export() -> Vec<(Preset, Paper, &'static str)> {
        let mut all = vec![
            (Preset::Data, Paper::Pdf, "xlsx"),
            (Preset::Diagram, Paper::Pdf, "drawio"),
        ];
        for report in Preset::REPORTS {
            for (paper, extension) in Paper::ALL.into_iter().zip(["pdf", "docx", "pptx"]) {
                all.push((report, paper, extension));
            }
        }
        all
    }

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
        for (preset, paper, extension) in every_export() {
            let export = Export {
                preset,
                paper,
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
                && p.extension().unwrap() == extension));
        }
    }

    #[core::prelude::v1::test]
    fn unit_sample_exports_every_format_without_a_database_open() {
        let dir = tempfile::tempdir().unwrap();
        let w = Labels::builtin().unwrap();
        let sample = Estate::load(Source::default(), &w).unwrap();
        assert_eq!(sample.path, None);
        let doc = ConfigDocument::parse("", None).unwrap();
        for (preset, paper, extension) in every_export() {
            let job = Export {
                preset,
                paper,
                destination: Some(dir.path().to_owned()),
                ..Default::default()
            };
            let done = job.write(&sample, &doc, &w, &CancelToken::default());
            let Outcome::Files(files) = done.unwrap() else {
                panic!()
            };
            assert!(files.iter().any(|f| f.extension().unwrap() == extension
                && f.metadata().unwrap().len() > 0));
        }
    }

    #[core::prelude::v1::test]
    fn unit_export_writes_every_format_when_started_from_a_system_thread() {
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
        let e = Arc::new(
            Estate::load(
                Source {
                    path: Some(path.clone()),
                    snapshot: None,
                },
                &w,
            )
            .unwrap(),
        );
        let doc = Arc::new(ConfigDocument::parse("", None).unwrap());
        for (preset, paper, extension) in every_export() {
            let job = Export {
                preset,
                paper,
                destination: Some(dir.path().to_owned()),
                ..Default::default()
            };
            // The same way the window runs it: on macOS an export once ran out of
            // stack here and closed the app.
            let (e, doc, w) = (e.clone(), doc.clone(), w.clone());
            let done = on_a_system_thread(move || {
                deep(move || job.write(&e, &doc, &w, &CancelToken::default()))
            });
            let Outcome::Files(files) = done.unwrap() else {
                panic!()
            };
            assert!(!files.is_empty());
            assert!(files.iter().any(|f| f.extension().unwrap() == extension));
            for file in files {
                assert!(file.starts_with(dir.path()));
                assert!(file.metadata().unwrap().len() > 0);
            }
        }
        assert_eq!(before, std::fs::read(path).unwrap());
    }
}
