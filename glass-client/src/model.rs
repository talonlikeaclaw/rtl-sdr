//! Tolerant serde models for plane-stats responses.
//!
//! Checkpoint 2 covers `/api/stats`. Later checkpoints add the remaining
//! endpoints.

use serde::Deserialize;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_fixture_parses_with_expected_values() {
        let text = include_str!("../tests/fixtures/plane_stats/stats.json");
        let stats: Stats = serde_json::from_str(text).expect("stats fixture");
        assert_eq!(stats.total_aircraft, 2530);
        assert_eq!(stats.heard_today, 227);
        assert_eq!(stats.types_seen, 205);
        assert_eq!(stats.countries, 44);
        assert_eq!(stats.new_last_7d, 338);
        assert!(stats.top_country.is_some());
        assert_eq!(
            stats.top_country.as_ref().and_then(|c| c.code.as_deref()),
            Some("CA")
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
}
