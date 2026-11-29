//! Reusable drawing helpers: braille area graphs, meters, panels, simple tables.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Widget};

use super::theme::Theme;
use crate::history::Series;

pub fn panel<'a>(title: impl Into<Line<'a>>, theme: &Theme) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(theme.border())
        .title(title.into().style(theme.title()))
}

pub fn title_with<'a>(name: &'a str, extra: String, theme: &Theme) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!(" {name} "), theme.title()),
        Span::styled(extra, theme.dim()),
    ])
}

/// Filled area graph drawn with braille dots: two samples per cell
/// horizontally, four dot rows per cell vertically. Newest sample at right.
pub struct BrailleGraph<'a> {
    pub series: &'a Series,
    pub max: f64,
    pub color: Color,
    /// Colour rows by height (green -> yellow -> red) instead of `color`.
    pub gradient: Option<&'a Theme>,
    /// Draw from the top down (for mirrored upload graphs).
    pub inverted: bool,
}

impl Widget for BrailleGraph<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let w = area.width as usize;
        let h = area.height as usize;
        let samples: Vec<f64> = self.series.tail(w * 2).collect();
        let max = if self.max > 0.0 { self.max } else { 1.0 };
        let total_dots = (h * 4) as f64;
        // Right-align: the last sample lands in the rightmost half-cell.
        let pad = (w * 2).saturating_sub(samples.len());
        let dots_at = |i: usize| -> usize {
            if i < pad {
                return 0;
            }
            let v = samples[i - pad];
            if v <= 0.0 {
                return 0;
            }
            let d = (v / max * total_dots).round() as usize;
            // Any non-zero value shows at least one dot.
            d.clamp(1, h * 4)
        };
        const LEFT: [u8; 4] = [0x40, 0x04, 0x02, 0x01]; // bottom..top
        const RIGHT: [u8; 4] = [0x80, 0x20, 0x10, 0x08];
        for cx in 0..w {
            let dl = dots_at(cx * 2);
            let dr = dots_at(cx * 2 + 1);
            for r in 0..h {
                // r = 0 is the bottom row (or the top row when inverted).
                let base = r * 4;
                let mut bits = 0u8;
                for k in 0..4 {
                    let level = base + k + 1;
                    let kk = if self.inverted { 3 - k } else { k };
                    if dl >= level {
                        bits |= LEFT[kk];
                    }
                    if dr >= level {
                        bits |= RIGHT[kk];
                    }
                }
                if bits == 0 {
                    continue;
                }
                let y = if self.inverted {
                    area.y + r as u16
                } else {
                    area.y + (h - 1 - r) as u16
                };
                let x = area.x + cx as u16;
                let color = match self.gradient {
                    Some(t) => t.level((r as f64 + 0.5) / h as f64),
                    None => self.color,
                };
                let ch = char::from_u32(0x2800 + bits as u32).unwrap_or(' ');
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_char(ch).set_fg(color);
                }
            }
        }
    }
}

pub fn graph(f: &mut Frame, area: Rect, s: &Series, max: f64, color: Color) {
    f.render_widget(
        BrailleGraph {
            series: s,
            max,
            color,
            gradient: None,
            inverted: false,
        },
        area,
    );
}

pub fn graph_gradient(f: &mut Frame, area: Rect, s: &Series, max: f64, theme: &Theme) {
    f.render_widget(
        BrailleGraph {
            series: s,
            max,
            color: theme.ok,
            gradient: Some(theme),
            inverted: false,
        },
        area,
    );
}

pub fn graph_inverted(f: &mut Frame, area: Rect, s: &Series, max: f64, color: Color) {
    f.render_widget(
        BrailleGraph {
            series: s,
            max,
            color,
            gradient: None,
            inverted: true,
        },
        area,
    );
}

/// Horizontal bar meter with eighth-block resolution.
pub fn meter(frac: f64, width: usize, color: Color, theme: &Theme) -> Vec<Span<'static>> {
    let frac = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let eighths = (frac * width as f64 * 8.0).round() as usize;
    let full = eighths / 8;
    let rem = eighths % 8;
    const PART: [&str; 8] = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let mut filled = "█".repeat(full.min(width));
    let mut used = full.min(width);
    if rem > 0 && used < width {
        filled.push_str(PART[rem]);
        used += 1;
    }
    let empty = if theme.mono { " " } else { "·" };
    vec![
        Span::styled(filled, Style::default().fg(color)),
        Span::styled(empty.repeat(width - used), theme.dim()),
    ]
}

/// Multi-segment bar, e.g. memory composition.
pub fn stacked(segments: &[(f64, Color)], width: usize, theme: &Theme) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut used = 0usize;
    let mut acc = 0.0;
    for &(frac, color) in segments {
        acc += frac.max(0.0);
        let end = ((acc * width as f64).round() as usize).min(width);
        if end > used {
            spans.push(Span::styled(
                "█".repeat(end - used),
                Style::default().fg(color),
            ));
            used = end;
        }
    }
    if used < width {
        spans.push(Span::styled(
            (if theme.mono { " " } else { "·" }).repeat(width - used),
            theme.dim(),
        ));
    }
    spans
}

pub fn kv<'a>(k: &'a str, v: String, theme: &Theme) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{k:<14}"), theme.dim()),
        Span::raw(v),
    ])
}

pub fn kv_styled<'a>(k: &'a str, v: String, style: Style, theme: &Theme) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("{k:<14}"), theme.dim()),
        Span::styled(v, style),
    ])
}

pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

pub fn pad(s: &str, w: usize, right: bool) -> String {
    let s = crate::fmt::trunc(s, w);
    if right {
        format!("{s:>w$}")
    } else {
        format!("{s:<w$}")
    }
}

/// A minimal static table: header + rows of (text, style) cells with fixed widths.
/// The last column stretches.
pub fn simple_table(
    f: &mut Frame,
    area: Rect,
    headers: &[(&str, u16, bool)],
    rows: Vec<Vec<(String, Style)>>,
    theme: &Theme,
    scroll: usize,
) {
    if area.height == 0 {
        return;
    }
    let fixed: u16 = headers
        .iter()
        .take(headers.len().saturating_sub(1))
        .map(|h| h.1 + 1)
        .sum();
    let last_w = area.width.saturating_sub(fixed).max(4);
    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if i + 1 == headers.len() {
                last_w as usize
            } else {
                h.1 as usize
            }
        })
        .collect();
    let mut lines = Vec::with_capacity(area.height as usize);
    let mut hdr = Vec::new();
    for (i, (name, _, right)) in headers.iter().enumerate() {
        hdr.push(Span::styled(pad(name, widths[i], *right), theme.header()));
        if i + 1 < headers.len() {
            hdr.push(Span::styled(" ", theme.header()));
        }
    }
    lines.push(Line::from(hdr));
    let body = area.height.saturating_sub(1) as usize;
    let scroll = scroll.min(rows.len().saturating_sub(body));
    for row in rows.into_iter().skip(scroll).take(body) {
        let mut spans = Vec::new();
        for (i, (text, style)) in row.into_iter().enumerate() {
            let Some(&w) = widths.get(i) else { break };
            let right = headers.get(i).is_some_and(|h| h.2);
            spans.push(Span::styled(pad(&text, w, right), style));
            if i + 1 < headers.len() {
                spans.push(Span::raw(" "));
            }
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines), area);
}

pub fn empty_note(f: &mut Frame, area: Rect, text: &str, theme: &Theme) {
    if area.height == 0 {
        return;
    }
    let y = area.y + area.height / 2;
    let r = Rect {
        x: area.x,
        y,
        width: area.width,
        height: 1,
    };
    f.render_widget(
        Paragraph::new(Span::styled(
            text.to_string(),
            theme.dim().add_modifier(Modifier::ITALIC),
        ))
        .alignment(Alignment::Center),
        r,
    );
}
