//! Reading what the PC is doing, and putting it to sleep.
//!
//! Nothing here opens a handle to another process. Process names come from
//! a ToolHelp snapshot, window titles from the window manager (without
//! sending the window a message, so a hung app can't stall us), sound from
//! the audio mixer's session list and input idle time from the input queue.

use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LUID};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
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
