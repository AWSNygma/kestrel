//! Application state and input handling.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::actions::{self, SIGNALS, Signal};
use crate::history::{ProcHistory, SysHistory};
use crate::sys::detail::{self, ProcDetail};
use crate::sys::{CollectorHandle, Snapshot, SystemInfo};
use crate::table::{self, BuildParams, Col, PRESETS, Preset, Row, ViewMode};
use crate::ui::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Tab {
    Overview,
    Processes,
    Network,
    Disk,
    Hardware,
}

pub const TABS: &[Tab] = &[
    Tab::Overview,
    Tab::Processes,
    Tab::Network,
    Tab::Disk,
    Tab::Hardware,
];

impl Tab {
    pub fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Processes => "Processes",
            Tab::Network => "Network",
            Tab::Disk => "Disk",
            Tab::Hardware => "Power & Sensors",
        }
    }
    pub fn by_name(s: &str) -> Option<Tab> {
        let s = s.to_ascii_lowercase();
        TABS.iter().copied().find(|t| {
            let t_l = t.title().to_ascii_lowercase();
            t_l.starts_with(&s)
                || (s == "power" || s == "sensors" || s == "hw") && *t == Tab::Hardware
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailTab {
    Summary,
    Threads,
    Files,
    Connections,
    Environment,
}

pub const DETAIL_TABS: &[DetailTab] = &[
    DetailTab::Summary,
    DetailTab::Threads,
    DetailTab::Files,
    DetailTab::Connections,
    DetailTab::Environment,
];

impl DetailTab {
    pub fn title(self) -> &'static str {
        match self {
            DetailTab::Summary => "Summary",
            DetailTab::Threads => "Threads",
            DetailTab::Files => "Open Files",
            DetailTab::Connections => "Connections",
            DetailTab::Environment => "Environment",
        }
    }
}

pub struct DetailView {
    pub pid: i32,
    pub start: u64,
    pub data: ProcDetail,
    pub fetched: Instant,
    pub tab: DetailTab,
    pub scroll: usize,
    pub env_revealed: bool,
}

pub enum Dialog {
    Help {
        scroll: u16,
    },
    /// `pids` holds every target: just `pid`, or a whole collapsed group/subtree.
    SignalMenu {
        pid: i32,
        name: String,
        pids: Vec<i32>,
        cursor: usize,
    },
    Confirm {
        pid: i32,
        name: String,
        pids: Vec<i32>,
        signal: Signal,
    },
    Renice {
        pid: i32,
        name: String,
        value: i32,
    },
    Columns {
        cursor: usize,
    },
}

/// Screen regions recorded while drawing, for mouse hit-testing.
#[derive(Default)]
pub struct HitMap {
    pub tabs: Vec<(Rect, Tab)>,
    pub table: Rect,
    pub table_header_y: u16,
    pub table_first_row_y: u16,
    pub columns: Vec<(u16, u16, Col)>,
    pub presets: Vec<(Rect, Preset)>,
    pub detail_tabs: Vec<(Rect, DetailTab)>,
}

pub struct Status {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

pub struct App {
    pub info: SystemInfo,
    pub snap: Option<Arc<Snapshot>>,
    pub hist: SysHistory,
    pub proc_hist: ProcHistory,
    pub theme: Theme,
    pub collector: CollectorHandle,

    pub tab: Tab,
    pub preset: Preset,
    pub columns: Vec<Col>,
    pub sort: Col,
    pub desc: bool,
    pub mode: ViewMode,
    pub filter: String,
    pub filter_editing: bool,
    pub only_mine: bool,
    /// Show CPU% as a share of the whole machine instead of per core.
    pub cpu_whole_machine: bool,
    pub collapsed: HashSet<i32>,
    pub expanded: HashSet<i32>,

    pub rows: Vec<Row>,
    pub sel: usize,
    pub sel_pid: Option<i32>,
    pub offset: usize,
    pub table_height: usize,
    pub hscroll: usize,

    pub detail: Option<DetailView>,
    pub dialog: Option<Dialog>,
    pub status: Option<Status>,
    pub paused: bool,
    pub hit: HitMap,
    pub quit: bool,
    pub dirty: bool,
    pub my_uid: u32,
    pub last_click: Option<(Instant, u16, u16)>,
}

pub struct StartOptions {
    pub tab: Tab,
    pub preset: Preset,
    pub columns: Option<Vec<Col>>,
    pub sort: Option<Col>,
    pub desc: Option<bool>,
    pub mode: ViewMode,
    pub filter: String,
    pub theme: Theme,
    pub only_mine: bool,
    pub cpu_whole_machine: bool,
}

impl App {
    pub fn new(collector: CollectorHandle, info: SystemInfo, opts: StartOptions) -> Self {
        let sort = opts.sort.unwrap_or(opts.preset.default_sort());
        let desc = opts.desc.unwrap_or(sort.default_desc());
        let columns = opts
            .columns
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| opts.preset.columns().to_vec());
        Self {
            info,
            snap: None,
            hist: SysHistory::new(),
            proc_hist: ProcHistory::new(),
            theme: opts.theme,
            collector,
            tab: opts.tab,
            preset: opts.preset,
            columns,
            sort,
            desc,
            mode: opts.mode,
            filter: opts.filter,
            filter_editing: false,
            only_mine: opts.only_mine,
            cpu_whole_machine: opts.cpu_whole_machine,
            collapsed: HashSet::new(),
            expanded: HashSet::new(),
            rows: Vec::new(),
            sel: 0,
            sel_pid: None,
            offset: 0,
            table_height: 20,
            hscroll: 0,
            detail: None,
            dialog: None,
            status: None,
            paused: false,
            hit: HitMap::default(),
            quit: false,
            dirty: true,
            // SAFETY: getuid is always safe.
            my_uid: unsafe { libc::getuid() },
            last_click: None,
        }
    }

    /// Current preferences, for saving on exit.
    pub fn to_config(&self) -> crate::config::Config {
        crate::config::Config {
            interval_ms: self.interval(),
            tab: self.tab,
            preset: self.preset,
            columns: self.columns.clone(),
            sort: Some(self.sort),
            desc: self.desc,
            mode: self.mode,
            only_mine: self.only_mine,
            cpu_whole_machine: self.cpu_whole_machine,
        }
    }

    pub fn on_snapshot(&mut self, s: Arc<Snapshot>) {
        self.hist.push(&s);
        self.proc_hist.push(&s);
        self.snap = Some(s);
        self.dirty = true;
        self.refresh_detail(false);
    }

    pub fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some(Status {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    pub fn status_text(&self) -> Option<&Status> {
        self.status
            .as_ref()
            .filter(|s| s.at.elapsed() < Duration::from_secs(if s.error { 8 } else { 4 }))
    }

    /// Rebuild rows from the current snapshot, keeping the selection on the same pid.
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
        if let Some(pid) = self.sel_pid {
            if let Some(i) = self.rows.iter().position(|r| r.pid == pid) {
                self.sel = i;
            }
        }
        self.clamp_selection();
        self.dirty = false;
    }

    fn clamp_selection(&mut self) {
        if self.rows.is_empty() {
            self.sel = 0;
            self.offset = 0;
            return;
        }
        self.sel = self.sel.min(self.rows.len() - 1);
        self.sel_pid = Some(self.rows[self.sel].pid);
        let h = self.table_height.max(1);
        if self.sel < self.offset {
            self.offset = self.sel;
        } else if self.sel >= self.offset + h {
            self.offset = self.sel + 1 - h;
        }
        self.offset = self.offset.min(self.rows.len().saturating_sub(h));
    }

    pub fn selected_process(&self) -> Option<&crate::sys::Process> {
        let snap = self.snap.as_ref()?;
        let row = self.rows.get(self.sel)?;
        snap.processes.get(row.idx).filter(|p| p.pid == row.pid)
    }

    fn move_sel(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let n = self.rows.len() as isize;
        self.sel = (self.sel as isize + delta).clamp(0, n - 1) as usize;
        self.sel_pid = Some(self.rows[self.sel].pid);
        self.clamp_selection();
    }

    fn set_sort(&mut self, c: Col) {
        if self.sort == c {
            self.desc = !self.desc;
        } else {
            self.sort = c;
            self.desc = c.default_desc();
        }
        self.dirty = true;
        self.set_status(
            format!(
                "sorted by {} {}",
                c.title(),
                if self.desc { "▼" } else { "▲" }
            ),
            false,
        );
    }

    fn set_preset(&mut self, p: Preset) {
        self.preset = p;
        self.columns = p.columns().to_vec();
        self.sort = p.default_sort();
        self.desc = self.sort.default_desc();
        self.hscroll = 0;
        self.dirty = true;
    }

    fn cycle_preset(&mut self, fwd: bool) {
        let i = PRESETS.iter().position(|&p| p == self.preset).unwrap_or(0);
        let n = PRESETS.len();
        let j = if fwd { (i + 1) % n } else { (i + n - 1) % n };
        self.set_preset(PRESETS[j]);
    }

    fn cycle_sort(&mut self, fwd: bool) {
        let sortable: Vec<Col> = self
            .columns
            .iter()
            .copied()
            .filter(|c| *c != Col::Command)
            .collect();
        if sortable.is_empty() {
            return;
        }
        let i = sortable.iter().position(|&c| c == self.sort).unwrap_or(0);
        let n = sortable.len();
        let j = if fwd { (i + 1) % n } else { (i + n - 1) % n };
        self.sort = sortable[j];
        self.desc = self.sort.default_desc();
        self.dirty = true;
    }

    fn set_tab(&mut self, t: Tab) {
        self.tab = t;
        self.dirty = true;
    }

    pub fn set_interval(&mut self, ms: u64) {
        let ms = ms.clamp(250, 10_000);
        self.collector.interval_ms.store(ms, Ordering::Relaxed);
        self.set_status(format!("update interval {:.2}s", ms as f64 / 1000.0), false);
    }

    fn interval(&self) -> u64 {
        self.collector.interval_ms.load(Ordering::Relaxed)
    }

    // ------------------------------------------------------------------
    // Detail view
    // ------------------------------------------------------------------

    pub fn open_detail(&mut self) {
        let Some(p) = self.selected_process() else {
            return;
        };
        let (pid, start) = (p.pid, p.start_time);
        self.detail = Some(DetailView {
            pid,
            start,
            data: detail::inspect(pid, false),
            fetched: Instant::now(),
            tab: DetailTab::Summary,
            scroll: 0,
            env_revealed: false,
        });
    }

    fn refresh_detail(&mut self, force: bool) {
        let Some(d) = &mut self.detail else { return };
        if force || d.fetched.elapsed() >= Duration::from_secs(2) {
            d.data = detail::inspect(d.pid, d.env_revealed);
            d.fetched = Instant::now();
        }
    }

    pub fn detail_process(&self) -> Option<&crate::sys::Process> {
        let d = self.detail.as_ref()?;
        self.snap
            .as_ref()?
            .processes
            .iter()
            .find(|p| p.pid == d.pid && p.start_time == d.start)
    }

    // ------------------------------------------------------------------
    // Actions
    // ------------------------------------------------------------------

    /// What an action applies to: the inspected process, the selected
    /// process, or (for a collapsed tree branch or app group) every process
    /// in it. Returns (primary pid, label, all pids).
    fn target(&self) -> Option<(i32, String, Vec<i32>)> {
        if let Some(d) = &self.detail {
            let name = self
                .detail_process()
                .map(|p| p.name.to_string())
                .unwrap_or_default();
            return Some((d.pid, name, vec![d.pid]));
        }
        if self.tab != Tab::Processes {
            return None;
        }
        let p = self.selected_process()?;
        let row = self.rows.get(self.sel)?;
        let mut pids = vec![p.pid];
        if row.collapsed && row.members > 1 {
            if let Some(snap) = &self.snap {
                pids = group_pids(snap, self.mode, p.pid);
            }
        }
        Some((p.pid, p.name.to_string(), pids))
    }

    fn ask_signal(&mut self, sig: i32) {
        let Some((pid, name, pids)) = self.target() else {
            return;
        };
        if actions::is_protected(pid) {
            self.set_status("refusing to signal kernel_task or launchd", true);
            return;
        }
        self.dialog = Some(Dialog::Confirm {
            pid,
            name,
            pids,
            signal: actions::signal_by_num(sig),
        });
    }

    fn do_signal(&mut self, pid: i32, name: &str, pids: &[i32], sig: Signal) {
        let mut ok = 0;
        let mut first_err: Option<std::io::Error> = None;
        for &p in pids {
            match actions::send_signal(p, sig.num) {
                Ok(()) => ok += 1,
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        if ok > 0 {
            self.collector.refresh_now.store(true, Ordering::Relaxed);
        }
        let who = if pids.len() > 1 {
            format!("{name} group ({ok}/{} processes)", pids.len())
        } else {
            format!("{name} ({pid})")
        };
        match first_err {
            None => self.set_status(format!("sent SIG{} to {who}", sig.name), false),
            Some(e) => {
                let hint = if e.raw_os_error() == Some(libc::EPERM) {
                    " — try running kestrel with sudo"
                } else {
                    ""
                };
                self.set_status(format!("SIG{} {who} failed: {e}{hint}", sig.name), true);
            }
        }
    }

    fn toggle_suspend(&mut self) {
        let Some((pid, name, pids)) = self.target() else {
            return;
        };
        let stopped = self
            .snap
            .as_ref()
            .and_then(|s| s.processes.iter().find(|p| p.pid == pid))
            .is_some_and(|p| p.state == crate::sys::ProcState::Stopped);
        if stopped {
            self.do_signal(pid, &name, &pids, actions::signal_by_num(libc::SIGCONT));
        } else {
            self.dialog = Some(Dialog::Confirm {
                pid,
                name,
                pids,
                signal: actions::signal_by_num(libc::SIGSTOP),
            });
        }
    }

    fn copy_selected(&mut self, what: &str) {
        let Some(p) = self.detail_process().or_else(|| self.selected_process()) else {
            return;
        };
        let text = match what {
            "pid" => p.pid.to_string(),
            "path" => p.path.to_string(),
            _ => p.command.to_string(),
        };
        match actions::copy_to_clipboard(&text) {
            Ok(()) => self.set_status(format!("copied {what} to clipboard"), false),
            Err(e) => self.set_status(format!("clipboard failed: {e}"), true),
        }
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(k.code, KeyCode::Char('c') | KeyCode::Char('q'))
        {
            self.quit = true;
            return;
        }
        if self.dialog.is_some() {
            self.on_dialog_key(k);
            return;
        }
        if self.filter_editing {
            self.on_filter_key(k);
            return;
        }
        if self.detail.is_some() && self.on_detail_key(k) {
            return;
        }
        let page = self.table_height.max(1) as isize;
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc => {
                if !self.filter.is_empty() {
                    self.filter.clear();
                    self.dirty = true;
                }
            }
            KeyCode::Char('?') | KeyCode::F(1) => self.dialog = Some(Dialog::Help { scroll: 0 }),
            KeyCode::Char('1') => self.set_tab(Tab::Overview),
            KeyCode::Char('2') => self.set_tab(Tab::Processes),
            KeyCode::Char('3') => self.set_tab(Tab::Network),
            KeyCode::Char('4') => self.set_tab(Tab::Disk),
            KeyCode::Char('5') => self.set_tab(Tab::Hardware),
            KeyCode::Tab => {
                let i = TABS.iter().position(|&t| t == self.tab).unwrap_or(0);
                self.set_tab(TABS[(i + 1) % TABS.len()]);
            }
            KeyCode::BackTab => {
                let i = TABS.iter().position(|&t| t == self.tab).unwrap_or(0);
                self.set_tab(TABS[(i + TABS.len() - 1) % TABS.len()]);
            }
            KeyCode::Char(' ') => {
                self.paused = !self.paused;
                self.collector.paused.store(self.paused, Ordering::Relaxed);
                self.set_status(
                    if self.paused {
                        "paused — press space to resume"
                    } else {
                        "resumed"
                    },
                    false,
                );
            }
            KeyCode::Char('[') | KeyCode::Char('-') => {
                let iv = self.interval();
                self.set_interval(if iv > 1000 {
                    iv - 500
                } else {
                    iv.saturating_sub(250)
                });
            }
            KeyCode::Char(']') | KeyCode::Char('+') => {
                let iv = self.interval();
                self.set_interval(if iv >= 1000 { iv + 500 } else { iv + 250 });
            }
            KeyCode::Char('/') => {
                self.set_tab(Tab::Processes);
                self.filter_editing = true;
            }
            _ if self.tab == Tab::Processes || self.detail.is_some() => {
                self.on_process_key(k, page)
            }
            KeyCode::Down | KeyCode::Up | KeyCode::Enter => {
                // Jump into the process table from other tabs.
                self.set_tab(Tab::Processes);
            }
            _ => {}
        }
    }

    fn on_process_key(&mut self, k: KeyEvent, page: isize) {
        match k.code {
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1),
            KeyCode::PageDown => self.move_sel(page),
            KeyCode::PageUp => self.move_sel(-page),
            KeyCode::Char('d') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.move_sel(page / 2)
            }
            KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.move_sel(-page / 2)
            }
            KeyCode::Home | KeyCode::Char('g') => self.move_sel(isize::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.move_sel(isize::MAX / 2),
            KeyCode::Enter => self.open_detail(),
            KeyCode::Right | KeyCode::Char('l') => self.expand(true),
            KeyCode::Left | KeyCode::Char('h') => self.expand(false),
            KeyCode::Char('=') => self.toggle_collapse(),
            KeyCode::Char('t') => {
                self.mode = if self.mode == ViewMode::Tree {
                    ViewMode::Flat
                } else {
                    ViewMode::Tree
                };
                self.dirty = true;
                self.set_status(format!("view: {}", self.mode.name()), false);
            }
            KeyCode::Char('a') => {
                self.mode = if self.mode == ViewMode::Apps {
                    ViewMode::Flat
                } else {
                    ViewMode::Apps
                };
                self.dirty = true;
                self.set_status(format!("view: {}", self.mode.name()), false);
            }
            KeyCode::Char('v') => self.cycle_preset(true),
            KeyCode::Char('V') => self.cycle_preset(false),
            KeyCode::Char('>') | KeyCode::Char('.') => self.cycle_sort(true),
            KeyCode::Char('<') | KeyCode::Char(',') => self.cycle_sort(false),
            KeyCode::Char('r') => {
                self.desc = !self.desc;
                self.dirty = true;
            }
            KeyCode::Char('c') => self.set_sort(Col::Cpu),
            KeyCode::Char('m') => self.set_sort(Col::Mem),
            KeyCode::Char('e') => self.set_sort(Col::Power),
            KeyCode::Char('i') => self.set_sort(Col::DiskRate),
            KeyCode::Char('w') => self.set_sort(Col::NetRate),
            KeyCode::Char('p') => self.set_sort(Col::Pid),
            KeyCode::Char('n') => self.set_sort(Col::Name),
            KeyCode::Char('u') => {
                self.only_mine = !self.only_mine;
                self.dirty = true;
                self.set_status(
                    if self.only_mine {
                        "showing only your processes"
                    } else {
                        "showing all users"
                    },
                    false,
                );
            }
            KeyCode::Char('I') => {
                self.cpu_whole_machine = !self.cpu_whole_machine;
                self.set_status(
                    if self.cpu_whole_machine {
                        "CPU% = share of the whole machine"
                    } else {
                        "CPU% = per core (100% = one core)"
                    },
                    false,
                );
            }
            KeyCode::Char('x') => {
                if let Some((pid, name, pids)) = self.target() {
                    self.dialog = Some(Dialog::SignalMenu {
                        pid,
                        name,
                        pids,
                        cursor: 0,
                    });
                }
            }
            KeyCode::Char('K') => self.ask_signal(libc::SIGKILL),
            KeyCode::Delete | KeyCode::Char('X') => self.ask_signal(libc::SIGTERM),
            KeyCode::Char('z') => self.toggle_suspend(),
            KeyCode::Char('N') => {
                if let Some((pid, name, _)) = self.target() {
                    let value = actions::get_nice(pid).unwrap_or(0);
                    self.dialog = Some(Dialog::Renice { pid, name, value });
                }
            }
            KeyCode::Char('y') => self.copy_selected("command"),
            KeyCode::Char('Y') => self.copy_selected("pid"),
            KeyCode::Char('o') => {
                if let Some(p) = self.detail_process().or_else(|| self.selected_process()) {
                    let path = p.path.to_string();
                    if path.is_empty() {
                        self.set_status("no executable path known", true);
                    } else if let Err(e) = actions::reveal_in_finder(&path) {
                        self.set_status(format!("open failed: {e}"), true);
                    }
                }
            }
            KeyCode::Char('C') => self.dialog = Some(Dialog::Columns { cursor: 0 }),
            KeyCode::Char('H') => {
                self.hscroll = self.hscroll.saturating_sub(8);
            }
            KeyCode::Char('L') => {
                self.hscroll += 8;
            }
            KeyCode::Char('f') => {
                // Filter to the selected process's app group.
                if let Some(p) = self.selected_process() {
                    self.filter = format!("pid:{}", p.pid);
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    fn expand(&mut self, open: bool) {
        let Some(row) = self.rows.get(self.sel).cloned() else {
            return;
        };
        match self.mode {
            ViewMode::Tree => {
                if open {
                    self.collapsed.remove(&row.pid);
                } else if row.has_children && !row.collapsed {
                    self.collapsed.insert(row.pid);
                } else if row.depth > 0 {
                    // Jump to the parent row.
                    if let Some(i) = self.rows[..self.sel]
                        .iter()
                        .rposition(|r| r.depth < row.depth)
                    {
                        self.sel = i;
                        self.sel_pid = Some(self.rows[i].pid);
                    }
                }
            }
            ViewMode::Apps => {
                let key = if row.depth == 0 {
                    row.pid
                } else {
                    self.rows[..self.sel]
                        .iter()
                        .rev()
                        .find(|r| r.depth == 0)
                        .map(|r| r.pid)
                        .unwrap_or(row.pid)
                };
                if open {
                    self.expanded.insert(key);
                } else {
                    self.expanded.remove(&key);
                    self.sel_pid = Some(key);
                }
            }
            ViewMode::Flat => {
                if open {
                    self.open_detail();
                }
            }
        }
        self.dirty = true;
    }

    fn toggle_collapse(&mut self) {
        let Some(row) = self.rows.get(self.sel).cloned() else {
            return;
        };
        match self.mode {
            ViewMode::Tree => {
                if !self.collapsed.remove(&row.pid) {
                    self.collapsed.insert(row.pid);
                }
            }
            ViewMode::Apps => {
                if !self.expanded.remove(&row.pid) {
                    self.expanded.insert(row.pid);
                }
            }
            ViewMode::Flat => {}
        }
        self.dirty = true;
    }

    fn on_filter_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Enter => self.filter_editing = false,
            KeyCode::Esc => {
                self.filter_editing = false;
                self.filter.clear();
            }
            KeyCode::Backspace => {
                if k.modifiers.contains(KeyModifiers::ALT)
                    || k.modifiers.contains(KeyModifiers::CONTROL)
                {
                    let trimmed = self
                        .filter
                        .trim_end()
                        .rfind(' ')
                        .map(|i| i + 1)
                        .unwrap_or(0);
                    self.filter.truncate(trimmed);
                } else {
                    self.filter.pop();
                }
            }
            KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter.clear()
            }
            KeyCode::Char('w') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                let trimmed = self
                    .filter
                    .trim_end()
                    .rfind(' ')
                    .map(|i| i + 1)
                    .unwrap_or(0);
                self.filter.truncate(trimmed);
            }
            KeyCode::Down => {
                self.filter_editing = false;
                self.move_sel(1);
            }
            KeyCode::Char(c) if self.filter.chars().count() < 200 => self.filter.push(c),
            _ => {}
        }
        self.sel = 0;
        self.offset = 0;
        self.sel_pid = None;
        self.dirty = true;
    }

    /// Returns true if the key was consumed by the detail view.
    fn on_detail_key(&mut self, k: KeyEvent) -> bool {
        let Some(d) = &mut self.detail else {
            return false;
        };
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => {
                self.detail = None;
                true
            }
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                let i = DETAIL_TABS.iter().position(|&t| t == d.tab).unwrap_or(0);
                d.tab = DETAIL_TABS[(i + 1) % DETAIL_TABS.len()];
                d.scroll = 0;
                true
            }
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                let i = DETAIL_TABS.iter().position(|&t| t == d.tab).unwrap_or(0);
                d.tab = DETAIL_TABS[(i + DETAIL_TABS.len() - 1) % DETAIL_TABS.len()];
                d.scroll = 0;
                true
            }
            KeyCode::Char(c @ '1'..='5') => {
                d.tab = DETAIL_TABS[(c as u8 - b'1') as usize];
                d.scroll = 0;
                true
            }
            KeyCode::Down | KeyCode::Char('j') => {
                d.scroll += 1;
                true
            }
            KeyCode::Up | KeyCode::Char('k') => {
                d.scroll = d.scroll.saturating_sub(1);
                true
            }
            KeyCode::PageDown => {
                d.scroll += 20;
                true
            }
            KeyCode::PageUp => {
                d.scroll = d.scroll.saturating_sub(20);
                true
            }
            KeyCode::Home | KeyCode::Char('g') => {
                d.scroll = 0;
                true
            }
            KeyCode::Char('E') => {
                d.env_revealed = true;
                d.tab = DetailTab::Environment;
                self.refresh_detail(true);
                true
            }
            KeyCode::Char('R') => {
                self.refresh_detail(true);
                true
            }
            // Fall through so kill/suspend/renice/copy work from the detail view.
            _ => false,
        }
    }

    fn on_dialog_key(&mut self, k: KeyEvent) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Help { scroll } => match k.code {
                KeyCode::Down | KeyCode::Char('j') => {
                    self.dialog = Some(Dialog::Help { scroll: scroll + 1 })
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.dialog = Some(Dialog::Help {
                        scroll: scroll.saturating_sub(1),
                    })
                }
                KeyCode::PageDown => {
                    self.dialog = Some(Dialog::Help {
                        scroll: scroll + 15,
                    })
                }
                KeyCode::PageUp => {
                    self.dialog = Some(Dialog::Help {
                        scroll: scroll.saturating_sub(15),
                    })
                }
                _ => {}
            },
            Dialog::SignalMenu {
                pid,
                name,
                pids,
                cursor,
            } => match k.code {
                KeyCode::Down | KeyCode::Char('j') => {
                    self.dialog = Some(Dialog::SignalMenu {
                        pid,
                        name,
                        pids,
                        cursor: (cursor + 1) % SIGNALS.len(),
                    })
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.dialog = Some(Dialog::SignalMenu {
                        pid,
                        name,
                        pids,
                        cursor: (cursor + SIGNALS.len() - 1) % SIGNALS.len(),
                    })
                }
                KeyCode::Enter => {
                    self.dialog = Some(Dialog::Confirm {
                        pid,
                        name,
                        pids,
                        signal: SIGNALS[cursor],
                    });
                }
                KeyCode::Char(c @ '0'..='9') => {
                    let i = if c == '0' {
                        9
                    } else {
                        (c as u8 - b'1') as usize
                    };
                    if let Some(sig) = SIGNALS.get(i) {
                        self.dialog = Some(Dialog::Confirm {
                            pid,
                            name,
                            pids,
                            signal: *sig,
                        });
                    }
                }
                _ => {}
            },
            Dialog::Confirm {
                pid,
                name,
                pids,
                signal,
            } => match k.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.do_signal(pid, &name, &pids, signal)
                }
                _ => self.set_status("cancelled", false),
            },
            Dialog::Renice { pid, name, value } => match k.code {
                KeyCode::Up | KeyCode::Char('+') | KeyCode::Char('k') | KeyCode::Right => {
                    self.dialog = Some(Dialog::Renice {
                        pid,
                        name,
                        value: (value + 1).min(20),
                    })
                }
                KeyCode::Down | KeyCode::Char('-') | KeyCode::Char('j') | KeyCode::Left => {
                    self.dialog = Some(Dialog::Renice {
                        pid,
                        name,
                        value: (value - 1).max(-20),
                    })
                }
                KeyCode::Enter => match actions::set_nice(pid, value) {
                    Ok(()) => self.set_status(format!("set nice {value} on {name} ({pid})"), false),
                    Err(e) => {
                        let hint = if e.raw_os_error() == Some(libc::EACCES)
                            || e.raw_os_error() == Some(libc::EPERM)
                        {
                            " — lowering nice or touching other users' processes needs sudo"
                        } else {
                            ""
                        };
                        self.set_status(format!("renice failed: {e}{hint}"), true)
                    }
                },
                KeyCode::Esc | KeyCode::Char('q') => {}
                _ => self.dialog = Some(Dialog::Renice { pid, name, value }),
            },
            Dialog::Columns { cursor } => {
                let n = table::ALL_COLS.len();
                match k.code {
                    KeyCode::Down | KeyCode::Char('j') => {
                        self.dialog = Some(Dialog::Columns {
                            cursor: (cursor + 1) % n,
                        })
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.dialog = Some(Dialog::Columns {
                            cursor: (cursor + n - 1) % n,
                        })
                    }
                    KeyCode::Char(' ') | KeyCode::Enter => {
                        let c = table::ALL_COLS[cursor];
                        if let Some(i) = self.columns.iter().position(|&x| x == c) {
                            if self.columns.len() > 1 {
                                self.columns.remove(i);
                            }
                        } else {
                            // Keep Command last since it stretches.
                            let at = self
                                .columns
                                .iter()
                                .position(|&x| x == Col::Command)
                                .unwrap_or(self.columns.len());
                            let at = if c == Col::Command {
                                self.columns.len()
                            } else {
                                at
                            };
                            self.columns.insert(at, c);
                        }
                        self.dirty = true;
                        self.dialog = Some(Dialog::Columns { cursor });
                    }
                    KeyCode::Char('s') => {
                        self.set_sort(table::ALL_COLS[cursor]);
                        self.dialog = Some(Dialog::Columns { cursor });
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn on_mouse(&mut self, m: MouseEvent) {
        let pos = Position::new(m.column, m.row);
        match m.kind {
            MouseEventKind::ScrollDown => {
                if let Some(d) = &mut self.detail {
                    d.scroll += 3;
                } else if let Some(Dialog::Help { scroll }) = &mut self.dialog {
                    *scroll += 3;
                } else if self.tab == Tab::Processes {
                    self.move_sel(3);
                }
            }
            MouseEventKind::ScrollUp => {
                if let Some(d) = &mut self.detail {
                    d.scroll = d.scroll.saturating_sub(3);
                } else if let Some(Dialog::Help { scroll }) = &mut self.dialog {
                    *scroll = scroll.saturating_sub(3);
                } else if self.tab == Tab::Processes {
                    self.move_sel(-3);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if self.dialog.is_some() {
                    self.dialog = None;
                    return;
                }
                if let Some(&(_, t)) = self.hit.detail_tabs.iter().find(|(r, _)| r.contains(pos)) {
                    if let Some(d) = &mut self.detail {
                        d.tab = t;
                        d.scroll = 0;
                    }
                    return;
                }
                if self.detail.is_some() {
                    return;
                }
                if let Some(&(_, t)) = self.hit.tabs.iter().find(|(r, _)| r.contains(pos)) {
                    self.set_tab(t);
                    return;
                }
                if let Some(&(_, p)) = self.hit.presets.iter().find(|(r, _)| r.contains(pos)) {
                    self.set_preset(p);
                    return;
                }
                if self.tab != Tab::Processes || !self.hit.table.contains(pos) {
                    return;
                }
                if m.row == self.hit.table_header_y {
                    if let Some(&(_, _, c)) = self
                        .hit
                        .columns
                        .iter()
                        .find(|(x0, x1, _)| m.column >= *x0 && m.column < *x1)
                    {
                        self.set_sort(c);
                    }
                    return;
                }
                if m.row >= self.hit.table_first_row_y {
                    let i = self.offset + (m.row - self.hit.table_first_row_y) as usize;
                    if i < self.rows.len() {
                        let double = self.last_click.is_some_and(|(t, x, y)| {
                            t.elapsed() < Duration::from_millis(400) && x == m.column && y == m.row
                        });
                        self.sel = i;
                        self.sel_pid = Some(self.rows[i].pid);
                        self.clamp_selection();
                        if double {
                            self.open_detail();
                            self.last_click = None;
                        } else {
                            self.last_click = Some((Instant::now(), m.column, m.row));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Every pid in a collapsed tree branch (the process and its descendants) or
/// app group (the app and everything it is responsible for). Never includes
/// kestrel itself or pids 0/1.
pub fn group_pids(snap: &Snapshot, mode: ViewMode, root: i32) -> Vec<i32> {
    let me = std::process::id() as i32;
    let mut out = vec![root];
    match mode {
        ViewMode::Apps => {
            out.extend(
                snap.processes
                    .iter()
                    .filter(|p| p.responsible_pid == root && p.pid != root)
                    .map(|p| p.pid),
            );
        }
        ViewMode::Tree => {
            let mut children: std::collections::HashMap<i32, Vec<i32>> = Default::default();
            for p in &snap.processes {
                if p.pid != p.ppid {
                    children.entry(p.ppid).or_default().push(p.pid);
                }
            }
            let mut seen = HashSet::from([root]);
            let mut i = 0;
            while i < out.len() && out.len() < 100_000 {
                if let Some(k) = children.get(&out[i]) {
                    for &c in k {
                        if seen.insert(c) {
                            out.push(c);
                        }
                    }
                }
                i += 1;
            }
        }
        ViewMode::Flat => {}
    }
    out.retain(|&p| p != me && !actions::is_protected(p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::Process;

    fn p(pid: i32, ppid: i32, resp: i32) -> Process {
        Process {
            pid,
            ppid,
            responsible_pid: resp,
            ..Default::default()
        }
    }

    #[test]
    fn group_targets() {
        let me = std::process::id() as i32;
        let snap = Snapshot {
            processes: vec![
                p(1, 0, 1),
                p(10, 1, 10),
                p(11, 10, 10),
                p(12, 11, 10),
                p(20, 1, 10),
                p(me, 10, 10),
            ],
            ..Default::default()
        };
        let mut tree = group_pids(&snap, ViewMode::Tree, 10);
        tree.sort();
        assert_eq!(tree, vec![10, 11, 12]); // descendants, never ourselves
        let mut apps = group_pids(&snap, ViewMode::Apps, 10);
        apps.sort();
        assert_eq!(apps, vec![10, 11, 12, 20]);
        assert!(group_pids(&snap, ViewMode::Tree, 1).iter().all(|&x| x > 1));
    }
}
