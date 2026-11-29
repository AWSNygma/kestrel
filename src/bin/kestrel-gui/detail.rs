//! Inspector side panel for the selected process.

use egui::{Color32, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::app::{DetailTab, GuiApp};
use crate::theme;
use crate::widgets::{self, area_graph, kv};
use kestrel::fmt;
use kestrel::sys::ProcState;
use kestrel::sys::detail::FdKind;

pub fn show(app: &mut GuiApp, ui: &mut Ui) {
    let Some((pid, start)) = app.selected else {
        return;
    };
    let Some(p) = app.process(pid, start).cloned() else {
        ui.heading(format!("Process {pid}"));
        ui.label(RichText::new("This process has exited.").color(theme::DIM));
        if ui.button("Close").clicked() {
            app.selected = None;
            app.detail = None;
        }
        return;
    };
    let dash = || "–".to_string();

    // Title + actions.
    ui.horizontal(|ui| {
        ui.label(RichText::new(p.name.to_string()).size(18.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("✕").on_hover_text("Close (Esc)").clicked() {
                app.selected = None;
                app.detail = None;
            }
        });
    });
    ui.label(
        RichText::new(format!("PID {} · {} · {}", p.pid, p.user, p.state.long())).color(theme::DIM),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let quit = egui::Button::new(RichText::new("Quit").color(Color32::WHITE))
            .fill(theme::with_alpha(theme::CRIT, 180));
        if ui
            .add(quit)
            .on_hover_text("Ask the process to exit (SIGTERM)")
            .clicked()
        {
            app.ask_signal(p.pid, libc::SIGTERM, false);
        }
        let force =
            egui::Button::new(RichText::new("Force Quit").color(Color32::WHITE)).fill(theme::CRIT);
        if ui
            .add(force)
            .on_hover_text("Kill immediately (SIGKILL)")
            .clicked()
        {
            app.ask_signal(p.pid, libc::SIGKILL, false);
        }
        let stopped = p.state == ProcState::Stopped;
        if ui
            .button(if stopped { "Resume" } else { "Suspend" })
            .clicked()
        {
            app.ask_signal(
                p.pid,
                if stopped {
                    libc::SIGCONT
                } else {
                    libc::SIGSTOP
                },
                false,
            );
        }
        ui.menu_button("More ▾", |ui| {
            for s in kestrel::actions::SIGNALS {
                if ui.button(format!("SIG{} — {}", s.name, s.help)).clicked() {
                    app.ask_signal(p.pid, s.num, false);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Copy command line").clicked() {
                let ctx = ui.ctx().clone();
                app.copy(&ctx, p.command.to_string(), "command line");
                ui.close();
            }
            if !p.path.is_empty() && ui.button("Reveal in Finder").clicked() {
                let _ = kestrel::actions::reveal_in_finder(&p.path);
                ui.close();
            }
        });
    });
    if p.restricted {
        ui.label(
            RichText::new("Owned by another user: exact counters need administrator rights. Values marked ~ are estimates.")
                .color(theme::WARN),
        );
    }
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        for (t, label) in [
            (DetailTab::Overview, "Overview"),
            (DetailTab::Threads, "Threads"),
            (DetailTab::Files, "Files"),
            (DetailTab::Connections, "Connections"),
            (DetailTab::Environment, "Environment"),
        ] {
            if ui
                .add(egui::Button::new(label).selected(app.detail_tab == t))
                .clicked()
            {
                app.detail_tab = t;
            }
        }
    });
    ui.separator();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match app.detail_tab {
            DetailTab::Overview => {
                let w = ui.available_width();
                if let Some(h) = app.proc_hist.get(p.pid, p.start_time) {
                    let half = (w - 8.0) / 2.0;
                    let size = Vec2::new(half, 54.0);
                    egui::Grid::new("graphs")
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!("CPU {:.1}%", h.cpu.last()))
                                        .color(theme::CPU),
                                );
                                area_graph(
                                    ui,
                                    size,
                                    &[(&h.cpu, theme::CPU)],
                                    h.cpu.max().max(10.0),
                                    None,
                                );
                            });
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Memory {}",
                                        fmt::bytes(h.mem.last() as u64)
                                    ))
                                    .color(theme::MEM),
                                );
                                area_graph(
                                    ui,
                                    size,
                                    &[(&h.mem, theme::MEM)],
                                    h.mem.max().max(1.0) * 1.1,
                                    None,
                                );
                            });
                            ui.end_row();
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!("Power {}", fmt::watts(h.power.last())))
                                        .color(theme::POWER),
                                );
                                area_graph(
                                    ui,
                                    size,
                                    &[(&h.power, theme::POWER)],
                                    h.power.max().max(0.05),
                                    None,
                                );
                            });
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Disk {} · Net {}",
                                        fmt::rate(h.disk.last()),
                                        fmt::rate(h.net.last())
                                    ))
                                    .color(theme::DISK_W),
                                );
                                area_graph(
                                    ui,
                                    size,
                                    &[(&h.disk, theme::DISK_W), (&h.net, theme::NET_RX)],
                                    h.disk.max().max(h.net.max()).max(1024.0),
                                    None,
                                );
                            });
                            ui.end_row();
                        });
                }
                ui.add_space(6.0);
                let rate = |v: Option<f64>| v.map_or_else(dash, fmt::rate);
                let est = if p.estimated { "~" } else { "" };
                widgets::section(ui, "Resources");
                egui::Grid::new("res")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        kv(
                            ui,
                            "CPU",
                            p.cpu_pct
                                .map_or_else(dash, |v| format!("{est}{v:.1}%  (100% = one core)")),
                        );
                        kv(
                            ui,
                            "CPU time",
                            p.cpu_time_ns.map_or_else(dash, fmt::cpu_time),
                        );
                        kv(
                            ui,
                            "Waiting for CPU",
                            p.cpu_wait_pct.map_or_else(dash, |v| format!("{v:.1}%")),
                        );
                        kv(
                            ui,
                            "On performance cores",
                            p.perf_core_share
                                .map_or_else(dash, |v| format!("{:.0}%", v * 100.0)),
                        );
                        kv(
                            ui,
                            "Instructions / cycle",
                            p.ipc.map_or_else(dash, |v| format!("{v:.2}")),
                        );
                        kv(ui, "Memory", p.mem_footprint.map_or_else(dash, fmt::bytes));
                        kv(
                            ui,
                            "Resident",
                            p.mem_resident
                                .map_or_else(dash, |v| format!("{est}{}", fmt::bytes(v))),
                        );
                        kv(ui, "Peak memory", p.mem_peak.map_or_else(dash, fmt::bytes));
                        kv(ui, "Virtual", p.mem_virtual.map_or_else(dash, fmt::bytes));
                        kv(
                            ui,
                            "Power",
                            p.power_w.map_or_else(dash, |v| fmt::watts(v as f64)),
                        );
                        kv(
                            ui,
                            "Energy since launch",
                            p.energy_total_j
                                .map_or_else(dash, |j| format!("{j:.1} J ({:.3} Wh)", j / 3600.0)),
                        );
                        kv(
                            ui,
                            "Wakeups",
                            p.wakeups_rate
                                .map_or_else(dash, |v| format!("{}/s", fmt::count(v))),
                        );
                        kv(
                            ui,
                            "GPU",
                            p.gpu_pct.map_or_else(dash, |v| format!("{v:.1}%")),
                        );
                        kv(
                            ui,
                            "GPU time",
                            p.gpu_time_ns.map_or_else(dash, fmt::cpu_time),
                        );
                        kv(
                            ui,
                            "Disk read",
                            format!(
                                "{} ({} total)",
                                rate(p.disk_read_rate),
                                p.disk_read_total.map_or_else(dash, fmt::bytes)
                            ),
                        );
                        kv(
                            ui,
                            "Disk write",
                            format!(
                                "{} ({} total)",
                                rate(p.disk_write_rate),
                                p.disk_write_total.map_or_else(dash, fmt::bytes)
                            ),
                        );
                        kv(
                            ui,
                            "Network in",
                            format!(
                                "{} ({} total)",
                                rate(p.net_rx_rate),
                                p.net_rx_total.map_or_else(dash, fmt::bytes)
                            ),
                        );
                        kv(
                            ui,
                            "Network out",
                            format!(
                                "{} ({} total)",
                                rate(p.net_tx_rate),
                                p.net_tx_total.map_or_else(dash, fmt::bytes)
                            ),
                        );
                        kv(
                            ui,
                            "Threads",
                            format!(
                                "{} ({} running)",
                                p.threads.map_or_else(dash, |v| v.to_string()),
                                p.running_threads.unwrap_or(0)
                            ),
                        );
                        kv(
                            ui,
                            "Open files",
                            p.open_files.map_or_else(dash, |v| v.to_string()),
                        );
                        kv(
                            ui,
                            "Page faults",
                            p.faults_rate
                                .map_or_else(dash, |v| format!("{}/s", fmt::count(v))),
                        );
                        kv(
                            ui,
                            "Context switches",
                            p.csw_rate
                                .map_or_else(dash, |v| format!("{}/s", fmt::count(v))),
                        );
                        kv(
                            ui,
                            "System calls",
                            p.syscalls_rate
                                .map_or_else(dash, |v| format!("{}/s", fmt::count(v))),
                        );
                        for a in &p.assertions {
                            let label = match a.blocks() {
                                Some(b) => format!("Keeps {b} awake"),
                                None => a.kind.clone(),
                            };
                            kv(ui, &label, RichText::new(a.name.clone()).color(theme::WARN));
                        }
                    });

                let snap = app.snap.clone();
                let name_of = |pid: i32| {
                    snap.as_ref()
                        .and_then(|s| s.processes.iter().find(|x| x.pid == pid))
                        .map(|x| x.name.to_string())
                        .unwrap_or_default()
                };
                let now = snap.as_ref().map(|s| s.timestamp_ms / 1000).unwrap_or(0);
                widgets::section(ui, "Process");
                egui::Grid::new("proc")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        kv(ui, "Parent", format!("{} ({})", name_of(p.ppid), p.ppid));
                        kv(
                            ui,
                            "App",
                            format!("{} ({})", name_of(p.responsible_pid), p.responsible_pid),
                        );
                        kv(ui, "User", format!("{} ({})", p.user, p.uid));
                        kv(
                            ui,
                            "Kind",
                            if p.translated {
                                "Intel (Rosetta 2)"
                            } else {
                                "Apple Silicon"
                            },
                        );
                        kv(
                            ui,
                            "Started",
                            format!(
                                "{} ({} ago)",
                                fmt::local_time(p.start_time, now),
                                fmt::duration_secs(now.saturating_sub(p.start_time))
                            ),
                        );
                        kv(
                            ui,
                            "Nice / priority",
                            format!("{} / {}", p.nice, p.priority),
                        );
                        kv(ui, "Executable", p.path.to_string());
                        let cwd = app
                            .detail
                            .as_ref()
                            .and_then(|d| d.data.cwd.clone())
                            .unwrap_or_else(dash);
                        kv(ui, "Working folder", cwd);
                    });
                widgets::section(ui, "Command line");
                ui.add(
                    egui::Label::new(RichText::new(p.command.to_string()).monospace().size(11.0))
                        .wrap(),
                );
                if let Some(q) = app.detail.as_ref().and_then(|d| d.data.qos.clone()) {
                    let total = (q.user_interactive_ns
                        + q.user_initiated_ns
                        + q.default_ns
                        + q.legacy_ns
                        + q.utility_ns
                        + q.background_ns
                        + q.maintenance_ns)
                        .max(1) as f64;
                    widgets::section(ui, "CPU time by priority class (QoS)");
                    for (label, v, c) in [
                        ("User interactive", q.user_interactive_ns, theme::CRIT),
                        ("User initiated", q.user_initiated_ns, theme::WARN),
                        ("Default", q.default_ns + q.legacy_ns, theme::ACCENT),
                        ("Utility", q.utility_ns, theme::OK),
                        ("Background", q.background_ns + q.maintenance_ns, theme::DIM),
                    ] {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [120.0, 16.0],
                                egui::Label::new(RichText::new(label).color(theme::DIM)),
                            );
                            widgets::meter(
                                ui,
                                Vec2::new(ui.available_width() - 70.0, 14.0),
                                v as f64 / total,
                                c,
                                "",
                            );
                            ui.label(format!("{:.0}%", v as f64 / total * 100.0));
                        });
                    }
                }
            }
            DetailTab::Threads => {
                let Some(d) = &app.detail else { return };
                if d.data.threads.is_empty() {
                    ui.label(
                        RichText::new(d.data.error.clone().unwrap_or_else(|| "No threads.".into()))
                            .color(theme::DIM),
                    );
                    return;
                }
                TableBuilder::new(ui)
                    .striped(true)
                    .column(Column::initial(80.0))
                    .column(Column::initial(60.0))
                    .column(Column::initial(80.0))
                    .column(Column::initial(90.0))
                    .column(Column::remainder())
                    .header(20.0, |mut h| {
                        for t in ["Thread", "CPU%", "CPU time", "State", "Name"] {
                            h.col(|ui| {
                                ui.strong(t);
                            });
                        }
                    })
                    .body(|b| {
                        b.rows(20.0, d.data.threads.len(), |mut row| {
                            let t = &d.data.threads[row.index()];
                            row.col(|ui| {
                                ui.label(RichText::new(t.id.to_string()).color(theme::DIM));
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(format!("{:.1}", t.cpu_pct))
                                        .color(theme::level(t.cpu_pct as f64 / 100.0)),
                                );
                            });
                            row.col(|ui| {
                                ui.label(fmt::cpu_time(t.user_ns + t.system_ns));
                            });
                            row.col(|ui| {
                                ui.label(t.state);
                            });
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(if t.name.is_empty() {
                                        "–".to_string()
                                    } else {
                                        t.name.clone()
                                    })
                                    .truncate(),
                                );
                            });
                        });
                    });
            }
            DetailTab::Files | DetailTab::Connections => {
                let Some(d) = &app.detail else { return };
                let sockets = app.detail_tab == DetailTab::Connections;
                let list: Vec<_> = d
                    .data
                    .fds
                    .iter()
                    .filter(|f| matches!(f.kind, FdKind::Socket) == sockets)
                    .collect();
                if list.is_empty() {
                    let msg = d.data.error.clone().unwrap_or_else(|| {
                        if sockets {
                            "No network connections."
                        } else {
                            "No open files."
                        }
                        .into()
                    });
                    ui.label(RichText::new(msg).color(theme::DIM));
                    return;
                }
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        list.len(),
                        if sockets { "sockets" } else { "descriptors" }
                    ))
                    .color(theme::DIM),
                );
                TableBuilder::new(ui)
                    .striped(true)
                    .column(Column::initial(44.0))
                    .column(Column::initial(70.0))
                    .column(Column::remainder())
                    .header(20.0, |mut h| {
                        for t in ["FD", "Type", if sockets { "Endpoint" } else { "Path" }] {
                            h.col(|ui| {
                                ui.strong(t);
                            });
                        }
                    })
                    .body(|b| {
                        b.rows(20.0, list.len(), |mut row| {
                            let f = list[row.index()];
                            let kind = match &f.kind {
                                FdKind::File => "file".to_string(),
                                FdKind::Socket => "socket".to_string(),
                                FdKind::Pipe => "pipe".to_string(),
                                FdKind::Kqueue => "kqueue".to_string(),
                                FdKind::Other(s) => s.clone(),
                            };
                            row.col(|ui| {
                                ui.label(RichText::new(f.fd.to_string()).color(theme::DIM));
                            });
                            row.col(|ui| {
                                ui.label(kind);
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(f.description.clone()).truncate());
                            });
                        });
                    });
            }
            DetailTab::Environment => {
                let revealed = app.detail.as_ref().is_some_and(|d| d.env_revealed);
                if !revealed {
                    ui.label(
                        RichText::new("Environment variables can contain passwords and API keys.")
                            .color(theme::DIM),
                    );
                    if ui.button("Show environment variables").clicked() {
                        if let Some(d) = &mut app.detail {
                            d.env_revealed = true;
                        }
                        app.refresh_detail(true);
                    }
                    return;
                }
                let Some(d) = &app.detail else { return };
                if d.data.env.is_empty() {
                    ui.label(
                        RichText::new("Not readable (another user's process) or empty.")
                            .color(theme::DIM),
                    );
                    return;
                }
                egui::Grid::new("env")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        for e in &d.data.env {
                            let (k, v) = e.split_once('=').unwrap_or((e, ""));
                            ui.label(RichText::new(k).color(theme::ACCENT).monospace());
                            ui.add(egui::Label::new(RichText::new(v).monospace()).wrap());
                            ui.end_row();
                        }
                    });
            }
        });
}
