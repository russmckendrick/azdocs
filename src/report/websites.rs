//! Saved raster evidence shared by offline report emitters.
use super::site::html_escape;
use crate::{
    error::StoreError,
    labels::{Labels, fill},
    model::websites::{WebsiteCapture, WebsiteEndpoint},
    store::Store,
};
use base64::Engine as _;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Default)]
pub struct WebsiteReport {
    pub endpoints: Vec<WebsiteEndpoint>,
    pub captures: BTreeMap<String, WebsiteCapture>,
}

/// A website endpoint as a table row, already worded.
#[derive(Debug, Clone, serde::Serialize)]
pub struct WebsiteRow {
    pub resource_id: String,
    pub resource_name: String,
    /// The URL, else the hostname, else the source the endpoint came from.
    pub target: String,
    pub status: String,
    pub captured_at: Option<String>,
    /// The same time as it is stored, for a format that has dates.
    #[serde(skip)]
    pub captured_stamp: Option<String>,
    pub final_url: Option<String>,
    /// Slug of the saved PNG under `websites/`, when one exists.
    pub image: Option<String>,
    pub error: Option<String>,
}

impl WebsiteReport {
    pub fn build(store: &Store, snapshot: &str, include_images: bool) -> Result<Self, StoreError> {
        Ok(Self {
            endpoints: store.website_endpoints(snapshot)?,
            captures: store
                .website_captures(snapshot, include_images)?
                .into_iter()
                .map(|c| (c.url.clone(), c))
                .collect(),
        })
    }

    /// Keep only the endpoints (and the captures they reference) of the given
    /// resources, for a scoped report.
    pub fn retain_resources(&mut self, resource_ids: &std::collections::HashSet<&str>) {
        self.endpoints
            .retain(|endpoint| resource_ids.contains(endpoint.resource_id.as_str()));
        let referenced: BTreeSet<&str> = self
            .endpoints
            .iter()
            .filter_map(|endpoint| endpoint.url.as_deref())
            .collect();
        self.captures
            .retain(|url, _| referenced.contains(url.as_str()));
    }

    pub fn image_slug(&self, url: &str) -> String {
        // BTreeMap order makes asset names stable for fixed stored evidence.
        format!(
            "website-{}",
            self.captures.keys().position(|key| key == url).unwrap_or(0)
        )
    }

    pub fn write_assets(&self, root: &Path) -> std::io::Result<()> {
        for (url, capture) in &self.captures {
            if !capture.png.is_empty() {
                std::fs::create_dir_all(root.join("websites"))?;
                std::fs::write(
                    root.join("websites")
                        .join(format!("{}.png", self.image_slug(url))),
                    &capture.png,
                )?;
            }
        }
        Ok(())
    }

    fn entries<'a>(&'a self, resource_ids: Option<&BTreeSet<String>>) -> Vec<&'a WebsiteEndpoint> {
        let mut seen = BTreeSet::new();
        self.endpoints
            .iter()
            .filter(|e| resource_ids.is_none_or(|ids| ids.contains(&e.resource_id)))
            .filter(|e| seen.insert((&e.resource_id, &e.url, &e.hostname, e.status.as_str())))
            .collect()
    }

    /// One row per website endpoint, worded for a table: the reports, the
    /// Markdown index and the workbook all draw this instead of reading the
    /// endpoint and capture records themselves.
    pub fn rows(&self, labels: &Labels) -> Vec<WebsiteRow> {
        let words = &labels.common.websites;
        self.entries(None)
            .into_iter()
            .map(|endpoint| {
                let capture = endpoint.url.as_ref().and_then(|url| self.captures.get(url));
                let state = capture.map(|c| c.status.as_str()).unwrap_or(
                    if endpoint.status.as_str() == "ready" {
                        "pending"
                    } else {
                        endpoint.status.as_str()
                    },
                );
                // A data export leaves the pictures in the store, so a missing
                // one says nothing about whether there was a capture.
                let stamp = capture.and_then(|c| c.captured_at.clone());
                let pictured = capture.filter(|c| !c.png.is_empty() && c.captured_at.is_some());
                WebsiteRow {
                    resource_id: endpoint.resource_id.clone(),
                    resource_name: endpoint.resource_name.clone(),
                    target: endpoint
                        .url
                        .clone()
                        .or_else(|| endpoint.hostname.clone())
                        .unwrap_or_else(|| endpoint.source.clone()),
                    status: words.states.get(state).unwrap_or(&words.no_image).clone(),
                    captured_at: stamp.as_deref().map(print_time),
                    captured_stamp: stamp,
                    final_url: capture
                        .and_then(|c| c.final_url.clone())
                        .filter(|url| capture.is_some_and(|c| *url != c.url)),
                    image: pictured.map(|c| self.image_slug(&c.url)),
                    error: capture.and_then(|c| c.error.clone()),
                }
            })
            .collect()
    }

    pub fn html(
        &self,
        labels: &Labels,
        resource_ids: Option<&BTreeSet<String>>,
        asset_prefix: Option<&str>,
    ) -> String {
        let entries = self.entries(resource_ids);
        if entries.is_empty() {
            return String::new();
        }
        let words = &labels.common.websites;
        let mut html = format!(
            "<section class=\"website-evidence\"><h2>{}</h2><p>{}</p>",
            html_escape(&words.title),
            html_escape(&words.detail)
        );
        for endpoint in entries {
            let capture = endpoint.url.as_ref().and_then(|url| self.captures.get(url));
            let state = capture.map(|c| c.status.as_str()).unwrap_or(
                if endpoint.status.as_str() == "ready" {
                    "pending"
                } else {
                    endpoint.status.as_str()
                },
            );
            let status = words
                .states
                .get(state)
                .map(String::as_str)
                .unwrap_or(&words.no_image);
            html.push_str(&format!(
                "<article><h3>{}</h3><p><code>{}</code> · {}</p>",
                html_escape(&endpoint.resource_name),
                html_escape(
                    endpoint
                        .url
                        .as_deref()
                        .or(endpoint.hostname.as_deref())
                        .unwrap_or(&endpoint.source)
                ),
                html_escape(status)
            ));
            if let Some(capture) = capture {
                if let Some(time) = &capture.captured_at {
                    let caption = fill(&words.caption, &[("url", &capture.url), ("time", time)]);
                    if !capture.png.is_empty() {
                        let source = match asset_prefix {
                            Some(prefix) => {
                                format!("{prefix}websites/{}.png", self.image_slug(&capture.url))
                            }
                            None => format!(
                                "data:image/png;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(&capture.png)
                            ),
                        };
                        html.push_str(&format!("<figure><img src=\"{}\" alt=\"{}\" width=\"1440\" height=\"900\" style=\"display:block;max-width:100%;height:auto\" loading=\"lazy\"><figcaption>{}</figcaption></figure>", html_escape(&source),html_escape(&caption),html_escape(&caption)));
                    }
                }
                if let Some(url) = &capture.final_url {
                    html.push_str(&format!(
                        "<p>{}: <code>{}</code></p>",
                        html_escape(&words.final_url),
                        html_escape(url)
                    ));
                }
                html.push_str(&format!(
                    "<p>{}</p>",
                    html_escape(&fill(
                        &words.attempted_at,
                        &[("time", &capture.attempted_at)]
                    ))
                ));
                if capture.png.is_empty() {
                    html.push_str(&format!("<p>{}</p>", html_escape(&words.no_image)));
                } else if capture.status != crate::model::websites::CaptureStatus::Captured {
                    html.push_str(&format!("<p>{}</p>", html_escape(&words.previous_image)));
                }
                if let Some(error) = &capture.error {
                    html.push_str(&format!("<p>{}</p>", html_escape(error)));
                }
            } else {
                html.push_str(&format!(
                    "<p>{}</p>",
                    html_escape(if endpoint.status.as_str() == "missing_evidence" {
                        &words.missing_evidence
                    } else {
                        &words.no_image
                    })
                ));
            }
            html.push_str("</article>");
        }
        html.push_str("</section>");
        html
    }
}

fn print_time(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value).map_or_else(
        |_| value.to_owned(),
        |time| {
            time.with_timezone(&chrono::Utc)
                .format("%d %b %Y, %H:%M:%S UTC")
                .to_string()
        },
    )
}
