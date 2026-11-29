# Metrics reference

What every number in Kestrel means, where it comes from, and how to read it. The field names match the JSON output of `kestrel --json` (see `src/sys/types.rs` for the full schema).

A `-` (or `–` in the app) means the value isn't available, not that it is zero. A `~` prefix means the value is an estimate from `/bin/ps` (see [Restricted processes](#restricted-processes)).

## Per-process metrics

### CPU

| Column | JSON field | Meaning | Source |
|---|---|---|---|
| CPU% | `cpu_pct` | CPU time used during the last interval divided by wall time. **100% = one full core**, so a process can exceed 100% (an 18-core Mac can reach 1800%). Press `I` in the terminal UI to show it as a share of the whole machine instead. | `ri_user_time + ri_system_time` from `proc_pid_rusage`, converted from Mach time units |
| CPU Time | `cpu_time_ns` | Total CPU time since the process started | same |
| Wait% | `cpu_wait_pct` | Time the process was ready to run but no core was free, as % of one core. High values mean the machine is oversubscribed. | `ri_runnable_time` |
| Perf% | `perf_core_share` | Share of the interval's CPU time spent on the highest-performance cores | `ri_user_ptime + ri_system_ptime` |
| IPC | `ipc` | Instructions retired per CPU cycle in the interval. Roughly: above 2 is compute-bound and efficient, below 1 is usually waiting on memory. | `ri_instructions / ri_cycles` |
| Thr | `threads` | Thread count | `pti_threadnum` from `PROC_PIDTASKINFO` |
| CSw/s, Sysc/s, Msgs/s | `csw_rate`, `syscalls_rate`, `mach_msgs_rate` | Context switches, system calls (Unix + Mach) and Mach messages per second | `PROC_PIDTASKINFO` |
| S | `state` | R running, S sleeping, T stopped, Z zombie, I idle, ? unknown | `p_stat` plus running-thread count |
| NI / PRI | `nice`, `priority` | Nice value and scheduler priority | `kinfo_proc`, `PROC_PIDTASKINFO` |
| Kind | `translated` | Apple (native arm64) or Intel (running under Rosetta 2) | `P_TRANSLATED` flag |

### Memory

| Column | JSON field | Meaning | Source |
|---|---|---|---|
| Memory | `mem_footprint` | **Physical footprint**: the memory the system charges to this process, including compressed and swapped pages it owns. This is the number Activity Monitor shows. | `ri_phys_footprint` |
| Resident | `mem_resident` | Pages currently in RAM, including shared pages (shared libraries, shared memory) that other processes also count | `ri_resident_size` |
| Peak | `mem_peak` | Highest footprint since launch | `ri_lifetime_max_phys_footprint` |
| Virtual | `mem_virtual` | Reserved address space. Usually huge and mostly meaningless for diagnosing memory use. | `pti_virtual_size` |
| — | `mem_wired`, `neural_footprint` | Wired (unpageable) memory; memory used by the Neural Engine | `ri_wired_size`, `ri_neural_footprint` |
| Faults/s | `faults_rate` | Page faults per second | `pti_faults` |

### Energy

| Column | JSON field | Meaning | Source |
|---|---|---|---|
| Power | `power_w` | **Measured** power in watts during the last interval. This is not Activity Monitor's unitless "Energy Impact" score. | change in `ri_energy_nj` (nanojoules) |
| Energy | `energy_total_j` | Energy used since launch, in joules (shown as Wh above 3600 J) | `ri_energy_nj` |
| Wake/s | `wakeups_rate` | Times per second the process woke a CPU from idle. High values keep the CPU from sleeping and drain the battery even at low CPU%. | `ri_pkg_idle_wkups + ri_interrupt_wkups` |
| Awake | `assertions` | `system` or `display` if the process holds a power assertion that prevents sleep; the inspector shows the reason it gave | `IOPMCopyAssertionsByProcess` (same as `pmset -g assertions`) |

### GPU

| Column | JSON field | Meaning | Source |
|---|---|---|---|
| GPU% | `gpu_pct` | GPU busy time during the interval as % of wall time, capped at 100 | change in `accumulatedGPUTime` in each `AGXDeviceUserClient`'s `AppUsage` (IORegistry) |
| GPU Time | `gpu_time_ns` | Total GPU time | same |

### Disk and network

| Column | JSON field | Meaning | Source |
|---|---|---|---|
| Read/s, Write/s, Disk | `disk_read_rate`, `disk_write_rate` | Bytes read from and written to storage per second. Reads served from the file cache don't count. | `ri_diskio_bytesread/byteswritten` |
| Read, Written | `disk_read_total`, `disk_write_total` | Totals since launch | same |
| FDs | `open_files` | Open file descriptors (refreshed every 3rd sample) | `PROC_PIDLISTFDS` |
| Recv/s, Sent/s, Net | `net_rx_rate`, `net_tx_rate` | Network bytes per second | `/usr/bin/nettop`, sampled once per interval |
| Received, Sent | `net_rx_total`, `net_tx_total` | Cumulative bytes nettop reports for the process's sockets. Closed connections may drop out of this total, so treat it as indicative. | same |

### Identity

`pid`, `ppid`, `pgid`, `uid`/`user`, `start_time` (unix seconds), `name` (executable basename), `path` (executable), `command` (full argv), and `responsible_pid`: the app macOS holds responsible for the process. That is what the "By App" view groups on. All come from `kinfo_proc`, `proc_pidpath`, `KERN_PROCARGS2` and `responsibility_get_pid_responsible_for_pid`.

## System metrics

### CPU

- **usage / user / system / nice / idle**: percentages of all cores combined (0–100), from `host_processor_info` tick deltas.
- **Per core**: busy %, the core type (`E` efficiency, `P` performance, `S` super on M5) from `hw.perflevelN`, and the current clock from macmon.
- **load_avg**: the classic 1, 5 and 15-minute load averages (runnable + running threads).

### Memory

These match Activity Monitor's Memory tab, computed from `host_statistics64`:

| Value | Formula | Meaning |
|---|---|---|
| App | internal pages − purgeable pages | anonymous memory used by apps |
| Wired | wired pages | memory the kernel can't page out (kernel, drivers, GPU allocations) |
| Compressed | pages held by the compressor | RAM used to store compressed pages; `compressed_original` is how much data they hold uncompressed |
| **Used** | **App + Wired + Compressed** | the "Memory Used" headline |
| Cached files | external (file-backed) pages + purgeable pages | file cache that can be dropped instantly when needed |
| Free | total − used − cached | truly unused |
| Pressure | `kern.memorystatus_vm_pressure_level` and `kern.memorystatus_level` | how hard the system is working to find memory. **This is the number to watch**, not "Used". |

#### Why the processes don't add up to "Memory Used"

Summing every process's Memory column almost never equals the Used figure, and that is expected. One reading from a 36 GB Mac:

```
Used 25.3 GB = App 19.1 + Wired 4.9 + Compressed 1.3
Sum of process footprints  21.7 GB  (1,245 processes with exact data)
Sum of ~estimates (RSS)     3.1 GB  (other users' processes, from ps)
```

The two sides measure different things:

- **Wired memory mostly belongs to no process.** The kernel, drivers and GPU allocations sit in Wired but don't appear in any process row.
- **Footprint counts compressed memory at its original size.** A process with 1 GB compressed down to 300 MB shows 1 GB in its footprint, while the Compressed figure counts only the 300 MB of RAM. Here, 1.3 GB of compressed RAM held 11.1 GB of data.
- **Footprint includes swapped-out pages** that aren't in RAM at all.
- **Shared memory is counted unevenly.** Shared libraries and shared buffers can be charged to one process, several processes, or none.
- **The `~` estimates are RSS**, which includes shared pages and excludes compressed ones, so they don't line up with footprint either.
- **The two numbers are sampled milliseconds apart** while memory is changing.

Use per-process Memory to find which processes are large. Use Memory Pressure, not Used, to decide whether the Mac needs more RAM: macOS deliberately fills RAM with cache and compressed data, so a high Used figure with normal pressure is healthy.

### GPU

`device_util`, `renderer_util`, `tiler_util` and `mem_in_use` come from `IOAccelerator` `PerformanceStatistics`. Frequency and active residency come from macmon.

### Power and sensors (Apple Silicon)

From the macmon library, which reads IOReport energy counters and the SMC without root:

- `cpu_power`, `gpu_power`, `ane_power` (Neural Engine), `ram_power`, `chip_power` (whole SoC), `sys_power` (whole machine, from the SMC), `display_power`, `dc_in_power` (from the charger)
- `cpu_temp`, `gpu_temp`: averages of the SMC's CPU and GPU sensors in °C
- `fans`: current and maximum RPM
- `tiers`: frequency and active residency per CPU cluster

These interfaces are undocumented. A macOS update can change them, in which case the sensors panel shows a warning and the rest of Kestrel keeps working.

### Battery

From IOKit `AppleSmartBattery`: charge %, charging state, cycle count, design / full-charge / current capacity in mAh, health (full-charge ÷ design capacity), temperature, voltage, current (negative while discharging), power, time remaining, and adapter details.

### Network and disk

- **Interfaces**: 64-bit byte and packet counters from `sysctl(NET_RT_IFLIST2)`, addresses from `getifaddrs`. The system totals skip loopback and virtual interfaces (`lo`, `utun`, `awdl`, `llw`, `bridge`, …) so VPN traffic isn't counted twice.
- **Disks**: bytes, operations and total time per device from `IOBlockStorageDriver` `Statistics`, giving throughput, IOPS and average latency per operation.
- **Volumes**: `getmntinfo`; Used is total − available to normal users.

## Restricted processes

macOS only lets a non-root process read detailed counters for processes owned by the same user. For everything else Kestrel shows:

| Available without root | How |
|---|---|
| name, pid, user, parent, start time, path, state | `KERN_PROC_ALL`, `proc_pidpath` |
| network traffic | nettop (no privileges needed) |
| GPU time | IORegistry (no privileges needed) |
| `~` CPU% and `~` resident memory | `/bin/ps` (setuid root) every 2 s |

Everything else (footprint, power, disk I/O, threads, wakeups, open files) shows `-`. Run `sudo kestrel` in Terminal to see exact values for every process.

## Sampling notes

- Rates are averages over the last interval (1 s by default). The first sample after start has no previous reading, so rates appear from the second sample on. A process that started during the interval is measured over its own lifetime.
- Counters are matched by pid **and** start time, so a recycled pid never inherits another process's history.
- Counter decreases (which shouldn't happen, but can after sleep or a driver reset) are treated as zero rather than producing huge negative or wrapped values.
