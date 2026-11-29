//! Apple Silicon power, temperature, fan and frequency sensors, read through
//! the `macmon` library (IOReport + SMC, no root needed). Runs on its own
//! thread because sampler initialisation takes ~0.5 s.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::types::{Fan, Sensors, TierFreq};

/// Background `sensors` thread that samples macmon once per interval and keeps
/// the latest reading. Stops when dropped.
pub struct SensorThread {
    latest: Arc<Mutex<Option<Sensors>>>,
    error: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
}

impl SensorThread {
    /// Start the thread. `interval_ms` is read each loop (clamped to 100..=60000 ms);
    /// a panic inside macmon is caught and reported through [`error`](Self::error).
    pub fn spawn(interval_ms: Arc<AtomicU64>) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let error = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, e, s) = (latest.clone(), error.clone(), stop.clone());
        let _ = std::thread::Builder::new()
            .name("sensors".into())
            .spawn(move || {
                // macmon can panic on unexpected hardware; contain it.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(&l, &e, &s, &interval_ms)
                }));
                if result.is_err()
                    && let Ok(mut e) = e.lock()
                {
                    *e = Some("sensor sampler crashed; power/temperature data disabled".into());
                }
            });
        Self {
            latest,
            error,
            stop,
        }
    }

    /// Most recent reading, or `None` before the first sample or if sensors are unavailable.
    pub fn latest(&self) -> Option<Sensors> {
        self.latest.lock().ok().and_then(|g| g.clone())
    }

    /// Why sensor data stopped or never started, if it did.
    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|g| g.clone())
    }
}

impl Drop for SensorThread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run(
    latest: &Mutex<Option<Sensors>>,
    error: &Mutex<Option<String>>,
    stop: &AtomicBool,
    interval_ms: &AtomicU64,
) {
    let mut sampler = match macmon::Sampler::new() {
        Ok(s) => s,
        Err(err) => {
            if let Ok(mut e) = error.lock() {
                *e = Some(format!("power/temperature sensors unavailable: {err}"));
            }
            return;
        }
    };
    let _ = sampler.get_metrics_now();
    let mut consecutive_errors = 0;
    while !stop.load(Ordering::Relaxed) {
        let iv = interval_ms.load(Ordering::Relaxed).clamp(100, 60_000);
        let t0 = Instant::now();
        // Sleep in small steps so shutdown and interval changes are prompt.
        while t0.elapsed() < Duration::from_millis(iv) && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
        match sampler.get_metrics_now() {
            Ok(m) => {
                consecutive_errors = 0;
                let s = convert(&m);
                if let Ok(mut l) = latest.lock() {
                    *l = Some(s);
                }
            }
            Err(err) => {
                consecutive_errors += 1;
                if consecutive_errors > 10 {
                    if let Ok(mut e) = error.lock() {
                        *e = Some(format!("sensor sampling failed: {err}"));
                    }
                    return;
                }
            }
        }
    }
}

fn convert(m: &macmon::Metrics) -> Sensors {
    Sensors {
        cpu_power: m.cpu_power,
        gpu_power: m.gpu_power,
        ane_power: m.ane_power,
        ram_power: m.ram_power,
        chip_power: m.chip_power,
        sys_power: m.sys_power,
        display_power: m.display_power,
        dc_in_power: m.dc_in_power,
        cpu_temp: m.temp.cpu_temp_avg.filter(|t| *t > 0.0),
        gpu_temp: m.temp.gpu_temp_avg.filter(|t| *t > 0.0),
        fans: m
            .fans
            .iter()
            .map(|f| Fan {
                name: f.name.clone(),
                rpm: f.rpm,
                max_rpm: f.max_rpm,
            })
            .collect(),
        tiers: m
            .cpu_tiers
            .iter()
            .map(|t| TierFreq {
                label: t.label.clone(),
                freq_mhz: t.freq_mhz,
                active_pct: t.active_ratio * 100.0,
            })
            .collect(),
        gpu_freq_mhz: m.gpu_freq_mhz,
        gpu_active_pct: m.gpu_active_ratio * 100.0,
        core_freqs: m
            .cpu_tiers
            .iter()
            .flat_map(|t| t.cores.iter().map(|c| c.freq_mhz))
            .collect(),
    }
}
