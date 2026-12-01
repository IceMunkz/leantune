//! Native calls. The memory-list and timer functions are undocumented ntdll
//! exports that RAMMap, Process Hacker and the timer resolution tools all use;
//! their layouts have been stable since Windows Vista.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use anyhow::{bail, Context};
use windows::core::{w, PCWSTR};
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

use crate::{summarize, CleanAreas, CleanReport, MemoryStats, SleepMeasurement, TimerResolution};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret_len: *mut u32) -> i32;
    fn NtSetSystemInformation(class: u32, info: *const c_void, len: u32) -> i32;
    fn NtQueryTimerResolution(coarsest: *mut u32, finest: *mut u32, current: *mut u32) -> i32;
    fn NtSetTimerResolution(desired: u32, set: u8, current: *mut u32) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn SetSystemFileCacheSize(minimum: usize, maximum: usize, flags: u32) -> i32;
}

const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
const MEMORY_EMPTY_WORKING_SETS: u32 = 2;
const MEMORY_FLUSH_MODIFIED_LIST: u32 = 3;
const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;
const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: u32 = 130;
const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION: u32 = 155;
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
    *ENABLED.get_or_init(|| enable_privilege(w!("SeProfileSingleProcessPrivilege")))
}

/// SeIncreaseQuotaPrivilege: needed to shrink the system file cache.
fn enable_quota_privilege() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| enable_privilege(w!("SeIncreaseQuotaPrivilege")))
}

fn enable_privilege(name: PCWSTR) -> bool {
    {
        // SAFETY: plain Win32 calls with valid pointers; the token handle is closed.
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)
                .is_err()
            {
                return false;
            }
            let mut luid = LUID::default();
            let ok = LookupPrivilegeValueW(None, name, &mut luid)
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
    }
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

fn memory_command(command: u32, what: &str) -> anyhow::Result<()> {
    // SAFETY: the command is a 4-byte SYSTEM_MEMORY_LIST_COMMAND.
    let status = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&command as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status < 0 {
        return Err(nt_error(what, status));
    }
    Ok(())
}

/// MEMORY_COMBINE_INFORMATION_EX.
#[repr(C)]
#[derive(Default)]
struct CombineInfo {
    handle: usize,
    pages_combined: usize,
    flags: u32,
}

/// Run the chosen clean-up steps, in the order Windows' own memory tools
/// use: working sets first (their pages go to the standby/modified lists),
/// then the file cache, then the lists themselves. Returns how much more
/// memory is available afterwards. Needs admin.
pub fn clean(areas: &CleanAreas) -> CleanReport {
    let before = stats().map(|s| s.available_bytes).unwrap_or(0);
    let mut report = CleanReport::default();
    let profile = enable_profile_privilege();
    let mut step = |name: &str, r: anyhow::Result<()>| match r {
        Ok(()) => report.done.push(name.to_string()),
        Err(e) => report.failed.push(format!("{name}: {e:#}")),
    };
    let need_admin = || -> anyhow::Result<()> {
        if profile {
            Ok(())
        } else {
            bail!("needs administrator rights")
        }
    };
    if areas.working_sets {
        step("working sets", need_admin().and_then(|_| memory_command(MEMORY_EMPTY_WORKING_SETS, "trimming working sets")));
    }
    if areas.system_cache {
        let r = if enable_quota_privilege() {
            // SAFETY: (SIZE_T)-1 for both limits asks Windows to trim the cache.
            if unsafe { SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) } != 0 {
                Ok(())
            } else {
                Err(anyhow::anyhow!("SetSystemFileCacheSize failed: {}", std::io::Error::last_os_error()))
            }
        } else {
            Err(anyhow::anyhow!("needs administrator rights"))
        };
        step("system file cache", r);
    }
    if areas.modified_list {
        step("modified page list", need_admin().and_then(|_| memory_command(MEMORY_FLUSH_MODIFIED_LIST, "flushing the modified list")));
    }
    if areas.standby_all {
        step("standby list", need_admin().and_then(|_| memory_command(MEMORY_PURGE_STANDBY_LIST, "emptying the standby list")));
    } else if areas.standby_low {
        step(
            "low-priority standby list",
            need_admin().and_then(|_| memory_command(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST, "emptying the low-priority standby list")),
        );
    }
    if areas.combine_pages {
        let mut info = CombineInfo::default();
        // SAFETY: `info` is a MEMORY_COMBINE_INFORMATION_EX of the given size.
        let status = unsafe {
            NtSetSystemInformation(
                SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION,
                (&mut info as *mut CombineInfo).cast(),
                std::mem::size_of::<CombineInfo>() as u32,
            )
        };
        step("combine memory pages", if status < 0 { Err(nt_error("combining pages", status)) } else { Ok(()) });
    }
    if areas.registry_cache {
        // SAFETY: no input buffer.
        let status = unsafe { NtSetSystemInformation(SYSTEM_REGISTRY_RECONCILIATION_INFORMATION, std::ptr::null(), 0) };
        step("registry cache", if status < 0 { Err(nt_error("flushing the registry cache", status)) } else { Ok(()) });
    }
    let after = stats().map(|s| s.available_bytes).unwrap_or(before);
    report.freed_bytes = after.saturating_sub(before);
    report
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
