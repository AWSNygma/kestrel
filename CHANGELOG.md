# Changelog

## 0.1.0

First release.

### Desktop app (Kestrel.app)
- Summary cards for CPU, memory, power, GPU, network, disk and battery/energy; clicking a card sorts processes by that resource, highest first.
- Sortable process table with heat bars, List / Tree / By App views, search, "only my processes", and a column picker.
- Inspector panel: live graphs, all metrics, threads, open files, connections, QoS breakdown, environment (hidden until requested), and Quit / Force Quit / Suspend / any signal with confirmation.
- System page: per-core CPU and clocks, memory composition and pressure, power by component, thermals and fans, battery health, GPU, network interfaces, disks and volumes.
- `scripts/make-app.sh` builds an app bundle with an icon.

### Terminal UI (kestrel)
- Overview, Processes, Network, Disk, and Power & Sensors tabs.
- Seven column views, column picker, sorting, filtering (`user:`, `pid:`, `!`), tree and app views with collapsible groups and subtree totals.
- Process inspector, signal menu, suspend/resume, renice, clipboard, reveal in Finder; signals to whole groups.
- Mouse support, saved preferences, `--json` and `--stream` output.
- Restores the terminal on panic and on SIGTERM/SIGHUP/SIGINT, and exits when the terminal disappears.

### Data collection
- Per-process CPU, footprint, measured power and energy, wakeups, GPU, disk and network I/O, threads, open files, IPC, CPU wait, performance-core share, power assertions.
- `/bin/ps` fallback for other users' processes when not running as root.
- Apple Silicon power, temperatures, fans and frequencies via macmon; battery via `AppleSmartBattery`.
