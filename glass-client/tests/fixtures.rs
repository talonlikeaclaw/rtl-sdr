mod common;

use common::{fixture_path, load_fixture, require_first_item_keys, require_keys, FIXTURE_SPECS};
use serde_json::Value;

#[test]
fn every_fixture_is_valid_json_and_matches_its_required_keys() {
    for spec in FIXTURE_SPECS {
        let value = load_fixture(spec.fixture);
        if !spec.required.is_empty() {
            require_keys(&value, spec.required, spec.fixture);
        }
        if !spec.item_required.is_empty() {
            let items = value
                .as_array()
                .unwrap_or_else(|| panic!("{}: expected array", spec.fixture));
            // Empty live endpoints (e.g. emergencies) are valid; synthetic
            // fixtures cover non-empty shapes.
            if !items.is_empty() {
                require_first_item_keys(&value, spec.item_required, spec.fixture);
            }
        }
    }
}

#[test]
fn nested_endpoint_shapes_are_present() {
    let stats = load_fixture("plane_stats/stats.json");
    for key in [
        "busiest_day",
        "busiest_hour",
        "top_country",
        "top_type",
        "max_range",
        "highest",
        "fastest",
    ] {
        assert!(stats[key].is_object(), "stats.{key} should be an object");
    }

    let today = load_fixture("plane_stats/today.json");
    require_keys(
        &today["summary"],
        &[
            "day",
            "first_ts",
            "last_ts",
            "messages",
            "network",
            "new",
            "peak_airborne",
            "polls",
            "sightings",
            "unique",
        ],
        "today.summary",
    );
    require_keys(&today["hours"][0], &["hour", "count"], "today.hours[0]");
    require_keys(
        &today["records"][0],
        &[
            "hex", "ident", "metric", "today", "prior", "improved", "unit",
        ],
        "today.records[0]",
    );
    require_first_item_keys(&today["new"], &["hex", "last_seen"], "today.new");

    let activity = load_fixture("plane_stats/activity.json");
    require_keys(
        &activity["heatmap"],
        &["rows", "max", "peak_weekday", "peak_hour"],
        "activity.heatmap",
    );
    require_keys(
        &activity["heatmap"]["rows"][0],
        &["weekday", "label", "cells", "total"],
        "activity.heatmap.rows[0]",
    );
    require_keys(
        &activity["heatmap"]["rows"][0]["cells"][0],
        &["hour", "count"],
        "activity.heatmap.rows[0].cells[0]",
    );
    for series in ["growth", "range", "messages", "unique"] {
        require_keys(
            &activity[series][0],
            &["day", "value"],
            &format!("activity.{series}[0]"),
        );
    }

    let feed = load_fixture("plane_stats/feed.json");
    require_keys(
        &feed["feed"],
        &[
            "ok",
            "path",
            "age_secs",
            "messages",
            "aircraft_count",
            "error",
        ],
        "feed.feed",
    );
    require_keys(
        &feed["network"],
        &[
            "ok",
            "aircraft",
            "radius_nm",
            "last_poll_at",
            "snapshot_at",
            "snapshot_ok",
            "snapshot_status",
            "error",
            "totals",
            "nearby_feeders",
            "nearby_feeders_at",
        ],
        "feed.network",
    );

    let polar = load_fixture("plane_stats/polar.json");
    require_keys(
        &polar["points"][0],
        &["bearing_deg", "label", "range_nm", "x", "y"],
        "polar.points[0]",
    );
    require_keys(
        &polar["recent_points"][0],
        &["bearing_deg", "label", "range_nm", "x", "y"],
        "polar.recent_points[0]",
    );
    require_keys(&polar["rings"][0], &["r", "range_nm"], "polar.rings[0]");

    let coverage = load_fixture("plane_stats/coverage.json");
    require_first_item_keys(
        &coverage["missed_rows"],
        &[
            "hex",
            "alt_ft",
            "dir_deg",
            "dst_nm",
            "flight",
            "gs_kts",
            "local",
            "mlat_pos",
            "registration",
            "seen",
            "typecode",
        ],
        "coverage.missed_rows",
    );

    let records = load_fixture("plane_stats/records.json");
    require_keys(
        &records["headline"][0],
        &[
            "label", "value", "unit", "holder", "since", "fresh", "type_url", "url",
        ],
        "records.headline[0]",
    );
    require_keys(
        &records["longest_visits"][0],
        &[
            "hex",
            "start_ts",
            "end_ts",
            "polls",
            "duration_secs",
            "registration",
            "typecode",
        ],
        "records.longest_visits[0]",
    );
    require_keys(
        &records["oldest"][0],
        &["hex", "year", "age", "registration", "typecode"],
        "records.oldest[0]",
    );
    require_keys(
        &records["one_hits"][0],
        &[
            "hex",
            "first_seen",
            "last_seen",
            "sightings",
            "registration",
            "typecode",
            "callsign",
        ],
        "records.one_hits[0]",
    );
    require_keys(
        &records["rarest_types"][0],
        &["designator", "name", "caught", "first_seen", "registered"],
        "records.rarest_types[0]",
    );
    require_keys(
        &records["top_callsigns"][0],
        &["callsign", "airframes", "sightings"],
        "records.top_callsigns[0]",
    );

    let aircraft_hex = load_fixture("plane_stats/aircraft_hex.json");
    require_keys(
        &aircraft_hex["aircraft"],
        &["hex", "last_seen", "sightings"],
        "aircraft_hex.aircraft",
    );
    require_first_item_keys(
        &aircraft_hex["callsigns"],
        &["callsign", "first_seen", "last_seen", "sightings"],
        "aircraft_hex.callsigns",
    );
    require_first_item_keys(
        &aircraft_hex["visits"],
        &["start_ts", "end_ts", "polls"],
        "aircraft_hex.visits",
    );

    let type_code = load_fixture("plane_stats/type_code.json");
    require_keys(
        &type_code["type"],
        &["designator", "manufacturer", "model", "caught", "sightings"],
        "type_code.type",
    );
    require_first_item_keys(
        &type_code["airframes"],
        &["hex", "registration", "sightings", "last_seen"],
        "type_code.airframes",
    );

    let tar_stats = load_fixture("tar1090/stats.json");
    require_keys(
        &tar_stats["last1min"],
        &[
            "start",
            "end",
            "messages",
            "messages_valid",
            "tracks",
            "cpu",
            "cpr",
            "remote",
        ],
        "tar1090.stats.last1min",
    );
}

#[test]
fn synthetic_edge_fixtures_cover_null_ground_and_unknown_fields() {
    let emergencies = load_fixture("edge/emergencies_nonempty.json");
    require_first_item_keys(
        &emergencies,
        &["ts", "hex", "squawk", "emergency"],
        "edge/emergencies_nonempty.json",
    );

    let tar = load_fixture("edge/tar1090_aircraft_ground.json");
    require_keys(
        &tar,
        &["now", "messages", "aircraft"],
        "edge/tar1090_aircraft_ground.json",
    );
    let aircraft = tar["aircraft"].as_array().expect("aircraft array");
    assert_eq!(aircraft[0]["alt_baro"], Value::String("ground".into()));
    assert!(
        aircraft[1].get("future_field").is_some(),
        "unknown field should stay parseable"
    );
    assert!(aircraft[2]["alt_baro"].is_null());
    assert!(aircraft[2].get("lat").is_none());

    let partial = load_fixture("edge/stats_missing_and_unknown.json");
    require_keys(
        &partial,
        &["total_aircraft", "future_field"],
        "edge/stats_missing_and_unknown.json",
    );

    let items = load_fixture("edge/aircraft_item_edge.json");
    require_first_item_keys(
        &items,
        &["hex", "sightings"],
        "edge/aircraft_item_edge.json",
    );
    assert!(items[1]["last_lat"].is_null());
    assert!(items[0].get("unknown_field").is_some());
}

#[test]
fn fixture_files_stay_small_for_review() {
    for spec in FIXTURE_SPECS {
        let path = fixture_path(spec.fixture);
        let len = std::fs::metadata(&path).expect("fixture metadata").len();
        assert!(
            len < 100_000,
            "{} is {len} bytes; trim the fixture",
            spec.fixture
        );
    }
    let manifest = load_fixture("manifest.json");
    require_keys(
        &manifest,
        &[
            "captured_at",
            "plane_stats_url",
            "tar1090_url",
            "sample_aircraft_hex",
            "sample_type_designator",
            "trimming",
        ],
        "manifest.json",
    );
}
