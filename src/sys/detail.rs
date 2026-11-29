//! On-demand, deeper inspection of a single process: open files, sockets,
//! threads, working directory and environment. Only gathered for the process
//! the user is looking at.

use std::ffi::{c_int, c_void};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::Serialize;

use super::ffi::{self, *};

/// Type of an open file descriptor, from `proc_fdinfo.proc_fdtype`.
#[derive(Debug, Clone, Serialize)]
pub enum FdKind {
    /// Vnode: a file, directory or device.
    File,
    /// Socket of any family.
    Socket,
    /// Pipe.
    Pipe,
    /// Kqueue.
    Kqueue,
    /// Any other type, with a short label such as "shm", "fsevents" or "type12".
    Other(String),
}

/// One open file descriptor of a process.
#[derive(Debug, Clone, Serialize)]
pub struct OpenFd {
    /// File descriptor number.
    pub fd: i32,
    /// Descriptor type.
    pub kind: FdKind,
    /// File path, socket endpoints and TCP state, or a short label; "?" if the path
    /// could not be read, empty for unknown types.
    pub description: String,
}

/// One thread of a process, from `proc_pidinfo(PROC_PIDTHREADINFO)`.
#[derive(Debug, Clone, Serialize)]
pub struct ThreadInfo {
    /// Thread handle from `PROC_PIDLISTTHREADS`.
    pub id: u64,
    /// Thread name (`pth_name`); empty if unnamed.
    pub name: String,
    /// Recent CPU use in percent, where 100 = one full core, from `pth_cpu_usage`.
    pub cpu_pct: f32,
    /// User-mode CPU time since the thread started, nanoseconds.
    pub user_ns: u64,
    /// Kernel-mode CPU time since the thread started, nanoseconds.
    pub system_ns: u64,
    /// "running", "stopped", "waiting", "uninterruptible", "halted" or "?".
    pub state: &'static str,
    /// Current scheduling priority (`pth_curpri`).
    pub priority: i32,
}

/// CPU time since process start split by QoS class, in nanoseconds,
/// from the `ri_cpu_time_qos_*` fields of `proc_pid_rusage`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct QosBreakdown {
    /// CPU time at user-interactive QoS, nanoseconds.
    pub user_interactive_ns: u64,
    /// CPU time at user-initiated QoS, nanoseconds.
    pub user_initiated_ns: u64,
    /// CPU time at default QoS, nanoseconds.
    pub default_ns: u64,
    /// CPU time at utility QoS, nanoseconds.
    pub utility_ns: u64,
    /// CPU time at background QoS, nanoseconds.
    pub background_ns: u64,
    /// CPU time at maintenance QoS, nanoseconds.
    pub maintenance_ns: u64,
    /// CPU time at legacy QoS (threads without an explicit QoS), nanoseconds.
    pub legacy_ns: u64,
}

/// Detailed view of one process. Fields are empty or `None` when the process
/// belongs to another user and kestrel is not running as root.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ProcDetail {
    /// Process ID.
    pub pid: i32,
    /// Current working directory, from `PROC_PIDVNODEPATHINFO`.
    pub cwd: Option<String>,
    /// Open file descriptors, at most 4096.
    pub fds: Vec<OpenFd>,
    /// Threads, sorted by CPU use, highest first.
    pub threads: Vec<ThreadInfo>,
    /// Environment as "KEY=value" strings from `KERN_PROCARGS2`; empty unless requested.
    pub env: Vec<String>,
    /// CPU time by QoS class; `None` if `proc_pid_rusage` failed.
    pub qos: Option<QosBreakdown>,
    /// Set when neither descriptors nor threads could be read (usually access denied).
    pub error: Option<String>,
}

/// Gather details for `pid`. Reads the environment only when `with_env` is true.
pub fn inspect(pid: i32, with_env: bool) -> ProcDetail {
    let mut d = ProcDetail {
        pid,
        ..Default::default()
    };
    let tb = super::util::timebase();
    d.cwd = cwd(pid);
    d.fds = list_fds(pid);
    d.threads = list_threads(pid);
    if with_env {
        d.env = super::procs::proc_env(pid);
    }
    if let Some(ru) = super::procs::rusage(pid) {
        let ns = |t: u64| (t as f64 * tb) as u64;
        d.qos = Some(QosBreakdown {
            user_interactive_ns: ns(ru.ri_cpu_time_qos_user_interactive),
            user_initiated_ns: ns(ru.ri_cpu_time_qos_user_initiated),
            default_ns: ns(ru.ri_cpu_time_qos_default),
            utility_ns: ns(ru.ri_cpu_time_qos_utility),
            background_ns: ns(ru.ri_cpu_time_qos_background),
            maintenance_ns: ns(ru.ri_cpu_time_qos_maintenance),
            legacy_ns: ns(ru.ri_cpu_time_qos_legacy),
        });
    }
    if d.fds.is_empty() && d.threads.is_empty() {
        d.error =
            Some("access denied (process owned by another user; run with sudo for details)".into());
    }
    d
}

fn cwd(pid: i32) -> Option<String> {
    let mut buf = vec![0u8; SIZEOF_PROC_VNODEPATHINFO];
    // SAFETY: buffer of the struct's size.
    let n = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDVNODEPATHINFO,
            0,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as c_int,
        )
    };
    if n as usize != SIZEOF_PROC_VNODEPATHINFO {
        return None;
    }
    let s = rd_cstr(&buf, CDIR_PATH_OFFSET, 1024);
    (!s.is_empty()).then_some(s)
}

fn list_fds(pid: i32) -> Vec<OpenFd> {
    // SAFETY: size query with null buffer.
    let need = unsafe { proc_pidinfo(pid, PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if need <= 0 {
        return Vec::new();
    }
    let cap = need as usize / std::mem::size_of::<proc_fdinfo>() + 32;
    let mut fds = vec![
        proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0
        };
        cap
    ];
    // SAFETY: buffer of cap entries.
    let n = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr() as *mut c_void,
            (cap * std::mem::size_of::<proc_fdinfo>()) as c_int,
        )
    };
    if n <= 0 {
        return Vec::new();
    }
    fds.truncate(n as usize / std::mem::size_of::<proc_fdinfo>());
    let mut out = Vec::with_capacity(fds.len());
    let mut vbuf = vec![0u8; SIZEOF_VNODE_FDINFOWITHPATH];
    let mut sbuf = vec![0u8; SIZEOF_SOCKET_FDINFO];
    for f in fds.iter().take(4096) {
        let (kind, description) = match f.proc_fdtype {
            PROX_FDTYPE_VNODE => {
                // SAFETY: buffer sized for vnode_fdinfowithpath.
                let r = unsafe {
                    proc_pidfdinfo(
                        pid,
                        f.proc_fd,
                        PROC_PIDFDVNODEPATHINFO,
                        vbuf.as_mut_ptr() as *mut c_void,
                        vbuf.len() as c_int,
                    )
                };
                let path = if r as usize == SIZEOF_VNODE_FDINFOWITHPATH {
                    rd_cstr(&vbuf, VNODE_PATH_OFFSET, 1024)
                } else {
                    String::from("?")
                };
                (FdKind::File, path)
            }
            PROX_FDTYPE_SOCKET => {
                // SAFETY: buffer sized for socket_fdinfo.
                let r = unsafe {
                    proc_pidfdinfo(
                        pid,
                        f.proc_fd,
                        PROC_PIDFDSOCKETINFO,
                        sbuf.as_mut_ptr() as *mut c_void,
                        sbuf.len() as c_int,
                    )
                };
                let desc = if r as usize == SIZEOF_SOCKET_FDINFO {
                    describe_socket(&sbuf)
                } else {
                    "socket".into()
                };
                (FdKind::Socket, desc)
            }
            PROX_FDTYPE_PIPE => (FdKind::Pipe, "pipe".into()),
            PROX_FDTYPE_KQUEUE => (FdKind::Kqueue, "kqueue".into()),
            PROX_FDTYPE_PSHM => (FdKind::Other("shm".into()), "POSIX shared memory".into()),
            PROX_FDTYPE_PSEM => (FdKind::Other("sem".into()), "POSIX semaphore".into()),
            PROX_FDTYPE_FSEVENTS => (FdKind::Other("fsevents".into()), "fsevents".into()),
            PROX_FDTYPE_NETPOLICY => (FdKind::Other("netpolicy".into()), "network policy".into()),
            PROX_FDTYPE_CHANNEL => (FdKind::Other("channel".into()), "skywalk channel".into()),
            PROX_FDTYPE_NEXUS => (FdKind::Other("nexus".into()), "skywalk nexus".into()),
            t => (FdKind::Other(format!("type{t}")), String::new()),
        };
        out.push(OpenFd {
            fd: f.proc_fd,
            kind,
            description,
        });
    }
    out
}

fn read_ip(buf: &[u8], off: usize, v4: bool) -> IpAddr {
    if v4 {
        // in4in6_addr: 12 bytes padding then the IPv4 address.
        let b = buf.get(off + 12..off + 16).unwrap_or(&[0, 0, 0, 0]);
        IpAddr::V4(Ipv4Addr::new(b[0], b[1], b[2], b[3]))
    } else {
        let mut a = [0u8; 16];
        if let Some(b) = buf.get(off..off + 16) {
            a.copy_from_slice(b);
        }
        IpAddr::V6(Ipv6Addr::from(a))
    }
}

fn describe_socket(buf: &[u8]) -> String {
    use ffi::sockinfo::*;
    let family = rd_i32(buf, SOI_FAMILY);
    let kind = rd_i32(buf, SOI_KIND);
    let stype = rd_i32(buf, SOI_TYPE);
    match kind {
        SOCKINFO_IN | SOCKINFO_TCP => {
            let vflag = rd_u8(buf, INSI_VFLAG);
            let v4 = vflag & INI_IPV4 != 0;
            let lport = u16::from_be(rd_i32(buf, INSI_LPORT) as u16);
            let fport = u16::from_be(rd_i32(buf, INSI_FPORT) as u16);
            let laddr = read_ip(buf, INSI_LADDR, v4);
            let faddr = read_ip(buf, INSI_FADDR, v4);
            let proto = if kind == SOCKINFO_TCP {
                "TCP"
            } else if stype == libc::SOCK_DGRAM {
                "UDP"
            } else {
                "IP"
            };
            let fmt = |a: IpAddr, p: u16| match a {
                IpAddr::V6(_) => format!("[{a}]:{p}"),
                IpAddr::V4(_) => format!("{a}:{p}"),
            };
            let mut s = format!("{proto} {}", fmt(laddr, lport));
            if fport != 0 {
                s.push_str(&format!(" -> {}", fmt(faddr, fport)));
            }
            if kind == SOCKINFO_TCP {
                s.push_str(&format!(" ({})", tcp_state(rd_i32(buf, TCPSI_STATE))));
            }
            s
        }
        SOCKINFO_UN => {
            // sockaddr_un: len, family, path
            let path = rd_cstr(buf, UNSI_ADDR + 2, 104);
            if path.is_empty() {
                "unix socket".into()
            } else {
                format!("unix {path}")
            }
        }
        _ => match family {
            libc::AF_UNIX => "unix socket".into(),
            libc::AF_INET | libc::AF_INET6 => "inet socket".into(),
            libc::AF_SYSTEM => "system socket".into(),
            libc::AF_ROUTE => "route socket".into(),
            libc::AF_NDRV => "ndrv socket".into(),
            f => format!("socket (family {f})"),
        },
    }
}

fn tcp_state(s: i32) -> &'static str {
    match s {
        0 => "CLOSED",
        1 => "LISTEN",
        2 => "SYN_SENT",
        3 => "SYN_RECEIVED",
        4 => "ESTABLISHED",
        5 => "CLOSE_WAIT",
        6 => "FIN_WAIT_1",
        7 => "CLOSING",
        8 => "LAST_ACK",
        9 => "FIN_WAIT_2",
        10 => "TIME_WAIT",
        _ => "?",
    }
}

fn list_threads(pid: i32) -> Vec<ThreadInfo> {
    let mut ids = vec![0u64; 4096];
    // SAFETY: buffer of 4096 u64 thread ids.
    let n = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDLISTTHREADS,
            0,
            ids.as_mut_ptr() as *mut c_void,
            (ids.len() * 8) as c_int,
        )
    };
    if n <= 0 {
        return Vec::new();
    }
    ids.truncate(n as usize / 8);
    let size = std::mem::size_of::<proc_threadinfo>() as c_int;
    let mut out = Vec::with_capacity(ids.len());
    for &tid in &ids {
        let mut ti = std::mem::MaybeUninit::<proc_threadinfo>::zeroed();
        // SAFETY: buffer is a proc_threadinfo.
        let r = unsafe {
            proc_pidinfo(
                pid,
                PROC_PIDTHREADINFO,
                tid,
                ti.as_mut_ptr() as *mut c_void,
                size,
            )
        };
        if r != size {
            continue;
        }
        // SAFETY: fully written.
        let ti = unsafe { ti.assume_init() };
        out.push(ThreadInfo {
            id: tid,
            name: cchar_to_string(&ti.pth_name),
            // TH_USAGE_SCALE = 1000
            cpu_pct: ti.pth_cpu_usage as f32 / 10.0,
            // proc_threadinfo times are already nanoseconds.
            user_ns: ti.pth_user_time,
            system_ns: ti.pth_system_time,
            state: match ti.pth_run_state {
                1 => "running",
                2 => "stopped",
                3 => "waiting",
                4 => "uninterruptible",
                5 => "halted",
                _ => "?",
            },
            priority: ti.pth_curpri,
        });
    }
    out.sort_by(|a, b| {
        b.cpu_pct
            .partial_cmp(&a.cpu_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn inspect_self() {
        let d = super::inspect(std::process::id() as i32, false);
        assert!(!d.threads.is_empty());
        assert!(d.fds.iter().any(|f| f.fd <= 2));
        assert!(d.cwd.is_some());
    }
}
