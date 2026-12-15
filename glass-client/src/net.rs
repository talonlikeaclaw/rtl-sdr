//! HTTP fetchers and error mapping shared by the poll scheduler.

use std::time::Duration;

use reqwest::Client;
use serde::de::DeserializeOwned;
use url::Url;

/// A failed fetch with a short UI message and a full log detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchError {
    /// Short text for a panel or stale note.
    pub short: String,
    /// Full error text with URL context for logs.
    pub detail: String,
}

impl FetchError {
    pub(crate) fn new(short: impl Into<String>, detail: impl Into<String>) -> Self {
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

/// Fetches and parses one JSON endpoint.
pub async fn fetch_json<T: DeserializeOwned>(
    client: &Client,
    url: &Url,
    timeout: Duration,
) -> Result<T, FetchError> {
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

    serde_json::from_slice::<T>(&bytes)
        .map_err(|error| FetchError::new("invalid JSON", format!("GET {url}: {error}")))
}
