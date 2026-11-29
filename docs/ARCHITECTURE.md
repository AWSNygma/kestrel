# Architecture

This document explains how Kestrel is put together: the crate layout, the threads, how one sample flows from the kernel to the screen, and the decisions behind the less obvious parts.

## Crate layout

Kestrel is one Cargo package with a library and two binaries.

```
src/
├── lib.rs                 library root (crate `kestrel`)
├── sys/                   data collection: everything that talks to macOS
│   ├── mod.rs             Collector (one full sample) and CollectorHandle (background thread)
│   ├── types.rs           Snapshot and all data types; also the --json schema
│   ├── procs.rs           per-process counters: sysctl(KERN_PROC_ALL), proc_pid_rusage, proc_pidinfo
│   ├── psfill.rs          /bin/ps fallback for processes we aren't allowed to inspect
│   ├── system.rs          static machine info, per-core CPU ticks, VM statistics
│   ├── gpu.rs             IOAccelerator utilisation, per-process GPU time from AGX user clients
│   ├── net.rs             interface counters (NET_RT_IFLIST2) and the nettop helper
│   ├── disk.rs            IOBlockStorageDriver statistics, mounted volumes
│   ├── battery.rs         AppleSmartBattery
│   ├── assertions.rs      power assertions (which processes keep the Mac awake)
│   ├── sensors.rs         power, temperature, fan, frequency via the macmon crate
│   ├── detail.rs          on-demand deep inspection: threads, open files, sockets, env
│   ├── iokit.rs           safe IOKit registry iteration and CoreFoundation conversion
│   ├── ffi.rs             raw C declarations and struct offsets
│   └── util.rs            sysctl helpers, mach timebase, counter deltas
├── table.rs               process table model: columns, presets, sort, filter, tree, app groups
├── history.rs             bounded time series for graphs
├── actions.rs             signals, renice, clipboard, Finder
├── fmt.rs                 number formatting
│
├── main.rs                terminal UI binary `kestrel`: CLI, terminal setup, event loop
├── app.rs                 terminal UI state and key/mouse handling
├── config.rs              terminal UI saved preferences
├── ui/                    terminal UI rendering (ratatui)
│
└── bin/kestrel-gui/       desktop app binary `kestrel-gui` (egui/eframe), bundled as Kestrel.app
    ├── main.rs            window setup, collector forwarder thread
    ├── app.rs             app state, header, summary cards, status bar, confirmation dialog
    ├── procs.rs           sortable process table with heat bars and context menu
    ├── detail.rs          inspector side panel
    ├── system.rs          system dashboard page
    ├── widgets.rs         painted graphs, meters, cards
    └── theme.rs           colours
```

The rule is simple: anything that reads system state lives in `src/sys`, anything both front ends need lives in the library, and each front end only renders and handles input.

## Threads

| Thread | Lives in | What it does |
|---|---|---|
| UI | `main.rs` / `kestrel-gui/main.rs` | renders, handles input; never blocks on collection |
| `collector` | `sys::CollectorHandle` | calls `Collector::sample()` every interval and publishes a `Snapshot` |
| `sensors` | `sys::sensors` | owns the macmon `Sampler` (takes ~0.5 s to start), stores the latest reading |
| `nettop` | `sys::net` | runs `/usr/bin/nettop -L 1` once per interval, computes per-pid rates |
| `ps` | `sys::psfill` | only when not root: runs `/bin/ps` every ≥2 s for restricted processes |
| `tty-watchdog` | terminal UI only | exits if the terminal disappears (see "Hung-up terminals") |
| `forwarder` | desktop app only | moves snapshots from the collector into the UI's inbox and requests a repaint |

The helpers that are slow or can fail (sensors, nettop, ps) run on their own threads and leave their latest result in a `Mutex`. The collector reads whatever is newest, so a slow helper delays its own data, not the whole sample.

## One sample, end to end

1. The collector thread wakes up (it sleeps in 20 ms steps so pause, interval changes and "refresh now" take effect quickly).
2. `Collector::sample()` runs every sub-collector inside `guard()`, which catches panics and turns them into a warning plus a default value. One broken source can't take down the others.
3. `ProcCollector::sample()` makes one `sysctl(KERN_PROC_ALL)` call to list every process, then for each process calls `proc_pid_rusage(RUSAGE_INFO_V6)` and `proc_pidinfo(PROC_PIDTASKINFO)`. It computes rates by subtracting the previous sample's counters for the same pid **and start time**, so pid reuse never produces nonsense. Mach time units are converted to nanoseconds with `mach_timebase_info` (on Apple Silicon one unit is 41.67 ns, not 1 ns).
4. Results from the nettop, ps and GPU collectors are merged into the process list by pid.
5. The finished `Snapshot` is wrapped in an `Arc` and sent over a `sync_channel(2)` with `try_send`. If the UI is behind, that sample is dropped and the next one supersedes it. Blocking here could deadlock shutdown, which joins this thread while holding the receiver.
6. The UI pushes the snapshot into its histories, rebuilds table rows if anything changed, and redraws.

### What is refreshed less often

| Data | Cadence | Why |
|---|---|---|
| Executable path, argv, responsible app | first sight, then every ~15 samples per process | `KERN_PROCARGS2` copies up to 1 MiB; rarely changes (only on `exec`) |
| Open file descriptor count | every 3rd sample per process | one extra syscall per process |
| Battery, power assertions | every 5th sample | change slowly |
| Mounted volumes | every 5 s | `statfs` can stall on network mounts; uses `MNT_NOWAIT` |
| ps fallback | every max(interval, 2 s) | ~20 ms per run |

## Building the table

`table::build_rows` is pure: it takes a snapshot and `BuildParams` (mode, sort column, direction, filter, collapsed/expanded sets) and returns `Row`s. Both front ends call it, so sorting, filtering and grouping behave identically everywhere and are unit tested in one place.

- **Flat:** filter, then sort. Ties break on pid so rows don't jitter between samples.
- **Tree:** children are found through `ppid`. The walk is iterative with a visited set, so a cycle in the parent graph (it can happen briefly while processes exit) can't hang or duplicate rows. With a filter, matching processes keep their ancestors visible as dimmed context rows. A collapsed branch shows the totals for its whole subtree.
- **By App:** processes are grouped by their *responsible* pid (`responsibility_get_pid_responsible_for_pid`, the same private call Activity Monitor uses), so Chrome's helpers land under Chrome and command-line tools under Terminal.
- **Aggregation:** `Agg` holds every numeric metric as `Option<f64>`. Group totals add them up, except peak memory, which takes the maximum. A missing value stays missing (shown as `-`) rather than being treated as zero.

## Permissions and the ps fallback

Without root, macOS refuses `proc_pid_rusage` and `proc_pidinfo` for processes owned by other users, mostly system daemons running as `root` or `_something` (about 250 on a typical Mac). Kestrel still lists them from `KERN_PROC_ALL`, and gets their network traffic from nettop and GPU time from IOKit, both of which need no privileges. For CPU and memory it runs `/bin/ps`, which is setuid root, and derives CPU% from successive CPU-time readings. These values are marked `estimated` and shown with a `~` prefix. `ps` reports resident memory (RSS), not the physical footprint, so the two aren't directly comparable. `kernel_task` (pid 0) isn't reported by `ps` at all and shows no data unless Kestrel runs as root.

## Helper processes

- **nettop:** its continuous log mode (`-L 0`) uses more than a full CPU core on macOS 26, so Kestrel runs a single sample (`-L 1`, about 10 ms) once per interval and computes rates itself. Each run has a 5 s timeout. After more than 10 consecutive failures the helper stops and per-process network columns show `-`.
- **ps:** same pattern, 5 s timeout, stops after more than 10 consecutive failures.

Both use absolute paths (`/usr/bin/nettop`, `/bin/ps`), so they work when the app is started from Finder with a minimal `PATH`.

## Safety around FFI

- Struct layouts that the `libc` crate doesn't provide (`rusage_info_v6`, `proc_threadinfo`) are declared in `ffi.rs`, checked against the macOS 26 SDK. `RUSAGE_INFO_V6` falls back to V4 on kernels that reject it.
- Variable or awkward structures (`kinfo_proc`, socket and vnode fd info) are read into byte buffers and parsed with bounds-checked readers (`rd_u32`, `rd_cstr`, …) at offsets measured with `offsetof`. A short or malformed buffer yields zeros, never a read out of bounds.
- IOKit objects are wrapped in an `Entry` type that releases them on drop. CoreFoundation values are converted recursively into a plain Rust `Value` enum with a depth limit.
- Every `unsafe` block has a `SAFETY:` comment stating why it is sound.

## Shutdown and terminal handling (terminal UI)

- A panic hook restores the terminal before printing the panic.
- SIGTERM, SIGHUP, SIGINT and SIGQUIT set an atomic flag; the event loop sees it within 50 ms and exits cleanly.
- **Hung-up terminals:** if the terminal goes away without delivering SIGHUP, the tty reports readable forever and crossterm's event poll spins on zero-byte reads inside the library, using a full core. The `tty-watchdog` thread polls stdin for `POLLHUP` every 500 ms and exits the process when it sees it. The event loop also checks before every read.
- Dropping `CollectorHandle` stops and joins the collector thread, which in turn stops the helpers.

## Memory use

- System history: 900 samples per series (15 minutes at 1 s), stored as `f32`.
- Per-process history: 120 samples × 6 series for every live process, pruned as soon as a process exits.
- The terminal UI levels off around 40 MiB. The desktop app uses about 320 MB of physical footprint, most of it GPU buffers owned by the wgpu/Metal renderer. The OpenGL (`glow`) renderer cut that to about 260 MB in testing, but OpenGL is deprecated on macOS, so the app stays on Metal.

## Testing

| Test | What it covers |
|---|---|
| Unit tests in `table.rs` | sorting, tree nesting and collapse, ppid cycles, filter syntax, app grouping |
| Unit tests in `sys/*` | procargs parsing (including garbage input), nettop and ps line parsing, CPU-time formats, sampling this process, inspecting this process |
| `ui::tests::render_all_screens` | draws every terminal screen, view, inspector tab and dialog against live data at 160×48, 100×30, 60×16 and 40×10 |
| `kestrel-gui` `headless_frames` | runs the desktop UI with no window: every page, mode and inspector tab, scattered clicks, and checks that every summary card sorts its column highest first |
| `scripts/pty_fuzz.py` | random keys, mouse events and resizes against the real terminal binary in a pseudo-terminal |
| `scripts/pty_smoke.py` | CPU overhead, clean exit, no leftover helper processes |

Run `cargo test --release` for the automated suite. The pty scripts take a binary path, a duration and (for the fuzzer) a seed.
