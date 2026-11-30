//! Read-only system queries: OS name, CPU, RAM, running processes.

use std::collections::BTreeMap;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{
    GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};

/// Read a REG_SZ value under HKLM.
fn hklm_string(subkey: &str, value: &str) -> Option<String> {
    let subkey = HSTRING::from(subkey);
    let value = HSTRING::from(value);
    let mut size: u32 = 0;
    // SAFETY: size query with no buffer; pointers are valid for the call.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `buf` holds `size` bytes.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// e.g. "Windows 11 Pro 25H2". `ProductName` still says "Windows 10" on
/// Windows 11, so the major version is derived from the build number.
pub fn os_name(build: u32) -> String {
    let product =
        hklm_string(CURRENT_VERSION, "ProductName").unwrap_or_else(|| "Windows".to_string());
    let product = if build >= 22000 {
        product.replacen("Windows 10", "Windows 11", 1)
    } else {
        product
    };
    match hklm_string(CURRENT_VERSION, "DisplayVersion") {
        Some(v) => format!("{product} {v}"),
        None => product,
    }
}

pub fn cpu_name() -> String {
    hklm_string(
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
    .unwrap_or_else(|| "Unknown CPU".to_string())
}

/// Installed RAM in GB, one decimal (falls back to memory visible to Windows).
pub fn ram_gb() -> f64 {
    let mut kb: u64 = 0;
    // SAFETY: valid out pointer.
    let bytes = if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.is_ok() && kb > 0 {
        kb as f64 * 1024.0
    } else {
        let mut st = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: dwLength is set; valid out pointer.
        if unsafe { GlobalMemoryStatusEx(&mut st) }.is_err() {
            return 0.0;
        }
        st.ullTotalPhys as f64
    };
    (bytes / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0
}

/// Unique `.exe` names of running processes, sorted case-insensitively.
pub fn process_names() -> anyhow::Result<Vec<String>> {
    // SAFETY: plain snapshot handle, closed below.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }?;
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `entry.dwSize` is set; `snap` is a valid snapshot handle.
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) }.is_ok();
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        let key = name.to_lowercase();
        if key.ends_with(".exe") {
            names.entry(key).or_insert(name);
        }
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap, &mut entry) }.is_ok();
    }
    // SAFETY: handle from CreateToolhelp32Snapshot.
    let _ = unsafe { CloseHandle(snap) };
    Ok(names.into_values().collect())
}
