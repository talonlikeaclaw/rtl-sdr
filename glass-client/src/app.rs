//! App shell. Navigation and full dashboard screens arrive in Checkpoints 5+.
//! This skeleton still reads only the stats snapshot and requests a 1 Hz
//! repaint while a relative age is visible.

use std::time::{Duration, Instant};

use rust_glass::accessibility::Role;
use rust_glass::prelude::*;

use crate::state::{SharedState, SnapshotStatus};
use crate::theme;

/// Root application state.
pub struct GlassClient {
    clicks: u32,
    shared: SharedState,
    reduce_motion: bool,
    reduce_transparency: bool,
}

impl Default for GlassClient {
    fn default() -> Self {
        Self::new(SharedState::new(), false, false)
    }
}

impl GlassClient {
    /// Creates the app with shared state and theme accessibility flags.
    pub fn new(shared: SharedState, reduce_motion: bool, reduce_transparency: bool) -> Self {
        Self {
            clicks: 0,
            shared,
            reduce_motion,
            reduce_transparency,
        }
    }

    /// Number of smoke-button presses, exposed for the headless E2E test.
    pub fn clicks(&self) -> u32 {
        self.clicks
    }
}

impl App for GlassClient {
    fn setup(&mut self, ctx: &mut Context) {
        theme::configure(&mut ctx.theme);
        ctx.theme.reduce_motion = self.reduce_motion;
        ctx.theme.reduce_transparency = self.reduce_transparency;
        if let Some(waker) = ctx.waker() {
            self.shared.set_waker(Some(waker));
        }
    }

    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        self.shared.acknowledge_frame();
        let snapshot = self.shared.stats();
        let now = Instant::now();

        let screen = ctx.screen;
        ctx.background().gradient(
            screen.expand(64.0),
            0.0,
            theme::NIGHT_GROUND,
            theme::NIGHT_BLUE,
            vec2(0.5, 1.0),
        );

        let panel = Rect::from_center_size(screen.center(), vec2(620.0, 280.0));
        Panel::new("checkpoint-1", panel)
            .corner(Corner::Radius(16.0))
            .padding(22.0)
            .show(ctx, |ui| {
                ui.heading("glass-client");
                ui.styled_text(
                    "native flight deck - checkpoint 2 walking skeleton",
                    TextStyle::new(12.0).weight(Weight::Semibold),
                    theme::FAINT_SLATE,
                );
                ui.space(8.0);

                // Custom-painted token label proves the painter + colour path.
                let area = ui.allocate(vec2(240.0, 18.0));
                let style = TextStyle::new(11.5).weight(Weight::Semibold);
                let layout = ui.layout_text("SIGNAL MINT  #6ee7b7", &style);
                ui.painter().text(area.min, &layout, theme::SIGNAL_MINT);
                let id = ui.make_id("mint-token");
                if let Some(node) = ui.access(id, Role::Label, area) {
                    node.label("signal mint token");
                }

                match (&snapshot.data, &snapshot.last_error) {
                    (Some(stats), _) => {
                        ui.label(&format!("all-time aircraft: {}", stats.total_aircraft));
                        if let Some(age) = snapshot.age_secs(now) {
                            ui.styled_text(
                                &format!("stats age: {age}s ({})", snapshot.status().label()),
                                TextStyle::new(11.5),
                                theme::FAINT_SLATE,
                            );
                        }
                        if let Some(error) = &snapshot.last_error {
                            ui.styled_text(
                                &format!("last stats error: {error}"),
                                TextStyle::new(11.5),
                                theme::FAINT_SLATE,
                            );
                        }
                    }
                    (None, Some(error)) => {
                        ui.label(&format!("stats error: {error}"));
                        if snapshot.status() == SnapshotStatus::Offline {
                            ui.styled_text(
                                "stats status: offline",
                                TextStyle::new(11.5),
                                theme::FAINT_SLATE,
                            );
                        }
                    }
                    (None, None) => {
                        ui.label("stats: waiting for data");
                    }
                }

                ui.label(&format!("button presses: {}", self.clicks));
                if ui.button("Smoke test").clicked() {
                    self.clicks += 1;
                }
            });

        if snapshot.data.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}
