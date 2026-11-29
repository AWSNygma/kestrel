//! Overview dashboard: CPU, memory, GPU, power, network, disk, top processes.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::widgets::{self, graph, graph_gradient, meter, panel, stacked, title_with};
use crate::app::App;
use crate::fmt;
use crate::sys::Snapshot;

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(snap) = app.snap.clone() else { return };
    let top_h = (area.height * 45 / 100).max(10);
    let mid_h = (area.height * 25 / 100).max(7);
    let [top, mid, bottom] = Layout::vertical([
        Constraint::Length(top_h),
        Constraint::Length(mid_h),
        Constraint::Min(3),
    ])
    .areas(area);
    let [cpu_a, mem_a] =
        Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(top);
    draw_cpu(f, app, &snap, cpu_a);
    draw_mem(f, app, &snap, mem_a);
    let [g, p, n, d] = Layout::horizontal([Constraint::Ratio(1, 4); 4]).areas(mid);
    draw_gpu(f, app, &snap, g);
    draw_power(f, app, &snap, p);
    draw_net(f, app, &snap, n);
    draw_disk(f, app, &snap, d);
    draw_top(f, app, &snap, bottom);
}

pub fn draw_cpu(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let c = &s.cpu;
    let mut extra = format!(
        "{:.1}% · load {:.2} {:.2} {:.2}",
        c.usage, c.load_avg[0], c.load_avg[1], c.load_avg[2]
    );
    if let Some(se) = &s.sensors {
        if let Some(tc) = se.cpu_temp {
            extra.push_str(&format!(" · {tc:.0}°C"));
        }
    }
    let block = panel(title_with("CPU", extra, t), t);
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height < 3 {
        return;
    }
    let ncores = c.cores.len().max(1);
    // Core meters on the right; total graph on the left.
    let rows = inner.height.saturating_sub(1).max(1) as usize;
    let cols = ncores.div_ceil(rows).max(1);
    let core_w = if inner.width > 70 { 24u16 } else { 18 };
    let cores_w = (core_w * cols as u16).min(inner.width / 2);
    let [g_area, c_area] =
        Layout::horizontal([Constraint::Min(10), Constraint::Length(cores_w)]).areas(inner);

    // Header line under title: user/system split and tier freqs.
    let [g_head, g_body] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(g_area);
    let mut head = vec![
        Span::styled("user ", t.dim()),
        Span::styled(format!("{:.1}%", c.user), Style::default().fg(t.cpu)),
        Span::styled("  sys ", t.dim()),
        Span::styled(format!("{:.1}%", c.system), Style::default().fg(t.cpu_sys)),
    ];
    if let Some(se) = &s.sensors {
        for tier in &se.tiers {
            head.push(Span::styled(format!("  {} ", tier.label), t.dim()));
            head.push(Span::raw(format!(
                "{:.2}GHz",
                tier.freq_mhz as f64 / 1000.0
            )));
        }
    }
    f.render_widget(Paragraph::new(Line::from(head)), g_head);
    graph_gradient(f, g_body, &app.hist.cpu, 100.0, t);

    // Per-core meters, grouped by tier.
    let col_w = (c_area.width as usize / cols).max(10);
    let mut lines: Vec<Vec<Span>> = vec![Vec::new(); rows];
    for (i, core) in c.cores.iter().enumerate() {
        let col = i / rows;
        let row = i % rows;
        let label = format!("{}{:<2}", core.tier, i);
        let pct = format!("{:>3.0}%", core.usage);
        let bar_w = col_w.saturating_sub(label.len() + pct.len() + 3);
        let mut sp = vec![Span::styled(format!(" {label} "), t.dim())];
        sp.extend(meter(
            core.usage as f64 / 100.0,
            bar_w,
            t.level(core.usage as f64 / 100.0),
            t,
        ));
        sp.push(Span::raw(pct));
        if col > 0 || cols == 1 {
            // keep alignment
        }
        lines[row].extend(sp);
    }
    let text: Vec<Line> = lines.into_iter().map(Line::from).collect();
    f.render_widget(
        Paragraph::new(text),
        Rect {
            y: c_area.y,
            height: c_area.height,
            ..c_area
        },
    );
}

pub fn draw_mem(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let m = &s.mem;
    let total = m.total.max(1) as f64;
    let extra = format!(
        "{} / {} ({:.0}%)",
        fmt::bytes(m.used),
        fmt::bytes(m.total),
        m.used as f64 / total * 100.0
    );
    let block = panel(title_with("Memory", extra, t), t);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let w = inner.width.saturating_sub(2) as usize;
    let mut lines = Vec::new();
    lines.push(Line::from(stacked(
        &[
            (m.app as f64 / total, t.mem),
            (m.wired as f64 / total, t.mem_wired),
            (m.compressed as f64 / total, t.mem_compressed),
            (m.cached_files as f64 / total, t.mem_cached),
        ],
        w,
        t,
    )));
    let legend = |name: &'static str, v: u64, c| {
        vec![
            Span::styled("■ ", Style::default().fg(c)),
            Span::styled(format!("{name} "), t.dim()),
            Span::raw(format!("{}  ", fmt::bytes(v))),
        ]
    };
    let mut l1 = legend("App", m.app, t.mem);
    l1.extend(legend("Wired", m.wired, t.mem_wired));
    l1.extend(legend("Compressed", m.compressed, t.mem_compressed));
    lines.push(Line::from(l1));
    let mut l2 = legend("Cached", m.cached_files, t.mem_cached);
    l2.extend(vec![
        Span::styled("□ ", t.dim()),
        Span::styled("Free ", t.dim()),
        Span::raw(fmt::bytes(m.free)),
    ]);
    if m.compressed > 0 {
        l2.push(Span::styled(
            format!(
                "  ratio {:.1}x",
                m.compressed_original as f64 / m.compressed.max(1) as f64
            ),
            t.dim(),
        ));
    }
    lines.push(Line::from(l2));

    let pressure = 1.0 - m.available_pct as f64 / 100.0;
    let (plabel, pcolor) = match m.pressure_level {
        2 => ("critical", t.crit),
        1 => ("warning", t.warn),
        _ => ("normal", t.ok),
    };
    let bw = w.saturating_sub(24);
    let mut pl = vec![Span::styled("Pressure   ", t.dim())];
    pl.extend(meter(pressure, bw, pcolor, t));
    pl.push(Span::styled(
        format!(" {:>3.0}% {plabel}", pressure * 100.0),
        Style::default().fg(pcolor),
    ));
    lines.push(Line::from(pl));

    let swap_frac = if m.swap_total > 0 {
        m.swap_used as f64 / m.swap_total as f64
    } else {
        0.0
    };
    let mut sl = vec![Span::styled("Swap       ", t.dim())];
    sl.extend(meter(swap_frac, bw, t.level(swap_frac), t));
    sl.push(Span::raw(format!(
        " {}/{}",
        fmt::bytes(m.swap_used),
        fmt::bytes(m.swap_total)
    )));
    lines.push(Line::from(sl));
    lines.push(Line::from(vec![
        Span::styled("Paging     ", t.dim()),
        Span::raw(format!(
            "in {}/s  out {}/s  swap in {}/s  out {}/s",
            fmt::count(m.pageins_rate),
            fmt::count(m.pageouts_rate),
            fmt::count(m.swapins_rate),
            fmt::count(m.swapouts_rate)
        )),
    ]));
    lines.push(Line::from(vec![
        Span::styled("Compressor ", t.dim()),
        Span::raw(format!(
            "{}/s compress  {}/s decompress",
            fmt::count(m.compressions_rate),
            fmt::count(m.decompressions_rate)
        )),
    ]));
    let n = lines.len() as u16;
    f.render_widget(
        Paragraph::new(lines),
        Rect {
            height: inner.height.min(n),
            ..inner
        },
    );
    if inner.height > n + 1 {
        let g = Rect {
            y: inner.y + n,
            height: inner.height - n,
            ..inner
        };
        graph(f, g, &app.hist.mem_used, m.total as f64, t.mem);
    }
}

#[allow(clippy::too_many_arguments)]
fn small_panel_graph(
    f: &mut Frame,
    app: &App,
    area: Rect,
    title: &'static str,
    extra: String,
    lines: Vec<Line>,
    series: &crate::history::Series,
    max: f64,
    color: ratatui::style::Color,
) {
    let t = &app.theme;
    let block = panel(title_with(title, extra, t), t);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let n = (lines.len() as u16).min(inner.height);
    f.render_widget(Paragraph::new(lines), Rect { height: n, ..inner });
    if inner.height > n {
        graph(
            f,
            Rect {
                y: inner.y + n,
                height: inner.height - n,
                ..inner
            },
            series,
            max,
            color,
        );
    }
}

fn draw_gpu(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let g = &s.gpu;
    let mut lines = vec![Line::from(vec![
        Span::styled("render ", t.dim()),
        Span::raw(format!("{:.0}%", g.renderer_util)),
        Span::styled("  tiler ", t.dim()),
        Span::raw(format!("{:.0}%", g.tiler_util)),
    ])];
    let mut l2 = vec![
        Span::styled("mem ", t.dim()),
        Span::raw(fmt::bytes(g.mem_in_use)),
    ];
    if let Some(fq) = g.freq_mhz.filter(|&f| f > 0) {
        l2.push(Span::styled("  clk ", t.dim()));
        l2.push(Span::raw(fmt::mhz(fq)));
    }
    lines.push(Line::from(l2));
    let mut extra = format!("{:.0}%", g.device_util);
    if let Some(tg) = s.sensors.as_ref().and_then(|x| x.gpu_temp) {
        extra.push_str(&format!(" · {tg:.0}°C"));
    }
    small_panel_graph(
        f,
        app,
        area,
        "GPU",
        extra,
        lines,
        &app.hist.gpu,
        100.0,
        t.gpu,
    );
}

fn draw_power(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let Some(se) = &s.sensors else {
        let block = panel(title_with("Power", String::new(), t), t);
        let inner = block.inner(area);
        f.render_widget(block, area);
        let msg = s
            .warnings
            .iter()
            .find(|w| w.contains("sensor"))
            .map(String::as_str)
            .unwrap_or("waiting for sensors…");
        f.render_widget(
            Paragraph::new(Span::styled(msg.to_string(), t.dim())).wrap(Default::default()),
            inner,
        );
        return;
    };
    let lines = vec![
        Line::from(vec![
            Span::styled("cpu ", t.dim()),
            Span::raw(fmt::watts(se.cpu_power as f64)),
            Span::styled(" gpu ", t.dim()),
            Span::raw(fmt::watts(se.gpu_power as f64)),
        ]),
        Line::from(vec![
            Span::styled("ane ", t.dim()),
            Span::raw(fmt::watts(se.ane_power as f64)),
            Span::styled(" ram ", t.dim()),
            Span::raw(fmt::watts(se.ram_power as f64)),
        ]),
    ];
    let extra = format!("{} system", fmt::watts(se.sys_power as f64));
    let max = app.hist.power_sys.max().max(10.0);
    small_panel_graph(
        f,
        app,
        area,
        "Power",
        extra,
        lines,
        &app.hist.power_sys,
        max,
        t.power,
    );
}

fn draw_net(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let block = panel(
        title_with(
            "Network",
            format!(
                "↓{} ↑{}",
                fmt::rate(s.net.rx_rate),
                fmt::rate(s.net.tx_rate)
            ),
            t,
        ),
        t,
    );
    let inner = block.inner(area);
    f.render_widget(block, area);
    mirrored(
        f,
        app,
        inner,
        &app.hist.net_rx,
        &app.hist.net_tx,
        t.net_rx,
        t.net_tx,
    );
}

fn draw_disk(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let block = panel(
        title_with(
            "Disk",
            format!(
                "R {} W {}",
                fmt::rate(s.disk.read_rate),
                fmt::rate(s.disk.write_rate)
            ),
            t,
        ),
        t,
    );
    let inner = block.inner(area);
    f.render_widget(block, area);
    mirrored(
        f,
        app,
        inner,
        &app.hist.disk_r,
        &app.hist.disk_w,
        t.disk_r,
        t.disk_w,
    );
}

/// Two series: the first grows up from the middle, the second down.
pub fn mirrored(
    f: &mut Frame,
    _app: &App,
    area: Rect,
    up: &crate::history::Series,
    down: &crate::history::Series,
    cu: ratatui::style::Color,
    cd: ratatui::style::Color,
) {
    if area.height < 2 {
        return;
    }
    let max = up.max().max(down.max()).max(1024.0);
    let half = area.height / 2;
    let a = Rect {
        height: half,
        ..area
    };
    let b = Rect {
        y: area.y + half,
        height: area.height - half,
        ..area
    };
    graph(f, a, up, max, cu);
    widgets::graph_inverted(f, b, down, max, cd);
}

fn draw_top(f: &mut Frame, app: &App, s: &Snapshot, area: Rect) {
    let t = &app.theme;
    let block = panel(
        title_with(
            "Top Processes",
            format!(
                "{} processes · {} threads · {} running{}",
                s.totals.processes,
                s.totals.threads,
                s.totals.running,
                if s.totals.restricted > 0 && !app.info.is_root {
                    format!(
                        " · {} restricted (sudo for full detail)",
                        s.totals.restricted
                    )
                } else {
                    String::new()
                }
            ),
            t,
        ),
        t,
    );
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut procs: Vec<&crate::sys::Process> = s.processes.iter().filter(|p| p.pid != 0).collect();
    procs.sort_by(|a, b| {
        b.cpu_pct
            .unwrap_or(-1.0)
            .partial_cmp(&a.cpu_pct.unwrap_or(-1.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let dash = || "-".to_string();
    let rows: Vec<Vec<(String, Style)>> = procs
        .iter()
        .take(inner.height as usize)
        .map(|p| {
            let cpu = p.cpu_pct.unwrap_or(0.0) as f64;
            vec![
                (p.pid.to_string(), t.dim()),
                (
                    p.name.to_string(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                (
                    p.cpu_pct.map_or_else(dash, |v| {
                        format!("{}{v:.1}", if p.estimated { "~" } else { "" })
                    }),
                    Style::default().fg(t.level(cpu / 100.0)),
                ),
                (
                    match (p.mem_footprint, p.estimated, p.mem_resident) {
                        (Some(m), _, _) => fmt::bytes(m),
                        (None, true, Some(r)) => format!("~{}", fmt::bytes(r)),
                        _ => dash(),
                    },
                    Style::default().fg(t.mem),
                ),
                (
                    p.power_w.map_or_else(dash, |v| fmt::watts(v as f64)),
                    Style::default().fg(t.power),
                ),
                (
                    p.gpu_pct.map_or_else(dash, |v| format!("{v:.1}")),
                    Style::default().fg(t.gpu),
                ),
                (
                    p.threads.map_or_else(dash, |v| v.to_string()),
                    Style::default(),
                ),
                (p.disk_rate().map_or_else(dash, fmt::rate), Style::default()),
                (p.net_rate().map_or_else(dash, fmt::rate), Style::default()),
                (p.command.to_string(), t.dim()),
            ]
        })
        .collect();
    widgets::simple_table(
        f,
        inner,
        &[
            ("PID", 6, true),
            ("Name", 22, false),
            ("CPU%", 6, true),
            ("Memory", 8, true),
            ("Power", 8, true),
            ("GPU%", 5, true),
            ("Thr", 4, true),
            ("Disk", 9, true),
            ("Net", 9, true),
            ("Command", 10, false),
        ],
        rows,
        t,
        0,
    );
}
