//! Full-screen process inspector.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use super::widgets::{graph, kv, kv_styled, panel, simple_table, title_with};
use crate::app::{App, DETAIL_TABS, DetailTab};
use crate::fmt;
use crate::sys::detail::FdKind;

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let Some(d) = app.detail.as_ref() else { return };
    let (pid, tab, scroll) = (d.pid, d.tab, d.scroll);
    let proc_ = app.detail_process().cloned();
    f.render_widget(Clear, area);

    let title = match &proc_ {
        Some(p) => format!("{} ({})", p.name, p.pid),
        None => format!("process {pid} has exited"),
    };
    let block = panel(title_with("Inspect", title, &t), &t);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(inner);

    let mut spans = Vec::new();
    let mut x = tabs.x;
    for (i, dt) in DETAIL_TABS.iter().enumerate() {
        let label = format!(" {} {} ", i + 1, dt.title());
        let w = label.chars().count() as u16;
        app.hit.detail_tabs.push((
            Rect {
                x,
                y: tabs.y,
                width: w,
                height: 1,
            },
            *dt,
        ));
        spans.push(Span::styled(
            label,
            if *dt == tab { t.selected() } else { t.dim() },
        ));
        spans.push(Span::raw(" "));
        x += w + 1;
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect { height: 1, ..tabs },
    );

    let Some(p) = proc_ else {
        super::widgets::empty_note(f, body, "the process is no longer running — press esc", &t);
        return;
    };
    let d = app.detail.as_ref().expect("checked above");
    let dash = || "-".to_string();

    match tab {
        DetailTab::Summary => {
            let [left, right] =
                Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .areas(body);
            let snap = app.snap.as_ref();
            let parent = snap
                .and_then(|s| s.processes.iter().find(|x| x.pid == p.ppid))
                .map(|x| x.name.to_string())
                .unwrap_or_default();
            let responsible = snap
                .and_then(|s| s.processes.iter().find(|x| x.pid == p.responsible_pid))
                .map(|x| x.name.to_string())
                .unwrap_or_default();
            let now = snap.map(|s| s.timestamp_ms / 1000).unwrap_or(0);
            let mut l = vec![
                kv("PID", p.pid.to_string(), &t),
                kv("Parent", format!("{} ({})", parent, p.ppid), &t),
                kv(
                    "App",
                    format!("{} ({})", responsible, p.responsible_pid),
                    &t,
                ),
                kv("User", format!("{} ({})", p.user, p.uid), &t),
                kv("State", p.state.long().to_string(), &t),
                kv(
                    "Kind",
                    if p.translated {
                        "Intel (Rosetta 2)".into()
                    } else {
                        "Apple Silicon".into()
                    },
                    &t,
                ),
                kv(
                    "Started",
                    format!(
                        "{} ({} ago)",
                        fmt::local_time(p.start_time, now),
                        fmt::duration_secs(now.saturating_sub(p.start_time))
                    ),
                    &t,
                ),
                kv("Nice / Prio", format!("{} / {}", p.nice, p.priority), &t),
                kv(
                    "Threads",
                    format!(
                        "{} ({} running)",
                        p.threads.map_or_else(dash, |v| v.to_string()),
                        p.running_threads.unwrap_or(0)
                    ),
                    &t,
                ),
                kv(
                    "Open files",
                    p.open_files.map_or_else(dash, |v| v.to_string()),
                    &t,
                ),
                kv("Path", p.path.to_string(), &t),
                kv("CWD", d.data.cwd.clone().unwrap_or_else(dash), &t),
                Line::from(Span::styled("Command", t.dim())),
            ];
            l.push(Line::from(Span::raw(p.command.to_string())));
            if p.restricted {
                l.push(Line::default());
                l.push(Line::from(Span::styled(
                    "Owned by another user: resource counters need sudo.",
                    Style::default().fg(t.warn),
                )));
            }
            let lh = (l.len() as u16 + 2).min(left.height);
            let [lt, lg] =
                Layout::vertical([Constraint::Length(lh), Constraint::Min(0)]).areas(left);
            f.render_widget(Paragraph::new(l).wrap(Wrap { trim: false }), lt);

            let rate = |v: Option<f64>| v.map_or_else(dash, fmt::rate);
            let mut r = vec![
                kv_styled(
                    "CPU",
                    p.cpu_pct.map_or_else(dash, |v| format!("{v:.1}%")),
                    Style::default().fg(t.cpu),
                    &t,
                ),
                kv(
                    "CPU time",
                    p.cpu_time_ns.map_or_else(dash, fmt::cpu_time),
                    &t,
                ),
                kv(
                    "Waiting",
                    p.cpu_wait_pct
                        .map_or_else(dash, |v| format!("{v:.1}% (runnable, no core free)")),
                    &t,
                ),
                kv(
                    "Perf cores",
                    p.perf_core_share
                        .map_or_else(dash, |v| format!("{:.0}% of CPU time", v * 100.0)),
                    &t,
                ),
                kv(
                    "IPC",
                    p.ipc
                        .map_or_else(dash, |v| format!("{v:.2} instructions/cycle")),
                    &t,
                ),
                kv_styled(
                    "Memory",
                    p.mem_footprint.map_or_else(dash, fmt::bytes),
                    Style::default().fg(t.mem),
                    &t,
                ),
                kv("Resident", p.mem_resident.map_or_else(dash, fmt::bytes), &t),
                kv("Peak", p.mem_peak.map_or_else(dash, fmt::bytes), &t),
                kv("Virtual", p.mem_virtual.map_or_else(dash, fmt::bytes), &t),
                kv("Wired", p.mem_wired.map_or_else(dash, fmt::bytes), &t),
            ];
            if p.neural_footprint.is_some_and(|v| v > 0) {
                r.push(kv(
                    "Neural",
                    p.neural_footprint.map_or_else(dash, fmt::bytes),
                    &t,
                ));
            }
            r.extend([
                kv_styled(
                    "Power",
                    p.power_w.map_or_else(dash, |v| fmt::watts(v as f64)),
                    Style::default().fg(t.power),
                    &t,
                ),
                kv(
                    "Energy",
                    p.energy_total_j
                        .map_or_else(dash, |j| format!("{j:.1} J ({:.3} Wh)", j / 3600.0)),
                    &t,
                ),
                kv(
                    "Wakeups",
                    p.wakeups_rate
                        .map_or_else(dash, |v| format!("{}/s", fmt::count(v))),
                    &t,
                ),
                kv_styled(
                    "GPU",
                    p.gpu_pct.map_or_else(dash, |v| format!("{v:.1}%")),
                    Style::default().fg(t.gpu),
                    &t,
                ),
                kv(
                    "GPU time",
                    p.gpu_time_ns.map_or_else(dash, fmt::cpu_time),
                    &t,
                ),
                kv(
                    "Disk read",
                    format!(
                        "{} ({} total)",
                        rate(p.disk_read_rate),
                        p.disk_read_total.map_or_else(dash, fmt::bytes)
                    ),
                    &t,
                ),
                kv(
                    "Disk write",
                    format!(
                        "{} ({} total)",
                        rate(p.disk_write_rate),
                        p.disk_write_total.map_or_else(dash, fmt::bytes)
                    ),
                    &t,
                ),
                kv(
                    "Net recv",
                    format!(
                        "{} ({} total)",
                        rate(p.net_rx_rate),
                        p.net_rx_total.map_or_else(dash, fmt::bytes)
                    ),
                    &t,
                ),
                kv(
                    "Net sent",
                    format!(
                        "{} ({} total)",
                        rate(p.net_tx_rate),
                        p.net_tx_total.map_or_else(dash, fmt::bytes)
                    ),
                    &t,
                ),
                kv(
                    "Per second",
                    format!(
                        "{} faults · {} ctx sw · {} syscalls · {} msgs",
                        p.faults_rate.map_or_else(dash, fmt::count),
                        p.csw_rate.map_or_else(dash, fmt::count),
                        p.syscalls_rate.map_or_else(dash, fmt::count),
                        p.mach_msgs_rate.map_or_else(dash, fmt::count)
                    ),
                    &t,
                ),
            ]);
            for a in p.assertions.iter().take(4) {
                let label = match a.blocks() {
                    Some(b) => format!("keeps {b} awake"),
                    None => a.kind.clone(),
                };
                r.push(kv_styled(
                    "Assertion",
                    format!("{label}: {}", a.name),
                    Style::default().fg(t.warn),
                    &t,
                ));
            }
            if let Some(q) = &d.data.qos {
                let total = (q.user_interactive_ns
                    + q.user_initiated_ns
                    + q.default_ns
                    + q.utility_ns
                    + q.background_ns
                    + q.maintenance_ns
                    + q.legacy_ns)
                    .max(1) as f64;
                let pc = |v: u64| format!("{:.0}%", v as f64 / total * 100.0);
                r.push(kv(
                    "QoS CPU",
                    format!(
                        "UI {} · init {} · def {} · util {} · bg {} · maint {}",
                        pc(q.user_interactive_ns),
                        pc(q.user_initiated_ns),
                        pc(q.default_ns + q.legacy_ns),
                        pc(q.utility_ns),
                        pc(q.background_ns),
                        pc(q.maintenance_ns)
                    ),
                    &t,
                ));
            }
            let rh = (r.len() as u16).min(right.height);
            let [rt, rg] =
                Layout::vertical([Constraint::Length(rh), Constraint::Min(0)]).areas(right);
            f.render_widget(Paragraph::new(r), rt);

            // History graphs.
            if let Some(h) = app.proc_hist.get(p.pid, p.start_time) {
                let cells = [
                    ("CPU %", &h.cpu, t.cpu, h.cpu.max().max(10.0)),
                    ("Memory", &h.mem, t.mem, h.mem.max().max(1.0)),
                    ("Power", &h.power, t.power, h.power.max().max(0.1)),
                    ("Disk + Net", &h.disk, t.disk_r, h.disk.max().max(1024.0)),
                ];
                let areas: Vec<Rect> = if lg.height >= 4 {
                    let [a, b] = Layout::vertical([Constraint::Ratio(1, 2); 2]).areas(lg);
                    let mut v = vec![a, b];
                    if rg.height >= 4 {
                        let [c, d] = Layout::vertical([Constraint::Ratio(1, 2); 2]).areas(rg);
                        v.extend([c, d]);
                    }
                    v
                } else {
                    Vec::new()
                };
                for (a, (name, s, c, max)) in areas.into_iter().zip(cells) {
                    let label = match name {
                        "Memory" => fmt::bytes(s.last() as u64),
                        "Power" => fmt::watts(s.last()),
                        "Disk + Net" => fmt::rate(s.last()),
                        _ => format!("{:.1}%", s.last()),
                    };
                    let b = panel(title_with(name, label, &t), &t);
                    let gi = b.inner(a);
                    f.render_widget(b, a);
                    graph(f, gi, s, max * 1.05, c);
                }
            }
        }
        DetailTab::Threads => {
            let rows = d
                .data
                .threads
                .iter()
                .map(|th| {
                    vec![
                        (th.id.to_string(), t.dim()),
                        (
                            format!("{:.1}", th.cpu_pct),
                            Style::default().fg(t.level(th.cpu_pct as f64 / 100.0)),
                        ),
                        (fmt::cpu_time(th.user_ns), Style::default()),
                        (fmt::cpu_time(th.system_ns), Style::default()),
                        (
                            th.state.to_string(),
                            if th.state == "running" {
                                Style::default().fg(t.ok)
                            } else {
                                t.dim()
                            },
                        ),
                        (th.priority.to_string(), t.dim()),
                        (
                            if th.name.is_empty() {
                                "-".into()
                            } else {
                                th.name.clone()
                            },
                            Style::default().add_modifier(Modifier::BOLD),
                        ),
                    ]
                })
                .collect::<Vec<_>>();
            if rows.is_empty() {
                super::widgets::empty_note(
                    f,
                    body,
                    d.data.error.as_deref().unwrap_or("no threads"),
                    &t,
                );
            } else {
                simple_table(
                    f,
                    body,
                    &[
                        ("Thread ID", 10, true),
                        ("CPU%", 6, true),
                        ("User", 10, true),
                        ("System", 10, true),
                        ("State", 15, false),
                        ("Pri", 4, true),
                        ("Name", 10, false),
                    ],
                    rows,
                    &t,
                    scroll,
                );
            }
        }
        DetailTab::Files | DetailTab::Connections => {
            let want_sockets = tab == DetailTab::Connections;
            let rows = d
                .data
                .fds
                .iter()
                .filter(|fd| matches!(fd.kind, FdKind::Socket) == want_sockets)
                .map(|fd| {
                    let (kind, style) = match &fd.kind {
                        FdKind::File => ("file".to_string(), Style::default()),
                        FdKind::Socket => ("socket".to_string(), Style::default().fg(t.net_rx)),
                        FdKind::Pipe => ("pipe".to_string(), t.dim()),
                        FdKind::Kqueue => ("kqueue".to_string(), t.dim()),
                        FdKind::Other(s) => (s.clone(), t.dim()),
                    };
                    vec![
                        (fd.fd.to_string(), t.dim()),
                        (kind, style),
                        (fd.description.clone(), Style::default()),
                    ]
                })
                .collect::<Vec<_>>();
            if rows.is_empty() {
                let msg = d.data.error.as_deref().unwrap_or(if want_sockets {
                    "no sockets"
                } else {
                    "no open files"
                });
                super::widgets::empty_note(f, body, msg, &t);
            } else {
                simple_table(
                    f,
                    body,
                    &[
                        ("FD", 5, true),
                        ("Type", 10, false),
                        ("Description", 10, false),
                    ],
                    rows,
                    &t,
                    scroll,
                );
            }
        }
        DetailTab::Environment => {
            if !d.env_revealed {
                super::widgets::empty_note(
                    f,
                    body,
                    "environment variables can contain secrets — press E to reveal",
                    &t,
                );
            } else if d.data.env.is_empty() {
                super::widgets::empty_note(
                    f,
                    body,
                    "environment not readable (other user's process or empty)",
                    &t,
                );
            } else {
                let lines: Vec<Line> = d
                    .data
                    .env
                    .iter()
                    .skip(scroll)
                    .map(|e| match e.split_once('=') {
                        Some((k, v)) => Line::from(vec![
                            Span::styled(k.to_string(), Style::default().fg(t.accent)),
                            Span::styled("=", t.dim()),
                            Span::raw(v.to_string()),
                        ]),
                        None => Line::from(e.clone()),
                    })
                    .collect();
                f.render_widget(Paragraph::new(lines), body);
            }
        }
    }
}
