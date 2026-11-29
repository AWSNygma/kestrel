//! Disk throughput from IOBlockStorageDriver statistics, and mounted volumes
//! from `getmntinfo`.

use std::collections::HashMap;
use std::ffi::CStr;
use std::time::Instant;

use super::iokit;
use super::types::{DiskDevice, DiskStats, Volume};
use super::util::delta;

#[derive(Clone, Copy, Default)]
struct DiskCounters {
    rb: u64,
    wb: u64,
    rops: u64,
    wops: u64,
    rtime: u64,
    wtime: u64,
}

/// Per-device disk throughput, delta'd against the previous sample, plus mounted volumes.
pub struct DiskCollector {
    prev: HashMap<String, DiskCounters>,
    last: Option<Instant>,
    volumes_cache: Vec<Volume>,
    volumes_at: Option<Instant>,
}

impl DiskCollector {
    /// Collector with no previous sample; the first [`sample`](Self::sample) reports zero rates.
    pub fn new() -> Self {
        Self {
            prev: HashMap::new(),
            last: None,
            volumes_cache: Vec::new(),
            volumes_at: None,
        }
    }

    /// Read per-device byte/op counters and return rates in bytes/second and ops/second
    /// since the previous call. Volume list is refreshed at most every 5 seconds.
    pub fn sample(&mut self) -> DiskStats {
        let now = Instant::now();
        let dt = self
            .last
            .map(|l| now.duration_since(l).as_secs_f64())
            .unwrap_or(0.0);
        let mut stats = DiskStats::default();
        let mut next = HashMap::new();

        for drv in iokit::services("IOBlockStorageDriver") {
            let Some(st) = drv.property("Statistics") else {
                continue;
            };
            let g = |k: &str| st.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
            let c = DiskCounters {
                rb: g("Bytes (Read)"),
                wb: g("Bytes (Write)"),
                rops: g("Operations (Read)"),
                wops: g("Operations (Write)"),
                rtime: g("Total Time (Read)"),
                wtime: g("Total Time (Write)"),
            };
            let errors = g("Errors (Read)") + g("Errors (Write)");
            let (name, model) = drv
                .children()
                .into_iter()
                .find_map(|m| {
                    let bsd = m.property("BSD Name")?.as_str()?.to_string();
                    Some((bsd, m.name()))
                })
                .unwrap_or_else(|| (drv.name(), String::new()));
            if c.rb == 0 && c.wb == 0 {
                continue;
            }
            let mut d = DiskDevice {
                name: name.clone(),
                model: model.trim_end_matches(" Media").to_string(),
                read_total: c.rb,
                write_total: c.wb,
                errors,
                ..Default::default()
            };
            if let Some(p) = self.prev.get(&name).filter(|_| dt > 0.0) {
                d.read_rate = delta(c.rb, p.rb) as f64 / dt;
                d.write_rate = delta(c.wb, p.wb) as f64 / dt;
                let rops = delta(c.rops, p.rops);
                let wops = delta(c.wops, p.wops);
                d.read_iops = rops as f64 / dt;
                d.write_iops = wops as f64 / dt;
                if rops > 0 {
                    d.read_latency_ms = delta(c.rtime, p.rtime) as f64 / rops as f64 / 1e6;
                }
                if wops > 0 {
                    d.write_latency_ms = delta(c.wtime, p.wtime) as f64 / wops as f64 / 1e6;
                }
            }
            stats.read_rate += d.read_rate;
            stats.write_rate += d.write_rate;
            next.insert(name, c);
            stats.devices.push(d);
        }
        stats.devices.sort_by(|a, b| a.name.cmp(&b.name));
        self.prev = next;
        self.last = Some(now);

        // Volumes change rarely and statfs can stall on network mounts, so
        // refresh every 5 seconds using MNT_NOWAIT (cached values).
        if self
            .volumes_at
            .is_none_or(|t| now.duration_since(t).as_secs() >= 5)
        {
            self.volumes_cache = volumes();
            self.volumes_at = Some(now);
        }
        stats.volumes = self.volumes_cache.clone();
        stats
    }
}

fn volumes() -> Vec<Volume> {
    let mut mnt: *mut libc::statfs = std::ptr::null_mut();
    // SAFETY: getmntinfo returns a pointer into a static, library-owned buffer.
    let n = unsafe { libc::getmntinfo(&mut mnt, libc::MNT_NOWAIT) };
    if n <= 0 || mnt.is_null() {
        return Vec::new();
    }
    // SAFETY: n entries are valid.
    let entries = unsafe { std::slice::from_raw_parts(mnt, n as usize) };
    let mut out = Vec::new();
    for s in entries {
        // SAFETY: fixed-size NUL-terminated arrays.
        let mount = unsafe { CStr::from_ptr(s.f_mntonname.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let device = unsafe { CStr::from_ptr(s.f_mntfromname.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: as above, a fixed-size NUL-terminated array in a valid statfs.
        let fs_type = unsafe { CStr::from_ptr(s.f_fstypename.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let flags = s.f_flags as i32;
        let dont_browse = flags & libc::MNT_DONTBROWSE != 0;
        if matches!(fs_type.as_str(), "devfs" | "autofs" | "nullfs") {
            continue;
        }
        if dont_browse && mount != "/" && !mount.starts_with("/System/Volumes/Data") {
            continue;
        }
        let bs = s.f_bsize as u64;
        let total = s.f_blocks * bs;
        if total == 0 {
            continue;
        }
        out.push(Volume {
            mount: mount.clone(),
            device,
            fs_type,
            total,
            free: s.f_bfree * bs,
            available: s.f_bavail * bs,
            read_only: flags & libc::MNT_RDONLY != 0,
            removable_hint: mount.starts_with("/Volumes/"),
        });
    }
    out
}

impl Default for DiskCollector {
    fn default() -> Self {
        Self::new()
    }
}
