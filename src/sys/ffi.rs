//! Raw FFI declarations for macOS APIs that the `libc` crate does not cover
//! (or covers with an outdated layout).
//!
//! Struct layouts were verified against the macOS 26 SDK with `offsetof`.

// Raw bindings mirror C headers one-to-one; see the SDK headers named above
// for field meanings rather than duplicating them here.
#![allow(non_camel_case_types, dead_code, missing_docs)]

use std::ffi::{c_char, c_int, c_void};

/// `struct rusage_info_v6` from `<sys/resource.h>`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rusage_info_v6 {
    pub ri_uuid: [u8; 16],
    pub ri_user_time: u64,
    pub ri_system_time: u64,
    pub ri_pkg_idle_wkups: u64,
    pub ri_interrupt_wkups: u64,
    pub ri_pageins: u64,
    pub ri_wired_size: u64,
    pub ri_resident_size: u64,
    pub ri_phys_footprint: u64,
    pub ri_proc_start_abstime: u64,
    pub ri_proc_exit_abstime: u64,
    pub ri_child_user_time: u64,
    pub ri_child_system_time: u64,
    pub ri_child_pkg_idle_wkups: u64,
    pub ri_child_interrupt_wkups: u64,
    pub ri_child_pageins: u64,
    pub ri_child_elapsed_abstime: u64,
    pub ri_diskio_bytesread: u64,
    pub ri_diskio_byteswritten: u64,
    pub ri_cpu_time_qos_default: u64,
    pub ri_cpu_time_qos_maintenance: u64,
    pub ri_cpu_time_qos_background: u64,
    pub ri_cpu_time_qos_utility: u64,
    pub ri_cpu_time_qos_legacy: u64,
    pub ri_cpu_time_qos_user_initiated: u64,
    pub ri_cpu_time_qos_user_interactive: u64,
    pub ri_billed_system_time: u64,
    pub ri_serviced_system_time: u64,
    pub ri_logical_writes: u64,
    pub ri_lifetime_max_phys_footprint: u64,
    pub ri_instructions: u64,
    pub ri_cycles: u64,
    pub ri_billed_energy: u64,
    pub ri_serviced_energy: u64,
    pub ri_interval_max_phys_footprint: u64,
    pub ri_runnable_time: u64,
    pub ri_flags: u64,
    pub ri_user_ptime: u64,
    pub ri_system_ptime: u64,
    pub ri_pinstructions: u64,
    pub ri_pcycles: u64,
    pub ri_energy_nj: u64,
    pub ri_penergy_nj: u64,
    pub ri_secure_time_in_system: u64,
    pub ri_secure_ptime_in_system: u64,
    pub ri_neural_footprint: u64,
    pub ri_lifetime_max_neural_footprint: u64,
    pub ri_interval_max_neural_footprint: u64,
    pub ri_conclave_footprint: u64,
    pub ri_page_wait_time_mach: u64,
    pub ri_page_cache_hits: u64,
    pub ri_reserved: [u64; 6],
}

pub const RUSAGE_INFO_V6: c_int = 6;
pub const RUSAGE_INFO_V4: c_int = 4;

/// `struct proc_threadinfo` from `<sys/proc_info.h>`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct proc_threadinfo {
    pub pth_user_time: u64,
    pub pth_system_time: u64,
    pub pth_cpu_usage: i32,
    pub pth_policy: i32,
    pub pth_run_state: i32,
    pub pth_flags: i32,
    pub pth_sleep_time: i32,
    pub pth_curpri: i32,
    pub pth_priority: i32,
    pub pth_maxpriority: i32,
    pub pth_name: [c_char; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct proc_fdinfo {
    pub proc_fd: i32,
    pub proc_fdtype: u32,
}

// proc_pidinfo flavors
pub const PROC_PIDLISTFDS: c_int = 1;
pub const PROC_PIDTASKALLINFO: c_int = 2;
pub const PROC_PIDTBSDINFO: c_int = 3;
pub const PROC_PIDTASKINFO: c_int = 4;
pub const PROC_PIDTHREADINFO: c_int = 5;
pub const PROC_PIDLISTTHREADS: c_int = 6;
pub const PROC_PIDVNODEPATHINFO: c_int = 9;
pub const PROC_PIDT_SHORTBSDINFO: c_int = 13;

// proc_pidfdinfo flavors
pub const PROC_PIDFDVNODEPATHINFO: c_int = 2;
pub const PROC_PIDFDSOCKETINFO: c_int = 3;

// fd types
pub const PROX_FDTYPE_ATALK: u32 = 0;
pub const PROX_FDTYPE_VNODE: u32 = 1;
pub const PROX_FDTYPE_SOCKET: u32 = 2;
pub const PROX_FDTYPE_PSHM: u32 = 3;
pub const PROX_FDTYPE_PSEM: u32 = 4;
pub const PROX_FDTYPE_KQUEUE: u32 = 5;
pub const PROX_FDTYPE_PIPE: u32 = 6;
pub const PROX_FDTYPE_FSEVENTS: u32 = 7;
pub const PROX_FDTYPE_NETPOLICY: u32 = 9;
pub const PROX_FDTYPE_CHANNEL: u32 = 10;
pub const PROX_FDTYPE_NEXUS: u32 = 11;

/// Sizes of opaque structures we read into raw byte buffers.
pub const SIZEOF_KINFO_PROC: usize = 648;
pub const SIZEOF_VNODE_FDINFOWITHPATH: usize = 1200;
pub const SIZEOF_SOCKET_FDINFO: usize = 792;
pub const SIZEOF_PROC_VNODEPATHINFO: usize = 2352;
pub const SIZEOF_PROC_TASKINFO: usize = 96;
pub const SIZEOF_PROC_BSDSHORTINFO: usize = 64;

// kinfo_proc field offsets
pub mod kinfo {
    pub const START_SEC: usize = 0;
    pub const START_USEC: usize = 8;
    pub const P_FLAG: usize = 32;
    pub const P_STAT: usize = 36;
    pub const P_PID: usize = 40;
    pub const P_PRIORITY: usize = 240;
    pub const P_NICE: usize = 242;
    pub const P_COMM: usize = 243;
    pub const P_COMM_LEN: usize = 17;
    pub const P_RUID: usize = 392;
    pub const CR_UID: usize = 420;
    pub const E_PPID: usize = 560;
    pub const E_PGID: usize = 564;
    pub const E_TDEV: usize = 572;
}

pub const P_TRANSLATED: u32 = 0x0002_0000;
pub const P_SYSTEM: u32 = 0x0000_0200;

// socket_fdinfo field offsets
pub mod sockinfo {
    pub const SOI_TYPE: usize = 176;
    pub const SOI_PROTOCOL: usize = 180;
    pub const SOI_FAMILY: usize = 184;
    pub const SOI_KIND: usize = 256;
    pub const INSI_FPORT: usize = 264;
    pub const INSI_LPORT: usize = 268;
    pub const INSI_VFLAG: usize = 288;
    pub const INSI_FADDR: usize = 296;
    pub const INSI_LADDR: usize = 312;
    pub const TCPSI_STATE: usize = 344;
    pub const UNSI_ADDR: usize = 280;

    pub const SOCKINFO_IN: i32 = 1;
    pub const SOCKINFO_TCP: i32 = 2;
    pub const SOCKINFO_UN: i32 = 3;
    pub const INI_IPV4: u8 = 0x1;
    pub const INI_IPV6: u8 = 0x2;
}

pub const VNODE_PATH_OFFSET: usize = 176;
pub const CDIR_PATH_OFFSET: usize = 152;

unsafe extern "C" {
    pub fn proc_listallpids(buffer: *mut c_void, buffersize: c_int) -> c_int;
    pub fn proc_pidinfo(
        pid: c_int,
        flavor: c_int,
        arg: u64,
        buffer: *mut c_void,
        buffersize: c_int,
    ) -> c_int;
    pub fn proc_pidfdinfo(
        pid: c_int,
        fd: c_int,
        flavor: c_int,
        buffer: *mut c_void,
        buffersize: c_int,
    ) -> c_int;
    pub fn proc_pid_rusage(pid: c_int, flavor: c_int, buffer: *mut c_void) -> c_int;
    pub fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
}

// ---------------------------------------------------------------------------
// IOKit
// ---------------------------------------------------------------------------

pub type io_object_t = u32;
pub type io_iterator_t = u32;
pub type io_registry_entry_t = u32;
pub type kern_return_t = c_int;

pub const KERN_SUCCESS: kern_return_t = 0;
pub const IO_MAIN_PORT_DEFAULT: u32 = 0;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    pub fn IOServiceMatching(
        name: *const c_char,
    ) -> core_foundation_sys::dictionary::CFMutableDictionaryRef;
    pub fn IOServiceGetMatchingServices(
        main_port: u32,
        matching: core_foundation_sys::dictionary::CFDictionaryRef,
        existing: *mut io_iterator_t,
    ) -> kern_return_t;
    pub fn IOIteratorNext(iterator: io_iterator_t) -> io_object_t;
    pub fn IOObjectRelease(object: io_object_t) -> kern_return_t;
    pub fn IORegistryEntryCreateCFProperties(
        entry: io_registry_entry_t,
        properties: *mut core_foundation_sys::dictionary::CFMutableDictionaryRef,
        allocator: core_foundation_sys::base::CFAllocatorRef,
        options: u32,
    ) -> kern_return_t;
    pub fn IORegistryEntryCreateCFProperty(
        entry: io_registry_entry_t,
        key: core_foundation_sys::string::CFStringRef,
        allocator: core_foundation_sys::base::CFAllocatorRef,
        options: u32,
    ) -> core_foundation_sys::base::CFTypeRef;
    pub fn IORegistryEntryGetChildIterator(
        entry: io_registry_entry_t,
        plane: *const c_char,
        iterator: *mut io_iterator_t,
    ) -> kern_return_t;
    pub fn IORegistryEntryGetName(entry: io_registry_entry_t, name: *mut c_char) -> kern_return_t;
}

/// `responsibility_get_pid_responsible_for_pid` is a private libSystem symbol
/// used by Activity Monitor to group helper processes under their app. It is
/// resolved at runtime so a missing symbol degrades gracefully.
pub type ResponsibleFn = unsafe extern "C" fn(c_int) -> c_int;

pub fn responsible_pid_fn() -> Option<ResponsibleFn> {
    let name = c"responsibility_get_pid_responsible_for_pid";
    // SAFETY: dlsym with RTLD_DEFAULT and a NUL-terminated name is always safe
    // to call; the result is either NULL or a pointer to the function.
    let ptr = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    if ptr.is_null() {
        None
    } else {
        // SAFETY: the symbol has the signature `pid_t (pid_t)` on every macOS
        // release that exports it.
        Some(unsafe { std::mem::transmute::<*mut c_void, ResponsibleFn>(ptr) })
    }
}

// ---------------------------------------------------------------------------
// Little-endian readers for raw kernel buffers.
// ---------------------------------------------------------------------------

#[inline]
pub fn rd_u8(buf: &[u8], off: usize) -> u8 {
    buf.get(off).copied().unwrap_or(0)
}
#[inline]
pub fn rd_i8(buf: &[u8], off: usize) -> i8 {
    rd_u8(buf, off) as i8
}
#[inline]
pub fn rd_u16(buf: &[u8], off: usize) -> u16 {
    buf.get(off..off + 2)
        .map_or(0, |b| u16::from_ne_bytes([b[0], b[1]]))
}
#[inline]
pub fn rd_u32(buf: &[u8], off: usize) -> u32 {
    buf.get(off..off + 4)
        .map_or(0, |b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
}
#[inline]
pub fn rd_i32(buf: &[u8], off: usize) -> i32 {
    rd_u32(buf, off) as i32
}
#[inline]
pub fn rd_u64(buf: &[u8], off: usize) -> u64 {
    buf.get(off..off + 8).map_or(0, |b| {
        u64::from_ne_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
    })
}
#[inline]
pub fn rd_cstr(buf: &[u8], off: usize, max: usize) -> String {
    let end = (off + max).min(buf.len());
    let slice = buf.get(off..end).unwrap_or(&[]);
    let n = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..n]).into_owned()
}

pub fn cchar_to_string(chars: &[c_char]) -> String {
    let bytes: Vec<u8> = chars
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}
