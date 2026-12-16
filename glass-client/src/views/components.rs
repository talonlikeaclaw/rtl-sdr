//! Shared shell painting helpers built from the DESIGN.md tokens.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use crate::state::{OverallStatus, SnapshotStatus};
use crate::theme;
use crate::views::Tab;

/// Paints the static night backdrop with a faint fading instrument grid.
///
/// There is no animated background, so reduced motion needs no extra path.
pub fn paint_backdrop(ctx: &mut Context) {
    let screen = ctx.screen;
    let mut painter = ctx.background();
    painter.gradient(
        screen.expand(64.0),
        0.0,
        theme::NIGHT_GROUND,
        theme::NIGHT_BLUE,
        vec2(0.5, 1.0),
    );

    let step = 72.0;
    let center = screen.center();
    let half_w = (screen.width() * 0.5).max(1.0);
    let half_h = (screen.height() * 0.5).max(1.0);
    let mut x = screen.min.x;
    while x <= screen.max.x {
        let fade = (1.0 - ((x - center.x).abs() / half_w)).clamp(0.0, 1.0);
        let alpha = 0.022 * fade * fade;
        if alpha > 0.002 {
            painter.line(
                vec2(x, screen.min.y),
                vec2(x, screen.max.y),
                1.0,
                Color::white(alpha),
            );
        }
        x += step;
    }
    let mut y = screen.min.y;
    while y <= screen.max.y {
        let fade = (1.0 - ((y - center.y).abs() / half_h)).clamp(0.0, 1.0);
        let alpha = 0.022 * fade * fade;
        if alpha > 0.002 {
            painter.line(
                vec2(screen.min.x, y),
                vec2(screen.max.x, y),
                1.0,
                Color::white(alpha),
            );
        }
        y += step;
    }
}

/// Paints the application header and the global connection status pill.
pub fn header(ctx: &mut Context, rect: Rect, overall: &OverallStatus) {
    region(ctx, "app-header", rect, |ui| {
        let area = ui.allocate(ui.available().size());
        let title_style = TextStyle::new(22.0).weight(Weight::Bold);
        let title = ui.layout_text("plane-stats", &title_style);
        let subtitle_style = TextStyle::new(10.5).weight(Weight::Semibold);
        let subtitle = ui.layout_text("NATIVE FLIGHT DECK", &subtitle_style);
        let text_height = title.size.y + 2.0 + subtitle.size.y;
        let top = area.center().y - text_height * 0.5;
        let left = area.min.x + 4.0;

        {
            let mut painter = ui.painter();
            painter.text(vec2(left, top), &title, theme::INSTRUMENT_TEXT);
            painter.text(
                vec2(left, top + title.size.y + 2.0),
                &subtitle,
                theme::FAINT_SLATE,
            );
        }
        let title_id = ui.make_id("header-title");
        if let Some(node) = ui.access(
            title_id,
            Role::Heading,
            Rect::from_min_size(vec2(left, top), title.size),
        ) {
            node.label("plane-stats");
        }
        let subtitle_id = ui.make_id("header-subtitle");
        if let Some(node) = ui.access(
            subtitle_id,
            Role::Label,
            Rect::from_min_size(vec2(left, top + title.size.y + 2.0), subtitle.size),
        ) {
            node.label("native flight deck");
        }

        let pill_text = overall.pill_text();
        let pill_style = TextStyle::new(12.0).weight(Weight::Semibold);
        let pill_layout = ui.layout_text(&pill_text, &pill_style);
        let dot = 7.0;
        let pad = 12.0;
        let gap = 8.0;
        let pill_h = 28.0;
        let pill_w = pad * 2.0 + dot + gap + pill_layout.size.x;
        let pill_rect = Rect::from_min_size(
            vec2(area.max.x - pill_w - 4.0, area.center().y - pill_h * 0.5),
            vec2(pill_w, pill_h),
        );
        paint_status_pill(ui, pill_rect, &pill_layout, overall.status, &pill_text);

        // Runway centerline divider under the header.
        let divider_y = area.max.y - 0.5;
        let mut x = area.min.x + 4.0;
        let mut painter = ui.painter();
        while x + 5.0 < area.max.x {
            painter.line(
                vec2(x, divider_y),
                vec2((x + 5.0).min(area.max.x), divider_y),
                1.0,
                theme::HAIRLINE_STROKE,
            );
            x += 12.0;
        }
    });
}

fn paint_status_pill(
    ui: &mut Ui,
    rect: Rect,
    layout: &std::rc::Rc<rust_glass::text::TextLayout>,
    status: SnapshotStatus,
    pill_text: &str,
) {
    let dot_color = match status {
        SnapshotStatus::Connected => theme::SIGNAL_MINT,
        SnapshotStatus::Stale => theme::SKY_BLUE,
        SnapshotStatus::Offline | SnapshotStatus::Loading => theme::FAINT_SLATE,
    };
    let (top, bottom) = if ui.ctx.theme.reduce_transparency {
        (theme::OPAQUE_SURFACE, theme::OPAQUE_SURFACE)
    } else {
        (theme::GLASS_TOP, theme::GLASS_BOTTOM)
    };
    {
        let mut painter = ui.painter();
        painter.gradient(rect, Corner::Capsule, top, bottom, vec2(0.5, 1.0));
        painter.stroke(rect, Corner::Capsule, 1.0, theme::HAIRLINE_STROKE);
        let dot_center = vec2(rect.min.x + 12.0 + 3.5, rect.center().y);
        painter.fill(
            Rect::from_center_size(dot_center, Vec2::splat(7.0)),
            Corner::Capsule,
            dot_color,
        );
        painter.text(
            vec2(
                rect.min.x + 12.0 + 7.0 + 8.0,
                rect.center().y - layout.size.y * 0.5,
            ),
            layout,
            theme::INSTRUMENT_TEXT,
        );
    }
    let id = ui.make_id("status-pill");
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label(format!("connection status: {pill_text}"));
    }
}

/// Draws the sidebar navigation tabs and updates `active` on click.
pub fn nav(ui: &mut Ui, active: &mut Tab) -> bool {
    let mut changed = false;
    eyebrow(ui, "navigation");
    ui.space(6.0);
    let old_spacing = ui.spacing;
    ui.spacing = 2.0;
    let count = Tab::ALL.len() as f32;
    let gap = 2.0;
    let row_h = ((ui.available_height() - gap * (count - 1.0)) / count).clamp(26.0, 34.0);
    let width = ui.available_width();
    for tab in Tab::ALL {
        let response = ui.allocate_response(vec2(width, row_h), Sense::Press);
        ui.ctx.focusable(response.id);
        let selected = *active == tab;
        if let Some(node) = ui.access(response.id, Role::Tab, response.rect) {
            node.label(tab.label()).selected(selected);
        }
        if response.clicked {
            *active = tab;
            changed = true;
        }
        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let fill = if selected {
            Color::white(0.085)
        } else if response.hovered {
            Color::white(0.04)
        } else {
            Color::TRANSPARENT
        };
        let style = TextStyle::new(13.5).weight(if selected {
            Weight::Semibold
        } else {
            Weight::Medium
        });
        let layout = ui.layout_text(tab.label(), &style);
        let text_color = if selected {
            theme::INSTRUMENT_TEXT
        } else {
            theme::MUTED_SLATE
        };
        {
            let mut painter = ui.painter();
            if fill.a > 0.0 {
                painter.fill(response.rect, Corner::Radius(10.0), fill);
            }
            if selected {
                let tick = Rect::from_min_size(
                    vec2(response.rect.min.x, response.rect.center().y - 8.0),
                    vec2(2.0, 16.0),
                );
                painter.fill(tick, 1.0, theme::SKY_BLUE);
            }
            painter.text(
                vec2(
                    response.rect.min.x + 14.0,
                    response.rect.center().y - layout.size.y * 0.5,
                ),
                &layout,
                text_color,
            );
        }
        ui.focus_ring(response.id, response.rect, Corner::Radius(10.0));
    }
    ui.spacing = old_spacing;
    if changed {
        ui.ctx.request_repaint();
    }
    changed
}

/// Draws an uppercase panel eyebrow with the 2 px sky-blue accent tick.
pub fn eyebrow(ui: &mut Ui, text: &str) {
    let upper = text.to_ascii_uppercase();
    let style = TextStyle::new(11.0).weight(Weight::Semibold);
    let layout = ui.layout_text(&upper, &style);
    let height = layout.size.y.max(13.0);
    let rect = ui.allocate(vec2(10.0 + layout.size.x, height));
    {
        let mut painter = ui.painter();
        painter.fill(
            Rect::from_min_size(
                vec2(rect.min.x, rect.center().y - height * 0.5),
                vec2(2.0, height),
            ),
            1.0,
            theme::SKY_BLUE,
        );
        painter.text(
            vec2(rect.min.x + 10.0, rect.center().y - layout.size.y * 0.5),
            &layout,
            theme::FAINT_SLATE,
        );
    }
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label(upper);
    }
}

/// Draws a full-width loading, empty, or stale note.
pub fn state_note(ui: &mut Ui, kind: &str, detail: &str, color: Color) {
    let visible = format!("{kind} · {detail}");
    let width = ui.available_width();
    let style = TextStyle::new(12.0)
        .weight(Weight::Medium)
        .wrap((width - 36.0).max(40.0));
    let layout = ui.layout_text(&visible, &style);
    let height = (layout.size.y + 16.0).max(32.0);
    let rect = ui.allocate(vec2(width, height));
    let fill = if ui.ctx.theme.reduce_transparency {
        theme::OPAQUE_SURFACE
    } else {
        theme::TABLE_WELL
    };
    {
        let mut painter = ui.painter();
        painter.fill(rect, Corner::Radius(10.0), fill);
        painter.stroke(rect, Corner::Radius(10.0), 1.0, theme::HAIRLINE_STROKE);
        let dot_center = vec2(rect.min.x + 16.0, rect.center().y);
        painter.fill(
            Rect::from_center_size(dot_center, Vec2::splat(7.0)),
            Corner::Capsule,
            color,
        );
        painter.text(
            vec2(rect.min.x + 28.0, rect.center().y - layout.size.y * 0.5),
            &layout,
            theme::DATA_TEXT,
        );
    }
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label(format!("state: {kind}"));
        node.value(detail);
    }
}

/// Wraps content in a frosted glass card using the theme material.
pub fn glass_card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let material = ui.ctx.theme.regular;
    ui.glass_panel(material, f)
}

/// One summary card value.
pub struct StatCard {
    pub label: String,
    pub value: String,
    pub unit: String,
    pub note: Option<String>,
}

/// Draws a glass stat card with a label, a numeral carrying its unit, and an
/// optional supporting line.
pub fn stat_card(ui: &mut Ui, card: &StatCard) {
    let width = ui.available_width();
    let pad = 14.0;
    let text_width = (width - 28.0).max(40.0);
    let label_style = TextStyle::new(10.0).weight(Weight::Semibold);
    let value_style = TextStyle::new(20.0).weight(Weight::Semibold);
    let unit_style = TextStyle::new(10.5).weight(Weight::Medium);
    let note_style = TextStyle::new(10.5).wrap(text_width);
    let label_layout = ui.layout_text(&card.label.to_ascii_uppercase(), &label_style);
    let value_layout = ui.layout_text(&card.value, &value_style);
    let unit_layout = (!card.unit.is_empty()).then(|| ui.layout_text(&card.unit, &unit_style));
    let note_layout = card
        .note
        .as_ref()
        .map(|note| ui.layout_text(note, &note_style));
    let mut height = pad + label_layout.size.y + 5.0 + value_layout.size.y + pad;
    if let Some(note) = &note_layout {
        height += 3.0 + note.size.y;
    }
    let rect = ui.allocate(vec2(width, height.max(76.0)));
    let (top, bottom) = if ui.ctx.theme.reduce_transparency {
        (theme::OPAQUE_SURFACE, theme::OPAQUE_SURFACE)
    } else {
        (theme::GLASS_TOP, theme::GLASS_BOTTOM)
    };
    {
        let mut painter = ui.painter();
        painter.gradient(
            rect,
            Corner::Radius(theme::CARD_RADIUS),
            top,
            bottom,
            vec2(0.5, 1.0),
        );
        painter.stroke(
            rect,
            Corner::Radius(theme::CARD_RADIUS),
            1.0,
            theme::HAIRLINE_STROKE,
        );
        painter.fill(
            Rect::from_min_size(vec2(rect.min.x + 14.0, rect.min.y + pad), vec2(2.0, 10.0)),
            1.0,
            theme::SKY_BLUE,
        );
        painter.text(
            vec2(rect.min.x + 22.0, rect.min.y + pad),
            &label_layout,
            theme::FAINT_SLATE,
        );
        let value_pos = vec2(
            rect.min.x + pad,
            rect.min.y + pad + label_layout.size.y + 5.0,
        );
        painter.text(value_pos, &value_layout, theme::INSTRUMENT_TEXT);
        if let Some(unit) = &unit_layout {
            painter.text(
                vec2(
                    value_pos.x + value_layout.size.x + 4.0,
                    value_pos.y + value_layout.size.y - unit.size.y - 2.0,
                ),
                unit,
                theme::MUTED_SLATE,
            );
        }
        if let Some(note) = &note_layout {
            painter.text(
                vec2(rect.min.x + pad, rect.min.y + height - pad - note.size.y),
                note,
                theme::FAINT_SLATE,
            );
        }
    }
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label(format!("{}: {} {}", card.label, card.value, card.unit));
        if let Some(note) = &card.note {
            node.value(note.clone());
        }
    }
}

/// Lays out stat cards in a responsive grid.
pub fn stat_grid(ui: &mut Ui, cards: &[StatCard]) {
    let width = ui.available_width();
    let columns = if width >= 600.0 {
        4
    } else if width >= 420.0 {
        2
    } else {
        1
    };
    for chunk in cards.chunks(columns) {
        ui.grid(columns, 10.0, |ui, index| {
            if let Some(card) = chunk.get(index) {
                stat_card(ui, card);
            }
        });
        ui.space(2.0);
    }
}

/// Lays out key/value items in a responsive grid.
pub fn kv_grid(ui: &mut Ui, items: &[(String, String)]) {
    let width = ui.available_width();
    let columns = if width >= 600.0 { 3 } else { 2 };
    for chunk in items.chunks(columns) {
        ui.grid(columns, 12.0, |ui, index| {
            if let Some((key, value)) = chunk.get(index) {
                kv_cell(ui, key, value);
            }
        });
        ui.space(2.0);
    }
}

fn kv_cell(ui: &mut Ui, key: &str, value: &str) {
    let width = ui.available_width();
    let key_style = TextStyle::new(10.0).weight(Weight::Semibold).wrap(width);
    let value_style = TextStyle::new(12.0).wrap(width);
    let key_layout = ui.layout_text(&key.to_ascii_uppercase(), &key_style);
    let value_layout = ui.layout_text(value, &value_style);
    let height = key_layout.size.y + 4.0 + value_layout.size.y;
    let rect = ui.allocate(vec2(width, height));
    {
        let mut painter = ui.painter();
        painter.text(rect.min, &key_layout, theme::FAINT_SLATE);
        painter.text(
            vec2(rect.min.x, rect.min.y + key_layout.size.y + 4.0),
            &value_layout,
            theme::DATA_TEXT,
        );
    }
    let id = ui.next_id();
    if let Some(node) = ui.access(id, Role::Label, rect) {
        node.label(format!("{key}: {value}"));
    }
}
