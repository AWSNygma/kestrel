//! # kestrel
//!
//! Data collection and the process-table model behind the Kestrel resource
//! monitor for macOS. Two front ends use this library:
//!
//! - `kestrel` — the terminal UI (`src/main.rs`, `src/app.rs`, `src/ui/`)
//! - `kestrel-gui` — the desktop app bundled as `Kestrel.app`
//!   (`src/bin/kestrel-gui/`)
//!
//! ## Modules
//!
//! - [`sys`] samples the machine: processes, CPU, memory, GPU, network, disk,
//!   battery, power assertions and Apple Silicon sensors. It produces one
//!   immutable [`sys::Snapshot`] per interval on a background thread.
//! - [`table`] turns a snapshot into display rows: columns, sorting, filtering,
//!   tree and app-grouped views, and aggregation for collapsed groups.
//! - [`history`] keeps bounded time series for graphs.
//! - [`actions`] sends signals, renices, and talks to the clipboard and Finder.
//! - [`fmt`] formats bytes, rates, watts and durations for display.
//!
//! ## Minimal example
//!
//! ```no_run
//! use kestrel::sys::{CollectorHandle, CollectorMsg, Options};
//!
//! let handle = CollectorHandle::spawn(Options {
//!     interval_ms: 1000,
//!     per_process_net: true,
//!     sensors: true,
//! });
//! while let Ok(msg) = handle.rx.recv() {
//!     if let CollectorMsg::Snapshot(snap) = msg {
//!         let top = snap
//!             .processes
//!             .iter()
//!             .max_by(|a, b| a.power_w.partial_cmp(&b.power_w).unwrap_or(std::cmp::Ordering::Equal));
//!         if let Some(p) = top {
//!             println!("{} is using the most power: {:?} W", p.name, p.power_w);
//!         }
//!         break;
//!     }
//! }
//! ```
//!
//! See `docs/ARCHITECTURE.md` for threading and design, and `docs/METRICS.md`
//! for what every number means and where it comes from.

#![warn(missing_docs)]

pub mod actions;
pub mod fmt;
pub mod history;
pub mod sys;
pub mod table;
