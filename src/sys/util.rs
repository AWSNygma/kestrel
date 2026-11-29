//! Small syscall helpers shared by the collectors.

#![allow(deprecated)] // libc's mach bindings are deprecated in favour of mach2 but remain correct.

use std::ffi::{CString, c_int, c_void};
use std::mem::MaybeUninit;

/// Read a fixed-size value via `sysctlbyname`.
pub fn sysctl_by_name<T: Copy>(name: &str) -> Option<T> {
    let cname = CString::new(name).ok()?;
    let mut value = MaybeUninit::<T>::zeroed();
    let mut size = std::mem::size_of::<T>();
    // SAFETY: buffer and size describe `value`.
    let rc = unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            value.as_mut_ptr() as *mut c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || size == 0 || size > std::mem::size_of::<T>() {
        return None;
    }
    // SAFETY: zero-initialised and partially/fully written by the kernel; T is Copy POD.
    Some(unsafe { value.assume_init() })
}

/// Read an integer sysctl regardless of whether the kernel stores it as 32 or 64 bit.
pub fn sysctl_int(name: &str) -> Option<i64> {
    let bytes = sysctl_bytes_by_name(name)?;
    match bytes.len() {
        4 => Some(i32::from_ne_bytes(bytes[..4].try_into().ok()?) as i64),
        8 => Some(i64::from_ne_bytes(bytes[..8].try_into().ok()?)),
        _ => None,
    }
}

/// Raw bytes of a sysctl by name, or `None` on failure or if larger than 1 MiB.
pub fn sysctl_bytes_by_name(name: &str) -> Option<Vec<u8>> {
    let cname = CString::new(name).ok()?;
    let mut size = 0usize;
    // SAFETY: size query with null buffer.
    let rc = unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || size == 0 || size > 1 << 20 {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: buffer of `size` bytes.
    let rc = unsafe {
        libc::sysctlbyname(
            cname.as_ptr(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return None;
    }
    buf.truncate(size);
    Some(buf)
}

/// String sysctl with trailing NULs removed (invalid UTF-8 replaced), or `None` on failure.
pub fn sysctl_string(name: &str) -> Option<String> {
    let mut b = sysctl_bytes_by_name(name)?;
    while b.last() == Some(&0) {
        b.pop();
    }
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// Read a sysctl addressed by MIB into `buf`, growing it as needed.
/// Returns the number of valid bytes.
pub fn sysctl_mib_into(mib: &mut [c_int], buf: &mut Vec<u8>) -> Option<usize> {
    for _ in 0..6 {
        let mut size = 0usize;
        // SAFETY: size query.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as u32,
                std::ptr::null_mut(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return None;
        }
        let want = size + size / 8 + 4096;
        if buf.len() < want {
            buf.resize(want, 0);
        }
        let mut size = buf.len();
        // SAFETY: buffer of `size` bytes.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as u32,
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc == 0 {
            return Some(size);
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(libc::ENOMEM) {
            return None;
        }
    }
    None
}

/// Mach absolute time units -> nanoseconds conversion factor.
pub fn timebase() -> f64 {
    let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: valid out pointer.
    let rc = unsafe { libc::mach_timebase_info(&mut info) };
    if rc != 0 || info.denom == 0 {
        return 1.0;
    }
    info.numer as f64 / info.denom as f64
}

/// CPU time consumed by this process, nanoseconds.
pub fn self_cpu_ns() -> u64 {
    let mut ru = MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: valid out pointer.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, ru.as_mut_ptr()) } != 0 {
        return 0;
    }
    // SAFETY: initialised by getrusage.
    let ru = unsafe { ru.assume_init() };
    let tv = |t: libc::timeval| t.tv_sec as u64 * 1_000_000_000 + t.tv_usec as u64 * 1000;
    tv(ru.ru_utime) + tv(ru.ru_stime)
}

/// Current wall-clock time, unix milliseconds (0 if the clock is before 1970).
pub fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Delta between two monotonically increasing counters, tolerant of resets.
#[inline]
pub fn delta(new: u64, old: u64) -> u64 {
    new.saturating_sub(old)
}
