//! Native calls: process and window enumeration, closing and relaunching
//! apps, stopping and starting services.

use std::collections::HashSet;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_NOT_ACTIVE, HANDLE, HWND,
    LPARAM, MAX_PATH, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TokenElevation, TokenPrimary, TOKEN_ACCESS_MASK,
    TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    StartServiceW, ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT,
    SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_START,
    SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32, SERVICE_ACTIVE,
};
use windows::Win32::System::Threading::{
    CreateProcessW, CreateProcessWithTokenW, GetCurrentProcess, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, CREATE_PROCESS_LOGON_FLAGS,
    PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, STARTUPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, GWL_EXSTYLE, GW_OWNER, WM_CLOSE, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

use crate::{AppGroup, ClosedApp, ProcInfo, ServiceInfo};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryInformationProcess(h: HANDLE, class: u32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
}
const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;

/// Closes the handle when dropped.
struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn open(pid: u32, access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS) -> Option<Owned> {
    // SAFETY: plain call; the handle is owned by the returned guard.
    unsafe { OpenProcess(access, false, pid) }.ok().map(Owned)
}

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub fn current_session() -> u32 {
    session_of(std::process::id())
}

fn session_of(pid: u32) -> u32 {
    let mut s = u32::MAX;
    // SAFETY: valid out pointer.
    if unsafe { ProcessIdToSessionId(pid, &mut s) }.is_err() {
        return u32::MAX;
    }
    s
}

fn image_path(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; MAX_PATH as usize * 4];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` holds `len` UTF-16 units.
    unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn private_bytes(h: HANDLE) -> u64 {
    let mut c = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: the EX struct starts with PROCESS_MEMORY_COUNTERS; cb is set.
    let ok = unsafe {
        GetProcessMemoryInfo(h, (&mut c as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(), c.cb)
    }
    .is_ok();
    if ok {
        c.PrivateUsage as u64
    } else {
        0
    }
}

fn token_elevated(process: HANDLE) -> bool {
    let mut token = HANDLE::default();
    // SAFETY: valid out pointer; the token is closed by the guard.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let _t = Owned(token);
    let mut e = TOKEN_ELEVATION::default();
    let mut ret = 0u32;
    // SAFETY: `e` is a TOKEN_ELEVATION of the given size.
    unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut e as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
    }
    .is_ok()
        && e.TokenIsElevated != 0
}

/// A top-level window the user can see: visible, not owned (dialogs), not a
/// tool window, titled and not cloaked (other virtual desktops, suspended
/// Store apps).
fn is_user_window(hwnd: HWND) -> bool {
    // SAFETY: plain queries on a window handle from EnumWindows.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return false;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        if GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        cloaked == 0
    }
}

/// (window, owning pid) for every user-visible top-level window.
fn user_windows() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Vec passed below, alive for the call.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<(HWND, u32)>) };
        if is_user_window(hwnd) {
            let mut pid = 0u32;
            // SAFETY: valid out pointer.
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            out.push((hwnd, pid));
        }
        BOOL(1)
    }
    let mut out: Vec<(HWND, u32)> = Vec::new();
    // SAFETY: the callback only touches `out`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(cb), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// Every process, with the details Boost needs.
pub fn scan_processes() -> Vec<ProcInfo> {
    let windowed: HashSet<u32> = user_windows().into_iter().map(|(_, pid)| pid).collect();
    // SAFETY: plain snapshot handle, closed by the guard.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let _snap = Owned(snap);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    let mut console_cache: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    // SAFETY: `entry.dwSize` is set; `snap` is valid.
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) }.is_ok();
    while ok {
        let pid = entry.th32ProcessID;
        let mut info = ProcInfo {
            pid,
            parent: entry.th32ParentProcessID,
            name: wide_to_string(&entry.szExeFile),
            path: None,
            session: session_of(pid),
            private_bytes: 0,
            has_window: windowed.contains(&pid),
            elevated: false,
            console: false,
        };
        // Query rights only, never memory-read: anti-cheat (EAC, BattlEye,
        // Vanguard) watches for handles to the game that can read its memory.
        // Path, private bytes and elevation all work with this right alone.
        if let Some(h) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            info.path = image_path(h.0);
            info.private_bytes = private_bytes(h.0);
            info.elevated = token_elevated(h.0);
        }
        if let Some(path) = &info.path {
            info.console = *console_cache.entry(path.clone()).or_insert_with(|| is_console_exe(path));
        }
        out.push(info);
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap, &mut entry) }.is_ok();
    }
    out
}

/// True if the exe's PE header says it's a console program.
fn is_console_exe(path: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let read = || -> std::io::Result<u16> {
        let mut f = std::fs::File::open(path)?;
        let mut b4 = [0u8; 4];
        f.seek(SeekFrom::Start(0x3C))?;
        f.read_exact(&mut b4)?;
        let pe = u64::from(u32::from_le_bytes(b4));
        // Signature (4) + COFF header (20) + Subsystem at offset 68 of the optional header.
        f.seek(SeekFrom::Start(pe + 4 + 20 + 68))?;
        let mut b2 = [0u8; 2];
        f.read_exact(&mut b2)?;
        Ok(u16::from_le_bytes(b2))
    };
    const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
    read().is_ok_and(|s| s == IMAGE_SUBSYSTEM_WINDOWS_CUI)
}

fn command_line_of(pid: u32) -> Option<String> {
    let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut needed = 0u32;
    // SAFETY: size query; a null buffer of length 0 is allowed.
    unsafe { NtQueryInformationProcess(h.0, PROCESS_COMMAND_LINE_INFORMATION, std::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 || needed > 1 << 20 {
        return None;
    }
    // u64 storage keeps the UNICODE_STRING header aligned.
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `needed` bytes.
    let status = unsafe {
        NtQueryInformationProcess(h.0, PROCESS_COMMAND_LINE_INFORMATION, buf.as_mut_ptr().cast(), needed, &mut needed)
    };
    if status < 0 {
        return None;
    }
    #[repr(C)]
    struct UnicodeString {
        length: u16,
        _max: u16,
        buffer: *const u16,
    }
    // SAFETY: the call wrote a UNICODE_STRING whose buffer points into `buf`.
    let s = unsafe { &*(buf.as_ptr() as *const UnicodeString) };
    if s.buffer.is_null() || s.length == 0 {
        return None;
    }
    // SAFETY: `length` bytes at `buffer`, inside `buf`.
    let chars = unsafe { std::slice::from_raw_parts(s.buffer, s.length as usize / 2) };
    Some(String::from_utf16_lossy(chars))
}

fn wait_exit(pid: u32, timeout: Duration) -> bool {
    let Some(h) = open(pid, PROCESS_SYNCHRONIZE) else { return true };
    let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: valid handle.
    let r = unsafe { WaitForSingleObject(h.0, millis) };
    r != WAIT_TIMEOUT
}

fn terminate(pid: u32) {
    if let Some(h) = open(pid, PROCESS_TERMINATE) {
        // SAFETY: valid handle with PROCESS_TERMINATE.
        let _ = unsafe { TerminateProcess(h.0, 0) };
    }
}

/// Close an app. One with an open window is asked to close (like clicking
/// X), so it can save or refuse; a background app is ended. Returns what's
/// needed to start it again.
pub fn close_app(g: &AppGroup) -> anyhow::Result<ClosedApp> {
    let path = g.path.clone().context("its location is unknown")?;
    let command_line = g.root_pids.first().and_then(|&pid| command_line_of(pid));
    if g.has_window {
        let pids: HashSet<u32> = g.pids.iter().copied().collect();
        for (hwnd, pid) in user_windows() {
            if pids.contains(&pid) {
                // SAFETY: posting a message to a live window handle.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        for &pid in &g.root_pids {
            let left = deadline.saturating_duration_since(Instant::now());
            if !wait_exit(pid, left) {
                bail!("it is still open (it may be asking to save something)");
            }
        }
    } else {
        for &pid in g.root_pids.iter().chain(g.pids.iter().filter(|p| !g.root_pids.contains(p))) {
            terminate(pid);
        }
        for &pid in &g.root_pids {
            if !wait_exit(pid, Duration::from_secs(3)) {
                bail!("it didn't exit");
            }
        }
    }
    Ok(ClosedApp {
        name: g.name.clone(),
        path,
        command_line,
        relaunch: !g.packaged,
    })
}

fn explorer_pid(session: u32) -> Option<u32> {
    crate::win::scan_names()
        .into_iter()
        .find(|(pid, name)| name.eq_ignore_ascii_case("explorer.exe") && session_of(*pid) == session)
        .map(|(pid, _)| pid)
}

/// (pid, exe name) only: cheap.
fn scan_names() -> Vec<(u32, String)> {
    // SAFETY: plain snapshot handle, closed by the guard.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let _snap = Owned(snap);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    // SAFETY: as in scan_processes.
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) }.is_ok();
    while ok {
        out.push((entry.th32ProcessID, wide_to_string(&entry.szExeFile)));
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap, &mut entry) }.is_ok();
    }
    out
}

/// Start a closed app again, as you (not as administrator, even though
/// Leantune is elevated): it runs with Explorer's token.
pub fn relaunch(app: &ClosedApp) -> anyhow::Result<()> {
    if !app.relaunch {
        return Ok(());
    }
    let cmd = app.command_line.clone().unwrap_or_else(|| format!("\"{}\"", app.path));
    let mut cmd_w: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
    let dir = std::path::Path::new(&app.path).parent().map(|d| HSTRING::from(d.as_os_str()));
    let dir_p = dir.as_ref().map(|d| PCWSTR(d.as_ptr())).unwrap_or(PCWSTR::null());
    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();

    // SAFETY: GetCurrentProcess is a pseudo handle.
    let elevated = token_elevated(unsafe { GetCurrentProcess() });
    if elevated {
        let explorer = explorer_pid(current_session()).context("Explorer isn't running")?;
        let h = open(explorer, PROCESS_QUERY_LIMITED_INFORMATION).context("can't open Explorer")?;
        let mut token = HANDLE::default();
        // SAFETY: valid out pointers; tokens are closed by guards.
        unsafe {
            OpenProcessToken(h.0, TOKEN_ACCESS_MASK(0x0002 | 0x0008 | 0x0001), &mut token)
                .context("reading Explorer's token")?;
            let _t = Owned(token);
            let mut primary = HANDLE::default();
            DuplicateTokenEx(token, TOKEN_ACCESS_MASK(0x02000000), None, SecurityImpersonation, TokenPrimary, &mut primary)
                .context("copying Explorer's token")?;
            let _p = Owned(primary);
            CreateProcessWithTokenW(
                primary,
                CREATE_PROCESS_LOGON_FLAGS(0),
                PCWSTR::null(),
                Some(PWSTR(cmd_w.as_mut_ptr())),
                PROCESS_CREATION_FLAGS(0),
                None,
                dir_p,
                &si,
                &mut pi,
            )
            .with_context(|| format!("starting {}", app.name))?;
        }
    } else {
        // SAFETY: valid, NUL-terminated mutable command line and out pointers.
        unsafe {
            CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(cmd_w.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS(0),
                None,
                dir_p,
                &si,
                &mut pi,
            )
            .with_context(|| format!("starting {}", app.name))?;
        }
    }
    // SAFETY: handles returned by CreateProcess*.
    unsafe {
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    Ok(())
}

/// Running services.
pub fn scan_services() -> Vec<ServiceInfo> {
    // SAFETY: plain SCM calls; handles closed by guards.
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) else {
            return Vec::new();
        };
        let scm = Sc(scm);
        let mut buf: Vec<u64> = vec![0; 32 * 1024];
        let mut out = Vec::new();
        let mut resume = 0u32;
        loop {
            let mut needed = 0u32;
            let mut count = 0u32;
            let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len() * 8);
            let r = EnumServicesStatusExW(
                scm.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                Some(bytes),
                &mut needed,
                &mut count,
                Some(&mut resume),
                PCWSTR::null(),
            );
            let more = matches!(&r, Err(e) if e.code() == ERROR_MORE_DATA.to_hresult());
            if r.is_err() && !more {
                break;
            }
            let entries = std::slice::from_raw_parts(buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), count as usize);
            for e in entries {
                let name = e.lpServiceName.to_string().unwrap_or_default();
                if name.is_empty() {
                    continue;
                }
                out.push(ServiceInfo {
                    class: crate::service_class(&name),
                    display_name: e.lpDisplayName.to_string().unwrap_or_else(|_| name.clone()),
                    accepts_stop: e.ServiceStatusProcess.dwControlsAccepted & SERVICE_ACCEPT_STOP != 0,
                    name,
                });
            }
            if !more {
                break;
            }
            if needed as usize > buf.len() * 8 {
                buf = vec![0; (needed as usize).div_ceil(8)];
            }
        }
        out.sort_by_key(|s| s.display_name.to_lowercase());
        out
    }
}

fn open_service(name: &str, access: u32) -> anyhow::Result<(Sc, Sc)> {
    let name_w = HSTRING::from(name);
    // SAFETY: plain SCM calls; handles are owned by the guards.
    unsafe {
        let scm = Sc(OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT).context("opening the service manager")?);
        let svc = Sc(OpenServiceW(scm.0, PCWSTR(name_w.as_ptr()), access).with_context(|| format!("opening {name}"))?);
        Ok((scm, svc))
    }
}

/// Stop a service and wait (up to 15 s) until it has stopped.
pub fn stop_service(name: &str) -> anyhow::Result<()> {
    let (_scm, svc) = open_service(name, SERVICE_STOP | SERVICE_QUERY_STATUS)?;
    let mut status = SERVICE_STATUS::default();
    // SAFETY: valid service handle and out pointer.
    match unsafe { ControlService(svc.0, SERVICE_CONTROL_STOP, &mut status) } {
        Ok(()) => {}
        Err(e) if e.code() == ERROR_SERVICE_NOT_ACTIVE.to_hresult() => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("stopping {name}")),
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        // SAFETY: as above.
        if unsafe { QueryServiceStatus(svc.0, &mut status) }.is_ok() && status.dwCurrentState == SERVICE_STOPPED {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    bail!("{name} didn't stop within 15 s")
}

pub fn start_service(name: &str) -> anyhow::Result<()> {
    let (_scm, svc) = open_service(name, SERVICE_START | SERVICE_QUERY_STATUS)?;
    // SAFETY: valid service handle; no arguments.
    match unsafe { StartServiceW(svc.0, None) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => Ok(()),
        Err(e) => Err(e).with_context(|| format!("starting {name}")),
    }
}

// ---- efficiency mode ---------------------------------------------------------

mod eco {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{
        GetPriorityClass, GetProcessTimes, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
        BELOW_NORMAL_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };

    use super::{open, Owned};
    use crate::Throttled;

    const VERSION: u32 = 1;
    const EXECUTION_SPEED: u32 = 0x1;

    fn created(h: &Owned) -> Option<u64> {
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: valid handle and out pointers.
        unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) }.ok()?;
        Some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
    }

    fn set_eco(h: &Owned, on: bool) -> windows::core::Result<()> {
        // ControlMask 0 hands the decision back to Windows (its default).
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: VERSION,
            ControlMask: if on { EXECUTION_SPEED } else { 0 },
            StateMask: if on { EXECUTION_SPEED } else { 0 },
        };
        // SAFETY: `state` is a PROCESS_POWER_THROTTLING_STATE of the given size.
        unsafe {
            SetProcessInformation(
                h.0,
                ProcessPowerThrottling,
                &state as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        }
    }

    /// Efficiency mode for one process: EcoQoS (Windows runs it on efficient
    /// cores at lower clocks) and below-normal priority. Processes already at
    /// idle or below-normal priority keep their priority.
    pub fn throttle(pid: u32, name: &str) -> anyhow::Result<Throttled> {
        let h = open(pid, PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION)
            .ok_or_else(|| anyhow::anyhow!("can't open {name} ({pid})"))?;
        let created = created(&h).ok_or_else(|| anyhow::anyhow!("can't read {name}'s start time"))?;
        // SAFETY: valid handle with query access.
        let priority_class = unsafe { GetPriorityClass(h.0) };
        if priority_class == 0 {
            anyhow::bail!("can't read {name}'s priority");
        }
        set_eco(&h, true).map_err(|e| anyhow::anyhow!("efficiency mode for {name}: {e}"))?;
        let lower = priority_class == NORMAL_PRIORITY_CLASS.0;
        if lower {
            // SAFETY: valid handle with set access.
            if let Err(e) = unsafe { SetPriorityClass(h.0, BELOW_NORMAL_PRIORITY_CLASS) } {
                let _ = set_eco(&h, false);
                anyhow::bail!("priority for {name}: {e}");
            }
        }
        Ok(Throttled { pid, name: name.to_string(), created, priority_class })
    }

    /// Put one process back. A process that has exited, or a pid that now
    /// belongs to another process, is left alone (Ok).
    pub fn unthrottle(t: &Throttled) -> anyhow::Result<()> {
        let Some(h) = open(t.pid, PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION) else {
            return Ok(());
        };
        if created(&h) != Some(t.created) {
            return Ok(());
        }
        set_eco(&h, false).map_err(|e| anyhow::anyhow!("{}: {e}", t.name))?;
        // SAFETY: valid handle with query access.
        let now = unsafe { GetPriorityClass(h.0) };
        // Only undo our own change: if the app changed its priority since, keep it.
        if now == BELOW_NORMAL_PRIORITY_CLASS.0 && t.priority_class != now && t.priority_class != IDLE_PRIORITY_CLASS.0 {
            // SAFETY: valid handle with set access.
            unsafe { SetPriorityClass(h.0, PROCESS_CREATION_FLAGS(t.priority_class)) }
                .map_err(|e| anyhow::anyhow!("{}: {e}", t.name))?;
        }
        Ok(())
    }
}
pub use eco::{throttle, unthrottle};
