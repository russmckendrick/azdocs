pub mod audit;
pub mod extractors;
pub mod ingest;
pub mod websites;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use indicatif::{ProgressBar, ProgressStyle};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;

use crate::arg::ArgClient;
use crate::auth::TokenProvider;
use crate::config::AuditConfig;
use crate::model::{QueryRun, SnapshotStatus};
use crate::querypack::{QueryDef, QueryKind};
use crate::store::Store;

/// Outcome of a collect run.
#[derive(Debug)]
pub struct CollectSummary {
    pub snapshot_id: String,
    pub status: SnapshotStatus,
    pub queries_run: usize,
    pub queries_failed: usize,
    pub rows_ingested: u64,
}

/// A flag a caller flips to stop a run. Cloneable and cheap; the desktop
/// shares one with its batch lease, the CLI wires Ctrl-C to it.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl From<Arc<AtomicBool>> for CancelToken {
    fn from(flag: Arc<AtomicBool>) -> Self {
        Self(flag)
    }
}

/// Everything a collect run needs beyond the store and client.
#[derive(Debug)]
pub struct CollectRequest {
    pub tenant_id: String,
    pub queries: Vec<QueryDef>,
    pub subscriptions: Vec<String>,
    pub concurrency: usize,
    pub notes: Option<String>,
    pub audit: crate::config::AuditConfig,
    pub quiet: bool,
    /// Checked after every completed query; a cancelled run stops there,
    /// skips the post-pass and is stored as `cancelled`.
    pub cancel: CancelToken,
}

/// Runs the selected queries concurrently (bounded by `concurrency`), ingesting
/// each result into the store as it arrives. Finding-check failures are warnings;
/// missing inventory keeps the snapshot partial. All outcomes remain recorded.
pub async fn run<P: TokenProvider + 'static>(
    store: &Store,
    client: Arc<ArgClient<P>>,
    request: CollectRequest,
) -> anyhow::Result<CollectSummary> {
    run_with_progress(store, client, request, |_| {}).await
}

#[derive(Debug, Clone)]
pub struct CollectProgress {
    pub completed: usize,
    pub total: usize,
    pub rows: u64,
    pub failed: usize,
    pub latest_query: Option<String>,
}

/// How often a live collect proves it is alive. Must stay well inside
/// [`crate::store::STALE_RUNNING_AFTER`] or a slow-but-healthy run would be
/// reconciled as abandoned by a concurrent open.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// Emits progress only after a query's evidence and outcome have been stored.
pub async fn run_with_progress<P: TokenProvider + 'static>(
    store: &Store,
    client: Arc<ArgClient<P>>,
    request: CollectRequest,
    on_progress: impl Fn(CollectProgress),
) -> anyhow::Result<CollectSummary> {
    let CollectRequest {
        tenant_id,
        queries,
        subscriptions,
        concurrency,
        notes,
        audit: audit_config,
        quiet,
        cancel,
    } = request;
    let snapshot = store.create_snapshot(&tenant_id, notes.as_deref())?;
    let total = queries.len();
    let progress = if quiet {
        ProgressBar::hidden()
    } else {
        ProgressBar::new(total as u64).with_style(
            ProgressStyle::with_template("{spinner} [{bar:30}] {pos}/{len} {msg}")
                .expect("static template is valid")
                .progress_chars("=> "),
        )
    };

    let semaphore = Arc::new(Semaphore::new(concurrency.max(1)));
    let (sender, mut receiver) =
        mpsc::channel::<(QueryDef, Result<QueryPageData, String>, u64)>(16);

    // Tracked so a cancelled run can abort the in-flight queries instead of
    // leaving them to finish (and pay for pages) in the background.
    let mut tasks = JoinSet::new();
    for def in queries {
        let client = Arc::clone(&client);
        let semaphore = Arc::clone(&semaphore);
        let sender = sender.clone();
        let subscriptions = subscriptions.clone();
        tasks.spawn(async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .expect("semaphore not closed");
            let started = Instant::now();
            let result = client
                .query_all_with_scope(&def.kql, &subscriptions, def.authorization_scope)
                .await
                .map(|outcome| QueryPageData { rows: outcome.rows })
                .map_err(|err| err.to_string());
            let elapsed_ms = started.elapsed().as_millis() as u64;
            // Receiver dropping means the run was aborted; nothing to do.
            let _ = sender.send((def, result, elapsed_ms)).await;
        });
    }
    drop(sender);

    on_progress(CollectProgress {
        completed: 0,
        total,
        rows: 0,
        failed: 0,
        latest_query: None,
    });
    let mut completed = 0;
    let mut outcome = Outcome {
        total,
        ..Outcome::default()
    };
    let mut rows_ingested: u64 = 0;
    let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await; // the first tick fires immediately; the row was just created
    let mut cancelled = cancel.is_cancelled();
    while !cancelled {
        let (def, result, duration_ms) = tokio::select! {
            received = receiver.recv() => match received {
                Some(item) => item,
                None => break,
            },
            _ = heartbeat.tick() => {
                store.touch_snapshot(&snapshot.id, chrono::Utc::now())?;
                if cancel.is_cancelled() {
                    cancelled = true;
                }
                continue;
            }
        };
        let mut run_record = match result {
            Ok(data) => {
                let count = data.rows.len() as u64;
                match ingest::ingest(store, &snapshot.id, &def, &data.rows) {
                    Ok(stored) => {
                        outcome.inventory_incomplete |=
                            def.kind == QueryKind::Inventory && stored.rows_dropped > 0;
                        rows_ingested += count - stored.rows_dropped;
                        progress.set_message(format!("{} ({count} rows)", def.name));
                        QueryRun {
                            provenance: None,
                            query_name: def.name.clone(),
                            category: def.category.clone(),
                            row_count: Some(count),
                            duration_ms: Some(duration_ms),
                            error: None,
                            rows_dropped: Some(stored.rows_dropped),
                        }
                    }
                    Err(err) => {
                        outcome.failed += 1;
                        tracing::error!(query = %def.name, %err, "ingest failed");
                        query_failure(&def, duration_ms, err.to_string())
                    }
                }
            }
            Err(err) => {
                outcome.failed += 1;
                tracing::error!(query = %def.name, %err, "query failed");
                progress.set_message(format!("{} FAILED", def.name));
                query_failure(&def, duration_ms, err)
            }
        };
        if run_record.error.is_some() && def.kind == QueryKind::Inventory {
            outcome.inventory_incomplete = true;
        }
        // Record even failed queries: absence of rows does not erase what was attempted.
        run_record.provenance = Some(def.provenance(&subscriptions));
        store.record_query_run(&snapshot.id, &run_record)?;
        progress.inc(1);
        completed += 1;
        on_progress(CollectProgress {
            completed,
            total,
            rows: rows_ingested,
            failed: outcome.failed,
            latest_query: Some(def.description.clone()),
        });
        cancelled = cancel.is_cancelled();
    }
    progress.finish_and_clear();

    if cancelled {
        // Whatever finished is real evidence and stays; the post-pass would
        // describe an estate we never finished reading, so it is skipped.
        tasks.abort_all();
        drop(receiver);
        tracing::warn!(completed, total, "collection cancelled");
        store.set_snapshot_status(&snapshot.id, SnapshotStatus::Cancelled)?;
        return Ok(CollectSummary {
            snapshot_id: snapshot.id,
            status: SnapshotStatus::Cancelled,
            queries_run: completed,
            queries_failed: outcome.failed,
            rows_ingested,
        });
    }

    let status = settle(store, &snapshot.id, &audit_config, &outcome)?;

    Ok(CollectSummary {
        snapshot_id: snapshot.id,
        status,
        queries_run: total,
        queries_failed: outcome.failed,
        rows_ingested,
    })
}

/// How a run's queries went, which decides the status its snapshot ends with.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub total: usize,
    pub failed: usize,
    pub inventory_incomplete: bool,
}

/// The post-pass over stored resources: derive relationship edges, run the
/// config-driven audits, and close the snapshot.
pub(crate) fn settle(
    store: &Store,
    snapshot_id: &str,
    audit_config: &AuditConfig,
    outcome: &Outcome,
) -> Result<SnapshotStatus, crate::error::StoreError> {
    let resources = store.resources(snapshot_id)?;
    let mut edges = extractors::extract_all(&resources);
    edges.extend(extractors::evidence_edges(store, snapshot_id)?);
    store.insert_edges(snapshot_id, &edges)?;
    let tag_findings = audit::required_tag_findings(
        audit_config,
        &resources,
        &store.resource_groups(snapshot_id)?,
        &store.subscriptions(snapshot_id)?,
    );
    store.insert_findings(snapshot_id, &tag_findings)?;
    tracing::info!(
        edges = edges.len(),
        tag_findings = tag_findings.len(),
        "post-pass complete"
    );

    let status = if outcome.total > 0 && outcome.failed == outcome.total {
        SnapshotStatus::Failed
    } else if outcome.inventory_incomplete {
        SnapshotStatus::Partial
    } else if outcome.failed > 0 {
        SnapshotStatus::Warnings
    } else {
        SnapshotStatus::Complete
    };
    store.set_snapshot_status(snapshot_id, status)?;
    Ok(status)
}

struct QueryPageData {
    rows: Vec<serde_json::Value>,
}

fn query_failure(def: &QueryDef, duration_ms: u64, error: String) -> QueryRun {
    QueryRun {
        provenance: None,
        query_name: def.name.clone(),
        category: def.category.clone(),
        row_count: None,
        duration_ms: Some(duration_ms),
        error: Some(error),
        rows_dropped: None,
    }
}
