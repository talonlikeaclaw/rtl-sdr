#![allow(dead_code)]

pub mod mock;

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub const FIXTURE_ROOT: &str = "tests/fixtures";

#[derive(Clone, Copy, Debug)]
pub enum Source {
    PlaneStats,
    Tar1090,
}

pub struct FixtureSpec {
    /// Path under `tests/fixtures/`.
    pub fixture: &'static str,
    pub source: Source,
    /// API path for fixed endpoints; `None` for dynamic detail endpoints.
    pub live_path: Option<&'static str>,
    /// Required top-level keys when the fixture is an object.
    pub required: &'static [&'static str],
    /// Required keys on the first item when the fixture is an array.
    pub item_required: &'static [&'static str],
}

const AIRCRAFT_ITEM: &[&str] = &[
    "hex",
    "country",
    "first_seen",
    "last_seen",
    "last_alt_ft",
    "last_gs_kts",
    "last_lat",
    "last_lon",
    "last_range_nm",
    "last_emergency",
    "last_squawk",
    "registration",
    "typecode",
    "sightings",
    "max_alt_ft",
    "max_gs_kts",
    "max_range_nm",
];

pub const FIXTURE_SPECS: &[FixtureSpec] = &[
    FixtureSpec {
        fixture: "plane_stats/stats.json",
        source: Source::PlaneStats,
        live_path: Some("/api/stats"),
        required: &[
            "total_aircraft",
            "types_seen",
            "countries",
            "heard_today",
            "new_last_7d",
            "first_seen",
            "first_seen_today",
            "now",
            "busiest_day",
            "busiest_hour",
            "top_country",
            "top_type",
            "top_operator",
            "top_airframe",
            "max_range",
            "highest",
            "fastest",
            "strongest",
            "currently_airborne",
            "avg_airborne_24h",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/live.json",
        source: Source::PlaneStats,
        live_path: Some("/api/live"),
        required: &[],
        item_required: AIRCRAFT_ITEM,
    },
    FixtureSpec {
        fixture: "plane_stats/today.json",
        source: Source::PlaneStats,
        live_path: Some("/api/today"),
        required: &["summary", "hours", "records", "new"],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/emergencies.json",
        source: Source::PlaneStats,
        live_path: Some("/api/emergencies"),
        required: &[],
        item_required: &["ts", "hex", "squawk", "emergency"],
    },
    FixtureSpec {
        fixture: "plane_stats/feed.json",
        source: Source::PlaneStats,
        live_path: Some("/api/feed"),
        required: &[
            "feed",
            "network",
            "local_poller_age_secs",
            "network_age_secs",
            "snapshot_age_secs",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/activity.json",
        source: Source::PlaneStats,
        live_path: Some("/api/activity"),
        required: &[
            "heatmap", "growth", "coverage", "range", "messages", "unique",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/records.json",
        source: Source::PlaneStats,
        live_path: Some("/api/records"),
        required: &[
            "fleet",
            "visits_total",
            "headline",
            "longest_visits",
            "oldest",
            "one_hit_count",
            "one_hits",
            "rarest_types",
            "top_callsigns",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/coverage.json",
        source: Source::PlaneStats,
        live_path: Some("/api/coverage"),
        required: &[
            "age_secs",
            "error",
            "fetched_at",
            "local_count",
            "network_count",
            "overlap",
            "missed",
            "missed_rows",
            "unique",
            "unique_rows",
            "ok",
            "radius_nm",
            "stale",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/polar.json",
        source: Source::PlaneStats,
        live_path: Some("/api/polar"),
        required: &[
            "center",
            "width",
            "height",
            "radius",
            "max_nm",
            "first_day",
            "recent_days",
            "points",
            "recent_points",
            "rings",
            "path",
            "recent_path",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/types.json",
        source: Source::PlaneStats,
        live_path: Some("/api/types"),
        required: &[],
        item_required: &[
            "designator",
            "category",
            "manufacturer",
            "model",
            "engine_type",
            "engine_count",
            "wtc",
            "caught",
            "sightings",
            "first_seen",
            "last_seen",
            "wiki_title",
            "wiki_extract",
            "wiki_url",
        ],
    },
    FixtureSpec {
        fixture: "plane_stats/countries.json",
        source: Source::PlaneStats,
        live_path: Some("/api/countries"),
        required: &[],
        item_required: &[
            "code",
            "name",
            "count",
            "share",
            "types",
            "best_range_nm",
            "last_seen",
        ],
    },
    FixtureSpec {
        fixture: "plane_stats/aircraft.json",
        source: Source::PlaneStats,
        live_path: Some("/api/aircraft"),
        required: &[],
        item_required: AIRCRAFT_ITEM,
    },
    FixtureSpec {
        fixture: "plane_stats/aircraft_hex.json",
        source: Source::PlaneStats,
        live_path: None,
        required: &[
            "aircraft",
            "callsigns",
            "enrichment",
            "route",
            "schedule",
            "visits",
        ],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "plane_stats/type_code.json",
        source: Source::PlaneStats,
        live_path: None,
        required: &["type", "airframes", "operators"],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "tar1090/aircraft.json",
        source: Source::Tar1090,
        live_path: Some("/data/aircraft.json"),
        required: &["now", "messages", "aircraft"],
        item_required: &[],
    },
    FixtureSpec {
        fixture: "tar1090/stats.json",
        source: Source::Tar1090,
        live_path: Some("/data/stats.json"),
        required: &[
            "now",
            "total",
            "aircraft_with_pos",
            "aircraft_without_pos",
            "aircraft_count_by_type",
            "last1min",
            "last5min",
            "last15min",
        ],
        item_required: &[],
    },
];

pub fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURE_ROOT)
        .join(rel)
}

pub fn load_fixture(rel: &str) -> Value {
    let path = fixture_path(rel);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read fixture {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse fixture {}: {e}", path.display()))
}

/// Sample aircraft hex from the aircraft detail fixture.
pub fn sample_profile_hex() -> String {
    load_fixture("plane_stats/aircraft_hex.json")["aircraft"]["hex"]
        .as_str()
        .expect("aircraft_hex fixture has aircraft.hex")
        .to_string()
}

/// Sample type designator from the type detail fixture.
pub fn sample_type_code() -> String {
    load_fixture("plane_stats/type_code.json")["type"]["designator"]
        .as_str()
        .expect("type_code fixture has type.designator")
        .to_string()
}

/// Mock HTTP routes serving every fixture endpoint used by the poller.
pub fn fixture_routes() -> Vec<(String, mock::MockResponse)> {
    let response = |rel: &str| mock::MockResponse::json(&load_fixture(rel));
    let mut routes = vec![
        ("/api/stats".to_string(), response("plane_stats/stats.json")),
        ("/api/live".to_string(), response("plane_stats/live.json")),
        ("/api/feed".to_string(), response("plane_stats/feed.json")),
        ("/api/today".to_string(), response("plane_stats/today.json")),
        (
            "/api/emergencies".to_string(),
            response("plane_stats/emergencies.json"),
        ),
        (
            "/api/activity".to_string(),
            response("plane_stats/activity.json"),
        ),
        (
            "/api/records".to_string(),
            response("plane_stats/records.json"),
        ),
        (
            "/api/coverage".to_string(),
            response("plane_stats/coverage.json"),
        ),
        ("/api/polar".to_string(), response("plane_stats/polar.json")),
        ("/api/types".to_string(), response("plane_stats/types.json")),
        (
            "/api/countries".to_string(),
            response("plane_stats/countries.json"),
        ),
        (
            "/api/aircraft".to_string(),
            response("plane_stats/aircraft.json"),
        ),
        (
            "/data/aircraft.json".to_string(),
            response("tar1090/aircraft.json"),
        ),
    ];
    routes.push((
        format!("/api/aircraft/{}", sample_profile_hex()),
        response("plane_stats/aircraft_hex.json"),
    ));
    routes.push((
        format!("/api/type/{}", sample_type_code()),
        response("plane_stats/type_code.json"),
    ));
    routes
}

pub fn require_keys(value: &Value, keys: &[&str], context: &str) {
    let obj = value
        .as_object()
        .unwrap_or_else(|| panic!("{context}: expected JSON object, got {value}"));
    let missing: Vec<&str> = keys
        .iter()
        .copied()
        .filter(|k| !obj.contains_key(*k))
        .collect();
    assert!(missing.is_empty(), "{context}: missing keys {missing:?}");
}

pub fn require_first_item_keys(value: &Value, keys: &[&str], context: &str) {
    if keys.is_empty() {
        return;
    }
    let items = value
        .as_array()
        .unwrap_or_else(|| panic!("{context}: expected JSON array, got {value}"));
    if let Some(first) = items.first() {
        require_keys(first, keys, &format!("{context}[0]"));
    }
}

/// Keys present in a fixture response that disappeared from the live response.
///
/// Object responses are compared recursively. For arrays of objects, keys
/// present in every fixture item are checked against the keys present in every
/// live item, which avoids false drift when optional fields vary by row.
/// Additive schema changes are allowed.
pub fn removed_keys(fixture: &Value, live: &Value, context: &str) -> Vec<String> {
    fn common_object_keys(items: &[Value]) -> Option<HashSet<String>> {
        if items.is_empty() {
            return None;
        }
        let first_keys: HashSet<String> = items.first()?.as_object()?.keys().cloned().collect();
        for item in &items[1..] {
            let object = item.as_object()?;
            let keys: HashSet<String> = object.keys().cloned().collect();
            if keys != first_keys {
                // Heterogeneous rows (for example tar1090 aircraft carry
                // different optional fields) have no stable item schema.
                return None;
            }
        }
        Some(first_keys)
    }

    fn diff_value(fixture: &Value, live: &Value, path: &str, out: &mut Vec<String>) {
        match (fixture, live) {
            (Value::Object(fixture_obj), Value::Object(live_obj)) => {
                for (key, fixture_value) in fixture_obj {
                    let child_path = format!("{path}.{key}");
                    match live_obj.get(key) {
                        None => out.push(child_path),
                        Some(live_value) => diff_value(fixture_value, live_value, &child_path, out),
                    }
                }
            }
            (Value::Array(fixture_items), Value::Array(live_items)) => {
                let (Some(fixture_keys), Some(live_keys)) = (
                    common_object_keys(fixture_items),
                    common_object_keys(live_items),
                ) else {
                    return;
                };
                for key in fixture_keys {
                    if !live_keys.contains(&key) {
                        out.push(format!("{path}[].{key}"));
                    }
                }
            }
            _ => {}
        }
    }

    let mut removed = Vec::new();
    diff_value(fixture, live, context, &mut removed);
    removed.sort();
    removed.dedup();
    removed
}

pub fn save_png(name: &str, width: u32, height: u32, rgba: &[u8]) -> PathBuf {
    let base = std::env::var_os("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target"));
    let dir = base.join("glass-e2e");
    fs::create_dir_all(&dir).expect("create artifact dir");
    let path = dir.join(format!("{name}.png"));

    let file = File::create(&path).expect("create PNG artifact");
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("write PNG header");
    writer.write_image_data(rgba).expect("write PNG data");
    path
}
