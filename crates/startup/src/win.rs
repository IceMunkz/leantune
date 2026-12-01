//! The Startup folders and the publisher of the program an entry starts.

use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;

use crate::{program_of, FileInfo, FolderEntry, Source};

fn expand(s: &str) -> String {
    let src = HSTRING::from(s);
    let mut buf = vec![0u16; 1024];
    // SAFETY: buffer sized as passed; a too-small buffer returns the size needed.
    let n = unsafe { ExpandEnvironmentStringsW(&src, Some(&mut buf)) } as usize;
    if n > buf.len() {
        buf = vec![0u16; n];
        // SAFETY: as above.
        unsafe { ExpandEnvironmentStringsW(&src, Some(&mut buf)) };
    }
    if n == 0 {
        return s.to_string();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// The string SID of the account Leantune runs as (whose HKCU and Startup
/// folder it changes), e.g. `S-1-5-21-...-1001`.
pub fn current_user_sid() -> Option<String> {
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the token handle and the SID string are released below; the
    // buffer is sized by the first call.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len).is_ok();
        let _ = CloseHandle(token);
        if !ok {
            return None;
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = windows::core::PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        out
    }
}

/// The Startup folders' files (yours, then all users').
pub fn folder_entries() -> Vec<FolderEntry> {
    let mut out = Vec::new();
    let dirs = [
        (Source::UserFolder, expand(r"%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup")),
        (Source::CommonFolder, expand(r"%ProgramData%\Microsoft\Windows\Start Menu\Programs\StartUp")),
    ];
    for (source, dir) in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let file = e.file_name().to_string_lossy().into_owned();
            out.push(FolderEntry { source, path: e.path().to_string_lossy().into_owned(), file });
        }
    }
    out
}

/// One string from a file's version resource, e.g. `CompanyName`.
fn version_string(data: &[u8], lang: &str, key: &str) -> Option<String> {
    let q = HSTRING::from(format!(r"\StringFileInfo\{lang}\{key}"));
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `data` is a version block from GetFileVersionInfoW; the result
    // points into it.
    let ok = unsafe { VerQueryValueW(data.as_ptr() as *const _, &q, &mut ptr, &mut len) }.as_bool();
    if !ok || ptr.is_null() || len == 0 {
        return None;
    }
    // SAFETY: len UTF-16 units at ptr, inside `data`.
    let s = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    let v = String::from_utf16_lossy(&s[..end]).trim().to_string();
    (!v.is_empty()).then_some(v)
}

fn version_info(path: &str) -> (Option<String>, Option<String>) {
    let p = HSTRING::from(path);
    // SAFETY: plain size query.
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None) };
    if size == 0 {
        return (None, None);
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: buffer of the size Windows asked for.
    if unsafe { GetFileVersionInfoW(PCWSTR(p.as_ptr()), Some(0), size, data.as_mut_ptr() as *mut _) }.is_err() {
        return (None, None);
    }
    // The first translation, else US English / Unicode.
    let mut lang = "040904B0".to_string();
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let tq = HSTRING::from(r"\VarFileInfo\Translation");
    // SAFETY: as in version_string.
    if unsafe { VerQueryValueW(data.as_ptr() as *const _, &tq, &mut ptr, &mut len) }.as_bool() && len >= 4 && !ptr.is_null() {
        // SAFETY: at least one (language, codepage) pair of u16s.
        let pair = unsafe { std::slice::from_raw_parts(ptr as *const u16, 2) };
        lang = format!("{:04X}{:04X}", pair[0], pair[1]);
    }
    let get = |k: &str| version_string(&data, &lang, k).or_else(|| version_string(&data, "040904B0", k));
    (get("CompanyName"), get("FileDescription"))
}

/// The program a shortcut (`.lnk`) points at.
fn shortcut_target(lnk: &str) -> Option<String> {
    // SAFETY: COM is initialised for this call and released after; the
    // interfaces are dropped before CoUninitialize.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let target = (|| -> windows::core::Result<String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(lnk), STGM_READ)?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Ok(String::from_utf16_lossy(&buf[..len]))
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        target.ok().filter(|t| !t.is_empty())
    }
}

/// What the command starts: the program's expanded path, whether it's still
/// there, and its publisher and description. For a Startup folder shortcut,
/// the command is the shortcut's own path and this follows it.
pub fn describe(command: &str) -> Option<FileInfo> {
    if command.to_ascii_lowercase().ends_with(".lnk") {
        let Some(target) = shortcut_target(command) else {
            return Some(FileInfo { path: command.to_string(), exists: std::path::Path::new(command).exists(), ..Default::default() });
        };
        return describe_program(&target);
    }
    let program = program_of(command);
    // `rundll32 some.dll,Entry`: the DLL says who it's from, not rundll32.
    if program.to_ascii_lowercase().trim_end_matches(".exe").ends_with("rundll32") {
        let rest = command.trim().trim_start_matches('"');
        let args = rest.get(program.len()..).unwrap_or("").trim_start_matches('"').trim();
        let dll = args.trim_start_matches('"').split([',', '"']).next().unwrap_or("").trim();
        if !dll.is_empty() {
            return describe_program(dll);
        }
    }
    describe_program(&program)
}

fn describe_program(program: &str) -> Option<FileInfo> {
    if program.is_empty() {
        return None;
    }
    let mut path = expand(program);
    // A bare name like `rundll32` lives in System32.
    if !path.contains(['\\', '/']) {
        let with_ext = if path.to_ascii_lowercase().ends_with(".exe") { path.clone() } else { format!("{path}.exe") };
        let sys32 = expand(&format!(r"%windir%\System32\{with_ext}"));
        if std::path::Path::new(&sys32).exists() {
            path = sys32;
        }
    }
    let exists = std::path::Path::new(&path).exists();
    let (publisher, description) = if exists { version_info(&path) } else { (None, None) };
    Some(FileInfo { path, exists, publisher, description })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rundll32_is_described_by_its_dll() {
        let i = describe(r"C:\Windows\system32\rundll32.exe C:\Windows\System32\shell32.dll,Control_RunDLL").unwrap();
        assert!(i.path.to_ascii_lowercase().ends_with(r"\shell32.dll"), "{}", i.path);
        assert!(i.exists);
        let i = describe(r#""C:\Windows\System32\rundll32.exe" "C:\Windows\System32\shell32.dll",Foo"#).unwrap();
        assert!(i.path.to_ascii_lowercase().ends_with(r"\shell32.dll"), "{}", i.path);
        let i = describe(r"%windir%\system32\notepad.exe").unwrap();
        assert!(i.exists && i.publisher.is_some());
    }
}
