mod common;

use std::time::Duration;

use common::mock::{MockResponse, MockServer};
use glass_client::config::PollConfig;
use glass_client::net;
use glass_client::poll::{spawn_poller, EndpointUrls};
use glass_client::state::{Demand, FleetQuery, SharedState, SnapshotStatus};
use serde_json::json;
use url::Url;

const FIXED_PATHS: &[&str] = &[
    "/api/stats",
    "/api/live",
    "/api/feed",
    "/api/today",
    "/api/emergencies?limit=20",
    "/api/activity",
    "/api/records",
    "/api/coverage",
    "/api/polar",
    "/api/types",
    "/api/countries",
    "/data/aircraft.json",
];

fn count(requests: &[String], target: &str) -> usize {
    requests.iter().filter(|request| *request == target).count()
}

fn all_fixed_present(requests: &[String]) -> bool {
    FIXED_PATHS
        .iter()
        .all(|path| requests.iter().any(|request| request == path))
}

async fn wait_until<F>(mut condition: F, timeout: Duration, what: &str)
where
    F: FnMut() -> bool,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if condition() {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn urls(base: &Url) -> EndpointUrls {
    EndpointUrls::new(base.clone(), base.clone())
}

fn long_poll_config() -> PollConfig {
    PollConfig {
        live: Duration::from_secs(10),
        fast: Duration::from_secs(10),
        slow: Duration::from_secs(10),
        idle: Duration::from_secs(10),
        live_timeout: Duration::from_secs(2),
        slow_timeout: Duration::from_secs(2),
        backoff_cap: Duration::from_secs(10),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fixed_pollers_fetch_expected_paths_and_do_not_poll_demand_resources() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let config = PollConfig {
        live: Duration::from_millis(15),
        ..long_poll_config()
    };
    let poller = spawn_poller(shared.clone(), client, urls(&base), config);

    wait_until(
        || all_fixed_present(&server.requests()),
        Duration::from_secs(2),
        "all fixed endpoint requests",
    )
    .await;

    let requests = server.requests();
    assert!(
        !requests.iter().any(|request| request == "/api/aircraft"
            || request.starts_with("/api/aircraft/")
            || request.starts_with("/api/type/")),
        "demand endpoints must not be polled on startup: {requests:?}"
    );

    wait_until(
        || count(&server.requests(), "/data/aircraft.json") >= 2,
        Duration::from_secs(1),
        "second tar1090 poll",
    )
    .await;

    wait_until(
        || {
            shared.stats().status() == SnapshotStatus::Connected
                && shared.tar_aircraft().status() == SnapshotStatus::Connected
                && shared.live().status() == SnapshotStatus::Connected
                && shared.feed().status() == SnapshotStatus::Connected
                && shared.today().status() == SnapshotStatus::Connected
                && shared.emergencies().status() == SnapshotStatus::Connected
                && shared.activity().status() == SnapshotStatus::Connected
                && shared.records().status() == SnapshotStatus::Connected
                && shared.coverage().status() == SnapshotStatus::Connected
                && shared.polar().status() == SnapshotStatus::Connected
                && shared.types().status() == SnapshotStatus::Connected
                && shared.countries().status() == SnapshotStatus::Connected
        },
        Duration::from_secs(2),
        "fixed snapshots connected",
    )
    .await;

    assert_eq!(
        shared.wake_requests(),
        1,
        "startup publishes must coalesce into one wake request"
    );
    assert_eq!(shared.fleet_active(), None);
    assert_eq!(shared.aircraft_profile_active(), None);
    assert_eq!(shared.type_profile_active(), None);
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fleet_demand_polls_only_while_open_and_uses_canonical_query() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let config = PollConfig {
        fast: Duration::from_millis(30),
        ..long_poll_config()
    };
    let poller = spawn_poller(shared.clone(), client, urls(&base), config);

    wait_until(
        || all_fixed_present(&server.requests()),
        Duration::from_secs(2),
        "fixed startup requests",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(
        count(&server.requests(), "/api/aircraft"),
        0,
        "Fleet must not poll while closed"
    );
    assert!(
        !server
            .requests()
            .iter()
            .any(|request| request.starts_with("/api/aircraft")),
        "no fleet request while closed: {:?}",
        server.requests()
    );

    let query = FleetQuery {
        q: Some("air canada".into()),
        cat: Some("fixed".into()),
        mil: true,
        today: true,
        new7: true,
        interesting: true,
        privacy: true,
        emergency: true,
        regular: true,
        dormant: true,
        alt_min: Some(1000),
        alt_max: Some(40_000),
        country: Some("ca".into()),
        sort: Some("max_alt".into()),
        dir: Some("desc".into()),
    };
    let expected = "/api/aircraft?q=air+canada&cat=fixed&mil=1&interesting=1&privacy=1&emergency=1&today=1&new7=1&dormant=1&regular=1&alt_min=1000&alt_max=40000&country=CA&sort=max_alt&dir=desc";
    assert!(shared.set_fleet(Some(query.clone())));
    wait_until(
        || count(&server.requests(), expected) >= 1,
        Duration::from_secs(1),
        "fleet query request",
    )
    .await;
    wait_until(
        || count(&server.requests(), expected) >= 2,
        Duration::from_secs(1),
        "fleet interval poll while open",
    )
    .await;
    assert!(!shared.set_fleet(Some(query.clone())));
    assert_eq!(
        shared.fleet_active().map(|(key, _)| key),
        Some(query.query_string())
    );
    wait_until(
        || {
            shared
                .fleet()
                .map(|(_, snapshot)| snapshot.status() == SnapshotStatus::Connected)
                .unwrap_or(false)
        },
        Duration::from_secs(1),
        "fleet snapshot connected",
    )
    .await;

    assert!(shared.set_fleet(None));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let closed_count = server
        .requests()
        .iter()
        .filter(|request| request.starts_with("/api/aircraft"))
        .count();
    tokio::time::sleep(Duration::from_millis(120)).await;
    let after_close = server
        .requests()
        .iter()
        .filter(|request| request.starts_with("/api/aircraft"))
        .count();
    assert_eq!(
        after_close, closed_count,
        "fleet polling must stop after Fleet closes"
    );
    assert_eq!(shared.fleet_active(), None);
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fleet_query_change_discards_delayed_old_response() {
    let server = MockServer::start(common::fixture_routes()).await;
    server.set_route(
        "/api/aircraft?q=old",
        MockResponse::json(&json!([{"hex": "old", "last_seen": 1.0}]))
            .delay(Duration::from_millis(200)),
    );
    server.set_route(
        "/api/aircraft?q=new",
        MockResponse::json(&json!([{"hex": "new", "last_seen": 2.0}])),
    );
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = spawn_poller(shared.clone(), client, urls(&base), long_poll_config());

    let old_query = FleetQuery {
        q: Some("old".into()),
        ..FleetQuery::default()
    };
    assert!(shared.set_fleet(Some(old_query)));
    wait_until(
        || {
            server
                .requests()
                .iter()
                .any(|request| request == "/api/aircraft?q=old")
        },
        Duration::from_secs(1),
        "old fleet request",
    )
    .await;

    let new_query = FleetQuery {
        q: Some("new".into()),
        ..FleetQuery::default()
    };
    assert!(shared.set_fleet(Some(new_query)));
    wait_until(
        || {
            server
                .requests()
                .iter()
                .any(|request| request == "/api/aircraft?q=new")
        },
        Duration::from_secs(1),
        "new fleet request",
    )
    .await;
    wait_until(
        || {
            shared
                .fleet()
                .and_then(|(_, snapshot)| snapshot.data)
                .and_then(|rows| rows.first().map(|row| row.hex.clone()))
                == Some("new".into())
        },
        Duration::from_secs(1),
        "new fleet snapshot",
    )
    .await;

    tokio::time::sleep(Duration::from_millis(250)).await;
    let (key, snapshot) = shared.fleet().expect("active fleet snapshot");
    assert_eq!(key, "q=new");
    assert_eq!(snapshot.data.unwrap()[0].hex, "new");
    assert!(
        shared.fleet_for("q=old").unwrap().data.is_none(),
        "delayed old response must be discarded"
    );
    assert_eq!(
        shared.fleet_for("q=new").unwrap().data.unwrap()[0].hex,
        "new"
    );
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_and_reopening_same_fleet_query_restarts_poll() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = spawn_poller(shared.clone(), client, urls(&base), long_poll_config());

    let query = FleetQuery {
        q: Some("same".into()),
        ..FleetQuery::default()
    };
    let target = "/api/aircraft?q=same";
    assert!(shared.set_fleet(Some(query.clone())));
    wait_until(
        || count(&server.requests(), target) == 1,
        Duration::from_secs(1),
        "first fleet request",
    )
    .await;

    assert!(shared.set_fleet(None));
    assert!(shared.set_fleet(Some(query)));
    wait_until(
        || count(&server.requests(), target) == 2,
        Duration::from_secs(1),
        "reopened fleet request with a new generation",
    )
    .await;
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demand_switches_fetch_only_the_selected_resource() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let poller = spawn_poller(shared.clone(), client, urls(&base), long_poll_config());

    wait_until(
        || all_fixed_present(&server.requests()),
        Duration::from_secs(2),
        "fixed startup requests",
    )
    .await;
    let fixed_baseline: Vec<usize> = FIXED_PATHS
        .iter()
        .map(|path| count(&server.requests(), path))
        .collect();

    let fleet_query = FleetQuery {
        q: Some("fleet".into()),
        ..FleetQuery::default()
    };
    assert!(shared.set_fleet(Some(fleet_query)));
    wait_until(
        || count(&server.requests(), "/api/aircraft?q=fleet") == 1,
        Duration::from_secs(1),
        "fleet request",
    )
    .await;

    let profile_hex = common::sample_profile_hex();
    let profile_path = format!("/api/aircraft/{profile_hex}");
    assert!(shared.set_demand(Demand {
        fleet: None,
        aircraft_profile: Some(format!(" {} ", profile_hex.to_ascii_uppercase())),
        type_profile: None,
    }));
    wait_until(
        || count(&server.requests(), &profile_path) == 1,
        Duration::from_secs(1),
        "profile request",
    )
    .await;
    wait_until(
        || {
            shared
                .aircraft_profile()
                .map(|(_, snapshot)| snapshot.status() == SnapshotStatus::Connected)
                .unwrap_or(false)
        },
        Duration::from_secs(1),
        "profile snapshot connected",
    )
    .await;
    assert_eq!(
        count(&server.requests(), "/api/aircraft?q=fleet"),
        1,
        "closing Fleet must stop its demand poller"
    );

    let type_code = common::sample_type_code();
    let type_path = format!("/api/type/{type_code}");
    assert!(shared.set_demand(Demand {
        fleet: None,
        aircraft_profile: None,
        type_profile: Some(format!(" {} ", type_code.to_ascii_lowercase())),
    }));
    wait_until(
        || count(&server.requests(), &type_path) == 1,
        Duration::from_secs(1),
        "type profile request",
    )
    .await;
    wait_until(
        || {
            shared
                .type_profile()
                .map(|(_, snapshot)| snapshot.status() == SnapshotStatus::Connected)
                .unwrap_or(false)
        },
        Duration::from_secs(1),
        "type profile snapshot connected",
    )
    .await;

    tokio::time::sleep(Duration::from_millis(60)).await;
    let requests = server.requests();
    assert_eq!(
        count(&requests, &profile_path),
        1,
        "closing profile must stop its demand poller"
    );
    assert_eq!(
        count(&requests, "/api/aircraft?q=fleet"),
        1,
        "fleet remains stopped"
    );
    for (path, baseline) in FIXED_PATHS.iter().zip(fixed_baseline) {
        assert_eq!(
            count(&requests, path),
            baseline,
            "demand switch must not refetch unrelated fixed endpoint {path}"
        );
    }
    let demand = shared.demand();
    assert_eq!(demand.aircraft_profile, None);
    assert_eq!(demand.type_profile.as_deref(), Some(type_code.as_str()));
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failing_endpoint_keeps_stale_data_backs_off_isolates_and_recovers() {
    let server = MockServer::start(common::fixture_routes()).await;
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let config = PollConfig {
        live: Duration::from_millis(30),
        fast: Duration::from_secs(10),
        slow: Duration::from_millis(10),
        idle: Duration::from_secs(10),
        live_timeout: Duration::from_millis(300),
        slow_timeout: Duration::from_millis(300),
        backoff_cap: Duration::from_millis(120),
    };
    let poller = spawn_poller(shared.clone(), client, urls(&base), config);

    wait_until(
        || {
            shared.stats().status() == SnapshotStatus::Connected
                && shared.tar_aircraft().status() == SnapshotStatus::Connected
                && shared.live().status() == SnapshotStatus::Connected
        },
        Duration::from_secs(2),
        "initial healthy snapshots",
    )
    .await;
    let original_total = shared.stats().data.unwrap().total_aircraft;

    server.set_route("/api/stats", MockResponse::text("unavailable").status(503));
    wait_until(
        || {
            let snapshot = shared.stats();
            snapshot.status() == SnapshotStatus::Stale
                && snapshot.last_error.as_deref() == Some("HTTP 503")
        },
        Duration::from_secs(2),
        "stats stale retention",
    )
    .await;
    assert_eq!(
        shared.stats().data.unwrap().total_aircraft,
        original_total,
        "failed fetch must keep the last good stats"
    );

    let requests_at_error = count(&server.requests(), "/api/stats");
    tokio::time::sleep(Duration::from_millis(120)).await;
    let stats_delta = count(&server.requests(), "/api/stats") - requests_at_error;
    assert!(
        (1..=4).contains(&stats_delta),
        "backoff should limit stats retries to a few attempts in 120 ms, got {stats_delta}"
    );

    wait_until(
        || count(&server.requests(), "/data/aircraft.json") >= 3,
        Duration::from_secs(1),
        "healthy tar1090 polling during stats outage",
    )
    .await;
    assert_eq!(
        shared.tar_aircraft().status(),
        SnapshotStatus::Connected,
        "stats failure must not disturb tar1090 health"
    );
    assert_eq!(
        shared.live().status(),
        SnapshotStatus::Connected,
        "stats failure must not disturb /api/live health"
    );

    let mut recovered = common::load_fixture("plane_stats/stats.json");
    recovered["total_aircraft"] = json!(9999);
    server.set_route("/api/stats", MockResponse::json(&recovered));
    wait_until(
        || {
            let snapshot = shared.stats();
            snapshot.status() == SnapshotStatus::Connected
                && snapshot
                    .data
                    .as_ref()
                    .map(|stats| stats.total_aircraft == 9999)
                    .unwrap_or(false)
        },
        Duration::from_secs(2),
        "stats recovery",
    )
    .await;
    assert_eq!(shared.stats().last_error, None);

    let recovered_count = count(&server.requests(), "/api/stats");
    wait_until(
        || count(&server.requests(), "/api/stats") >= recovered_count + 2,
        Duration::from_millis(150),
        "stats polling resumes at base cadence after recovery",
    )
    .await;
    poller.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failing_profile_does_not_delay_stats_polling() {
    let server = MockServer::start(common::fixture_routes()).await;
    let profile_hex = common::sample_profile_hex();
    let profile_path = format!("/api/aircraft/{profile_hex}");
    server.set_route(&profile_path, MockResponse::text("down").status(503));
    let base = Url::parse(server.base_url()).expect("base URL");
    let shared = SharedState::new();
    let client = net::build_client().expect("HTTP client");
    let config = PollConfig {
        live: Duration::from_secs(10),
        fast: Duration::from_secs(10),
        slow: Duration::from_millis(30),
        idle: Duration::from_millis(20),
        live_timeout: Duration::from_secs(1),
        slow_timeout: Duration::from_secs(1),
        backoff_cap: Duration::from_millis(80),
    };
    let poller = spawn_poller(shared.clone(), client, urls(&base), config);

    wait_until(
        || shared.stats().status() == SnapshotStatus::Connected,
        Duration::from_secs(2),
        "initial stats",
    )
    .await;
    let attempts_before = shared.stats().attempts;
    assert!(shared.set_aircraft_profile(Some(profile_hex)));
    wait_until(
        || {
            shared
                .aircraft_profile()
                .map(|(_, snapshot)| snapshot.last_error.is_some())
                .unwrap_or(false)
        },
        Duration::from_secs(2),
        "profile failure",
    )
    .await;
    wait_until(
        || shared.stats().attempts >= attempts_before + 2,
        Duration::from_secs(1),
        "stats keeps polling while profile fails",
    )
    .await;
    assert_eq!(shared.stats().status(), SnapshotStatus::Connected);
    assert_eq!(shared.stats().last_error, None);
    poller.abort();
}
