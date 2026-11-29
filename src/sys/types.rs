//! Plain data types describing one sample of the whole system.

use std::sync::Arc;

use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct SystemInfo {
    pub hostname: String,
    pub model: String,
    pub chip: String,
    pub os_version: String,
    pub os_build: String,
    pub kernel: String,
    pub boot_time: u64,
    pub physical_memory: u64,
    pub logical_cpus: usize,
    /// Core tiers from lowest to highest performance, e.g. [("E", 4), ("P", 8)].
    pub cpu_tiers: Vec<(String, usize)>,
    pub gpu_cores: Option<u32>,
    pub page_size: u64,
    pub is_root: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CoreLoad {
    pub id: usize,
    pub tier: String,
    /// Busy percent 0..100.
    pub usage: f32,
    pub user: f32,
    pub system: f32,
    pub freq_mhz: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CpuStats {
    /// Average busy percent 0..100 across all cores.
    pub usage: f32,
    pub user: f32,
    pub system: f32,
    pub nice: f32,
    pub idle: f32,
    pub cores: Vec<CoreLoad>,
    pub load_avg: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MemStats {
    pub total: u64,
    /// "Memory Used" as Activity Monitor computes it: app + wired + compressed.
    pub used: u64,
    pub app: u64,
    pub wired: u64,
    pub compressed: u64,
    /// Bytes stored in the compressor before compression.
    pub compressed_original: u64,
    pub cached_files: u64,
    pub purgeable: u64,
    pub free: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    /// 0 = normal, 1 = warning, 2 = critical.
    pub pressure_level: u8,
    /// Kernel "memorystatus level": percentage of memory available (higher is better).
    pub available_pct: u8,
    pub pageins_rate: f64,
    pub pageouts_rate: f64,
    pub swapins_rate: f64,
    pub swapouts_rate: f64,
    pub compressions_rate: f64,
    pub decompressions_rate: f64,
    pub faults_rate: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GpuStats {
    pub name: String,
    pub device_util: f32,
    pub renderer_util: f32,
    pub tiler_util: f32,
    pub mem_in_use: u64,
    pub mem_alloc: u64,
    pub freq_mhz: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TierFreq {
    pub label: String,
    pub freq_mhz: u32,
    pub active_pct: f32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Sensors {
    pub cpu_power: f32,
    pub gpu_power: f32,
    pub ane_power: f32,
    pub ram_power: f32,
    pub chip_power: f32,
    pub sys_power: f32,
    pub display_power: Option<f32>,
    pub dc_in_power: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub fans: Vec<Fan>,
    pub tiers: Vec<TierFreq>,
    pub gpu_freq_mhz: u32,
    pub gpu_active_pct: f32,
    pub core_freqs: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Fan {
    pub name: String,
    pub rpm: u32,
    pub max_rpm: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Interface {
    pub name: String,
    pub up: bool,
    pub rx_rate: f64,
    pub tx_rate: f64,
    pub rx_total: u64,
    pub tx_total: u64,
    pub rx_packets_rate: f64,
    pub tx_packets_rate: f64,
    pub errors: u64,
    pub mtu: u32,
    pub baudrate: u64,
    pub addresses: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct NetStats {
    pub rx_rate: f64,
    pub tx_rate: f64,
    pub interfaces: Vec<Interface>,
    /// True while per-process network data is available (nettop running).
    pub per_process: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DiskDevice {
    pub name: String,
    pub model: String,
    pub read_rate: f64,
    pub write_rate: f64,
    pub read_iops: f64,
    pub write_iops: f64,
    pub read_total: u64,
    pub write_total: u64,
    /// Average latency per op during the interval, milliseconds.
    pub read_latency_ms: f64,
    pub write_latency_ms: f64,
    pub errors: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Volume {
    pub mount: String,
    pub device: String,
    pub fs_type: String,
    pub total: u64,
    pub free: u64,
    pub available: u64,
    pub read_only: bool,
    pub removable_hint: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DiskStats {
    pub read_rate: f64,
    pub write_rate: f64,
    pub devices: Vec<DiskDevice>,
    pub volumes: Vec<Volume>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Battery {
    pub percent: f32,
    pub charging: bool,
    pub external: bool,
    pub fully_charged: bool,
    pub cycle_count: u32,
    pub design_capacity_mah: u32,
    pub max_capacity_mah: u32,
    pub current_capacity_mah: u32,
    pub health_pct: f32,
    pub temperature_c: f32,
    pub voltage_v: f32,
    pub amperage_a: f32,
    /// Positive while charging, negative while discharging.
    pub power_w: f32,
    pub time_to_empty_min: Option<u32>,
    pub time_to_full_min: Option<u32>,
    pub adapter_watts: Option<u32>,
    pub adapter_name: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub enum ProcState {
    Running,
    #[default]
    Sleeping,
    Stopped,
    Zombie,
    Idle,
    Unknown,
}

impl ProcState {
    pub fn short(self) -> &'static str {
        match self {
            ProcState::Running => "R",
            ProcState::Sleeping => "S",
            ProcState::Stopped => "T",
            ProcState::Zombie => "Z",
            ProcState::Idle => "I",
            ProcState::Unknown => "?",
        }
    }
    pub fn long(self) -> &'static str {
        match self {
            ProcState::Running => "running",
            ProcState::Sleeping => "sleeping",
            ProcState::Stopped => "stopped",
            ProcState::Zombie => "zombie",
            ProcState::Idle => "idle",
            ProcState::Unknown => "unknown",
        }
    }
}

/// One process and everything we know about its resource use during the
/// last interval. Rates are per second. `None` means "not available"
/// (usually because the process belongs to another user and we are not root).
#[derive(Debug, Clone, Serialize, Default)]
pub struct Process {
    pub pid: i32,
    pub ppid: i32,
    pub pgid: i32,
    pub responsible_pid: i32,
    pub uid: u32,
    pub user: Arc<str>,
    pub name: Arc<str>,
    pub path: Arc<str>,
    pub command: Arc<str>,
    /// Unix seconds.
    pub start_time: u64,
    pub state: ProcState,
    pub nice: i32,
    pub priority: i32,
    pub translated: bool,
    pub restricted: bool,
    /// CPU and memory for this restricted process come from `ps` (RSS, not footprint).
    pub estimated: bool,

    pub cpu_pct: Option<f32>,
    pub cpu_time_ns: Option<u64>,
    /// Fraction (0..1) of the interval's CPU time spent on the top-tier cores.
    pub perf_core_share: Option<f32>,
    /// Time spent runnable but waiting for a CPU, as % of one core.
    pub cpu_wait_pct: Option<f32>,
    pub ipc: Option<f32>,
    pub threads: Option<u32>,
    pub running_threads: Option<u32>,

    pub mem_footprint: Option<u64>,
    pub mem_resident: Option<u64>,
    pub mem_virtual: Option<u64>,
    pub mem_peak: Option<u64>,
    pub mem_wired: Option<u64>,
    pub neural_footprint: Option<u64>,

    pub disk_read_rate: Option<f64>,
    pub disk_write_rate: Option<f64>,
    pub disk_read_total: Option<u64>,
    pub disk_write_total: Option<u64>,
    pub logical_writes_total: Option<u64>,

    pub net_rx_rate: Option<f64>,
    pub net_tx_rate: Option<f64>,
    pub net_rx_total: Option<u64>,
    pub net_tx_total: Option<u64>,

    pub gpu_pct: Option<f32>,
    pub gpu_time_ns: Option<u64>,

    pub power_w: Option<f32>,
    pub energy_total_j: Option<f64>,
    pub wakeups_rate: Option<f64>,

    pub faults_rate: Option<f64>,
    pub pageins_rate: Option<f64>,
    pub csw_rate: Option<f64>,
    pub syscalls_rate: Option<f64>,
    pub mach_msgs_rate: Option<f64>,
    pub open_files: Option<u32>,
    /// Power assertions held by this process (e.g. preventing sleep).
    pub assertions: Vec<super::assertions::Assertion>,
}

impl Process {
    /// "display" or "system" if this process is keeping the Mac awake.
    pub fn prevents_sleep(&self) -> Option<&'static str> {
        let mut best = None;
        for a in &self.assertions {
            match a.blocks() {
                Some("display") => return Some("display"),
                Some(x) => best = Some(x),
                None => {}
            }
        }
        best
    }
}

impl Process {
    pub fn disk_rate(&self) -> Option<f64> {
        match (self.disk_read_rate, self.disk_write_rate) {
            (None, None) => None,
            (r, w) => Some(r.unwrap_or(0.0) + w.unwrap_or(0.0)),
        }
    }
    pub fn net_rate(&self) -> Option<f64> {
        match (self.net_rx_rate, self.net_tx_rate) {
            (None, None) => None,
            (r, w) => Some(r.unwrap_or(0.0) + w.unwrap_or(0.0)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Totals {
    pub processes: usize,
    pub threads: u64,
    pub running: usize,
    pub restricted: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Snapshot {
    /// Unix milliseconds.
    pub timestamp_ms: u64,
    pub interval_secs: f64,
    pub seq: u64,
    pub cpu: CpuStats,
    pub mem: MemStats,
    pub gpu: GpuStats,
    pub sensors: Option<Sensors>,
    pub net: NetStats,
    pub disk: DiskStats,
    pub battery: Option<Battery>,
    pub totals: Totals,
    pub processes: Vec<Process>,
    /// How long collecting this sample took, milliseconds (self-overhead).
    pub collect_ms: f64,
    /// CPU used by kestrel itself, % of one core.
    pub self_cpu_pct: f32,
    pub warnings: Vec<String>,
}
