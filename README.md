# kestrel

A resource monitor for macOS, written in Rust, with a desktop app (**Kestrel.app**) and a terminal UI (`kestrel`). It shows every running process and what each one is using (CPU, memory footprint, measured power, GPU, disk, network, wakeups, threads, open files), plus Apple Silicon power rails, temperatures, fans, frequencies, memory pressure and battery health.

No sudo needed. Running it with sudo adds the exact counters for processes owned by other users.

```
 kestrel  1 Overview  2 Processes  3 Network  4 Disk  5 Power & Sensors           Mac · up 7d 2h · 1.0s
╭ CPU 28.3% · load 12.18 9.53 8.96 · 82°C──────────────────────╮╭ Memory 28.9G / 36.0G (80%)───────────╮
│user 21.4%  sys 6.9%  P 3.31GHz  S 4.60GHz  P0  ▌··········  4%││██████████████████████████████████··  │
│                                            P1  ▌··········  4%││■ App 10.8G  ■ Wired 6.77G  ■ Compr…   │
│                                       ⢀    S12 ███████··· 59%││Pressure   ████████▎········ 52% normal│
│                                       ⢸⣴   S13 ███████▎·· 61%││Swap       ███████████▋····· 2.9G/4.0G │
╰──────────────────────────────────────────────────────────────╯╰──────────────────────────────────────╯
╭ Top Processes 1540 processes · 5060 threads · 3 running ───────────────────────────────────────────────╮
│   PID Name                  CPU%   Memory    Power  GPU%  Thr      Disk       Net Command              │
│  7173 hivebreakers         169.0    2.74G   4.13 W  29.8   96      0B/s         - ./target/debug/hive… │
│  5877 python3.12            99.9    9.27G   5.45 W     -   19      0B/s         - python /tmp/fea_me…  │
```

## Desktop app

![Kestrel desktop app](assets/screenshot.png)

- **Click to sort by what's using the most.** The summary cards along the top (CPU, Memory, Power, GPU, Network, Disk, Energy) sort the process list by that resource when clicked. Every column header sorts too; click again to reverse.
- **Heat bars** behind each number show at a glance which processes dominate a column.
- **List, Tree and By App views**, search (`⌘F`), "only my processes", and a column picker with every metric listed below.
- **Inspector panel** for the selected process: live CPU, memory, power and I/O graphs, every metric, threads, open files, network connections, CPU time by QoS class, and environment variables (hidden until you ask).
- **Quit, Force Quit, Suspend/Resume and any signal** from the inspector or the right-click menu, always with a confirmation. On a collapsed group you can quit an app and all of its helpers at once.
- **System page:** per-core CPU with clock speeds, memory composition and pressure, power by component, temperatures and fans, battery health, GPU, network interfaces, disks and volumes.

Build and install it into `~/Applications`:

```sh
scripts/make-app.sh --install
open ~/Applications/Kestrel.app
```

Or run it without bundling: `cargo run --release --bin kestrel-gui`.

## Features

**Every process, every resource.** Each process row can show:

| Area | Columns |
|---|---|
| CPU | CPU%, CPU time, time spent waiting for a core, share of time on performance cores, instructions per cycle, threads, context switches, syscalls, Mach messages, nice, priority |
| Memory | physical footprint (the number Activity Monitor shows), resident, peak, virtual, wired, Neural Engine footprint, page faults |
| Energy | measured power in watts from the kernel's per-process energy counters, total energy since launch, wakeups per second, whether the process is keeping the system or display awake |
| GPU | GPU busy %, total GPU time |
| Disk | read/write rates and lifetime totals, open file descriptors |
| Network | receive/send rates and totals per process |
| Other | user, parent, responsible app, state, Apple vs Intel (Rosetta), start time, full command line |

**Process table.** Seven column views (General, CPU, Memory, Energy, Disk, Network, GPU), a column picker, sorting on any column (keys or click the header), filtering (`name`, `user:root`, `pid:123`, `!exclude`), and three layouts:
- flat list
- process tree with collapsible branches (collapsed branches show subtree totals)
- app view, which groups helper processes under the app responsible for them, as Activity Monitor does (for example, every Chrome helper under Chrome)

**Process inspector** (press Enter): a summary of every metric with live graphs, a per-thread list with names, CPU and state, open files, network connections (TCP/UDP endpoints and state, Unix sockets), the working directory, CPU time by QoS class, and environment variables. Environment variables stay hidden until you press `E`, because they often contain secrets.

**Actions:** send any signal through a menu, terminate or force kill (always asks first), suspend and resume, renice, copy the command line or pid to the clipboard, and reveal the executable in Finder. On a collapsed tree branch or app group, signals go to every process in it, so you can quit an app and all its helpers in one step. Signals to `kernel_task` and `launchd` are refused.

**System views**
- **Overview:** CPU graph with per-core meters grouped by core type (E/P/S), memory composition (app, wired, compressed with ratio, cached, free), memory pressure, swap, paging and compressor activity, GPU, power, network, disk, and the top processes.
- **Network:** download and upload history, every interface with addresses, packet rates and errors, and processes ranked by traffic.
- **Disk:** read and write history, per-device throughput, IOPS and latency, volume usage, and processes ranked by I/O.
- **Power & Sensors:** CPU, GPU, ANE, DRAM, display and system power, DC input, CPU and GPU temperature history, fan speeds, per-cluster frequency and residency, per-core frequency, and battery charge, health, cycle count, voltage, current and adapter. Processes are ranked by power.

**Low overhead.** kestrel uses about 2% of one core at a 1 s interval on a machine with 1,500 processes. Collection runs on a background thread, so the UI never waits on it.

**Scripting:** `kestrel --json` prints one full snapshot as JSON. `kestrel --stream` writes NDJSON every interval.

## Install

Requires a Rust toolchain (1.85+). Built and tested on macOS 26 on Apple Silicon (M5 Max). Older releases back to macOS 12 and Intel Macs should work, minus power and temperature sensors on Intel, but are untested.

```sh
git clone https://github.com/AWSNygma/kestrel && cd kestrel
scripts/make-app.sh --install        # desktop app -> ~/Applications/Kestrel.app
cargo build --release                # terminal UI -> ./target/release/kestrel
# or: cargo install --git https://github.com/AWSNygma/kestrel   (installs both binaries)
```

## Terminal UI usage

```
kestrel [OPTIONS]

  -i, --interval <MS>   update interval in ms, 250-10000 [default: 1000]
  -t, --tab <TAB>       overview, processes, network, disk, power
  -V, --view <VIEW>     general, cpu, memory, energy, disk, network, gpu
  -s, --sort <COL>      cpu, memory, power, gpu, disk, net, pid, name, threads, time, wakeups
      --tree            start in tree view
      --apps            start with helpers grouped by app
      --flat            start in the flat list (overrides a saved view)
  -f, --filter <TEXT>   initial filter
      --mono            no colours (NO_COLOR is honoured too)
      --no-net-procs    don't run nettop for per-process network usage
      --no-sensors      don't read power/temperature sensors
      --json            print one snapshot as JSON and exit
      --stream          print NDJSON snapshots every interval
      --count <N>       with --stream, stop after N samples
      --no-config       don't load or save preferences
```

kestrel remembers your tab, column view, columns, sort, layout and interval in `~/.config/kestrel/config.json` (or `$XDG_CONFIG_HOME/kestrel/config.json`). Command-line flags take precedence over saved preferences.

### Keys

| Key | Action |
|---|---|
| `1`–`5`, `Tab` | switch tab |
| `/` | filter processes |
| `space` | pause |
| `[` `]` or `-` `+` | slower / faster updates |
| `↑↓` `j k` `PgUp PgDn` `g G` | move |
| `Enter` / double-click | inspect process |
| `t` / `a` | tree view / app view |
| `←` `→` `=` | collapse / expand |
| `v` `V` | next / previous column view |
| `<` `>` `r` | change sort column / reverse |
| `c m e i w p n` | sort by CPU, memory, power, disk, network, pid, name |
| `C` | choose columns |
| `H` `L` | scroll columns |
| `u` | only my processes |
| `I` | CPU% per core or as a share of the whole machine |
| `x` | signal menu |
| `Del` / `X`, `K` | terminate, force kill (with confirmation) |
| `z` | suspend / resume |
| `N` | renice |
| `y` `Y` | copy command / pid |
| `o` | reveal in Finder |
| `?` | help |
| `q` | quit |

## Where the numbers come from

kestrel calls macOS kernel and IOKit interfaces directly; it does not parse `top`.

| Data | Source |
|---|---|
| Process list, parent, user, start time, Rosetta flag | `sysctl(KERN_PROC_ALL)`, one call for all processes |
| CPU time, footprint, disk I/O, energy, wakeups, instructions, cycles, P-core time, runnable time | `proc_pid_rusage(RUSAGE_INFO_V6)` |
| Threads, faults, context switches, syscalls, Mach messages, virtual size | `proc_pidinfo(PROC_PIDTASKINFO)` |
| Open files, sockets, threads, cwd (inspector) | `proc_pidinfo` / `proc_pidfdinfo` |
| Command line, environment | `sysctl(KERN_PROCARGS2)` |
| App grouping | `responsibility_get_pid_responsible_for_pid` (the call Activity Monitor uses) |
| Per-process GPU time | `AppUsage` on each `AGXDeviceUserClient` in the IORegistry |
| Per-process network | `/usr/bin/nettop`, one sample per interval |
| System CPU per core | `host_processor_info` |
| Memory, pressure, swap | `host_statistics64`, `kern.memorystatus_*`, `vm.swapusage` |
| GPU utilisation and memory | `IOAccelerator` `PerformanceStatistics` |
| Disk throughput, IOPS, latency | `IOBlockStorageDriver` `Statistics` |
| Interfaces | `sysctl(NET_RT_IFLIST2)` (64-bit counters), `getifaddrs` |
| Power, temperatures, fans, frequencies | IOReport and SMC via the [macmon](https://github.com/vladkens/macmon) library |
| Battery | `AppleSmartBattery` |
| Sleep prevention | `IOPMCopyAssertionsByProcess` (the data behind `pmset -g assertions`) |

Without root, the kernel won't return counters for other users' processes (about 250 system daemons on a typical Mac). For those processes kestrel runs the setuid `/bin/ps` every 2 seconds to get CPU time and resident memory. The table marks these values with `~`. Run `sudo kestrel` to get exact values for every process.

## Design notes

- **Stability:** each sub-collector runs inside its own panic guard, so one failing source produces a warning without stopping the others. All FFI buffers are size-checked and parsed with bounds-checked readers. Counter resets and pid reuse are handled by keying on (pid, start time). Helper processes have hard timeouts and back off when they fail. The terminal is restored on panic.
- **Bounded memory:** history is kept in fixed-size ring buffers, and data for exited processes is pruned on every sample.
- **Tests:** unit tests cover parsers, table building (sorting, tree, cycles in the ppid graph, grouping, filters), signal targeting, config handling and formatting. A render test draws every screen and dialog against live data at several terminal sizes, down to 40x10.
- **Fuzzing and soak:** `scripts/pty_fuzz.py` drives the real binary in a pseudo-terminal with random keys, mouse events and resizes down to 20x5, and fails if it exits early. Over 7,000 events produced no crashes. `scripts/pty_smoke.py` measures CPU overhead and checks for a clean exit with no leftover helper processes. At four samples a second, memory levels off at about 39 MiB once the history buffers fill.

## Prior art

kestrel takes ideas from [btop](https://github.com/aristocratos/btop), [htop](https://github.com/htop-dev/htop), [bottom](https://github.com/ClementTsang/bottom), [macmon](https://github.com/vladkens/macmon), [mactop](https://github.com/metaspartan/mactop), and Activity Monitor.

## License

MIT
