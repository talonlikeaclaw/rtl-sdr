//! Shared number, aviation, age, and UTC formatting helpers.

use crate::model::Altitude;

/// Formats an integer with comma thousands separators.
pub fn thousands(value: u64) -> String {
    group_digits(&value.to_string())
}

fn group_digits(digits: &str) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Formats a rounded signed integer with thousands separators and optional sign.
pub fn signed_integer(value: i64, show_plus: bool) -> String {
    let sign = if value < 0 {
        "-"
    } else if show_plus && value > 0 {
        "+"
    } else {
        ""
    };
    format!("{sign}{}", group_digits(&value.unsigned_abs().to_string()))
}

/// Formats an altitude value in feet, ground, or missing.
pub fn altitude(altitude: Altitude) -> String {
    match altitude {
        Altitude::Feet(value) => format!("{} ft", thousands(value.round().max(0.0) as u64)),
        Altitude::Ground => "ground".to_string(),
        Altitude::Unknown => "-".to_string(),
    }
}

/// Formats optional altitude feet.
pub fn altitude_feet(value: Option<f64>) -> String {
    value
        .map(Altitude::Feet)
        .map(altitude)
        .unwrap_or_else(|| "-".to_string())
}

/// Formats speed in knots.
pub fn speed_kts(value: Option<f64>) -> String {
    match value {
        Some(v) => format!("{} kt", thousands(v.round().max(0.0) as u64)),
        None => "-".to_string(),
    }
}

/// Formats a climb/descent rate with explicit sign.
pub fn climb_fpm(value: Option<f64>) -> String {
    match value {
        Some(v) => {
            let rounded = v.round() as i64;
            if rounded == 0 {
                "0 ft/min".to_string()
            } else {
                format!("{} ft/min", signed_integer(rounded, true))
            }
        }
        None => "-".to_string(),
    }
}

/// Formats range in nautical miles with one decimal.
pub fn range_nm(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{:.1} nm", v),
        _ => "-".to_string(),
    }
}

/// Formats bearing in degrees.
pub fn bearing_deg(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{:.0}°", v.rem_euclid(360.0)),
        _ => "-".to_string(),
    }
}

/// Formats a last-seen age in seconds with one decimal.
pub fn age_secs_f64(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{:.1}s", v.max(0.0)),
        _ => "-".to_string(),
    }
}

/// Formats whole seconds with a suffix.
pub fn age_secs(value: u64) -> String {
    format!("{value}s")
}

/// Formats a fixed number of decimals with thousands on the integer part.
pub fn decimal(value: f64, decimals: usize) -> String {
    let text = format!("{value:.*}", decimals);
    let Some((whole, fraction)) = text.split_once('.') else {
        return text;
    };
    let (sign, whole) = match whole.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", whole),
    };
    format!("{sign}{}.{fraction}", group_digits(whole))
}

/// Formats a duration in minutes or hours/minutes, rounded to whole minutes.
pub fn duration_minutes(seconds: f64) -> String {
    let total_min = (seconds.max(0.0) / 60.0).round() as i64;
    let hours = total_min / 60;
    let minutes = total_min % 60;
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

/// Converts Unix seconds to a UTC `YYYY-MM-DD HH:MM UTC` string.
pub fn unix_utc(timestamp: f64) -> String {
    let secs = timestamp.floor() as i64;
    let days = secs.div_euclid(86_400);
    let seconds_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// Converts Unix seconds to a UTC `HH:00 UTC` hour label.
pub fn unix_hour_utc(timestamp: f64) -> String {
    let secs = timestamp.floor() as i64;
    let hour = secs.rem_euclid(86_400) / 3600;
    format!("{hour:02}:00 UTC")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_and_decimals_group_correctly() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(2_530), "2,530");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(decimal(1234.56, 2), "1,234.56");
        assert_eq!(decimal(-1234.5, 1), "-1,234.5");
    }

    #[test]
    fn aviation_values_handle_units_ground_and_missing() {
        assert_eq!(altitude(Altitude::Feet(6850.0)), "6,850 ft");
        assert_eq!(altitude(Altitude::Ground), "ground");
        assert_eq!(altitude(Altitude::Unknown), "-");
        assert_eq!(altitude_feet(None), "-");
        assert_eq!(speed_kts(Some(132.3)), "132 kt");
        assert_eq!(speed_kts(None), "-");
        assert_eq!(climb_fpm(Some(1152.0)), "+1,152 ft/min");
        assert_eq!(climb_fpm(Some(-704.0)), "-704 ft/min");
        assert_eq!(climb_fpm(Some(0.0)), "0 ft/min");
        assert_eq!(range_nm(Some(19.131)), "19.1 nm");
        assert_eq!(range_nm(None), "-");
        assert_eq!(bearing_deg(Some(-45.0)), "315°");
        assert_eq!(bearing_deg(None), "-");
        assert_eq!(age_secs_f64(Some(8.67)), "8.7s");
        assert_eq!(age_secs_f64(None), "-");
    }

    #[test]
    fn duration_formats_minutes_and_hours() {
        assert_eq!(duration_minutes(0.0), "0m");
        assert_eq!(duration_minutes(59.0), "1m");
        assert_eq!(duration_minutes(3_600.0), "1h 0m");
        assert_eq!(duration_minutes(5_400.0), "1h 30m");
        assert_eq!(duration_minutes(-5.0), "0m");
    }

    #[test]
    fn utc_formatting_is_stable() {
        assert_eq!(unix_utc(0.0), "1970-01-01 00:00 UTC");
        assert_eq!(unix_utc(1_797_371_400.0), "2026-12-15 21:50 UTC");
        assert_eq!(unix_hour_utc(1_797_116_400.0), "23:00 UTC");
    }
}
