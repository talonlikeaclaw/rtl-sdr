//! Dashboard shell: static backdrop, header status pill, sidebar navigation,
//! content panel, and 1 Hz age repaint while a last-success age is visible.

use std::time::{Duration, Instant};

use rust_glass::prelude::*;

use crate::state::{Demand, SharedState};
use crate::theme;
use crate::views::{self, components, ScreenAction, Tab, ViewState};

const MARGIN: f32 = 16.0;
const HEADER_HEIGHT: f32 = 48.0;
const BODY_GAP: f32 = 12.0;

/// Root application state.
pub struct GlassClient {
    active_tab: Tab,
    shared: SharedState,
    reduce_motion: bool,
    reduce_transparency: bool,
    tar1090_url: Option<String>,
    view_state: ViewState,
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
            active_tab: Tab::Overview,
            shared,
            reduce_motion,
            reduce_transparency,
            tar1090_url: None,
            view_state: ViewState::default(),
        }
    }

    /// Sets the tar1090 base URL used for live-map links.
    pub fn with_tar1090_url(mut self, base: impl Into<String>) -> Self {
        self.tar1090_url = Some(base.into().trim_end_matches('/').to_string());
        self
    }

    /// Currently selected navigation tab.
    pub fn active_tab(&self) -> Tab {
        self.active_tab
    }

    /// Reconciles the poller demand with the visible screen.
    fn sync_demand(&self) {
        let mut demand = Demand::default();
        match self.active_tab {
            Tab::Fleet => {
                if let Some(hex) = &self.view_state.fleet.profile_hex {
                    demand.aircraft_profile = Some(hex.clone());
                } else {
                    demand.fleet = Some(self.view_state.fleet.query.clone());
                }
            }
            Tab::Types => {
                demand.type_profile = self.view_state.selected_type.clone();
            }
            _ => {}
        }
        self.shared.set_demand(demand);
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
        let now = Instant::now();
        let overall = self.shared.overall_status(now);

        components::paint_backdrop(ctx);
        let screen = ctx.screen;

        let header_rect = Rect::from_min_size(
            vec2(MARGIN, MARGIN),
            vec2((screen.width() - 2.0 * MARGIN).max(0.0), HEADER_HEIGHT),
        );
        components::header(ctx, header_rect, &overall);

        let body_top = header_rect.max.y + 6.0;
        let body_height = (screen.height() - body_top - MARGIN).max(0.0);
        let sidebar_width = (screen.width() * 0.22).clamp(168.0, 208.0);
        let sidebar_rect =
            Rect::from_min_size(vec2(MARGIN, body_top), vec2(sidebar_width, body_height));
        let content_left = sidebar_rect.max.x + BODY_GAP;
        let content_rect = Rect::from_min_size(
            vec2(content_left, body_top),
            vec2(
                (screen.width() - MARGIN - content_left).max(0.0),
                body_height,
            ),
        );

        Panel::new("sidebar", sidebar_rect)
            .corner(Corner::Radius(theme::PANEL_RADIUS))
            .padding(12.0)
            .show(ctx, |ui| {
                components::nav(ui, &mut self.active_tab);
            });

        if self.active_tab != Tab::Fleet {
            self.view_state.fleet.profile_hex = None;
        }

        let active_tab = self.active_tab;
        let tar_url = self.tar1090_url.as_deref();
        let shared = &self.shared;
        let view_state = &mut self.view_state;
        let mut action = None;
        Panel::new("content", content_rect)
            .corner(Corner::Radius(theme::PANEL_RADIUS))
            .padding(20.0)
            .show(ctx, |ui| {
                action =
                    views::draw_screen(ui, active_tab, &overall, shared, now, tar_url, view_state);
            });

        if let Some(action) = action {
            match action {
                ScreenAction::OpenTypeProfile(code) => {
                    self.view_state.selected_type = Some(code);
                    self.active_tab = Tab::Types;
                }
            }
        }
        self.sync_demand();

        if overall.age_secs.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}
