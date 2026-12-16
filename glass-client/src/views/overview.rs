//! Overview screen: live overhead, today summary cards, feeder status, and
//! recent emergencies.

use std::time::Instant;

use rust_glass::accessibility::Role;
use rust_glass::prelude::*;

use crate::fmt;
use crate::model::{Emergency, FeedResponse, Stats, Today};
use crate::state::SharedState;
use crate::theme;
use crate::views::{components, live};

/// Draws the Overview screen inside the content panel.
pub fn draw(ui: &mut Ui, shared: &SharedState, now: Instant, tar1090_base: Option<&str>) {
    ScrollArea::new()
        .id("overview-scroll")
        .fade(8.0, 8.0)
        .show(ui, |ui| {
            components::glass_card(ui, |ui| {
                live::draw_overhead(ui, shared, now, tar1090_base, 5);
            });
            ui.space(6.0);
            summary_section(ui, shared);
            ui.space(6.0);
            feeder_card(ui, shared);
            ui.space(6.0);
            emergencies_card(ui, shared);
        });
}

fn summary_section(ui: &mut Ui, shared: &SharedState) {
    components::eyebrow(ui, "today");
    let stats_snapshot = shared.stats();
    if stats_snapshot.data.is_some() {
        if let Some(error) = &stats_snapshot.last_error {
            components::state_note(
                ui,
                "stale",
                &format!("stats fetch failed ({error}) · showing last good summary"),
                theme::SKY_BLUE,
            );
            ui.space(4.0);
        }
    }
    let Some(stats) = stats_snapshot.data else {
        if let Some(error) = &stats_snapshot.last_error {
            components::state_note(
                ui,
                "empty",
                &format!("No summary data yet · {error}"),
                theme::FAINT_SLATE,
            );
        } else {
            components::state_note(
                ui,
                "loading",
                "Waiting for the first stats poll.",
                theme::FAINT_SLATE,
            );
        }
        return;
    };

    let today_snapshot = shared.today();
    if today_snapshot.data.is_some() {
        if let Some(error) = &today_snapshot.last_error {
            components::state_note(
                ui,
                "stale",
                &format!("today fetch failed ({error}) · showing last good digest"),
                theme::SKY_BLUE,
            );
            ui.space(4.0);
        }
    }
    let today = today_snapshot.data.as_ref();
    let cards = build_cards(&stats, today);
    components::stat_grid(ui, &cards);
}

fn build_cards(stats: &Stats, today: Option<&Today>) -> Vec<components::StatCard> {
    let currently_airborne = components::StatCard {
        label: "currently airborne".into(),
        value: fmt::thousands(stats.currently_airborne),
        unit: "aircraft".into(),
        note: Some(format!(
            "24 h average {} aircraft",
            fmt::decimal(stats.avg_airborne_24h, 1)
        )),
    };

    let heard_today_note = today.map(|today| {
        format!(
            "{} unique · {} sightings",
            fmt::thousands(today.summary.unique),
            fmt::thousands(today.summary.sightings)
        )
    });
    let heard_today = components::StatCard {
        label: "heard today".into(),
        value: fmt::thousands(stats.heard_today),
        unit: "aircraft".into(),
        note: heard_today_note,
    };

    let new_today_count = today
        .map(|today| today.summary.new)
        .unwrap_or(stats.first_seen_today);
    let new_today = components::StatCard {
        label: "new today".into(),
        value: fmt::thousands(new_today_count),
        unit: "aircraft".into(),
        note: Some(format!(
            "{} new in the last 7 days",
            fmt::thousands(stats.new_last_7d)
        )),
    };

    let top_country_note = stats.top_country.as_ref().map(|country| {
        let label = country
            .name
            .clone()
            .or_else(|| country.code.clone())
            .unwrap_or_else(|| "-".to_string());
        format!(
            "top country {label} · {} aircraft",
            fmt::thousands(country.count)
        )
    });
    let countries = components::StatCard {
        label: "countries".into(),
        value: fmt::thousands(stats.countries),
        unit: "countries".into(),
        note: top_country_note,
    };

    let busiest_day = components::StatCard {
        label: "busiest day".into(),
        value: stats
            .busiest_day
            .as_ref()
            .map(|record| fmt::thousands(record.value.round().max(0.0) as u64))
            .unwrap_or_else(|| "-".to_string()),
        unit: "aircraft".into(),
        note: stats
            .busiest_day
            .as_ref()
            .and_then(|record| record.hex.clone()),
    };

    let busiest_hour_note = stats.busiest_hour.as_ref().and_then(|record| {
        let raw = record.hex.as_deref()?;
        Some(
            raw.parse::<f64>()
                .map(fmt::unix_hour_utc)
                .unwrap_or_else(|_| raw.to_string()),
        )
    });
    let busiest_hour = components::StatCard {
        label: "busiest hour".into(),
        value: stats
            .busiest_hour
            .as_ref()
            .map(|record| fmt::thousands(record.value.round().max(0.0) as u64))
            .unwrap_or_else(|| "-".to_string()),
        unit: "aircraft".into(),
        note: busiest_hour_note,
    };

    let (records_value, records_unit, records_note) = match today {
        Some(today) => (
            fmt::thousands(
                today
                    .records
                    .iter()
                    .filter(|record| record.improved)
                    .count() as u64,
            ),
            "improved".to_string(),
            Some(format!("{} records tracked today", today.records.len())),
        ),
        None => (
            "-".to_string(),
            "improved".to_string(),
            Some("waiting for /api/today".to_string()),
        ),
    };
    let records = components::StatCard {
        label: "records".into(),
        value: records_value,
        unit: records_unit,
        note: records_note,
    };

    let all_time = components::StatCard {
        label: "all-time aircraft".into(),
        value: fmt::thousands(stats.total_aircraft),
        unit: "aircraft".into(),
        note: Some(format!("{} types seen", fmt::thousands(stats.types_seen))),
    };

    vec![
        currently_airborne,
        heard_today,
        new_today,
        countries,
        busiest_day,
        busiest_hour,
        records,
        all_time,
    ]
}

fn feeder_card(ui: &mut Ui, shared: &SharedState) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "feeder");
        let snapshot = shared.feed();
        if snapshot.data.is_some() {
            if let Some(error) = &snapshot.last_error {
                components::state_note(
                    ui,
                    "stale",
                    &format!("feed fetch failed ({error}) · showing last good status"),
                    theme::SKY_BLUE,
                );
                ui.space(4.0);
            }
        }
        let Some(feed) = snapshot.data else {
            if let Some(error) = &snapshot.last_error {
                components::state_note(
                    ui,
                    "empty",
                    &format!("No feeder status yet · {error}"),
                    theme::FAINT_SLATE,
                );
            } else {
                components::state_note(
                    ui,
                    "loading",
                    "Waiting for the first feed poll.",
                    theme::FAINT_SLATE,
                );
            }
            return;
        };
        let items = feeder_items(&feed);
        components::kv_grid(ui, &items);
    });
}

fn feeder_items(feed: &FeedResponse) -> Vec<(String, String)> {
    let local_ok = feed.feed.ok && feed.feed.error.is_none();
    let local_value = if local_ok {
        format!(
            "ok · {:.1}s ago · {} aircraft",
            feed.feed.age_secs,
            fmt::thousands(feed.feed.aircraft_count)
        )
    } else {
        feed.feed
            .error
            .clone()
            .unwrap_or_else(|| "error".to_string())
    };

    let network_ok = feed.network.ok && feed.network.error.is_none();
    let network_value = if network_ok {
        format!("ok · {:.1}s ago", feed.network_age_secs)
    } else {
        feed.network
            .error
            .clone()
            .unwrap_or_else(|| "error".to_string())
    };

    let recognized_value = if feed.network.snapshot_ok {
        match feed.network.snapshot_status {
            Some(status) => format!("yes · HTTP {status}"),
            None => "yes".to_string(),
        }
    } else if let Some(error) = &feed.network.error {
        format!("no · {error}")
    } else {
        "no".to_string()
    };

    let totals = format!(
        "{} aircraft · {} beast · {} mlat",
        fmt::thousands(feed.network.totals.total_aircraft),
        fmt::thousands(feed.network.totals.beast_feeders),
        fmt::thousands(feed.network.totals.mlat_feeders)
    );

    let nearby = format!(
        "{} feeders within {:.0} nm",
        fmt::thousands(feed.network.nearby_feeders),
        feed.network.radius_nm
    );

    let local_poller = format!(
        "{:.1}s ago · {} aircraft",
        feed.local_poller_age_secs,
        fmt::thousands(feed.feed.aircraft_count)
    );

    vec![
        ("Feed client".to_string(), local_value),
        ("Network API".to_string(), network_value),
        ("Feeder recognized".to_string(), recognized_value),
        ("Network totals".to_string(), totals),
        ("Nearby feeders".to_string(), nearby),
        ("Local poller".to_string(), local_poller),
    ]
}

fn emergencies_card(ui: &mut Ui, shared: &SharedState) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "recent emergencies");
        let snapshot = shared.emergencies();
        if snapshot.data.is_some() {
            if let Some(error) = &snapshot.last_error {
                components::state_note(
                    ui,
                    "stale",
                    &format!("emergency fetch failed ({error}) · showing last good log"),
                    theme::SKY_BLUE,
                );
                ui.space(4.0);
            }
        }
        let Some(mut events) = snapshot.data else {
            if let Some(error) = &snapshot.last_error {
                components::state_note(
                    ui,
                    "empty",
                    &format!("No emergency data yet · {error}"),
                    theme::FAINT_SLATE,
                );
            } else {
                components::state_note(
                    ui,
                    "loading",
                    "Waiting for the first emergency poll.",
                    theme::FAINT_SLATE,
                );
            }
            return;
        };
        if events.is_empty() {
            components::state_note(
                ui,
                "empty",
                "No emergency squawks logged yet. 7500, 7600, and 7700 would appear here.",
                theme::FAINT_SLATE,
            );
            return;
        }
        events.sort_by(|a, b| b.ts.total_cmp(&a.ts));
        for event in events.iter().take(6) {
            draw_emergency_row(ui, event);
        }
        if events.len() > 6 {
            ui.styled_text(
                &format!("+ {} older events", events.len() - 6),
                TextStyle::new(11.0),
                theme::FAINT_SLATE,
            );
        }
    });
}

fn draw_emergency_row(ui: &mut Ui, event: &Emergency) {
    let timestamp = fmt::unix_utc(event.ts);
    let squawk = event.squawk.as_deref().unwrap_or("-");
    let emergency = event.emergency.as_deref().unwrap_or("-");
    let width = ui.available_width();
    let height = 30.0;
    let rect = ui.allocate(vec2(width, height));

    let squawk_style = TextStyle::new(12.0).weight(Weight::Semibold);
    let rest_style = TextStyle::new(11.5);
    let squawk_layout = ui.layout_text(squawk, &squawk_style);
    let rest_text = format!("· {emergency} · {} · {timestamp}", event.hex);
    let rest_layout = ui.layout_text(&rest_text, &rest_style);
    {
        let mut painter = ui.painter();
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            theme::HAIRLINE_STROKE,
        );
        let y = rect.center().y - squawk_layout.size.y * 0.5;
        painter.text(
            vec2(rect.min.x + 2.0, y),
            &squawk_layout,
            theme::EMERGENCY_AMBER,
        );
        painter.text(
            vec2(rect.min.x + 2.0 + squawk_layout.size.x + 6.0, y),
            &rest_layout,
            theme::DATA_TEXT,
        );
    }
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::ListItem, rect) {
        node.label(format!(
            "emergency event: squawk {squawk} · {emergency} · hex {} · {timestamp}",
            event.hex
        ));
    }
}
