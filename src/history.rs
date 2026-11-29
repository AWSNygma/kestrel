//! Bounded time series for graphs.

use std::collections::{HashMap, VecDeque};

use crate::sys::Snapshot;

/// Fixed-capacity ring of samples; pushing past capacity drops the oldest.
#[derive(Clone, Debug)]
pub struct Series {
    // f32 halves memory; graphs don't need more precision.
    data: VecDeque<f32>,
    cap: usize,
}

impl Series {
    /// Empty series holding at most `cap` values.
    pub fn new(cap: usize) -> Self {
        Self {
            data: VecDeque::with_capacity(cap.min(4096)),
            cap,
        }
    }
    /// Append a value, evicting the oldest when full. Non-finite values are stored as 0.
    pub fn push(&mut self, v: f64) {
        if self.data.len() == self.cap {
            self.data.pop_front();
        }
        self.data
            .push_back(if v.is_finite() { v as f32 } else { 0.0 });
    }
    /// Newest value, or 0 when empty.
    pub fn last(&self) -> f64 {
        self.data.back().copied().unwrap_or(0.0) as f64
    }
    /// Largest stored value, floored at 0 (so 0 when empty).
    pub fn max(&self) -> f64 {
        self.data.iter().copied().fold(0.0f32, f32::max) as f64
    }
    /// Number of samples stored (test helper).
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.data.len()
    }
    /// True if no values have been pushed.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    /// The newest `n` values, oldest first.
    pub fn tail(&self, n: usize) -> impl Iterator<Item = f64> + '_ {
        let skip = self.data.len().saturating_sub(n);
        self.data.iter().skip(skip).map(|&v| v as f64)
    }
    /// Mean of all stored values, or 0 when empty.
    pub fn avg(&self) -> f64 {
        if self.data.is_empty() {
            0.0
        } else {
            self.data.iter().map(|&v| v as f64).sum::<f64>() / self.data.len() as f64
        }
    }
}

/// Number of samples kept per system-wide series.
pub const SYS_CAP: usize = 900;
const PROC_CAP: usize = 120;

/// System-wide series, one value per snapshot, each capped at [`SYS_CAP`] samples.
pub struct SysHistory {
    /// Total CPU busy percent (0..100 across all cores).
    pub cpu: Series,
    /// User-mode CPU percent (0..100 across all cores).
    pub cpu_user: Series,
    /// Kernel-mode CPU percent (0..100 across all cores).
    pub cpu_sys: Series,
    /// Per-core busy percent (0..100); rebuilt empty if the core count changes.
    pub cores: Vec<Series>,
    /// Memory used (app + wired + compressed), bytes.
    pub mem_used: Series,
    /// Memory held by the compressor, bytes.
    pub mem_compressed: Series,
    /// Swap in use, bytes.
    pub swap_used: Series,
    /// GPU device utilisation, percent.
    pub gpu: Series,
    /// Total network receive rate, bytes/second.
    pub net_rx: Series,
    /// Total network transmit rate, bytes/second.
    pub net_tx: Series,
    /// Total disk read rate, bytes/second.
    pub disk_r: Series,
    /// Total disk write rate, bytes/second.
    pub disk_w: Series,
    /// CPU power, watts. Only pushed when sensor data is available.
    pub power_cpu: Series,
    /// GPU power, watts. Only pushed when sensor data is available.
    pub power_gpu: Series,
    /// Neural Engine power, watts. Only pushed when sensor data is available.
    pub power_ane: Series,
    /// DRAM power, watts. Only pushed when sensor data is available.
    pub power_ram: Series,
    /// Whole-system power, watts. Only pushed when sensor data is available.
    pub power_sys: Series,
    /// CPU temperature, °C (0 when the reading is missing). Only pushed when sensor data is available.
    pub temp_cpu: Series,
    /// GPU temperature, °C (0 when the reading is missing). Only pushed when sensor data is available.
    pub temp_gpu: Series,
    /// Battery charge, percent. Only pushed when a battery is present.
    pub battery: Series,
    /// One-minute load average.
    pub load1: Series,
}

impl SysHistory {
    /// Empty history with every series at [`SYS_CAP`] capacity.
    pub fn new() -> Self {
        let s = || Series::new(SYS_CAP);
        Self {
            cpu: s(),
            cpu_user: s(),
            cpu_sys: s(),
            cores: Vec::new(),
            mem_used: s(),
            mem_compressed: s(),
            swap_used: s(),
            gpu: s(),
            net_rx: s(),
            net_tx: s(),
            disk_r: s(),
            disk_w: s(),
            power_cpu: s(),
            power_gpu: s(),
            power_ane: s(),
            power_ram: s(),
            power_sys: s(),
            temp_cpu: s(),
            temp_gpu: s(),
            battery: s(),
            load1: s(),
        }
    }

    /// Append one value per series from a snapshot. Sensor and battery series
    /// are skipped when the snapshot lacks that data.
    pub fn push(&mut self, s: &Snapshot) {
        self.cpu.push(s.cpu.usage as f64);
        self.cpu_user.push(s.cpu.user as f64);
        self.cpu_sys.push(s.cpu.system as f64);
        if self.cores.len() != s.cpu.cores.len() {
            self.cores = (0..s.cpu.cores.len())
                .map(|_| Series::new(SYS_CAP))
                .collect();
        }
        for (h, c) in self.cores.iter_mut().zip(&s.cpu.cores) {
            h.push(c.usage as f64);
        }
        self.mem_used.push(s.mem.used as f64);
        self.mem_compressed.push(s.mem.compressed as f64);
        self.swap_used.push(s.mem.swap_used as f64);
        self.gpu.push(s.gpu.device_util as f64);
        self.net_rx.push(s.net.rx_rate);
        self.net_tx.push(s.net.tx_rate);
        self.disk_r.push(s.disk.read_rate);
        self.disk_w.push(s.disk.write_rate);
        self.load1.push(s.cpu.load_avg[0]);
        if let Some(se) = &s.sensors {
            self.power_cpu.push(se.cpu_power as f64);
            self.power_gpu.push(se.gpu_power as f64);
            self.power_ane.push(se.ane_power as f64);
            self.power_ram.push(se.ram_power as f64);
            self.power_sys.push(se.sys_power as f64);
            self.temp_cpu.push(se.cpu_temp.unwrap_or(0.0) as f64);
            self.temp_gpu.push(se.gpu_temp.unwrap_or(0.0) as f64);
        }
        if let Some(b) = &s.battery {
            self.battery.push(b.percent as f64);
        }
    }
}

/// Recent series for one process, capped at 120 samples each.
pub struct ProcHist {
    /// Process start time, unix seconds; distinguishes a reused pid.
    pub start: u64,
    /// CPU percent, where 100 = one full core (0 when unavailable).
    pub cpu: Series,
    /// Memory footprint, bytes (0 when unavailable).
    pub mem: Series,
    /// Power from the kernel's per-process energy counter, watts (0 when unavailable).
    pub power: Series,
    /// Disk read + write rate, bytes/second (0 when unavailable).
    pub disk: Series,
    /// Network receive + transmit rate, bytes/second (0 when unavailable).
    pub net: Series,
    /// Share of GPU time, percent capped at 100 (0 when unavailable).
    pub gpu: Series,
    seen_seq: u64,
}

/// Short per-process history for every live process, so the detail view
/// has graphs immediately when opened.
pub struct ProcHistory {
    map: HashMap<i32, ProcHist>,
}

impl ProcHistory {
    /// Empty history.
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    /// Record every process in the snapshot. Resets a pid's history if its start
    /// time changed, and drops entries for processes no longer present.
    pub fn push(&mut self, s: &Snapshot) {
        for p in &s.processes {
            let e = self
                .map
                .entry(p.pid)
                .or_insert_with(|| ProcHist::new(p.start_time));
            if e.start != p.start_time {
                *e = ProcHist::new(p.start_time);
            }
            e.cpu.push(p.cpu_pct.unwrap_or(0.0) as f64);
            e.mem.push(p.mem_footprint.unwrap_or(0) as f64);
            e.power.push(p.power_w.unwrap_or(0.0) as f64);
            e.disk.push(p.disk_rate().unwrap_or(0.0));
            e.net.push(p.net_rate().unwrap_or(0.0));
            e.gpu.push(p.gpu_pct.unwrap_or(0.0) as f64);
            e.seen_seq = s.seq;
        }
        let seq = s.seq;
        self.map.retain(|_, h| h.seen_seq == seq);
    }

    /// History for `pid`, or `None` if absent or the pid now belongs to a process
    /// with a different `start` time.
    pub fn get(&self, pid: i32, start: u64) -> Option<&ProcHist> {
        self.map.get(&pid).filter(|h| h.start == start)
    }
}

impl ProcHist {
    fn new(start: u64) -> Self {
        let s = || Series::new(PROC_CAP);
        Self {
            start,
            cpu: s(),
            mem: s(),
            power: s(),
            disk: s(),
            net: s(),
            gpu: s(),
            seen_seq: 0,
        }
    }
}

impl Default for SysHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for ProcHistory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_is_bounded() {
        let mut s = Series::new(3);
        for i in 0..10 {
            s.push(i as f64);
        }
        assert_eq!(s.len(), 3);
        assert_eq!(s.tail(10).collect::<Vec<_>>(), vec![7.0, 8.0, 9.0]);
        assert_eq!(s.max(), 9.0);
        s.push(f64::NAN);
        assert_eq!(s.last(), 0.0);
    }
}
