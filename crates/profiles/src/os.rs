//! Process queries and priority changes (Windows).

use crate::Priority;

/// What we could learn about a pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// False only when we know the process is gone.
    pub alive: bool,
    /// Exe file name (e.g. "cs2.exe") if it could be read.
    pub exe: Option<String>,
}

#[cfg(windows)]
mod imp {
    use super::Probe;
    use crate::Priority;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetPriorityClass, OpenProcess, QueryFullProcessImageNameW,
        SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };

    const STILL_ACTIVE: u32 = 259;

    /// Closes the handle on drop.
    struct Owned(HANDLE);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: we own this handle and close it exactly once.
                let _ = unsafe { CloseHandle(self.0) };
            }
        }
    }

    fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> windows::core::Result<Owned> {
        // SAFETY: plain FFI call; the returned handle is owned by `Owned`.
        unsafe { OpenProcess(access, false, pid) }.map(Owned)
    }

    fn file_name_of(path: &str) -> String {
        path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
    }

    pub fn probe(pid: u32) -> Probe {
        let h = match open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            Ok(h) => h,
            Err(e) => {
                // ERROR_INVALID_PARAMETER: no such process. Anything else
                // (e.g. access denied): it exists, we just can't look inside.
                let gone = e.code() == ERROR_INVALID_PARAMETER.to_hresult();
                return Probe {
                    alive: !gone,
                    exe: None,
                };
            }
        };
        let mut code = 0u32;
        // SAFETY: valid handle, valid out pointer.
        let alive = match unsafe { GetExitCodeProcess(h.0, &mut code) } {
            Ok(()) => code == STILL_ACTIVE,
            Err(_) => true,
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: buffer and length describe the same writable memory.
        let exe = unsafe {
            QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        }
        .ok()
        .map(|()| file_name_of(&String::from_utf16_lossy(&buf[..len as usize])));
        Probe { alive, exe }
    }

    pub fn snapshot() -> Vec<(u32, String)> {
        let mut out = Vec::new();
        // SAFETY: plain FFI call; the handle is closed by `Owned`.
        let snap = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
            Ok(h) => Owned(h),
            Err(e) => {
                log::warn!("process snapshot failed: {e}");
                return out;
            }
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: `entry` is a valid PROCESSENTRY32W with dwSize set.
        let mut ok = unsafe { Process32FirstW(snap.0, &mut entry) }.is_ok();
        while ok {
            let name = &entry.szExeFile;
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            out.push((entry.th32ProcessID, String::from_utf16_lossy(&name[..end])));
            // SAFETY: as above.
            ok = unsafe { Process32NextW(snap.0, &mut entry) }.is_ok();
        }
        out
    }

    pub fn set_priority(pid: u32, priority: Priority) -> anyhow::Result<()> {
        let class = match priority {
            Priority::Normal => NORMAL_PRIORITY_CLASS,
            Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            Priority::High => HIGH_PRIORITY_CLASS,
        };
        let h = open(pid, PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION)
            .or_else(|_| open(pid, PROCESS_SET_INFORMATION))
            .map_err(|e| anyhow::anyhow!("cannot open process {pid}: {e}"))?;
        let mut code = 0u32;
        // SAFETY: valid handle, valid out pointer.
        if unsafe { GetExitCodeProcess(h.0, &mut code) }.is_ok() && code != STILL_ACTIVE {
            anyhow::bail!("process {pid} has already exited");
        }
        // SAFETY: valid handle with PROCESS_SET_INFORMATION access.
        unsafe { SetPriorityClass(h.0, class) }
            .map_err(|e| anyhow::anyhow!("cannot set priority of process {pid}: {e}"))
    }

    pub fn get_priority(pid: u32) -> anyhow::Result<Option<Priority>> {
        let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)
            .map_err(|e| anyhow::anyhow!("cannot open process {pid}: {e}"))?;
        // SAFETY: valid handle with query access.
        let class = unsafe { GetPriorityClass(h.0) };
        if class == 0 {
            anyhow::bail!(
                "cannot read priority of process {pid}: {}",
                windows::core::Error::from_win32()
            );
        }
        Ok(match class {
            c if c == NORMAL_PRIORITY_CLASS.0 => Some(Priority::Normal),
            c if c == ABOVE_NORMAL_PRIORITY_CLASS.0 => Some(Priority::AboveNormal),
            c if c == HIGH_PRIORITY_CLASS.0 => Some(Priority::High),
            _ => None,
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Probe;
    use crate::Priority;

    pub fn probe(_pid: u32) -> Probe {
        Probe {
            alive: true,
            exe: None,
        }
    }
    pub fn snapshot() -> Vec<(u32, String)> {
        Vec::new()
    }
    pub fn set_priority(_pid: u32, _priority: Priority) -> anyhow::Result<()> {
        anyhow::bail!("process priority is only supported on Windows")
    }
    pub fn get_priority(_pid: u32) -> anyhow::Result<Option<Priority>> {
        anyhow::bail!("process priority is only supported on Windows")
    }
}

/// Is `pid` running, and what is its exe name?
pub fn probe(pid: u32) -> Probe {
    imp::probe(pid)
}

/// All running processes as `(pid, exe file name)`.
pub fn snapshot() -> Vec<(u32, String)> {
    imp::snapshot()
}

pub(crate) fn set_priority(pid: u32, priority: Priority) -> anyhow::Result<()> {
    if pid == 0 || pid == 4 {
        anyhow::bail!("refusing to change the priority of system process {pid}");
    }
    imp::set_priority(pid, priority)
}

/// Current priority class of `pid`; `None` for classes other than the three
/// Leantune uses (idle, below normal, realtime).
pub fn process_priority(pid: u32) -> anyhow::Result<Option<Priority>> {
    imp::get_priority(pid)
}
