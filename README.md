# Kestrel

A resource monitor for macOS, written in Rust. It shows every running process and what each one is using: CPU, memory, **measured power in watts**, GPU, disk, network, wakeups, threads and open files. It also shows Apple Silicon power by component, temperatures, fans, clock speeds, memory pressure and battery health.

It comes as a **desktop app** (`Kestrel.app`) and a **terminal UI** (`kestrel`). Both use the same data collection. No administrator rights are needed; with `sudo`, the terminal UI also shows exact counters for other users' processes.

![Kestrel desktop app](assets/screenshot.png)

**Contents:** [Quick start](#quick-start) · [Desktop app](#desktop-app) · [Terminal UI](#terminal-ui) · [What it measures](#what-it-measures) · [Compared with built-in tools](#compared-with-built-in-tools) · [Limitations](#limitations) · [FAQ](#faq) · [Documentation](#documentation) · [Development](#development)

## Quick start

Requires macOS and Rust 1.95+ (`curl https://sh.rustup.rs -sSf | sh`). Built and tested on macOS 26 on an Apple M5 Max. macOS 12+ and Intel Macs should work, minus the power and temperature sensors on Intel, but are untested.

```sh
git clone https://github.com/AWSNygma/kestrel && cd kestrel

# Desktop app -> ~/Applications/Kestrel.app
scripts/make-app.sh --install
open ~/Applications/Kestrel.app

# Terminal UI
cargo build --release
./target/release/kestrel            # or: sudo ./target/release/kestrel
```

`cargo install --git https://github.com/AWSNygma/kestrel` installs both binaries (`kestrel` and `kestrel-gui`) into `~/.cargo/bin`, without the app bundle.

## Desktop app

- **Click to sort by what's using the most.** The cards along the top (CPU, Memory, Power, GPU, Network, Disk, Battery · Energy) show live totals with a sparkline. Clicking one sorts the process list by that resource, highest first. Every column header sorts too; click again to reverse.
- **Heat bars** behind each number show which processes dominate a column.
- **List, Tree and By App views.** Tree nests processes under their parents. By App groups helper processes under the app responsible for them, as Activity Monitor does (every Chrome helper under Chrome). Collapsed groups show totals for everything inside.
- **Search** (`⌘F`): plain text matches name or command line; `user:root`, `pid:123` (that pid and its direct children) and `!text` (exclude) narrow it further. Terms combine.
- **Columns menu** with every metric, each with a one-line explanation.
- **Inspector** (click a row): live CPU, memory, power and I/O graphs, every metric, parent and responsible app, threads, open files, network connections, CPU time by QoS class, and environment variables (hidden until you click, since they often hold secrets).
- **Actions**, from the inspector or the right-click menu: Quit (SIGTERM), Force Quit (SIGKILL), Suspend/Resume, any other signal, copy command line or PID, reveal in Finder. Every signal asks for confirmation first. On a collapsed group you can quit an app and all its helpers at once. Kestrel refuses to signal `kernel_task` and `launchd`.
- **Keyboard:** `⌘F` search, `↑` `↓` move the selection, `Delete` or `⌘⌫` quit the selected process (with confirmation), `Esc` clears the selection, then the search.
- **System page:** per-core load and clock speed, memory composition and pressure, power by component, temperatures and fans, battery health, GPU, network interfaces, disks and volumes.
- **Update interval and pause** in the top-right corner.

The desktop app runs without administrator rights. Processes owned by other users show `~` estimates (see [Limitations](#limitations)).

## Terminal UI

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

Five tabs: **Overview**, **Processes**, **Network**, **Disk**, and **Power & Sensors**. The process table has seven column views (General, CPU, Memory, Energy, Disk, Network, GPU), the same flat/tree/app layouts and filter syntax as the desktop app, an inspector (`Enter`), and the same actions plus renice. Mouse clicks select rows, sort columns and switch tabs.

### Options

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

The terminal UI saves your tab, column view, columns, sort, layout and interval to `~/.config/kestrel/config.json` (or `$XDG_CONFIG_HOME/kestrel/config.json`) on quit. Command-line flags override saved preferences. Delete the file to reset.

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
| `f` | show only the selected pid and its children |
| `x` | signal menu |
| `Del` / `X`, `K` | terminate, force kill (with confirmation) |
| `z` | suspend / resume |
| `N` | renice |
| `y` `Y` | copy command / pid |
| `o` | reveal in Finder |
| `?` | help |
| `q` | quit |

Inside the inspector: `Tab` or `1`–`5` switch sections, `E` reveals environment variables, `R` refreshes, `Esc` closes.

### Scripting

```sh
kestrel --json | jq '.processes | sort_by(-.power_w) | .[:5] | map({name, power_w})'
kestrel --stream --interval 5000 > samples.ndjson     # one JSON object per line
```

The schema is the `Snapshot` type in [`src/sys/types.rs`](src/sys/types.rs); every field is documented there and in [docs/METRICS.md](docs/METRICS.md).

## What it measures

**Per process:**

| Area | Metrics |
|---|---|
| CPU | CPU%, CPU time, time waiting for a free core, share of time on performance cores, instructions per cycle, threads, context switches, system calls, Mach messages, nice, priority, state |
| Memory | physical footprint (the number Activity Monitor shows), resident, peak, virtual, wired, Neural Engine memory, page faults |
| Energy | measured power in watts, energy since launch, wakeups per second, whether it is keeping the system or display awake and why |
| GPU | GPU busy %, GPU time |
| Disk | read and write rates and totals, open file descriptors |
| Network | receive and send rates and totals |
| Identity | user, parent, responsible app, Apple or Intel (Rosetta), start time, executable, command line, working folder |

**System:** CPU per core with core type and clock speed, load average; memory used/app/wired/compressed (with compression ratio)/cached/free, pressure, swap, paging and compressor activity; GPU utilisation and memory; power for CPU, GPU, Neural Engine, DRAM, display, whole system and charger input; CPU and GPU temperature; fan speeds; cluster frequency and residency; battery charge, health, cycles, capacity, voltage, current and adapter; network interfaces with addresses, packet rates and errors; disk throughput, IOPS and latency; volume usage.

Kestrel reads these straight from macOS kernel and IOKit interfaces rather than parsing `top`. [docs/METRICS.md](docs/METRICS.md) explains each one, its source, and how to interpret it.

**Overhead:** about 2% of one core at a 1 s interval with 1,500 processes. The terminal UI uses about 40 MB of memory, the desktop app about 320 MB (mostly GPU buffers for drawing the window).

## Compared with built-in tools

| | Activity Monitor | `top` / `ps` | Kestrel |
|---|---|---|---|
| CPU, memory, energy, disk, network for a process in one view | separate tabs | CPU and memory only | yes |
| Power per process | unitless "Energy Impact" score | no | measured watts and energy |
| GPU per process | % GPU column (Energy tab) | no | % and GPU time |
| What keeps the Mac awake, and why | yes/no "Preventing Sleep" column | `pmset -g assertions` | column + reason |
| Temperatures, fans, power by component | no | `sudo powermetrics` | yes, without sudo |
| CPU wait, perf-core share, IPC, QoS | no | no | yes |
| Quit an app and all its helpers at once | no | no | yes |
| Exact numbers for system processes without sudo | yes (privileged) | `top` yes (setuid) | estimates (`~`) |
| Sample Process / spindump | yes | `sample` | no |

## Limitations

- **Other users' processes.** Without root, macOS doesn't give Kestrel detailed counters for processes owned by other users (about 250 system daemons). Kestrel still lists them and shows their network and GPU use, and fills in CPU and resident memory from `/bin/ps` every 2 seconds, marked `~`. Footprint, power and disk I/O for those processes stay blank. `kernel_task` shows nothing without root. `sudo kestrel` in Terminal fixes all of this.
- **Undocumented interfaces.** Power, temperature, fan and frequency data come from IOReport and the SMC (via [macmon](https://github.com/vladkens/macmon)), per-process GPU time from the IORegistry, and app grouping from a private libSystem call. A macOS update could break any of these. Kestrel shows a warning and keeps working without the affected data.
- **Per-process network** comes from `/usr/bin/nettop`, run once per interval. If nettop is missing or keeps failing, network columns show `-`.
- **Tested hardware:** one Apple M5 Max running macOS 26. Reports from other Macs are welcome.
- **Unsigned app.** `make-app.sh` ad-hoc signs the bundle, which is fine for an app you build yourself. To share the app with other Macs, sign it with a Developer ID and notarize it.

## FAQ

**Why don't the processes add up to "Memory Used"?**
They measure different things. Wired memory (kernel, drivers, GPU) belongs to no process. A process's footprint counts its compressed memory at full size, while "Compressed" counts only the RAM the compressed data occupies. Footprint also includes swapped-out pages, and shared memory is charged unevenly. Watch **Memory Pressure**, not Used, to judge whether the Mac needs more RAM. See [docs/METRICS.md](docs/METRICS.md#why-the-processes-dont-add-up-to-memory-used) for a worked example.

**Why can CPU% go above 100%?**
100% means one full core. A process using four cores shows 400%. The system CPU card and panel show the whole machine as 0–100%. In the terminal UI, `I` switches per-process CPU to whole-machine percentages.

**Is the Power column accurate?**
It comes from the kernel's own per-process energy accounting (`ri_energy_nj`), not from a formula Kestrel makes up, so it tracks real hardware energy counters. It mainly reflects the CPU energy the kernel attributes to the process; display, storage and radio power aren't split per process. Treat it as very good for comparing processes, and use the Power card for the whole machine's draw.

**What do the `~` values mean?**
Estimates for processes Kestrel isn't allowed to inspect directly: CPU% derived from `ps` CPU time, and resident memory (RSS) instead of footprint. See Limitations.

**Does it send data anywhere?**
No. Kestrel makes no network connections. The only programs it runs are `/usr/bin/nettop`, `/bin/ps`, `/usr/bin/pbcopy` (copy) and `/usr/bin/open` (reveal in Finder).

**The terminal UI looks garbled.**
Use a terminal with Unicode and 256-colour support (Terminal, iTerm2, Ghostty, WezTerm, Kitty), at least 60×16. Use `--mono` for no colours.

**How do I uninstall it?**
Delete `~/Applications/Kestrel.app`, run `cargo uninstall kestrel` if you used `cargo install`, and delete `~/.config/kestrel`.

## Documentation

| Document | Contents |
|---|---|
| [docs/METRICS.md](docs/METRICS.md) | every metric: meaning, units, source, caveats |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | crate layout, threads, data flow, permission handling, FFI safety, testing |
| [CONTRIBUTING.md](CONTRIBUTING.md) | building, checks, conventions, adding a metric, releasing |
| [CHANGELOG.md](CHANGELOG.md) | release history |
| `cargo doc --open --lib` | API docs for the `kestrel` library (all public items are documented) |

## Development

```sh
cargo test --release                                   # unit, render and headless GUI tests
cargo clippy --release --all-targets -- -D warnings
python3 scripts/pty_fuzz.py target/release/kestrel 30 1  # random input against the terminal UI
```

Project layout:

```
src/sys/            data collection (everything that talks to macOS)
src/table.rs        process table model shared by both UIs
src/main.rs, app.rs, ui/   terminal UI
src/bin/kestrel-gui/       desktop app
scripts/            app bundling, icon, pty smoke and fuzz tests
docs/               metrics and architecture
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

## Prior art

Kestrel takes ideas from [btop](https://github.com/aristocratos/btop), [htop](https://github.com/htop-dev/htop), [bottom](https://github.com/ClementTsang/bottom), [macmon](https://github.com/vladkens/macmon), [mactop](https://github.com/metaspartan/mactop) and Activity Monitor. Sensor reading uses the macmon library (MIT).

## License

MIT. See [LICENSE](LICENSE).
