//! Live overhead panel and the 1 Hz live aircraft table.

use std::collections::HashMap;
use std::time::Instant;

use rust_glass::accessibility::Role;
use rust_glass::context::{Cursor, HostCommand};
use rust_glass::prelude::*;

use crate::fmt;
use crate::model::{Aircraft, Altitude, TarAircraftResponse};
use crate::state::SharedState;
use crate::theme;
use crate::views::components;

/// One aircraft joined from the 1 Hz tar1090 snapshot and `/api/live`.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveRow {
    pub hex: String,
    pub callsign: Option<String>,
    pub type_code: Option<String>,
    pub registration: Option<String>,
    pub altitude: Altitude,
    pub speed_kts: Option<f64>,
    pub climb_fpm: Option<f64>,
    pub range_nm: Option<f64>,
    pub bearing_deg: Option<f64>,
    pub seen_secs: Option<f64>,
}

fn clean(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Joins tar1090 live rows with `/api/live` details and sorts by range
/// ascending with missing ranges last.
pub fn join_live(tar: &TarAircraftResponse, live: &[Aircraft]) -> Vec<LiveRow> {
    let mut by_hex: HashMap<String, &Aircraft> = HashMap::with_capacity(live.len());
    for aircraft in live {
        let key = aircraft.hex.trim().to_ascii_lowercase();
        if !key.is_empty() {
            by_hex.entry(key).or_insert(aircraft);
        }
    }

    let mut rows: Vec<LiveRow> = tar
        .aircraft
        .iter()
        .map(|aircraft| {
            let hex = aircraft.hex.trim().to_ascii_lowercase();
            let live_match = by_hex.get(&hex).copied();
            let altitude = match aircraft.alt_baro {
                Altitude::Unknown => live_match
                    .and_then(|live| live.last_alt_ft)
                    .map(Altitude::Feet)
                    .unwrap_or(Altitude::Unknown),
                known => known,
            };
            LiveRow {
                callsign: clean(aircraft.callsign())
                    .or_else(|| live_match.and_then(|live| clean(live.callsign()))),
                type_code: clean(aircraft.t.as_deref())
                    .or_else(|| live_match.and_then(|live| clean(live.typecode.as_deref()))),
                registration: clean(aircraft.r.as_deref())
                    .or_else(|| live_match.and_then(|live| clean(live.registration.as_deref()))),
                altitude,
                speed_kts: aircraft
                    .gs
                    .or_else(|| live_match.and_then(|live| live.last_gs_kts)),
                climb_fpm: aircraft
                    .baro_rate
                    .or_else(|| live_match.and_then(|live| live.last_baro_rate)),
                range_nm: aircraft
                    .r_dst
                    .or_else(|| live_match.and_then(|live| live.last_range_nm)),
                bearing_deg: aircraft.r_dir,
                seen_secs: aircraft
                    .seen
                    .or_else(|| live_match.and_then(|live| live.last_msg_age)),
                hex,
            }
        })
        .collect();

    rows.sort_by(|a, b| {
        let ar = a.range_nm.unwrap_or(f64::INFINITY);
        let br = b.range_nm.unwrap_or(f64::INFINITY);
        ar.total_cmp(&br)
            .then_with(|| a.callsign.cmp(&b.callsign))
            .then_with(|| a.hex.cmp(&b.hex))
    });
    rows
}

/// Builds a tar1090 deep link for a hex code.
pub fn tar1090_url(base: &str, hex: &str) -> Option<String> {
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
    Some(format!("{base}/?icao={clean_hex}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Aircraft,
    Altitude,
    Speed,
    Climb,
    Range,
    Bearing,
    Seen,
    Map,
}

impl Column {
    fn label(self) -> &'static str {
        match self {
            Self::Aircraft => "AIRCRAFT",
            Self::Altitude => "ALT (FT)",
            Self::Speed => "SPD (KT)",
            Self::Climb => "CLIMB (FT/MIN)",
            Self::Range => "RANGE (NM)",
            Self::Bearing => "BRG",
            Self::Seen => "SEEN",
            Self::Map => "MAP",
        }
    }
}

struct Layout {
    columns: Vec<(Column, f32, f32)>,
    width: f32,
}

impl Layout {
    fn for_width(width: f32) -> Self {
        let show_secondary = width >= 600.0;
        let mut specs: Vec<(Column, f32)> = Vec::new();
        specs.push((Column::Aircraft, 0.0));
        specs.push((Column::Altitude, 70.0));
        specs.push((Column::Speed, 58.0));
        if show_secondary {
            specs.push((Column::Climb, 88.0));
        }
        specs.push((Column::Range, 62.0));
        if show_secondary {
            specs.push((Column::Bearing, 44.0));
        }
        specs.push((Column::Seen, 44.0));
        specs.push((Column::Map, 36.0));
        let gap = 6.0;
        let fixed: f32 = specs
            .iter()
            .filter(|(column, _)| *column != Column::Aircraft)
            .map(|(_, w)| *w)
            .sum();
        let gaps = gap * (specs.len().saturating_sub(1)) as f32;
        let aircraft_width = (width - fixed - gaps).max(90.0);
        specs[0].1 = aircraft_width;
        let mut x = 0.0;
        let columns = specs
            .into_iter()
            .map(|(column, column_width)| {
                let placed = (column, column_width, x);
                x += column_width + gap;
                placed
            })
            .collect();
        Self { columns, width }
    }
}

/// Draws the live table for the overview's compact panel.
pub fn draw_overhead(
    ui: &mut Ui,
    shared: &SharedState,
    now: Instant,
    tar1090_base: Option<&str>,
    max_rows: usize,
) {
    components::eyebrow(ui, "live overhead");
    draw_body(ui, shared, now, tar1090_base, Some(max_rows));
}

/// Draws the full Live screen body.
pub fn draw(ui: &mut Ui, shared: &SharedState, now: Instant, tar1090_base: Option<&str>) {
    ScrollArea::new()
        .id("live-scroll")
        .fade(8.0, 8.0)
        .show(ui, |ui| {
            components::glass_card(ui, |ui| {
                components::eyebrow(ui, "live traffic");
                draw_body(ui, shared, now, tar1090_base, None);
            });
        });
}

fn draw_body(
    ui: &mut Ui,
    shared: &SharedState,
    now: Instant,
    tar1090_base: Option<&str>,
    max_rows: Option<usize>,
) {
    let snapshot = shared.tar_aircraft();
    if let Some(error) = &snapshot.last_error {
        if snapshot.data.is_some() {
            components::state_note(
                ui,
                "stale",
                &format!("tar1090 fetch failed ({error}) · showing last good aircraft"),
                theme::SKY_BLUE,
            );
            ui.space(6.0);
        }
    }
    let Some(tar) = snapshot.data.as_ref() else {
        if let Some(error) = &snapshot.last_error {
            components::state_note(
                ui,
                "empty",
                &format!("No live tar1090 data yet · {error}"),
                theme::FAINT_SLATE,
            );
        } else {
            components::state_note(
                ui,
                "loading",
                "Waiting for the first tar1090 aircraft poll.",
                theme::FAINT_SLATE,
            );
        }
        return;
    };

    let live = shared.live().data.unwrap_or_default();
    let rows = join_live(tar, &live);
    let age = snapshot.age_secs(now).unwrap_or(0);
    ui.styled_text(
        &format!(
            "{} aircraft overhead · tar1090 updated {}s ago",
            fmt::thousands(rows.len() as u64),
            age
        ),
        TextStyle::new(12.0).weight(Weight::Medium),
        theme::DATA_TEXT,
    );

    if rows.is_empty() {
        components::state_note(
            ui,
            "zero aircraft",
            "Clear skies · 0 aircraft overhead.",
            theme::SKY_BLUE,
        );
        return;
    }

    ui.space(4.0);
    let shown = max_rows.map_or(rows.len(), |limit| rows.len().min(limit));
    draw_table(ui, &rows[..shown], tar1090_base);
    if shown < rows.len() {
        ui.styled_text(
            &format!("+ {} more in Live", rows.len() - shown),
            TextStyle::new(11.0),
            theme::FAINT_SLATE,
        );
    }
}

fn draw_table(ui: &mut Ui, rows: &[LiveRow], tar1090_base: Option<&str>) {
    let width = ui.available_width();
    let layout = Layout::for_width(width);
    let old_spacing = ui.spacing;
    ui.spacing = 0.0;

    draw_header(ui, &layout);
    for (index, row) in rows.iter().enumerate() {
        draw_row(ui, &layout, row, index, tar1090_base);
    }
    ui.spacing = old_spacing;
}

fn draw_header(ui: &mut Ui, layout: &Layout) {
    let rect = ui.allocate(vec2(layout.width, 26.0));
    let style = TextStyle::new(10.0).weight(Weight::Semibold);
    let layouts = layout
        .columns
        .iter()
        .map(|(column, _, _)| ui.layout_text(column.label(), &style))
        .collect::<Vec<_>>();
    {
        let mut painter = ui.painter();
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            theme::HAIRLINE_STROKE,
        );
        for ((_, _, x), text) in layout.columns.iter().zip(layouts.iter()) {
            painter.text(
                vec2(rect.min.x + *x, rect.center().y - text.size.y * 0.5),
                text,
                theme::FAINT_SLATE,
            );
        }
    }
    let id = ui.make_id("live-table-header");
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label(
            "live table columns: aircraft, altitude, speed, climb, range, bearing, seen, map",
        );
    }
}

fn draw_row(ui: &mut Ui, layout: &Layout, row: &LiveRow, index: usize, tar1090_base: Option<&str>) {
    let row_height = 42.0;
    let rect = ui.allocate(vec2(layout.width, row_height));
    let row_id = ui.make_id(("live-row", index, row.hex.as_str()));
    let primary_style = TextStyle::new(12.5).weight(Weight::Semibold);
    let secondary_style = TextStyle::new(10.5);
    let cell_style = TextStyle::new(12.0);

    let display_callsign = row.callsign.clone().unwrap_or_else(|| row.hex.clone());
    let subline = format!(
        "{} · {} · {}",
        row.hex,
        row.type_code.as_deref().unwrap_or("-"),
        row.registration.as_deref().unwrap_or("-")
    );
    let primary = ui.layout_text(&display_callsign, &primary_style);
    let secondary = ui.layout_text(&subline, &secondary_style);
    let alt_text = fmt::altitude(row.altitude);
    let speed_text = fmt::speed_kts(row.speed_kts);
    let climb_text = fmt::climb_fpm(row.climb_fpm);
    let range_text = fmt::range_nm(row.range_nm);
    let bearing_text = fmt::bearing_deg(row.bearing_deg);
    let seen_text = fmt::age_secs_f64(row.seen_secs);

    let cell_layouts: Vec<Option<std::rc::Rc<rust_glass::text::TextLayout>>> = layout
        .columns
        .iter()
        .map(|(column, _, _)| match column {
            Column::Aircraft => None,
            Column::Altitude => Some(ui.layout_text(&alt_text, &cell_style)),
            Column::Speed => Some(ui.layout_text(&speed_text, &cell_style)),
            Column::Climb => Some(ui.layout_text(&climb_text, &cell_style)),
            Column::Range => Some(ui.layout_text(&range_text, &cell_style)),
            Column::Bearing => Some(ui.layout_text(&bearing_text, &cell_style)),
            Column::Seen => Some(ui.layout_text(&seen_text, &cell_style)),
            Column::Map => None,
        })
        .collect();

    {
        let mut painter = ui.painter();
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            theme::HAIRLINE_STROKE,
        );
        for ((column, column_width, x), cell) in layout.columns.iter().zip(cell_layouts.iter()) {
            let cell_x = rect.min.x + *x;
            match column {
                Column::Aircraft => {
                    let text_height = primary.size.y + 1.0 + secondary.size.y;
                    let top = rect.center().y - text_height * 0.5;
                    painter.text(vec2(cell_x, top), &primary, theme::INSTRUMENT_TEXT);
                    painter.text(
                        vec2(cell_x, top + primary.size.y + 1.0),
                        &secondary,
                        theme::FAINT_SLATE,
                    );
                }
                Column::Map => {}
                _ => {
                    if let Some(text) = cell {
                        painter.text(
                            vec2(cell_x, rect.center().y - text.size.y * 0.5),
                            text,
                            theme::DATA_TEXT,
                        );
                    }
                }
            }
            let _ = column_width;
        }
    }

    // Tar1090 link action.
    if let Some((_, map_width, map_x)) = layout
        .columns
        .iter()
        .find(|(column, _, _)| *column == Column::Map)
    {
        let link_rect = Rect::from_min_size(
            vec2(rect.min.x + *map_x, rect.min.y + 8.0),
            vec2(*map_width, row_height - 16.0),
        );
        let url = tar1090_base.and_then(|base| tar1090_url(base, &row.hex));
        if let Some(url) = url {
            let link_id = row_id.with("map");
            let response = ui.interact(link_id, link_rect, Sense::Click);
            if response.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let link_style = TextStyle::new(11.0).weight(Weight::Semibold);
            let link_layout = ui.layout_text("Map", &link_style);
            {
                let mut painter = ui.painter();
                if response.hovered {
                    painter.fill(link_rect, Corner::Radius(8.0), Color::white(0.06));
                }
                painter.text_centered(link_rect, &link_layout, theme::SKY_BLUE, 1.0);
            }
            if response.clicked {
                ui.ctx.host_commands.push(HostCommand::OpenUrl(url));
            }
            if let Some(node) = ui.access(link_id, Role::Link, link_rect) {
                node.label(format!("Open live map for {}", row.hex));
            }
        } else {
            let dash_style = TextStyle::new(11.0);
            let dash = ui.layout_text("-", &dash_style);
            ui.painter()
                .text_centered(link_rect, &dash, theme::FAINT_SLATE, 1.0);
        }
    }

    if let Some(node) = ui.access(row_id, Role::ListItem, rect) {
        node.label(format!(
            "live aircraft {display_callsign} hex {} type {} registration {} altitude {} speed {} climb {} range {} bearing {} seen {}",
            row.hex,
            row.type_code.as_deref().unwrap_or("-"),
            row.registration.as_deref().unwrap_or("-"),
            alt_text,
            speed_text,
            climb_text,
            range_text,
            bearing_text,
            seen_text
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn join_prefers_tar_fields_falls_back_to_live_and_sorts_by_range() {
        let tar: TarAircraftResponse = serde_json::from_value(json!({
            "aircraft": [
                {
                    "hex": "a390ed",
                    "flight": "DAL2665 ",
                    "r": "N329NB",
                    "t": "A319",
                    "alt_baro": 6850,
                    "gs": 250.0,
                    "baro_rate": -640.0,
                    "r_dst": 19.13,
                    "r_dir": 317.0,
                    "seen": 8.7
                },
                {
                    "hex": "c058c2",
                    "alt_baro": "ground",
                    "r_dst": 6.4,
                    "r_dir": 324.0
                },
                {
                    "hex": "abc123",
                    "lat": null,
                    "r_dst": null
                }
            ]
        }))
        .expect("tar fixture");
        let live: Vec<Aircraft> = serde_json::from_value(json!([
            {
                "hex": "ABC123",
                "last_flight": "JOINED",
                "typecode": "B738",
                "registration": "C-TEST",
                "last_alt_ft": 12000.0,
                "last_gs_kts": 410.0,
                "last_baro_rate": 1024.0,
                "last_range_nm": 30.0,
                "last_msg_age": 2.5
            },
            {
                "hex": "c058c2",
                "last_flight": "ACA53",
                "typecode": "B788",
                "registration": "C-GHPX",
                "last_gs_kts": 132.0
            }
        ]))
        .expect("live fixture");

        let rows = join_live(&tar, &live);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].hex, "c058c2");
        assert_eq!(rows[0].altitude, Altitude::Ground);
        assert_eq!(rows[0].callsign.as_deref(), Some("ACA53"));
        assert_eq!(rows[0].type_code.as_deref(), Some("B788"));
        assert_eq!(rows[0].speed_kts, Some(132.0));
        assert_eq!(rows[1].hex, "a390ed");
        assert_eq!(rows[1].range_nm, Some(19.13));
        assert_eq!(rows[2].hex, "abc123");
        assert_eq!(rows[2].callsign.as_deref(), Some("JOINED"));
        assert_eq!(rows[2].type_code.as_deref(), Some("B738"));
        assert_eq!(rows[2].registration.as_deref(), Some("C-TEST"));
        assert_eq!(rows[2].altitude, Altitude::Feet(12000.0));
        assert_eq!(rows[2].speed_kts, Some(410.0));
        assert_eq!(rows[2].climb_fpm, Some(1024.0));
        assert_eq!(rows[2].range_nm, Some(30.0));
        assert_eq!(rows[2].seen_secs, Some(2.5));
    }

    #[test]
    fn tar_link_encodes_hex_and_handles_missing_base() {
        assert_eq!(
            tar1090_url("http://pi:8080/", " ABC123 "),
            Some("http://pi:8080/?icao=abc123".to_string())
        );
        assert_eq!(tar1090_url("", "abc123"), None);
        assert_eq!(tar1090_url("http://pi:8080", "zz"), None);
    }
}
