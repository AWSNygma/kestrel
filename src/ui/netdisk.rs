//! Network and Disk tabs.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::widgets::{self, graph, meter, panel, simple_table, title_with};
use crate::app::App;
use crate::fmt;
use crate::history::Series;
use crate::sys::Process;

fn rate_graph(
    f: &mut Frame,
    app: &App,
    area: Rect,
    title: &'static str,
    s: &Series,
    color: ratatui::style::Color,
) {
    let t = &app.theme;
    let extra = format!(
        "now {} · peak {} · avg {}",
        fmt::rate(s.last()),
        fmt::rate(s.max()),
        fmt::rate(s.avg())
    );
    let block = panel(title_with(title, extra, t), t);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let max = s.max().max(1024.0);
    // y-axis label
    if inner.width > 12 {
        let lbl = fmt::rate(max);
        f.render_widget(
            Paragraph::new(Span::styled(lbl, t.dim())),
            Rect { height: 1, ..inner },
        );
    }
    graph(f, inner, s, max * 1.05, color);
}

fn top_procs(procs: &[Process], key: impl Fn(&Process) -> Option<f64>, n: usize) -> Vec<&Process> {
    let mut v: Vec<&Process> = procs
        .iter()
        .filter(|p| key(p).is_some_and(|x| x > 0.0))
        .collect();
    v.sort_by(|a, b| {
        key(b)
            .partial_cmp(&key(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    v.truncate(n);
    v
}

pub fn draw_network(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(s) = app.snap.clone() else { return };
    let t = app.theme;
    let [graphs, ifaces, procs] = Layout::vertical([
        Constraint::Percentage(35),
        Constraint::Percentage(30),
        Constraint::Min(5),
    ])
    .areas(area);
    let [g1, g2] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(graphs);
    rate_graph(f, app, g1, "Download", &app.hist.net_rx, t.net_rx);
    rate_graph(f, app, g2, "Upload", &app.hist.net_tx, t.net_tx);

    let block = panel(
        title_with("Interfaces", format!("{}", s.net.interfaces.len()), &t),
        &t,
    );
    let inner = block.inner(ifaces);
    f.render_widget(block, ifaces);
    let rows: Vec<Vec<(String, Style)>> = s
        .net
        .interfaces
        .iter()
        .filter(|i| i.rx_total + i.tx_total > 0 || !i.addresses.is_empty())
        .map(|i| {
            let st = if i.up {
                Style::default().fg(t.ok)
            } else {
                t.dim()
            };
            vec![
                (
                    i.name.clone(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                ((if i.up { "up" } else { "down" }).into(), st),
                (fmt::rate(i.rx_rate), Style::default().fg(t.net_rx)),
                (fmt::rate(i.tx_rate), Style::default().fg(t.net_tx)),
                (fmt::bytes(i.rx_total), Style::default()),
                (fmt::bytes(i.tx_total), Style::default()),
                (
                    format!(
                        "{}/{}",
                        fmt::count(i.rx_packets_rate),
                        fmt::count(i.tx_packets_rate)
                    ),
                    t.dim(),
                ),
                (
                    i.errors.to_string(),
                    if i.errors > 0 {
                        Style::default().fg(t.warn)
                    } else {
                        t.dim()
                    },
                ),
                (i.addresses.join("  "), t.dim()),
            ]
        })
        .collect();
    simple_table(
        f,
        inner,
        &[
            ("Interface", 10, false),
            ("State", 5, false),
            ("Recv/s", 10, true),
            ("Sent/s", 10, true),
            ("Received", 9, true),
            ("Sent", 9, true),
            ("Pkts/s in/out", 13, true),
            ("Errs", 5, true),
            ("Addresses", 10, false),
        ],
        rows,
        &t,
        0,
    );

    let note = if s.net.per_process {
        String::new()
    } else {
        " (per-process data unavailable)".into()
    };
    let block = panel(title_with("Processes by network traffic", note, &t), &t);
    let inner = block.inner(procs);
    f.render_widget(block, procs);
    // Busiest right now first; among idle sockets, the biggest lifetime talkers.
    let list = top_procs(
        &s.processes,
        |p| {
            let total = p.net_rx_total.unwrap_or(0) + p.net_tx_total.unwrap_or(0);
            p.net_rx_total
                .map(|_| p.net_rate().unwrap_or(0.0) * 1e6 + total as f64 * 1e-6)
        },
        inner.height as usize,
    );
    let rows = list
        .iter()
        .map(|p| {
            vec![
                (p.pid.to_string(), t.dim()),
                (
                    p.name.to_string(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                (
                    p.net_rx_rate.map_or("-".into(), fmt::rate),
                    Style::default().fg(t.net_rx),
                ),
                (
                    p.net_tx_rate.map_or("-".into(), fmt::rate),
                    Style::default().fg(t.net_tx),
                ),
                (
                    p.net_rx_total.map_or("-".into(), fmt::bytes),
                    Style::default(),
                ),
                (
                    p.net_tx_total.map_or("-".into(), fmt::bytes),
                    Style::default(),
                ),
                (p.user.to_string(), t.dim()),
                (p.command.to_string(), t.dim()),
            ]
        })
        .collect();
    simple_table(
        f,
        inner,
        &[
            ("PID", 6, true),
            ("Name", 22, false),
            ("Recv/s", 10, true),
            ("Sent/s", 10, true),
            ("Received", 9, true),
            ("Sent", 9, true),
            ("User", 10, false),
            ("Command", 10, false),
        ],
        rows,
        &t,
        0,
    );
}

pub fn draw_disk(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(s) = app.snap.clone() else { return };
    let t = app.theme;
    let nvol = s.disk.volumes.len() as u16;
    let ndev = s.disk.devices.len() as u16;
    let [graphs, devs, vols, procs] = Layout::vertical([
        Constraint::Percentage(30),
        Constraint::Length((ndev + 3).min(10)),
        Constraint::Length((nvol + 3).min(10)),
        Constraint::Min(5),
    ])
    .areas(area);
    let [g1, g2] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(graphs);
    rate_graph(f, app, g1, "Read", &app.hist.disk_r, t.disk_r);
    rate_graph(f, app, g2, "Write", &app.hist.disk_w, t.disk_w);

    let block = panel(title_with("Devices", String::new(), &t), &t);
    let inner = block.inner(devs);
    f.render_widget(block, devs);
    let rows = s
        .disk
        .devices
        .iter()
        .map(|d| {
            vec![
                (
                    d.name.clone(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                (fmt::rate(d.read_rate), Style::default().fg(t.disk_r)),
                (fmt::rate(d.write_rate), Style::default().fg(t.disk_w)),
                (
                    format!("{}/{}", fmt::count(d.read_iops), fmt::count(d.write_iops)),
                    Style::default(),
                ),
                (
                    format!("{:.2}/{:.2}", d.read_latency_ms, d.write_latency_ms),
                    t.dim(),
                ),
                (fmt::bytes(d.read_total), Style::default()),
                (fmt::bytes(d.write_total), Style::default()),
                (
                    d.errors.to_string(),
                    if d.errors > 0 {
                        Style::default().fg(t.warn)
                    } else {
                        t.dim()
                    },
                ),
                (d.model.clone(), t.dim()),
            ]
        })
        .collect();
    simple_table(
        f,
        inner,
        &[
            ("Device", 8, false),
            ("Read/s", 10, true),
            ("Write/s", 10, true),
            ("IOPS r/w", 11, true),
            ("Lat ms r/w", 11, true),
            ("Read", 9, true),
            ("Written", 9, true),
            ("Errs", 4, true),
            ("Model", 10, false),
        ],
        rows,
        &t,
        0,
    );

    let block = panel(title_with("Volumes", String::new(), &t), &t);
    let inner = block.inner(vols);
    f.render_widget(block, vols);
    let bar_w = 20usize;
    let mut lines = vec![Line::from(Span::styled(
        widgets::pad(
            &format!(
                "{:<28} {:<7} {:<w$} {:>9} {:>9} {:>9}",
                "Mount",
                "FS",
                "Usage",
                "Used",
                "Free",
                "Size",
                w = bar_w + 6
            ),
            inner.width as usize,
            false,
        ),
        t.header(),
    ))];
    for v in &s.disk.volumes {
        let used = v.total.saturating_sub(v.available);
        let frac = used as f64 / v.total.max(1) as f64;
        let mut sp = vec![
            Span::styled(
                format!("{:<28} ", fmt::trunc(&v.mount, 28)),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("{:<7} ", fmt::trunc(&v.fs_type, 7)), t.dim()),
        ];
        sp.extend(meter(frac, bar_w, t.level(frac), &t));
        sp.push(Span::raw(format!(
            " {:>4.0}% {:>9} {:>9} {:>9}{}",
            frac * 100.0,
            fmt::bytes(used),
            fmt::bytes(v.available),
            fmt::bytes(v.total),
            if v.read_only { "  ro" } else { "" }
        )));
        lines.push(Line::from(sp));
    }
    f.render_widget(Paragraph::new(lines), inner);

    let block = panel(title_with("Processes by disk I/O", String::new(), &t), &t);
    let inner = block.inner(procs);
    f.render_widget(block, procs);
    let list = top_procs(&s.processes, |p| p.disk_rate(), inner.height as usize);
    let rows = list
        .iter()
        .map(|p| {
            vec![
                (p.pid.to_string(), t.dim()),
                (
                    p.name.to_string(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                (
                    p.disk_read_rate.map_or("-".into(), fmt::rate),
                    Style::default().fg(t.disk_r),
                ),
                (
                    p.disk_write_rate.map_or("-".into(), fmt::rate),
                    Style::default().fg(t.disk_w),
                ),
                (
                    p.disk_read_total.map_or("-".into(), fmt::bytes),
                    Style::default(),
                ),
                (
                    p.disk_write_total.map_or("-".into(), fmt::bytes),
                    Style::default(),
                ),
                (p.open_files.map_or("-".into(), |v| v.to_string()), t.dim()),
                (p.command.to_string(), t.dim()),
            ]
        })
        .collect();
    if list.is_empty() {
        widgets::empty_note(f, inner, "no disk activity this interval", &t);
    } else {
        simple_table(
            f,
            inner,
            &[
                ("PID", 6, true),
                ("Name", 22, false),
                ("Read/s", 10, true),
                ("Write/s", 10, true),
                ("Read", 9, true),
                ("Written", 9, true),
                ("FDs", 5, true),
                ("Command", 10, false),
            ],
            rows,
            &t,
            0,
        );
    }
}
