//! App shell. Checkpoint 1 is a minimal skeleton that proves the rendering
//! and accessibility path; networking and navigation arrive in later
//! checkpoints.

use rust_glass::accessibility::Role;
use rust_glass::prelude::*;

use crate::theme;

/// Root application state.
#[derive(Default)]
pub struct GlassClient {
    clicks: u32,
}

impl GlassClient {
    /// Number of smoke-button presses, exposed for the headless E2E test.
    pub fn clicks(&self) -> u32 {
        self.clicks
    }
}

impl App for GlassClient {
    fn setup(&mut self, ctx: &mut Context) {
        theme::configure(&mut ctx.theme);
    }

    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        let screen = ctx.screen;
        ctx.background().gradient(
            screen.expand(64.0),
            0.0,
            theme::NIGHT_GROUND,
            theme::NIGHT_BLUE,
            vec2(0.5, 1.0),
        );

        let panel = Rect::from_center_size(screen.center(), vec2(620.0, 260.0));
        Panel::new("checkpoint-1", panel)
            .corner(Corner::Radius(16.0))
            .padding(22.0)
            .show(ctx, |ui| {
                ui.heading("glass-client");
                ui.styled_text(
                    "native flight deck - checkpoint 1 skeleton",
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

                ui.label(&format!("button presses: {}", self.clicks));
                if ui.button("Smoke test").clicked() {
                    self.clicks += 1;
                }
            });
    }
}
