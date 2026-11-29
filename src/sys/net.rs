//! Network: per-interface counters via `sysctl(NET_RT_IFLIST2)` (64-bit
//! counters), and per-process traffic via a long-running `nettop` helper.

use std::collections::HashMap;
use std::ffi::{CStr, c_int};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::procs::NetProc;
use super::types::{Interface, NetStats};
use super::util::{self, delta};

#[derive(Clone, Copy, Default)]
struct IfCounters {
    rx: u64,
    tx: u64,
    rxp: u64,
    txp: u64,
}

/// Per-interface network rates, delta'd against the previous sample, plus
/// optional per-process traffic from a [`NettopHelper`].
pub struct NetCollector {
    prev: HashMap<String, IfCounters>,
    last: Option<Instant>,
    buf: Vec<u8>,
    helper: Option<NettopHelper>,
}

impl NetCollector {
    /// Create the collector. If `per_process` is true, spawns the nettop helper
    /// thread, which reruns nettop every `interval_ms` (clamped to 500..=60000 ms).
    pub fn new(per_process: bool, interval_ms: Arc<AtomicU64>) -> Self {
        Self {
            prev: HashMap::new(),
            last: None,
            buf: Vec::new(),
            helper: per_process.then(|| NettopHelper::spawn(interval_ms)),
        }
    }

    /// Latest per-pid traffic from the nettop helper; empty if disabled or not yet run.
    pub fn per_process(&self) -> HashMap<i32, NetProc> {
        match &self.helper {
            Some(h) => h.latest.lock().map(|m| m.clone()).unwrap_or_default(),
            None => HashMap::new(),
        }
    }

    /// True if the nettop helper exists and its most recent run succeeded.
    pub fn helper_alive(&self) -> bool {
        self.helper
            .as_ref()
            .is_some_and(|h| h.alive.load(Ordering::Relaxed))
    }

    /// Read interface counters and return rates in bytes/second and packets/second
    /// since the previous call (zero on the first call). Totals skip virtual interfaces.
    pub fn sample(&mut self) -> NetStats {
        let now = Instant::now();
        let dt = self
            .last
            .map(|l| now.duration_since(l).as_secs_f64())
            .unwrap_or(0.0);
        let addrs = interface_addresses();
        let mut stats = NetStats {
            per_process: self.helper_alive(),
            ..Default::default()
        };
        let mut next = HashMap::new();

        let mut mib = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
        let mut buf = std::mem::take(&mut self.buf);
        let len = util::sysctl_mib_into(&mut mib, &mut buf).unwrap_or(0);
        let mut off = 0usize;
        while off + std::mem::size_of::<libc::if_msghdr>() <= len {
            // SAFETY: bounds checked above; read_unaligned tolerates alignment.
            let hdr: libc::if_msghdr =
                unsafe { std::ptr::read_unaligned(buf[off..].as_ptr() as *const _) };
            let msglen = hdr.ifm_msglen as usize;
            if msglen == 0 || off + msglen > len {
                break;
            }
            if hdr.ifm_type as c_int == libc::RTM_IFINFO2
                && msglen >= std::mem::size_of::<libc::if_msghdr2>()
            {
                // SAFETY: message is at least sizeof(if_msghdr2).
                let h2: libc::if_msghdr2 =
                    unsafe { std::ptr::read_unaligned(buf[off..].as_ptr() as *const _) };
                let name = if_name(h2.ifm_index as u32);
                let d = h2.ifm_data;
                let c = IfCounters {
                    rx: d.ifi_ibytes,
                    tx: d.ifi_obytes,
                    rxp: d.ifi_ipackets,
                    txp: d.ifi_opackets,
                };
                let mut iface = Interface {
                    name: name.clone(),
                    up: h2.ifm_flags & libc::IFF_UP != 0,
                    rx_total: c.rx,
                    tx_total: c.tx,
                    errors: d.ifi_ierrors + d.ifi_oerrors,
                    mtu: d.ifi_mtu,
                    baudrate: d.ifi_baudrate,
                    addresses: addrs.get(&name).cloned().unwrap_or_default(),
                    ..Default::default()
                };
                if let Some(p) = self.prev.get(&name).filter(|_| dt > 0.0) {
                    iface.rx_rate = delta(c.rx, p.rx) as f64 / dt;
                    iface.tx_rate = delta(c.tx, p.tx) as f64 / dt;
                    iface.rx_packets_rate = delta(c.rxp, p.rxp) as f64 / dt;
                    iface.tx_packets_rate = delta(c.txp, p.txp) as f64 / dt;
                }
                if counts_toward_total(&name) {
                    stats.rx_rate += iface.rx_rate;
                    stats.tx_rate += iface.tx_rate;
                }
                next.insert(name, c);
                stats.interfaces.push(iface);
            }
            off += msglen;
        }
        self.buf = buf;
        self.prev = next;
        self.last = Some(now);
        stats.interfaces.sort_by(|a, b| {
            (b.rx_total + b.tx_total)
                .cmp(&(a.rx_total + a.tx_total))
                .then(a.name.cmp(&b.name))
        });
        stats
    }
}

/// Virtual interfaces whose traffic is already counted on a physical one.
fn counts_toward_total(name: &str) -> bool {
    ![
        "lo", "utun", "gif", "stf", "bridge", "anpi", "ipsec", "awdl", "llw", "ap",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

fn if_name(index: u32) -> String {
    let mut buf = [0 as libc::c_char; libc::IF_NAMESIZE];
    // SAFETY: buffer of IF_NAMESIZE bytes.
    let p = unsafe { libc::if_indextoname(index, buf.as_mut_ptr()) };
    if p.is_null() {
        return format!("if{index}");
    }
    // SAFETY: NUL-terminated on success.
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn interface_addresses() -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: valid out pointer; freed below.
    if unsafe { libc::getifaddrs(&mut ifap) } != 0 {
        return out;
    }
    let mut cur = ifap;
    while !cur.is_null() {
        // SAFETY: walking the list returned by getifaddrs.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
            continue;
        }
        // SAFETY: valid C string.
        let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: ifa_addr non-null.
        let family = unsafe { (*ifa.ifa_addr).sa_family } as c_int;
        let addr = match family {
            libc::AF_INET => {
                // SAFETY: family says sockaddr_in.
                let sa = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
                Some(std::net::Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr)).to_string())
            }
            libc::AF_INET6 => {
                // SAFETY: family says sockaddr_in6.
                let sa = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
                let ip = std::net::Ipv6Addr::from(sa.sin6_addr.s6_addr);
                // Skip link-local noise.
                (!ip.is_unicast_link_local()).then(|| ip.to_string())
            }
            _ => None,
        };
        if let Some(a) = addr {
            out.entry(name).or_default().push(a);
        }
    }
    // SAFETY: allocated by getifaddrs.
    unsafe { libc::freeifaddrs(ifap) };
    out
}

// ---------------------------------------------------------------------------
// nettop helper
// ---------------------------------------------------------------------------

/// Periodically runs `/usr/bin/nettop` for a single sample and keeps the
/// latest per-pid traffic. nettop needs no privileges and sees every
/// process's sockets. One-shot runs cost ~10 ms; nettop's own continuous log
/// mode spins a CPU core, so it is deliberately avoided.
pub struct NettopHelper {
    latest: Arc<Mutex<HashMap<i32, NetProc>>>,
    alive: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl NettopHelper {
    fn spawn(interval_ms: Arc<AtomicU64>) -> Self {
        let latest = Arc::new(Mutex::new(HashMap::new()));
        let alive = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, a, s) = (latest.clone(), alive.clone(), stop.clone());
        let _ = std::thread::Builder::new()
            .name("nettop".into())
            .spawn(move || {
                let mut prev: HashMap<i32, (u64, u64)> = HashMap::new();
                let mut prev_t: Option<Instant> = None;
                let mut failures = 0u32;
                while !s.load(Ordering::Relaxed) {
                    let t0 = Instant::now();
                    match run_nettop_once() {
                        Some(cur) => {
                            failures = 0;
                            let now = Instant::now();
                            let dt = prev_t
                                .map(|t| now.duration_since(t).as_secs_f64())
                                .unwrap_or(0.0);
                            let mut out = HashMap::with_capacity(cur.len());
                            for (&pid, &(rx, tx)) in &cur {
                                let mut np = NetProc {
                                    rx_total: rx,
                                    tx_total: tx,
                                    ..Default::default()
                                };
                                if let Some(&(prx, ptx)) = prev.get(&pid).filter(|_| dt > 0.0) {
                                    np.rx_rate = delta(rx, prx) as f64 / dt;
                                    np.tx_rate = delta(tx, ptx) as f64 / dt;
                                }
                                out.insert(pid, np);
                            }
                            prev = cur;
                            prev_t = Some(now);
                            if let Ok(mut g) = l.lock() {
                                *g = out;
                            }
                            a.store(true, Ordering::Relaxed);
                        }
                        None => {
                            failures += 1;
                            a.store(false, Ordering::Relaxed);
                            if failures > 10 {
                                break; // give up: nettop missing or broken
                            }
                        }
                    }
                    let iv = Duration::from_millis(
                        interval_ms.load(Ordering::Relaxed).clamp(500, 60_000),
                    );
                    while t0.elapsed() < iv && !s.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
                a.store(false, Ordering::Relaxed);
            });
        Self {
            latest,
            alive,
            stop,
        }
    }
}

impl Drop for NettopHelper {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Run nettop for one sample with a hard 5 s timeout.
fn run_nettop_once() -> Option<HashMap<i32, (u64, u64)>> {
    let mut child: Child = Command::new("/usr/bin/nettop")
        .args(["-P", "-L", "1", "-x", "-n", "-J", "bytes_in,bytes_out"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let output = std::thread::scope(|sc| {
        let reader = sc.spawn(move || {
            let mut out = HashMap::new();
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Some((pid, rx, tx)) = parse_nettop_line(&line) {
                    let e: &mut (u64, u64) = out.entry(pid).or_default();
                    e.0 += rx;
                    e.1 += tx;
                }
            }
            out
        });
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                _ => {
                    let _ = child.kill();
                    break;
                }
            }
        }
        let _ = child.wait();
        reader.join().ok()
    })?;
    Some(output)
}

/// Parse `"Google Chrome H.1234,5678,910,"` -> (1234, 5678, 910).
fn parse_nettop_line(line: &str) -> Option<(i32, u64, u64)> {
    let line = line.trim_end().trim_end_matches(',');
    let mut parts = line.rsplitn(3, ',');
    let tx: u64 = parts.next()?.trim().parse().ok()?;
    let rx: u64 = parts.next()?.trim().parse().ok()?;
    let ident = parts.next()?;
    let (_, pid) = ident.rsplit_once('.')?;
    Some((pid.trim().parse().ok()?, rx, tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nettop_lines() {
        assert_eq!(
            parse_nettop_line("apsd.380,5836953,8271406,"),
            Some((380, 5836953, 8271406))
        );
        assert_eq!(parse_nettop_line("com.apple.foo.12,1,2,"), Some((12, 1, 2)));
        assert_eq!(parse_nettop_line("weird,name.5,3,4,"), Some((5, 3, 4)));
        assert_eq!(parse_nettop_line(",bytes_in,bytes_out,"), None);
        assert_eq!(parse_nettop_line(""), None);
    }

    #[test]
    fn interfaces_listed() {
        let mut c = NetCollector::new(false, Arc::new(AtomicU64::new(1000)));
        let s = c.sample();
        assert!(s.interfaces.iter().any(|i| i.name == "lo0"));
    }
}
