//! Modal dialogs: help, signal menu, confirmation, renice, column picker.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use super::widgets::{centered, panel};
use crate::actions::SIGNALS;
use crate::app::{App, Dialog};
use crate::table::ALL_COLS;

const HELP: &[(&str, &str)] = &[
    ("", "GLOBAL"),
    (
        "1-5, Tab",
        "switch tab: Overview, Processes, Network, Disk, Power & Sensors",
    ),
    (
        "/",
        "filter processes (terms: text, user:name, pid:n, !exclude)",
    ),
    ("space", "pause / resume updates"),
    ("[ ] or - +", "slower / faster update interval"),
    ("?", "this help"),
    ("q, Ctrl-C", "quit"),
    ("", "PROCESS TABLE"),
    ("↑↓ j k", "move selection; PgUp/PgDn, g/G for top/bottom"),
    (
        "Enter",
        "inspect process: threads, open files, connections, env",
    ),
    ("t", "toggle tree view (← → collapse/expand, = toggle)"),
    ("a", "toggle app view: helpers grouped under their app"),
    (
        "v / V",
        "next / previous column view (General, CPU, Memory, Energy, Disk, Network, GPU)",
    ),
    (
        "< >",
        "previous / next sort column; r reverses; click a header to sort",
    ),
    (
        "c m e i w p n",
        "sort by CPU, memory, power, disk, network, pid, name",
    ),
    ("u", "only my processes"),
    (
        "I",
        "CPU% per core (default) or as a share of the whole machine",
    ),
    ("C", "choose columns"),
    ("H / L", "scroll columns left / right"),
    ("f", "filter to the selected pid and its children"),
    ("", "ACTIONS"),
    (
        "x",
        "send a signal (menu); on a collapsed branch or app group it targets every process in it",
    ),
    ("Del / X", "terminate (SIGTERM, asks first)"),
    ("K", "force kill (SIGKILL, asks first)"),
    ("z", "suspend / resume (SIGSTOP / SIGCONT)"),
    ("N", "change nice value"),
    ("y / Y", "copy command line / pid to clipboard"),
    ("o", "reveal executable in Finder"),
    ("", "INSPECTOR"),
    ("Tab, ← →, 1-5", "switch section"),
    ("E", "reveal environment variables"),
    ("R", "refresh now"),
    ("Esc", "close"),
    ("", "NOTES"),
    (
        "Memory",
        "is the physical footprint, the same number Activity Monitor shows",
    ),
    (
        "Power",
        "comes from per-process kernel energy counters (nJ), not an estimate",
    ),
    (
        "CPU%",
        "100% = one full core; the system total is shown in the CPU panel",
    ),
    (
        "Restricted",
        "other users' processes: ~values come from ps (RSS, CPU time); `sudo kestrel` for everything",
    ),
];

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let Some(dialog) = &app.dialog else { return };
    match dialog {
        Dialog::Help { scroll } => {
            let r = centered(area, 92, area.height.saturating_sub(4));
            f.render_widget(Clear, r);
            let block = panel(" Help — kestrel ", &t);
            let inner = block.inner(r);
            f.render_widget(block, r);
            let lines: Vec<Line> = HELP
                .iter()
                .map(|(k, v)| {
                    if k.is_empty() {
                        Line::from(Span::styled(v.to_string(), t.title()))
                    } else {
                        Line::from(vec![
                            Span::styled(
                                format!("  {k:<16}"),
                                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
                            ),
                            Span::raw(v.to_string()),
                        ])
                    }
                })
                .collect();
            let max_scroll = (lines.len() as u16).saturating_sub(inner.height);
            let s = (*scroll).min(max_scroll);
            f.render_widget(Paragraph::new(lines).scroll((s, 0)), inner);
        }
        Dialog::SignalMenu {
            pid,
            name,
            pids,
            cursor,
        } => {
            let r = centered(area, 56, SIGNALS.len() as u16 + 4);
            f.render_widget(Clear, r);
            let title = if pids.len() > 1 {
                format!(" Send signal to {name} + {} related ", pids.len() - 1)
            } else {
                format!(" Send signal to {name} ({pid}) ")
            };
            let block = panel(title, &t);
            let inner = block.inner(r);
            f.render_widget(block, r);
            let mut lines: Vec<Line> = SIGNALS
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let key = if i == 9 { 0 } else { i + 1 };
                    let line = Line::from(vec![
                        Span::styled(format!(" {key} "), t.dim()),
                        Span::styled(
                            format!("{:<3} SIG{:<5}", s.num, s.name),
                            Style::default().add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(format!(" {}", s.help), t.dim()),
                    ]);
                    if i == *cursor {
                        line.style(t.selected())
                    } else {
                        line
                    }
                })
                .collect();
            lines.push(Line::from(Span::styled(
                " ↑↓ choose · enter send · esc cancel",
                t.dim(),
            )));
            f.render_widget(Paragraph::new(lines), inner);
        }
        Dialog::Confirm {
            pid,
            name,
            pids,
            signal,
        } => {
            let r = centered(area, 60, 8);
            f.render_widget(Clear, r);
            let danger = matches!(
                signal.num,
                libc::SIGKILL | libc::SIGTERM | libc::SIGQUIT | libc::SIGSTOP
            );
            let block = panel(" Confirm ", &t).border_style(Style::default().fg(if danger {
                t.crit
            } else {
                t.warn
            }));
            let inner = block.inner(r);
            f.render_widget(block, r);
            let lines = vec![
                Line::from(vec![
                    Span::raw("Send "),
                    Span::styled(
                        format!("SIG{}", signal.name),
                        Style::default().fg(t.crit).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(" to "),
                    Span::styled(name.clone(), Style::default().add_modifier(Modifier::BOLD)),
                    Span::raw(if pids.len() > 1 {
                        format!(" and {} related processes?", pids.len() - 1)
                    } else {
                        format!(" (pid {pid})?")
                    }),
                ]),
                Line::from(Span::styled(signal.help, t.dim())),
                Line::default(),
                Line::from(vec![
                    Span::styled(" y ", t.selected()),
                    Span::raw(" yes    "),
                    Span::styled(" n ", Style::default().add_modifier(Modifier::REVERSED)),
                    Span::raw(" no"),
                ]),
            ];
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
        }
        Dialog::Renice { pid, name, value } => {
            let r = centered(area, 56, 7);
            f.render_widget(Clear, r);
            let block = panel(format!(" Nice value for {name} ({pid}) "), &t);
            let inner = block.inner(r);
            f.render_widget(block, r);
            let pos = (*value + 20) as usize; // 0..40
            let bar: String = (0..=40).map(|i| if i == pos { '●' } else { '─' }).collect();
            let lines = vec![
                Line::from(vec![
                    Span::styled("-20 ", t.dim()),
                    Span::styled(bar, Style::default().fg(t.accent)),
                    Span::styled(" 20", t.dim()),
                ]),
                Line::from(vec![
                    Span::raw("nice "),
                    Span::styled(
                        value.to_string(),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(Span::styled(
                    "lower = higher priority (needs sudo below current)",
                    t.dim(),
                )),
                Line::from(Span::styled(
                    "← → adjust · enter apply · esc cancel",
                    t.dim(),
                )),
            ];
            f.render_widget(Paragraph::new(lines), inner);
        }
        Dialog::Columns { cursor } => {
            let h = area.height.saturating_sub(4).min(ALL_COLS.len() as u16 + 3);
            let r = centered(area, 78, h);
            f.render_widget(Clear, r);
            let block = panel(" Columns — space toggles · s sorts · esc closes ", &t);
            let inner = block.inner(r);
            f.render_widget(block, r);
            let visible = inner.height as usize;
            let start = cursor.saturating_sub(visible.saturating_sub(1));
            let lines: Vec<Line> = ALL_COLS
                .iter()
                .enumerate()
                .skip(start)
                .take(visible)
                .map(|(i, c)| {
                    let on = app.columns.contains(c);
                    let line = Line::from(vec![
                        Span::styled(
                            if on { " [x] " } else { " [ ] " },
                            Style::default().fg(if on { t.ok } else { t.dim }),
                        ),
                        Span::styled(
                            format!("{:<10}", c.title()),
                            Style::default().add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(c.help(), t.dim()),
                    ]);
                    if i == *cursor {
                        line.style(t.selected())
                    } else {
                        line
                    }
                })
                .collect();
            f.render_widget(Paragraph::new(lines), inner);
        }
    }
}
