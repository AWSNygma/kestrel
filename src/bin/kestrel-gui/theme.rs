//! Colours and visual style.

use egui::{Color32, CornerRadius, Stroke, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x16, 0x18, 0x1d);
pub const PANEL: Color32 = Color32::from_rgb(0x1e, 0x21, 0x28);
pub const CARD: Color32 = Color32::from_rgb(0x25, 0x29, 0x31);
pub const CARD_ACTIVE: Color32 = Color32::from_rgb(0x2b, 0x3a, 0x52);
pub const GRID: Color32 = Color32::from_rgb(0x33, 0x37, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xec);
pub const DIM: Color32 = Color32::from_rgb(0x8b, 0x91, 0x9c);
pub const ACCENT: Color32 = Color32::from_rgb(0x5a, 0xb0, 0xff);

pub const CPU: Color32 = Color32::from_rgb(0x6c, 0xd0, 0x8c);
pub const CPU_SYS: Color32 = Color32::from_rgb(0xf0, 0x6e, 0x6e);
pub const MEM: Color32 = Color32::from_rgb(0xf2, 0xb4, 0x4c);
pub const MEM_WIRED: Color32 = Color32::from_rgb(0xf0, 0x6e, 0x6e);
pub const MEM_COMPRESSED: Color32 = Color32::from_rgb(0xb3, 0x8b, 0xf7);
pub const MEM_CACHED: Color32 = Color32::from_rgb(0x5b, 0x8d, 0xc9);
pub const POWER: Color32 = Color32::from_rgb(0xff, 0xd1, 0x5c);
pub const GPU: Color32 = Color32::from_rgb(0xd5, 0x7f, 0xf0);
pub const NET_RX: Color32 = Color32::from_rgb(0x5a, 0xc8, 0xfa);
pub const NET_TX: Color32 = Color32::from_rgb(0xff, 0x7a, 0xc6);
pub const DISK_R: Color32 = Color32::from_rgb(0x6c, 0xd0, 0x8c);
pub const DISK_W: Color32 = Color32::from_rgb(0xff, 0x95, 0x5c);
pub const TEMP: Color32 = Color32::from_rgb(0xff, 0x8a, 0x5c);
pub const OK: Color32 = Color32::from_rgb(0x6c, 0xd0, 0x8c);
pub const WARN: Color32 = Color32::from_rgb(0xf2, 0xc1, 0x4c);
pub const CRIT: Color32 = Color32::from_rgb(0xf0, 0x5e, 0x5e);

/// Green -> yellow -> red by a 0..1 level.
pub fn level(frac: f64) -> Color32 {
    if frac >= 0.85 {
        CRIT
    } else if frac >= 0.6 {
        WARN
    } else {
        OK
    }
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn apply(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = BG;
    v.faint_bg_color = Color32::from_rgb(0x22, 0x25, 0x2c);
    v.selection.bg_fill = Color32::from_rgb(0x2d, 0x5a, 0x8c);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = ACCENT;
    v.window_corner_radius = CornerRadius::same(10);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, GRID);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 4.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
    });
}
