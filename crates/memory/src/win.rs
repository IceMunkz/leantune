//! Native calls. The memory-list and timer functions are undocumented ntdll
//! exports that RAMMap, Process Hacker and the timer resolution tools all use;
//! their layouts have been stable since Windows Vista.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use anyhow::{bail, Context};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcessToken, ProcessPowerThrottling, SetProcessInformation, Sleep,
    PROCESS_POWER_THROTTLING_STATE,
};

use crate::{summarize, MemoryStats, SleepMeasurement, TimerResolution};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret_len: *mut u32) -> i32;
    fn NtSetSystemInformation(class: u32, info: *const c_void, len: u32) -> i32;
    fn NtQueryTimerResolution(coarsest: *mut u32, finest: *mut u32, current: *mut u32) -> i32;
    fn NtSetTimerResolution(desired: u32, set: u8, current: *mut u32) -> i32;
}

const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
const STATUS_PRIVILEGE_NOT_HELD: i32 = 0xC000_0061_u32 as i32;
const STATUS_ACCESS_DENIED: i32 = 0xC000_0022_u32 as i32;
const PROCESS_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;
const PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION: u32 = 0x4;

/// SYSTEM_MEMORY_LIST_INFORMATION (all counts are pages).
#[repr(C)]
#[derive(Default)]
struct MemoryListInfo {
    zero_page_count: usize,
    free_page_count: usize,
    modified_page_count: usize,
    modified_no_write_page_count: usize,
    bad_page_count: usize,
    standby_by_priority: [usize; 8],
    repurposed_by_priority: [usize; 8],
    modified_page_count_page_file: usize,
}

fn nt_error(what: &str, status: i32) -> anyhow::Error {
    match status {
        STATUS_PRIVILEGE_NOT_HELD | STATUS_ACCESS_DENIED => {
            anyhow::anyhow!("{what}: needs administrator rights")
        }
        s => anyhow::anyhow!("{what}: NTSTATUS 0x{:08X}", s as u32),
    }
}

/// Enable SeProfileSingleProcessPrivilege on our token (once). Admin tokens
/// hold it disabled; the memory-list calls need it enabled.
fn enable_profile_privilege() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        // SAFETY: plain Win32 calls with valid pointers; the token handle is closed.
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)
                .is_err()
            {
                return false;
            }
            let mut luid = LUID::default();
            let ok = LookupPrivilegeValueW(None, w!("SeProfileSingleProcessPrivilege"), &mut luid)
                .is_ok()
                && {
                    let tp = TOKEN_PRIVILEGES {
                        PrivilegeCount: 1,
                        Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
                    };
                    AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None).is_ok()
                        && GetLastError() != ERROR_NOT_ALL_ASSIGNED
                };
            let _ = CloseHandle(token);
            ok
        }
    })
}

fn page_size() -> u64 {
    static SIZE: OnceLock<u64> = OnceLock::new();
    *SIZE.get_or_init(|| {
        let mut si = SYSTEM_INFO::default();
        // SAFETY: valid out pointer.
        unsafe { GetSystemInfo(&mut si) };
        u64::from(si.dwPageSize).max(4096)
    })
}

fn memory_lists() -> anyhow::Result<MemoryListInfo> {
    enable_profile_privilege();
    let mut info = MemoryListInfo::default();
    let mut ret = 0u32;
    // SAFETY: `info` is a correctly sized, writable SYSTEM_MEMORY_LIST_INFORMATION.
    let status = unsafe {
        NtQuerySystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&mut info as *mut MemoryListInfo).cast(),
            std::mem::size_of::<MemoryListInfo>() as u32,
            &mut ret,
        )
    };
    if status < 0 {
        return Err(nt_error("reading the memory lists", status));
    }
    Ok(info)
}

/// Current memory. Total and available always work; the free / standby /
/// modified split needs admin (it's `None` otherwise).
pub fn stats() -> anyhow::Result<MemoryStats> {
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: dwLength is set; valid out pointer.
    unsafe { GlobalMemoryStatusEx(&mut ms) }.context("GlobalMemoryStatusEx")?;
    let mut out = MemoryStats {
        total_bytes: ms.ullTotalPhys,
        free_bytes: None,
        standby_bytes: None,
        modified_bytes: None,
        available_bytes: ms.ullAvailPhys,
    };
    if let Ok(l) = memory_lists() {
        let page = page_size();
        let pages = |n: usize| n as u64 * page;
        out.free_bytes = Some(pages(l.zero_page_count + l.free_page_count));
        out.standby_bytes = Some(pages(l.standby_by_priority.iter().sum()));
        out.modified_bytes = Some(pages(l.modified_page_count));
    }
    Ok(out)
}

/// Empty the standby list (all priorities). Running programs keep their
/// memory; only cached file data that nothing currently holds is dropped.
pub fn purge_standby() -> anyhow::Result<()> {
    if !enable_profile_privilege() {
        bail!("emptying the standby list needs administrator rights");
    }
    let command = MEMORY_PURGE_STANDBY_LIST;
    // SAFETY: the command is a 4-byte SYSTEM_MEMORY_LIST_COMMAND.
    let status = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&command as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status < 0 {
        return Err(nt_error("emptying the standby list", status));
    }
    Ok(())
}

pub fn timer_resolution() -> anyhow::Result<TimerResolution> {
    let (mut coarsest, mut finest, mut current) = (0u32, 0u32, 0u32);
    // SAFETY: three valid out pointers.
    let status = unsafe { NtQueryTimerResolution(&mut coarsest, &mut finest, &mut current) };
    if status < 0 {
        return Err(nt_error("reading the timer resolution", status));
    }
    Ok(TimerResolution { coarsest, finest, current })
}

/// What this process currently requests (100 ns units), so a new request
/// replaces the old one instead of stacking.
static HELD: Mutex<Option<u32>> = Mutex::new(None);

/// Ask for `hns` (100 ns units, clamped to what the hardware allows) and keep
/// it until [`release_timer_resolution`] or process exit. Returns the
/// resolution the system timer is now running at.
///
/// Since Windows 10 2004 a request only speeds up the requesting process,
/// unless GlobalTimerResolutionRequests is set (Windows 11). Windows 11 also
/// ignores requests from processes without a visible window unless they opt
/// out of that throttling, which we do here.
pub fn request_timer_resolution(hns: u32) -> anyhow::Result<u32> {
    let caps = timer_resolution()?;
    let want = hns.clamp(caps.finest, caps.coarsest);
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = held.take() {
        let mut cur = 0u32;
        // SAFETY: valid out pointer.
        unsafe { NtSetTimerResolution(old, 0, &mut cur) };
    }
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    };
    // SAFETY: `state` is a PROCESS_POWER_THROTTLING_STATE of the given size.
    // Fails harmlessly on Windows 10, which doesn't have this throttling.
    let _ = unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    };
    let mut current = 0u32;
    // SAFETY: valid out pointer.
    let status = unsafe { NtSetTimerResolution(want, 1, &mut current) };
    if status < 0 {
        return Err(nt_error("setting the timer resolution", status));
    }
    *held = Some(want);
    Ok(current)
}

/// Drop this process's timer resolution request, if it holds one.
pub fn release_timer_resolution() {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = held.take() {
        let mut cur = 0u32;
        // SAFETY: valid out pointer.
        unsafe { NtSetTimerResolution(old, 0, &mut cur) };
    }
}

/// Time `samples` calls to `Sleep(1)`. (Not `std::thread::sleep`, which uses a
/// high-resolution waitable timer and ignores the timer resolution.)
pub fn measure_sleep(samples: u32) -> Option<SleepMeasurement> {
    let mut out = Vec::with_capacity(samples as usize);
    for _ in 0..samples {
        let t = Instant::now();
        // SAFETY: trivial.
        unsafe { Sleep(1) };
        out.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    summarize(&out)
}
