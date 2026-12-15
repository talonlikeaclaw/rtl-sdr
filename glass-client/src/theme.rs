//! Colors and rust-glass theme settings derived from `DESIGN.md`.

use rust_glass::prelude::{Color, Theme};

/// Near-black instrument ground.
pub const NIGHT_GROUND: Color = Color::hex(0x070a0f);
/// Deep blue used at the bottom of the backdrop gradient.
pub const NIGHT_BLUE: Color = Color::hex(0x0d1626);
/// Primary data/interaction hue.
pub const SKY_BLUE: Color = Color::hex(0x9ec5e8);
/// Liveness/improvement hue.
pub const SIGNAL_MINT: Color = Color::hex(0x6ee7b7);
/// Emergency squawk hue.
pub const EMERGENCY_AMBER: Color = Color::hex(0xfbbf24);
/// Headings and primary text.
pub const INSTRUMENT_TEXT: Color = Color::hex(0xe8edf4);
/// Panel eyebrows, table headers, axis labels.
pub const FAINT_SLATE: Color = Color::hex(0x8b97a8);
/// Taglines, pill labels, secondary text (rgba(203, 213, 225, 0.6)).
pub const MUTED_SLATE: Color = Color::rgba(0.796_078_4, 0.835_294_1, 0.882_352_9, 0.6);
/// Every border and divider.
pub const HAIRLINE_STROKE: Color = Color::rgba(1.0, 1.0, 1.0, 0.09);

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
