//! kestrel — a deep, low-overhead resource monitor for macOS.

use kestrel::{actions, fmt, history, sys, table};

mod app;
mod config;
mod ui;

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind,
};
use ratatui::crossterm::execute;

use app::{App, StartOptions, Tab};
use sys::{CollectorHandle, CollectorMsg, Options};
use table::{Col, Preset, ViewMode};

#[derive(Parser, Debug)]
#[command(
    name = "kestrel",
    version,
    about = "A deep, low-overhead resource monitor for macOS",
    long_about = "kestrel shows every running process and what it is using: CPU, memory footprint, \
                  measured power, GPU, disk and network I/O, wakeups, threads and open files, plus \
                  system-wide CPU, memory pressure, Apple Silicon power rails, temperatures, fans \
                  and battery health. No sudo required; run with sudo to see counters for other \
                  users' processes."
)]
struct Cli {
    /// Update interval in milliseconds (250-10000) [default: 1000].
    #[arg(short, long)]
    interval: Option<u64>,

    /// Start on this tab: overview, processes, network, disk, power.
    #[arg(short, long)]
    tab: Option<String>,

    /// Process column view: general, cpu, memory, energy, disk, network, gpu.
    #[arg(short = 'V', long)]
    view: Option<String>,

    /// Sort column, e.g. cpu, memory, power, pid, name, disk, net.
    #[arg(short, long)]
    sort: Option<String>,

    /// Start in tree view.
    #[arg(long, conflicts_with = "apps")]
    tree: bool,

    /// Start with helpers grouped under their app.
    #[arg(long)]
    apps: bool,

    /// Start in flat view (overrides a saved tree/app view).
    #[arg(long, conflicts_with_all = ["tree", "apps"])]
    flat: bool,

    /// Don't load or save preferences (~/.config/kestrel/config.json).
    #[arg(long)]
    no_config: bool,

    /// Initial process filter.
    #[arg(short, long, default_value = "")]
    filter: String,

    /// Disable colours (also honoured: NO_COLOR environment variable).
    #[arg(long)]
    mono: bool,

    /// Don't run nettop for per-process network usage.
    #[arg(long)]
    no_net_procs: bool,

    /// Don't read power/temperature sensors.
    #[arg(long)]
    no_sensors: bool,

    /// Print one snapshot as JSON and exit.
    #[arg(long)]
    json: bool,

    /// Stream snapshots as newline-delimited JSON every interval.
    #[arg(long, conflicts_with = "json")]
    stream: bool,

    /// With --stream, stop after this many samples.
    #[arg(long)]
    count: Option<u64>,
}

fn parse_sort(s: &str) -> Option<Col> {
    match s.to_ascii_lowercase().as_str() {
        "cpu" => Some(Col::Cpu),
        "mem" | "memory" => Some(Col::Mem),
        "power" | "energy" => Some(Col::Power),
        "gpu" => Some(Col::Gpu),
        "disk" | "io" => Some(Col::DiskRate),
        "net" | "network" => Some(Col::NetRate),
        "pid" => Some(Col::Pid),
        "name" => Some(Col::Name),
        "threads" => Some(Col::Threads),
        "time" => Some(Col::CpuTime),
        "wakeups" => Some(Col::Wakeups),
        other => Col::by_name(other),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if !cfg!(target_os = "macos") {
        bail!("kestrel only runs on macOS");
    }
    let cfg = if cli.no_config {
        config::Config::default()
    } else {
        config::load()
    };
    let interval = cli.interval.unwrap_or(cfg.interval_ms).clamp(250, 10_000);
    let opts = Options {
        interval_ms: interval,
        per_process_net: !cli.no_net_procs,
        sensors: !cli.no_sensors,
    };

    if cli.json || cli.stream {
        return run_json(opts, cli.stream, cli.count);
    }

    let tab = match &cli.tab {
        Some(t) => Tab::by_name(t).with_context(|| format!("unknown tab '{t}'"))?,
        None => cfg.tab,
    };
    // An explicit --view resets columns and sort to that view's defaults.
    let (preset, columns, saved_sort, saved_desc) = match &cli.view {
        Some(v) => {
            let p = Preset::by_name(v).with_context(|| format!("unknown view '{v}'"))?;
            (p, None, None, None)
        }
        None => (
            cfg.preset,
            Some(cfg.columns.clone()),
            cfg.sort,
            Some(cfg.desc),
        ),
    };
    let (sort, desc) = match &cli.sort {
        Some(s) => {
            let c = parse_sort(s).with_context(|| format!("unknown sort column '{s}'"))?;
            (Some(c), None)
        }
        None => (saved_sort, saved_desc),
    };
    let mode = if cli.tree {
        ViewMode::Tree
    } else if cli.apps {
        ViewMode::Apps
    } else if cli.flat {
        ViewMode::Flat
    } else {
        cfg.mode
    };
    let mono = cli.mono || std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let theme = if mono {
        ui::theme::Theme::mono()
    } else {
        ui::theme::Theme::dark()
    };
    let start = StartOptions {
        tab,
        preset,
        columns,
        sort,
        desc,
        mode,
        filter: cli.filter.clone(),
        theme,
        only_mine: cfg.only_mine,
        cpu_whole_machine: cfg.cpu_whole_machine,
    };
    run_tui(opts, start, !cli.no_config)
}

fn run_json(opts: Options, stream: bool, count: Option<u64>) -> Result<()> {
    let handle = CollectorHandle::spawn(opts);
    let mut n = 0u64;
    let stdout = std::io::stdout();
    loop {
        let msg = handle.rx.recv().context("collector stopped")?;
        let CollectorMsg::Snapshot(s) = msg else {
            continue;
        };
        // The first published snapshot already has deltas (the collector primes itself).
        // Wait one more for sensor data in one-shot mode.
        if !stream && s.sensors.is_none() && n < 2 {
            n += 1;
            continue;
        }
        let mut out = stdout.lock();
        if stream {
            serde_json::to_writer(&mut out, &*s)?;
            writeln!(out)?;
        } else {
            serde_json::to_writer_pretty(&mut out, &*s)?;
            writeln!(out)?;
            return Ok(());
        }
        out.flush()?;
        n += 1;
        if count.is_some_and(|c| n >= c) {
            return Ok(());
        }
    }
}

fn restore_terminal() {
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
}

fn run_tui(opts: Options, start: StartOptions, save_config: bool) -> Result<()> {
    let handle = CollectorHandle::spawn(opts);
    // Wait for static system info (fast) before starting the UI.
    let info = loop {
        match handle.rx.recv_timeout(Duration::from_secs(10)) {
            Ok(CollectorMsg::Info(i)) => break *i,
            Ok(_) => continue,
            Err(_) => bail!("collector failed to start"),
        }
    };

    // Restore the terminal on panic before printing the panic message.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        prev_hook(info);
    }));

    install_signal_handlers();
    // crossterm's event poll spins forever on a hung-up tty (EOF reads), so a
    // watchdog exits the process if the terminal disappears underneath us.
    let _ = std::thread::Builder::new()
        .name("tty-watchdog".into())
        .spawn(|| {
            loop {
                std::thread::sleep(Duration::from_millis(500));
                if tty_hung_up() {
                    std::process::exit(0);
                }
            }
        });
    let mut terminal = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    let mut app = App::new(handle, info, start);
    let result = event_loop(&mut terminal, &mut app);
    restore_terminal();
    if save_config && result.is_ok() {
        config::save(&app.to_config());
    }
    result
}

/// Set by SIGTERM/SIGHUP/SIGINT so we can exit cleanly and restore the terminal.
static TERMINATE: AtomicBool = AtomicBool::new(false);

extern "C" fn on_terminate(_: libc::c_int) {
    // Only an atomic store: async-signal-safe.
    TERMINATE.store(true, Ordering::Relaxed);
}

fn install_signal_handlers() {
    for sig in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT] {
        // SAFETY: installing a handler that only performs an atomic store.
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_terminate as *const () as usize;
            sa.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

/// True once the controlling terminal has gone away (window closed without
/// SIGHUP reaching us). Without this check, polling a hung-up tty returns
/// immediately and the event loop would spin a CPU core.
fn tty_hung_up() -> bool {
    // SAFETY: isatty has no preconditions.
    let fd = if unsafe { libc::isatty(libc::STDIN_FILENO) } == 1 {
        libc::STDIN_FILENO
    } else {
        libc::STDOUT_FILENO
    };
    let mut fds = [libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }];
    // SAFETY: one valid pollfd, zero timeout.
    let n = unsafe { libc::poll(fds.as_mut_ptr(), 1, 0) };
    n > 0 && fds[0].revents & (libc::POLLHUP | libc::POLLNVAL | libc::POLLERR) != 0
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    let mut needs_draw = true;
    let mut last_draw = Instant::now();
    loop {
        if tty_hung_up() {
            return Ok(());
        }
        // Drain all pending snapshots; keep only the newest for display.
        loop {
            match app.collector.rx.try_recv() {
                Ok(CollectorMsg::Snapshot(s)) => {
                    app.on_snapshot(s);
                    needs_draw = true;
                }
                Ok(CollectorMsg::Info(i)) => app.info = *i,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    bail!("data collector stopped unexpectedly")
                }
            }
        }
        // Status messages expire; redraw occasionally so they disappear.
        if app.status.is_some() && last_draw.elapsed() > Duration::from_millis(500) {
            needs_draw = true;
        }
        if needs_draw {
            terminal.draw(|f| ui::draw(f, app))?;
            needs_draw = false;
            last_draw = Instant::now();
        }
        if event::poll(Duration::from_millis(50))? {
            // Handle a burst of events before redrawing.
            loop {
                // A hung-up tty polls readable forever and crossterm's read
                // would spin on EOF, so check before every read.
                if tty_hung_up() {
                    return Ok(());
                }
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => app.on_key(k),
                    Event::Mouse(m) => app.on_mouse(m),
                    Event::Resize(_, _) => {}
                    _ => {}
                }
                needs_draw = true;
                if app.quit || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        if app.quit || TERMINATE.load(Ordering::Relaxed) {
            app.collector.paused.store(false, Ordering::Relaxed);
            return Ok(());
        }
    }
}
