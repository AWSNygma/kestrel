//! System dashboard: CPU cores, memory, GPU, power, thermals, battery,
//! network interfaces, disks and volumes.

use egui::{RichText, Ui, Vec2};

use crate::app::GuiApp;
use crate::theme;
use crate::widgets::{self, area_graph, kv, legend, meter, panel_frame, stacked_bar};
use kestrel::fmt;

pub fn show(app: &mut GuiApp, ui: &mut Ui) {
    let Some(s) = app.snap.clone() else { return };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let full = ui.available_width();
            let gap = 12.0;
            let half = (full - gap) / 2.0;

            ui.horizontal_top(|ui| {
                // CPU
                ui.allocate_ui(Vec2::new(half, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(half - 24.0);
                        let c = &s.cpu;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("CPU").strong().size(15.0));
                            ui.label(
                                RichText::new(format!(
                                    "{:.1}% · user {:.1}% · system {:.1}% · load {:.2} {:.2} {:.2}",
                                    c.usage,
                                    c.user,
                                    c.system,
                                    c.load_avg[0],
                                    c.load_avg[1],
                                    c.load_avg[2]
                                ))
                                .color(theme::DIM),
                            );
                        });
                        let w = ui.available_width();
                        area_graph(
                            ui,
                            Vec2::new(w, 110.0),
                            &[
                                (&app.hist.cpu, theme::CPU),
                                (&app.hist.cpu_sys, theme::CPU_SYS),
                            ],
                            100.0,
                            Some("total (green) · system (red)"),
                        );
                        ui.add_space(6.0);
                        let cols = if w > 520.0 { 2 } else { 1 };
                        let cw = (w - 8.0 * (cols as f32 - 1.0)) / cols as f32;
                        egui::Grid::new("cores")
                            .num_columns(cols)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                for (i, core) in c.cores.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [44.0, 14.0],
                                            egui::Label::new(
                                                RichText::new(format!("{}{}", core.tier, i))
                                                    .color(theme::DIM),
                                            ),
                                        );
                                        let fq = core
                                            .freq_mhz
                                            .map(|f| format!("  {:.2} GHz", f as f64 / 1000.0))
                                            .unwrap_or_default();
                                        meter(
                                            ui,
                                            Vec2::new(cw - 52.0, 14.0),
                                            core.usage as f64 / 100.0,
                                            theme::level(core.usage as f64 / 100.0),
                                            &format!("{:.0}%{fq}", core.usage),
                                        );
                                    });
                                    if (i + 1) % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                });
                ui.add_space(gap);
                // Memory
                ui.allocate_ui(Vec2::new(half, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(half - 24.0);
                        let m = &s.mem;
                        let total = m.total.max(1) as f64;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Memory").strong().size(15.0));
                            ui.label(
                                RichText::new(format!(
                                    "{} of {} used",
                                    fmt::bytes(m.used),
                                    fmt::bytes(m.total)
                                ))
                                .color(theme::DIM),
                            );
                        });
                        let w = ui.available_width();
                        stacked_bar(
                            ui,
                            Vec2::new(w, 18.0),
                            &[
                                (m.app as f64 / total, theme::MEM),
                                (m.wired as f64 / total, theme::MEM_WIRED),
                                (m.compressed as f64 / total, theme::MEM_COMPRESSED),
                                (m.cached_files as f64 / total, theme::MEM_CACHED),
                            ],
                        );
                        ui.horizontal_wrapped(|ui| {
                            legend(ui, theme::MEM, "App", &fmt::bytes(m.app));
                            legend(ui, theme::MEM_WIRED, "Wired", &fmt::bytes(m.wired));
                            legend(
                                ui,
                                theme::MEM_COMPRESSED,
                                "Compressed",
                                &format!(
                                    "{} ({:.1}x)",
                                    fmt::bytes(m.compressed),
                                    m.compressed_original as f64 / m.compressed.max(1) as f64
                                ),
                            );
                            legend(
                                ui,
                                theme::MEM_CACHED,
                                "Cached files",
                                &fmt::bytes(m.cached_files),
                            );
                            legend(ui, theme::BG, "Free", &fmt::bytes(m.free));
                        });
                        ui.add_space(4.0);
                        let pressure = 1.0 - m.available_pct as f64 / 100.0;
                        let (pl, pc) = match m.pressure_level {
                            2 => ("critical", theme::CRIT),
                            1 => ("warning", theme::WARN),
                            _ => ("normal", theme::OK),
                        };
                        egui::Grid::new("memgrid").num_columns(2).show(ui, |ui| {
                            ui.label(RichText::new("Pressure").color(theme::DIM));
                            meter(
                                ui,
                                Vec2::new(w - 100.0, 16.0),
                                pressure,
                                pc,
                                &format!("{:.0}% · {pl}", pressure * 100.0),
                            );
                            ui.end_row();
                            let sf = if m.swap_total > 0 {
                                m.swap_used as f64 / m.swap_total as f64
                            } else {
                                0.0
                            };
                            ui.label(RichText::new("Swap").color(theme::DIM));
                            meter(
                                ui,
                                Vec2::new(w - 100.0, 16.0),
                                sf,
                                theme::level(sf),
                                &format!(
                                    "{} / {}",
                                    fmt::bytes(m.swap_used),
                                    fmt::bytes(m.swap_total)
                                ),
                            );
                            ui.end_row();
                            kv(
                                ui,
                                "Paging",
                                format!(
                                    "in {}/s · out {}/s",
                                    fmt::count(m.pageins_rate),
                                    fmt::count(m.pageouts_rate)
                                ),
                            );
                            kv(
                                ui,
                                "Swapping",
                                format!(
                                    "in {}/s · out {}/s",
                                    fmt::count(m.swapins_rate),
                                    fmt::count(m.swapouts_rate)
                                ),
                            );
                            kv(
                                ui,
                                "Compressor",
                                format!(
                                    "{}/s compress · {}/s decompress",
                                    fmt::count(m.compressions_rate),
                                    fmt::count(m.decompressions_rate)
                                ),
                            );
                        });
                        area_graph(
                            ui,
                            Vec2::new(w, 90.0),
                            &[
                                (&app.hist.mem_used, theme::MEM),
                                (&app.hist.mem_compressed, theme::MEM_COMPRESSED),
                            ],
                            total,
                            Some("used · compressed"),
                        );
                    });
                });
            });
            ui.add_space(gap);

            ui.horizontal_top(|ui| {
                let third = (full - gap * 2.0) / 3.0;
                // Power
                ui.allocate_ui(Vec2::new(third, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(third - 24.0);
                        ui.label(RichText::new("Power").strong().size(15.0));
                        let w = ui.available_width();
                        match &s.sensors {
                            Some(se) => {
                                let total = (se.sys_power as f64).max(0.001);
                                egui::Grid::new("power").num_columns(2).show(ui, |ui| {
                                    let rail = |ui: &mut Ui, name: &str, v: f64, c| {
                                        ui.label(RichText::new(name).color(theme::DIM));
                                        meter(
                                            ui,
                                            Vec2::new(w - 80.0, 15.0),
                                            v / total,
                                            c,
                                            &fmt::watts(v),
                                        );
                                        ui.end_row();
                                    };
                                    rail(ui, "CPU", se.cpu_power as f64, theme::CPU);
                                    rail(ui, "GPU", se.gpu_power as f64, theme::GPU);
                                    rail(ui, "Neural Engine", se.ane_power as f64, theme::ACCENT);
                                    rail(ui, "Memory", se.ram_power as f64, theme::MEM);
                                    if let Some(d) = se.display_power {
                                        rail(ui, "Display", d as f64, theme::WARN);
                                    }
                                    rail(ui, "Whole system", se.sys_power as f64, theme::POWER);
                                    if let Some(d) = se.dc_in_power {
                                        rail(ui, "Charger input", d as f64, theme::OK);
                                    }
                                });
                                area_graph(
                                    ui,
                                    Vec2::new(w, 80.0),
                                    &[
                                        (&app.hist.power_sys, theme::POWER),
                                        (&app.hist.power_cpu, theme::CPU),
                                        (&app.hist.power_gpu, theme::GPU),
                                    ],
                                    app.hist.power_sys.max().max(5.0) * 1.05,
                                    Some("system · CPU · GPU"),
                                );
                            }
                            None => {
                                let msg = s
                                    .warnings
                                    .iter()
                                    .find(|w| w.contains("sensor"))
                                    .cloned()
                                    .unwrap_or_else(|| "Waiting for sensors…".into());
                                ui.label(RichText::new(msg).color(theme::DIM));
                            }
                        }
                    });
                });
                ui.add_space(gap);
                // Thermals + clusters
                ui.allocate_ui(Vec2::new(third, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(third - 24.0);
                        ui.label(RichText::new("Thermals & Clocks").strong().size(15.0));
                        let w = ui.available_width();
                        if let Some(se) = &s.sensors {
                            ui.label(
                                RichText::new(format!(
                                    "CPU {} · GPU {}",
                                    se.cpu_temp.map_or("–".into(), |t| format!("{t:.1}°C")),
                                    se.gpu_temp.map_or("–".into(), |t| format!("{t:.1}°C"))
                                ))
                                .color(theme::TEMP),
                            );
                            area_graph(
                                ui,
                                Vec2::new(w, 70.0),
                                &[
                                    (&app.hist.temp_cpu, theme::TEMP),
                                    (&app.hist.temp_gpu, theme::GPU),
                                ],
                                110.0,
                                Some("°C, CPU · GPU"),
                            );
                            egui::Grid::new("clk").num_columns(2).show(ui, |ui| {
                                for fan in &se.fans {
                                    let f = fan
                                        .max_rpm
                                        .map(|m| fan.rpm as f64 / m.max(1) as f64)
                                        .unwrap_or(0.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Fan {}",
                                            fan.name.trim_start_matches("fan")
                                        ))
                                        .color(theme::DIM),
                                    );
                                    meter(
                                        ui,
                                        Vec2::new(w - 80.0, 15.0),
                                        f,
                                        theme::level(f),
                                        &format!("{} rpm", fan.rpm),
                                    );
                                    ui.end_row();
                                }
                                for t in &se.tiers {
                                    let n = app
                                        .info
                                        .cpu_tiers
                                        .iter()
                                        .find(|x| x.0 == t.label)
                                        .map(|x| x.1)
                                        .unwrap_or(0);
                                    ui.label(
                                        RichText::new(format!("{}-cores ({n})", t.label))
                                            .color(theme::DIM),
                                    );
                                    meter(
                                        ui,
                                        Vec2::new(w - 80.0, 15.0),
                                        t.active_pct as f64 / 100.0,
                                        theme::CPU,
                                        &format!("{:.0}% @ {}", t.active_pct, fmt::mhz(t.freq_mhz)),
                                    );
                                    ui.end_row();
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "GPU ({} cores)",
                                        app.info.gpu_cores.unwrap_or(0)
                                    ))
                                    .color(theme::DIM),
                                );
                                meter(
                                    ui,
                                    Vec2::new(w - 80.0, 15.0),
                                    se.gpu_active_pct as f64 / 100.0,
                                    theme::GPU,
                                    &format!(
                                        "{:.0}% @ {}",
                                        se.gpu_active_pct,
                                        fmt::mhz(se.gpu_freq_mhz)
                                    ),
                                );
                                ui.end_row();
                            });
                        } else {
                            ui.label(RichText::new("Sensor data unavailable.").color(theme::DIM));
                        }
                    });
                });
                ui.add_space(gap);
                // Battery + GPU
                ui.allocate_ui(Vec2::new(third, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(third - 24.0);
                        ui.label(RichText::new("Battery").strong().size(15.0));
                        let w = ui.available_width();
                        match &s.battery {
                            None => {
                                ui.label(RichText::new("No battery.").color(theme::DIM));
                            }
                            Some(b) => {
                                let f = b.percent as f64 / 100.0;
                                let c = if f < 0.15 {
                                    theme::CRIT
                                } else if f < 0.3 {
                                    theme::WARN
                                } else {
                                    theme::OK
                                };
                                let state = if b.charging {
                                    "charging"
                                } else if b.fully_charged {
                                    "fully charged"
                                } else if b.external {
                                    "on AC power"
                                } else {
                                    "on battery"
                                };
                                meter(
                                    ui,
                                    Vec2::new(w, 20.0),
                                    f,
                                    c,
                                    &format!("{:.0}% · {state}", b.percent),
                                );
                                egui::Grid::new("bat").num_columns(2).show(ui, |ui| {
                                    let time = match (
                                        b.charging,
                                        b.time_to_full_min,
                                        b.time_to_empty_min,
                                        b.external,
                                    ) {
                                        (true, Some(m), _, _) => {
                                            format!("{}h {:02}m until full", m / 60, m % 60)
                                        }
                                        (false, _, Some(m), false) => {
                                            format!("{}h {:02}m remaining", m / 60, m % 60)
                                        }
                                        _ => "–".into(),
                                    };
                                    kv(ui, "Time", time);
                                    kv(
                                        ui,
                                        "Health",
                                        RichText::new(format!(
                                            "{:.1}% · {} cycles",
                                            b.health_pct, b.cycle_count
                                        ))
                                        .color(
                                            if b.health_pct < 80.0 {
                                                theme::WARN
                                            } else {
                                                theme::OK
                                            },
                                        ),
                                    );
                                    kv(
                                        ui,
                                        "Capacity",
                                        format!(
                                            "{} / {} mAh (design)",
                                            b.max_capacity_mah, b.design_capacity_mah
                                        ),
                                    );
                                    kv(
                                        ui,
                                        "Power",
                                        format!(
                                            "{:+.2} W ({:.2} V × {:+.3} A)",
                                            b.power_w, b.voltage_v, b.amperage_a
                                        ),
                                    );
                                    kv(ui, "Temperature", format!("{:.1}°C", b.temperature_c));
                                    if let Some(n) = &b.adapter_name {
                                        kv(ui, "Adapter", n.clone());
                                    }
                                });
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new("GPU").strong().size(15.0));
                        ui.label(
                            RichText::new(format!(
                                "{} · {:.0}% busy · renderer {:.0}% · tiler {:.0}% · {} in use",
                                s.gpu.name,
                                s.gpu.device_util,
                                s.gpu.renderer_util,
                                s.gpu.tiler_util,
                                fmt::bytes(s.gpu.mem_in_use)
                            ))
                            .color(theme::DIM),
                        );
                        area_graph(
                            ui,
                            Vec2::new(w, 60.0),
                            &[(&app.hist.gpu, theme::GPU)],
                            100.0,
                            None,
                        );
                    });
                });
            });
            ui.add_space(gap);

            ui.horizontal_top(|ui| {
                // Network
                ui.allocate_ui(Vec2::new(half, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(half - 24.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Network").strong().size(15.0));
                            ui.label(
                                RichText::new(format!(
                                    "↓ {}  ↑ {}",
                                    fmt::rate(s.net.rx_rate),
                                    fmt::rate(s.net.tx_rate)
                                ))
                                .color(theme::DIM),
                            );
                        });
                        let w = ui.available_width();
                        let max =
                            app.hist.net_rx.max().max(app.hist.net_tx.max()).max(1024.0) * 1.05;
                        area_graph(
                            ui,
                            Vec2::new(w, 90.0),
                            &[
                                (&app.hist.net_rx, theme::NET_RX),
                                (&app.hist.net_tx, theme::NET_TX),
                            ],
                            max,
                            Some(&format!(
                                "download (blue) · upload (pink) · peak {}",
                                fmt::rate(max)
                            )),
                        );
                        egui::Grid::new("ifaces")
                            .num_columns(5)
                            .striped(true)
                            .show(ui, |ui| {
                                for h in
                                    ["Interface", "Receive", "Send", "Total in / out", "Address"]
                                {
                                    ui.label(RichText::new(h).strong());
                                }
                                ui.end_row();
                                for i in s
                                    .net
                                    .interfaces
                                    .iter()
                                    .filter(|i| {
                                        i.rx_total + i.tx_total > 0 && (i.up || i.rx_rate > 0.0)
                                    })
                                    .take(10)
                                {
                                    ui.label(RichText::new(&i.name).color(if i.up {
                                        theme::TEXT
                                    } else {
                                        theme::DIM
                                    }));
                                    ui.label(
                                        RichText::new(fmt::rate(i.rx_rate)).color(theme::NET_RX),
                                    );
                                    ui.label(
                                        RichText::new(fmt::rate(i.tx_rate)).color(theme::NET_TX),
                                    );
                                    ui.label(format!(
                                        "{} / {}",
                                        fmt::bytes(i.rx_total),
                                        fmt::bytes(i.tx_total)
                                    ));
                                    ui.label(
                                        RichText::new(
                                            i.addresses.first().cloned().unwrap_or_default(),
                                        )
                                        .color(theme::DIM),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                });
                ui.add_space(gap);
                // Disk
                ui.allocate_ui(Vec2::new(half, 0.0), |ui| {
                    panel_frame().show(ui, |ui| {
                        ui.set_width(half - 24.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Disk").strong().size(15.0));
                            ui.label(
                                RichText::new(format!(
                                    "read {}  write {}",
                                    fmt::rate(s.disk.read_rate),
                                    fmt::rate(s.disk.write_rate)
                                ))
                                .color(theme::DIM),
                            );
                        });
                        let w = ui.available_width();
                        let max =
                            app.hist.disk_r.max().max(app.hist.disk_w.max()).max(1024.0) * 1.05;
                        area_graph(
                            ui,
                            Vec2::new(w, 90.0),
                            &[
                                (&app.hist.disk_r, theme::DISK_R),
                                (&app.hist.disk_w, theme::DISK_W),
                            ],
                            max,
                            Some(&format!(
                                "read (green) · write (orange) · peak {}",
                                fmt::rate(max)
                            )),
                        );
                        egui::Grid::new("disks")
                            .num_columns(5)
                            .striped(true)
                            .show(ui, |ui| {
                                for h in ["Device", "Read", "Write", "IOPS r/w", "Latency r/w"] {
                                    ui.label(RichText::new(h).strong());
                                }
                                ui.end_row();
                                for d in s
                                    .disk
                                    .devices
                                    .iter()
                                    .filter(|d| d.read_total + d.write_total > 0)
                                    .take(8)
                                {
                                    ui.label(&d.name).on_hover_text(&d.model);
                                    ui.label(
                                        RichText::new(fmt::rate(d.read_rate)).color(theme::DISK_R),
                                    );
                                    ui.label(
                                        RichText::new(fmt::rate(d.write_rate)).color(theme::DISK_W),
                                    );
                                    ui.label(format!(
                                        "{} / {}",
                                        fmt::count(d.read_iops),
                                        fmt::count(d.write_iops)
                                    ));
                                    ui.label(format!(
                                        "{:.2} / {:.2} ms",
                                        d.read_latency_ms, d.write_latency_ms
                                    ));
                                    ui.end_row();
                                }
                            });
                        widgets::section(ui, "Volumes");
                        for v in &s.disk.volumes {
                            let used = v.total.saturating_sub(v.available);
                            let f = used as f64 / v.total.max(1) as f64;
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [180.0, 16.0],
                                    egui::Label::new(RichText::new(&v.mount).color(theme::TEXT))
                                        .truncate(),
                                );
                                meter(
                                    ui,
                                    Vec2::new(w - 190.0, 16.0),
                                    f,
                                    theme::level(f),
                                    &format!(
                                        "{:.0}% · {} free of {}",
                                        f * 100.0,
                                        fmt::bytes(v.available),
                                        fmt::bytes(v.total)
                                    ),
                                );
                            });
                        }
                    });
                });
            });
        });
}
