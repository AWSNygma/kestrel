//! Process actions: signals and priority changes.

use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    pub num: i32,
    pub name: &'static str,
    pub help: &'static str,
}

pub const SIGNALS: &[Signal] = &[
    Signal {
        num: libc::SIGTERM,
        name: "TERM",
        help: "ask the process to exit",
    },
    Signal {
        num: libc::SIGKILL,
        name: "KILL",
        help: "force kill immediately",
    },
    Signal {
        num: libc::SIGINT,
        name: "INT",
        help: "interrupt (like Ctrl-C)",
    },
    Signal {
        num: libc::SIGHUP,
        name: "HUP",
        help: "hang up / reload config",
    },
    Signal {
        num: libc::SIGQUIT,
        name: "QUIT",
        help: "quit and dump core",
    },
    Signal {
        num: libc::SIGSTOP,
        name: "STOP",
        help: "suspend (pause) the process",
    },
    Signal {
        num: libc::SIGCONT,
        name: "CONT",
        help: "resume a suspended process",
    },
    Signal {
        num: libc::SIGUSR1,
        name: "USR1",
        help: "user-defined signal 1",
    },
    Signal {
        num: libc::SIGUSR2,
        name: "USR2",
        help: "user-defined signal 2",
    },
    Signal {
        num: libc::SIGINFO,
        name: "INFO",
        help: "request status info",
    },
];

pub fn signal_by_num(n: i32) -> Signal {
    SIGNALS
        .iter()
        .copied()
        .find(|s| s.num == n)
        .unwrap_or(SIGNALS[0])
}

/// Refuse to signal pids that would take down the whole system.
pub fn is_protected(pid: i32) -> bool {
    pid <= 1
}

pub fn send_signal(pid: i32, sig: i32) -> io::Result<()> {
    if is_protected(pid) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing to signal kernel_task or launchd",
        ));
    }
    // SAFETY: kill has no memory-safety preconditions.
    if unsafe { libc::kill(pid, sig) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn get_nice(pid: i32) -> io::Result<i32> {
    // getpriority can legitimately return -1, so clear errno first.
    // SAFETY: errno location is thread-local and always valid.
    unsafe { *libc::__error() = 0 };
    // SAFETY: no memory-safety preconditions.
    let v = unsafe { libc::getpriority(libc::PRIO_PROCESS, pid as libc::id_t) };
    // SAFETY: see above.
    if v == -1 && unsafe { *libc::__error() } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(v)
}

pub fn set_nice(pid: i32, nice: i32) -> io::Result<()> {
    if is_protected(pid) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing to renice kernel_task or launchd",
        ));
    }
    let nice = nice.clamp(-20, 20);
    // SAFETY: no memory-safety preconditions.
    if unsafe { libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, nice) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Copy text to the macOS clipboard via pbcopy.
pub fn copy_to_clipboard(text: &str) -> io::Result<()> {
    use std::io::Write;
    let mut child = std::process::Command::new("/usr/bin/pbcopy")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())?;
    }
    child.wait()?;
    Ok(())
}

/// Reveal a file in Finder.
pub fn reveal_in_finder(path: &str) -> io::Result<()> {
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_pids() {
        assert!(send_signal(0, 0).is_err());
        assert!(send_signal(1, 0).is_err());
        // Signal 0 to ourselves checks existence without side effects.
        assert!(send_signal(std::process::id() as i32, 0).is_ok());
    }

    #[test]
    fn nice_roundtrip() {
        let me = std::process::id() as i32;
        let n = get_nice(me).unwrap();
        assert!((-20..=20).contains(&n));
    }
}
