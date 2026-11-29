//! The process table: click any column header to sort, click a row to inspect.

use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::app::GuiApp;
use crate::theme;
use kestrel::sys::ProcState;
use kestrel::table::{ALL_COLS, Col, ViewMode, cell_text};

/// Columns that get a heat bar behind the value.
fn heat_color(c: Col) -> Option<Color32> {
    Some(match c {
        Col::Cpu | Col::CpuTime => theme::CPU,
        Col::Mem | Col::Resident | Col::Peak => theme::MEM,
        Col::Power | Col::Energy | Col::Wakeups => theme::POWER,
        Col::Gpu | Col::GpuTime => theme::GPU,
        Col::DiskRate
        | Col::DiskRead
        | Col::DiskWrite
        | Col::DiskReadTotal
        | Col::DiskWriteTotal => theme::DISK_W,
        Col::NetRate | Col::NetRx | Col::NetTx | Col::NetRxTotal | Col::NetTxTotal => theme::NET_RX,
        _ => return None,
    })
}

fn col_width(c: Col) -> Column {
    match c {
        Col::Name => Column::initial(250.0).at_least(140.0).clip(true),
        Col::Command => Column::remainder().at_least(160.0).clip(true),
        Col::User => Column::initial(100.0).at_least(50.0).clip(true),
        Col::State | Col::Nice | Col::Prio => Column::initial(44.0).at_least(30.0),
        c => Column::initial(c.width() as f32 * 8.0 + 18.0)
            .at_least(48.0)
            .clip(true),
    }
}

pub fn show(app: &mut GuiApp, ui: &mut Ui) {
    let Some(snap) = app.snap.clone() else { return };

    // Toolbar.
    ui.horizontal(|ui| {
        ui.label(RichText::new("View").color(theme::DIM));
        for (m, label, tip) in [
            (ViewMode::Flat, "List", "Every process in one list"),
            (
                ViewMode::Tree,
                "Tree",
                "Processes nested under their parents",
            ),
            (
                ViewMode::Apps,
                "By App",
                "Helper processes grouped under the app responsible for them",
            ),
        ] {
            if ui
                .add(egui::Button::new(label).selected(app.mode == m))
                .on_hover_text(tip)
                .clicked()
            {
                app.mode = m;
                app.dirty = true;
            }
        }
        ui.separator();
        if ui
            .checkbox(&mut app.only_mine, "Only my processes")
            .changed()
        {
            app.dirty = true;
        }
        ui.separator();
        ui.menu_button("Columns ▾", |ui| {
            ui.set_min_width(320.0);
            if ui.button("Reset to default").clicked() {
                app.columns = crate::app::DEFAULT_COLUMNS.to_vec();
                app.dirty = true;
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for &c in ALL_COLS {
                        if c == Col::Name {
                            continue;
                        }
                        let mut on = app.columns.contains(&c);
                        if ui
                            .checkbox(&mut on, format!("{} — {}", c.title(), c.help()))
                            .changed()
                        {
                            if on {
                                app.columns.push(c);
                            } else {
                                app.columns.retain(|&x| x != c);
                            }
                            // Keep Command last since it stretches.
                            if let Some(i) = app.columns.iter().position(|&x| x == Col::Command) {
                                let cmd = app.columns.remove(i);
                                app.columns.push(cmd);
                            }
                            app.dirty = true;
                        }
                    }
                });
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} shown · sorted by {} {}",
                    app.rows.len(),
                    app.sort.title(),
                    if app.desc {
                        "(highest first)"
                    } else {
                        "(lowest first)"
                    }
                ))
                .color(theme::DIM),
            );
        });
    });
    ui.add_space(4.0);

    if app.dirty {
        app.rebuild();
    }
    let cols = app.columns.clone();
    let now = snap.timestamp_ms / 1000;
    let selected_pid = app.selected.map(|s| s.0);
    let scroll_row = if app.scroll_to_selected {
        selected_pid.and_then(|pid| app.rows.iter().position(|r| r.pid == pid))
    } else {
        None
    };
    app.scroll_to_selected = false;

    let mut sort_click: Option<Col> = None;
    let mut row_click: Option<(i32, u64)> = None;
    let mut toggle: Option<i32> = None;
    let mut signal: Option<(i32, i32, bool)> = None;
    let mut copy: Option<(String, &'static str)> = None;
    let mut reveal: Option<String> = None;
    let mut filter_to: Option<String> = None;

    let mut tb = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .sense(Sense::click())
        .cell_layout(Layout::left_to_right(Align::Center))
        .min_scrolled_height(0.0)
        .auto_shrink([false, false]);
    for &c in &cols {
        tb = tb.column(col_width(c));
    }
    if let Some(r) = scroll_row {
        tb = tb.scroll_to_row(r, Some(Align::Center));
    }

    tb.header(26.0, |mut header| {
        for &c in &cols {
            header.col(|ui| {
                let sorted = app.sort == c;
                let arrow = if sorted {
                    if app.desc { " ▼" } else { " ▲" }
                } else {
                    ""
                };
                let text = RichText::new(format!("{}{arrow}", c.title()))
                    .strong()
                    .color(if sorted { theme::ACCENT } else { theme::TEXT });
                let layout = if c.right_aligned() {
                    Layout::right_to_left(Align::Center)
                } else {
                    Layout::left_to_right(Align::Center)
                };
                ui.with_layout(layout, |ui| {
                    let r = ui
                        .add(egui::Button::new(text).frame(false))
                        .on_hover_text(format!(
                            "{}\nClick to sort; click again to reverse.",
                            c.help()
                        ));
                    if r.clicked() {
                        sort_click = Some(c);
                    }
                });
            });
        }
    })
    .body(|body| {
        body.rows(22.0, app.rows.len(), |mut row| {
            let i = row.index();
            let r = &app.rows[i];
            let Some(p) = snap.processes.get(r.idx) else {
                return;
            };
            row.set_selected(selected_pid == Some(p.pid));
            let dim = r.context_only || p.restricted;
            let base = if dim {
                theme::DIM
            } else {
                match p.state {
                    ProcState::Zombie => theme::CRIT,
                    ProcState::Stopped => theme::WARN,
                    _ => theme::TEXT,
                }
            };
            for &c in &cols {
                row.col(|ui| {
                    if c == Col::Name {
                        ui.add_space(r.depth as f32 * 14.0);
                        if r.has_children && app.mode != ViewMode::Flat {
                            let arrow = if r.collapsed { "▶" } else { "▼" };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(arrow).size(9.0).color(theme::DIM),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                toggle = Some(r.pid);
                            }
                        } else if app.mode != ViewMode::Flat {
                            ui.add_space(14.0);
                        }
                        let mut name = p.name.to_string();
                        if r.members > 1 {
                            name.push_str(&format!("  ({})", r.members));
                        }
                        ui.add(
                            egui::Label::new(RichText::new(name).color(base).strong())
                                .truncate()
                                .selectable(false),
                        );
                        return;
                    }
                    let text = if c == Col::Name {
                        String::new()
                    } else {
                        cell_text(c, r, p, now, 1.0)
                    };
                    if let (Some(color), Some(v)) = (heat_color(c), r.agg.numeric(c)) {
                        let max = app.col_max.get(&c).copied().unwrap_or(0.0);
                        if max > 0.0 && v > 0.0 {
                            let rect = ui.max_rect();
                            let f = (v / max).clamp(0.0, 1.0) as f32;
                            let bar = Rect::from_min_size(
                                rect.left_top() + Vec2::new(0.0, 2.0),
                                Vec2::new(rect.width() * f, rect.height() - 4.0),
                            );
                            ui.painter().rect_filled(
                                bar,
                                CornerRadius::same(3),
                                theme::with_alpha(color, 46),
                            );
                        }
                    }
                    let color = match c {
                        Col::Pid
                        | Col::Ppid
                        | Col::User
                        | Col::Command
                        | Col::Kind
                        | Col::Started => theme::DIM,
                        Col::Sleep => theme::WARN,
                        _ if dim => theme::DIM,
                        _ => base,
                    };
                    let label = egui::Label::new(RichText::new(text).color(color))
                        .truncate()
                        .selectable(false);
                    if c.right_aligned() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(label));
                    } else {
                        ui.add(label);
                    }
                });
            }
            let resp = row.response();
            if resp.clicked() {
                row_click = Some((p.pid, p.start_time));
            }
            if resp.double_clicked() && r.has_children {
                toggle = Some(r.pid);
            }
            let group = r.collapsed && r.members > 1;
            resp.context_menu(|ui| {
                ui.label(RichText::new(format!("{} ({})", p.name, p.pid)).strong());
                ui.separator();
                if ui.button("Quit (SIGTERM)").clicked() {
                    signal = Some((p.pid, libc::SIGTERM, false));
                    ui.close();
                }
                if ui.button("Force Quit (SIGKILL)").clicked() {
                    signal = Some((p.pid, libc::SIGKILL, false));
                    ui.close();
                }
                if group {
                    if ui
                        .button(format!("Quit all {} in group", r.members))
                        .clicked()
                    {
                        signal = Some((p.pid, libc::SIGTERM, true));
                        ui.close();
                    }
                    if ui
                        .button(format!("Force quit all {} in group", r.members))
                        .clicked()
                    {
                        signal = Some((p.pid, libc::SIGKILL, true));
                        ui.close();
                    }
                }
                let stopped = p.state == ProcState::Stopped;
                if ui
                    .button(if stopped { "Resume" } else { "Suspend" })
                    .clicked()
                {
                    signal = Some((
                        p.pid,
                        if stopped {
                            libc::SIGCONT
                        } else {
                            libc::SIGSTOP
                        },
                        false,
                    ));
                    ui.close();
                }
                ui.separator();
                if ui.button("Copy command line").clicked() {
                    copy = Some((p.command.to_string(), "command line"));
                    ui.close();
                }
                if ui.button("Copy PID").clicked() {
                    copy = Some((p.pid.to_string(), "PID"));
                    ui.close();
                }
                if !p.path.is_empty() && ui.button("Reveal in Finder").clicked() {
                    reveal = Some(p.path.to_string());
                    ui.close();
                }
                if ui.button("Show only this and its children").clicked() {
                    filter_to = Some(format!("pid:{}", p.pid));
                    ui.close();
                }
            });
        });
    });

    if let Some(c) = sort_click {
        app.sort_by(c);
    }
    if let Some((pid, start)) = row_click {
        app.select(pid, start);
    }
    if let Some(pid) = toggle {
        match app.mode {
            ViewMode::Tree => {
                if !app.collapsed.remove(&pid) {
                    app.collapsed.insert(pid);
                }
            }
            ViewMode::Apps => {
                if !app.expanded.remove(&pid) {
                    app.expanded.insert(pid);
                }
            }
            ViewMode::Flat => {}
        }
        app.dirty = true;
    }
    if let Some((pid, sig, group)) = signal {
        app.ask_signal(pid, sig, group);
    }
    if let Some((text, what)) = copy {
        let ctx = ui.ctx().clone();
        app.copy(&ctx, text, what);
    }
    if let Some(path) = reveal {
        if let Err(e) = kestrel::actions::reveal_in_finder(&path) {
            app.set_status(format!("Couldn't reveal: {e}"), true);
        }
    }
    if let Some(f) = filter_to {
        app.filter = f;
        app.dirty = true;
    }
}
