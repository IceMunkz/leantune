//! Swap a process that has hosted the window for a fresh tray-only one.
//!
//! A process that has created a WebView2 window keeps ~25 MB of private
//! memory after the window is destroyed (the WebView2 loader, COM objects, the
//! heap the page data came through). A fresh `--background` process sits at
//! ~4 MB. So when the window closes in background mode and nothing is in
//! progress, we start a replacement and let this process exit normally.
//!
//! The replacement inherits our elevation (no UAC prompt). It waits for this
//! process to exit before it claims the single-instance lock; otherwise it
//! would just hand its arguments to us and quit.

use std::sync::atomic::Ordering;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;

use crate::state::AppState;
use crate::BACKGROUND_FLAG;

pub const RESTARTED_FROM_FLAG: &str = "--restarted-from";

/// How long a replacement waits for its predecessor to exit.
const WAIT_FOR_PREDECESSOR: Duration = Duration::from_secs(15);

fn is_busy<T>(m: &Mutex<T>) -> bool {
    matches!(m.try_lock(), Err(TryLockError::WouldBlock))
}

/// Why this process must stay resident instead of being swapped, if anything.
/// Swapping would drop what only this process knows (what an active game
/// profile changed) or cut an operation short.
fn blocker(st: &AppState) -> Option<&'static str> {
    if st.in_flight.load(Ordering::SeqCst) > 0 {
        return Some("a command is still running");
    }
    if is_busy(&st.engine) {
        return Some("the tweak engine is busy");
    }
    match st.active.try_lock() {
        Ok(active) if !active.is_empty() => return Some("a game profile is active"),
        Err(TryLockError::WouldBlock) => return Some("a game profile is changing"),
        _ => {}
    }
    if st.boost.is_active() != Some(false) {
        return Some("Boost is on");
    }
    if st.sleep.is_active() != Some(false) {
        return Some("Sleep mode is on");
    }
    // The GPU crash guard is tied to this process id. A replacement would see
    // it at startup, think we crashed, and reset the user's overclock.
    if leantune_gpu::default_guard_path().exists() {
        return Some("a GPU overclock is active");
    }
    None
}

/// Start a fresh tray-only replacement. Returns true if it was started, in
/// which case the caller lets this process exit; false = stay resident.
pub fn spawn_replacement(st: &AppState) -> bool {
    if let Some(why) = blocker(st) {
        log::info!("window closed; staying resident because {why}");
        return false;
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            log::warn!("can't find our own exe to restart: {e}");
            return false;
        }
    };
    let pid = std::process::id().to_string();
    match std::process::Command::new(exe)
        .args([BACKGROUND_FLAG, RESTARTED_FROM_FLAG, pid.as_str()])
        .spawn()
    {
        Ok(child) => {
            log::info!("window closed; handing the tray over to a fresh process (pid {})", child.id());
            true
        }
        Err(e) => {
            log::warn!("could not start the tray replacement: {e}");
            false
        }
    }
}

/// The predecessor's pid when this process was started by [`spawn_replacement`].
pub fn predecessor() -> Option<u32> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == RESTARTED_FROM_FLAG {
            return args.next().and_then(|p| p.parse().ok());
        }
    }
    None
}

/// In a replacement process: wait for the old one to exit. Call before the
/// Tauri builder (the single-instance plugin) runs.
pub fn wait_for_predecessor() {
    if let Some(pid) = predecessor() {
        wait_for_exit(pid, WAIT_FOR_PREDECESSOR);
    }
}

#[cfg(windows)]
fn wait_for_exit(pid: u32, timeout: Duration) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    // SAFETY: plain Win32 calls on a handle we own and close.
    unsafe {
        // Err = it's already gone (or not ours to wait on): nothing to wait for.
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            if WaitForSingleObject(handle, millis) != WAIT_OBJECT_0 {
                log::warn!("previous Leantune process {pid} did not exit within {timeout:?}");
            }
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32, _timeout: Duration) {}
