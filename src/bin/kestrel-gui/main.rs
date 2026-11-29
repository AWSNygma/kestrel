//! Kestrel desktop app: the same data as the terminal UI, in a native window
//! with a sortable, clickable process table.

mod app;
mod detail;
mod procs;
mod system;
mod theme;
mod widgets;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kestrel::sys::{CollectorHandle, CollectorMsg, Options, Snapshot, SystemInfo};

/// Latest data handed from the collector to the UI thread.
#[derive(Default)]
pub struct Inbox {
    pub info: Option<SystemInfo>,
    pub snap: Option<Arc<Snapshot>>,
    pub error: Option<String>,
}

pub struct Controls {
    pub interval_ms: Arc<std::sync::atomic::AtomicU64>,
    pub paused: Arc<AtomicBool>,
    pub refresh_now: Arc<AtomicBool>,
}

fn main() -> eframe::Result {
    let handle = CollectorHandle::spawn(Options {
        interval_ms: 1000,
        per_process_net: true,
        sensors: true,
    });
    let controls = Controls {
        interval_ms: handle.interval_ms.clone(),
        paused: handle.paused.clone(),
        refresh_now: handle.refresh_now.clone(),
    };
    let inbox = Arc::new(Mutex::new(Inbox::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));

    // Forward snapshots into the inbox and wake the UI. Owns the collector so
    // it is shut down cleanly when the window closes.
    let forwarder = {
        let (inbox, stop, ctx_slot) = (inbox.clone(), stop.clone(), ctx_slot.clone());
        std::thread::Builder::new()
            .name("forwarder".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match handle.rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(msg) => {
                            if let Ok(mut ib) = inbox.lock() {
                                match msg {
                                    CollectorMsg::Info(i) => ib.info = Some(*i),
                                    CollectorMsg::Snapshot(s) => ib.snap = Some(s),
                                }
                            }
                            if let Some(ctx) = ctx_slot.lock().ok().and_then(|c| c.clone()) {
                                ctx.request_repaint();
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            if let Ok(mut ib) = inbox.lock() {
                                ib.error = Some("data collector stopped unexpectedly".into());
                            }
                            break;
                        }
                    }
                }
                drop(handle);
            })
            .expect("spawn forwarder")
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Kestrel")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Kestrel",
        options,
        Box::new(move |cc| {
            if let Ok(mut slot) = ctx_slot.lock() {
                *slot = Some(cc.egui_ctx.clone());
            }
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::GuiApp::new(inbox, controls)))
        }),
    );
    stop.store(true, Ordering::Relaxed);
    let _ = forwarder.join();
    result
}
