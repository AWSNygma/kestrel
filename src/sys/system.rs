//! System-wide CPU, memory and static machine information.

#![allow(deprecated)] // libc's mach bindings are deprecated in favour of mach2 but remain correct.

use super::types::{CoreLoad, CpuStats, MemStats, SystemInfo};
use super::util::{self, delta};

// ---------------------------------------------------------------------------
// Static info
// ---------------------------------------------------------------------------

/// Read static machine information (model, OS, core tiers, memory size) via sysctl
/// and IOKit. Missing values fall back to empty strings or zero.
pub fn system_info() -> SystemInfo {
    let mut tiers = Vec::new();
    let nlevels = util::sysctl_int("hw.nperflevels").unwrap_or(0).clamp(0, 8);
    // perflevel0 is the highest-performance tier; logical CPU ids start at the lowest.
    for lvl in (0..nlevels).rev() {
        let n = util::sysctl_int(&format!("hw.perflevel{lvl}.logicalcpu")).unwrap_or(0) as usize;
        let name = util::sysctl_string(&format!("hw.perflevel{lvl}.name")).unwrap_or_default();
        let label = match name.as_str() {
            "Efficiency" => "E".to_string(),
            "Performance" => "P".to_string(),
            "Super" => "S".to_string(),
            other => other
                .chars()
                .next()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "?".into()),
        };
        if n > 0 {
            tiers.push((label, n));
        }
    }
    let logical = util::sysctl_int("hw.logicalcpu").unwrap_or(1).max(1) as usize;
    if tiers.iter().map(|t| t.1).sum::<usize>() != logical {
        tiers = vec![("C".to_string(), logical)];
    }
    let boot_time = util::sysctl_by_name::<libc::timeval>("kern.boottime")
        .map(|t| t.tv_sec as u64)
        .unwrap_or(0);
    let gpu_cores = super::iokit::services("AGXAccelerator")
        .first()
        .and_then(|e| e.property("gpu-core-count"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    SystemInfo {
        hostname: util::sysctl_string("kern.hostname").unwrap_or_default(),
        model: util::sysctl_string("hw.model").unwrap_or_default(),
        chip: util::sysctl_string("machdep.cpu.brand_string").unwrap_or_default(),
        os_version: util::sysctl_string("kern.osproductversion").unwrap_or_default(),
        os_build: util::sysctl_string("kern.osversion").unwrap_or_default(),
        kernel: util::sysctl_string("kern.osrelease").unwrap_or_default(),
        boot_time,
        physical_memory: util::sysctl_int("hw.memsize").unwrap_or(0) as u64,
        logical_cpus: logical,
        cpu_tiers: tiers,
        gpu_cores,
        // SAFETY: sysconf is always safe.
        page_size: unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64,
        // SAFETY: geteuid is always safe.
        is_root: unsafe { libc::geteuid() } == 0,
    }
}

// ---------------------------------------------------------------------------
// CPU
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Ticks {
    user: u64,
    system: u64,
    idle: u64,
    nice: u64,
}

/// System and per-core CPU usage from Mach tick counters, delta'd against the previous sample.
pub struct CpuCollector {
    prev: Vec<Ticks>,
    tier_of: Vec<String>,
}

impl CpuCollector {
    /// Collector that labels each logical core with its tier from `info.cpu_tiers`.
    pub fn new(info: &SystemInfo) -> Self {
        let mut tier_of = Vec::new();
        for (label, n) in &info.cpu_tiers {
            for _ in 0..*n {
                tier_of.push(label.clone());
            }
        }
        Self {
            prev: Vec::new(),
            tier_of,
        }
    }

    /// CPU percentages (0..100) since the previous call, plus load averages.
    /// The first call reports 0% busy because there is no previous sample.
    pub fn sample(&mut self) -> CpuStats {
        let ticks = read_ticks();
        let mut cores = Vec::with_capacity(ticks.len());
        let (mut tu, mut ts, mut ti, mut tn) = (0u64, 0u64, 0u64, 0u64);
        for (i, t) in ticks.iter().enumerate() {
            let p = self.prev.get(i).copied().unwrap_or_default();
            let du = delta(t.user, p.user);
            let ds = delta(t.system, p.system);
            let di = delta(t.idle, p.idle);
            let dn = delta(t.nice, p.nice);
            let total = (du + ds + di + dn).max(1) as f32;
            tu += du;
            ts += ds;
            ti += di;
            tn += dn;
            cores.push(CoreLoad {
                id: i,
                tier: self.tier_of.get(i).cloned().unwrap_or_else(|| "C".into()),
                usage: ((du + ds + dn) as f32 / total * 100.0).clamp(0.0, 100.0),
                user: du as f32 / total * 100.0,
                system: ds as f32 / total * 100.0,
                freq_mhz: None,
            });
        }
        let total = (tu + ts + ti + tn).max(1) as f32;
        let first = self.prev.is_empty();
        self.prev = ticks;
        let mut la = [0f64; 3];
        // SAFETY: buffer of three doubles.
        unsafe { libc::getloadavg(la.as_mut_ptr(), 3) };
        if first {
            for c in &mut cores {
                c.usage = 0.0;
                c.user = 0.0;
                c.system = 0.0;
            }
            return CpuStats {
                cores,
                load_avg: la,
                idle: 100.0,
                ..Default::default()
            };
        }
        CpuStats {
            usage: ((tu + ts + tn) as f32 / total * 100.0).clamp(0.0, 100.0),
            user: tu as f32 / total * 100.0,
            system: ts as f32 / total * 100.0,
            nice: tn as f32 / total * 100.0,
            idle: ti as f32 / total * 100.0,
            cores,
            load_avg: la,
        }
    }
}

fn read_ticks() -> Vec<Ticks> {
    let mut count: libc::natural_t = 0;
    let mut info: libc::processor_info_array_t = std::ptr::null_mut();
    let mut info_count: libc::mach_msg_type_number_t = 0;
    // SAFETY: out pointers are valid; on success the kernel allocates `info`.
    let kr = unsafe {
        libc::host_processor_info(
            libc::mach_host_self(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut count,
            &mut info,
            &mut info_count,
        )
    };
    if kr != libc::KERN_SUCCESS || info.is_null() {
        return Vec::new();
    }
    let n = count as usize;
    let states = libc::CPU_STATE_MAX as usize;
    let mut out = Vec::with_capacity(n);
    if (info_count as usize) >= n * states {
        // SAFETY: info points to info_count integers.
        let slice = unsafe { std::slice::from_raw_parts(info, info_count as usize) };
        for i in 0..n {
            let b = i * states;
            out.push(Ticks {
                user: slice[b + libc::CPU_STATE_USER as usize] as u32 as u64,
                system: slice[b + libc::CPU_STATE_SYSTEM as usize] as u32 as u64,
                idle: slice[b + libc::CPU_STATE_IDLE as usize] as u32 as u64,
                nice: slice[b + libc::CPU_STATE_NICE as usize] as u32 as u64,
            });
        }
    }
    // SAFETY: deallocate the kernel-provided array.
    unsafe {
        libc::vm_deallocate(
            libc::mach_task_self(),
            info as libc::vm_address_t,
            (info_count as usize * std::mem::size_of::<libc::integer_t>()) as libc::vm_size_t,
        );
    }
    out
}

// ---------------------------------------------------------------------------
// Memory
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct VmCounters {
    pageins: u64,
    pageouts: u64,
    swapins: u64,
    swapouts: u64,
    compressions: u64,
    decompressions: u64,
    faults: u64,
}

/// System memory breakdown and VM event rates, delta'd against the previous sample.
pub struct MemCollector {
    page: u64,
    total: u64,
    prev: Option<(VmCounters, std::time::Instant)>,
}

impl MemCollector {
    /// Collector using `info`'s page size and physical memory total.
    pub fn new(info: &SystemInfo) -> Self {
        Self {
            page: info.page_size,
            total: info.physical_memory,
            prev: None,
        }
    }

    /// Memory sizes in bytes, swap usage, pressure level, and paging/compression
    /// rates in events/second since the previous call (zero on the first call).
    pub fn sample(&mut self) -> MemStats {
        let mut m = MemStats {
            total: self.total,
            ..Default::default()
        };
        let mut vm = std::mem::MaybeUninit::<libc::vm_statistics64>::zeroed();
        let mut count = (std::mem::size_of::<libc::vm_statistics64>()
            / std::mem::size_of::<libc::integer_t>())
            as libc::mach_msg_type_number_t;
        // SAFETY: buffer of `count` integers.
        let kr = unsafe {
            libc::host_statistics64(
                libc::mach_host_self(),
                libc::HOST_VM_INFO64,
                vm.as_mut_ptr() as libc::host_info64_t,
                &mut count,
            )
        };
        if kr == libc::KERN_SUCCESS {
            // SAFETY: zeroed then filled by the kernel.
            let vm = unsafe { vm.assume_init() };
            let pg = self.page;
            let internal = vm.internal_page_count as u64;
            let purgeable = vm.purgeable_count as u64;
            m.app = internal.saturating_sub(purgeable) * pg;
            m.wired = vm.wire_count as u64 * pg;
            m.compressed = vm.compressor_page_count as u64 * pg;
            m.compressed_original = vm.total_uncompressed_pages_in_compressor * pg;
            m.cached_files = (vm.external_page_count as u64 + purgeable) * pg;
            m.purgeable = purgeable * pg;
            m.used = m.app + m.wired + m.compressed;
            m.free = self.total.saturating_sub(m.used + m.cached_files);

            let now = std::time::Instant::now();
            let c = VmCounters {
                pageins: vm.pageins,
                pageouts: vm.pageouts,
                swapins: vm.swapins,
                swapouts: vm.swapouts,
                compressions: vm.compressions,
                decompressions: vm.decompressions,
                faults: vm.faults,
            };
            if let Some((p, t)) = self.prev {
                let dt = now.duration_since(t).as_secs_f64().max(1e-3);
                m.pageins_rate = delta(c.pageins, p.pageins) as f64 / dt;
                m.pageouts_rate = delta(c.pageouts, p.pageouts) as f64 / dt;
                m.swapins_rate = delta(c.swapins, p.swapins) as f64 / dt;
                m.swapouts_rate = delta(c.swapouts, p.swapouts) as f64 / dt;
                m.compressions_rate = delta(c.compressions, p.compressions) as f64 / dt;
                m.decompressions_rate = delta(c.decompressions, p.decompressions) as f64 / dt;
                m.faults_rate = delta(c.faults, p.faults) as f64 / dt;
            }
            self.prev = Some((c, now));
        }
        if let Some(sw) = util::sysctl_by_name::<libc::xsw_usage>("vm.swapusage") {
            m.swap_total = sw.xsu_total;
            m.swap_used = sw.xsu_used;
        }
        m.pressure_level =
            match util::sysctl_int("kern.memorystatus_vm_pressure_level").unwrap_or(1) {
                2 => 1,
                4 => 2,
                _ => 0,
            };
        m.available_pct = util::sysctl_int("kern.memorystatus_level")
            .unwrap_or(100)
            .clamp(0, 100) as u8;
        m
    }
}
