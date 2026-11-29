//! Per-process collection: one `sysctl(KERN_PROC_ALL)` for the process list,
//! then `proc_pid_rusage` + `proc_pidinfo` per process for resource counters.

use std::collections::HashMap;
use std::ffi::{CStr, c_int, c_void};
use std::sync::Arc;
use std::time::Instant;

use super::ffi::{self, *};
use super::types::{ProcState, Process, Totals};
use super::util::{self, delta};

/// Static-ish per-process data, cached per (pid, start time).
#[derive(Clone)]
struct StaticInfo {
    name: Arc<str>,
    path: Arc<str>,
    command: Arc<str>,
    responsible: i32,
    refreshed_tick: u64,
}

#[derive(Clone, Copy, Default)]
struct Counters {
    cpu_mach: u64,
    ptime_mach: u64,
    instructions: u64,
    cycles: u64,
    runnable_mach: u64,
    energy_nj: u64,
    disk_r: u64,
    disk_w: u64,
    wakeups: u64,
    pageins: u64,
    faults: u64,
    csw: u64,
    syscalls: u64,
    msgs: u64,
}

struct Prev {
    start_us: u64,
    counters: Counters,
    gpu_ns: Option<u64>,
    fds: Option<u32>,
}

/// Per-process network counters provided by the nettop helper.
#[derive(Clone, Copy, Default, Debug)]
pub struct NetProc {
    /// Receive rate, bytes/second, delta'd against the previous nettop run.
    pub rx_rate: f64,
    /// Transmit rate, bytes/second, delta'd against the previous nettop run.
    pub tx_rate: f64,
    /// Bytes received, as reported by nettop.
    pub rx_total: u64,
    /// Bytes sent, as reported by nettop.
    pub tx_total: u64,
}

/// Samples every process, keeping previous counters per pid so rates are
/// delta'd against the previous sample. Caches names, paths and argv per (pid, start time).
pub struct ProcCollector {
    prev: HashMap<i32, Prev>,
    statics: HashMap<(i32, u64), StaticInfo>,
    users: HashMap<u32, Arc<str>>,
    timebase: f64,
    responsible_fn: Option<ResponsibleFn>,
    last: Option<Instant>,
    last_unix_us: u64,
    tick: u64,
    kinfo_buf: Vec<u8>,
    args_buf: Vec<u8>,
    fd_buf: Vec<proc_fdinfo>,
    argmax: usize,
}

impl ProcCollector {
    /// Collector with no previous sample; the first call can't compute rates.
    pub fn new() -> Self {
        let argmax = util::sysctl_int("kern.argmax")
            .unwrap_or(1 << 20)
            .clamp(4096, 4 << 20) as usize;
        Self {
            prev: HashMap::new(),
            statics: HashMap::new(),
            users: HashMap::new(),
            timebase: util::timebase(),
            responsible_fn: ffi::responsible_pid_fn(),
            last: None,
            last_unix_us: 0,
            tick: 0,
            kinfo_buf: Vec::new(),
            args_buf: vec![0; argmax],
            fd_buf: vec![
                proc_fdinfo {
                    proc_fd: 0,
                    proc_fdtype: 0
                };
                1024
            ],
            argmax,
        }
    }

    fn mach_to_ns(&self, t: u64) -> u64 {
        (t as f64 * self.timebase) as u64
    }

    fn user_name(&mut self, uid: u32) -> Arc<str> {
        if let Some(u) = self.users.get(&uid) {
            return u.clone();
        }
        let name = lookup_user(uid).unwrap_or_else(|| uid.to_string());
        let name: Arc<str> = Arc::from(name);
        self.users.insert(uid, name.clone());
        name
    }

    /// List all processes with counters and rates since the previous call. Merges in
    /// per-pid network rates, accumulated GPU nanoseconds, and `ps` fallback data for
    /// processes we can't read directly.
    pub fn sample(
        &mut self,
        net: &HashMap<i32, NetProc>,
        gpu: &HashMap<i32, u64>,
        ps: &HashMap<i32, super::psfill::PsInfo>,
    ) -> (Vec<Process>, Totals) {
        let now = Instant::now();
        let now_unix_us = util::unix_now_ms() * 1000;
        let dt = self
            .last
            .map(|l| now.duration_since(l).as_secs_f64())
            .unwrap_or(0.0);
        self.tick += 1;

        let mut mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL, 0];
        let mut buf = std::mem::take(&mut self.kinfo_buf);
        let len = util::sysctl_mib_into(&mut mib, &mut buf).unwrap_or(0);
        let count = len / SIZEOF_KINFO_PROC;

        let mut out = Vec::with_capacity(count);
        let mut seen: HashMap<i32, Prev> = HashMap::with_capacity(count);
        let mut totals = Totals::default();

        for i in 0..count {
            let k = &buf[i * SIZEOF_KINFO_PROC..(i + 1) * SIZEOF_KINFO_PROC];
            let pid = rd_i32(k, kinfo::P_PID);
            if pid < 0 {
                continue;
            }
            let start_sec = rd_u64(k, kinfo::START_SEC);
            let start_usec = rd_u64(k, kinfo::START_USEC) & 0xffff_ffff;
            let start_us = start_sec * 1_000_000 + start_usec;
            let p_flag = rd_u32(k, kinfo::P_FLAG);
            let p_stat = rd_i8(k, kinfo::P_STAT);
            let uid = rd_u32(k, kinfo::CR_UID);
            let comm = rd_cstr(k, kinfo::P_COMM, kinfo::P_COMM_LEN);

            let mut p = Process {
                pid,
                ppid: rd_i32(k, kinfo::E_PPID),
                pgid: rd_i32(k, kinfo::E_PGID),
                uid,
                start_time: start_sec,
                nice: rd_i8(k, kinfo::P_NICE) as i32,
                priority: rd_u8(k, kinfo::P_PRIORITY) as i32,
                translated: p_flag & P_TRANSLATED != 0,
                ..Default::default()
            };
            p.user = self.user_name(uid);

            // Static info: cached, refreshed periodically to pick up exec().
            let key = (pid, start_us);
            let needs_refresh = match self.statics.get(&key) {
                None => true,
                Some(s) => {
                    self.tick.saturating_sub(s.refreshed_tick) >= 15
                        && (pid as u64 + self.tick).is_multiple_of(15)
                }
            };
            if needs_refresh {
                let info = self.load_static(pid, &comm);
                self.statics.insert(key, info);
            }
            let s = &self.statics[&key];
            p.name = s.name.clone();
            p.path = s.path.clone();
            p.command = s.command.clone();
            p.responsible_pid = s.responsible;

            // Dynamic counters.
            let ru = rusage(pid);
            let ti = taskinfo(pid);
            p.restricted = ru.is_none();
            if pid == 0 {
                p.name = Arc::from("kernel_task");
            }

            let mut c = Counters::default();
            if let Some(ru) = &ru {
                c.cpu_mach = ru.ri_user_time + ru.ri_system_time;
                c.ptime_mach = ru.ri_user_ptime + ru.ri_system_ptime;
                c.instructions = ru.ri_instructions;
                c.cycles = ru.ri_cycles;
                c.runnable_mach = ru.ri_runnable_time;
                c.energy_nj = ru.ri_energy_nj;
                c.disk_r = ru.ri_diskio_bytesread;
                c.disk_w = ru.ri_diskio_byteswritten;
                c.wakeups = ru.ri_pkg_idle_wkups + ru.ri_interrupt_wkups;
                c.pageins = ru.ri_pageins;
                p.cpu_time_ns = Some(self.mach_to_ns(c.cpu_mach));
                p.mem_footprint = Some(ru.ri_phys_footprint);
                p.mem_resident = Some(ru.ri_resident_size);
                p.mem_peak = Some(ru.ri_lifetime_max_phys_footprint);
                p.mem_wired = Some(ru.ri_wired_size);
                p.neural_footprint = Some(ru.ri_neural_footprint);
                p.disk_read_total = Some(ru.ri_diskio_bytesread);
                p.disk_write_total = Some(ru.ri_diskio_byteswritten);
                p.logical_writes_total = Some(ru.ri_logical_writes);
                p.energy_total_j = Some(ru.ri_energy_nj as f64 / 1e9);
            }
            if let Some(ti) = &ti {
                c.faults = ti.pti_faults.max(0) as u64;
                c.csw = ti.pti_csw.max(0) as u64;
                c.syscalls =
                    ti.pti_syscalls_mach.max(0) as u64 + ti.pti_syscalls_unix.max(0) as u64;
                c.msgs =
                    ti.pti_messages_sent.max(0) as u64 + ti.pti_messages_received.max(0) as u64;
                p.threads = Some(ti.pti_threadnum.max(0) as u32);
                p.running_threads = Some(ti.pti_numrunning.max(0) as u32);
                p.mem_virtual = Some(ti.pti_virtual_size);
                p.priority = ti.pti_priority;
                if p.mem_resident.is_none() {
                    p.mem_resident = Some(ti.pti_resident_size);
                }
                if p.cpu_time_ns.is_none() {
                    c.cpu_mach = ti.pti_total_user + ti.pti_total_system;
                    p.cpu_time_ns = Some(self.mach_to_ns(c.cpu_mach));
                }
                totals.threads += ti.pti_threadnum.max(0) as u64;
            }
            // Counting fds costs a syscall per process; refresh each process every 3rd sample.
            let prev = self.prev.remove(&pid).filter(|pr| pr.start_us == start_us);
            if !p.restricted {
                p.open_files = match &prev {
                    Some(pr) if pr.fds.is_some() && !(self.tick + pid as u64).is_multiple_of(3) => {
                        pr.fds
                    }
                    _ => self.count_fds(pid),
                };
            }

            p.state = match p_stat {
                5 => ProcState::Zombie,
                4 => ProcState::Stopped,
                1 => ProcState::Idle,
                _ => match &ti {
                    Some(ti) if ti.pti_numrunning > 0 => ProcState::Running,
                    Some(_) => ProcState::Sleeping,
                    None => ProcState::Unknown,
                },
            };

            // Rates against the previous sample (or the process lifetime if it
            // started during the last interval).
            let gpu_ns = gpu.get(&pid).copied();
            let (base, span) = match &prev {
                Some(pr) if dt > 0.0 => (Some((pr.counters, pr.gpu_ns)), dt),
                None if self.last.is_some()
                    && start_us >= self.last_unix_us
                    && now_unix_us > start_us =>
                {
                    (
                        Some((Counters::default(), Some(0))),
                        (now_unix_us - start_us) as f64 / 1e6,
                    )
                }
                _ => (None, 0.0),
            };
            if let Some((b, b_gpu)) = base.filter(|_| span > 0.0) {
                if ru.is_some() || ti.is_some() {
                    let cpu_ns = self.mach_to_ns(delta(c.cpu_mach, b.cpu_mach)) as f64;
                    p.cpu_pct = Some((cpu_ns / (span * 1e9) * 100.0) as f32);
                }
                if ru.is_some() {
                    let cpu_d = delta(c.cpu_mach, b.cpu_mach);
                    if cpu_d > 0 {
                        p.perf_core_share = Some(
                            (delta(c.ptime_mach, b.ptime_mach) as f64 / cpu_d as f64).min(1.0)
                                as f32,
                        );
                    }
                    let cyc = delta(c.cycles, b.cycles);
                    if cyc > 10_000 {
                        p.ipc = Some(
                            (delta(c.instructions, b.instructions) as f64 / cyc as f64) as f32,
                        );
                    }
                    let wait_ns = self.mach_to_ns(delta(c.runnable_mach, b.runnable_mach)) as f64;
                    p.cpu_wait_pct = Some((wait_ns / (span * 1e9) * 100.0) as f32);
                    p.power_w = Some((delta(c.energy_nj, b.energy_nj) as f64 / 1e9 / span) as f32);
                    p.disk_read_rate = Some(delta(c.disk_r, b.disk_r) as f64 / span);
                    p.disk_write_rate = Some(delta(c.disk_w, b.disk_w) as f64 / span);
                    p.wakeups_rate = Some(delta(c.wakeups, b.wakeups) as f64 / span);
                    p.pageins_rate = Some(delta(c.pageins, b.pageins) as f64 / span);
                }
                if ti.is_some() {
                    p.faults_rate = Some(delta(c.faults, b.faults) as f64 / span);
                    p.csw_rate = Some(delta(c.csw, b.csw) as f64 / span);
                    p.syscalls_rate = Some(delta(c.syscalls, b.syscalls) as f64 / span);
                    p.mach_msgs_rate = Some(delta(c.msgs, b.msgs) as f64 / span);
                }
                if let (Some(g), Some(bg)) = (gpu_ns, b_gpu) {
                    p.gpu_pct =
                        Some((delta(g, bg) as f64 / (span * 1e9) * 100.0).min(100.0) as f32);
                }
            }
            p.gpu_time_ns = gpu_ns;
            if let Some(n) = net.get(&pid) {
                p.net_rx_rate = Some(n.rx_rate);
                p.net_tx_rate = Some(n.tx_rate);
                p.net_rx_total = Some(n.rx_total);
                p.net_tx_total = Some(n.tx_total);
            }

            if p.restricted {
                totals.restricted += 1;
                if let Some(info) = ps.get(&pid) {
                    p.estimated = true;
                    p.cpu_pct = info.cpu_pct;
                    p.cpu_time_ns = Some(info.cpu_ns);
                    p.mem_resident = Some(info.rss);
                    p.mem_virtual = Some(info.vsz);
                    if p.state == ProcState::Unknown {
                        p.state = match info.state {
                            'R' => ProcState::Running,
                            'S' | 'U' => ProcState::Sleeping,
                            'I' => ProcState::Idle,
                            'T' => ProcState::Stopped,
                            'Z' => ProcState::Zombie,
                            _ => ProcState::Unknown,
                        };
                    }
                }
            }
            if p.state == ProcState::Running {
                totals.running += 1;
            }
            seen.insert(
                pid,
                Prev {
                    start_us,
                    counters: c,
                    gpu_ns,
                    fds: p.open_files,
                },
            );
            out.push(p);
        }

        self.kinfo_buf = buf;
        self.prev = seen;
        // Drop cached static info for processes that are gone.
        if self.tick.is_multiple_of(30) {
            let prev = &self.prev;
            self.statics
                .retain(|(pid, start), _| prev.get(pid).is_some_and(|p| p.start_us == *start));
        }
        self.last = Some(now);
        self.last_unix_us = now_unix_us;
        totals.processes = out.len();
        (out, totals)
    }

    fn load_static(&mut self, pid: i32, comm: &str) -> StaticInfo {
        let path = pid_path(pid).unwrap_or_default();
        let args = self.proc_args(pid);
        let name = if pid == 0 {
            "kernel_task".to_string()
        } else if !path.is_empty() {
            path.rsplit('/').next().unwrap_or(&path).to_string()
        } else if let Some(first) = args.first() {
            first.rsplit('/').next().unwrap_or(first).to_string()
        } else {
            comm.to_string()
        };
        let command = if args.is_empty() {
            if path.is_empty() {
                comm.to_string()
            } else {
                path.clone()
            }
        } else {
            args.join(" ")
        };
        let responsible = match self.responsible_fn {
            // SAFETY: the function takes a pid and returns a pid or -1.
            Some(f) if pid > 0 => {
                let r = unsafe { f(pid) };
                if r > 0 { r } else { pid }
            }
            _ => pid,
        };
        StaticInfo {
            name: Arc::from(name),
            path: Arc::from(path),
            command: Arc::from(command),
            responsible,
            refreshed_tick: self.tick,
        }
    }

    /// argv via KERN_PROCARGS2. Fails (returns empty) for other users' processes unless root.
    fn proc_args(&mut self, pid: i32) -> Vec<String> {
        if pid <= 0 {
            return Vec::new();
        }
        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut size = self.argmax;
        if self.args_buf.len() < size {
            self.args_buf.resize(size, 0);
        }
        // SAFETY: buffer of `size` bytes.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                self.args_buf.as_mut_ptr() as *mut c_void,
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || size < 4 {
            return Vec::new();
        }
        parse_procargs(&self.args_buf[..size])
    }

    fn count_fds(&mut self, pid: i32) -> Option<u32> {
        for _ in 0..4 {
            let bytes = (self.fd_buf.len() * std::mem::size_of::<proc_fdinfo>()) as c_int;
            // SAFETY: buffer of `bytes` bytes.
            let n = unsafe {
                proc_pidinfo(
                    pid,
                    PROC_PIDLISTFDS,
                    0,
                    self.fd_buf.as_mut_ptr() as *mut c_void,
                    bytes,
                )
            };
            if n <= 0 {
                return None;
            }
            if n < bytes {
                return Some((n as usize / std::mem::size_of::<proc_fdinfo>()) as u32);
            }
            let new_len = (self.fd_buf.len() * 4).min(1 << 20);
            if new_len == self.fd_buf.len() {
                return Some((n as usize / std::mem::size_of::<proc_fdinfo>()) as u32);
            }
            self.fd_buf.resize(
                new_len,
                proc_fdinfo {
                    proc_fd: 0,
                    proc_fdtype: 0,
                },
            );
        }
        None
    }
}

/// Parse the KERN_PROCARGS2 buffer: argc, exec path, padding, argv..., envp...
pub fn parse_procargs(buf: &[u8]) -> Vec<String> {
    if buf.len() < 4 {
        return Vec::new();
    }
    let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]).clamp(0, 4096) as usize;
    let mut pos = 4;
    // skip exec path
    while pos < buf.len() && buf[pos] != 0 {
        pos += 1;
    }
    // skip NUL padding
    while pos < buf.len() && buf[pos] == 0 {
        pos += 1;
    }
    let mut args = Vec::with_capacity(argc);
    while args.len() < argc && pos < buf.len() {
        let start = pos;
        while pos < buf.len() && buf[pos] != 0 {
            pos += 1;
        }
        args.push(String::from_utf8_lossy(&buf[start..pos]).into_owned());
        pos += 1;
    }
    args
}

/// Environment variables from KERN_PROCARGS2 (only for processes we own).
pub fn proc_env(pid: i32) -> Vec<String> {
    let argmax = util::sysctl_int("kern.argmax")
        .unwrap_or(1 << 20)
        .clamp(4096, 4 << 20) as usize;
    let mut buf = vec![0u8; argmax];
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = argmax;
    // SAFETY: buffer of `size` bytes.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || size < 4 {
        return Vec::new();
    }
    let buf = &buf[..size];
    let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]).clamp(0, 4096) as usize;
    let mut pos = 4;
    while pos < buf.len() && buf[pos] != 0 {
        pos += 1;
    }
    while pos < buf.len() && buf[pos] == 0 {
        pos += 1;
    }
    let mut idx = 0;
    let mut env = Vec::new();
    while pos < buf.len() {
        let start = pos;
        while pos < buf.len() && buf[pos] != 0 {
            pos += 1;
        }
        if start == pos {
            break; // empty string terminates env
        }
        if idx >= argc {
            env.push(String::from_utf8_lossy(&buf[start..pos]).into_owned());
        }
        idx += 1;
        pos += 1;
    }
    env
}

/// Flavor to request; drops to V4 on kernels that predate V6 (macOS < 14).
static RUSAGE_FLAVOR: std::sync::atomic::AtomicI32 =
    std::sync::atomic::AtomicI32::new(RUSAGE_INFO_V6);

/// `proc_pid_rusage` for `pid` (V6, falling back to V4 on older kernels).
/// `None` if the call fails, e.g. for another user's process when not root.
pub fn rusage(pid: i32) -> Option<rusage_info_v6> {
    use std::sync::atomic::Ordering;
    let mut ru = std::mem::MaybeUninit::<rusage_info_v6>::zeroed();
    let flavor = RUSAGE_FLAVOR.load(Ordering::Relaxed);
    // SAFETY: the buffer is a zeroed rusage_info_v6, a superset of older flavors.
    let rc = unsafe { proc_pid_rusage(pid, flavor, ru.as_mut_ptr() as *mut c_void) };
    if rc != 0 {
        let err = std::io::Error::last_os_error().raw_os_error();
        if err == Some(libc::EINVAL) && flavor == RUSAGE_INFO_V6 {
            RUSAGE_FLAVOR.store(RUSAGE_INFO_V4, Ordering::Relaxed);
            return rusage(pid);
        }
        return None;
    }
    // SAFETY: initialised by the kernel.
    Some(unsafe { ru.assume_init() })
}

/// `PROC_PIDTASKINFO` for `pid`, or `None` if the call fails or returns a short read.
pub fn taskinfo(pid: i32) -> Option<libc::proc_taskinfo> {
    let mut ti = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_taskinfo>() as c_int;
    // SAFETY: buffer is a proc_taskinfo.
    let n = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDTASKINFO,
            0,
            ti.as_mut_ptr() as *mut c_void,
            size,
        )
    };
    if n != size {
        return None;
    }
    // SAFETY: fully written.
    Some(unsafe { ti.assume_init() })
}

/// Executable path of `pid` via `proc_pidpath`, or `None` on failure.
pub fn pid_path(pid: i32) -> Option<String> {
    let mut buf = [0u8; 4096];
    // SAFETY: buffer of 4096 bytes (PROC_PIDPATHINFO_MAXSIZE).
    let n = unsafe { proc_pidpath(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
    if n <= 0 {
        return None;
    }
    Some(String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

fn lookup_user(uid: u32) -> Option<String> {
    let mut pwd = std::mem::MaybeUninit::<libc::passwd>::zeroed();
    let mut buf = vec![0 as libc::c_char; 4096];
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: valid buffers; result points into pwd on success.
    let rc = unsafe {
        libc::getpwuid_r(
            uid,
            pwd.as_mut_ptr(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return None;
    }
    // SAFETY: success; pw_name is a valid C string inside buf.
    let name = unsafe { CStr::from_ptr((*result).pw_name) };
    Some(name.to_string_lossy().into_owned())
}

impl Default for ProcCollector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procargs_parsing() {
        let mut b = Vec::new();
        b.extend_from_slice(&2i32.to_ne_bytes());
        b.extend_from_slice(b"/bin/ls\0\0\0\0ls\0-la\0HOME=/x\0\0");
        assert_eq!(
            parse_procargs(&b),
            vec!["ls".to_string(), "-la".to_string()]
        );
    }

    #[test]
    fn procargs_garbage_is_safe() {
        assert!(parse_procargs(&[]).is_empty());
        assert!(parse_procargs(&[1, 0, 0]).is_empty());
        let mut b = Vec::new();
        b.extend_from_slice(&1000i32.to_ne_bytes());
        b.extend_from_slice(b"x");
        let _ = parse_procargs(&b);
    }

    #[test]
    fn samples_self() {
        let mut c = ProcCollector::new();
        let (procs, totals) = c.sample(&HashMap::new(), &HashMap::new(), &HashMap::new());
        assert!(totals.processes > 10);
        let me = std::process::id() as i32;
        let p = procs.iter().find(|p| p.pid == me).expect("self process");
        assert!(!p.restricted);
        assert!(p.mem_footprint.unwrap() > 0);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let (procs, _) = c.sample(&HashMap::new(), &HashMap::new(), &HashMap::new());
        let p = procs.iter().find(|p| p.pid == me).unwrap();
        assert!(p.cpu_pct.is_some());
    }
}
