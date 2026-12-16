//! Shell screens. Real dashboard views replace the placeholders in later checkpoints.

pub mod components;
pub mod fleet;
pub mod live;
pub mod overview;
pub mod profile;

use std::time::Instant;

use rust_glass::prelude::*;

use crate::state::{OverallStatus, SharedState, SnapshotStatus};
use crate::theme;

/// Cross-screen UI state that must survive frames and tab switches.
#[derive(Debug, Default)]
pub struct ViewState {
    /// Fleet search, filters, paging, and selected profile.
    pub fleet: fleet::FleetState,
    /// Selected type designator for the Types profile.
    pub selected_type: Option<String>,
}

/// Navigation actions raised by a screen during a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenAction {
    /// Open the native type profile for a designator.
    OpenTypeProfile(String),
}

/// Top-level screens reachable from the navigation shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Live,
    Fleet,
    Today,
    Activity,
    Records,
    Countries,
    Coverage,
    Types,
    Feed,
}

impl Tab {
    /// Navigation order.
    pub const ALL: [Tab; 10] = [
        Tab::Overview,
        Tab::Live,
        Tab::Fleet,
        Tab::Today,
        Tab::Activity,
        Tab::Records,
        Tab::Countries,
        Tab::Coverage,
        Tab::Types,
        Tab::Feed,
    ];

    /// Visible tab and page title.
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Live => "Live",
            Self::Fleet => "Fleet",
            Self::Today => "Today",
            Self::Activity => "Activity",
            Self::Records => "Records",
            Self::Countries => "Countries",
            Self::Coverage => "Coverage",
            Self::Types => "Types",
            Self::Feed => "Feed",
        }
    }

    /// One-line description shown under the page title.
    pub fn tagline(self) -> &'static str {
        match self {
            Self::Overview => "Today's totals, live overhead, feeder and emergencies.",
            Self::Live => "Aircraft overhead right now, refreshed at 1 Hz.",
            Self::Fleet => "Searchable, filterable aircraft fleet.",
            Self::Today => "Daily digest and hourly traffic.",
            Self::Activity => "Heatmap and activity charts.",
            Self::Records => "All-time records and milestones.",
            Self::Countries => "Countries heard and best ranges.",
            Self::Coverage => "Coverage gaps and the polar range plot.",
            Self::Types => "Aircraft type catalogue and profiles.",
            Self::Feed => "Feeder and network status.",
        }
    }

    /// Endpoint backing this screen.
    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Overview => "/api/stats",
            Self::Live => "/data/aircraft.json + /api/live",
            Self::Fleet => "/api/aircraft",
            Self::Today => "/api/today",
            Self::Activity => "/api/activity",
            Self::Records => "/api/records",
            Self::Countries => "/api/countries",
            Self::Coverage => "/api/coverage + /api/polar",
            Self::Types => "/api/types",
            Self::Feed => "/api/feed",
        }
    }

    /// Placeholder note until the screen is built.
    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Overview => "Overview is implemented.",
            Self::Live => "Live traffic is implemented.",
            Self::Fleet => "Fleet is implemented.",
            Self::Today => "The daily digest and hour histogram arrive in Checkpoint 8.",
            Self::Activity => "The heatmap and activity charts arrive in Checkpoint 8.",
            Self::Records => "The records table arrives in Checkpoint 8.",
            Self::Countries => "The countries table arrives in Checkpoint 8.",
            Self::Coverage => "Coverage rows and the polar range plot arrive in Checkpoint 8.",
            Self::Types => "The type grid and type profile arrive in Checkpoint 8.",
            Self::Feed => "Feeder and network details arrive in Checkpoint 8.",
        }
    }
}

/// Draws the active screen inside the content panel.
pub fn draw_screen(
    ui: &mut Ui,
    tab: Tab,
    overall: &OverallStatus,
    shared: &SharedState,
    now: Instant,
    tar1090_base: Option<&str>,
    state: &mut ViewState,
) -> Option<ScreenAction> {
    ui.heading(tab.label());
    ui.styled_text(
        tab.tagline(),
        TextStyle::new(12.0).weight(Weight::Medium),
        theme::MUTED_SLATE,
    );
    ui.space(8.0);

    match overall.status {
        SnapshotStatus::Loading => {
            components::state_note(
                ui,
                "loading",
                "Waiting for the first poll from the Pi.",
                theme::FAINT_SLATE,
            );
            ui.space(8.0);
        }
        SnapshotStatus::Offline => {
            let detail = match &overall.last_error {
                Some(error) => format!("No data yet · {error}"),
                None => "No data yet · waiting for a successful poll.".to_string(),
            };
            components::state_note(ui, "empty", &detail, theme::FAINT_SLATE);
            ui.space(8.0);
        }
        SnapshotStatus::Stale => {
            let age = overall.age_secs.unwrap_or(0);
            let detail = match &overall.last_error {
                Some(error) => format!("Some endpoints failed ({error}) · last success {age}s ago"),
                None => format!("Some endpoints failed · last success {age}s ago"),
            };
            components::state_note(ui, "stale", &detail, theme::SKY_BLUE);
            ui.space(8.0);
        }
        SnapshotStatus::Connected => {}
    }

    match tab {
        Tab::Overview => {
            overview::draw(ui, shared, now, tar1090_base);
            None
        }
        Tab::Live => {
            live::draw(ui, shared, now, tar1090_base);
            None
        }
        Tab::Fleet => fleet::draw(ui, shared, now, tar1090_base, &mut state.fleet),
        _ => {
            ScrollArea::new().id("placeholder-scroll").show(ui, |ui| {
                components::glass_card(ui, |ui| {
                    components::eyebrow(ui, &format!("{} screen", tab.label()));
                    ui.label(tab.placeholder());
                    ui.styled_text(
                        &format!("source: {}", tab.endpoint()),
                        TextStyle::new(11.5),
                        theme::FAINT_SLATE,
                    );
                });
            });
            None
        }
    }
}
