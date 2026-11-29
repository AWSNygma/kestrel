//! Plain data types describing one sample of the whole system.

use std::sync::Arc;

use serde::Serialize;

/// Static facts about the machine, read once at startup.
#[derive(Debug, Clone, Serialize, Default)]
pub struct SystemInfo {
    /// Host name from sysctl `kern.hostname`.
    pub hostname: String,
    /// Model identifier from sysctl `hw.model`, e.g. "Mac15,3".
    pub model: String,
    /// CPU brand string from sysctl `machdep.cpu.brand_string`, e.g. "Apple M3 Pro".
    pub chip: String,
    /// macOS version from sysctl `kern.osproductversion`, e.g. "14.5".
    pub os_version: String,
    /// macOS build number from sysctl `kern.osversion`, e.g. "23F79".
    pub os_build: String,
    /// Darwin kernel release from sysctl `kern.osrelease`, e.g. "23.5.0".
    pub kernel: String,
    /// Boot time in unix seconds, from sysctl `kern.boottime`; 0 if unavailable.
    pub boot_time: u64,
    /// Installed RAM in bytes, from sysctl `hw.memsize`.
    pub physical_memory: u64,
    /// Number of logical CPUs, from sysctl `hw.logicalcpu`.
    pub logical_cpus: usize,
    /// Core tiers from lowest to highest performance, e.g. [("E", 4), ("P", 8)].
    pub cpu_tiers: Vec<(String, usize)>,
    /// GPU core count from IOKit `AGXAccelerator` `gpu-core-count`; `None` if not reported.
    pub gpu_cores: Option<u32>,
    /// VM page size in bytes, from `sysconf(_SC_PAGESIZE)`.
    pub page_size: u64,
    /// True when kestrel runs with effective uid 0, so all processes are readable.
    pub is_root: bool,
}

/// Load of one logical CPU over the last interval, from `host_processor_info` ticks.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CoreLoad {
    /// Logical CPU index as reported by `host_processor_info`.
    pub id: usize,
    /// Tier label of this core ("E", "P", "S", ...), or "C" when tiers are unknown.
    pub tier: String,
    /// Busy percent 0..100.
    pub usage: f32,
    /// Percent 0..100 of this core's ticks spent in user mode; 0 on the first sample.
    pub user: f32,
    /// Percent 0..100 of this core's ticks spent in kernel mode; 0 on the first sample.
    pub system: f32,
    /// Current frequency in MHz from macmon; `None` when sensors are disabled or unavailable.
    pub freq_mhz: Option<u32>,
}

/// System-wide CPU load over the last interval, from `host_processor_info` ticks.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CpuStats {
    /// Average busy percent 0..100 across all cores.
    pub usage: f32,
    /// Percent 0..100 of all ticks spent in user mode; 0 on the first sample.
    pub user: f32,
    /// Percent 0..100 of all ticks spent in kernel mode; 0 on the first sample.
    pub system: f32,
    /// Percent 0..100 of all ticks spent running niced processes; 0 on the first sample.
    pub nice: f32,
    /// Percent 0..100 of all ticks spent idle; 100 on the first sample.
    pub idle: f32,
    /// Per-core load, one entry per logical CPU.
    pub cores: Vec<CoreLoad>,
    /// 1, 5 and 15 minute load averages from `getloadavg`.
    pub load_avg: [f64; 3],
}

/// System memory and VM activity, from `host_statistics64(HOST_VM_INFO64)` and sysctl.
/// Sizes are bytes; rates are per second and 0 on the first sample.
#[derive(Debug, Clone, Serialize, Default)]
pub struct MemStats {
    /// Installed RAM in bytes, from sysctl `hw.memsize`.
    pub total: u64,
    /// "Memory Used" as Activity Monitor computes it: app + wired + compressed.
    pub used: u64,
    /// App memory in bytes: anonymous (internal) pages minus purgeable pages.
    pub app: u64,
    /// Wired memory in bytes, from `wire_count`.
    pub wired: u64,
    /// Physical memory occupied by the compressor in bytes, from `compressor_page_count`.
    pub compressed: u64,
    /// Bytes stored in the compressor before compression.
    pub compressed_original: u64,
    /// File-backed (external) plus purgeable pages in bytes, as Activity Monitor's "Cached Files".
    pub cached_files: u64,
    /// Purgeable memory in bytes, from `purgeable_count`.
    pub purgeable: u64,
    /// Bytes not counted as used or cached: total - used - cached_files.
    pub free: u64,
    /// Total swap space in bytes, from sysctl `vm.swapusage`.
    pub swap_total: u64,
    /// Used swap space in bytes, from sysctl `vm.swapusage`.
    pub swap_used: u64,
    /// 0 = normal, 1 = warning, 2 = critical.
    pub pressure_level: u8,
    /// Kernel "memorystatus level": percentage of memory available (higher is better).
    pub available_pct: u8,
    /// Pages paged in from disk per second.
    pub pageins_rate: f64,
    /// Pages paged out to disk per second.
    pub pageouts_rate: f64,
    /// Pages swapped in per second.
    pub swapins_rate: f64,
    /// Pages swapped out per second.
    pub swapouts_rate: f64,
    /// Pages compressed per second.
    pub compressions_rate: f64,
    /// Pages decompressed per second.
    pub decompressions_rate: f64,
    /// Page faults per second.
    pub faults_rate: f64,
}

/// GPU utilisation from the IOKit `IOAccelerator` `PerformanceStatistics` dictionary.
#[derive(Debug, Clone, Serialize, Default)]
pub struct GpuStats {
    /// GPU name from the `IOAccelerator` `model` property, or the registry entry name.
    pub name: String,
    /// Percent 0..100, from "Device Utilization %".
    pub device_util: f32,
    /// Percent 0..100, from "Renderer Utilization %".
    pub renderer_util: f32,
    /// Percent 0..100, from "Tiler Utilization %".
    pub tiler_util: f32,
    /// System memory in use by the GPU in bytes, from "In use system memory".
    pub mem_in_use: u64,
    /// System memory allocated by the GPU in bytes, from "Alloc system memory".
    pub mem_alloc: u64,
    /// GPU frequency in MHz from macmon; `None` when sensors are disabled or unavailable.
    pub freq_mhz: Option<u32>,
}

/// Frequency and activity of one CPU tier, from macmon.
#[derive(Debug, Clone, Serialize, Default)]
pub struct TierFreq {
    /// Tier label: "E", "P" or "S", or "_" when the core type is unknown.
    pub label: String,
    /// Mean frequency of the tier's cores in MHz.
    pub freq_mhz: u32,
    /// Percent 0..100 of the interval the tier's cores spent in active states.
    pub active_pct: f32,
}

/// Power, temperature, fan and frequency readings from macmon (IOReport + SMC).
#[derive(Debug, Clone, Serialize, Default)]
pub struct Sensors {
    /// CPU power in watts.
    pub cpu_power: f32,
    /// GPU power in watts.
    pub gpu_power: f32,
    /// Apple Neural Engine power in watts.
    pub ane_power: f32,
    /// DRAM power in watts.
    pub ram_power: f32,
    /// Total chip (SoC) power in watts, at least the sum of its parts.
    pub chip_power: f32,
    /// Whole-system power in watts from the SMC; 0 when the SMC does not report it.
    pub sys_power: f32,
    /// Built-in display backlight power in watts; `None` without a source.
    pub display_power: Option<f32>,
    /// Power adapter input in watts; `None` without a source.
    pub dc_in_power: Option<f32>,
    /// Average CPU temperature in °C from the SMC; `None` when unavailable.
    pub cpu_temp: Option<f32>,
    /// Average GPU temperature in °C from the SMC; `None` when unavailable.
    pub gpu_temp: Option<f32>,
    /// Fans reported by the SMC; empty on fanless Macs.
    pub fans: Vec<Fan>,
    /// Per-tier frequency and activity, lowest to highest performance tier.
    pub tiers: Vec<TierFreq>,
    /// GPU frequency in MHz, averaged over active residency.
    pub gpu_freq_mhz: u32,
    /// Percent 0..100 of the interval the GPU spent in active states.
    pub gpu_active_pct: f32,
    /// Per-core frequency in MHz, in tier order from lowest to highest tier.
    pub core_freqs: Vec<u32>,
}

/// One fan as reported by the SMC through macmon.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Fan {
    /// Fan name derived from SMC order, e.g. "fan0".
    pub name: String,
    /// Current speed in revolutions per minute.
    pub rpm: u32,
    /// Maximum speed in revolutions per minute; `None` if the SMC does not report it.
    pub max_rpm: Option<u32>,
}

/// One network interface, from `sysctl(NET_RT_IFLIST2)` 64-bit counters.
/// Rates are 0 on the first sample.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Interface {
    /// BSD interface name, e.g. "en0".
    pub name: String,
    /// True when the interface has `IFF_UP` set.
    pub up: bool,
    /// Received bytes/second.
    pub rx_rate: f64,
    /// Sent bytes/second.
    pub tx_rate: f64,
    /// Bytes received since boot, from `ifi_ibytes`.
    pub rx_total: u64,
    /// Bytes sent since boot, from `ifi_obytes`.
    pub tx_total: u64,
    /// Received packets/second.
    pub rx_packets_rate: f64,
    /// Sent packets/second.
    pub tx_packets_rate: f64,
    /// Input plus output errors since boot, from `ifi_ierrors + ifi_oerrors`.
    pub errors: u64,
    /// MTU in bytes.
    pub mtu: u32,
    /// Link speed in bits/second, from `ifi_baudrate`.
    pub baudrate: u64,
    /// IPv4 and IPv6 addresses from `getifaddrs`, excluding IPv6 link-local.
    pub addresses: Vec<String>,
}

/// System-wide network traffic.
#[derive(Debug, Clone, Serialize, Default)]
pub struct NetStats {
    /// Received bytes/second summed over physical interfaces (loopback, utun, awdl etc. excluded).
    pub rx_rate: f64,
    /// Sent bytes/second summed over physical interfaces (loopback, utun, awdl etc. excluded).
    pub tx_rate: f64,
    /// All interfaces, sorted by total traffic, highest first.
    pub interfaces: Vec<Interface>,
    /// True while per-process network data is available (nettop running).
    pub per_process: bool,
}

/// One block device, from IOKit `IOBlockStorageDriver` `Statistics`.
/// Rates are 0 on the first sample.
#[derive(Debug, Clone, Serialize, Default)]
pub struct DiskDevice {
    /// BSD name of the media, e.g. "disk0", or the driver name if none.
    pub name: String,
    /// Media name from IOKit with the " Media" suffix removed.
    pub model: String,
    /// Read bytes/second.
    pub read_rate: f64,
    /// Written bytes/second.
    pub write_rate: f64,
    /// Read operations/second.
    pub read_iops: f64,
    /// Write operations/second.
    pub write_iops: f64,
    /// Bytes read since boot, from "Bytes (Read)".
    pub read_total: u64,
    /// Bytes written since boot, from "Bytes (Write)".
    pub write_total: u64,
    /// Average latency per op during the interval, milliseconds.
    pub read_latency_ms: f64,
    /// Average latency per write op during the interval, milliseconds.
    pub write_latency_ms: f64,
    /// Read plus write errors since boot.
    pub errors: u64,
}

/// One mounted file system, from `getmntinfo(MNT_NOWAIT)`, refreshed every 5 seconds.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Volume {
    /// Mount point, from `f_mntonname`.
    pub mount: String,
    /// Mounted device or source, from `f_mntfromname`.
    pub device: String,
    /// File system type, e.g. "apfs", from `f_fstypename`.
    pub fs_type: String,
    /// Total size in bytes.
    pub total: u64,
    /// Free bytes, including blocks reserved for root (`f_bfree`).
    pub free: u64,
    /// Bytes available to unprivileged users (`f_bavail`).
    pub available: u64,
    /// True when mounted read-only (`MNT_RDONLY`).
    pub read_only: bool,
    /// True when mounted under /Volumes/, which usually means external or removable.
    pub removable_hint: bool,
}

/// System-wide disk throughput and mounted volumes.
#[derive(Debug, Clone, Serialize, Default)]
pub struct DiskStats {
    /// Read bytes/second summed over all devices.
    pub read_rate: f64,
    /// Written bytes/second summed over all devices.
    pub write_rate: f64,
    /// Block devices with any I/O since boot, sorted by name.
    pub devices: Vec<DiskDevice>,
    /// Mounted volumes, excluding devfs, autofs, nullfs and hidden system mounts.
    pub volumes: Vec<Volume>,
}

/// Battery state from IOKit `AppleSmartBattery`, read every 5th sample.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Battery {
    /// Charge percent 0..100, from `CurrentCapacity / MaxCapacity`.
    pub percent: f32,
    /// True while charging (`IsCharging`).
    pub charging: bool,
    /// True when external power is connected (`ExternalConnected`).
    pub external: bool,
    /// True when fully charged (`FullyCharged`).
    pub fully_charged: bool,
    /// Charge cycle count (`CycleCount`).
    pub cycle_count: u32,
    /// Design capacity in mAh (`DesignCapacity`).
    pub design_capacity_mah: u32,
    /// Full-charge capacity in mAh (`AppleRawMaxCapacity`, else `NominalChargeCapacity`).
    pub max_capacity_mah: u32,
    /// Current charge in mAh (`AppleRawCurrentCapacity`).
    pub current_capacity_mah: u32,
    /// Health percent: `NominalChargeCapacity` (else max capacity) / design capacity;
    /// 0 if design capacity is unknown.
    pub health_pct: f32,
    /// Battery temperature in °C.
    pub temperature_c: f32,
    /// Battery voltage in volts.
    pub voltage_v: f32,
    /// Current in amps (`InstantAmperage`, else `Amperage`); negative while discharging.
    pub amperage_a: f32,
    /// Positive while charging, negative while discharging.
    pub power_w: f32,
    /// Minutes until empty (`AvgTimeToEmpty`); `None` when not discharging or not yet estimated.
    pub time_to_empty_min: Option<u32>,
    /// Minutes until full (`AvgTimeToFull`); `None` when not charging or not yet estimated.
    pub time_to_full_min: Option<u32>,
    /// Power adapter rating in watts (`AdapterDetails.Watts`); `None` without an adapter.
    pub adapter_watts: Option<u32>,
    /// Power adapter name (`AdapterDetails.Name` or `Description`); `None` if not reported.
    pub adapter_name: Option<String>,
}

/// Scheduling state of a process.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub enum ProcState {
    /// At least one thread is running (`pti_numrunning > 0`, or `ps` state R).
    Running,
    /// No thread is running.
    #[default]
    Sleeping,
    /// Stopped by a signal (`SSTOP`).
    Stopped,
    /// Exited but not yet reaped by its parent (`SZOMB`).
    Zombie,
    /// Being created by fork (`SIDL`).
    Idle,
    /// State could not be read (restricted process with no `ps` data).
    Unknown,
}

impl ProcState {
    /// One-letter code as `ps` shows it: R, S, T, Z, I or ?.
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
    /// Lowercase name of the state, e.g. "running".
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
    /// Process ID.
    pub pid: i32,
    /// Parent process ID, from `kinfo_proc`.
    pub ppid: i32,
    /// Process group ID, from `kinfo_proc`.
    pub pgid: i32,
    /// PID macOS holds responsible for this process (e.g. the app that launched a helper);
    /// equals `pid` when unknown.
    pub responsible_pid: i32,
    /// User ID of the owner, from `kinfo_proc`.
    pub uid: u32,
    /// User name for `uid`, or the uid as a string if it has no name.
    pub user: Arc<str>,
    /// Executable name: basename of the path, else of `argv[0]`, else `p_comm`.
    pub name: Arc<str>,
    /// Executable path from `proc_pidpath`; empty when unavailable.
    pub path: Arc<str>,
    /// Full command line from `KERN_PROCARGS2`; falls back to the path or `p_comm`.
    pub command: Arc<str>,
    /// Unix seconds.
    pub start_time: u64,
    /// Scheduling state.
    pub state: ProcState,
    /// Nice value, from `kinfo_proc`.
    pub nice: i32,
    /// Scheduling priority, from `pti_priority` (or `kinfo_proc` if task info is unavailable).
    pub priority: i32,
    /// True when running under Rosetta translation (`P_TRANSLATED`).
    pub translated: bool,
    /// True when `proc_pid_rusage` failed, usually another user's process while not root.
    pub restricted: bool,
    /// CPU and memory for this restricted process come from `ps` (RSS, not footprint).
    pub estimated: bool,

    /// CPU use in percent, where 100 = one full core; `None` on the first sample or if unreadable.
    pub cpu_pct: Option<f32>,
    /// Total user + system CPU time since start, nanoseconds.
    pub cpu_time_ns: Option<u64>,
    /// Fraction (0..1) of the interval's CPU time spent on the top-tier cores.
    pub perf_core_share: Option<f32>,
    /// Time spent runnable but waiting for a CPU, as % of one core.
    pub cpu_wait_pct: Option<f32>,
    /// Instructions per cycle over the interval, from `ri_instructions / ri_cycles`;
    /// `None` when fewer than 10,000 cycles ran.
    pub ipc: Option<f32>,
    /// Thread count, from `pti_threadnum`.
    pub threads: Option<u32>,
    /// Running thread count, from `pti_numrunning`.
    pub running_threads: Option<u32>,

    /// Physical footprint in bytes (Activity Monitor's "Memory"), from `ri_phys_footprint`.
    pub mem_footprint: Option<u64>,
    /// Resident size in bytes, from `ri_resident_size`, `pti_resident_size` or `ps` RSS.
    pub mem_resident: Option<u64>,
    /// Virtual size in bytes, from `pti_virtual_size` or `ps` VSZ.
    pub mem_virtual: Option<u64>,
    /// Peak physical footprint in bytes over the process lifetime,
    /// from `ri_lifetime_max_phys_footprint`.
    pub mem_peak: Option<u64>,
    /// Wired memory in bytes, from `ri_wired_size`.
    pub mem_wired: Option<u64>,
    /// Neural Engine memory footprint in bytes, from `ri_neural_footprint`.
    pub neural_footprint: Option<u64>,

    /// Disk read bytes/second, from `ri_diskio_bytesread`; `None` on the first sample.
    pub disk_read_rate: Option<f64>,
    /// Disk write bytes/second, from `ri_diskio_byteswritten`; `None` on the first sample.
    pub disk_write_rate: Option<f64>,
    /// Bytes read from disk since start, from `ri_diskio_bytesread`.
    pub disk_read_total: Option<u64>,
    /// Bytes written to disk since start, from `ri_diskio_byteswritten`.
    pub disk_write_total: Option<u64>,
    /// Logical bytes written since start (including cached writes), from `ri_logical_writes`.
    pub logical_writes_total: Option<u64>,

    /// Received bytes/second from nettop; `None` when per-process network data is off or missing.
    pub net_rx_rate: Option<f64>,
    /// Sent bytes/second from nettop; `None` when per-process network data is off or missing.
    pub net_tx_rate: Option<f64>,
    /// Bytes received as reported by nettop; `None` when per-process data is off or missing.
    pub net_rx_total: Option<u64>,
    /// Bytes sent as reported by nettop; `None` when per-process data is off or missing.
    pub net_tx_total: Option<u64>,

    /// GPU time over the interval as percent 0..100, from AGX `accumulatedGPUTime`;
    /// `None` if the process has no GPU client or on the first sample.
    pub gpu_pct: Option<f32>,
    /// Accumulated GPU time in nanoseconds, from AGX `accumulatedGPUTime`;
    /// `None` without a GPU client.
    pub gpu_time_ns: Option<u64>,

    /// Average power over the interval in watts, from `ri_energy_nj`; `None` on the first sample.
    pub power_w: Option<f32>,
    /// Energy used since start in joules, from `ri_energy_nj`.
    pub energy_total_j: Option<f64>,
    /// CPU wakeups/second, from `ri_pkg_idle_wkups + ri_interrupt_wkups`.
    pub wakeups_rate: Option<f64>,

    /// Page faults/second, from `pti_faults`.
    pub faults_rate: Option<f64>,
    /// Page-ins/second, from `ri_pageins`.
    pub pageins_rate: Option<f64>,
    /// Context switches/second, from `pti_csw`.
    pub csw_rate: Option<f64>,
    /// Mach plus Unix system calls/second, from `pti_syscalls_mach + pti_syscalls_unix`.
    pub syscalls_rate: Option<f64>,
    /// Mach messages sent plus received/second, from `pti_messages_sent + pti_messages_received`.
    pub mach_msgs_rate: Option<f64>,
    /// Open file descriptor count from `PROC_PIDLISTFDS`, refreshed every 3rd sample;
    /// `None` for restricted processes.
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
    /// Disk read + write bytes/second; `None` if neither is known.
    pub fn disk_rate(&self) -> Option<f64> {
        match (self.disk_read_rate, self.disk_write_rate) {
            (None, None) => None,
            (r, w) => Some(r.unwrap_or(0.0) + w.unwrap_or(0.0)),
        }
    }
    /// Network receive + send bytes/second; `None` if neither is known.
    pub fn net_rate(&self) -> Option<f64> {
        match (self.net_rx_rate, self.net_tx_rate) {
            (None, None) => None,
            (r, w) => Some(r.unwrap_or(0.0) + w.unwrap_or(0.0)),
        }
    }
}

/// Process counts for the whole system.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Totals {
    /// Number of processes listed.
    pub processes: usize,
    /// Sum of thread counts over processes whose task info was readable.
    pub threads: u64,
    /// Number of processes in the `Running` state.
    pub running: usize,
    /// Number of processes kestrel could not inspect directly (see `Process::restricted`).
    pub restricted: usize,
}

/// One complete sample of the system. This is also the JSON schema of `kestrel --json`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Snapshot {
    /// Unix milliseconds.
    pub timestamp_ms: u64,
    /// Seconds since the previous sample; 0 for the first.
    pub interval_secs: f64,
    /// Sample sequence number, starting at 1.
    pub seq: u64,
    /// System-wide CPU load.
    pub cpu: CpuStats,
    /// System memory.
    pub mem: MemStats,
    /// GPU utilisation.
    pub gpu: GpuStats,
    /// Power and temperature sensors; `None` when disabled, not yet ready or unavailable.
    pub sensors: Option<Sensors>,
    /// Network traffic.
    pub net: NetStats,
    /// Disk throughput and volumes.
    pub disk: DiskStats,
    /// Battery state; `None` on Macs without a battery.
    pub battery: Option<Battery>,
    /// Process counts.
    pub totals: Totals,
    /// All processes.
    pub processes: Vec<Process>,
    /// How long collecting this sample took, milliseconds (self-overhead).
    pub collect_ms: f64,
    /// CPU used by kestrel itself, % of one core.
    pub self_cpu_pct: f32,
    /// Problems during this sample, e.g. a collector failed or sensors are unavailable.
    pub warnings: Vec<String>,
}
