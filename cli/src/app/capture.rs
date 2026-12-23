//! `azdocs capture-host`: take website screenshots for one snapshot.
//!
//! The app starts this as a separate process because a webview needs a main
//! thread of its own. The request arrives as one line of JSON on stdin, closing
//! stdin cancels it, and the summary is the only thing written to stdout.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use azdocs::{
    model::websites::{CaptureStatus, CapturedWebsite, EndpointStatus},
    store::Store,
};
use azdocs_capture::{Browser, CaptureError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    snapshot_id: String,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    retry_only: bool,
}

#[derive(Debug, Default, Serialize)]
struct Summary {
    captured: usize,
    failed: usize,
    skipped: usize,
    cancelled: bool,
}

pub fn host() -> ! {
    azdocs_capture::run(|browser| async move {
        match capture(&browser).await {
            Ok(summary) => {
                println!("{summary}");
                0
            }
            Err(error) => {
                eprintln!("{error:#}");
                1
            }
        }
    })
}

async fn capture(browser: &Browser) -> Result<String> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let (path, request): (PathBuf, Request) =
        serde_json::from_str(&line).context("capture request")?;
    ensure!(path.is_file(), "{} does not exist", path.display());
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    std::thread::spawn(move || {
        // Nothing more is sent, so any return means the app let go.
        let _ = std::io::stdin().read_line(&mut String::new());
        flag.store(true, Ordering::Relaxed);
    });

    let (snapshot, urls, skipped) = select(&Store::open(&path)?, &request)?;
    let mut summary = Summary {
        skipped,
        ..Summary::default()
    };
    for url in &urls {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        Store::open(&path)?.record_website_attempt(&snapshot, url, CaptureStatus::Running, None)?;
        let outcome = browser.capture(url, cancelled(&cancel)).await;
        let store = Store::open(&path)?;
        match outcome {
            Ok(shot) => {
                let site = CapturedWebsite {
                    final_url: shot.final_url,
                    captured_at: chrono::Utc::now().to_rfc3339(),
                    renderer: azdocs_capture::RENDERER.into(),
                    png: shot.png,
                };
                store.save_website_capture(&snapshot, url, &site)?;
                summary.captured += 1;
            }
            Err(error) => {
                let stopped = matches!(error, CaptureError::Cancelled);
                let status = if stopped {
                    CaptureStatus::Cancelled
                } else {
                    CaptureStatus::Failed
                };
                store.record_website_attempt(&snapshot, url, status, Some(&error.to_string()))?;
                if stopped {
                    summary.cancelled = true;
                    break;
                }
                summary.failed += 1;
            }
        }
    }
    Ok(serde_json::to_string(&summary)?)
}

/// The snapshot, the addresses to visit in a stable order, and how many
/// discovered endpoints cannot be visited at all.
fn select(store: &Store, request: &Request) -> Result<(String, Vec<String>, usize)> {
    let snapshot = store.resolve_snapshot(&request.snapshot_id)?;
    let endpoints = store.website_endpoints(&snapshot)?;
    let prior = store.website_captures(&snapshot, false)?;
    let wanted: BTreeSet<_> = request.urls.iter().map(String::as_str).collect();
    let ready: BTreeSet<_> = endpoints
        .iter()
        .filter(|endpoint| endpoint.status == EndpointStatus::Ready)
        .filter_map(|endpoint| endpoint.url.clone())
        .collect();
    // Only addresses found in the estate are ever opened.
    ensure!(
        wanted.iter().all(|url| ready.contains(*url)),
        "URL is not a discovered, enabled endpoint"
    );
    let skipped = if wanted.is_empty() {
        endpoints
            .iter()
            .filter(|endpoint| endpoint.status != EndpointStatus::Ready)
            .count()
    } else {
        0
    };
    let urls = ready
        .into_iter()
        .filter(|url| wanted.is_empty() || wanted.contains(url.as_str()))
        .filter(|url| {
            !request.retry_only
                || !prior
                    .iter()
                    .any(|site| &site.url == url && site.status == CaptureStatus::Captured)
        })
        .collect();
    Ok((snapshot, urls, skipped))
}

async fn cancelled(flag: &AtomicBool) {
    while !flag.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
