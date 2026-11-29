//! Power & Sensors tab: power rails, temperatures, fans, frequencies,
//! battery, and the processes using the most energy.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::widgets::{self, graph, kv, kv_styled, meter, panel, simple_table, title_with};
use crate::app::App;
use crate::fmt;

pub fn draw(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(s) = app.snap.clone() else { return };
    let t = app.theme;
    let [top, mid, bottom] = Layout::vertical([
        Constraint::Percentage(38),
        Constraint::Percentage(32),
        Constraint::Min(6),
    ])
    .areas(area);
    let [pw, tmp] =
        Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(top);
    let [freq, bat] =
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(mid);

    // Power graph + breakdown.
    match &s.sensors {
        Some(se) => {
            let block = panel(
                title_with(
                    "Power",
                    format!(
                        "{} system · {} SoC",
                        fmt::watts(se.sys_power as f64),
                        fmt::watts(se.chip_power as f64)
                    ),
                    &t,
                ),
                &t,
            );
            let inner = block.inner(pw);
            f.render_widget(block, pw);
            let [list, g] =
                Layout::horizontal([Constraint::Length(30), Constraint::Min(10)]).areas(inner);
            let total = (se.sys_power as f64).max(0.001);
            let mut lines = Vec::new();
            let mut row = |name: &'static str, w: f64, c| {
                let mut sp = vec![Span::styled(format!("{name:<8}"), t.dim())];
                sp.extend(meter(w / total, 10, c, &t));
                sp.push(Span::raw(format!(" {:>9}", fmt::watts(w))));
                lines.push(Line::from(sp));
            };
            row("CPU", se.cpu_power as f64, t.cpu);
            row("GPU", se.gpu_power as f64, t.gpu);
            row("ANE", se.ane_power as f64, t.accent);
            row("DRAM", se.ram_power as f64, t.mem);
            if let Some(d) = se.display_power {
                row("Display", d as f64, t.warn);
            }
            row("System", se.sys_power as f64, t.power);
            if let Some(d) = se.dc_in_power {
                row("DC in", d as f64, t.ok);
            }
            f.render_widget(Paragraph::new(lines), list);
            let max = app.hist.power_sys.max().max(5.0);
            graph(f, g, &app.hist.power_sys, max * 1.05, t.power);
            if g.width > 10 {
                f.render_widget(
                    Paragraph::new(Span::styled(fmt::watts(max), t.dim())),
                    Rect { height: 1, ..g },
                );
            }
        }
        None => {
            let block = panel(title_with("Power", String::new(), &t), &t);
            let inner = block.inner(pw);
            f.render_widget(block, pw);
            let msg = s
                .warnings
                .iter()
                .find(|w| w.contains("sensor"))
                .cloned()
                .unwrap_or_else(|| "waiting for sensors…".into());
            widgets::empty_note(f, inner, &msg, &t);
        }
    }

    // Temperatures + fans.
    {
        let se = s.sensors.as_ref();
        let ct = se.and_then(|x| x.cpu_temp);
        let gt = se.and_then(|x| x.gpu_temp);
        let extra = format!(
            "CPU {} · GPU {}",
            ct.map_or("-".into(), |v| format!("{v:.1}°C")),
            gt.map_or("-".into(), |v| format!("{v:.1}°C"))
        );
        let block = panel(title_with("Thermals", extra, &t), &t);
        let inner = block.inner(tmp);
        f.render_widget(block, tmp);
        let fans = se.map(|x| x.fans.clone()).unwrap_or_default();
        let fan_h = fans.len() as u16;
        let [g, fl] =
            Layout::vertical([Constraint::Min(2), Constraint::Length(fan_h)]).areas(inner);
        let [g1, g2] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(g);
        graph(f, g1, &app.hist.temp_cpu, 110.0, t.temp);
        graph(f, g2, &app.hist.temp_gpu, 110.0, t.gpu);
        let lines: Vec<Line> = fans
            .iter()
            .map(|fan| {
                let frac = fan
                    .max_rpm
                    .map(|m| fan.rpm as f64 / m.max(1) as f64)
                    .unwrap_or(0.0);
                let mut sp = vec![Span::styled(format!("{:<6}", fan.name), t.dim())];
                sp.extend(meter(
                    frac,
                    (fl.width as usize).saturating_sub(22),
                    t.level(frac),
                    &t,
                ));
                sp.push(Span::raw(format!(" {:>5} rpm", fan.rpm)));
                Line::from(sp)
            })
            .collect();
        f.render_widget(Paragraph::new(lines), fl);
    }

    // Frequencies and residency.
    {
        let block = panel(
            title_with("Clusters & Frequencies", s.gpu.name.clone(), &t),
            &t,
        );
        let inner = block.inner(freq);
        f.render_widget(block, freq);
        let mut lines = Vec::new();
        if let Some(se) = &s.sensors {
            for tier in &se.tiers {
                let n = app
                    .info
                    .cpu_tiers
                    .iter()
                    .find(|x| x.0 == tier.label)
                    .map(|x| x.1)
                    .unwrap_or(0);
                let mut sp = vec![Span::styled(
                    format!("{}-cluster ({n:>2}) ", tier.label),
                    t.dim(),
                )];
                sp.extend(meter(tier.active_pct as f64 / 100.0, 14, t.cpu, &t));
                sp.push(Span::raw(format!(
                    " {:>5.1}% active @ {}",
                    tier.active_pct,
                    fmt::mhz(tier.freq_mhz)
                )));
                lines.push(Line::from(sp));
            }
            let mut sp = vec![Span::styled(
                format!("GPU ({:>2} cores) ", app.info.gpu_cores.unwrap_or(0)),
                t.dim(),
            )];
            sp.extend(meter(se.gpu_active_pct as f64 / 100.0, 14, t.gpu, &t));
            sp.push(Span::raw(format!(
                " {:>5.1}% active @ {}",
                se.gpu_active_pct,
                fmt::mhz(se.gpu_freq_mhz)
            )));
            lines.push(Line::from(sp));
            lines.push(Line::default());
            // Per-core frequency grid.
            let per_line = ((inner.width as usize) / 12).max(1);
            let mut sp = Vec::new();
            for (i, core) in s.cpu.cores.iter().enumerate() {
                let fq = core.freq_mhz.unwrap_or(0);
                sp.push(Span::styled(format!("{}{:<2} ", core.tier, i), t.dim()));
                sp.push(Span::styled(
                    format!(
                        "{:<7}",
                        if fq > 0 {
                            format!("{:.2}G", fq as f64 / 1000.0)
                        } else {
                            "-".into()
                        }
                    ),
                    Style::default().fg(t.level(core.usage as f64 / 100.0)),
                ));
                if (i + 1) % per_line == 0 {
                    lines.push(Line::from(std::mem::take(&mut sp)));
                }
            }
            if !sp.is_empty() {
                lines.push(Line::from(sp));
            }
        } else {
            lines.push(Line::from(Span::styled("sensor data unavailable", t.dim())));
        }
        f.render_widget(Paragraph::new(lines), inner);
    }

    // Battery.
    {
        let block = panel(title_with("Battery", String::new(), &t), &t);
        let inner = block.inner(bat);
        f.render_widget(block, bat);
        match &s.battery {
            None => widgets::empty_note(f, inner, "no battery", &t),
            Some(b) => {
                let state = if b.charging {
                    "charging"
                } else if b.fully_charged {
                    "fully charged"
                } else if b.external {
                    "on AC, not charging"
                } else {
                    "on battery"
                };
                let mut sp = vec![Span::styled(format!("{:<14}", "Charge"), t.dim())];
                let frac = b.percent as f64 / 100.0;
                let c = if frac < 0.15 {
                    t.crit
                } else if frac < 0.3 {
                    t.warn
                } else {
                    t.ok
                };
                sp.extend(meter(
                    frac,
                    (inner.width as usize).saturating_sub(30).min(30),
                    c,
                    &t,
                ));
                sp.push(Span::styled(
                    format!(" {:.0}% {state}", b.percent),
                    Style::default().fg(c),
                ));
                let time = match (
                    b.charging,
                    b.time_to_full_min,
                    b.time_to_empty_min,
                    b.external,
                ) {
                    (true, Some(m), _, _) => format!("{}h{:02}m until full", m / 60, m % 60),
                    (false, _, Some(m), false) => format!("{}h{:02}m remaining", m / 60, m % 60),
                    _ => "-".into(),
                };
                let health_c = if b.health_pct < 80.0 { t.warn } else { t.ok };
                let lines = vec![
                    Line::from(sp),
                    kv("Time", time, &t),
                    kv_styled(
                        "Health",
                        format!(
                            "{:.1}% ({} / {} mAh) · {} cycles",
                            b.health_pct, b.max_capacity_mah, b.design_capacity_mah, b.cycle_count
                        ),
                        Style::default().fg(health_c),
                        &t,
                    ),
                    kv(
                        "Power",
                        format!(
                            "{:+.2} W ({:.2} V × {:+.3} A)",
                            b.power_w, b.voltage_v, b.amperage_a
                        ),
                        &t,
                    ),
                    kv("Temperature", format!("{:.1}°C", b.temperature_c), &t),
                    kv(
                        "Adapter",
                        match (&b.adapter_name, b.adapter_watts) {
                            (Some(n), Some(w)) => format!("{n} ({w} W)"),
                            (None, Some(w)) => format!("{w} W"),
                            (Some(n), None) => n.clone(),
                            _ => {
                                if b.external {
                                    "connected".into()
                                } else {
                                    "none".into()
                                }
                            }
                        },
                        &t,
                    ),
                ];
                f.render_widget(Paragraph::new(lines), inner);
            }
        }
    }

    // Energy consumers.
    {
        let block = panel(
            title_with(
                "Processes by power",
                "measured from kernel energy counters".into(),
                &t,
            ),
            &t,
        );
        let inner = block.inner(bottom);
        f.render_widget(block, bottom);
        let mut v: Vec<&crate::sys::Process> =
            s.processes.iter().filter(|p| p.power_w.is_some()).collect();
        v.sort_by(|a, b| {
            b.power_w
                .partial_cmp(&a.power_w)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let rows = v
            .iter()
            .take(inner.height as usize)
            .map(|p| {
                vec![
                    (p.pid.to_string(), t.dim()),
                    (
                        p.name.to_string(),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    (
                        fmt::watts(p.power_w.unwrap_or(0.0) as f64),
                        Style::default().fg(t.power),
                    ),
                    (
                        p.energy_total_j.map_or("-".into(), |j| {
                            if j > 3600.0 {
                                format!("{:.2}Wh", j / 3600.0)
                            } else {
                                format!("{j:.0}J")
                            }
                        }),
                        Style::default(),
                    ),
                    (
                        p.wakeups_rate.map_or("-".into(), fmt::count),
                        Style::default(),
                    ),
                    (
                        p.cpu_pct.map_or("-".into(), |v| format!("{v:.1}")),
                        Style::default().fg(t.cpu),
                    ),
                    (
                        p.perf_core_share
                            .map_or("-".into(), |v| format!("{:.0}%", v * 100.0)),
                        t.dim(),
                    ),
                    (
                        p.gpu_pct.map_or("-".into(), |v| format!("{v:.1}")),
                        Style::default().fg(t.gpu),
                    ),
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
                ("Power", 9, true),
                ("Energy", 9, true),
                ("Wake/s", 7, true),
                ("CPU%", 6, true),
                ("Perf%", 5, true),
                ("GPU%", 5, true),
                ("Command", 10, false),
            ],
            rows,
            &t,
            0,
        );
    }
}
