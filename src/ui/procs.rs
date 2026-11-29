//! The interactive process table.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::widgets::{pad, panel};
use crate::app::App;
use crate::sys::ProcState;
use crate::table::{Col, PRESETS, ViewMode, cell_text};

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    if app.dirty {
        app.rebuild();
    }
    let Some(snap) = app.snap.clone() else { return };
    let t = app.theme;

    let [bar, table_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).areas(area);

    // View bar: presets, mode, sort, filter.
    let mut spans = vec![Span::styled(" view ", t.dim())];
    let mut x = bar.x + 6;
    for p in PRESETS {
        let label = format!(" {} ", p.name());
        let w = label.chars().count() as u16;
        let style = if *p == app.preset {
            t.selected()
        } else {
            t.dim()
        };
        app.hit.presets.push((
            Rect {
                x,
                y: bar.y,
                width: w,
                height: 1,
            },
            *p,
        ));
        spans.push(Span::styled(label, style));
        x += w;
    }
    spans.push(Span::styled("  mode ", t.dim()));
    spans.push(Span::raw(app.mode.name()));
    spans.push(Span::styled("  sort ", t.dim()));
    spans.push(Span::raw(format!(
        "{} {}",
        app.sort.title(),
        if app.desc { "▼" } else { "▲" }
    )));
    if app.cpu_whole_machine {
        spans.push(Span::styled("  cpu ", t.dim()));
        spans.push(Span::raw("% of machine"));
    }
    if app.only_mine {
        spans.push(Span::styled("  user ", t.dim()));
        spans.push(Span::raw("me"));
    }
    if !app.filter.is_empty() {
        spans.push(Span::styled("  filter ", t.dim()));
        spans.push(Span::styled(
            app.filter.clone(),
            Style::default().fg(t.warn).add_modifier(Modifier::BOLD),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), bar);

    let title = format!(
        " Processes {} of {}{} ",
        app.rows.len(),
        snap.processes.len(),
        if snap.totals.restricted > 0 && !app.info.is_root {
            format!(
                " · {} restricted, run with sudo for full detail",
                snap.totals.restricted
            )
        } else {
            String::new()
        }
    );
    let block = panel(Line::from(Span::raw(title)), &t);
    let inner = block.inner(table_area);
    f.render_widget(block, table_area);
    if inner.height < 2 || inner.width < 10 {
        return;
    }

    // Column layout: PID and Name stay put; others scroll horizontally.
    let cols = &app.columns;
    let frozen = cols
        .iter()
        .take_while(|c| matches!(c, Col::Pid | Col::Name))
        .count();
    let hscroll = app.hscroll.min(cols.len().saturating_sub(frozen + 1));
    app.hscroll = hscroll;
    let visible: Vec<Col> = cols[..frozen]
        .iter()
        .chain(cols[frozen + hscroll.min(cols.len() - frozen)..].iter())
        .copied()
        .collect();

    let total_w = inner.width as usize;
    let mut widths: Vec<usize> = visible.iter().map(|c| c.width() as usize).collect();
    if let Some(ui) = visible.iter().position(|&c| c == Col::User) {
        let longest = app
            .rows
            .iter()
            .filter_map(|r| snap.processes.get(r.idx))
            .map(|p| p.user.chars().count())
            .max()
            .unwrap_or(4);
        widths[ui] = longest.clamp(4, 16);
    }
    // Name column grows on wide terminals; Command takes the rest.
    let fixed: usize = widths.iter().sum::<usize>() + widths.len().saturating_sub(1);
    if let Some(ni) = visible.iter().position(|&c| c == Col::Name) {
        let has_cmd = visible.contains(&Col::Command);
        let spare = total_w.saturating_sub(fixed);
        let grow = match (has_cmd, app.mode) {
            (true, ViewMode::Tree) => (spare * 2 / 3).min(32),
            (true, _) => (spare / 3).min(16),
            (false, _) => spare.min(40),
        };
        widths[ni] += grow;
    }
    let used: usize = widths.iter().sum::<usize>() + widths.len().saturating_sub(1);
    if let Some(ci) = visible.iter().position(|&c| c == Col::Command) {
        if used < total_w {
            widths[ci] += total_w - used;
        }
    }

    // Header.
    let mut hdr = Vec::new();
    let mut x = inner.x;
    for (i, (c, w)) in visible.iter().zip(&widths).enumerate() {
        let arrow = if *c == app.sort {
            if app.desc { "▼" } else { "▲" }
        } else {
            ""
        };
        let label = format!("{}{arrow}", c.title());
        let style = if *c == app.sort {
            t.header().fg(t.accent)
        } else {
            t.header()
        };
        hdr.push(Span::styled(pad(&label, *w, c.right_aligned()), style));
        app.hit.columns.push((x, x + *w as u16 + 1, *c));
        x += *w as u16 + 1;
        if i + 1 < visible.len() {
            hdr.push(Span::styled(" ", t.header()));
        }
    }
    let hdr_w: usize = widths.iter().sum::<usize>() + widths.len().saturating_sub(1);
    if hdr_w < total_w {
        hdr.push(Span::styled(" ".repeat(total_w - hdr_w), t.header()));
    }
    app.hit.table = inner;
    app.hit.table_header_y = inner.y;
    app.hit.table_first_row_y = inner.y + 1;

    let body_h = (inner.height - 1) as usize;
    app.table_height = body_h;
    // Keep the selection visible after resizes.
    if app.sel >= app.offset + body_h {
        app.offset = app.sel + 1 - body_h;
    }
    if app.sel < app.offset {
        app.offset = app.sel;
    }
    app.offset = app.offset.min(app.rows.len().saturating_sub(body_h));

    let now = snap.timestamp_ms / 1000;
    let ncpu = app.info.logical_cpus.max(1) as f64;
    let cpu_div = if app.cpu_whole_machine { ncpu } else { 1.0 };
    let mut lines = Vec::with_capacity(body_h + 1);
    lines.push(Line::from(hdr));
    for (ri, row) in app.rows.iter().enumerate().skip(app.offset).take(body_h) {
        let Some(p) = snap.processes.get(row.idx) else {
            continue;
        };
        let selected = ri == app.sel;
        let base = if row.context_only || p.restricted {
            t.dim()
        } else {
            match p.state {
                ProcState::Zombie => Style::default().fg(t.crit),
                ProcState::Stopped => Style::default().fg(t.warn),
                _ => Style::default(),
            }
        };
        let mut spans = Vec::with_capacity(visible.len() * 2);
        for (i, (c, w)) in visible.iter().zip(&widths).enumerate() {
            let mut text = cell_text(*c, row, p, now, cpu_div);
            if *c == Col::Name && row.has_children {
                let marker = match app.mode {
                    ViewMode::Tree | ViewMode::Apps => {
                        if row.collapsed {
                            "▸ "
                        } else {
                            "▾ "
                        }
                    }
                    ViewMode::Flat => "",
                };
                let split = row.prefix.len();
                text = format!(
                    "{}{marker}{}",
                    &text[..split.min(text.len())],
                    &text[split.min(text.len())..]
                );
            }
            let style = if selected || row.context_only || p.restricted {
                base
            } else {
                cell_style(*c, row, &t, ncpu).unwrap_or(base)
            };
            if *c == Col::Name && !row.prefix.is_empty() && !selected {
                // Dim the tree guides, keep the name readable.
                let split = row.prefix.len().min(text.len());
                let (g, rest) = text.split_at(split);
                let gw = g.chars().count().min(*w);
                spans.push(Span::styled(
                    g.chars().take(gw).collect::<String>(),
                    t.dim(),
                ));
                spans.push(Span::styled(
                    pad(rest, w - gw, false),
                    style.add_modifier(Modifier::BOLD),
                ));
            } else {
                let style = if *c == Col::Name {
                    style.add_modifier(Modifier::BOLD)
                } else {
                    style
                };
                spans.push(Span::styled(pad(&text, *w, c.right_aligned()), style));
            }
            if i + 1 < visible.len() {
                spans.push(Span::raw(" "));
            }
        }
        let mut line = Line::from(spans);
        if selected {
            line = line.style(t.selected());
            let lw: usize = widths.iter().sum::<usize>() + widths.len().saturating_sub(1);
            if lw < total_w {
                line.spans.push(Span::raw(" ".repeat(total_w - lw)));
            }
        }
        lines.push(line);
    }
    if app.rows.is_empty() {
        lines.push(Line::from(Span::styled(
            if app.filter.is_empty() {
                "  no processes"
            } else {
                "  no processes match the filter"
            },
            t.dim(),
        )));
    }
    f.render_widget(Paragraph::new(lines), inner);

    // Scrollbar position indicator on the right border.
    if app.rows.len() > body_h && body_h > 0 {
        let frac = app.offset as f64 / (app.rows.len() - body_h).max(1) as f64;
        let y = inner.y + 1 + ((body_h - 1) as f64 * frac).round() as u16;
        let x = table_area.x + table_area.width - 1;
        if let Some(cell) = f.buffer_mut().cell_mut((x, y)) {
            cell.set_char('┃').set_fg(t.accent);
        }
    }
}

fn cell_style(
    c: Col,
    row: &crate::table::Row,
    t: &super::theme::Theme,
    _ncpu: f64,
) -> Option<Style> {
    let a = &row.agg;
    Some(match c {
        Col::Cpu => {
            let v = a.cpu?;
            if v < 0.5 {
                t.dim()
            } else {
                Style::default().fg(t.level(v / 100.0))
            }
        }
        Col::Mem => {
            let v = a.mem?;
            let gb = v / 1024.0 / 1024.0 / 1024.0;
            if gb >= 4.0 {
                Style::default().fg(t.crit)
            } else if gb >= 1.0 {
                Style::default().fg(t.warn)
            } else {
                Style::default().fg(t.mem)
            }
        }
        Col::Power => {
            let v = a.power?;
            if v < 0.01 {
                t.dim()
            } else {
                Style::default().fg(t.level(v / 5.0))
            }
        }
        Col::Gpu => {
            let v = a.gpu?;
            if v < 0.5 {
                t.dim()
            } else {
                Style::default().fg(t.gpu)
            }
        }
        Col::DiskRate | Col::DiskRead | Col::DiskWrite | Col::NetRate | Col::NetRx | Col::NetTx => {
            let v = a.numeric(c)?;
            if v < 1.0 {
                t.dim()
            } else if matches!(c, Col::NetRx | Col::NetTx | Col::NetRate) {
                Style::default().fg(t.net_rx)
            } else {
                Style::default().fg(t.disk_r)
            }
        }
        Col::Pid | Col::Ppid | Col::User | Col::Command | Col::Started | Col::Kind => t.dim(),
        _ => return None,
    })
}
