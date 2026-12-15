mod common;

use std::time::Duration;

use common::{
    load_fixture, removed_keys, require_first_item_keys, require_keys, Source, FIXTURE_SPECS,
};
use glass_client::model::{
    Activity, Aircraft, AircraftProfile, AircraftType, CountryRow, Coverage, Emergency,
    FeedResponse, Polar, Records, Stats, TarAircraftResponse, TarStatsResponse, Today, TypeProfile,
};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::Value;

fn parse_live<T: DeserializeOwned>(url: &str, live: &Value) -> Result<(), String> {
    serde_json::from_value::<T>(live.clone())
        .map(|_| ())
        .map_err(|error| format!("{url}: model parse failed: {error}"))
}

fn parse_live_model(fixture: &str, url: &str, live: &Value) -> Result<(), String> {
    match fixture {
        "plane_stats/stats.json" => parse_live::<Stats>(url, live),
        "plane_stats/live.json" => parse_live::<Vec<Aircraft>>(url, live),
        "plane_stats/today.json" => parse_live::<Today>(url, live),
        "plane_stats/emergencies.json" => parse_live::<Vec<Emergency>>(url, live),
        "plane_stats/feed.json" => parse_live::<FeedResponse>(url, live),
        "plane_stats/activity.json" => parse_live::<Activity>(url, live),
        "plane_stats/records.json" => parse_live::<Records>(url, live),
        "plane_stats/coverage.json" => parse_live::<Coverage>(url, live),
        "plane_stats/polar.json" => parse_live::<Polar>(url, live),
        "plane_stats/types.json" => parse_live::<Vec<AircraftType>>(url, live),
        "plane_stats/countries.json" => parse_live::<Vec<CountryRow>>(url, live),
        "plane_stats/aircraft.json" => parse_live::<Vec<Aircraft>>(url, live),
        "tar1090/aircraft.json" => parse_live::<TarAircraftResponse>(url, live),
        "tar1090/stats.json" => parse_live::<TarStatsResponse>(url, live),
        other => Err(format!("{url}: no typed model mapping for {other}")),
    }
}

#[tokio::test]
#[ignore = "requires live Pi; set GLASS_LIVE_TEST=1"]
async fn live_pi_contract_and_schema_drift() {
    if std::env::var("GLASS_LIVE_TEST").as_deref() != Ok("1") {
        eprintln!("skipping live Pi contract test; set GLASS_LIVE_TEST=1 to run");
        return;
    }

    let plane_stats = std::env::var("PLANE_STATS_URL")
        .unwrap_or_else(|_| "http://raspberrypi:8081".to_string())
        .trim_end_matches('/')
        .to_string();
    let tar1090 = std::env::var("TAR1090_URL")
        .unwrap_or_else(|_| "http://raspberrypi:8080".to_string())
        .trim_end_matches('/')
        .to_string();

    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .gzip(true)
        .build()
        .expect("build HTTP client");

    for spec in FIXTURE_SPECS {
        let Some(live_path) = spec.live_path else {
            continue;
        };
        let base = match spec.source {
            Source::PlaneStats => &plane_stats,
            Source::Tar1090 => &tar1090,
        };
        let url = format!("{base}{live_path}");
        let response = client
            .get(&url)
            .send()
            .await
            .unwrap_or_else(|e| panic!("GET {url} failed: {e}"));
        assert!(
            response.status().is_success(),
            "GET {url} returned {}",
            response.status()
        );
        let live: Value = response
            .json()
            .await
            .unwrap_or_else(|e| panic!("GET {url} did not return JSON: {e}"));
        let fixture = load_fixture(spec.fixture);

        if !spec.required.is_empty() {
            require_keys(&live, spec.required, &url);
        }
        if !spec.item_required.is_empty() {
            let items = live
                .as_array()
                .unwrap_or_else(|| panic!("{url}: expected array, got {live}"));
            if !items.is_empty() {
                require_first_item_keys(&live, spec.item_required, &url);
            }
        }

        parse_live_model(spec.fixture, &url, &live).unwrap_or_else(|error| panic!("{error}"));

        let removed = removed_keys(&fixture, &live, &url);
        assert!(
            removed.is_empty(),
            "{url}: fixture keys removed from live response: {removed:?}"
        );
    }

    // Dynamic detail endpoints: derive live samples instead of using stale
    // fixture IDs.
    let aircraft_live: Value = client
        .get(format!("{plane_stats}/api/aircraft"))
        .send()
        .await
        .expect("GET /api/aircraft")
        .json()
        .await
        .expect("/api/aircraft JSON");
    let hex = aircraft_live
        .as_array()
        .and_then(|items| items.first())
        .and_then(|item| item.get("hex"))
        .and_then(Value::as_str)
        .expect("aircraft list has a hex")
        .to_string();

    let aircraft_hex_live: Value = client
        .get(format!("{plane_stats}/api/aircraft/{hex}"))
        .send()
        .await
        .expect("GET /api/aircraft/:hex")
        .json()
        .await
        .expect("aircraft detail JSON");
    let aircraft_hex_fixture = load_fixture("plane_stats/aircraft_hex.json");
    require_keys(
        &aircraft_hex_live,
        &[
            "aircraft",
            "callsigns",
            "enrichment",
            "route",
            "schedule",
            "visits",
        ],
        "/api/aircraft/:hex",
    );
    require_keys(
        &aircraft_hex_live["aircraft"],
        &["hex", "last_seen", "sightings"],
        "/api/aircraft/:hex aircraft",
    );
    parse_live::<AircraftProfile>("/api/aircraft/:hex", &aircraft_hex_live)
        .unwrap_or_else(|error| panic!("{error}"));
    let removed = removed_keys(
        &aircraft_hex_fixture,
        &aircraft_hex_live,
        "/api/aircraft/:hex",
    );
    assert!(
        removed.is_empty(),
        "/api/aircraft/:hex removed keys: {removed:?}"
    );

    let types_live: Value = client
        .get(format!("{plane_stats}/api/types"))
        .send()
        .await
        .expect("GET /api/types")
        .json()
        .await
        .expect("/api/types JSON");
    let designator = types_live
        .as_array()
        .and_then(|items| items.first())
        .and_then(|item| item.get("designator"))
        .and_then(Value::as_str)
        .expect("types list has a designator")
        .to_string();
    let type_live: Value = client
        .get(format!("{plane_stats}/api/type/{designator}"))
        .send()
        .await
        .expect("GET /api/type/:code")
        .json()
        .await
        .expect("type detail JSON");
    let type_fixture = load_fixture("plane_stats/type_code.json");
    require_keys(
        &type_live,
        &["type", "airframes", "operators"],
        "/api/type/:code",
    );
    require_keys(
        &type_live["type"],
        &["designator", "manufacturer", "model", "caught"],
        "/api/type/:code type",
    );
    parse_live::<TypeProfile>("/api/type/:code", &type_live)
        .unwrap_or_else(|error| panic!("{error}"));
    let removed = removed_keys(&type_fixture, &type_live, "/api/type/:code");
    assert!(
        removed.is_empty(),
        "/api/type/:code removed keys: {removed:?}"
    );

    eprintln!("live Pi contract passed for {plane_stats} and {tar1090}");
}
