//! GPU utilisation from the IOAccelerator registry entry, and per-process GPU
//! time from the `AppUsage` property of each AGX user client.

use std::collections::HashMap;

use super::iokit;
use super::types::GpuStats;

/// Reads GPU utilisation and per-process GPU time from IOAccelerator.
pub struct GpuCollector {
    name: String,
}

impl GpuCollector {
    /// Look up the GPU model name once; empty if no IOAccelerator is found.
    pub fn new() -> Self {
        let name = iokit::services("IOAccelerator")
            .first()
            .and_then(|e| {
                e.property("model")
                    .and_then(|v| v.as_str().map(String::from))
                    .or_else(|| Some(e.name()))
            })
            .unwrap_or_default();
        Self { name }
    }

    /// Returns overall stats and accumulated GPU nanoseconds per pid.
    pub fn sample(&mut self) -> (GpuStats, HashMap<i32, u64>) {
        let mut stats = GpuStats {
            name: self.name.clone(),
            ..Default::default()
        };
        let mut per_pid: HashMap<i32, u64> = HashMap::new();
        for acc in iokit::services("IOAccelerator") {
            if let Some(ps) = acc.property("PerformanceStatistics") {
                let get = |k: &str| ps.get(k).and_then(|v| v.as_f64());
                stats.device_util = stats
                    .device_util
                    .max(get("Device Utilization %").unwrap_or(0.0) as f32);
                stats.renderer_util = stats
                    .renderer_util
                    .max(get("Renderer Utilization %").unwrap_or(0.0) as f32);
                stats.tiler_util = stats
                    .tiler_util
                    .max(get("Tiler Utilization %").unwrap_or(0.0) as f32);
                stats.mem_in_use += get("In use system memory").unwrap_or(0.0) as u64;
                stats.mem_alloc += get("Alloc system memory").unwrap_or(0.0) as u64;
            }
            for client in acc.children() {
                let Some(creator) = client.property("IOUserClientCreator") else {
                    continue;
                };
                let Some(pid) = creator.as_str().and_then(parse_creator_pid) else {
                    continue;
                };
                let Some(usage) = client.property("AppUsage") else {
                    continue;
                };
                let total: u64 = usage
                    .as_array()
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|u| u.get("accumulatedGPUTime").and_then(|v| v.as_u64()))
                    .sum();
                *per_pid.entry(pid).or_default() += total;
            }
        }
        (stats, per_pid)
    }
}

/// Parse `"pid 411, WindowServer"` -> 411.
fn parse_creator_pid(s: &str) -> Option<i32> {
    let rest = s.strip_prefix("pid ")?;
    let end = rest.find(',').unwrap_or(rest.len());
    rest[..end].trim().parse().ok()
}

impl Default for GpuCollector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn creator() {
        assert_eq!(super::parse_creator_pid("pid 411, WindowServer"), Some(411));
        assert_eq!(super::parse_creator_pid("pid 7"), Some(7));
        assert_eq!(super::parse_creator_pid("garbage"), None);
    }
}
