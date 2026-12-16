//! Aircraft profile view opened from a Fleet row.

use std::time::Instant;

use rust_glass::accessibility::Role;
use rust_glass::context::{Cursor, HostCommand};
use rust_glass::prelude::*;

use crate::fmt;
use crate::model::{
    Aircraft, AircraftProfile, CallsignHistory, Enrichment, Route, Schedule, Visit,
};
use crate::state::SharedState;
use crate::theme;
use crate::views::fleet::FleetState;
use crate::views::{components, live, ScreenAction};

/// Scroll-area id for the profile so a new selection starts at the top.
pub const PROFILE_SCROLL_ID: &str = "fleet-profile-scroll";

/// Draws the profile for the selected hex and returns any navigation action.
pub fn draw(
    ui: &mut Ui,
    shared: &SharedState,
    _now: Instant,
    tar1090_base: Option<&str>,
    state: &mut FleetState,
    hex: &str,
) -> Option<ScreenAction> {
    let mut action = None;
    ScrollArea::new()
        .id(PROFILE_SCROLL_ID)
        .fade(8.0, 8.0)
        .show(ui, |ui| {
            action = draw_content(ui, shared, tar1090_base, state, hex);
        });
    action
}

fn draw_content(
    ui: &mut Ui,
    shared: &SharedState,
    tar1090_base: Option<&str>,
    state: &mut FleetState,
    hex: &str,
) -> Option<ScreenAction> {
    let old_spacing = ui.spacing;
    ui.spacing = 8.0;
    let back = ui.add(Button::new("Back to fleet").small());
    if back.clicked {
        state.profile_hex = None;
        state.shown_profile_hex = None;
        ui.ctx.request_repaint();
        ui.spacing = old_spacing;
        return None;
    }
    ui.space(2.5);

    let key = hex.trim().to_ascii_lowercase();
    let Some(snapshot) = shared.aircraft_profile_for(&key) else {
        components::state_note(
            ui,
            "loading",
            "Waiting for the profile fetch.",
            theme::FAINT_SLATE,
        );
        ui.spacing = old_spacing;
        return None;
    };
    if let Some(error) = &snapshot.last_error {
        if snapshot.data.is_some() {
            components::state_note(
                ui,
                "stale",
                &format!("profile fetch failed ({error}) · showing last good profile"),
                theme::SKY_BLUE,
            );
            ui.space(4.0);
        } else {
            components::state_note(
                ui,
                "empty",
                &format!("No profile data yet · {error}"),
                theme::FAINT_SLATE,
            );
            ui.spacing = old_spacing;
            return None;
        }
    }
    let Some(profile) = snapshot.data.as_ref() else {
        components::state_note(
            ui,
            "loading",
            "Waiting for the profile fetch.",
            theme::FAINT_SLATE,
        );
        ui.spacing = old_spacing;
        return None;
    };

    let type_code = profile_type_code(profile);
    let action = profile_header(ui, profile, tar1090_base, type_code.as_deref());
    ui.space(4.0);
    latest_state_section(ui, profile);
    ui.space(4.0);
    identity_section(ui, profile, &key, tar1090_base);
    ui.space(4.0);
    records_section(ui, &profile.aircraft);
    ui.space(4.0);
    observed_section(ui, &profile.aircraft);
    ui.space(4.0);
    callsigns_section(ui, &profile.callsigns);
    ui.space(4.0);
    schedule_section(ui, &profile.schedule);
    ui.space(4.0);
    visits_section(ui, &profile.visits);
    ui.spacing = old_spacing;
    action
}

fn profile_header(
    ui: &mut Ui,
    profile: &AircraftProfile,
    tar1090_base: Option<&str>,
    type_code: Option<&str>,
) -> Option<ScreenAction> {
    let mut action = None;
    components::glass_card(ui, |ui| {
        let enrichment = profile.enrichment.as_ref();
        let registration = profile
            .aircraft
            .registration
            .as_deref()
            .or_else(|| enrichment.and_then(|e| e.registration.as_deref()))
            .filter(|value| !value.trim().is_empty());
        let title = match registration {
            Some(registration) => format!("{} · {}", profile.aircraft.hex, registration),
            None => profile.aircraft.hex.clone(),
        };
        ui.heading(&title);
        let model = enrichment
            .and_then(|e| e.model.as_deref().or(e.description.as_deref()))
            .filter(|value| !value.trim().is_empty());
        let manufacturer = enrichment
            .and_then(|e| e.manufacturer.as_deref())
            .filter(|value| !value.trim().is_empty());
        let tagline = match (model, manufacturer) {
            (Some(model), Some(manufacturer)) => {
                format!("{model} · {manufacturer} · Aircraft profile")
            }
            (Some(model), None) => format!("{model} · Aircraft profile"),
            (None, Some(manufacturer)) => format!("{manufacturer} · Aircraft profile"),
            (None, None) => "Aircraft profile".to_string(),
        };
        ui.styled_text(
            &tagline,
            TextStyle::new(11.5).weight(Weight::Medium),
            theme::MUTED_SLATE,
        );
        let mut links_row = false;
        ui.horizontal(|ui| {
            let old = ui.spacing;
            ui.spacing = 8.0;
            if let Some(base) = tar1090_base {
                if let Some(url) = live::tar1090_url(base, &profile.aircraft.hex) {
                    links_row = true;
                    if action_link(ui, "Show on map").clicked {
                        ui.ctx.host_commands.push(HostCommand::OpenUrl(url));
                    }
                }
                if let Some(url) = tar1090_trace_url(base, &profile.aircraft.hex) {
                    links_row = true;
                    if action_link(ui, "Show trace").clicked {
                        ui.ctx.host_commands.push(HostCommand::OpenUrl(url));
                    }
                }
            }
            if let Some(code) = type_code {
                links_row = true;
                if action_link(ui, &format!("Type {code}")).clicked {
                    action = Some(ScreenAction::OpenTypeProfile(code.to_string()));
                }
            }
            ui.spacing = old;
        });
        if !links_row {
            ui.styled_text(
                "No map or type links available.",
                TextStyle::new(11.0),
                theme::FAINT_SLATE,
            );
        }
    });
    action
}

fn action_link(ui: &mut Ui, label: &str) -> Response {
    let style = TextStyle::new(11.5).weight(Weight::Semibold);
    let text = ui.layout_text(label, &style);
    let response = ui.allocate_response(vec2(text.size.x + 16.0, 24.0), Sense::Click);
    ui.ctx.focusable(response.id);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    {
        let mut painter = ui.painter();
        if response.hovered {
            painter.fill(response.rect, Corner::Radius(8.0), Color::white(0.06));
        }
        painter.text_centered(response.rect, &text, theme::SKY_BLUE, 1.0);
    }
    if let Some(node) = ui.access(response.id, Role::Link, response.rect) {
        node.label(label);
    }
    ui.focus_ring(response.id, response.rect, Corner::Radius(8.0));
    response
}

fn latest_state_section(ui: &mut Ui, profile: &AircraftProfile) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "latest state");
        let aircraft = &profile.aircraft;
        ui.styled_text(
            &format!("Last heard {}", fmt::unix_utc(aircraft.last_seen)),
            TextStyle::new(11.5).weight(Weight::Medium),
            theme::DATA_TEXT,
        );
        let cards = vec![
            components::StatCard {
                label: "altitude".into(),
                value: opt_number(aircraft.last_alt_ft, 0),
                unit: "ft".into(),
                note: aircraft
                    .last_baro_rate
                    .map(|v| format!("climb {}", fmt::climb_fpm(Some(v)))),
            },
            components::StatCard {
                label: "speed".into(),
                value: opt_number(aircraft.last_gs_kts, 0),
                unit: "kt".into(),
                note: aircraft
                    .max_gs_kts
                    .map(|v| format!("max {} kt", fmt::thousands(v.round() as u64)))
                    .or_else(|| Some("no speed yet".into())),
            },
            components::StatCard {
                label: "range".into(),
                value: opt_number(aircraft.last_range_nm, 1),
                unit: "nm".into(),
                note: aircraft
                    .max_range_nm
                    .map(|v| format!("max {} nm", fmt::decimal(v, 1)))
                    .or_else(|| Some("no range yet".into())),
            },
            components::StatCard {
                label: "polls seen".into(),
                value: fmt::thousands(aircraft.sightings),
                unit: "polls".into(),
                note: Some(format!(
                    "{} visit{}",
                    fmt::thousands(profile.visits.len() as u64),
                    if profile.visits.len() == 1 { "" } else { "s" }
                )),
            },
        ];
        components::stat_grid(ui, &cards);
    });
}

fn identity_section(ui: &mut Ui, profile: &AircraftProfile, hex: &str, tar1090_base: Option<&str>) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "identity");
        let enrichment = profile.enrichment.as_ref();
        let has_enrichment = enrichment.is_some_and(|value| value != &Enrichment::default());
        if profile.aircraft.registration.is_none() && !has_enrichment {
            components::state_note(
                ui,
                "empty",
                "No registration data. This hex is not in the OpenSky database — the ledger still has every time the receiver heard it.",
                theme::FAINT_SLATE,
            );
            return;
        }
        let items = identity_items(profile, hex, tar1090_base);
        components::kv_grid(ui, &items);
    });
}

fn identity_items(
    profile: &AircraftProfile,
    hex: &str,
    tar1090_base: Option<&str>,
) -> Vec<(String, String)> {
    let empty = Enrichment::default();
    let enrichment = profile.enrichment.as_ref().unwrap_or(&empty);
    let mut items = Vec::new();
    items.push((
        "Country".into(),
        opt_string(profile.aircraft.country.as_ref()),
    ));
    items.push((
        "Registration".into(),
        opt_string(
            profile
                .aircraft
                .registration
                .as_ref()
                .or(enrichment.registration.as_ref()),
        ),
    ));
    let model = opt_string(enrichment.model.as_ref());
    let type_code = enrichment
        .typecode
        .as_deref()
        .or(profile.aircraft.typecode.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let model_value = match type_code {
        Some(code) => format!("{model} ({code})"),
        None => model,
    };
    items.push(("Model".into(), model_value));
    if enrichment.description.is_some() {
        items.push((
            "Description".into(),
            opt_string(enrichment.description.as_ref()),
        ));
    }
    items.push((
        "Manufacturer".into(),
        opt_string(enrichment.manufacturer.as_ref()),
    ));
    items.push(("Owner".into(), opt_string(enrichment.owner.as_ref())));
    items.push(("Operator".into(), opt_string(enrichment.operator.as_ref())));
    items.push((
        "Operator callsign".into(),
        opt_string(enrichment.operatorcallsign.as_ref()),
    ));
    if let Some(route) = &profile.route {
        if route_has_data(route) {
            items.push(("Route".into(), route_summary(route)));
        }
    }
    if enrichment.serialnumber.is_some() {
        items.push((
            "Serial number".into(),
            opt_string(enrichment.serialnumber.as_ref()),
        ));
    }
    if enrichment.icaoaircrafttype.is_some() {
        items.push((
            "ICAO type".into(),
            opt_string(enrichment.icaoaircrafttype.as_ref()),
        ));
    }
    if enrichment.engines.is_some() {
        items.push(("Engines".into(), opt_string(enrichment.engines.as_ref())));
    }
    if enrichment.built.is_some() {
        items.push(("Built".into(), opt_string(enrichment.built.as_ref())));
    }
    if enrichment.firstflightdate.is_some() {
        items.push((
            "First flight".into(),
            opt_string(enrichment.firstflightdate.as_ref()),
        ));
    }
    if enrichment.registered.is_some() {
        items.push((
            "Registered".into(),
            opt_string(enrichment.registered.as_ref()),
        ));
    }
    if enrichment.reguntil.is_some() {
        items.push((
            "Registration valid until".into(),
            opt_string(enrichment.reguntil.as_ref()),
        ));
    }
    if enrichment.status.is_some() {
        items.push(("Status".into(), opt_string(enrichment.status.as_ref())));
    }
    if enrichment.categorydescription.is_some() {
        items.push((
            "Category".into(),
            opt_string(enrichment.categorydescription.as_ref()),
        ));
    }
    if enrichment.notes.is_some() {
        items.push(("Notes".into(), opt_string(enrichment.notes.as_ref())));
    }
    items.push(("Hex".into(), hex.to_string()));
    items.push((
        "Tar1090".into(),
        tar1090_base
            .and_then(|base| live::tar1090_url(base, hex))
            .unwrap_or_else(|| "-".to_string()),
    ));
    items
}

fn records_section(ui: &mut Ui, aircraft: &Aircraft) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "records");
        let items = vec![
            ("First seen".to_string(), fmt::unix_utc(aircraft.first_seen)),
            ("Last seen".to_string(), fmt::unix_utc(aircraft.last_seen)),
            ("Polls seen".to_string(), fmt::thousands(aircraft.sightings)),
            (
                "Max altitude (ft)".to_string(),
                max_alt_value(aircraft.max_alt_ft),
            ),
            (
                "Max speed (kt)".to_string(),
                max_speed_value(aircraft.max_gs_kts),
            ),
            (
                "Max range (nm)".to_string(),
                opt_number(aircraft.max_range_nm, 1),
            ),
            (
                "Strongest signal (dBFS)".to_string(),
                aircraft
                    .max_rssi_dbfs
                    .map(|value| format!("{value:.1}"))
                    .unwrap_or_else(|| "-".to_string()),
            ),
            (
                "Max climb (ft/min)".to_string(),
                fmt::climb_fpm(aircraft.max_baro_rate),
            ),
            (
                "Max descent (ft/min)".to_string(),
                aircraft
                    .min_baro_rate
                    .map(|value| {
                        format!(
                            "{} ft/min",
                            fmt::thousands((-value).max(0.0).round() as u64)
                        )
                    })
                    .unwrap_or_else(|| "-".to_string()),
            ),
        ];
        components::kv_grid(ui, &items);
    });
}

fn observed_section(ui: &mut Ui, aircraft: &Aircraft) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "last observed");
        let position = match (aircraft.last_lat, aircraft.last_lon) {
            (Some(lat), Some(lon)) => format!("{lat:.4}, {lon:.4}"),
            _ => "-".to_string(),
        };
        let track = aircraft
            .last_track
            .map(|value| format!("{value:.0}°"))
            .unwrap_or_else(|| "-".to_string());
        let selected_alt = aircraft
            .last_nav_alt_ft
            .map(|value| format!("{} ft", fmt::thousands(value.round() as u64)))
            .unwrap_or_else(|| "-".to_string());
        let selected_hdg = aircraft
            .last_nav_heading
            .map(|value| format!("{value:.0}°"))
            .unwrap_or_else(|| "-".to_string());
        let emergency = match aircraft.last_emergency.as_deref() {
            None | Some("") | Some("none") => "-".to_string(),
            Some(value) => value.to_string(),
        };
        let last_message = aircraft
            .last_msg_age
            .map(|age| format!("{age:.0} s ago"))
            .unwrap_or_else(|| fmt::unix_utc(aircraft.last_seen));
        let items = vec![
            ("Last message".to_string(), last_message),
            ("Position".to_string(), position),
            ("Track".to_string(), track),
            ("Selected altitude (ft)".to_string(), selected_alt),
            ("Selected heading".to_string(), selected_hdg),
            ("Emergency".to_string(), emergency),
        ];
        components::kv_grid(ui, &items);
    });
}

fn callsigns_section(ui: &mut Ui, callsigns: &[CallsignHistory]) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "callsigns");
        if callsigns.is_empty() {
            components::state_note(
                ui,
                "empty",
                "No callsigns recorded yet. The poller keeps the last one it heard per visit.",
                theme::FAINT_SLATE,
            );
            return;
        }
        draw_callsigns(ui, callsigns);
    });
}

fn schedule_section(ui: &mut Ui, schedule: &Schedule) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "schedule");
        if schedule.days_heard == 0 {
            components::state_note(
                ui,
                "empty",
                "No visits yet. The schedule fills in once this aircraft has been logged.",
                theme::FAINT_SLATE,
            );
            return;
        }
        draw_schedule_bars(ui, schedule);
        ui.space(4.0);
        let items = vec![
            (
                "Days heard".to_string(),
                fmt::thousands(schedule.days_heard),
            ),
            (
                "Current streak".to_string(),
                format!(
                    "{} day{}",
                    schedule.current_streak,
                    if schedule.current_streak == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            ),
            (
                "Longest streak".to_string(),
                format!(
                    "{} day{}",
                    schedule.longest_streak,
                    if schedule.longest_streak == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            ),
            (
                "Usual hour".to_string(),
                schedule
                    .typical_hour
                    .map(|hour| format!("{hour:02}:00"))
                    .unwrap_or_else(|| "-".to_string()),
            ),
            (
                "First day".to_string(),
                opt_string(schedule.first_day.as_ref()),
            ),
            (
                "Last day".to_string(),
                opt_string(schedule.last_day.as_ref()),
            ),
        ];
        components::kv_grid(ui, &items);
    });
}

fn visits_section(ui: &mut Ui, visits: &[Visit]) {
    components::glass_card(ui, |ui| {
        components::eyebrow(ui, "visits");
        if visits.is_empty() {
            components::state_note(
                ui,
                "empty",
                "No visits recorded yet. A visit opens on the first poll that hears this aircraft.",
                theme::FAINT_SLATE,
            );
            return;
        }
        draw_visits(ui, visits);
    });
}

fn draw_callsigns(ui: &mut Ui, callsigns: &[CallsignHistory]) {
    let width = ui.available_width();
    let fractions = [0.26, 0.30, 0.30, 0.14];
    draw_simple_header(
        ui,
        width,
        &fractions,
        &["Callsign", "First seen", "Last seen", "Polls"],
    );
    let style = TextStyle::new(11.0).mono();
    let cell_style = TextStyle::new(11.0);
    for callsign in callsigns {
        let rect = ui.allocate(vec2(width, 28.0));
        let name = callsign.callsign.as_deref().unwrap_or("-");
        let first = callsign
            .first_seen
            .map(fmt::unix_utc)
            .unwrap_or_else(|| "-".to_string());
        let last = callsign
            .last_seen
            .map(fmt::unix_utc)
            .unwrap_or_else(|| "-".to_string());
        let polls = fmt::thousands(callsign.sightings);
        let values = [name.to_string(), first.clone(), last.clone(), polls.clone()];
        draw_simple_row(ui, rect, width, &fractions, &values, &style, &cell_style);
        let id = ui.make_id(("profile-callsign", name));
        if let Some(node) = ui.access(id, Role::ListItem, rect) {
            node.label(format!(
                "profile callsign {} first seen {} last seen {} polls {}",
                name, first, last, polls
            ));
        }
    }
}

fn draw_visits(ui: &mut Ui, visits: &[Visit]) {
    let width = ui.available_width();
    let fractions = [0.29, 0.29, 0.20, 0.22];
    draw_simple_header(
        ui,
        width,
        &fractions,
        &["Start", "End", "Duration", "Polls"],
    );
    let style = TextStyle::new(11.0);
    for visit in visits {
        let rect = ui.allocate(vec2(width, 28.0));
        let start = fmt::unix_utc(visit.start_ts);
        let end = visit
            .end_ts
            .map(fmt::unix_utc)
            .unwrap_or_else(|| "-".to_string());
        let duration = visit
            .end_ts
            .map(|end| fmt::duration_minutes(end - visit.start_ts))
            .unwrap_or_else(|| "-".to_string());
        let polls = fmt::thousands(visit.polls);
        let values = [start.clone(), end.clone(), duration.clone(), polls.clone()];
        draw_simple_row(ui, rect, width, &fractions, &values, &style, &style);
        let id = ui.make_id(("profile-visit", visit.start_ts.to_bits()));
        if let Some(node) = ui.access(id, Role::ListItem, rect) {
            node.label(format!(
                "profile visit start {} end {} duration {} polls {}",
                start, end, duration, polls
            ));
        }
    }
}

fn draw_simple_header(ui: &mut Ui, width: f32, fractions: &[f32], labels: &[&str]) {
    let rect = ui.allocate(vec2(width, 24.0));
    let style = TextStyle::new(9.5).weight(Weight::Semibold);
    let layouts: Vec<_> = labels
        .iter()
        .map(|label| ui.layout_text(label, &style))
        .collect();
    {
        let mut painter = ui.painter();
        painter.fill(rect, 0.0, Color::white(0.025));
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            theme::HAIRLINE_STROKE,
        );
        let mut x = 0.0;
        for (fraction, text) in fractions.iter().zip(layouts.iter()) {
            painter.text(
                vec2(rect.min.x + x, rect.center().y - text.size.y * 0.5),
                text,
                theme::FAINT_SLATE,
            );
            x += width * fraction;
        }
    }
}

fn draw_simple_row(
    ui: &mut Ui,
    rect: Rect,
    width: f32,
    fractions: &[f32],
    values: &[String],
    first_style: &TextStyle,
    cell_style: &TextStyle,
) {
    let layouts: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let style = if index == 0 { first_style } else { cell_style };
            ui.layout_text(value, style)
        })
        .collect();
    {
        let mut painter = ui.painter();
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            Color::white(0.045),
        );
        let mut x = 0.0;
        for (fraction, text) in fractions.iter().zip(layouts.iter()) {
            painter.text(
                vec2(rect.min.x + x, rect.center().y - text.size.y * 0.5),
                text,
                if x == 0.0 {
                    theme::INSTRUMENT_TEXT
                } else {
                    theme::DATA_TEXT
                },
            );
            x += width * fraction;
        }
    }
}

fn draw_schedule_bars(ui: &mut Ui, schedule: &Schedule) {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 64.0));
    let count_for = |hour: u32| -> u64 {
        schedule
            .hours
            .iter()
            .find(|entry| entry.hour == hour)
            .map(|entry| entry.count)
            .unwrap_or(0)
    };
    let inner = rect.shrink(6.0);
    let gap = 2.0;
    let bar_width = ((inner.width() - gap * 23.0) / 24.0).max(1.0);
    let max = schedule.max_count.max(1) as f32;
    {
        let mut painter = ui.painter();
        painter.fill(rect, Corner::Radius(10.0), theme::TABLE_WELL);
        painter.stroke(rect, Corner::Radius(10.0), 1.0, theme::HAIRLINE_STROKE);
        for hour in 0..24 {
            let count = count_for(hour);
            let height = if count > 0 {
                ((count as f32 / max) * (inner.height() - 2.0)).max(2.0)
            } else {
                1.0
            };
            let bar = Rect::from_min_size(
                vec2(
                    inner.min.x + hour as f32 * (bar_width + gap),
                    inner.max.y - height,
                ),
                vec2(bar_width, height),
            );
            let color = if count > 0 {
                theme::SKY_BLUE
            } else {
                Color::white(0.06)
            };
            painter.fill(bar, Corner::Radius(2.0), color);
        }
    }
    let nonzero: Vec<String> = (0..24)
        .filter_map(|hour| {
            let count = count_for(hour);
            (count > 0).then(|| format!("{hour:02}:00 {count}"))
        })
        .collect();
    let id = ui.make_id("profile-schedule-bars");
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label("schedule hours");
        node.value(nonzero.join(", "));
    }
}

fn opt_string(value: Option<&String>) -> String {
    value
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "-".to_string())
}

fn opt_number(value: Option<f64>, decimals: usize) -> String {
    match value {
        Some(v) if v.is_finite() => {
            if decimals == 0 {
                fmt::thousands(v.round().max(0.0) as u64)
            } else {
                fmt::decimal(v, decimals)
            }
        }
        _ => "-".to_string(),
    }
}

fn max_alt_value(value: Option<f64>) -> String {
    value
        .filter(|v| v.is_finite())
        .map(|v| fmt::thousands(v.round().max(0.0) as u64))
        .unwrap_or_else(|| "-".to_string())
}

fn max_speed_value(value: Option<f64>) -> String {
    value
        .filter(|v| v.is_finite())
        .map(|v| fmt::thousands(v.round().max(0.0) as u64))
        .unwrap_or_else(|| "-".to_string())
}

fn profile_type_code(profile: &AircraftProfile) -> Option<String> {
    let code = profile
        .aircraft
        .typecode
        .as_deref()
        .or_else(|| {
            profile
                .enrichment
                .as_ref()
                .and_then(|enrichment| enrichment.typecode.as_deref())
        })?
        .trim();
    if (2..=4).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        Some(code.to_ascii_uppercase())
    } else {
        None
    }
}

fn route_has_data(route: &Route) -> bool {
    route.airline.is_some()
        || route.origin_iata.is_some()
        || route.origin_icao.is_some()
        || route.origin_name.is_some()
        || route.dest_iata.is_some()
        || route.dest_icao.is_some()
        || route.dest_name.is_some()
}

fn route_summary(route: &Route) -> String {
    let mut summary = String::new();
    let origin = route
        .origin_iata
        .as_deref()
        .or(route.origin_icao.as_deref())
        .filter(|value| !value.trim().is_empty());
    let dest = route
        .dest_iata
        .as_deref()
        .or(route.dest_icao.as_deref())
        .filter(|value| !value.trim().is_empty());
    match (origin, dest) {
        (Some(origin), Some(dest)) => summary.push_str(&format!("{origin} → {dest}")),
        (Some(origin), None) => summary.push_str(origin),
        (None, Some(dest)) => summary.push_str(dest),
        (None, None) => {}
    }
    let mut details = Vec::new();
    match (
        route
            .origin_name
            .as_deref()
            .filter(|value| !value.trim().is_empty()),
        route
            .dest_name
            .as_deref()
            .filter(|value| !value.trim().is_empty()),
    ) {
        (Some(origin), Some(dest)) => details.push(format!("{origin} → {dest}")),
        (Some(origin), None) => details.push(origin.to_string()),
        (None, Some(dest)) => details.push(dest.to_string()),
        (None, None) => {}
    }
    if let Some(airline) = route
        .airline
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        details.push(airline.to_string());
    }
    if !details.is_empty() {
        if !summary.is_empty() {
            summary.push_str(" · ");
        }
        summary.push_str(&details.join(" · "));
    }
    if summary.is_empty() {
        "-".to_string()
    } else {
        summary
    }
}

fn tar1090_trace_url(base: &str, hex: &str) -> Option<String> {
    let base = base.trim_end_matches('/');
    let clean_hex: String = hex
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_hexdigit())
        .collect::<String>()
        .to_ascii_lowercase();
    if base.is_empty() || clean_hex.is_empty() {
        return None;
    }
    Some(format!("{base}/?showTrace={clean_hex}"))
}
