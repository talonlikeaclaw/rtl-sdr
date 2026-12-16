//! Fleet table with server-side filtering/sorting and the aircraft profile dispatch.

use std::time::{Duration, Instant};

use rust_glass::accessibility::Role;
use rust_glass::context::{Cursor, HostCommand};
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::set_scroll_offset;

use crate::fmt;
use crate::model::Aircraft;
use crate::state::{FleetQuery, SharedState};
use crate::theme;
use crate::views::{components, live, profile, ScreenAction};

const PAGE_SIZE: usize = 100;
const SEARCH_DEBOUNCE_SECS: f64 = 0.4;
const FLEET_SCROLL_ID: &str = "fleet-scroll";
const CHIP_INK: Color = Color::hex(0x07121f);

/// UI state for the Fleet screen and its nested aircraft profile.
#[derive(Debug, Clone)]
pub struct FleetState {
    pub query: FleetQuery,
    pub search_text: String,
    pub country_text: String,
    pub alt_min_text: String,
    pub alt_max_text: String,
    pub search_pending_since: Option<f64>,
    pub page: usize,
    pub last_rows: Vec<Aircraft>,
    pub profile_hex: Option<String>,
    last_query_key: Option<String>,
    last_marker: Option<(String, u64, Option<Instant>)>,
    pub shown_profile_hex: Option<String>,
}

impl Default for FleetState {
    fn default() -> Self {
        Self {
            query: FleetQuery::default(),
            search_text: String::new(),
            country_text: String::new(),
            alt_min_text: String::new(),
            alt_max_text: String::new(),
            search_pending_since: None,
            page: 1,
            last_rows: Vec::new(),
            profile_hex: None,
            last_query_key: None,
            last_marker: None,
            shown_profile_hex: None,
        }
    }
}

impl FleetState {
    /// Clears the search, all filters, and the sort.
    pub fn clear_all(&mut self) {
        self.query = FleetQuery::default();
        self.search_text.clear();
        self.country_text.clear();
        self.alt_min_text.clear();
        self.alt_max_text.clear();
        self.search_pending_since = None;
        self.page = 1;
    }

    /// Resets paging when the effective query key changed.
    fn note_query_key(&mut self) -> bool {
        let key = self.query.key();
        if self.last_query_key.as_deref() == Some(key.as_str()) {
            return false;
        }
        self.last_query_key = Some(key);
        self.page = 1;
        true
    }

    /// Effective server sort column and direction.
    pub fn effective_sort(&self) -> (&str, &str) {
        let sort = self.query.sort.as_deref().unwrap_or("last_seen");
        let dir = self
            .query
            .dir
            .as_deref()
            .unwrap_or_else(|| default_dir(sort));
        (sort, dir)
    }
}

fn default_dir(sort: &str) -> &'static str {
    match sort {
        "hex" | "callsign" | "registration" | "typecode" => "asc",
        _ => "desc",
    }
}

fn toggle_sort(query: &mut FleetQuery, sort: &str) {
    let (current_sort, current_dir) = {
        let current_sort = query.sort.as_deref().unwrap_or("last_seen");
        let current_dir = query
            .dir
            .as_deref()
            .unwrap_or_else(|| default_dir(current_sort));
        (current_sort, current_dir)
    };
    let next_dir = if current_sort == sort {
        if current_dir == "asc" {
            "desc"
        } else {
            "asc"
        }
    } else {
        default_dir(sort)
    };
    query.sort = Some(sort.to_string());
    query.dir = Some(next_dir.to_string());
}

/// Draws the active screen body; returns an action when a profile link opens.
pub fn draw(
    ui: &mut Ui,
    shared: &SharedState,
    now: Instant,
    tar1090_base: Option<&str>,
    state: &mut FleetState,
) -> Option<ScreenAction> {
    if let Some(hex) = state.profile_hex.clone() {
        if state.shown_profile_hex.as_deref() != Some(hex.as_str()) {
            set_scroll_offset(ui, profile::PROFILE_SCROLL_ID, Vec2::ZERO);
            state.shown_profile_hex = Some(hex.clone());
        }
        return profile::draw(ui, shared, now, tar1090_base, state, &hex);
    }
    state.shown_profile_hex = None;

    ScrollArea::new()
        .id(FLEET_SCROLL_ID)
        .fade(8.0, 8.0)
        .show(ui, |ui| {
            components::glass_card(ui, |ui| {
                controls(ui, state);
                ui.space(4.0);
                list(ui, shared, now, tar1090_base, state);
            });
        });
    None
}

fn controls(ui: &mut Ui, state: &mut FleetState) {
    let old_spacing = ui.spacing;
    ui.spacing = 6.0;

    components::eyebrow(ui, "all-time fleet");
    let search = ui.add(
        TextEdit::new(&mut state.search_text)
            .search()
            .hint("Search hex, callsign, registration, type, owner, operator…")
            .width(ui.available_width().max(160.0)),
    );
    if search.changed {
        state.search_pending_since = Some(ui.ctx.time);
    }
    sync_search(ui, state);

    let mut chips_changed = false;
    filter_label(ui, "Flags");
    let flag_columns = if ui.available_width() >= 560.0 { 4 } else { 2 };
    ui.grid(flag_columns, 6.0, |ui, index| {
        let (label, on) = match index {
            0 => ("Military", &mut state.query.mil),
            1 => ("Interesting", &mut state.query.interesting),
            2 => ("Privacy (PIA/LADD)", &mut state.query.privacy),
            3 => ("Emergency history", &mut state.query.emergency),
            _ => return,
        };
        if check_chip(ui, label, on) {
            chips_changed = true;
        }
    });

    filter_label(ui, "Recency");
    let recency_columns = if ui.available_width() >= 560.0 { 4 } else { 2 };
    ui.grid(recency_columns, 6.0, |ui, index| {
        let (label, on) = match index {
            0 => ("Heard today", &mut state.query.today),
            1 => ("New this week", &mut state.query.new7),
            2 => ("Not seen this week", &mut state.query.dormant),
            3 => ("Regulars", &mut state.query.regular),
            _ => return,
        };
        if check_chip(ui, label, on) {
            chips_changed = true;
        }
    });

    filter_label(ui, "Type");
    ui.grid(3, 6.0, |ui, index| {
        let (label, value) = match index {
            0 => ("Any type", ""),
            1 => ("Fixed wing", "fixed"),
            2 => ("Helicopter", "heli"),
            _ => return,
        };
        let selected = state.query.cat.as_deref().unwrap_or("") == value;
        if radio_chip(ui, label, selected) {
            state.query.cat = (!value.is_empty()).then(|| value.to_string());
            chips_changed = true;
        }
    });

    filter_label(ui, "Country · max altitude");
    ui.horizontal(|ui| {
        let old = ui.spacing;
        ui.spacing = 6.0;
        let country = ui.add(
            TextEdit::new(&mut state.country_text)
                .hint("Country (2-letter)")
                .width(150.0),
        );
        if country.changed {
            let trimmed = state.country_text.trim();
            if trimmed.is_empty() {
                state.query.country = None;
            } else if trimmed.len() == 2 && trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
                state.query.country = Some(trimmed.to_ascii_uppercase());
            }
            chips_changed = true;
        }
        let alt_min = ui.add(
            TextEdit::new(&mut state.alt_min_text)
                .hint("Alt min ft")
                .width(105.0),
        );
        if alt_min.changed {
            let trimmed = state.alt_min_text.trim();
            if trimmed.is_empty() {
                state.query.alt_min = None;
            } else if let Ok(value) = trimmed.parse::<u32>() {
                state.query.alt_min = Some(value);
            }
            chips_changed = true;
        }
        let alt_max = ui.add(
            TextEdit::new(&mut state.alt_max_text)
                .hint("Alt max ft")
                .width(105.0),
        );
        if alt_max.changed {
            let trimmed = state.alt_max_text.trim();
            if trimmed.is_empty() {
                state.query.alt_max = None;
            } else if let Ok(value) = trimmed.parse::<u32>() {
                state.query.alt_max = Some(value);
            }
            chips_changed = true;
        }
        ui.spacing = old;
    });

    if state.note_query_key() || chips_changed {
        ui.ctx.request_repaint();
    }
    filter_summary(ui, state);
    ui.spacing = old_spacing;
}

fn filter_label(ui: &mut Ui, text: &str) {
    ui.styled_text(
        &text.to_ascii_uppercase(),
        TextStyle::new(10.0).weight(Weight::Semibold),
        theme::FAINT_SLATE,
    );
}

fn sync_search(ui: &mut Ui, state: &mut FleetState) {
    let trimmed = state.search_text.trim();
    let committed = state.query.q.as_deref().unwrap_or("");
    if trimmed == committed {
        state.search_pending_since = None;
        return;
    }
    let now = ui.ctx.time;
    let since = *state.search_pending_since.get_or_insert(now);
    let elapsed = now - since;
    if elapsed >= SEARCH_DEBOUNCE_SECS {
        state.query.q = (!trimmed.is_empty()).then(|| trimmed.to_string());
        state.search_pending_since = None;
    } else {
        ui.ctx.request_repaint_after(Duration::from_secs_f64(
            (SEARCH_DEBOUNCE_SECS - elapsed).max(0.001),
        ));
    }
}

fn check_chip(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    let clicked = chip(ui, label, *on, Role::CheckBox);
    if clicked {
        *on = !*on;
        return true;
    }
    false
}

fn radio_chip(ui: &mut Ui, label: &str, selected: bool) -> bool {
    chip(ui, label, selected, Role::RadioButton)
}

fn chip(ui: &mut Ui, label: &str, selected: bool, role: Role) -> bool {
    let style = TextStyle::new(11.0).weight(Weight::Medium);
    let layout = ui.layout_text(label, &style);
    let width = layout.size.x + 20.8;
    let response = ui.allocate_response(vec2(width, 26.0), Sense::Click);
    ui.ctx.focusable(response.id);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let fill = if selected {
        theme::SKY_BLUE
    } else if response.hovered {
        Color::white(0.06)
    } else if ui.ctx.theme.reduce_transparency {
        theme::OPAQUE_SURFACE
    } else {
        theme::GLASS_TOP
    };
    let text_color = if selected {
        CHIP_INK
    } else {
        theme::MUTED_SLATE
    };
    {
        let mut painter = ui.painter();
        painter.fill(response.rect, Corner::Capsule, fill);
        painter.stroke(response.rect, Corner::Capsule, 1.0, theme::HAIRLINE_STROKE);
        painter.text(
            vec2(
                response.rect.min.x + 10.0,
                response.rect.center().y - layout.size.y * 0.5,
            ),
            &layout,
            text_color,
        );
    }
    if let Some(node) = ui.access(response.id, role, response.rect) {
        node.label(label);
        if role == Role::CheckBox {
            node.toggled(selected);
        } else {
            node.selected(selected);
        }
    }
    ui.focus_ring(response.id, response.rect, Corner::Capsule);
    response.clicked
}

fn filter_summary(ui: &mut Ui, state: &mut FleetState) {
    let labels = active_filter_labels(&state.query);
    if labels.is_empty() {
        return;
    }
    let mut clear = false;
    ui.horizontal(|ui| {
        let old = ui.spacing;
        ui.spacing = 8.0;
        ui.styled_text(
            &format!("Showing {}", labels.join(" · ")),
            TextStyle::new(11.0),
            theme::MUTED_SLATE,
        );
        clear = ui.add(Button::new("Clear all").plain().small()).clicked();
        ui.spacing = old;
    });
    if clear {
        state.clear_all();
        ui.ctx.request_repaint();
    }
}

fn active_filter_labels(query: &FleetQuery) -> Vec<String> {
    let mut labels = Vec::new();
    if let Some(q) = &query.q {
        labels.push(format!("“{}”", q.trim()));
    }
    for (on, label) in [
        (query.mil, "Military"),
        (query.interesting, "Interesting"),
        (query.privacy, "Privacy"),
        (query.emergency, "Emergency history"),
        (query.today, "Heard today"),
        (query.new7, "New this week"),
        (query.dormant, "Not seen this week"),
        (query.regular, "Regulars"),
    ] {
        if on {
            labels.push(label.to_string());
        }
    }
    match query.cat.as_deref() {
        Some("fixed") => labels.push("Fixed wing".to_string()),
        Some("heli") => labels.push("Helicopter".to_string()),
        _ => {}
    }
    if let Some(value) = query.alt_min {
        labels.push(format!("max altitude ≥ {value} ft"));
    }
    if let Some(value) = query.alt_max {
        labels.push(format!("max altitude ≤ {value} ft"));
    }
    if let Some(country) = &query.country {
        labels.push(country.clone());
    }
    labels
}

fn page_state(total: usize, page: usize) -> (usize, usize, usize) {
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let start = (page - 1) * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total);
    (page, start, end)
}

fn text_or_dash(value: Option<&String>) -> String {
    value
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("-")
        .to_string()
}

fn short_utc(timestamp: f64) -> String {
    let full = fmt::unix_utc(timestamp);
    if full.len() >= 16 {
        full[5..16].to_string()
    } else {
        full
    }
}

fn max_alt_text(value: Option<f64>) -> String {
    value
        .map(|v| format!("{} ft", fmt::thousands(v.round().max(0.0) as u64)))
        .unwrap_or_else(|| "-".to_string())
}

fn max_speed_text(value: Option<f64>) -> String {
    value
        .map(|v| format!("{} kt", fmt::thousands(v.round().max(0.0) as u64)))
        .unwrap_or_else(|| "-".to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FleetColumn {
    Hex,
    Callsign,
    Registration,
    Country,
    Type,
    Squawk,
    Category,
    FirstSeen,
    LastSeen,
    Polls,
    MaxAlt,
    MaxSpeed,
    MaxRange,
    Map,
}

impl FleetColumn {
    fn sort_key(self) -> Option<&'static str> {
        match self {
            Self::Hex => Some("hex"),
            Self::Callsign => Some("callsign"),
            Self::Registration => Some("registration"),
            Self::Type => Some("typecode"),
            Self::FirstSeen => Some("first_seen"),
            Self::LastSeen => Some("last_seen"),
            Self::Polls => Some("sightings"),
            Self::MaxAlt => Some("max_alt_ft"),
            Self::MaxSpeed => Some("max_gs_kts"),
            Self::MaxRange => Some("max_range_nm"),
            Self::Country | Self::Squawk | Self::Category | Self::Map => None,
        }
    }

    fn header(self) -> &'static str {
        match self {
            Self::Hex => "Hex",
            Self::Callsign => "Callsign",
            Self::Registration => "Reg",
            Self::Country => "Ctry",
            Self::Type => "Type",
            Self::Squawk => "Squawk",
            Self::Category => "Cat",
            Self::FirstSeen => "First seen",
            Self::LastSeen => "Last seen",
            Self::Polls => "Polls",
            Self::MaxAlt => "Max alt",
            Self::MaxSpeed => "Max spd",
            Self::MaxRange => "Max rng",
            Self::Map => "Map",
        }
    }

    fn sort_label(self) -> &'static str {
        match self {
            Self::Hex => "Hex",
            Self::Callsign => "Callsign",
            Self::Registration => "Registration",
            Self::Type => "Type",
            Self::FirstSeen => "First seen",
            Self::LastSeen => "Last seen",
            Self::Polls => "Polls seen",
            Self::MaxAlt => "Max altitude",
            Self::MaxSpeed => "Max speed",
            Self::MaxRange => "Max range",
            Self::Country | Self::Squawk | Self::Category | Self::Map => "",
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::Hex => 46.0,
            Self::Callsign => 0.0,
            Self::Registration => 72.0,
            Self::Country => 34.0,
            Self::Type => 36.0,
            Self::Squawk => 36.0,
            Self::Category => 26.0,
            Self::FirstSeen => 70.0,
            Self::LastSeen => 70.0,
            Self::Polls => 36.0,
            Self::MaxAlt => 46.0,
            Self::MaxSpeed => 48.0,
            Self::MaxRange => 48.0,
            Self::Map => 30.0,
        }
    }
}

struct FleetLayout {
    columns: Vec<(FleetColumn, f32, f32)>,
    width: f32,
}

impl FleetLayout {
    fn new(width: f32) -> Self {
        let show_extra = width >= 586.0;
        let show_first_seen = width >= 660.0;
        let show_squawk_category = width >= 730.0;
        let mut columns = vec![FleetColumn::Hex, FleetColumn::Callsign];
        if show_extra {
            columns.extend([FleetColumn::Registration, FleetColumn::Country]);
        }
        columns.push(FleetColumn::Type);
        if show_squawk_category {
            columns.extend([FleetColumn::Squawk, FleetColumn::Category]);
        }
        if show_first_seen {
            columns.push(FleetColumn::FirstSeen);
        }
        columns.extend([
            FleetColumn::LastSeen,
            FleetColumn::Polls,
            FleetColumn::MaxAlt,
        ]);
        if show_extra {
            columns.push(FleetColumn::MaxSpeed);
        }
        columns.extend([FleetColumn::MaxRange, FleetColumn::Map]);

        let gap = 4.0;
        let fixed: f32 = columns
            .iter()
            .filter(|column| **column != FleetColumn::Callsign)
            .map(|column| column.width())
            .sum();
        let gaps = gap * columns.len().saturating_sub(1) as f32;
        let callsign_width = (width - fixed - gaps).max(80.0);
        let mut x = 0.0;
        let placed = columns
            .into_iter()
            .map(|column| {
                let column_width = if column == FleetColumn::Callsign {
                    callsign_width
                } else {
                    column.width()
                };
                let at = (column, column_width, x);
                x += column_width + gap;
                at
            })
            .collect();
        Self {
            columns: placed,
            width,
        }
    }
}

fn cell_text(aircraft: &Aircraft, column: FleetColumn) -> String {
    match column {
        FleetColumn::Hex => aircraft.hex.clone(),
        FleetColumn::Callsign => aircraft.callsign().unwrap_or("-").to_string(),
        FleetColumn::Registration => text_or_dash(aircraft.registration.as_ref()),
        FleetColumn::Country => text_or_dash(aircraft.country.as_ref()),
        FleetColumn::Type => text_or_dash(aircraft.typecode.as_ref()),
        FleetColumn::Squawk => text_or_dash(aircraft.last_squawk.as_ref()),
        FleetColumn::Category => text_or_dash(aircraft.last_category.as_ref()),
        FleetColumn::FirstSeen => short_utc(aircraft.first_seen),
        FleetColumn::LastSeen => short_utc(aircraft.last_seen),
        FleetColumn::Polls => fmt::thousands(aircraft.sightings),
        FleetColumn::MaxAlt => max_alt_text(aircraft.max_alt_ft),
        FleetColumn::MaxSpeed => max_speed_text(aircraft.max_gs_kts),
        FleetColumn::MaxRange => fmt::range_nm(aircraft.max_range_nm),
        FleetColumn::Map => String::new(),
    }
}

fn list(
    ui: &mut Ui,
    shared: &SharedState,
    now: Instant,
    tar1090_base: Option<&str>,
    state: &mut FleetState,
) {
    let key = state.query.key();
    let snapshot = shared.fleet_for(&key);
    let snapshot_data = snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.data.is_some());
    let error = snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.last_error.clone());

    if let Some(snapshot) = &snapshot {
        if snapshot.data.is_some() {
            let marker = (key.clone(), snapshot.generation, snapshot.fetched_at);
            if state.last_marker.as_ref() != Some(&marker) {
                state.last_rows = snapshot.data.clone().unwrap_or_default();
                state.last_marker = Some(marker);
            }
        }
    }

    let has_previous = !state.last_rows.is_empty();
    if let Some(error) = &error {
        if snapshot_data || has_previous {
            components::state_note(
                ui,
                "stale",
                &format!("fleet fetch failed ({error}) · showing last good rows"),
                theme::SKY_BLUE,
            );
            ui.space(4.0);
        } else {
            components::state_note(
                ui,
                "empty",
                &format!("No fleet data yet · {error}"),
                theme::FAINT_SLATE,
            );
            return;
        }
    }

    if !snapshot_data && has_previous {
        ui.styled_text(
            "updating results · showing previous rows",
            TextStyle::new(11.0),
            theme::FAINT_SLATE,
        );
    } else if !snapshot_data && error.is_none() {
        components::state_note(
            ui,
            "loading",
            "Waiting for the first fleet poll.",
            theme::FAINT_SLATE,
        );
        return;
    }

    let total = state.last_rows.len();
    let age = snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.age_secs(now))
        .map(|age| format!(" · updated {age}s ago"))
        .unwrap_or_default();
    ui.styled_text(
        &format!("{} aircraft{age}", fmt::thousands(total as u64)),
        TextStyle::new(12.0).weight(Weight::Medium),
        theme::DATA_TEXT,
    );

    if total == 0 {
        let active = !active_filter_labels(&state.query).is_empty();
        let detail = if active {
            "No aircraft match these filters. Clear them to see the whole fleet."
        } else {
            "No aircraft recorded yet. The poller writes a row within 10 s of the first aircraft it hears."
        };
        components::state_note(ui, "empty", detail, theme::FAINT_SLATE);
        return;
    }

    let (page, start, end) = page_state(total, state.page);
    state.page = page;
    let page_rows: Vec<Aircraft> = state.last_rows[start..end].to_vec();
    draw_table(ui, &page_rows, state, tar1090_base);
    draw_pager(ui, state, total, page, start, end);
}

fn draw_table(ui: &mut Ui, rows: &[Aircraft], state: &mut FleetState, tar1090_base: Option<&str>) {
    let width = ui.available_width();
    let layout = FleetLayout::new(width);
    let old_spacing = ui.spacing;
    ui.spacing = 0.0;
    draw_header(ui, &layout, state);
    for row in rows {
        draw_row(ui, &layout, row, state, tar1090_base);
    }
    ui.spacing = old_spacing;
}

fn draw_header(ui: &mut Ui, layout: &FleetLayout, state: &mut FleetState) {
    let rect = ui.allocate(vec2(layout.width, 26.0));
    let (current_sort, current_dir) = {
        let (sort, dir) = state.effective_sort();
        (sort.to_string(), dir.to_string())
    };
    let style = TextStyle::new(9.5).weight(Weight::Semibold);
    {
        let mut painter = ui.painter();
        painter.fill(rect, 0.0, Color::white(0.025));
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            theme::HAIRLINE_STROKE,
        );
    }
    let mut headers = Vec::new();
    for (column, column_width, x) in &layout.columns {
        let cell_rect = Rect::from_min_size(
            vec2(rect.min.x + *x, rect.min.y),
            vec2(*column_width, rect.height()),
        );
        headers.push(column.header());
        if let Some(key) = column.sort_key() {
            let id = ui.make_id(("fleet-sort", key));
            let response = ui.interact(id, cell_rect, Sense::Click);
            ui.ctx.focusable(response.id);
            let active = current_sort == key;
            if response.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if response.clicked {
                toggle_sort(&mut state.query, key);
                ui.ctx.request_repaint();
            }
            let display = if active {
                format!(
                    "{} {}",
                    column.header(),
                    if current_dir == "asc" { "▴" } else { "▾" }
                )
            } else {
                column.header().to_string()
            };
            let text = ui.layout_text(&display, &style);
            {
                let color = if active {
                    theme::SKY_BLUE
                } else {
                    theme::FAINT_SLATE
                };
                ui.painter().text(
                    vec2(cell_rect.min.x, cell_rect.center().y - text.size.y * 0.5),
                    &text,
                    color,
                );
            }
            if let Some(node) = ui.access(response.id, Role::Button, response.rect) {
                node.label(format!("Sort by {}", column.sort_label()));
                if active {
                    node.value(current_dir.clone());
                    node.selected(true);
                }
            }
            ui.focus_ring(response.id, response.rect, Corner::Radius(4.0));
        } else {
            let text = ui.layout_text(column.header(), &style);
            ui.painter().text(
                vec2(cell_rect.min.x, cell_rect.center().y - text.size.y * 0.5),
                &text,
                theme::FAINT_SLATE,
            );
        }
    }
    let header_id = ui.make_id("fleet-table-header");
    if let Some(node) = ui.access(header_id, Role::Label, rect) {
        node.label(format!("fleet table columns: {}", headers.join(", ")));
    }
}

fn draw_row(
    ui: &mut Ui,
    layout: &FleetLayout,
    aircraft: &Aircraft,
    state: &mut FleetState,
    tar1090_base: Option<&str>,
) {
    let row_height = 34.0;
    let rect = ui.allocate(vec2(layout.width, row_height));
    let row_id = ui.make_id(("fleet-row", aircraft.hex.as_str()));
    let response = ui.interact(row_id, rect, Sense::Click);
    ui.ctx.focusable(response.id);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if response.clicked {
        state.profile_hex = Some(aircraft.hex.clone());
        ui.ctx.request_repaint();
    }
    {
        let mut painter = ui.painter();
        if response.hovered {
            painter.fill(rect, 0.0, Color::white(0.035));
        }
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x, rect.max.y - 1.0), vec2(rect.width(), 1.0)),
            0.0,
            Color::white(0.045),
        );
    }

    let mono_style = TextStyle::new(11.0).mono();
    let cell_style = TextStyle::new(11.5);
    for (column, column_width, x) in &layout.columns {
        if *column == FleetColumn::Map {
            continue;
        }
        let text_value = cell_text(aircraft, *column);
        let style = if *column == FleetColumn::Hex {
            &mono_style
        } else {
            &cell_style
        };
        let text = ui.layout_text(&text_value, style);
        let color = if *column == FleetColumn::Hex {
            theme::SKY_BLUE_DIM
        } else if text_value == "-" {
            theme::FAINT_SLATE
        } else {
            theme::DATA_TEXT
        };
        ui.painter().text(
            vec2(rect.min.x + *x, rect.center().y - text.size.y * 0.5),
            &text,
            color,
        );
        let _ = column_width;
    }

    if let Some((_, map_width, map_x)) = layout
        .columns
        .iter()
        .find(|(column, _, _)| *column == FleetColumn::Map)
    {
        let link_rect = Rect::from_min_size(
            vec2(rect.min.x + *map_x, rect.min.y + 6.0),
            vec2(*map_width, row_height - 12.0),
        );
        let url = tar1090_base.and_then(|base| live::tar1090_url(base, &aircraft.hex));
        if let Some(url) = url {
            let link_id = row_id.with("map");
            let link = ui.interact(link_id, link_rect, Sense::Click);
            if link.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let style = TextStyle::new(10.0).weight(Weight::Semibold);
            let text = ui.layout_text("Map", &style);
            {
                let mut painter = ui.painter();
                if link.hovered {
                    painter.fill(link_rect, Corner::Radius(6.0), Color::white(0.06));
                }
                painter.text_centered(link_rect, &text, theme::SKY_BLUE, 1.0);
            }
            if link.clicked {
                ui.ctx.host_commands.push(HostCommand::OpenUrl(url));
            }
            if let Some(node) = ui.access(link_id, Role::Link, link_rect) {
                node.label(format!("Open fleet map for {}", aircraft.hex));
            }
        } else {
            let style = TextStyle::new(10.0);
            let text = ui.layout_text("-", &style);
            ui.painter()
                .text_centered(link_rect, &text, theme::FAINT_SLATE, 1.0);
        }
    }

    if let Some(node) = ui.access(row_id, Role::ListItem, rect) {
        node.label(format!(
            "fleet row {} callsign {} registration {} country {} type {} squawk {} category {} first seen {} last seen {} polls {} max alt {} max speed {} max range {}",
            aircraft.hex,
            cell_text(aircraft, FleetColumn::Callsign),
            text_or_dash(aircraft.registration.as_ref()),
            text_or_dash(aircraft.country.as_ref()),
            text_or_dash(aircraft.typecode.as_ref()),
            text_or_dash(aircraft.last_squawk.as_ref()),
            text_or_dash(aircraft.last_category.as_ref()),
            short_utc(aircraft.first_seen),
            short_utc(aircraft.last_seen),
            fmt::thousands(aircraft.sightings),
            max_alt_text(aircraft.max_alt_ft),
            max_speed_text(aircraft.max_gs_kts),
            fmt::range_nm(aircraft.max_range_nm)
        ));
    }
}

fn draw_pager(
    ui: &mut Ui,
    state: &mut FleetState,
    total: usize,
    page: usize,
    start: usize,
    end: usize,
) {
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    ui.space(6.0);
    ui.horizontal(|ui| {
        let old = ui.spacing;
        ui.spacing = 8.0;
        let prev = ui.add_enabled(page > 1, |ui| ui.add(Button::new("Prev").plain().small()));
        if prev.clicked {
            state.page = page.saturating_sub(1).max(1);
            ui.ctx.request_repaint();
        }
        ui.styled_text(
            &format!(
                "{}-{} of {} · page {} of {}",
                start + 1,
                end,
                fmt::thousands(total as u64),
                page,
                pages
            ),
            TextStyle::new(11.0),
            theme::MUTED_SLATE,
        );
        let next = ui.add_enabled(page < pages, |ui| {
            ui.add(Button::new("Next").plain().small())
        });
        if next.clicked {
            state.page = (page + 1).min(pages);
            ui.ctx.request_repaint();
        }
        ui.spacing = old;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_toggle_matches_server_defaults() {
        let mut query = FleetQuery::default();
        assert_eq!(
            FleetState::default().effective_sort(),
            ("last_seen", "desc")
        );
        toggle_sort(&mut query, "hex");
        assert_eq!(query.sort.as_deref(), Some("hex"));
        assert_eq!(query.dir.as_deref(), Some("asc"));
        toggle_sort(&mut query, "hex");
        assert_eq!(query.dir.as_deref(), Some("desc"));
        toggle_sort(&mut query, "max_alt_ft");
        assert_eq!(query.sort.as_deref(), Some("max_alt_ft"));
        assert_eq!(query.dir.as_deref(), Some("desc"));
        toggle_sort(&mut query, "max_alt_ft");
        assert_eq!(query.dir.as_deref(), Some("asc"));
    }

    #[test]
    fn pagination_bounds_clamp_and_cover_last_page() {
        assert_eq!(page_state(0, 5), (1, 0, 0));
        assert_eq!(page_state(20, 1), (1, 0, 20));
        assert_eq!(page_state(200, 1), (1, 0, 100));
        assert_eq!(page_state(200, 2), (2, 100, 200));
        assert_eq!(page_state(201, 9), (3, 200, 201));
    }

    #[test]
    fn filter_labels_cover_all_active_groups() {
        let query = FleetQuery {
            q: Some("air canada".into()),
            cat: Some("fixed".into()),
            mil: true,
            today: true,
            new7: true,
            interesting: true,
            privacy: true,
            emergency: true,
            regular: true,
            dormant: true,
            alt_min: Some(1000),
            alt_max: Some(40_000),
            country: Some("CA".into()),
            ..FleetQuery::default()
        };
        let labels = active_filter_labels(&query);
        assert_eq!(
            labels,
            vec![
                "“air canada”",
                "Military",
                "Interesting",
                "Privacy",
                "Emergency history",
                "Heard today",
                "New this week",
                "Not seen this week",
                "Regulars",
                "Fixed wing",
                "max altitude ≥ 1000 ft",
                "max altitude ≤ 40000 ft",
                "CA"
            ]
        );

        let mut state = FleetState {
            query,
            search_text: "air canada".into(),
            country_text: "CA".into(),
            alt_min_text: "1000".into(),
            alt_max_text: "40000".into(),
            ..FleetState::default()
        };
        state.page = 3;
        state.clear_all();
        assert_eq!(state.query, FleetQuery::default());
        assert_eq!(state.page, 1);
        assert!(state.search_text.is_empty());
        assert!(state.country_text.is_empty());
        assert!(state.alt_min_text.is_empty());
        assert!(state.alt_max_text.is_empty());
    }

    #[test]
    fn compact_time_and_layout_columns_fit_small_widths() {
        assert_eq!(short_utc(1_797_371_400.36), "12-15 21:50");
        let narrow = FleetLayout::new(432.0);
        assert!(narrow
            .columns
            .iter()
            .any(|(c, _, _)| *c == FleetColumn::Hex));
        assert!(!narrow
            .columns
            .iter()
            .any(|(c, _, _)| *c == FleetColumn::Registration));
        assert!(narrow.columns.iter().any(|(_, width, _)| *width >= 80.0));
        let wide = FleetLayout::new(900.0);
        assert!(wide
            .columns
            .iter()
            .any(|(c, _, _)| *c == FleetColumn::FirstSeen));
        assert!(wide
            .columns
            .iter()
            .any(|(c, _, _)| *c == FleetColumn::Squawk));
    }
}
