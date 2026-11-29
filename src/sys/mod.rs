//! Data collection. A dedicated thread samples everything on a fixed interval
//! and publishes immutable `Snapshot`s; the UI never blocks on collection.

pub mod assertions;
pub mod battery;
pub mod detail;
pub mod disk;
pub mod ffi;
pub mod gpu;
pub mod iokit;
pub mod net;
pub mod procs;
pub mod psfill;
pub mod sensors;
pub mod system;
pub mod types;
pub mod util;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

pub use types::*;

/// Collector settings, normally taken from the command line.
pub struct Options {
    /// Sampling interval, milliseconds (clamped to 100..=60000 by [`CollectorHandle::spawn`]).
    pub interval_ms: u64,
    /// Collect per-process network rates by running `nettop` from a background thread.
    pub per_process_net: bool,
    /// Start the background thread that reads power, temperature and frequency sensors.
    pub sensors: bool,
}

/// Owns all sub-collectors and their previous-sample state; call [`Collector::sample`]
/// repeatedly to get rates delta'd against the previous call.
pub struct Collector {
    /// Static machine information read once at construction.
    pub info: SystemInfo,
    cpu: system::CpuCollector,
    mem: system::MemCollector,
    procs: procs::ProcCollector,
    gpu: gpu::GpuCollector,
    net: net::NetCollector,
    disk: disk::DiskCollector,
    sensors: Option<sensors::SensorThread>,
    ps: Option<psfill::PsHelper>,
    seq: u64,
    last: Option<Instant>,
    last_self_cpu: u64,
    battery_tick: u64,
    battery: Option<Battery>,
    assertions: std::collections::HashMap<i32, Vec<assertions::Assertion>>,
}

impl Collector {
    /// Build all sub-collectors. May spawn background sensor, `nettop` and `ps`
    /// helpers; `interval` (milliseconds) is shared with them so they follow changes.
    pub fn new(opts: &Options, interval: Arc<AtomicU64>) -> Self {
        let info = system::system_info();
        Self {
            cpu: system::CpuCollector::new(&info),
            mem: system::MemCollector::new(&info),
            procs: procs::ProcCollector::new(),
            gpu: gpu::GpuCollector::new(),
            net: net::NetCollector::new(opts.per_process_net, interval.clone()),
            disk: disk::DiskCollector::new(),
            sensors: opts
                .sensors
                .then(|| sensors::SensorThread::spawn(interval.clone())),
            // Only needed when we can't read other users' processes directly.
            ps: (!info.is_root).then(|| psfill::PsHelper::spawn(interval)),
            info,
            seq: 0,
            last: None,
            last_self_cpu: util::self_cpu_ns(),
            battery_tick: 0,
            battery: None,
            assertions: Default::default(),
        }
    }

    /// Take one full sample. Every sub-collector is isolated so a failure in
    /// one never takes down the others.
    pub fn sample(&mut self) -> Snapshot {
        let t0 = Instant::now();
        let mut warnings = Vec::new();

        let cpu = guard("cpu", &mut warnings, || self.cpu.sample());
        let mem = guard("memory", &mut warnings, || self.mem.sample());
        let (gpu, gpu_pids) = guard("gpu", &mut warnings, || self.gpu.sample());
        let net = guard("network", &mut warnings, || self.net.sample());
        let net_pids = self.net.per_process();
        let disk = guard("disk", &mut warnings, || self.disk.sample());
        let ps_info = self.ps.as_ref().map(|p| p.latest()).unwrap_or_default();
        let (processes, totals) = guard("processes", &mut warnings, || {
            self.procs.sample(&net_pids, &gpu_pids, &ps_info)
        });

        // Battery and power assertions change slowly; read them every 5th sample.
        if self.battery_tick.is_multiple_of(5) {
            self.battery = guard("battery", &mut warnings, battery::sample);
            self.assertions = guard("power assertions", &mut warnings, assertions::by_pid);
        }
        let mut processes = processes;
        if !self.assertions.is_empty() {
            for p in &mut processes {
                if let Some(a) = self.assertions.get(&p.pid) {
                    p.assertions = a.clone();
                }
            }
        }
        self.battery_tick += 1;

        let mut sensors = self.sensors.as_ref().and_then(|s| s.latest());
        if let Some(err) = self.sensors.as_ref().and_then(|s| s.error()) {
            warnings.push(err);
        }
        let mut cpu = cpu;
        let mut gpu = gpu;
        if let Some(s) = &mut sensors {
            for (core, f) in cpu.cores.iter_mut().zip(s.core_freqs.iter()) {
                core.freq_mhz = Some(*f);
            }
            gpu.freq_mhz = Some(s.gpu_freq_mhz);
        }

        let now = Instant::now();
        let dt = self
            .last
            .map(|l| now.duration_since(l).as_secs_f64())
            .unwrap_or(0.0);
        let self_cpu = util::self_cpu_ns();
        let self_cpu_pct = if dt > 0.0 {
            (util::delta(self_cpu, self.last_self_cpu) as f64 / (dt * 1e9) * 100.0) as f32
        } else {
            0.0
        };
        self.last_self_cpu = self_cpu;
        self.last = Some(now);
        self.seq += 1;

        Snapshot {
            timestamp_ms: util::unix_now_ms(),
            interval_secs: dt,
            seq: self.seq,
            cpu,
            mem,
            gpu,
            sensors,
            net,
            disk,
            battery: self.battery.clone(),
            totals,
            processes,
            collect_ms: t0.elapsed().as_secs_f64() * 1000.0,
            self_cpu_pct,
            warnings,
        }
    }
}

/// Run a sub-collector, converting a panic into a warning and a default value.
fn guard<T: Default>(what: &str, warnings: &mut Vec<String>, f: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            warnings.push(format!("{what} collector failed this sample"));
            T::default()
        }
    }
}

/// Message sent from the collector thread to the UI.
pub enum CollectorMsg {
    /// Static system information, sent once before any snapshot.
    Info(Box<SystemInfo>),
    /// A new sample.
    Snapshot(Arc<Snapshot>),
}

/// Handle to the background sampling thread.
pub struct CollectorHandle {
    /// Receives [`CollectorMsg`]s; samples are dropped if this is not drained.
    pub rx: Receiver<CollectorMsg>,
    /// Sampling interval, milliseconds; can be changed while running.
    pub interval_ms: Arc<AtomicU64>,
    /// While true, the thread stops taking new samples.
    pub paused: Arc<AtomicBool>,
    /// Set to true to take the next sample immediately (even while paused); cleared by the thread.
    pub refresh_now: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CollectorHandle {
    /// Start the `collector` thread. It sends `Info`, then a snapshot about 250 ms
    /// later, then one per interval. Dropping the handle stops and joins the thread.
    pub fn spawn(opts: Options) -> Self {
        // Bounded so a stalled UI can't make snapshots pile up in memory.
        let (tx, rx): (SyncSender<CollectorMsg>, _) = mpsc::sync_channel(2);
        let interval_ms = Arc::new(AtomicU64::new(opts.interval_ms.clamp(100, 60_000)));
        let paused = Arc::new(AtomicBool::new(false));
        let refresh_now = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (iv, pz, rn, st) = (
            interval_ms.clone(),
            paused.clone(),
            refresh_now.clone(),
            stop.clone(),
        );
        let thread = std::thread::Builder::new()
            .name("collector".into())
            .spawn(move || {
                let mut c = Collector::new(&opts, iv.clone());
                if tx
                    .send(CollectorMsg::Info(Box::new(c.info.clone())))
                    .is_err()
                {
                    return;
                }
                // Prime deltas, then deliver the first real sample quickly.
                let _ = c.sample();
                std::thread::sleep(Duration::from_millis(250));
                loop {
                    if st.load(Ordering::Relaxed) {
                        break;
                    }
                    let snap = c.sample();
                    // Never block: if the UI is behind, drop this sample (the
                    // next one supersedes it). Blocking here could deadlock
                    // shutdown, which joins this thread while holding the receiver.
                    match tx.try_send(CollectorMsg::Snapshot(Arc::new(snap))) {
                        Ok(()) | Err(mpsc::TrySendError::Full(_)) => {}
                        Err(mpsc::TrySendError::Disconnected(_)) => break,
                    }
                    let start = Instant::now();
                    loop {
                        if st.load(Ordering::Relaxed) {
                            return;
                        }
                        if rn.swap(false, Ordering::Relaxed) {
                            break;
                        }
                        let iv = Duration::from_millis(iv.load(Ordering::Relaxed));
                        if start.elapsed() >= iv && !pz.load(Ordering::Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            })
            .expect("failed to spawn collector thread");
        Self {
            rx,
            interval_ms,
            paused,
            refresh_now,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for CollectorHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Joining lets sub-collectors clean up (e.g. kill the nettop helper).
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    use std::collections::HashMap;

    /// `cargo test --release bench_collectors -- --nocapture --ignored`
    #[test]
    #[ignore]
    fn bench_collectors() {
        let info = system::system_info();
        let mut cpu = system::CpuCollector::new(&info);
        let mut mem = system::MemCollector::new(&info);
        let mut procs = procs::ProcCollector::new();
        let mut gpu = gpu::GpuCollector::new();
        let mut net = net::NetCollector::new(false, Arc::new(AtomicU64::new(1000)));
        let mut disk = disk::DiskCollector::new();
        let e = HashMap::new();
        let ps = HashMap::new();
        for round in 0..3 {
            let t = Instant::now();
            cpu.sample();
            let a = t.elapsed();
            mem.sample();
            let b = t.elapsed();
            let (_, g) = gpu.sample();
            let c = t.elapsed();
            net.sample();
            let d = t.elapsed();
            disk.sample();
            let e2 = t.elapsed();
            procs.sample(&e, &g, &ps);
            let f = t.elapsed();
            let _ = battery::sample();
            let g2 = t.elapsed();
            println!(
                "round {round}: cpu {:?} mem {:?} gpu {:?} net {:?} disk {:?} procs {:?} battery {:?}",
                a,
                b - a,
                c - b,
                d - c,
                e2 - d,
                f - e2,
                g2 - f
            );
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}
