//! Custom painted widgets: area graphs, meters, stacked bars, metric cards.

use egui::{
    Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, Ui,
    Vec2,
};

use crate::theme;
use kestrel::history::Series;

/// Filled area graph of the newest samples that fit, newest at the right.
pub fn area_graph(
    ui: &mut Ui,
    size: Vec2,
    series: &[(&Series, Color32)],
    max: f64,
    label: Option<&str>,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    paint_area_graph(ui, rect, series, max, label);
    resp
}

pub fn paint_area_graph(
    ui: &Ui,
    rect: Rect,
    series: &[(&Series, Color32)],
    max: f64,
    label: Option<&str>,
) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), theme::BG);
    // Light horizontal guides.
    for i in 1..4 {
        let y = rect.top() + rect.height() * i as f32 / 4.0;
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, theme::with_alpha(theme::GRID, 90)),
        );
    }
    let max = if max > 0.0 { max } else { 1.0 };
    let step = 2.0f32; // px per sample
    let n = ((rect.width() / step) as usize).max(2);
    for (s, color) in series {
        let vals: Vec<f64> = s.tail(n).collect();
        if vals.len() < 2 {
            continue;
        }
        let x0 = rect.right() - (vals.len() - 1) as f32 * step;
        let pt = |i: usize, v: f64| {
            let f = (v / max).clamp(0.0, 1.0) as f32;
            Pos2::new(
                x0 + i as f32 * step,
                rect.bottom() - f * (rect.height() - 2.0),
            )
        };
        let mut mesh = Mesh::default();
        let fill = theme::with_alpha(*color, 60);
        for (i, &v) in vals.iter().enumerate() {
            let top = pt(i, v);
            mesh.colored_vertex(top, fill);
            mesh.colored_vertex(
                Pos2::new(top.x, rect.bottom()),
                theme::with_alpha(*color, 10),
            );
            if i > 0 {
                let b = (i * 2) as u32;
                mesh.add_triangle(b - 2, b - 1, b);
                mesh.add_triangle(b - 1, b, b + 1);
            }
        }
        p.add(Shape::mesh(mesh));
        let line: Vec<Pos2> = vals.iter().enumerate().map(|(i, &v)| pt(i, v)).collect();
        p.add(Shape::line(line, Stroke::new(1.5, *color)));
    }
    if let Some(l) = label {
        p.text(
            rect.left_top() + Vec2::new(6.0, 4.0),
            Align2::LEFT_TOP,
            l,
            FontId::proportional(11.0),
            theme::DIM,
        );
    }
}

/// Horizontal meter bar with a value label drawn inside.
pub fn meter(ui: &mut Ui, size: Vec2, frac: f64, color: Color32, text: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(4), theme::BG);
    let f = if frac.is_finite() {
        frac.clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    if f > 0.0 {
        let fill = Rect::from_min_size(rect.min, Vec2::new(rect.width() * f, rect.height()));
        p.rect_filled(fill, CornerRadius::same(4), theme::with_alpha(color, 200));
    }
    if !text.is_empty() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.0),
            theme::TEXT,
        );
    }
    resp
}

/// Bar made of coloured segments (fractions of the full width).
pub fn stacked_bar(ui: &mut Ui, size: Vec2, segments: &[(f64, Color32)]) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(4), theme::BG);
    let mut x = rect.left();
    for &(frac, color) in segments {
        let w = (frac.max(0.0) as f32) * rect.width();
        if w <= 0.0 {
            continue;
        }
        let r = Rect::from_min_max(
            Pos2::new(x, rect.top()),
            Pos2::new((x + w).min(rect.right()), rect.bottom()),
        );
        p.rect_filled(r, CornerRadius::ZERO, color);
        x += w;
    }
    resp
}

/// Colour swatch + label + value, for legends.
pub fn legend(ui: &mut Ui, color: Color32, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(2), color);
        ui.label(egui::RichText::new(label).color(theme::DIM));
        ui.label(egui::RichText::new(value).color(theme::TEXT));
    });
}

/// A clickable summary card: title, big value, subtitle, sparkline.
pub struct Card<'a> {
    pub title: &'a str,
    pub value: String,
    pub sub: String,
    pub series: Vec<(&'a Series, Color32)>,
    pub max: f64,
    pub active: bool,
    pub hint: &'a str,
}

pub fn card(ui: &mut Ui, width: f32, c: Card) -> Response {
    let height = 92.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter_at(rect);
    let bg = if c.active {
        theme::CARD_ACTIVE
    } else if hovered {
        Color32::from_rgb(0x2c, 0x31, 0x3b)
    } else {
        theme::CARD
    };
    p.rect_filled(rect, CornerRadius::same(10), bg);
    if c.active {
        p.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.5, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    let pad = 10.0;
    p.text(
        rect.left_top() + Vec2::new(pad, 8.0),
        Align2::LEFT_TOP,
        c.title,
        FontId::proportional(12.0),
        theme::DIM,
    );
    p.text(
        rect.left_top() + Vec2::new(pad, 24.0),
        Align2::LEFT_TOP,
        &c.value,
        FontId::proportional(20.0),
        theme::TEXT,
    );
    p.text(
        rect.left_top() + Vec2::new(pad, 50.0),
        Align2::LEFT_TOP,
        &c.sub,
        FontId::proportional(11.0),
        theme::DIM,
    );
    if c.active {
        p.text(
            rect.right_top() + Vec2::new(-pad, 8.0),
            Align2::RIGHT_TOP,
            "sorted ▼",
            FontId::proportional(11.0),
            theme::ACCENT,
        );
    }
    let g = Rect::from_min_max(
        Pos2::new(rect.left() + pad, rect.bottom() - 26.0),
        Pos2::new(rect.right() - pad, rect.bottom() - 6.0),
    );
    paint_area_graph(ui, g, &c.series, c.max, None);
    let resp = resp.on_hover_text(c.hint);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Two-column key/value grid row.
pub fn kv(ui: &mut Ui, k: &str, v: impl Into<egui::WidgetText>) {
    ui.label(egui::RichText::new(k).color(theme::DIM));
    ui.label(v);
    ui.end_row();
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(title)
            .strong()
            .size(14.0)
            .color(theme::TEXT),
    );
    ui.add_space(2.0);
}

/// A rounded panel frame used for dashboard sections.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::CARD)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
}
