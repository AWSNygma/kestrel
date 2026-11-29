//! Bounded time series for graphs.

use std::collections::{HashMap, VecDeque};

use crate::sys::Snapshot;

#[derive(Clone, Debug)]
pub struct Series {
    // f32 halves memory; graphs don't need more precision.
    data: VecDeque<f32>,
    cap: usize,
}

impl Series {
    pub fn new(cap: usize) -> Self {
        Self {
            data: VecDeque::with_capacity(cap.min(4096)),
            cap,
        }
    }
    pub fn push(&mut self, v: f64) {
        if self.data.len() == self.cap {
            self.data.pop_front();
        }
        self.data
            .push_back(if v.is_finite() { v as f32 } else { 0.0 });
    }
    pub fn last(&self) -> f64 {
        self.data.back().copied().unwrap_or(0.0) as f64
    }
    pub fn max(&self) -> f64 {
        self.data.iter().copied().fold(0.0f32, f32::max) as f64
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.data.len()
    }
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    /// The newest `n` values, oldest first.
    pub fn tail(&self, n: usize) -> impl Iterator<Item = f64> + '_ {
        let skip = self.data.len().saturating_sub(n);
        self.data.iter().skip(skip).map(|&v| v as f64)
    }
    pub fn avg(&self) -> f64 {
        if self.data.is_empty() {
            0.0
        } else {
            self.data.iter().map(|&v| v as f64).sum::<f64>() / self.data.len() as f64
        }
    }
}

pub const SYS_CAP: usize = 900;
const PROC_CAP: usize = 120;

pub struct SysHistory {
    pub cpu: Series,
    pub cpu_user: Series,
    pub cpu_sys: Series,
    pub cores: Vec<Series>,
    pub mem_used: Series,
    pub mem_compressed: Series,
    pub swap_used: Series,
    pub gpu: Series,
    pub net_rx: Series,
    pub net_tx: Series,
    pub disk_r: Series,
    pub disk_w: Series,
    pub power_cpu: Series,
    pub power_gpu: Series,
    pub power_ane: Series,
    pub power_ram: Series,
    pub power_sys: Series,
    pub temp_cpu: Series,
    pub temp_gpu: Series,
    pub battery: Series,
    pub load1: Series,
}

impl SysHistory {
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

pub struct ProcHist {
    pub start: u64,
    pub cpu: Series,
    pub mem: Series,
    pub power: Series,
    pub disk: Series,
    pub net: Series,
    pub gpu: Series,
    seen_seq: u64,
}

/// Short per-process history for every live process, so the detail view
/// has graphs immediately when opened.
pub struct ProcHistory {
    map: HashMap<i32, ProcHist>,
}

impl ProcHistory {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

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
