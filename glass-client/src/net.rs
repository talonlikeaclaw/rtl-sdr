//! HTTP fetchers and background polling tasks.

use std::time::Duration;

use reqwest::Client;
use url::Url;

use crate::model::Stats;
use crate::state::SharedState;

/// A failed fetch with a short UI message and a full log detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchError {
    /// Short text for a panel or stale note.
    pub short: String,
    /// Full error text with URL context for logs.
    pub detail: String,
}

impl FetchError {
    fn new(short: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            short: short.into(),
            detail: detail.into(),
        }
    }
}

/// Builds the shared HTTP client.
pub fn build_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .gzip(true)
        .build()
        .map_err(|e| format!("build HTTP client: {e}"))
}

/// Builds the `/api/stats` endpoint from a plane-stats base URL.
pub fn stats_url(base: &Url) -> Result<Url, String> {
    base.join("api/stats")
        .map_err(|e| format!("build stats URL: {e}"))
}

/// Fetches and parses `/api/stats`.
pub async fn fetch_stats(
    client: &Client,
    url: &Url,
    timeout: Duration,
) -> Result<Stats, FetchError> {
    let response = match client.get(url.clone()).timeout(timeout).send().await {
        Ok(response) => response,
        Err(error) => {
            let short = if error.is_timeout() {
                "request timed out"
            } else {
                "request failed"
            };
            return Err(FetchError::new(short, format!("GET {url}: {error}")));
        }
    };

    let status = response.status();
    if !status.is_success() {
        return Err(FetchError::new(
            format!("HTTP {}", status.as_u16()),
            format!("GET {url} returned {status}"),
        ));
    }

    let bytes = response.bytes().await.map_err(|error| {
        let short = if error.is_timeout() {
            "read timed out"
        } else {
            "read failed"
        };
        FetchError::new(short, format!("GET {url}: {error}"))
    })?;

    serde_json::from_slice::<Stats>(&bytes)
        .map_err(|error| FetchError::new("invalid JSON", format!("GET {url}: {error}")))
}

/// Polls `/api/stats` immediately, then sleeps for `interval` after each attempt.
///
/// Checkpoint 4 replaces this simple loop with the shared poll scheduler and
/// per-endpoint backoff.
pub async fn poll_stats_loop(
    shared: SharedState,
    client: Client,
    url: Url,
    interval: Duration,
    timeout: Duration,
) {
    let interval = interval.max(Duration::from_millis(1));
    loop {
        match fetch_stats(&client, &url, timeout).await {
            Ok(stats) => {
                tracing::debug!(url = %url, "stats fetch succeeded");
                shared.publish_stats_ok(stats);
            }
            Err(error) => {
                tracing::warn!(url = %url, error = %error.detail, "stats fetch failed");
                shared.publish_stats_err(error.short);
            }
        }
        tokio::time::sleep(interval).await;
    }
}
