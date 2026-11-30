//! Minimal runtime DLL loading. Driver DLLs are only loaded from System32
//! (or an explicit absolute path), never from the current directory.

use std::ffi::CStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

pub struct Library {
    handle: HMODULE,
    pub path: String,
}

// The module handle is just an address; using it from another thread is fine.
unsafe impl Send for Library {}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

impl Library {
    /// Load a DLL by file name from System32 only.
    pub fn system32(name: &str) -> Option<Library> {
        let w = wide(std::ffi::OsStr::new(name));
        let h = unsafe { LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        Some(Library { handle: h, path: format!(r"System32\{name}") })
    }

    /// Load a DLL from an absolute path (its own directory + System32 are
    /// searched for its dependencies).
    pub fn absolute(path: &Path) -> Option<Library> {
        if !path.is_absolute() || !path.is_file() {
            return None;
        }
        let w = wide(path.as_os_str());
        let h = unsafe {
            LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)
        }
        .ok()?;
        Some(Library { handle: h, path: path.display().to_string() })
    }

    /// Look up an export and reinterpret it as the function pointer type `T`.
    ///
    /// # Safety
    /// `T` must be an `extern` fn pointer type matching the export's real
    /// signature.
    pub unsafe fn sym<T: Copy>(&self, name: &CStr) -> Option<T> {
        debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<usize>());
        let f = unsafe { GetProcAddress(self.handle, PCSTR(name.as_ptr() as *const u8)) }?;
        Some(unsafe { std::mem::transmute_copy::<_, T>(&f) })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.handle);
        }
    }
}

/// Read a NUL-terminated C string from a fixed buffer.
pub fn c_buf_to_string(buf: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = buf.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}
