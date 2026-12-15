mod common;

use std::time::Duration;

use common::mock::{MockResponse, MockServer};
use glass_client::net::{build_client, fetch_stats, poll_stats_loop, stats_url};
use glass_client::state::SharedState;
use serde_json::json;
use url::Url;

#[tokio::test]
async fn fetch_stats_parses_fixture_and_requests_stats_path() {
    let fixture = common::load_fixture("plane_stats/stats.json");
    let expected_total = fixture["total_aircraft"].as_u64().expect("fixture total");
    let server = MockServer::start([("/api/stats", MockResponse::json(&fixture))]).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let url = stats_url(&base).expect("stats URL");
    assert_eq!(url.as_str(), format!("{}/api/stats", server.base_url()));

    let client = build_client().expect("HTTP client");
    let stats = fetch_stats(&client, &url, Duration::from_secs(2))
        .await
        .expect("fetch stats");

    assert_eq!(stats.total_aircraft, expected_total);
    assert_eq!(
        server.requests(),
        vec!["/api/stats".to_string()],
        "one request to the stats endpoint"
    );
}

#[tokio::test]
async fn fetch_stats_reports_http_errors_invalid_json_and_timeouts() {
    let server =
        MockServer::start([("/api/stats", MockResponse::text("unavailable").status(503))]).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let url = stats_url(&base).expect("stats URL");
    let client = build_client().expect("HTTP client");

    let error = fetch_stats(&client, &url, Duration::from_secs(2))
        .await
        .expect_err("HTTP 503 must fail");
    assert_eq!(error.short, "HTTP 503");
    assert!(error.detail.contains("/api/stats"));

    server.set_route("/api/stats", MockResponse::text("not json"));
    let error = fetch_stats(&client, &url, Duration::from_secs(2))
        .await
        .expect_err("invalid JSON must fail");
    assert_eq!(error.short, "invalid JSON");

    server.set_route(
        "/api/stats",
        MockResponse::json(&json!({"total_aircraft": 1})).delay(Duration::from_millis(300)),
    );
    let error = fetch_stats(&client, &url, Duration::from_millis(30))
        .await
        .expect_err("timeout must fail");
    assert_eq!(error.short, "request timed out");
}

#[tokio::test]
async fn poll_loop_publishes_stats_to_shared_state() {
    let fixture = common::load_fixture("plane_stats/stats.json");
    let expected_total = fixture["total_aircraft"].as_u64().expect("fixture total");
    let server = MockServer::start([("/api/stats", MockResponse::json(&fixture))]).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = build_client().expect("HTTP client");

    let handle = tokio::spawn(poll_stats_loop(
        shared.clone(),
        client,
        stats_url(&base).expect("stats URL"),
        Duration::from_secs(60),
        Duration::from_secs(2),
    ));

    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut got = None;
    while tokio::time::Instant::now() < deadline {
        if let Some(stats) = shared.stats().data {
            got = Some(stats);
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let stats = got.expect("poller did not publish stats");
    assert_eq!(stats.total_aircraft, expected_total);
    let snapshot = shared.stats();
    assert!(snapshot.last_error.is_none());
    assert_eq!(snapshot.attempts, 1);

    let requests = server.wait_for_requests(1, Duration::from_secs(1)).await;
    assert!(requests.iter().any(|r| r == "/api/stats"));
    handle.abort();
}
