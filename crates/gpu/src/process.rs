//! "Is the process that wrote the crash guard still running?"

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const STILL_ACTIVE: u32 = 259;

    fn start_time(h: HANDLE) -> Option<u64> {
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) }.ok()?;
        Some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
    }

    pub fn current_start_time() -> Option<u64> {
        start_time(unsafe { GetCurrentProcess() })
    }

    pub fn is_alive(pid: u32, expected_start: Option<u64>) -> bool {
        if pid == 0 {
            return false;
        }
        // Access denied / invalid pid: either gone or a protected process
        // that reused the pid, which can't be us. Treat as not running.
        let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            return false;
        };
        let mut code = 0u32;
        let mut alive = unsafe { GetExitCodeProcess(h, &mut code) }.is_ok() && code == STILL_ACTIVE;
        if alive {
            if let (Some(want), Some(got)) = (expected_start, start_time(h)) {
                alive = want == got;
            }
        }
        unsafe {
            let _ = CloseHandle(h);
        }
        alive
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn current_start_time() -> Option<u64> {
        None
    }
    pub fn is_alive(_pid: u32, _start: Option<u64>) -> bool {
        false
    }
}

pub use imp::{current_start_time, is_alive};
