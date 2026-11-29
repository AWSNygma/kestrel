//! Fallback counters for processes we can't inspect directly.
//!
//! Without root, `proc_pid_rusage`/`proc_pidinfo` fail for other users'
//! processes (mostly system daemons). `/bin/ps` is setuid root on macOS, so a
//! cheap one-shot `ps` run (~20 ms) gives cumulative CPU time, RSS and state
//! for every process. CPU% is derived from successive CPU-time readings.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One process as reported by `ps`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PsInfo {
    /// Cumulative CPU time, nanoseconds (ps reports centisecond resolution).
    pub cpu_ns: u64,
    /// CPU percent (100 = one full core) since the previous `ps` run; `None` on
    /// the first run or for a pid not seen before.
    pub cpu_pct: Option<f32>,
    /// Resident set size, bytes.
    pub rss: u64,
    /// Virtual size, bytes.
    pub vsz: u64,
    /// First letter of the ps state column (e.g. 'R', 'S', 'Z'), or '?' if missing.
    pub state: char,
}

/// Background thread that periodically runs `/bin/ps` and keeps the latest
/// [`PsInfo`] per pid. Stops when dropped.
pub struct PsHelper {
    latest: Arc<Mutex<HashMap<i32, PsInfo>>>,
    stop: Arc<AtomicBool>,
}

impl PsHelper {
    /// Start the `ps` thread. It reruns ps every `interval_ms`, but never more often
    /// than every 2 s, and gives up after more than 10 consecutive failures.
    pub fn spawn(interval_ms: Arc<AtomicU64>) -> Self {
        let latest = Arc::new(Mutex::new(HashMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, s) = (latest.clone(), stop.clone());
        let _ = std::thread::Builder::new()
            .name("ps".into())
            .spawn(move || {
                let mut prev: HashMap<i32, u64> = HashMap::new();
                let mut prev_t: Option<Instant> = None;
                let mut failures = 0;
                while !s.load(Ordering::Relaxed) {
                    let t0 = Instant::now();
                    match run_ps() {
                        Some(mut cur) => {
                            failures = 0;
                            let now = Instant::now();
                            if let Some(pt) = prev_t {
                                let dt = now.duration_since(pt).as_secs_f64();
                                if dt > 0.0 {
                                    for (pid, info) in cur.iter_mut() {
                                        if let Some(&old) = prev.get(pid) {
                                            info.cpu_pct = Some(
                                                (info.cpu_ns.saturating_sub(old) as f64
                                                    / (dt * 1e9)
                                                    * 100.0)
                                                    as f32,
                                            );
                                        }
                                    }
                                }
                            }
                            prev = cur.iter().map(|(p, i)| (*p, i.cpu_ns)).collect();
                            prev_t = Some(now);
                            if let Ok(mut g) = l.lock() {
                                *g = cur;
                            }
                        }
                        None => {
                            failures += 1;
                            if failures > 10 {
                                break;
                            }
                        }
                    }
                    // ps costs ~20 ms per run, so never run it more often than every 2 s.
                    let iv = Duration::from_millis(interval_ms.load(Ordering::Relaxed).max(2000));
                    while t0.elapsed() < iv && !s.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            });
        Self { latest, stop }
    }

    /// Copy of the most recent results; empty before the first successful run.
    pub fn latest(&self) -> HashMap<i32, PsInfo> {
        self.latest.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for PsHelper {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run_ps() -> Option<HashMap<i32, PsInfo>> {
    let mut child = Command::new("/bin/ps")
        .args(["-A", "-o", "pid=,time=,rss=,vsz=,state="])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = String::new();
    let mut stdout = child.stdout.take()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    // Output is ~60 KB for 1500 processes; read it all, then reap.
    let read_ok = std::thread::scope(|sc| {
        let h = sc.spawn(|| stdout.read_to_string(&mut out).is_ok());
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
        h.join().unwrap_or(false)
    });
    if !read_ok {
        return None;
    }
    Some(parse_ps(&out))
}

/// Parse `ps -o pid=,time=,rss=,vsz=,state=` output. RSS and VSZ are converted
/// from KiB to bytes; malformed lines are skipped and `cpu_pct` is left `None`.
pub fn parse_ps(out: &str) -> HashMap<i32, PsInfo> {
    let mut map = HashMap::new();
    for line in out.lines() {
        let mut it = line.split_whitespace();
        let (Some(pid), Some(time), Some(rss), Some(vsz)) =
            (it.next(), it.next(), it.next(), it.next())
        else {
            continue;
        };
        let Ok(pid) = pid.parse::<i32>() else {
            continue;
        };
        let Some(cpu_ns) = parse_cpu_time(time) else {
            continue;
        };
        let state = it.next().and_then(|s| s.chars().next()).unwrap_or('?');
        map.insert(
            pid,
            PsInfo {
                cpu_ns,
                cpu_pct: None,
                rss: rss.parse::<u64>().unwrap_or(0) * 1024,
                vsz: vsz.parse::<u64>().unwrap_or(0) * 1024,
                state,
            },
        );
    }
    map
}

/// Parse ps TIME: `[[dd-]hh:]mm:ss.cc`; minutes may exceed 59.
pub fn parse_cpu_time(s: &str) -> Option<u64> {
    let (days, rest) = match s.split_once('-') {
        Some((d, r)) => (d.parse::<u64>().ok()?, r),
        None => (0, s),
    };
    let parts: Vec<&str> = rest.split(':').collect();
    let secs: f64 = parts.last()?.parse().ok()?;
    let mut total = secs;
    let mut mult = 60.0;
    for p in parts.iter().rev().skip(1) {
        total += p.parse::<f64>().ok()? * mult;
        mult *= 60.0;
    }
    total += days as f64 * 86400.0;
    Some((total * 1e9) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_time_formats() {
        assert_eq!(parse_cpu_time("0:00.04"), Some(40_000_000));
        assert_eq!(parse_cpu_time("1281:34.55"), Some(76_894_550_000_000));
        assert_eq!(parse_cpu_time("1:02:03.00"), Some(3_723_000_000_000));
        assert_eq!(parse_cpu_time("2-01:00:00.00"), Some(176_400_000_000_000));
        assert_eq!(parse_cpu_time("x"), None);
    }

    #[test]
    fn parse_lines() {
        let m = parse_ps("    1  59:42.90  14496 435249856 Ss\n  411 1:00.00 10 20 R\ngarbage\n");
        assert_eq!(m[&1].rss, 14496 * 1024);
        assert_eq!(m[&411].state, 'R');
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn runs() {
        let m = run_ps().expect("ps runs");
        assert!(m.contains_key(&1));
    }
}
