//! Reading what the PC is doing, efficiency mode, and putting the PC to sleep.
//!
//! Activity detection opens no handle to another process. Process names come from
//! a ToolHelp snapshot, window titles from the window manager (without
//! sending the window a message, so a hung app can't stall us), sound from
//! the audio mixer's session list and input idle time from the input queue.
//! Efficiency mode opens background apps with query and set-information
//! rights only (never anything that could read a process's memory).

use windows::core::{Interface, BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, LUID, MAX_PATH};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TokenElevation, LUID_AND_ATTRIBUTES,
    SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetPriorityClass, GetProcessTimes, OpenProcess, OpenProcessToken, ProcessPowerThrottling,
    QueryFullProcessImageNameW, SetPriorityClass, SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS,
    IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_ACCESS_RIGHTS, PROCESS_CREATION_FLAGS, PROCESS_NAME_WIN32,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowThreadProcessId, InternalGetWindowText, IsWindowVisible, GW_OWNER,
};

use crate::Sample;

/// Peak level above which an audio session counts as playing sound.
const AUDIBLE: f32 = 0.0001;

pub fn sample() -> Sample {
    Sample {
        processes: leantune_profiles::process_snapshot(),
        windows: titled_windows(),
        audible: audible_pids(),
        input_idle_secs: input_idle_secs(),
    }
}

/// `(pid, title)` of every visible, titled, unowned top-level window that
/// isn't cloaked (on another virtual desktop or a suspended Store app).
fn titled_windows() -> Vec<(u32, String)> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Vec passed below, alive for the call.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<(u32, String)>) };
        // SAFETY: plain queries on a window handle from EnumWindows.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                return BOOL(1);
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                return BOOL(1);
            }
            let mut buf = [0u16; 512];
            // Reads the title the window manager keeps; never messages the window.
            let len = InternalGetWindowText(hwnd, &mut buf);
            if len <= 0 {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            out.push((pid, String::from_utf16_lossy(&buf[..len as usize])));
        }
        BOOL(1)
    }
    let mut out: Vec<(u32, String)> = Vec::new();
    // SAFETY: the callback only touches `out`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(cb), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// Pids of every app playing sound on any output device right now.
fn audible_pids() -> Vec<u32> {
    // SAFETY: balanced with CoUninitialize below when it succeeded.
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let pids = read_sessions().unwrap_or_else(|e| {
        log::debug!("sleep: could not read audio sessions: {e}");
        Vec::new()
    });
    if init.is_ok() {
        // SAFETY: pairs the successful CoInitializeEx on this thread.
        unsafe { CoUninitialize() };
    }
    pids
}

fn read_sessions() -> windows::core::Result<Vec<u32>> {
    let mut pids = Vec::new();
    // SAFETY: COM calls on interfaces we own; all are released when dropped.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let Ok(device) = list.Item(i) else { continue };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
            for j in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(j) else { continue };
                if session.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let loud = session
                    .cast::<IAudioMeterInformation>()
                    .and_then(|m| m.GetPeakValue())
                    .is_ok_and(|peak| peak > AUDIBLE);
                if !loud {
                    continue;
                }
                if let Ok(pid) = session.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()) {
                    if pid != 0 && !pids.contains(&pid) {
                        pids.push(pid);
                    }
                }
            }
        }
    }
    Ok(pids)
}

fn input_idle_secs() -> u64 {
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: cbSize is set; writes into a struct we own.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return 0;
    }
    // SAFETY: no arguments. Both are 32-bit tick counts, so wrapping_sub
    // gives the right answer across the 49-day wrap.
    let now = unsafe { GetTickCount() };
    u64::from(now.wrapping_sub(info.dwTime)) / 1000
}

/// Windows' own sleep (not hibernate). Needs the shutdown privilege, which
/// every user has but which has to be switched on for the process first.
pub fn suspend() -> anyhow::Result<()> {
    struct Token(HANDLE);
    impl Drop for Token {
        fn drop(&mut self) {
            // SAFETY: we own the handle.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
    // SAFETY: plain calls; the token handle is closed by the guard.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let token = Token(token);
        let mut luid = LUID::default();
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid)?;
        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        AdjustTokenPrivileges(token.0, false, Some(&privileges), 0, None, None)?;
        if !SetSuspendState(false, false, false) {
            return Err(windows::core::Error::from_win32().into());
        }
    }
    Ok(())
}

// ---- efficiency mode -----------------------------------------------------------

/// Closes the handle when dropped.
struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Owned> {
    // SAFETY: plain call; the handle is owned by the returned guard.
    unsafe { OpenProcess(access, false, pid) }.ok().map(Owned)
}

fn session_of(pid: u32) -> u32 {
    let mut s = u32::MAX;
    // SAFETY: valid out pointer.
    if unsafe { ProcessIdToSessionId(pid, &mut s) }.is_err() {
        return u32::MAX;
    }
    s
}

pub fn current_session() -> u32 {
    session_of(std::process::id())
}

fn image_path(h: &Owned) -> Option<String> {
    let mut buf = vec![0u16; MAX_PATH as usize * 4];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` holds `len` UTF-16 units.
    unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn elevated(h: &Owned) -> bool {
    let mut token = HANDLE::default();
    // SAFETY: valid out pointer; the token is closed by the guard.
    if unsafe { OpenProcessToken(h.0, TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let token = Owned(token);
    let mut e = TOKEN_ELEVATION::default();
    let mut ret = 0u32;
    // SAFETY: `e` is a TOKEN_ELEVATION of the given size.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&mut e as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
    }
    .is_ok()
        && e.TokenIsElevated != 0
}

/// Every process, with what efficiency mode needs. Query rights only, never
/// memory-read: anti-cheat watches for handles that could read a game.
pub fn scan_processes() -> Vec<crate::eco::Proc> {
    // SAFETY: plain snapshot handle, closed by the guard.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let snap = Owned(snap);
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut out = Vec::new();
    // SAFETY: `entry.dwSize` is set; `snap` is valid.
    let mut ok = unsafe { Process32FirstW(snap.0, &mut entry) }.is_ok();
    while ok {
        let pid = entry.th32ProcessID;
        let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        let mut p = crate::eco::Proc {
            pid,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&entry.szExeFile[..len]),
            path: None,
            session: session_of(pid),
            elevated: false,
        };
        if let Some(h) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            p.path = image_path(&h);
            p.elevated = elevated(&h);
        }
        out.push(p);
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap.0, &mut entry) }.is_ok();
    }
    out
}

/// Pids that own a window you can see.
pub fn windowed_pids() -> std::collections::HashSet<u32> {
    titled_windows().into_iter().map(|(pid, _)| pid).collect()
}

const ECO_VERSION: u32 = 1;
const EXECUTION_SPEED: u32 = 0x1;

fn created(h: &Owned) -> Option<u64> {
    let (mut c, mut e, mut k, mut u) =
        (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: valid handle and out pointers.
    unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) }.ok()?;
    Some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
}

fn set_eco(h: &Owned, on: bool) -> windows::core::Result<()> {
    // ControlMask 0 hands the decision back to Windows (its default).
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: ECO_VERSION,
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

/// Efficiency mode for one process: EcoQoS and below-normal priority.
/// Processes already at idle or below-normal priority keep their priority.
pub fn throttle(pid: u32, name: &str) -> anyhow::Result<crate::eco::Throttled> {
    let h = open(pid, PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION)
        .ok_or_else(|| anyhow::anyhow!("can't open {name} ({pid})"))?;
    let created = created(&h).ok_or_else(|| anyhow::anyhow!("can't read {name}'s start time"))?;
    // SAFETY: valid handle with query access.
    let priority_class = unsafe { GetPriorityClass(h.0) };
    if priority_class == 0 {
        anyhow::bail!("can't read {name}'s priority");
    }
    set_eco(&h, true).map_err(|e| anyhow::anyhow!("efficiency mode for {name}: {e}"))?;
    if priority_class == NORMAL_PRIORITY_CLASS.0 {
        // SAFETY: valid handle with set access.
        if let Err(e) = unsafe { SetPriorityClass(h.0, BELOW_NORMAL_PRIORITY_CLASS) } {
            let _ = set_eco(&h, false);
            anyhow::bail!("priority for {name}: {e}");
        }
    }
    Ok(crate::eco::Throttled { pid, name: name.to_string(), created, priority_class })
}

/// Put one process back. One that has exited, or a pid that now belongs to
/// another process, is left alone (Ok).
pub fn unthrottle(t: &crate::eco::Throttled) -> anyhow::Result<()> {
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
