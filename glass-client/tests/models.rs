mod common;

use std::fs;

use common::load_fixture;
use glass_client::model::{
    Activity, Aircraft, AircraftProfile, AircraftType, Altitude, CountryRow, Coverage, Emergency,
    FeedResponse, Polar, Records, Stats, TarAircraftResponse, TarStatsResponse, Today, TypeProfile,
};
use serde::de::DeserializeOwned;

fn parse_fixture<T: DeserializeOwned>(rel: &str) -> T {
    let path = common::fixture_path(rel);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("parse {} into model: {e}", path.display()))
}

fn assert_malformed<T: DeserializeOwned>(text: &str) {
    assert!(
        serde_json::from_str::<T>(text).is_err(),
        "{} should reject malformed payload {text:?}",
        std::any::type_name::<T>()
    );
}

#[test]
fn all_plane_stats_fixtures_deserialize_into_models() {
    let stats_raw = load_fixture("plane_stats/stats.json");
    let stats: Stats = parse_fixture("plane_stats/stats.json");
    assert_eq!(
        stats.total_aircraft,
        stats_raw["total_aircraft"].as_u64().unwrap()
    );
    assert_eq!(
        stats.heard_today,
        stats_raw["heard_today"].as_u64().unwrap()
    );
    assert_eq!(stats.types_seen, stats_raw["types_seen"].as_u64().unwrap());
    assert_eq!(stats.countries, stats_raw["countries"].as_u64().unwrap());
    assert_eq!(
        stats.top_country.as_ref().and_then(|c| c.code.as_deref()),
        stats_raw["top_country"]["code"].as_str()
    );
    assert!(stats.busiest_day.is_some());
    assert!(stats.busiest_hour.is_some());
    assert!(stats.top_type.is_some());
    assert!(stats.top_operator.is_some());
    assert!(stats.top_airframe.is_some());
    assert!(stats.max_range.is_some());
    assert!(stats.highest.is_some());
    assert!(stats.fastest.is_some());
    assert!(stats.strongest.is_some());

    let live_raw = load_fixture("plane_stats/live.json");
    let live: Vec<Aircraft> = parse_fixture("plane_stats/live.json");
    assert_eq!(live.len(), live_raw.as_array().unwrap().len());
    let first = &live[0];
    assert_eq!(first.hex, live_raw[0]["hex"].as_str().unwrap());
    assert_eq!(first.sightings, live_raw[0]["sightings"].as_u64().unwrap());
    assert_eq!(
        first.registration.as_deref(),
        live_raw[0]["registration"].as_str()
    );
    assert!(first.position().is_some());
    assert!(first.callsign().is_some());
    assert_eq!(
        first.last_baro_rate.is_some(),
        !live_raw[0]["last_baro_rate"].is_null()
    );

    let today_raw = load_fixture("plane_stats/today.json");
    let today: Today = parse_fixture("plane_stats/today.json");
    assert_eq!(
        today.summary.unique,
        today_raw["summary"]["unique"].as_u64().unwrap()
    );
    assert_eq!(
        today.summary.network.cover_pct,
        today_raw["summary"]["network"]["cover_pct"]
            .as_f64()
            .unwrap()
    );
    assert_eq!(
        today.hours.len(),
        today_raw["hours"].as_array().unwrap().len()
    );
    assert_eq!(today.hours.len(), 24);
    assert_eq!(
        today.records.len(),
        today_raw["records"].as_array().unwrap().len()
    );
    assert_eq!(today.new.len(), today_raw["new"].as_array().unwrap().len());
    assert_eq!(
        today.new[0].hex,
        today_raw["new"][0]["hex"].as_str().unwrap()
    );
    assert_eq!(
        today.records[0].hex.as_deref(),
        today_raw["records"][0]["hex"].as_str()
    );
    assert_eq!(
        today.records[0].unit.as_deref(),
        today_raw["records"][0]["unit"].as_str()
    );

    let emergencies_raw = load_fixture("plane_stats/emergencies.json");
    let emergencies: Vec<Emergency> = parse_fixture("plane_stats/emergencies.json");
    assert_eq!(emergencies.len(), emergencies_raw.as_array().unwrap().len());

    let feed_raw = load_fixture("plane_stats/feed.json");
    let feed: FeedResponse = parse_fixture("plane_stats/feed.json");
    assert_eq!(
        feed.feed.aircraft_count,
        feed_raw["feed"]["aircraft_count"].as_u64().unwrap()
    );
    assert_eq!(feed.feed.ok, feed_raw["feed"]["ok"].as_bool().unwrap());
    assert_eq!(
        feed.network.totals.total_aircraft,
        feed_raw["network"]["totals"]["total_aircraft"]
            .as_u64()
            .unwrap()
    );
    assert_eq!(
        feed.network.snapshot_status,
        feed_raw["network"]["snapshot_status"]
            .as_u64()
            .map(|v| v as u16)
    );
    assert!(feed.feed.path.is_some());

    let activity_raw = load_fixture("plane_stats/activity.json");
    let activity: Activity = parse_fixture("plane_stats/activity.json");
    assert_eq!(activity.heatmap.rows.len(), 7);
    for row in &activity.heatmap.rows {
        assert_eq!(row.cells.len(), 24);
    }
    assert_eq!(
        activity.heatmap.max,
        activity_raw["heatmap"]["max"].as_u64().unwrap()
    );
    assert_eq!(
        activity.heatmap.peak_weekday.as_deref(),
        activity_raw["heatmap"]["peak_weekday"].as_str()
    );
    assert_eq!(
        activity.heatmap.peak_hour,
        activity_raw["heatmap"]["peak_hour"]
            .as_u64()
            .map(|v| v as u32)
    );
    for (series, raw_key) in [
        (&activity.growth, "growth"),
        (&activity.range, "range"),
        (&activity.messages, "messages"),
        (&activity.unique, "unique"),
    ] {
        assert_eq!(
            series.len(),
            activity_raw[raw_key].as_array().unwrap().len(),
            "activity.{raw_key} length"
        );
    }
    assert_eq!(
        activity.coverage.len(),
        activity_raw["coverage"].as_array().unwrap().len(),
        "activity.coverage length"
    );
    assert_eq!(
        activity.growth[0].day,
        activity_raw["growth"][0]["day"].as_str().unwrap()
    );
    assert_eq!(
        activity.coverage[0].day,
        activity_raw["coverage"][0]["day"].as_str().unwrap()
    );

    let records_raw = load_fixture("plane_stats/records.json");
    let records: Records = parse_fixture("plane_stats/records.json");
    assert_eq!(records.fleet, records_raw["fleet"].as_u64().unwrap());
    assert_eq!(
        records.visits_total,
        records_raw["visits_total"].as_u64().unwrap()
    );
    assert_eq!(records.headline.len(), 9);
    assert_eq!(
        records.headline[0].label,
        records_raw["headline"][0]["label"].as_str().unwrap()
    );
    assert_eq!(
        records.headline[0].value,
        records_raw["headline"][0]["value"].as_str().unwrap()
    );
    assert_eq!(records.longest_visits.len(), 5);
    assert_eq!(records.oldest.len(), 10);
    assert_eq!(records.one_hits.len(), 10);
    assert_eq!(records.rarest_types.len(), 10);
    assert_eq!(records.top_callsigns.len(), 10);
    assert_eq!(
        records.longest_visits[0].hex,
        records_raw["longest_visits"][0]["hex"].as_str().unwrap()
    );

    let coverage_raw = load_fixture("plane_stats/coverage.json");
    let coverage: Coverage = parse_fixture("plane_stats/coverage.json");
    assert_eq!(
        coverage.missed_rows.len(),
        coverage_raw["missed_rows"].as_array().unwrap().len()
    );
    assert_eq!(
        coverage.local_count,
        coverage_raw["local_count"].as_u64().unwrap()
    );
    assert_eq!(coverage.unique_rows.len(), 0);
    assert_eq!(
        coverage.missed_rows[0].hex,
        coverage_raw["missed_rows"][0]["hex"].as_str().unwrap()
    );
    assert!(coverage.missed_rows[0].last_seen_local.is_none());

    let polar_raw = load_fixture("plane_stats/polar.json");
    let polar: Polar = parse_fixture("plane_stats/polar.json");
    assert_eq!(
        polar.points.len(),
        polar_raw["points"].as_array().unwrap().len()
    );
    assert_eq!(
        polar.recent_points.len(),
        polar_raw["recent_points"].as_array().unwrap().len()
    );
    assert_eq!(
        polar.rings.len(),
        polar_raw["rings"].as_array().unwrap().len()
    );
    assert_eq!(polar.rings.len(), 4);
    assert_eq!(polar.width, polar_raw["width"].as_f64().unwrap());
    assert_eq!(polar.height, polar_raw["height"].as_f64().unwrap());
    assert_eq!(polar.center, polar_raw["center"].as_f64().unwrap());
    assert_eq!(polar.points[0].bearing_deg, 0.0);
    assert_eq!(polar.points[0].x, 180.0);
    assert_eq!(
        polar.points[0].range_nm,
        polar_raw["points"][0]["range_nm"].as_f64().unwrap()
    );
    assert!(polar.path.is_some());
    assert!(polar.recent_path.is_some());

    let types_raw = load_fixture("plane_stats/types.json");
    let types: Vec<AircraftType> = parse_fixture("plane_stats/types.json");
    assert_eq!(types.len(), types_raw.as_array().unwrap().len());
    assert_eq!(
        types[0].designator,
        types_raw[0]["designator"].as_str().unwrap()
    );
    assert_eq!(types[0].caught, types_raw[0]["caught"].as_u64().unwrap());
    assert_eq!(
        types[0].wiki_title.as_deref(),
        types_raw[0]["wiki_title"].as_str()
    );
    assert!(types.iter().any(|t| t.wiki_title.is_none()));

    let countries_raw = load_fixture("plane_stats/countries.json");
    let countries: Vec<CountryRow> = parse_fixture("plane_stats/countries.json");
    assert_eq!(countries.len(), countries_raw.as_array().unwrap().len());
    assert_eq!(
        countries[0].code.as_deref(),
        countries_raw[0]["code"].as_str()
    );
    assert_eq!(
        countries[0].name.as_deref(),
        countries_raw[0]["name"].as_str()
    );
    assert_eq!(
        countries[0].share,
        countries_raw[0]["share"].as_f64().unwrap()
    );
    assert!(countries
        .iter()
        .any(|country| country.best_range_nm.is_none()));

    let aircraft_raw = load_fixture("plane_stats/aircraft.json");
    let aircraft: Vec<Aircraft> = parse_fixture("plane_stats/aircraft.json");
    assert_eq!(aircraft.len(), aircraft_raw.as_array().unwrap().len());
    assert_eq!(aircraft[0].hex, aircraft_raw[0]["hex"].as_str().unwrap());
    assert!(aircraft.iter().any(|a| a.typecode.is_none()));
    assert!(aircraft.iter().any(|a| a.registration.is_none()));

    let profile_raw = load_fixture("plane_stats/aircraft_hex.json");
    let profile: AircraftProfile = parse_fixture("plane_stats/aircraft_hex.json");
    assert_eq!(
        profile.aircraft.hex,
        profile_raw["aircraft"]["hex"].as_str().unwrap()
    );
    assert_eq!(
        profile.callsigns.len(),
        profile_raw["callsigns"].as_array().unwrap().len()
    );
    assert_eq!(
        profile.enrichment.as_ref().unwrap().serialnumber.as_deref(),
        profile_raw["enrichment"]["serialnumber"].as_str()
    );
    assert_eq!(
        profile.route.as_ref().unwrap().origin_icao.as_deref(),
        profile_raw["route"]["origin_icao"].as_str()
    );
    assert_eq!(
        profile.route.as_ref().unwrap().dest_icao.as_deref(),
        profile_raw["route"]["dest_icao"].as_str()
    );
    assert_eq!(profile.schedule.hours.len(), 24);
    assert_eq!(
        profile.schedule.hours[16].count,
        profile_raw["schedule"]["hours"][16]["count"]
            .as_u64()
            .unwrap()
    );
    assert!(!profile.visits.is_empty());
    assert_eq!(
        profile.visits[0].polls,
        profile_raw["visits"][0]["polls"].as_u64().unwrap()
    );

    let type_raw = load_fixture("plane_stats/type_code.json");
    let type_profile: TypeProfile = parse_fixture("plane_stats/type_code.json");
    assert_eq!(
        type_profile.aircraft_type.designator,
        type_raw["type"]["designator"].as_str().unwrap()
    );
    assert_eq!(
        type_profile.airframes.len(),
        type_raw["airframes"].as_array().unwrap().len()
    );
    assert_eq!(
        type_profile.operators.len(),
        type_raw["operators"].as_array().unwrap().len()
    );
    assert_eq!(
        type_profile.operators[0].name.as_deref(),
        type_raw["operators"][0]["name"].as_str()
    );
    assert_eq!(
        type_profile.operators[0].count,
        type_raw["operators"][0]["count"].as_u64().unwrap()
    );
}

#[test]
fn tar1090_fixtures_deserialize_into_models() {
    let aircraft_raw = load_fixture("tar1090/aircraft.json");
    let aircraft: TarAircraftResponse = parse_fixture("tar1090/aircraft.json");
    assert_eq!(
        aircraft.aircraft.len(),
        aircraft_raw["aircraft"].as_array().unwrap().len()
    );
    assert_eq!(aircraft.now, aircraft_raw["now"].as_f64().unwrap());
    assert_eq!(
        aircraft.messages,
        aircraft_raw["messages"].as_u64().unwrap()
    );
    let first = &aircraft.aircraft[0];
    assert_eq!(
        first.hex,
        aircraft_raw["aircraft"][0]["hex"].as_str().unwrap()
    );
    assert_eq!(first.callsign(), Some("DAL2665"));
    assert_eq!(first.message_type.as_deref(), Some("adsb_icao"));
    assert_eq!(first.r.as_deref(), Some("N329NB"));
    assert_eq!(first.altitude_feet(), Some(6850.0));
    assert!(!first.is_ground());
    assert!(first.position().is_some());
    assert_eq!(first.alt_baro, Altitude::Feet(6850.0));
    assert_eq!(first.r_dst, Some(19.131));

    let stats_raw = load_fixture("tar1090/stats.json");
    let stats: TarStatsResponse = parse_fixture("tar1090/stats.json");
    assert_eq!(stats.now, stats_raw["now"].as_f64().unwrap());
    assert_eq!(
        stats.aircraft_with_pos,
        stats_raw["aircraft_with_pos"].as_u64().unwrap()
    );
    assert_eq!(
        stats.aircraft_count_by_type.len(),
        stats_raw["aircraft_count_by_type"]
            .as_object()
            .unwrap()
            .len()
    );
    assert_eq!(
        stats.last_1min.start,
        stats_raw["last1min"]["start"].as_f64().unwrap()
    );
    assert_eq!(
        stats.total.messages_valid,
        stats_raw["total"]["messages_valid"].as_u64().unwrap()
    );
    assert_eq!(
        stats.total.cpu.bin_craft,
        stats_raw["total"]["cpu"]["binCraft"].as_u64().unwrap()
    );
    assert_eq!(
        stats.last_1min.remote.accepted,
        vec![
            stats_raw["last1min"]["remote"]["accepted"][0]
                .as_u64()
                .unwrap(),
            stats_raw["last1min"]["remote"]["accepted"][1]
                .as_u64()
                .unwrap()
        ]
    );
    assert_eq!(
        stats.last_15min.cpr.global_ok,
        stats_raw["last15min"]["cpr"]["global_ok"].as_u64().unwrap()
    );
    assert_eq!(stats.last_1min.tracks.all, 2);
}

#[test]
fn all_edge_fixtures_deserialize_tolerantly() {
    let stats: Stats = parse_fixture("edge/stats_missing_and_unknown.json");
    assert_eq!(stats.total_aircraft, 10);
    assert_eq!(stats.heard_today, 2);
    assert_eq!(stats.types_seen, 0);

    let items: Vec<Aircraft> = parse_fixture("edge/aircraft_item_edge.json");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].hex, "abc123");
    assert_eq!(items[0].sightings, 1);
    assert_eq!(items[0].last_lat, None);
    assert_eq!(items[0].callsign(), None);
    assert_eq!(items[1].hex, "def456");
    assert_eq!(items[1].typecode, None);
    assert_eq!(items[1].registration, None);
    assert_eq!(items[1].last_emergency.as_deref(), Some("none"));
    assert_eq!(items[1].sightings, 4);

    let emergencies: Vec<Emergency> = parse_fixture("edge/emergencies_nonempty.json");
    assert_eq!(emergencies.len(), 2);
    assert_eq!(emergencies[0].squawk.as_deref(), Some("7700"));
    assert_eq!(emergencies[0].emergency.as_deref(), Some("general"));
    assert_eq!(emergencies[1].squawk, None);

    let tar: TarAircraftResponse = parse_fixture("edge/tar1090_aircraft_ground.json");
    assert_eq!(tar.aircraft.len(), 3);
    assert!(tar.aircraft[0].is_ground());
    assert_eq!(tar.aircraft[0].altitude_feet(), None);
    assert_eq!(tar.aircraft[0].callsign(), Some("TEST123"));
    assert_eq!(tar.aircraft[0].position(), None);
    assert_eq!(tar.aircraft[1].alt_baro, Altitude::Feet(35000.0));
    assert_eq!(tar.aircraft[1].callsign(), None);
    assert_eq!(tar.aircraft[1].position(), Some((45.5, -73.6)));
    assert_eq!(tar.aircraft[1].r_dst, Some(42.0));
    assert_eq!(tar.aircraft[1].track, Some(90.0));
    assert_eq!(tar.aircraft[2].alt_baro, Altitude::Unknown);
    assert_eq!(tar.aircraft[2].callsign(), None);
    assert_eq!(tar.aircraft[2].position(), None);

    let today: Today = parse_fixture("edge/today_edge.json");
    assert_eq!(today.summary.day, None);
    assert_eq!(today.summary.messages, 0);
    assert_eq!(today.summary.network.cover_pct, 0.0);
    assert_eq!(today.summary.network.seen, 0);
    assert!(today.hours.is_empty());
    assert!(today.records.is_empty());
    assert_eq!(today.new.len(), 1);
    assert_eq!(today.new[0].hex, "abc123");

    let feed: FeedResponse = parse_fixture("edge/feed_edge.json");
    assert!(!feed.feed.ok);
    assert_eq!(feed.feed.error.as_deref(), Some("pipe missing"));
    assert_eq!(feed.feed.path, None);
    assert_eq!(feed.feed.age_secs, 42.5);
    assert!(!feed.network.ok);
    assert_eq!(feed.network.error.as_deref(), Some("timeout"));
    assert_eq!(feed.network.last_poll_at, None);
    assert_eq!(feed.network.snapshot_at, None);
    assert_eq!(feed.network.snapshot_status, None);
    assert_eq!(feed.network.totals.total_aircraft, 0);
    assert_eq!(feed.local_poller_age_secs, 0.0);

    let activity: Activity = parse_fixture("edge/activity_edge.json");
    assert_eq!(activity.heatmap.max, 0);
    assert_eq!(activity.heatmap.peak_weekday, None);
    assert_eq!(activity.heatmap.peak_hour, None);
    assert!(activity.heatmap.rows.is_empty());
    assert!(activity.growth.is_empty());
    assert!(activity.coverage.is_empty());
    assert!(activity.messages.is_empty());
    assert!(activity.range.is_empty());
    assert!(activity.unique.is_empty());

    let records: Records = parse_fixture("edge/records_edge.json");
    assert_eq!(records.fleet, 0);
    assert_eq!(records.headline.len(), 1);
    assert_eq!(records.headline[0].label, "Empty record");
    assert_eq!(records.headline[0].holder, None);
    assert_eq!(records.headline[0].since, None);
    assert_eq!(records.headline[0].type_url, None);
    assert_eq!(records.headline[0].typecode, None);
    assert_eq!(records.headline[0].unit, None);
    assert_eq!(records.headline[0].url, None);
    assert!(records.longest_visits.is_empty());
    assert!(records.oldest.is_empty());
    assert!(records.one_hits.is_empty());
    assert!(records.rarest_types.is_empty());
    assert!(records.top_callsigns.is_empty());

    let coverage: Coverage = parse_fixture("edge/coverage_edge.json");
    assert!(!coverage.ok);
    assert!(coverage.stale);
    assert_eq!(coverage.error.as_deref(), Some("network down"));
    assert_eq!(coverage.fetched_at, None);
    assert_eq!(coverage.missed_rows.len(), 1);
    assert_eq!(coverage.missed_rows[0].hex, "abc123");
    assert_eq!(coverage.missed_rows[0].alt_ft, None);
    assert_eq!(coverage.missed_rows[0].last_seen_local, None);
    assert_eq!(coverage.missed_rows[0].registration, None);
    assert!(coverage.unique_rows.is_empty());

    let polar: Polar = parse_fixture("edge/polar_edge.json");
    assert_eq!(polar.first_day, None);
    assert_eq!(polar.path, None);
    assert_eq!(polar.recent_path, None);
    assert!(polar.points.is_empty());
    assert!(polar.recent_points.is_empty());
    assert!(polar.rings.is_empty());
    assert_eq!(polar.width, 360.0);

    let types: Vec<AircraftType> = parse_fixture("edge/types_edge.json");
    assert_eq!(types.len(), 1);
    assert_eq!(types[0].designator, "ZZZZ");
    assert_eq!(types[0].caught, 0);
    assert_eq!(types[0].first_flight, None);
    assert_eq!(types[0].first_seen, None);
    assert_eq!(types[0].wiki_title, None);

    let countries: Vec<CountryRow> = parse_fixture("edge/countries_edge.json");
    assert_eq!(countries.len(), 1);
    assert_eq!(countries[0].code.as_deref(), Some("ZZ"));
    assert_eq!(countries[0].name.as_deref(), Some("Nowhere"));
    assert_eq!(countries[0].best_range_nm, None);
    assert_eq!(countries[0].last_seen, None);
    assert_eq!(countries[0].count, 0);
    assert_eq!(countries[0].share, 0.0);

    let profile: AircraftProfile = parse_fixture("edge/aircraft_profile_edge.json");
    assert_eq!(profile.aircraft.hex, "abc123");
    assert_eq!(profile.aircraft.position(), None);
    assert!(profile.callsigns.is_empty());
    let enrichment = profile.enrichment.as_ref().expect("edge enrichment");
    assert!(!enrichment.network);
    assert_eq!(enrichment.operator, None);
    let route = profile.route.as_ref().expect("edge route");
    assert_eq!(route.airline, None);
    assert!(profile.schedule.hours.is_empty());
    assert_eq!(profile.visits.len(), 1);
    assert_eq!(profile.visits[0].end_ts, None);
    assert_eq!(profile.visits[0].polls, 1);

    let type_profile: TypeProfile = parse_fixture("edge/type_profile_edge.json");
    assert_eq!(type_profile.aircraft_type.designator, "ZZZZ");
    assert_eq!(type_profile.aircraft_type.wiki_extract, None);
    assert!(type_profile.airframes.is_empty());
    assert_eq!(type_profile.operators.len(), 1);
    assert_eq!(type_profile.operators[0].name.as_deref(), Some("Nobody"));
    assert_eq!(type_profile.operators[0].count, 0);

    let tar_stats: TarStatsResponse = parse_fixture("edge/tar1090_stats_edge.json");
    assert_eq!(tar_stats.now, 1.0);
    assert!(tar_stats.last_1min.remote.accepted.is_empty());
    assert_eq!(tar_stats.last_1min.cpu.bin_craft, 0);
    assert_eq!(tar_stats.last_1min.messages, 0);
    assert_eq!(tar_stats.last_5min.start, 0.0);
    assert_eq!(tar_stats.total.messages_valid, 0);
}

#[test]
fn profile_allows_null_enrichment_and_route() {
    let profile: AircraftProfile = serde_json::from_str(
        r#"{"aircraft":{"hex":"abc123"},"enrichment":null,"route":null,"callsigns":[],"visits":[]}"#,
    )
    .expect("null enrichment and route are valid API responses");
    assert!(profile.enrichment.is_none());
    assert!(profile.route.is_none());
    assert!(profile.schedule.hours.is_empty());
}

#[test]
fn malformed_payloads_return_errors_without_panicking() {
    assert_malformed::<Stats>("{");
    assert_malformed::<Stats>("42");
    assert_malformed::<Stats>(r#"{"total_aircraft":"many"}"#);

    assert_malformed::<Aircraft>("42");
    assert_malformed::<Aircraft>(r#"{"hex":123}"#);
    assert_malformed::<Vec<Aircraft>>("{}");

    assert_malformed::<Today>("42");
    assert_malformed::<Today>(r#"{"hours":"nope"}"#);
    assert_malformed::<FeedResponse>(r#"{"feed":"bad"}"#);
    assert_malformed::<Activity>(r#"{"growth":{}}"#);
    assert_malformed::<Records>(r#"{"headline":{}}"#);
    assert_malformed::<Coverage>(r#"{"missed_rows":{}}"#);
    assert_malformed::<Polar>(r#"{"points":{}}"#);
    assert_malformed::<Vec<Emergency>>(r#"{"ts":1}"#);
    assert_malformed::<Vec<AircraftType>>("{}");
    assert_malformed::<Vec<CountryRow>>("{}");
    assert_malformed::<AircraftProfile>(r#"{"visits":{}}"#);
    assert_malformed::<TypeProfile>(r#"{"type":"bad"}"#);

    assert_malformed::<TarAircraftResponse>(r#"{"aircraft":{}}"#);
    assert_malformed::<TarAircraftResponse>(r#"{"aircraft":[{"hex":"x","alt_baro":{}}]}"#);
    assert_malformed::<TarStatsResponse>(r#"{"last1min":"bad"}"#);
    assert_malformed::<TarStatsResponse>(r#"{"total":{"remote":"bad"}}"#);

    // Unknown altitude strings are data, not malformed payloads.
    let aircraft: TarAircraftResponse =
        serde_json::from_str(r#"{"aircraft":[{"hex":"x","alt_baro":"surface"}]}"#)
            .expect("unknown altitude string is tolerated");
    assert_eq!(aircraft.aircraft[0].alt_baro, Altitude::Unknown);
}
