//! Tolerant serde models for plane-stats and tar1090 responses.
//!
//! All structs use `#[serde(default)]` and ignore unknown fields. Fields that
//! are nullable in the live API are `Option`; added fields do not break
//! parsing.

use std::collections::HashMap;
use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer};

/// One named statistic with an optional identity and a numeric value.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct StatRef {
    pub hex: Option<String>,
    pub name: Option<String>,
    pub typecode: Option<String>,
    pub value: f64,
}

/// Top country entry.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TopCountry {
    pub code: Option<String>,
    pub name: Option<String>,
    pub count: u64,
}

/// `/api/stats` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stats {
    pub avg_airborne_24h: f64,
    pub busiest_day: Option<StatRef>,
    pub busiest_hour: Option<StatRef>,
    pub countries: u64,
    pub currently_airborne: u64,
    pub fastest: Option<StatRef>,
    pub first_seen: f64,
    pub first_seen_today: u64,
    pub heard_today: u64,
    pub highest: Option<StatRef>,
    pub max_range: Option<StatRef>,
    pub new_last_7d: u64,
    pub now: f64,
    pub strongest: Option<StatRef>,
    pub top_airframe: Option<StatRef>,
    pub top_country: Option<TopCountry>,
    pub top_operator: Option<StatRef>,
    pub top_type: Option<StatRef>,
    pub total_aircraft: u64,
    pub types_seen: u64,
}

/// Aircraft row shared by `/api/live`, `/api/aircraft`, today's `new` list,
/// and aircraft detail responses.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Aircraft {
    pub country: Option<String>,
    pub first_seen: f64,
    pub hex: String,
    pub last_alt_ft: Option<f64>,
    pub last_baro_rate: Option<f64>,
    pub last_category: Option<String>,
    pub last_emergency: Option<String>,
    pub last_flight: Option<String>,
    pub last_gs_kts: Option<f64>,
    pub last_lat: Option<f64>,
    pub last_lon: Option<f64>,
    pub last_msg_age: Option<f64>,
    pub last_nav_alt_ft: Option<f64>,
    pub last_nav_heading: Option<f64>,
    pub last_range_nm: Option<f64>,
    pub last_seen: f64,
    pub last_squawk: Option<String>,
    pub last_track: Option<f64>,
    pub max_alt_ft: Option<f64>,
    pub max_baro_rate: Option<f64>,
    pub max_gs_kts: Option<f64>,
    pub max_range_nm: Option<f64>,
    pub max_rssi_dbfs: Option<f64>,
    pub min_baro_rate: Option<f64>,
    pub registration: Option<String>,
    pub sightings: u64,
    pub typecode: Option<String>,
}

impl Aircraft {
    /// Trimmed, non-empty flight/callsign identifier.
    pub fn callsign(&self) -> Option<&str> {
        self.last_flight
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Last known position, when both coordinates are present.
    pub fn position(&self) -> Option<(f64, f64)> {
        self.last_lat.zip(self.last_lon)
    }
}

/// Hour bucket used by today's histogram and aircraft schedule.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HourCount {
    pub hour: u32,
    pub count: u64,
}

/// Feed health of the local tar1090 directory.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Feed {
    pub age_secs: f64,
    pub aircraft_count: u64,
    pub error: Option<String>,
    pub messages: u64,
    pub ok: bool,
    pub path: Option<String>,
}

/// Totals reported by the plane-stats network feed.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct NetworkTotals {
    pub beast_feeders: u64,
    pub mlat_feeders: u64,
    pub total_aircraft: u64,
}

/// Network feed status.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct NetworkFeed {
    pub aircraft: u64,
    pub error: Option<String>,
    pub last_poll_at: Option<f64>,
    pub nearby_feeders: u64,
    pub nearby_feeders_at: Option<f64>,
    pub ok: bool,
    pub radius_nm: f64,
    pub snapshot_at: Option<f64>,
    pub snapshot_ok: bool,
    pub snapshot_status: Option<u16>,
    pub totals: NetworkTotals,
}

/// `/api/feed` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct FeedResponse {
    pub feed: Feed,
    pub local_poller_age_secs: f64,
    pub network: NetworkFeed,
    pub network_age_secs: f64,
    pub snapshot_age_secs: f64,
}

/// Coverage state written by the network poller.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TodayNetwork {
    pub age_secs: Option<f64>,
    pub cover_pct: f64,
    pub local_seen: u64,
    pub ok: bool,
    pub only_local: u64,
    pub only_network: u64,
    pub overlap: u64,
    pub radius_nm: f64,
    pub seen: u64,
}

/// Today's summary block.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TodaySummary {
    pub day: Option<String>,
    pub first_ts: Option<f64>,
    pub last_ts: Option<f64>,
    pub messages: u64,
    pub network: TodayNetwork,
    pub new: u64,
    pub peak_airborne: u64,
    pub polls: u64,
    pub sightings: u64,
    pub unique: u64,
}

/// One record shown on today's digest.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TodayRecord {
    pub hex: Option<String>,
    pub ident: Option<String>,
    pub improved: bool,
    pub metric: Option<String>,
    pub prior: f64,
    pub today: f64,
    pub unit: Option<String>,
}

/// `/api/today` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Today {
    pub summary: TodaySummary,
    pub hours: Vec<HourCount>,
    pub records: Vec<TodayRecord>,
    pub new: Vec<Aircraft>,
}

/// Timestamped emergency squawk/emergency event.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Emergency {
    pub ts: f64,
    pub hex: String,
    pub squawk: Option<String>,
    pub emergency: Option<String>,
}

/// One heatmap cell (hour of a weekday row).
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HeatmapCell {
    pub count: u64,
    pub hour: u32,
}

/// One weekday row of the activity heatmap.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HeatmapRow {
    pub cells: Vec<HeatmapCell>,
    pub label: Option<String>,
    pub total: u64,
    pub weekday: u32,
}

/// 7×24 activity heatmap.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ActivityHeatmap {
    pub max: u64,
    pub peak_hour: Option<u32>,
    pub peak_weekday: Option<String>,
    pub rows: Vec<HeatmapRow>,
}

/// Simple day/value series point used by growth, messages, range, and unique.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct DayValue {
    pub day: String,
    pub value: f64,
}

/// Local-vs-network coverage series point.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct DayCoveragePoint {
    pub cover_pct: f64,
    pub day: String,
    pub local: u64,
    pub network: u64,
    pub overlap: u64,
}

/// `/api/activity` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Activity {
    pub heatmap: ActivityHeatmap,
    pub growth: Vec<DayValue>,
    pub coverage: Vec<DayCoveragePoint>,
    pub range: Vec<DayValue>,
    pub messages: Vec<DayValue>,
    pub unique: Vec<DayValue>,
}

/// Headline record card.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct RecordHeadline {
    pub fresh: bool,
    pub holder: Option<String>,
    pub label: String,
    pub note: Option<String>,
    pub since: Option<String>,
    pub type_url: Option<String>,
    pub typecode: Option<String>,
    pub unit: Option<String>,
    pub url: Option<String>,
    pub value: String,
}

/// Longest single visit.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct LongestVisit {
    pub duration_secs: f64,
    pub end_ts: Option<f64>,
    pub hex: String,
    pub polls: u64,
    pub registration: Option<String>,
    pub start_ts: f64,
    pub typecode: Option<String>,
}

/// Oldest airframe record.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct OldestAircraft {
    pub age: u64,
    pub hex: String,
    pub registration: Option<String>,
    pub typecode: Option<String>,
    pub year: u64,
}

/// One-hit wonder aircraft row.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct OneHit {
    pub callsign: Option<String>,
    pub first_seen: f64,
    pub hex: String,
    pub last_seen: f64,
    pub registration: Option<String>,
    pub sightings: u64,
    pub typecode: Option<String>,
}

/// Rarest type row.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct RarestType {
    pub caught: u64,
    pub designator: String,
    pub first_seen: Option<f64>,
    pub name: Option<String>,
    pub registered: Option<u64>,
}

/// Most common callsign row.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TopCallsign {
    pub airframes: u64,
    pub callsign: Option<String>,
    pub sightings: u64,
}

/// `/api/records` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Records {
    pub fleet: u64,
    pub visits_total: u64,
    pub headline: Vec<RecordHeadline>,
    pub longest_visits: Vec<LongestVisit>,
    pub oldest: Vec<OldestAircraft>,
    pub one_hit_count: u64,
    pub one_hits: Vec<OneHit>,
    pub rarest_types: Vec<RarestType>,
    pub top_callsigns: Vec<TopCallsign>,
}

/// Row in the missed/unique coverage tables.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CoverageRow {
    pub alt_ft: Option<f64>,
    pub dir_deg: Option<f64>,
    pub dst_nm: Option<f64>,
    pub flight: Option<String>,
    pub gs_kts: Option<f64>,
    pub hex: String,
    pub last_seen_local: Option<f64>,
    pub local: bool,
    pub mlat_pos: bool,
    pub registration: Option<String>,
    pub seen: f64,
    pub typecode: Option<String>,
}

/// `/api/coverage` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Coverage {
    pub age_secs: f64,
    pub error: Option<String>,
    pub fetched_at: Option<f64>,
    pub local_count: u64,
    pub missed: u64,
    pub missed_rows: Vec<CoverageRow>,
    pub network_count: u64,
    pub ok: bool,
    pub overlap: u64,
    pub radius_nm: f64,
    pub stale: bool,
    pub unique: u64,
    pub unique_rows: Vec<CoverageRow>,
}

/// Polar chart point generated by the server.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PolarPoint {
    pub bearing_deg: f64,
    pub label: Option<String>,
    pub range_nm: f64,
    pub x: f64,
    pub y: f64,
}

/// Concentric polar ring.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PolarRing {
    pub r: f64,
    pub range_nm: f64,
}

/// `/api/polar` response. Numeric points/rings are used for native drawing;
/// the SVG path strings are retained only for contract compatibility.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Polar {
    pub center: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub max_nm: f64,
    pub first_day: Option<String>,
    pub recent_days: u64,
    pub points: Vec<PolarPoint>,
    pub recent_points: Vec<PolarPoint>,
    pub rings: Vec<PolarRing>,
    pub path: Option<String>,
    pub recent_path: Option<String>,
}

/// Aircraft type summary shown by `/api/types` and `/api/type/:code`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AircraftType {
    pub category: Option<String>,
    pub caught: u64,
    pub designator: String,
    pub engine_count: Option<String>,
    pub engine_type: Option<String>,
    pub first_flight: Option<String>,
    pub first_seen: Option<f64>,
    pub last_seen: Option<f64>,
    pub manufacturer: Option<String>,
    pub max_alt_ft: Option<f64>,
    pub max_gs_kts: Option<f64>,
    pub max_range_nm: Option<f64>,
    pub model: Option<String>,
    pub registered: Option<u64>,
    pub sightings: Option<u64>,
    pub total_produced: Option<String>,
    pub wiki_extract: Option<String>,
    pub wiki_image: Option<String>,
    pub wiki_title: Option<String>,
    pub wiki_url: Option<String>,
    pub wingspan_m: Option<String>,
    pub wtc: Option<String>,
}

/// Callsign history entry on an aircraft profile.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CallsignHistory {
    pub callsign: Option<String>,
    pub first_seen: Option<f64>,
    pub last_seen: Option<f64>,
    pub sightings: u64,
}

/// Registration/type enrichment for an aircraft profile.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Enrichment {
    pub built: Option<String>,
    pub categorydescription: Option<String>,
    pub description: Option<String>,
    pub engines: Option<String>,
    pub firstflightdate: Option<String>,
    pub icaoaircrafttype: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub network: bool,
    pub notes: Option<String>,
    pub operator: Option<String>,
    pub operatorcallsign: Option<String>,
    pub owner: Option<String>,
    pub registered: Option<String>,
    pub registration: Option<String>,
    pub reguntil: Option<String>,
    pub serialnumber: Option<String>,
    pub status: Option<String>,
    pub typecode: Option<String>,
}

/// Route lookup for an aircraft profile.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Route {
    pub airline: Option<String>,
    pub callsign: Option<String>,
    pub dest_iata: Option<String>,
    pub dest_icao: Option<String>,
    pub dest_name: Option<String>,
    pub fetched_at: Option<f64>,
    pub origin_iata: Option<String>,
    pub origin_icao: Option<String>,
    pub origin_name: Option<String>,
}

/// Per-aircraft hearing schedule.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Schedule {
    pub current_streak: u64,
    pub days_heard: u64,
    pub first_day: Option<String>,
    pub hours: Vec<HourCount>,
    pub last_day: Option<String>,
    pub longest_streak: u64,
    pub max_count: u64,
    pub typical_hour: Option<u32>,
}

/// Visit segment on an aircraft profile.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Visit {
    pub end_ts: Option<f64>,
    pub polls: u64,
    pub start_ts: f64,
}

/// `/api/aircraft/:hex` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AircraftProfile {
    pub aircraft: Aircraft,
    pub callsigns: Vec<CallsignHistory>,
    pub enrichment: Option<Enrichment>,
    pub route: Option<Route>,
    pub schedule: Schedule,
    pub visits: Vec<Visit>,
}

/// Type airframe row.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TypeAirframe {
    pub country: Option<String>,
    pub first_seen: Option<f64>,
    pub hex: String,
    pub last_seen: Option<f64>,
    pub max_alt_ft: Option<f64>,
    pub max_gs_kts: Option<f64>,
    pub max_range_nm: Option<f64>,
    pub operator: Option<String>,
    pub owner: Option<String>,
    pub registration: Option<String>,
    pub sightings: u64,
}

/// Operator count row for a type.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TypeOperator {
    pub count: u64,
    pub name: Option<String>,
}

/// `/api/type/:code` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TypeProfile {
    #[serde(rename = "type")]
    pub aircraft_type: AircraftType,
    pub airframes: Vec<TypeAirframe>,
    pub operators: Vec<TypeOperator>,
}

/// Country fleet summary row.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CountryRow {
    pub best_range_nm: Option<f64>,
    pub code: Option<String>,
    pub count: u64,
    pub last_seen: Option<f64>,
    pub name: Option<String>,
    pub share: f64,
    pub types: u64,
}

/// tar1090 altitude: feet, surface `"ground"`, or unknown/missing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Altitude {
    Feet(f64),
    Ground,
    #[default]
    Unknown,
}

impl<'de> Deserialize<'de> for Altitude {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct AltitudeVisitor;

        impl<'de> Visitor<'de> for AltitudeVisitor {
            type Value = Altitude;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("altitude in feet, \"ground\", or null")
            }

            fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E> {
                Ok(Altitude::Feet(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
                Ok(Altitude::Feet(value as f64))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
                Ok(Altitude::Feet(value as f64))
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if value.eq_ignore_ascii_case("ground") {
                    Ok(Altitude::Ground)
                } else {
                    Ok(Altitude::Unknown)
                }
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(Altitude::Unknown)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(Altitude::Unknown)
            }
        }

        deserializer.deserialize_any(AltitudeVisitor)
    }
}

/// One aircraft in tar1090 `/data/aircraft.json`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TarAircraft {
    pub alert: Option<u32>,
    pub alt_baro: Altitude,
    pub alt_geom: Option<f64>,
    pub baro_rate: Option<f64>,
    pub calc_track: Option<f64>,
    pub category: Option<String>,
    pub emergency: Option<String>,
    pub flight: Option<String>,
    pub geom_rate: Option<f64>,
    pub gs: Option<f64>,
    pub gva: Option<u32>,
    pub hex: String,
    pub ias: Option<f64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub mach: Option<f64>,
    pub mag_heading: Option<f64>,
    pub messages: Option<u64>,
    pub mlat: Option<Vec<String>>,
    pub nac_p: Option<u32>,
    pub nac_v: Option<u32>,
    pub nav_altitude_fms: Option<f64>,
    pub nav_altitude_mcp: Option<f64>,
    pub nav_heading: Option<f64>,
    pub nav_modes: Option<Vec<String>>,
    pub nav_qnh: Option<f64>,
    pub nic: Option<u32>,
    pub nic_baro: Option<u32>,
    pub r: Option<String>,
    pub r_dir: Option<f64>,
    pub r_dst: Option<f64>,
    pub rc: Option<u32>,
    pub roll: Option<f64>,
    pub rssi: Option<f64>,
    pub sda: Option<u32>,
    pub seen: Option<f64>,
    pub seen_pos: Option<f64>,
    pub sil: Option<u32>,
    pub sil_type: Option<String>,
    pub spi: Option<u32>,
    pub squawk: Option<String>,
    pub t: Option<String>,
    pub tas: Option<f64>,
    pub tisb: Option<Vec<String>>,
    pub track: Option<f64>,
    pub track_rate: Option<f64>,
    pub true_heading: Option<f64>,
    #[serde(rename = "type")]
    pub message_type: Option<String>,
    pub version: Option<u32>,
    pub wd: Option<f64>,
    pub ws: Option<f64>,
}

impl TarAircraft {
    /// Trimmed callsign, or `None` when missing/blank.
    pub fn callsign(&self) -> Option<&str> {
        self.flight
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Position when both latitude and longitude are present.
    pub fn position(&self) -> Option<(f64, f64)> {
        self.lat.zip(self.lon)
    }

    /// Altitude in feet, excluding ground and unknown values.
    pub fn altitude_feet(&self) -> Option<f64> {
        match self.alt_baro {
            Altitude::Feet(value) => Some(value),
            Altitude::Ground | Altitude::Unknown => None,
        }
    }

    /// True when tar1090 reports the aircraft on the ground.
    pub fn is_ground(&self) -> bool {
        self.alt_baro == Altitude::Ground
    }
}

/// tar1090 `/data/aircraft.json` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TarAircraftResponse {
    pub aircraft: Vec<TarAircraft>,
    pub messages: u64,
    pub now: f64,
}

/// Remote receiver counters inside a tar1090 statistics window.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TarRemote {
    pub accepted: Vec<u64>,
    pub bad: u64,
    pub basestation: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub modeac: u64,
    pub modes: u64,
    pub unknown_icao: u64,
}

/// CPR decoding counters inside a tar1090 statistics window.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TarCpr {
    pub airborne: u64,
    pub filtered: u64,
    pub global_bad: u64,
    pub global_ok: u64,
    pub global_range: u64,
    pub global_skipped: u64,
    pub global_speed: u64,
    pub local_aircraft_relative: u64,
    pub local_ok: u64,
    pub local_range: u64,
    pub local_receiver_relative: u64,
    pub local_skipped: u64,
    pub local_speed: u64,
    pub surface: u64,
}

/// CPU timing counters inside a tar1090 statistics window.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TarCpu {
    pub aircraft_json: u64,
    pub api_update: u64,
    pub api_workers: u64,
    pub background: u64,
    #[serde(rename = "binCraft")]
    pub bin_craft: u64,
    pub demod: u64,
    pub globe_json: u64,
    pub heatmap_and_state: u64,
    pub reader: u64,
    pub remove_stale: u64,
    pub trace_json: u64,
}

/// Track counters inside a tar1090 statistics window.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TarTracks {
    pub all: u64,
    pub single_message: u64,
}

/// One time window in tar1090 `/data/stats.json`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TarWindow {
    pub altitude_suppressed: u64,
    pub cpu: TarCpu,
    pub cpr: TarCpr,
    pub end: f64,
    pub max_distance: u64,
    pub messages: u64,
    pub messages_valid: u64,
    pub position_count_by_type: HashMap<String, u64>,
    pub position_count_total: u64,
    pub remote: TarRemote,
    pub start: f64,
    pub tracks: TarTracks,
}

/// tar1090 `/data/stats.json` response.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TarStatsResponse {
    pub aircraft_count_by_type: HashMap<String, u64>,
    pub aircraft_with_pos: u64,
    pub aircraft_without_pos: u64,
    #[serde(rename = "last1min")]
    pub last_1min: TarWindow,
    #[serde(rename = "last5min")]
    pub last_5min: TarWindow,
    #[serde(rename = "last15min")]
    pub last_15min: TarWindow,
    pub now: f64,
    pub total: TarWindow,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_fixture_parses_with_expected_values() {
        let text = include_str!("../tests/fixtures/plane_stats/stats.json");
        let raw: serde_json::Value = serde_json::from_str(text).expect("stats JSON");
        let stats: Stats = serde_json::from_str(text).expect("stats fixture");
        assert_eq!(
            stats.total_aircraft,
            raw["total_aircraft"].as_u64().expect("total_aircraft")
        );
        assert_eq!(
            stats.heard_today,
            raw["heard_today"].as_u64().expect("heard_today")
        );
        assert_eq!(
            stats.types_seen,
            raw["types_seen"].as_u64().expect("types_seen")
        );
        assert_eq!(
            stats.countries,
            raw["countries"].as_u64().expect("countries")
        );
        assert_eq!(
            stats.new_last_7d,
            raw["new_last_7d"].as_u64().expect("new_last_7d")
        );
        assert!(stats.top_country.is_some());
        assert_eq!(
            stats.top_country.as_ref().and_then(|c| c.code.as_deref()),
            raw["top_country"]["code"].as_str()
        );
        assert!(stats.busiest_day.is_some());
        assert!(stats.max_range.is_some());
    }

    #[test]
    fn missing_fields_get_defaults_and_unknown_fields_are_ignored() {
        let text = include_str!("../tests/fixtures/edge/stats_missing_and_unknown.json");
        let stats: Stats = serde_json::from_str(text).expect("partial stats fixture");
        assert_eq!(stats.total_aircraft, 10);
        assert_eq!(stats.heard_today, 2);
        assert_eq!(stats.types_seen, 0);
        assert_eq!(stats.countries, 0);
        assert!(stats.busiest_day.is_none());
        assert!(stats.top_country.is_none());
    }

    #[test]
    fn altitude_deserializes_feet_ground_null_and_unknown_strings() {
        let feet: Altitude = serde_json::from_str("35000").expect("feet");
        assert_eq!(feet, Altitude::Feet(35000.0));
        let float: Altitude = serde_json::from_str("925.5").expect("float feet");
        assert_eq!(float, Altitude::Feet(925.5));
        let ground: Altitude = serde_json::from_str("\"ground\"").expect("ground");
        assert_eq!(ground, Altitude::Ground);
        let null: Altitude = serde_json::from_str("null").expect("null altitude");
        assert_eq!(null, Altitude::Unknown);
        let other: Altitude = serde_json::from_str("\"surface\"").expect("unknown string");
        assert_eq!(other, Altitude::Unknown);
        assert_eq!(Altitude::default(), Altitude::Unknown);
    }

    #[test]
    fn tar_aircraft_helpers_handle_missing_position_and_callsign() {
        let aircraft: TarAircraft =
            serde_json::from_str(r#"{"hex":"abc123","alt_baro":"ground","flight":"  "}"#)
                .expect("tar aircraft");
        assert!(aircraft.is_ground());
        assert_eq!(aircraft.altitude_feet(), None);
        assert_eq!(aircraft.position(), None);
        assert_eq!(aircraft.callsign(), None);
        assert_eq!(aircraft.hex, "abc123");
    }
}
