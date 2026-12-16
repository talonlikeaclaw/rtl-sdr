//! Colors and rust-glass theme settings derived from `DESIGN.md`.

use rust_glass::prelude::{Color, Theme};

/// Near-black instrument ground.
pub const NIGHT_GROUND: Color = Color::hex(0x070a0f);
/// Deep blue used at the bottom of the backdrop gradient.
pub const NIGHT_BLUE: Color = Color::hex(0x0d1626);
/// Primary data/interaction hue.
pub const SKY_BLUE: Color = Color::hex(0x9ec5e8);
/// Dimmed sky blue for secondary data marks and stale states.
pub const SKY_BLUE_DIM: Color = Color::rgba(158.0 / 255.0, 197.0 / 255.0, 232.0 / 255.0, 0.55);
/// Liveness/improvement hue.
pub const SIGNAL_MINT: Color = Color::hex(0x6ee7b7);
/// Emergency squawk hue.
pub const EMERGENCY_AMBER: Color = Color::hex(0xfbbf24);
/// Headings and primary text.
pub const INSTRUMENT_TEXT: Color = Color::hex(0xe8edf4);
/// Table cell and secondary data text (rgba(232, 237, 244, 0.85)).
pub const DATA_TEXT: Color = Color::rgba(232.0 / 255.0, 237.0 / 255.0, 244.0 / 255.0, 0.85);
/// Panel eyebrows, table headers, axis labels.
pub const FAINT_SLATE: Color = Color::hex(0x8b97a8);
/// Taglines, pill labels, secondary text (rgba(203, 213, 225, 0.6)).
pub const MUTED_SLATE: Color = Color::rgba(0.796_078_4, 0.835_294_1, 0.882_352_9, 0.6);
/// Every border and divider.
pub const HAIRLINE_STROKE: Color = Color::rgba(1.0, 1.0, 1.0, 0.09);
/// Top of a frosted glass surface (rgba(255, 255, 255, 0.055)).
pub const GLASS_TOP: Color = Color::rgba(1.0, 1.0, 1.0, 0.055);
/// Bottom of a frosted glass surface (rgba(255, 255, 255, 0.018)).
pub const GLASS_BOTTOM: Color = Color::rgba(1.0, 1.0, 1.0, 0.018);
/// Recessed background behind tables and charts (rgba(6, 10, 16, 0.32)).
pub const TABLE_WELL: Color = Color::rgba(6.0 / 255.0, 10.0 / 255.0, 16.0 / 255.0, 0.32);
/// Near-opaque glass fallback when reduced transparency is requested.
pub const OPAQUE_SURFACE: Color = Color::rgba(17.0 / 255.0, 26.0 / 255.0, 41.0 / 255.0, 0.98);

/// Panel corner radius from DESIGN.md (`rounded.xl`).
pub const PANEL_RADIUS: f32 = 16.0;
/// Card corner radius from DESIGN.md (`rounded.lg`).
pub const CARD_RADIUS: f32 = 13.0;

/// Applies the dark plane-stats theme to a rust-glass context.
///
/// rust-glass 0.4.0 only exposes accent, materials and font sizes on
/// [`Theme`]; the remaining design tokens are painted explicitly by views.
pub fn configure(theme: &mut Theme) {
    theme.dark = true;
    theme.accent = SKY_BLUE;
    theme.body_size = 13.5;
    theme.caption_size = 11.5;
    theme.title_size = 27.0;
    theme.control_height = 36.0;
    theme.spacing = 10.0;
    theme.glass_tint = 0.22;
}
