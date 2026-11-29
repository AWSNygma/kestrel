//! Process table model: columns, presets, aggregation, sorting, tree and
//! app-grouped views, and filtering.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::fmt;
use crate::sys::{Process, Snapshot};

/// A process table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Col {
    /// Process id.
    Pid,
    /// Parent process id.
    Ppid,
    /// Process name, with tree prefix and member count when grouped.
    Name,
    /// Owning user name.
    User,
    /// CPU usage, percent where 100 = one full core.
    Cpu,
    /// Total CPU time consumed (nanoseconds, shown as h:mm:ss).
    CpuTime,
    /// Time runnable but waiting for a core, percent of one core.
    CpuWait,
    /// Share of CPU time spent on the highest-performance cores, percent.
    PerfShare,
    /// Instructions per cycle over the last interval.
    Ipc,
    /// Thread count.
    Threads,
    /// Memory footprint in bytes (what Activity Monitor shows); RSS for estimated processes.
    Mem,
    /// Resident set size, bytes.
    Resident,
    /// Virtual address space size, bytes.
    Virtual,
    /// Lifetime peak memory footprint, bytes.
    Peak,
    /// Power draw from kernel energy accounting, watts.
    Power,
    /// Total energy used since launch, joules.
    Energy,
    /// Idle wakeups + interrupt wakeups per second.
    Wakeups,
    /// GPU busy time, percent of wall time.
    Gpu,
    /// Total GPU time (nanoseconds).
    GpuTime,
    /// Disk read + write, bytes/second.
    DiskRate,
    /// Disk bytes read per second.
    DiskRead,
    /// Disk bytes written per second.
    DiskWrite,
    /// Total disk bytes read.
    DiskReadTotal,
    /// Total disk bytes written.
    DiskWriteTotal,
    /// Network receive + send, bytes/second.
    NetRate,
    /// Network bytes received per second.
    NetRx,
    /// Network bytes sent per second.
    NetTx,
    /// Total network bytes received.
    NetRxTotal,
    /// Total network bytes sent.
    NetTxTotal,
    /// Open file descriptors.
    Fds,
    /// Page faults per second.
    Faults,
    /// Context switches per second.
    Csw,
    /// System calls (unix + mach) per second.
    Syscalls,
    /// Mach messages sent + received per second.
    Msgs,
    /// Scheduler state: R running, S sleeping, T stopped, Z zombie.
    State,
    /// Nice value.
    Nice,
    /// Scheduling priority.
    Prio,
    /// Architecture: Apple (native) or Intel (Rosetta).
    Kind,
    /// Power assertion keeping the system or display awake, if any.
    Sleep,
    /// Process start time (local clock time, or date if over a day ago).
    Started,
    /// Full command line.
    Command,
}

impl Col {
    /// Column header text.
    pub fn title(self) -> &'static str {
        match self {
            Col::Pid => "PID",
            Col::Ppid => "PPID",
            Col::Name => "Name",
            Col::User => "User",
            Col::Cpu => "CPU%",
            Col::CpuTime => "CPU Time",
            Col::CpuWait => "Wait%",
            Col::PerfShare => "Perf%",
            Col::Ipc => "IPC",
            Col::Threads => "Thr",
            Col::Mem => "Memory",
            Col::Resident => "Resident",
            Col::Virtual => "Virtual",
            Col::Peak => "Peak",
            Col::Power => "Power",
            Col::Energy => "Energy",
            Col::Wakeups => "Wake/s",
            Col::Gpu => "GPU%",
            Col::GpuTime => "GPU Time",
            Col::DiskRate => "Disk",
            Col::DiskRead => "Read/s",
            Col::DiskWrite => "Write/s",
            Col::DiskReadTotal => "Read",
            Col::DiskWriteTotal => "Written",
            Col::NetRate => "Net",
            Col::NetRx => "Recv/s",
            Col::NetTx => "Sent/s",
            Col::NetRxTotal => "Received",
            Col::NetTxTotal => "Sent",
            Col::Fds => "FDs",
            Col::Faults => "Faults/s",
            Col::Csw => "CSw/s",
            Col::Syscalls => "Sysc/s",
            Col::Msgs => "Msgs/s",
            Col::State => "S",
            Col::Nice => "NI",
            Col::Prio => "PRI",
            Col::Kind => "Kind",
            Col::Sleep => "Awake",
            Col::Started => "Started",
            Col::Command => "Command",
        }
    }

    /// One-line description of the column.
    pub fn help(self) -> &'static str {
        match self {
            Col::Pid => "process id",
            Col::Ppid => "parent process id",
            Col::Name => "process name",
            Col::User => "owning user",
            Col::Cpu => "CPU usage, 100% = one full core",
            Col::CpuTime => "total CPU time consumed",
            Col::CpuWait => "time runnable but waiting for a core (scheduler contention)",
            Col::PerfShare => "share of CPU time on the highest-performance cores",
            Col::Ipc => "instructions per cycle",
            Col::Threads => "thread count",
            Col::Mem => "memory footprint (what Activity Monitor shows)",
            Col::Resident => "resident set size",
            Col::Virtual => "virtual address space",
            Col::Peak => "lifetime peak footprint",
            Col::Power => "measured power draw from kernel energy accounting",
            Col::Energy => "total energy used since launch",
            Col::Wakeups => "idle wakeups + interrupt wakeups per second",
            Col::Gpu => "GPU busy time, % of wall time",
            Col::GpuTime => "total GPU time",
            Col::DiskRate => "disk read + write per second",
            Col::DiskRead => "disk bytes read per second",
            Col::DiskWrite => "disk bytes written per second",
            Col::DiskReadTotal => "total disk bytes read",
            Col::DiskWriteTotal => "total disk bytes written",
            Col::NetRate => "network receive + send per second",
            Col::NetRx => "network bytes received per second",
            Col::NetTx => "network bytes sent per second",
            Col::NetRxTotal => "total network bytes received",
            Col::NetTxTotal => "total network bytes sent",
            Col::Fds => "open file descriptors",
            Col::Faults => "page faults per second",
            Col::Csw => "context switches per second",
            Col::Syscalls => "system calls (unix + mach) per second",
            Col::Msgs => "mach messages sent + received per second",
            Col::State => "R running, S sleeping, T stopped, Z zombie",
            Col::Nice => "nice value",
            Col::Prio => "scheduling priority",
            Col::Kind => "Apple (native) or Intel (Rosetta)",
            Col::Sleep => "power assertion keeping the system or display awake",
            Col::Started => "start time",
            Col::Command => "full command line",
        }
    }

    /// Default column width, in terminal cells.
    pub fn width(self) -> u16 {
        match self {
            Col::Pid | Col::Ppid => 6,
            Col::Name => 24,
            Col::User => 10,
            Col::Cpu | Col::Gpu | Col::CpuWait | Col::PerfShare => 6,
            Col::CpuTime | Col::GpuTime => 9,
            Col::Ipc => 4,
            Col::Threads => 4,
            Col::Mem | Col::Resident | Col::Virtual | Col::Peak => 8,
            Col::Power => 8,
            Col::Energy => 8,
            Col::Wakeups | Col::Faults | Col::Csw | Col::Syscalls | Col::Msgs => 8,
            Col::DiskRate
            | Col::DiskRead
            | Col::DiskWrite
            | Col::NetRate
            | Col::NetRx
            | Col::NetTx => 9,
            Col::DiskReadTotal | Col::DiskWriteTotal | Col::NetRxTotal | Col::NetTxTotal => 8,
            Col::Fds => 5,
            Col::State => 1,
            Col::Nice | Col::Prio => 3,
            Col::Kind => 6,
            Col::Sleep => 7,
            Col::Started => 6,
            Col::Command => 20,
        }
    }

    /// True for numeric columns, which are right-aligned.
    pub fn right_aligned(self) -> bool {
        !matches!(
            self,
            Col::Name
                | Col::User
                | Col::State
                | Col::Kind
                | Col::Sleep
                | Col::Command
                | Col::Started
        )
    }

    /// Text columns sort ascending by default; numbers sort descending.
    pub fn default_desc(self) -> bool {
        !matches!(
            self,
            Col::Name | Col::User | Col::Command | Col::Kind | Col::State | Col::Pid | Col::Ppid
        )
    }

    /// Find a column by title or variant name, case-insensitively and ignoring
    /// trailing '%', '/' and 's'. `None` if nothing matches.
    pub fn by_name(s: &str) -> Option<Col> {
        let s = s.to_ascii_lowercase();
        ALL_COLS.iter().copied().find(|c| {
            c.title()
                .to_ascii_lowercase()
                .trim_end_matches(['%', '/', 's'])
                == s.trim_end_matches(['%', '/', 's'])
                || format!("{c:?}").to_ascii_lowercase() == s
        })
    }
}

/// Every column, in the order offered to the user.
pub const ALL_COLS: &[Col] = &[
    Col::Pid,
    Col::Ppid,
    Col::Name,
    Col::User,
    Col::Cpu,
    Col::CpuTime,
    Col::CpuWait,
    Col::PerfShare,
    Col::Ipc,
    Col::Threads,
    Col::Mem,
    Col::Resident,
    Col::Virtual,
    Col::Peak,
    Col::Power,
    Col::Energy,
    Col::Wakeups,
    Col::Gpu,
    Col::GpuTime,
    Col::DiskRate,
    Col::DiskRead,
    Col::DiskWrite,
    Col::DiskReadTotal,
    Col::DiskWriteTotal,
    Col::NetRate,
    Col::NetRx,
    Col::NetTx,
    Col::NetRxTotal,
    Col::NetTxTotal,
    Col::Fds,
    Col::Faults,
    Col::Csw,
    Col::Syscalls,
    Col::Msgs,
    Col::State,
    Col::Nice,
    Col::Prio,
    Col::Kind,
    Col::Sleep,
    Col::Started,
    Col::Command,
];

/// A named set of columns with a default sort, focused on one resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Preset {
    /// Overview: CPU, memory, power, GPU, disk and network; sorted by CPU.
    General,
    /// CPU detail: time, wait, perf-core share, IPC, scheduling; sorted by CPU.
    Cpu,
    /// Memory footprint, resident, peak, virtual and faults; sorted by memory.
    Memory,
    /// Power, energy, wakeups and sleep assertions; sorted by power.
    Energy,
    /// Disk read/write rates and totals; sorted by disk rate.
    Disk,
    /// Network receive/send rates and totals; sorted by network rate.
    Network,
    /// GPU usage and GPU time; sorted by GPU.
    Gpu,
}

/// All presets, in the order they are cycled through.
pub const PRESETS: &[Preset] = &[
    Preset::General,
    Preset::Cpu,
    Preset::Memory,
    Preset::Energy,
    Preset::Disk,
    Preset::Network,
    Preset::Gpu,
];

impl Preset {
    /// Display name, e.g. "CPU".
    pub fn name(self) -> &'static str {
        match self {
            Preset::General => "General",
            Preset::Cpu => "CPU",
            Preset::Memory => "Memory",
            Preset::Energy => "Energy",
            Preset::Disk => "Disk",
            Preset::Network => "Network",
            Preset::Gpu => "GPU",
        }
    }

    /// Columns shown by this preset, in display order.
    pub fn columns(self) -> &'static [Col] {
        match self {
            Preset::General => &[
                Col::Pid,
                Col::Name,
                Col::User,
                Col::Cpu,
                Col::Mem,
                Col::Threads,
                Col::Power,
                Col::Gpu,
                Col::DiskRate,
                Col::NetRate,
                Col::State,
                Col::Command,
            ],
            Preset::Cpu => &[
                Col::Pid,
                Col::Ppid,
                Col::Name,
                Col::Cpu,
                Col::CpuTime,
                Col::CpuWait,
                Col::PerfShare,
                Col::Ipc,
                Col::Threads,
                Col::Csw,
                Col::Syscalls,
                Col::Msgs,
                Col::Nice,
                Col::Prio,
                Col::Kind,
                Col::Started,
                Col::Command,
            ],
            Preset::Memory => &[
                Col::Pid,
                Col::Name,
                Col::User,
                Col::Mem,
                Col::Resident,
                Col::Peak,
                Col::Virtual,
                Col::Faults,
                Col::Fds,
                Col::Command,
            ],
            Preset::Energy => &[
                Col::Pid,
                Col::Name,
                Col::Power,
                Col::Energy,
                Col::Wakeups,
                Col::Cpu,
                Col::PerfShare,
                Col::Gpu,
                Col::Sleep,
                Col::Kind,
                Col::Command,
            ],
            Preset::Disk => &[
                Col::Pid,
                Col::Name,
                Col::User,
                Col::DiskRead,
                Col::DiskWrite,
                Col::DiskReadTotal,
                Col::DiskWriteTotal,
                Col::Fds,
                Col::Command,
            ],
            Preset::Network => &[
                Col::Pid,
                Col::Name,
                Col::User,
                Col::NetRx,
                Col::NetTx,
                Col::NetRxTotal,
                Col::NetTxTotal,
                Col::Command,
            ],
            Preset::Gpu => &[
                Col::Pid,
                Col::Name,
                Col::User,
                Col::Gpu,
                Col::GpuTime,
                Col::Power,
                Col::Mem,
                Col::Command,
            ],
        }
    }

    /// Column this preset sorts by when selected.
    pub fn default_sort(self) -> Col {
        match self {
            Preset::General | Preset::Cpu => Col::Cpu,
            Preset::Memory => Col::Mem,
            Preset::Energy => Col::Power,
            Preset::Disk => Col::DiskRate,
            Preset::Network => Col::NetRate,
            Preset::Gpu => Col::Gpu,
        }
    }

    /// Find a preset by display name, case-insensitively.
    pub fn by_name(s: &str) -> Option<Preset> {
        PRESETS
            .iter()
            .copied()
            .find(|p| p.name().eq_ignore_ascii_case(s))
    }
}

/// Aggregatable numeric metrics of a row (one process or a group).
#[derive(Clone, Default, Debug)]
pub struct Agg {
    /// CPU percent, 100 = one full core.
    pub cpu: Option<f64>,
    /// CPU time, nanoseconds.
    pub cpu_time: Option<f64>,
    /// Time waiting for a core, percent of one core.
    pub cpu_wait: Option<f64>,
    /// Thread count.
    pub threads: Option<f64>,
    /// Memory footprint, bytes (RSS for estimated processes).
    pub mem: Option<f64>,
    /// Resident set size, bytes.
    pub resident: Option<f64>,
    /// Virtual size, bytes.
    pub virt: Option<f64>,
    /// Lifetime peak footprint, bytes; groups take the largest member value.
    pub peak: Option<f64>,
    /// Power, watts.
    pub power: Option<f64>,
    /// Energy since launch, joules.
    pub energy: Option<f64>,
    /// Wakeups per second.
    pub wakeups: Option<f64>,
    /// GPU busy, percent of wall time.
    pub gpu: Option<f64>,
    /// GPU time, nanoseconds.
    pub gpu_time: Option<f64>,
    /// Disk read rate, bytes/second.
    pub dr: Option<f64>,
    /// Disk write rate, bytes/second.
    pub dw: Option<f64>,
    /// Total disk bytes read.
    pub drt: Option<f64>,
    /// Total disk bytes written.
    pub dwt: Option<f64>,
    /// Network receive rate, bytes/second.
    pub nrx: Option<f64>,
    /// Network send rate, bytes/second.
    pub ntx: Option<f64>,
    /// Total network bytes received.
    pub nrxt: Option<f64>,
    /// Total network bytes sent.
    pub ntxt: Option<f64>,
    /// Open file descriptors.
    pub fds: Option<f64>,
    /// Page faults per second.
    pub faults: Option<f64>,
    /// Context switches per second.
    pub csw: Option<f64>,
    /// System calls per second.
    pub syscalls: Option<f64>,
    /// Mach messages per second.
    pub msgs: Option<f64>,
}

fn add(a: &mut Option<f64>, b: Option<f64>) {
    if let Some(b) = b {
        *a = Some(a.unwrap_or(0.0) + b);
    }
}

impl Agg {
    /// Metrics of a single process; `None` where the process value is unavailable.
    pub fn of(p: &Process) -> Self {
        let f = |v: Option<f32>| v.map(|x| x as f64);
        let u = |v: Option<u64>| v.map(|x| x as f64);
        let u32_ = |v: Option<u32>| v.map(|x| x as f64);
        Agg {
            cpu: f(p.cpu_pct),
            cpu_time: u(p.cpu_time_ns),
            cpu_wait: f(p.cpu_wait_pct),
            threads: u32_(p.threads),
            mem: u(p.mem_footprint).or(if p.estimated { u(p.mem_resident) } else { None }),
            resident: u(p.mem_resident),
            virt: u(p.mem_virtual),
            peak: u(p.mem_peak),
            power: f(p.power_w),
            energy: p.energy_total_j,
            wakeups: p.wakeups_rate,
            gpu: f(p.gpu_pct),
            gpu_time: u(p.gpu_time_ns),
            dr: p.disk_read_rate,
            dw: p.disk_write_rate,
            drt: u(p.disk_read_total),
            dwt: u(p.disk_write_total),
            nrx: p.net_rx_rate,
            ntx: p.net_tx_rate,
            nrxt: u(p.net_rx_total),
            ntxt: u(p.net_tx_total),
            fds: u32_(p.open_files),
            faults: p.faults_rate,
            csw: p.csw_rate,
            syscalls: p.syscalls_rate,
            msgs: p.mach_msgs_rate,
        }
    }

    /// Add another row's metrics into this one. Sums each field, except `peak`
    /// which takes the maximum; a field stays `None` only if both are `None`.
    pub fn add(&mut self, o: &Agg) {
        add(&mut self.cpu, o.cpu);
        add(&mut self.cpu_time, o.cpu_time);
        add(&mut self.cpu_wait, o.cpu_wait);
        add(&mut self.threads, o.threads);
        add(&mut self.mem, o.mem);
        add(&mut self.resident, o.resident);
        add(&mut self.virt, o.virt);
        // Peak of a group: the largest member peak is the only meaningful value.
        if let Some(b) = o.peak {
            self.peak = Some(self.peak.unwrap_or(0.0).max(b));
        }
        add(&mut self.power, o.power);
        add(&mut self.energy, o.energy);
        add(&mut self.wakeups, o.wakeups);
        add(&mut self.gpu, o.gpu);
        add(&mut self.gpu_time, o.gpu_time);
        add(&mut self.dr, o.dr);
        add(&mut self.dw, o.dw);
        add(&mut self.drt, o.drt);
        add(&mut self.dwt, o.dwt);
        add(&mut self.nrx, o.nrx);
        add(&mut self.ntx, o.ntx);
        add(&mut self.nrxt, o.nrxt);
        add(&mut self.ntxt, o.ntxt);
        add(&mut self.fds, o.fds);
        add(&mut self.faults, o.faults);
        add(&mut self.csw, o.csw);
        add(&mut self.syscalls, o.syscalls);
        add(&mut self.msgs, o.msgs);
    }

    fn sum2(a: Option<f64>, b: Option<f64>) -> Option<f64> {
        match (a, b) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
        }
    }

    /// Numeric value for column `c` (disk and network rates are read + write sums),
    /// or `None` if unavailable or the column is not an aggregated metric.
    pub fn numeric(&self, c: Col) -> Option<f64> {
        match c {
            Col::Cpu => self.cpu,
            Col::CpuTime => self.cpu_time,
            Col::CpuWait => self.cpu_wait,
            Col::Threads => self.threads,
            Col::Mem => self.mem,
            Col::Resident => self.resident,
            Col::Virtual => self.virt,
            Col::Peak => self.peak,
            Col::Power => self.power,
            Col::Energy => self.energy,
            Col::Wakeups => self.wakeups,
            Col::Gpu => self.gpu,
            Col::GpuTime => self.gpu_time,
            Col::DiskRate => Self::sum2(self.dr, self.dw),
            Col::DiskRead => self.dr,
            Col::DiskWrite => self.dw,
            Col::DiskReadTotal => self.drt,
            Col::DiskWriteTotal => self.dwt,
            Col::NetRate => Self::sum2(self.nrx, self.ntx),
            Col::NetRx => self.nrx,
            Col::NetTx => self.ntx,
            Col::NetRxTotal => self.nrxt,
            Col::NetTxTotal => self.ntxt,
            Col::Fds => self.fds,
            Col::Faults => self.faults,
            Col::Csw => self.csw,
            Col::Syscalls => self.syscalls,
            Col::Msgs => self.msgs,
            _ => None,
        }
    }
}

/// How the process table is arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ViewMode {
    /// One row per process, sorted.
    Flat,
    /// Parent/child hierarchy; siblings are sorted.
    Tree,
    /// Processes grouped under their responsible app.
    Apps,
}

impl ViewMode {
    /// Short label shown in the UI, e.g. "by app".
    pub fn name(self) -> &'static str {
        match self {
            ViewMode::Flat => "flat",
            ViewMode::Tree => "tree",
            ViewMode::Apps => "by app",
        }
    }
}

/// One displayed row: a process, a collapsed tree branch, or an app group head.
#[derive(Clone, Debug)]
pub struct Row {
    /// Process id (for app group heads, the responsible app's pid).
    pub pid: i32,
    /// Index into `Snapshot::processes`.
    pub idx: usize,
    /// Indentation level; 0 for top-level rows.
    pub depth: u16,
    /// Tree drawing prefix, e.g. "│ ├─".
    pub prefix: String,
    /// True if the row can be expanded or collapsed.
    pub has_children: bool,
    /// True if children are hidden and folded into `agg`.
    pub collapsed: bool,
    /// Number of member processes for collapsed / grouped rows (incl. self).
    pub members: usize,
    /// Metrics for this row: the process alone, or totals over all members
    /// for collapsed tree rows and app group heads.
    pub agg: Agg,
    /// Row is shown only because a descendant matched the filter.
    pub context_only: bool,
}

/// Options for [`build_rows`].
pub struct BuildParams<'a> {
    /// Flat, tree or app-grouped layout.
    pub mode: ViewMode,
    /// Column to sort by.
    pub sort: Col,
    /// Sort descending.
    pub desc: bool,
    /// Whitespace-separated terms that must all match. Plain terms match name, command,
    /// exact user or pid; `user:x`, `pid:n` (pid or ppid) and `!x` (exclude) are also accepted.
    pub filter: &'a str,
    /// If set, show only processes owned by this uid.
    pub only_user: Option<u32>,
    /// Pids whose subtrees are collapsed in tree mode (ignored while filtering).
    pub collapsed: &'a HashSet<i32>,
    /// In app mode, groups are collapsed unless listed here.
    pub expanded: &'a HashSet<i32>,
    /// Hide pid 0 (kernel_task).
    pub hide_kernel_idle: bool,
}

/// Lower-cased filter terms; every term must match (AND).
fn matches(p: &Process, terms: &[String]) -> bool {
    terms.iter().all(|t| {
        if let Some(v) = t.strip_prefix("user:") {
            return p.user.to_ascii_lowercase().contains(v);
        }
        if let Some(v) = t.strip_prefix("pid:") {
            return v.parse::<i32>().is_ok_and(|n| n == p.pid || n == p.ppid);
        }
        if let Some(v) = t.strip_prefix('!') {
            return !v.is_empty() && !contains(p, v);
        }
        contains(p, t)
    })
}

fn contains(p: &Process, t: &str) -> bool {
    p.name.to_ascii_lowercase().contains(t)
        || p.command.to_ascii_lowercase().contains(t)
        || p.user.to_ascii_lowercase() == t
        || p.pid.to_string() == t
}

fn cmp_rows(procs: &[Process], a: &Row, b: &Row, sort: Col, desc: bool) -> Ordering {
    let pa = &procs[a.idx];
    let pb = &procs[b.idx];
    let ord = match sort {
        Col::Pid => pa.pid.cmp(&pb.pid),
        Col::Ppid => pa.ppid.cmp(&pb.ppid),
        Col::Name => pa
            .name
            .to_ascii_lowercase()
            .cmp(&pb.name.to_ascii_lowercase()),
        Col::User => pa.user.cmp(&pb.user),
        Col::Command => pa.command.cmp(&pb.command),
        Col::State => pa.state.short().cmp(pb.state.short()),
        Col::Nice => pa.nice.cmp(&pb.nice),
        Col::Prio => pa.priority.cmp(&pb.priority),
        Col::Kind => pa.translated.cmp(&pb.translated),
        Col::Sleep => pa.prevents_sleep().cmp(&pb.prevents_sleep()),
        Col::Started => pa.start_time.cmp(&pb.start_time),
        Col::PerfShare => cmp_opt(
            pa.perf_core_share.map(|v| v as f64),
            pb.perf_core_share.map(|v| v as f64),
        ),
        Col::Ipc => cmp_opt(pa.ipc.map(|v| v as f64), pb.ipc.map(|v| v as f64)),
        c => cmp_opt(a.agg.numeric(c), b.agg.numeric(c)),
    };
    let ord = if desc { ord.reverse() } else { ord };
    // Stable tiebreak on pid so rows don't jitter.
    ord.then(pa.pid.cmp(&pb.pid))
}

/// Missing values always sort after present values in descending order.
fn cmp_opt(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => Ordering::Equal,
    }
}

/// Filter, group and sort the snapshot's processes into display rows. Ties sort by pid;
/// missing values sort last when descending and first when ascending.
pub fn build_rows(snap: &Snapshot, params: &BuildParams) -> Vec<Row> {
    let procs = &snap.processes;
    let terms: Vec<String> = params
        .filter
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let visible = |p: &Process| {
        params.only_user.is_none_or(|u| p.uid == u) && !(params.hide_kernel_idle && p.pid == 0)
    };
    let leaf = |i: usize| Row {
        pid: procs[i].pid,
        idx: i,
        depth: 0,
        prefix: String::new(),
        has_children: false,
        collapsed: false,
        members: 1,
        agg: Agg::of(&procs[i]),
        context_only: false,
    };

    match params.mode {
        ViewMode::Flat => {
            let mut rows: Vec<Row> = procs
                .iter()
                .enumerate()
                .filter(|(_, p)| visible(p) && (terms.is_empty() || matches(p, &terms)))
                .map(|(i, _)| leaf(i))
                .collect();
            rows.sort_by(|a, b| cmp_rows(procs, a, b, params.sort, params.desc));
            rows
        }
        ViewMode::Tree => build_tree(snap, params, &terms, &visible),
        ViewMode::Apps => {
            // Group by the "responsible" process (the app that launched the helper).
            let index: HashMap<i32, usize> =
                procs.iter().enumerate().map(|(i, p)| (p.pid, i)).collect();
            let mut groups: HashMap<i32, Vec<usize>> = HashMap::new();
            for (i, p) in procs.iter().enumerate() {
                if !visible(p) {
                    continue;
                }
                let key = if index.contains_key(&p.responsible_pid) {
                    p.responsible_pid
                } else {
                    p.pid
                };
                groups.entry(key).or_default().push(i);
            }
            let mut rows = Vec::new();
            let mut heads: Vec<Row> = Vec::new();
            let mut members_of: HashMap<i32, Vec<Row>> = HashMap::new();
            for (key, members) in groups {
                let any_match =
                    terms.is_empty() || members.iter().any(|&i| matches(&procs[i], &terms));
                if !any_match {
                    continue;
                }
                let head_idx = index[&key];
                let mut agg = Agg::default();
                for &i in &members {
                    agg.add(&Agg::of(&procs[i]));
                }
                let n = members.len();
                let expanded = params.expanded.contains(&key) || !terms.is_empty();
                heads.push(Row {
                    pid: key,
                    idx: head_idx,
                    depth: 0,
                    prefix: String::new(),
                    has_children: n > 1,
                    collapsed: n > 1 && !expanded,
                    members: n,
                    agg,
                    context_only: false,
                });
                if n > 1 && expanded {
                    let mut kids: Vec<Row> = members
                        .iter()
                        .filter(|&&i| procs[i].pid != key)
                        .filter(|&&i| terms.is_empty() || matches(&procs[i], &terms))
                        .map(|&i| leaf(i))
                        .collect();
                    kids.sort_by(|a, b| cmp_rows(procs, a, b, params.sort, params.desc));
                    members_of.insert(key, kids);
                }
            }
            heads.sort_by(|a, b| cmp_rows(procs, a, b, params.sort, params.desc));
            for h in heads {
                let key = h.pid;
                rows.push(h);
                if let Some(kids) = members_of.remove(&key) {
                    let n = kids.len();
                    for (j, mut k) in kids.into_iter().enumerate() {
                        k.depth = 1;
                        k.prefix = if j + 1 == n {
                            " └─".into()
                        } else {
                            " ├─".into()
                        };
                        rows.push(k);
                    }
                }
            }
            rows
        }
    }
}

fn build_tree(
    snap: &Snapshot,
    params: &BuildParams,
    terms: &[String],
    visible: &dyn Fn(&Process) -> bool,
) -> Vec<Row> {
    let procs = &snap.processes;
    let index: HashMap<i32, usize> = procs.iter().enumerate().map(|(i, p)| (p.pid, i)).collect();
    let mut children: HashMap<i32, Vec<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (i, p) in procs.iter().enumerate() {
        if !visible(p) {
            continue;
        }
        if p.pid != p.ppid
            && index.contains_key(&p.ppid)
            && visible(&procs[index[&p.ppid]])
            && p.pid != 0
        {
            children.entry(p.ppid).or_default().push(i);
        } else {
            roots.push(i);
        }
    }

    // Which nodes survive the filter: matches, or ancestors of matches.
    let keep: Option<HashSet<i32>> = (!terms.is_empty()).then(|| {
        let mut keep = HashSet::new();
        for p in procs.iter().filter(|p| visible(p) && matches(p, terms)) {
            let mut cur = p.pid;
            let mut guard = 0;
            while keep.insert(cur) && guard < 512 {
                guard += 1;
                match index.get(&cur) {
                    Some(&i) if procs[i].ppid != cur => cur = procs[i].ppid,
                    _ => break,
                }
            }
        }
        keep
    });

    // Subtree aggregates (post-order), computed iteratively to avoid deep recursion.
    let mut subtree: HashMap<i32, (Agg, usize)> = HashMap::new();
    {
        let mut order = Vec::with_capacity(procs.len());
        let mut stack: Vec<usize> = roots.clone();
        let mut seen = HashSet::new();
        while let Some(i) = stack.pop() {
            if !seen.insert(procs[i].pid) {
                continue;
            }
            order.push(i);
            if let Some(k) = children.get(&procs[i].pid) {
                stack.extend(k.iter().copied());
            }
        }
        for &i in order.iter().rev() {
            let pid = procs[i].pid;
            let mut agg = Agg::of(&procs[i]);
            let mut n = 1;
            if let Some(k) = children.get(&pid) {
                for &c in k {
                    if let Some((ca, cn)) = subtree.get(&procs[c].pid) {
                        agg.add(ca);
                        n += cn;
                    }
                }
            }
            subtree.insert(pid, (agg, n));
        }
    }

    let mk = |i: usize| -> Row {
        let p = &procs[i];
        let has_children = children.get(&p.pid).is_some_and(|k| !k.is_empty());
        let collapsed = has_children && params.collapsed.contains(&p.pid) && terms.is_empty();
        let (agg, members) = if collapsed {
            subtree
                .get(&p.pid)
                .cloned()
                .unwrap_or_else(|| (Agg::of(p), 1))
        } else {
            (Agg::of(p), 1)
        };
        Row {
            pid: p.pid,
            idx: i,
            depth: 0,
            prefix: String::new(),
            has_children,
            collapsed,
            members,
            agg,
            context_only: keep.is_some() && !matches(p, terms),
        }
    };

    let sort = |v: &mut Vec<Row>| v.sort_by(|a, b| cmp_rows(procs, a, b, params.sort, params.desc));

    let mut out = Vec::with_capacity(procs.len());
    let mut top: Vec<Row> = roots
        .iter()
        .copied()
        .filter(|&i| keep.as_ref().is_none_or(|k| k.contains(&procs[i].pid)))
        .map(mk)
        .collect();
    sort(&mut top);

    // Iterative DFS: (row, depth, guide string for descendants)
    let mut stack: Vec<(Row, u16, String, bool)> = top
        .into_iter()
        .rev()
        .map(|r| (r, 0u16, String::new(), true))
        .collect();
    let mut emitted = HashSet::new();
    while let Some((mut row, depth, guide, last)) = stack.pop() {
        if !emitted.insert(row.pid) || out.len() > 100_000 {
            continue;
        }
        row.depth = depth;
        row.prefix = if depth == 0 {
            String::new()
        } else {
            format!("{guide}{}", if last { "└─" } else { "├─" })
        };
        let child_guide = if depth == 0 {
            String::new()
        } else {
            format!("{guide}{}", if last { "  " } else { "│ " })
        };
        let pid = row.pid;
        let expand = !row.collapsed;
        out.push(row);
        if expand && let Some(k) = children.get(&pid) {
            let mut kids: Vec<Row> = k
                .iter()
                .copied()
                .filter(|&i| keep.as_ref().is_none_or(|kp| kp.contains(&procs[i].pid)))
                .map(mk)
                .collect();
            sort(&mut kids);
            let n = kids.len();
            for (j, kr) in kids.into_iter().enumerate().rev() {
                stack.push((kr, depth + 1, child_guide.clone(), j + 1 == n));
            }
        }
    }
    out
}

/// Render a cell value as text.
/// `cpu_div` scales CPU% (1 = per-core like top/htop, ncpu = share of the whole machine).
pub fn cell_text(c: Col, row: &Row, p: &Process, now_unix: u64, cpu_div: f64) -> String {
    let a = &row.agg;
    let dash = || "-".to_string();
    let num = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map_or_else(dash, f);
    match c {
        Col::Mem if p.estimated && row.members == 1 => {
            num(a.mem, &|v| format!("~{}", fmt::bytes(v as u64)))
        }
        Col::Cpu if p.estimated && row.members == 1 => {
            num(a.cpu, &|v| format!("~{:.1}", v / cpu_div))
        }
        Col::Pid => p.pid.to_string(),
        Col::Ppid => p.ppid.to_string(),
        Col::Name => {
            let mut s = format!("{}{}", row.prefix, p.name);
            if row.members > 1 {
                s.push_str(&format!(" ({})", row.members));
            }
            s
        }
        Col::User => p.user.to_string(),
        Col::Cpu => num(a.cpu, &|v| format!("{:.1}", v / cpu_div)),
        Col::CpuTime => num(a.cpu_time, &|v| fmt::cpu_time(v as u64)),
        Col::CpuWait => num(a.cpu_wait, &|v| format!("{v:.1}")),
        Col::PerfShare => p
            .perf_core_share
            .map_or_else(dash, |v| format!("{:.0}", v * 100.0)),
        Col::Ipc => p.ipc.map_or_else(dash, |v| format!("{v:.2}")),
        Col::Threads => num(a.threads, &|v| format!("{v:.0}")),
        Col::Mem | Col::Resident | Col::Virtual | Col::Peak => {
            num(a.numeric(c), &|v| fmt::bytes(v as u64))
        }
        Col::Power => num(a.power, &|v| fmt::watts(v)),
        Col::Energy => num(a.energy, &|v| {
            if v >= 3600.0 {
                format!("{:.2}Wh", v / 3600.0)
            } else {
                format!("{v:.0}J")
            }
        }),
        Col::Wakeups | Col::Faults | Col::Csw | Col::Syscalls | Col::Msgs => {
            num(a.numeric(c), &fmt::count)
        }
        Col::Gpu => num(a.gpu, &|v| format!("{v:.1}")),
        Col::GpuTime => num(a.gpu_time, &|v| fmt::cpu_time(v as u64)),
        Col::DiskRate | Col::DiskRead | Col::DiskWrite | Col::NetRate | Col::NetRx | Col::NetTx => {
            num(a.numeric(c), &|v| {
                if v < 1.0 { "0".into() } else { fmt::rate(v) }
            })
        }
        Col::DiskReadTotal | Col::DiskWriteTotal | Col::NetRxTotal | Col::NetTxTotal => {
            num(a.numeric(c), &|v| fmt::bytes(v as u64))
        }
        Col::Fds => num(a.fds, &|v| format!("{v:.0}")),
        Col::State => p.state.short().to_string(),
        Col::Nice => p.nice.to_string(),
        Col::Prio => p.priority.to_string(),
        Col::Kind => {
            if p.translated {
                "Intel".into()
            } else {
                "Apple".into()
            }
        }
        Col::Sleep => p.prevents_sleep().unwrap_or("").to_string(),
        Col::Started => fmt::local_time(p.start_time, now_unix),
        Col::Command => p.command.to_string(),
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
            let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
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
    out.retain(|&p| p != me && !crate::actions::is_protected(p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn proc(pid: i32, ppid: i32, name: &str, cpu: f32) -> Process {
        Process {
            pid,
            ppid,
            responsible_pid: pid,
            name: Arc::from(name),
            command: Arc::from(name),
            user: Arc::from("me"),
            cpu_pct: Some(cpu),
            mem_footprint: Some(100),
            ..Default::default()
        }
    }

    fn snap(ps: Vec<Process>) -> Snapshot {
        Snapshot {
            processes: ps,
            ..Default::default()
        }
    }

    fn params<'a>(mode: ViewMode, filter: &'a str, c: &'a HashSet<i32>) -> BuildParams<'a> {
        BuildParams {
            mode,
            sort: Col::Cpu,
            desc: true,
            filter,
            only_user: None,
            collapsed: c,
            expanded: c,
            hide_kernel_idle: false,
        }
    }

    #[test]
    fn flat_sorts_by_cpu_desc() {
        let s = snap(vec![
            proc(1, 0, "a", 1.0),
            proc(2, 1, "b", 5.0),
            proc(3, 1, "c", 3.0),
        ]);
        let e = HashSet::new();
        let rows = build_rows(&s, &params(ViewMode::Flat, "", &e));
        assert_eq!(
            rows.iter().map(|r| r.pid).collect::<Vec<_>>(),
            vec![2, 3, 1]
        );
    }

    #[test]
    fn tree_nests_and_collapses() {
        let s = snap(vec![
            proc(1, 0, "launchd", 0.0),
            proc(2, 1, "a", 5.0),
            proc(3, 2, "a-child", 3.0),
        ]);
        let e = HashSet::new();
        let rows = build_rows(&s, &params(ViewMode::Tree, "", &e));
        assert_eq!(
            rows.iter().map(|r| (r.pid, r.depth)).collect::<Vec<_>>(),
            vec![(1, 0), (2, 1), (3, 2)]
        );
        let mut c = HashSet::new();
        c.insert(2);
        let mut p = params(ViewMode::Tree, "", &e);
        p.collapsed = &c;
        let rows = build_rows(&s, &p);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].members, 2);
        assert_eq!(rows[1].agg.cpu, Some(8.0));
    }

    #[test]
    fn tree_filter_keeps_ancestors() {
        let s = snap(vec![
            proc(1, 0, "launchd", 0.0),
            proc(2, 1, "shell", 0.0),
            proc(3, 2, "needle", 1.0),
            proc(4, 1, "other", 9.0),
        ]);
        let e = HashSet::new();
        let rows = build_rows(&s, &params(ViewMode::Tree, "needle", &e));
        assert_eq!(
            rows.iter().map(|r| r.pid).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(rows[0].context_only && !rows[2].context_only);
    }

    #[test]
    fn tree_survives_cycles() {
        // ppid cycle must not hang or duplicate
        let s = snap(vec![proc(5, 6, "x", 0.0), proc(6, 5, "y", 0.0)]);
        let e = HashSet::new();
        let rows = build_rows(&s, &params(ViewMode::Tree, "", &e));
        assert!(rows.len() <= 2);
    }

    #[test]
    fn apps_group_helpers() {
        let mut h1 = proc(11, 1, "Helper", 2.0);
        h1.responsible_pid = 10;
        let mut h2 = proc(12, 1, "Helper", 3.0);
        h2.responsible_pid = 10;
        let s = snap(vec![
            proc(1, 0, "launchd", 0.0),
            proc(10, 1, "App", 1.0),
            h1,
            h2,
        ]);
        let e = HashSet::new();
        let rows = build_rows(&s, &params(ViewMode::Apps, "", &e));
        assert_eq!(rows[0].pid, 10);
        assert_eq!(rows[0].members, 3);
        assert_eq!(rows[0].agg.cpu, Some(6.0));
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn filter_terms() {
        let s = snap(vec![proc(1, 0, "launchd", 0.0), proc(2, 1, "Safari", 0.0)]);
        let e = HashSet::new();
        assert_eq!(
            build_rows(&s, &params(ViewMode::Flat, "safari", &e)).len(),
            1
        );
        assert_eq!(
            build_rows(&s, &params(ViewMode::Flat, "!safari", &e)).len(),
            1
        );
        assert_eq!(
            build_rows(&s, &params(ViewMode::Flat, "pid:1", &e)).len(),
            2
        );
    }
}
