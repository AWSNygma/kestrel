//! Human-friendly number formatting.

/// Byte count in binary units, e.g. "512B", "1.50K", "200M".
pub fn bytes(b: u64) -> String {
    bytes_f(b as f64)
}

/// Like [`bytes`] for a float; negative values show as 0. Uses 1024-based
/// units with 0–2 decimals depending on magnitude.
pub fn bytes_f(b: f64) -> String {
    const UNITS: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    let mut v = b.max(0.0);
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{v:.0}B")
    } else if v >= 100.0 {
        format!("{v:.0}{}", UNITS[i])
    } else if v >= 10.0 {
        format!("{v:.1}{}", UNITS[i])
    } else {
        format!("{v:.2}{}", UNITS[i])
    }
}

/// Bytes/second as a byte size with "/s", e.g. "1.50M/s".
pub fn rate(bps: f64) -> String {
    format!("{}/s", bytes_f(bps))
}

/// Compact count: 950, 1.2k, 34k, 1.2M.
pub fn count(v: f64) -> String {
    let v = v.max(0.0);
    if v < 1000.0 {
        if v < 10.0 && v.fract() != 0.0 {
            format!("{v:.1}")
        } else {
            format!("{v:.0}")
        }
    } else if v < 10_000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if v < 1_000_000.0 {
        format!("{:.0}k", v / 1000.0)
    } else if v < 10_000_000.0 {
        format!("{:.1}M", v / 1e6)
    } else {
        format!("{:.0}M", v / 1e6)
    }
}

/// Watts as "250 mW" below 1 W or "3.20 W" above; negative values show as "0 mW".
pub fn watts(w: f64) -> String {
    let w = w.max(0.0);
    if w < 0.001 {
        "0 mW".into()
    } else if w < 1.0 {
        format!("{:.0} mW", w * 1000.0)
    } else if w < 10.0 {
        format!("{w:.2} W")
    } else {
        format!("{w:.1} W")
    }
}

/// Nanoseconds of CPU time as h:mm:ss.cc like Activity Monitor.
pub fn cpu_time(ns: u64) -> String {
    let total_cs = ns / 10_000_000;
    let cs = total_cs % 100;
    let s = (total_cs / 100) % 60;
    let m = (total_cs / 6000) % 60;
    let h = total_cs / 360_000;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}.{cs:02}")
    }
}

/// Seconds as a coarse duration: "45s", "3m 5s", "2h 10m" or "1d 1h 1m".
pub fn duration_secs(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    let s = secs % 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

/// Local wall-clock time for a unix timestamp, "HH:MM" today or "Mon DD".
pub fn local_time(unix: u64, now_unix: u64) -> String {
    let t = unix as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: valid pointers.
    if unsafe { libc::localtime_r(&t, tm.as_mut_ptr()) }.is_null() {
        return "?".into();
    }
    // SAFETY: initialised by localtime_r.
    let tm = unsafe { tm.assume_init() };
    if now_unix.saturating_sub(unix) < 86_400 {
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    } else {
        const M: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        format!("{} {:02}", M[tm.tm_mon.clamp(0, 11) as usize], tm.tm_mday)
    }
}

/// Clock frequency in MHz, shown as GHz with two decimals from 1000 MHz up.
pub fn mhz(f: u32) -> String {
    if f >= 1000 {
        format!("{:.2} GHz", f as f64 / 1000.0)
    } else {
        format!("{f} MHz")
    }
}

/// Truncate to a display width with an ellipsis.
pub fn trunc(s: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let n = s.chars().count();
    if n <= width {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(width.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(bytes(0), "0B");
        assert_eq!(bytes(1536), "1.50K");
        assert_eq!(bytes(200 * 1024 * 1024), "200M");
        assert_eq!(count(1234.0), "1.2k");
        assert_eq!(watts(0.25), "250 mW");
        assert_eq!(cpu_time(61_500_000_000), "1:01.50");
        assert_eq!(cpu_time(3_600_000_000_000), "1:00:00");
        assert_eq!(trunc("abcdef", 4), "abc…");
        assert_eq!(trunc("ab", 4), "ab");
        assert_eq!(duration_secs(90061), "1d 1h 1m");
    }
}
