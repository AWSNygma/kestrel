//! Top-level window: header, metric cards, page switch, status bar, dialogs.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Color32, RichText, Ui};

use crate::theme;
use crate::widgets::{self, Card};
use crate::{Controls, Inbox};
use kestrel::actions::{self, Signal};
use kestrel::fmt;
use kestrel::history::{ProcHistory, SysHistory};
use kestrel::sys::detail::ProcDetail;
use kestrel::sys::{Process, Snapshot, SystemInfo};
use kestrel::table::{self, BuildParams, Col, Row, ViewMode};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Processes,
    System,
}

pub struct PendingSignal {
    pub pids: Vec<i32>,
    pub label: String,
    pub signal: Signal,
}

pub struct DetailCache {
    pub pid: i32,
    pub data: ProcDetail,
    pub fetched: Instant,
    pub env_revealed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Threads,
    Files,
    Connections,
    Environment,
}

pub struct GuiApp {
    inbox: Arc<Mutex<Inbox>>,
    pub controls: Controls,
    pub info: SystemInfo,
    pub snap: Option<Arc<Snapshot>>,
    pub hist: SysHistory,
    pub proc_hist: ProcHistory,
    pub error: Option<String>,

    pub page: Page,
    pub sort: Col,
    pub desc: bool,
    pub mode: ViewMode,
    pub filter: String,
    pub only_mine: bool,
    pub collapsed: HashSet<i32>,
    pub expanded: HashSet<i32>,
    pub columns: Vec<Col>,
    pub rows: Vec<Row>,
    /// Largest value per numeric column among visible rows (for heat bars).
    pub col_max: HashMap<Col, f64>,
    pub dirty: bool,

    pub selected: Option<(i32, u64)>,
    pub scroll_to_selected: bool,
    pub detail: Option<DetailCache>,
    pub detail_tab: DetailTab,
    pub pending: Option<PendingSignal>,
    pub status: Option<(String, bool, Instant)>,
    pub my_uid: u32,
    pub focus_search: bool,
}

pub const DEFAULT_COLUMNS: &[Col] = &[
    Col::Name,
    Col::Pid,
    Col::User,
    Col::Cpu,
    Col::Mem,
    Col::Power,
    Col::Gpu,
    Col::DiskRate,
    Col::NetRate,
    Col::Threads,
    Col::Energy,
    Col::Wakeups,
    Col::Sleep,
    Col::Kind,
];

impl GuiApp {
    pub fn new(inbox: Arc<Mutex<Inbox>>, controls: Controls) -> Self {
        Self {
            inbox,
            controls,
            info: SystemInfo::default(),
            snap: None,
            hist: SysHistory::new(),
            proc_hist: ProcHistory::new(),
            error: None,
            page: Page::Processes,
            sort: Col::Cpu,
            desc: true,
            mode: ViewMode::Flat,
            filter: String::new(),
            only_mine: false,
            collapsed: HashSet::new(),
            expanded: HashSet::new(),
            columns: DEFAULT_COLUMNS.to_vec(),
            rows: Vec::new(),
            col_max: HashMap::new(),
            dirty: true,
            selected: None,
            scroll_to_selected: false,
            detail: None,
            detail_tab: DetailTab::Overview,
            pending: None,
            status: None,
            // SAFETY: getuid is always safe.
            my_uid: unsafe { libc::getuid() },
            focus_search: false,
        }
    }

    fn poll_inbox(&mut self) {
        let (info, snap, err) = match self.inbox.lock() {
            Ok(mut ib) => (ib.info.take(), ib.snap.take(), ib.error.take()),
            Err(_) => (None, None, None),
        };
        if let Some(i) = info {
            self.info = i;
        }
        if let Some(e) = err {
            self.error = Some(e);
        }
        if let Some(s) = snap {
            self.hist.push(&s);
            self.proc_hist.push(&s);
            self.snap = Some(s);
            self.dirty = true;
            self.refresh_detail(false);
        }
    }

    pub fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error, Instant::now()));
    }

    /// Sort by a column; clicking the current sort column reverses it.
    pub fn sort_by(&mut self, c: Col) {
        if self.sort == c {
            self.desc = !self.desc;
        } else {
            self.sort = c;
            self.desc = c.default_desc();
        }
        self.dirty = true;
        self.scroll_to_selected = false;
    }

    /// Sort descending by a metric (used by the summary cards).
    pub fn sort_most(&mut self, c: Col) {
        self.sort = c;
        self.desc = true;
        self.page = Page::Processes;
        self.dirty = true;
    }

    pub fn rebuild(&mut self) {
        let Some(snap) = self.snap.clone() else {
            return;
        };
        let params = BuildParams {
            mode: self.mode,
            sort: self.sort,
            desc: self.desc,
            filter: &self.filter,
            only_user: self.only_mine.then_some(self.my_uid),
            collapsed: &self.collapsed,
            expanded: &self.expanded,
            hide_kernel_idle: false,
        };
        self.rows = table::build_rows(&snap, &params);
        self.col_max.clear();
        for r in &self.rows {
            for c in &self.columns {
                if let Some(v) = r.agg.numeric(*c) {
                    let e = self.col_max.entry(*c).or_insert(0.0);
                    if v > *e {
                        *e = v;
                    }
                }
            }
        }
        self.dirty = false;
    }

    pub fn process(&self, pid: i32, start: u64) -> Option<&Process> {
        self.snap
            .as_ref()?
            .processes
            .iter()
            .find(|p| p.pid == pid && p.start_time == start)
    }

    pub fn selected_process(&self) -> Option<&Process> {
        let (pid, start) = self.selected?;
        self.process(pid, start)
    }

    pub fn select(&mut self, pid: i32, start: u64) {
        if self.selected != Some((pid, start)) {
            self.selected = Some((pid, start));
            self.detail = Some(DetailCache {
                pid,
                data: kestrel::sys::detail::inspect(pid, false),
                fetched: Instant::now(),
                env_revealed: false,
            });
        }
    }

    pub fn refresh_detail(&mut self, force: bool) {
        if let Some(d) = &mut self.detail {
            if force || d.fetched.elapsed() >= Duration::from_secs(2) {
                d.data = kestrel::sys::detail::inspect(d.pid, d.env_revealed);
                d.fetched = Instant::now();
            }
        }
    }

    /// Ask before sending a signal. For collapsed groups, targets every member.
    pub fn ask_signal(&mut self, pid: i32, sig: i32, whole_group: bool) {
        if actions::is_protected(pid) {
            self.set_status("Refusing to signal kernel_task or launchd.", true);
            return;
        }
        let name = self
            .snap
            .as_ref()
            .and_then(|s| s.processes.iter().find(|p| p.pid == pid))
            .map(|p| p.name.to_string())
            .unwrap_or_else(|| pid.to_string());
        let pids = match (&self.snap, whole_group) {
            (Some(s), true) => table::group_pids(s, self.mode, pid),
            _ => vec![pid],
        };
        let label = if pids.len() > 1 {
            format!("{name} and {} related processes", pids.len() - 1)
        } else {
            format!("{name} (pid {pid})")
        };
        self.pending = Some(PendingSignal {
            pids,
            label,
            signal: actions::signal_by_num(sig),
        });
    }

    pub fn send_pending(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let mut ok = 0;
        let mut err = None;
        for &pid in &p.pids {
            match actions::send_signal(pid, p.signal.num) {
                Ok(()) => ok += 1,
                Err(e) => {
                    err.get_or_insert(e);
                }
            }
        }
        if ok > 0 {
            self.controls.refresh_now.store(true, Ordering::Relaxed);
        }
        match err {
            None => self.set_status(format!("Sent SIG{} to {}.", p.signal.name, p.label), false),
            Some(e) => {
                let hint = if e.raw_os_error() == Some(libc::EPERM) {
                    " Processes owned by other users need administrator rights."
                } else {
                    ""
                };
                self.set_status(
                    format!("SIG{} to {} failed: {e}.{hint}", p.signal.name, p.label),
                    true,
                );
            }
        }
    }

    pub fn copy(&mut self, ctx: &egui::Context, text: String, what: &str) {
        ctx.copy_text(text);
        self.set_status(format!("Copied {what}."), false);
    }

    // ------------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Kestrel")
                    .strong()
                    .size(18.0)
                    .color(theme::ACCENT),
            );
            ui.add_space(12.0);
            for (page, label) in [(Page::Processes, "Processes"), (Page::System, "System")] {
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(14.0))
                            .selected(self.page == page),
                    )
                    .clicked()
                {
                    self.page = page;
                }
            }
            ui.add_space(16.0);
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Search processes  (⌘F)  — name, user:root, pid:123, !exclude")
                    .desired_width(340.0),
            );
            if self.focus_search {
                search.request_focus();
                self.focus_search = false;
            }
            if search.changed() {
                self.dirty = true;
                self.page = Page::Processes;
            }
            if !self.filter.is_empty() && ui.button("✕").on_hover_text("Clear search").clicked() {
                self.filter.clear();
                self.dirty = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let paused = self.controls.paused.load(Ordering::Relaxed);
                if ui
                    .button(if paused { "▶ Resume" } else { "⏸ Pause" })
                    .clicked()
                {
                    self.controls.paused.store(!paused, Ordering::Relaxed);
                }
                let mut iv = self.controls.interval_ms.load(Ordering::Relaxed);
                let before = iv;
                egui::ComboBox::from_id_salt("interval")
                    .selected_text(format!("Every {:.1}s", iv as f64 / 1000.0))
                    .show_ui(ui, |ui| {
                        for ms in [500u64, 1000, 2000, 5000] {
                            ui.selectable_value(
                                &mut iv,
                                ms,
                                format!("{:.1} s", ms as f64 / 1000.0),
                            );
                        }
                    });
                if iv != before {
                    self.controls.interval_ms.store(iv, Ordering::Relaxed);
                }
            });
        });
    }

    fn cards(&mut self, ui: &mut Ui) {
        let Some(s) = self.snap.clone() else { return };
        let n = 7.0;
        let spacing = ui.spacing().item_spacing.x;
        let w = ((ui.available_width() - spacing * (n - 1.0)) / n).max(120.0);
        let active = |c: Col| self.page == Page::Processes && self.sort == c && self.desc;
        let se = s.sensors.as_ref();
        let mut clicked: Option<Col> = None;
        ui.horizontal(|ui| {
            let c = Card {
                title: "CPU",
                value: format!("{:.0}%", s.cpu.usage),
                sub: format!(
                    "{} cores · load {:.1}{}",
                    s.cpu.cores.len(),
                    s.cpu.load_avg[0],
                    se.and_then(|x| x.cpu_temp)
                        .map(|t| format!(" · {t:.0}°C"))
                        .unwrap_or_default()
                ),
                series: vec![(&self.hist.cpu, theme::CPU)],
                max: 100.0,
                active: active(Col::Cpu),
                hint: "Click to sort processes by CPU",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::Cpu);
            }
            let m = &s.mem;
            let c = Card {
                title: "Memory",
                value: format!("{} / {}", fmt::bytes(m.used), fmt::bytes(m.total)),
                sub: format!(
                    "pressure {} · swap {}",
                    ["normal", "warning", "critical"][m.pressure_level.min(2) as usize],
                    fmt::bytes(m.swap_used)
                ),
                series: vec![(&self.hist.mem_used, theme::MEM)],
                max: m.total as f64,
                active: active(Col::Mem),
                hint: "Click to sort processes by memory",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::Mem);
            }
            let c = Card {
                title: "Power",
                value: se
                    .map(|x| fmt::watts(x.sys_power as f64))
                    .unwrap_or_else(|| "–".into()),
                sub: se
                    .map(|x| {
                        format!(
                            "CPU {} · GPU {}",
                            fmt::watts(x.cpu_power as f64),
                            fmt::watts(x.gpu_power as f64)
                        )
                    })
                    .unwrap_or_else(|| "sensors unavailable".into()),
                series: vec![(&self.hist.power_sys, theme::POWER)],
                max: self.hist.power_sys.max().max(5.0),
                active: active(Col::Power),
                hint: "Click to sort processes by measured power",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::Power);
            }
            let c = Card {
                title: "GPU",
                value: format!("{:.0}%", s.gpu.device_util),
                sub: format!(
                    "{} in use{}",
                    fmt::bytes(s.gpu.mem_in_use),
                    se.and_then(|x| x.gpu_temp)
                        .map(|t| format!(" · {t:.0}°C"))
                        .unwrap_or_default()
                ),
                series: vec![(&self.hist.gpu, theme::GPU)],
                max: 100.0,
                active: active(Col::Gpu),
                hint: "Click to sort processes by GPU",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::Gpu);
            }
            let c = Card {
                title: "Network",
                value: format!("↓ {}", fmt::rate(s.net.rx_rate)),
                sub: format!("↑ {}", fmt::rate(s.net.tx_rate)),
                series: vec![
                    (&self.hist.net_rx, theme::NET_RX),
                    (&self.hist.net_tx, theme::NET_TX),
                ],
                max: self
                    .hist
                    .net_rx
                    .max()
                    .max(self.hist.net_tx.max())
                    .max(1024.0),
                active: active(Col::NetRate),
                hint: "Click to sort processes by network traffic",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::NetRate);
            }
            let c = Card {
                title: "Disk",
                value: format!("R {}", fmt::rate(s.disk.read_rate)),
                sub: format!("W {}", fmt::rate(s.disk.write_rate)),
                series: vec![
                    (&self.hist.disk_r, theme::DISK_R),
                    (&self.hist.disk_w, theme::DISK_W),
                ],
                max: self
                    .hist
                    .disk_r
                    .max()
                    .max(self.hist.disk_w.max())
                    .max(1024.0),
                active: active(Col::DiskRate),
                hint: "Click to sort processes by disk I/O",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::DiskRate);
            }
            let (value, sub) = match &s.battery {
                Some(b) => (
                    format!("{:.0}%", b.percent),
                    format!(
                        "{} · health {:.0}%",
                        if b.charging {
                            "charging"
                        } else if b.external {
                            "on AC"
                        } else {
                            "on battery"
                        },
                        b.health_pct
                    ),
                ),
                None => ("–".into(), "no battery".into()),
            };
            let c = Card {
                title: "Battery · Energy",
                value,
                sub,
                series: vec![(&self.hist.battery, theme::OK)],
                max: 100.0,
                active: active(Col::Energy),
                hint: "Click to sort processes by total energy used since launch",
            };
            if widgets::card(ui, w, c).clicked() {
                clicked = Some(Col::Energy);
            }
        });
        if let Some(c) = clicked {
            self.sort_most(c);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(s) = &self.snap {
                ui.label(
                    RichText::new(format!(
                        "{} processes · {} threads · {} running",
                        s.totals.processes, s.totals.threads, s.totals.running
                    ))
                    .color(theme::DIM),
                );
                if s.totals.restricted > 0 && !self.info.is_root {
                    ui.label(
                        RichText::new(format!(
                            "· {} system processes show estimates (~) without administrator rights",
                            s.totals.restricted
                        ))
                        .color(theme::DIM),
                    )
                    .on_hover_text(
                        "macOS hides exact counters for other users' processes. kestrel fills in CPU and \
                         resident memory from ps. Run `sudo kestrel` in Terminal for exact values.",
                    );
                }
            }
            if let Some((text, err, at)) = &self.status {
                if at.elapsed() < Duration::from_secs(6) {
                    ui.label(RichText::new(text).color(if *err { theme::CRIT } else { theme::OK }));
                }
            }
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(theme::CRIT));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(s) = &self.snap {
                    ui.label(
                        RichText::new(format!(
                            "{} · {} · macOS {} · kestrel {:.1}% CPU",
                            self.info.chip, self.info.model, self.info.os_version, s.self_cpu_pct
                        ))
                        .color(theme::DIM),
                    );
                }
            });
        });
    }

    fn confirm_dialog(&mut self, ui: &mut Ui) {
        let Some(p) = &self.pending else { return };
        let (sig_name, sig_help, label, n) =
            (p.signal.name, p.signal.help, p.label.clone(), p.pids.len());
        let mut decision: Option<bool> = None;
        let m = egui::Modal::new(egui::Id::unique("confirm-signal")).show(ui.ctx(), |ui| {
            ui.set_width(380.0);
            ui.heading(match sig_name {
                "TERM" => "Quit process?",
                "KILL" => "Force quit process?",
                "STOP" => "Suspend process?",
                "CONT" => "Resume process?",
                _ => "Send signal?",
            });
            ui.add_space(6.0);
            ui.label(format!("Send SIG{sig_name} to {label}?"));
            ui.label(RichText::new(sig_help).color(theme::DIM));
            if n > 1 {
                ui.label(RichText::new(format!("This affects {n} processes.")).color(theme::WARN));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = matches!(sig_name, "KILL" | "TERM" | "STOP" | "QUIT");
                let btn = egui::Button::new(
                    RichText::new(format!("Send SIG{sig_name}")).color(Color32::WHITE),
                )
                .fill(if danger { theme::CRIT } else { theme::ACCENT });
                if ui.add(btn).clicked() {
                    decision = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decision = Some(false);
                }
            });
        });
        if m.should_close() && decision.is_none() {
            decision = Some(false);
        }
        match decision {
            Some(true) => self.send_pending(),
            Some(false) => self.pending = None,
            None => {}
        }
    }

    fn shortcuts(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            self.focus_search = true;
        }
        if ctx.memory(|m| m.focused().is_some()) {
            return; // typing in the search box
        }
        let (up, down, del, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Delete)
                    || (i.modifiers.command && i.key_pressed(egui::Key::Backspace)),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if self.page == Page::Processes && (up || down) && !self.rows.is_empty() {
            let cur = self
                .selected
                .and_then(|(pid, _)| self.rows.iter().position(|r| r.pid == pid))
                .unwrap_or(0);
            let next = if up {
                cur.saturating_sub(1)
            } else {
                (cur + 1).min(self.rows.len() - 1)
            };
            if let Some(snap) = self.snap.clone() {
                if let Some(p) = snap.processes.get(self.rows[next].idx) {
                    self.select(p.pid, p.start_time);
                    self.scroll_to_selected = true;
                }
            }
        }
        if del && self.pending.is_none() {
            if let Some(p) = self.selected_process() {
                let pid = p.pid;
                self.ask_signal(pid, libc::SIGTERM, false);
            }
        }
        if esc && self.pending.is_none() {
            if self.selected.is_some() {
                self.selected = None;
                self.detail = None;
            } else if !self.filter.is_empty() {
                self.filter.clear();
                self.dirty = true;
            }
        }
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl GuiApp {
    /// Draw one frame. Separate from `eframe::App::ui` so tests can drive it headlessly.
    pub fn draw(&mut self, ui: &mut Ui) {
        self.poll_inbox();
        self.shortcuts(ui);
        if self.dirty {
            self.rebuild();
        }

        egui::Panel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| {
                self.header(ui);
                ui.add_space(6.0);
                self.cards(ui);
            });
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| self.status_bar(ui));

        if self.snap.is_none() {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Collecting the first sample…")
                            .size(16.0)
                            .color(theme::DIM),
                    )
                });
            });
            return;
        }

        match self.page {
            Page::Processes => {
                if self.selected.is_some() {
                    egui::Panel::right("detail")
                        .resizable(true)
                        .default_size(440.0)
                        .frame(
                            egui::Frame::new()
                                .fill(theme::PANEL)
                                .inner_margin(egui::Margin::same(12)),
                        )
                        .show(ui, |ui| crate::detail::show(self, ui));
                }
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(theme::BG)
                            .inner_margin(egui::Margin::symmetric(8, 6)),
                    )
                    .show(ui, |ui| crate::procs::show(self, ui));
            }
            Page::System => {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(theme::BG)
                            .inner_margin(egui::Margin::same(12)),
                    )
                    .show(ui, |ui| crate::system::show(self, ui));
            }
        }
        self.confirm_dialog(ui);
        // Keep status messages fading out even without new data.
        if self
            .status
            .as_ref()
            .is_some_and(|s| s.2.elapsed() < Duration::from_secs(7))
        {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64};

    fn frame(ctx: &egui::Context, app: &mut GuiApp, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| app.draw(ui));
    }

    /// Render every page, view mode and inspector tab against live data,
    /// clicking around, to catch panics and layout bugs without a window.
    #[test]
    fn headless_frames() {
        let interval = Arc::new(AtomicU64::new(1000));
        let mut c = kestrel::sys::Collector::new(
            &kestrel::sys::Options {
                interval_ms: 1000,
                per_process_net: false,
                sensors: false,
            },
            interval.clone(),
        );
        let _ = c.sample();
        std::thread::sleep(Duration::from_millis(200));
        let inbox = Arc::new(Mutex::new(Inbox {
            info: Some(c.info.clone()),
            snap: Some(Arc::new(c.sample())),
            error: None,
        }));
        let controls = Controls {
            interval_ms: interval,
            paused: Arc::new(AtomicBool::new(false)),
            refresh_now: Arc::new(AtomicBool::new(false)),
        };
        let mut app = GuiApp::new(inbox.clone(), controls);
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        frame(&ctx, &mut app, vec![]);
        assert!(!app.rows.is_empty());

        // Cards sort descending by their metric.
        for col in [
            Col::Mem,
            Col::Power,
            Col::Gpu,
            Col::NetRate,
            Col::DiskRate,
            Col::Energy,
            Col::Cpu,
        ] {
            app.sort_most(col);
            frame(&ctx, &mut app, vec![]);
            assert_eq!((app.sort, app.desc), (col, true));
            let vals: Vec<f64> = app.rows.iter().filter_map(|r| r.agg.numeric(col)).collect();
            assert!(
                vals.windows(2).all(|w| w[0] >= w[1]),
                "{col:?} not sorted descending"
            );
        }
        // Clicking the same header again reverses.
        app.sort_by(Col::Cpu);
        assert!(!app.desc);
        app.sort_by(Col::Cpu);

        // Clicks scattered over the window (headers, rows, cards, toolbar).
        for (i, y) in [130.0f32, 170.0, 215.0, 240.0, 300.0, 450.0, 700.0]
            .iter()
            .enumerate()
        {
            for x in [60.0f32, 300.0, 700.0, 1100.0, 1380.0] {
                let pos = egui::pos2(x, *y);
                frame(
                    &ctx,
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: Default::default(),
                        },
                    ],
                );
                frame(
                    &ctx,
                    &mut app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    }],
                );
                // Never leave a confirmation pending from random clicks.
                app.pending = None;
            }
            let _ = i;
        }

        for mode in [ViewMode::Tree, ViewMode::Apps, ViewMode::Flat] {
            app.mode = mode;
            app.dirty = true;
            frame(&ctx, &mut app, vec![]);
        }
        let me = std::process::id() as i32;
        let start = app
            .snap
            .as_ref()
            .unwrap()
            .processes
            .iter()
            .find(|p| p.pid == me)
            .unwrap()
            .start_time;
        app.select(me, start);
        for t in [
            DetailTab::Overview,
            DetailTab::Threads,
            DetailTab::Files,
            DetailTab::Connections,
            DetailTab::Environment,
        ] {
            app.detail_tab = t;
            frame(&ctx, &mut app, vec![]);
        }
        app.ask_signal(me, libc::SIGCONT, false);
        assert!(app.pending.is_some());
        frame(&ctx, &mut app, vec![]);
        app.pending = None;
        app.page = Page::System;
        frame(&ctx, &mut app, vec![]);
        // New data arriving keeps everything consistent.
        inbox.lock().unwrap().snap = Some(Arc::new(c.sample()));
        frame(&ctx, &mut app, vec![]);
        // Built at runtime so no process's command line (e.g. the shell that
        // launched this test) can contain it.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        app.filter = format!("qx{}{}jz", nanos.wrapping_mul(7919), std::process::id());
        app.dirty = true;
        app.page = Page::Processes;
        frame(&ctx, &mut app, vec![]);
        let names: Vec<String> = app
            .rows
            .iter()
            .map(|r| {
                app.snap.as_ref().unwrap().processes[r.idx]
                    .command
                    .to_string()
            })
            .collect();
        assert!(app.rows.is_empty(), "{names:?} filter={:?}", app.filter);
    }
}
