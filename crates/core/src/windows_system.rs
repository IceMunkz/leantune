//! The real Windows implementation of [`SystemOps`].
//!
//! Registry and services go through the Win32 API; bcdedit / powercfg /
//! schtasks / allowlisted programs run via `std::process::Command` with
//! `CREATE_NO_WINDOW`, resolved to absolute paths under System32 (never PATH).

#[cfg(windows)]
pub use imp::{create_restore_point, is_elevated, os_build};

/// The real Windows implementation of [`crate::SystemOps`].
///
/// Holds short-lived caches for the two slow queries (each one is a process
/// spawn): the installed Store apps, and the full powercfg dump of a scheme.
/// Without them the first status check of the whole catalog took ~19 s.
/// Any change made through this struct clears the matching cache.
#[derive(Debug, Default)]
pub struct WindowsSystem {
    #[allow(dead_code)]
    appx: std::sync::Mutex<Option<AppxCache>>,
    #[allow(dead_code)]
    power: std::sync::Mutex<Option<PowerCache>>,
}

/// When it was read, and the lowercased package names (or the error).
type AppxCache = (std::time::Instant, Result<Vec<String>, String>);
/// When it was read, the scheme it is for (lowercased), and its settings.
type PowerCache = (std::time::Instant, String, Vec<crate::system::PowerBlock>);

impl WindowsSystem {
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(windows)]
mod imp {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use anyhow::{anyhow, bail, Context, Result};
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Locate_DevNodeW, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
    };
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND,
        ERROR_SUCCESS, HANDLE, WIN32_ERROR,
    };
    use windows::Win32::Globalization::{GetOEMCP, MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Services::{
        ChangeServiceConfigW, CloseServiceHandle, OpenSCManagerW, OpenServiceW, ENUM_SERVICE_TYPE,
        SC_MANAGER_CONNECT, SERVICE_CHANGE_CONFIG, SERVICE_ERROR, SERVICE_NO_CHANGE, SERVICE_START_TYPE,
    };
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::WindowsSystem;
    use crate::model::{DeviceClass, ServiceStart};
    use crate::system::*;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const COMMAND_TIMEOUT: Duration = Duration::from_secs(600);
    /// How long cached Store-app and powercfg results are reused. Long enough
    /// to cover one full status pass, short enough to notice outside changes.
    const CACHE_TTL: Duration = Duration::from_secs(15);

    fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    impl WindowsSystem {
        fn clear_power_cache(&self) {
            *lock(&self.power) = None;
        }

        /// AC/DC index from the cached full dump of `scheme`, refreshing it if
        /// stale. None = not in the dump (caller falls back to a direct query).
        fn cached_power_setting(&self, scheme: &str, subgroup: &str, setting: &str) -> Option<(u32, u32)> {
            let key = scheme.to_ascii_lowercase();
            let mut guard = lock(&self.power);
            let fresh = matches!(&*guard, Some((t, k, _)) if *k == key && t.elapsed() < CACHE_TTL);
            if !fresh {
                // A failed or unparsable dump is cached as empty so we don't retry
                // it for every setting; lookups then fall back to direct queries.
                let blocks = run_ok("powercfg", &["/qh", scheme])
                    .map(|out| parse_powercfg_dump(&out.stdout))
                    .unwrap_or_default();
                *guard = Some((Instant::now(), key, blocks));
            }
            let (_, _, blocks) = guard.as_ref()?;
            find_power_block(blocks, subgroup, setting).map(|b| (b.ac, b.dc))
        }

        /// Lowercased names of every installed Store package (all users), cached.
        fn installed_appx(&self) -> Result<Vec<String>> {
            let mut guard = lock(&self.appx);
            let fresh = matches!(&*guard, Some((t, _)) if t.elapsed() < CACHE_TTL);
            if !fresh {
                let listed = run_ps_internal(
                    "$ErrorActionPreference='Stop'; 'LEANTUNE_BEGIN'; \
                     Get-AppxPackage -AllUsers | ForEach-Object { $_.Name }; 'LEANTUNE_END'",
                )
                .and_then(|o| o.into_result("Get-AppxPackage"))
                .and_then(|o| {
                    if !o.stdout.contains("LEANTUNE_END") {
                        bail!("unexpected output from Get-AppxPackage");
                    }
                    Ok(o.stdout
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with("LEANTUNE_"))
                        .map(|l| l.to_ascii_lowercase())
                        .collect())
                })
                .map_err(|e| format!("{e:#}"));
                *guard = Some((Instant::now(), listed));
            }
            match guard.as_ref().map(|(_, r)| r) {
                Some(Ok(names)) => Ok(names.clone()),
                Some(Err(e)) => Err(anyhow!("{e}")),
                None => unreachable!(),
            }
        }
    }

    // ------------------------------------------------------------------
    // registry helpers

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn root_hkey(path: &str) -> Result<(HKEY, String)> {
        let (root, sub) = split_reg_path(path)?;
        let h = match root {
            RegRoot::Hklm => HKEY_LOCAL_MACHINE,
            RegRoot::Hkcu => HKEY_CURRENT_USER,
        };
        Ok((h, sub.to_string()))
    }

    fn werr(e: WIN32_ERROR, what: impl FnOnce() -> String) -> anyhow::Error {
        anyhow!("{}: {}", what(), windows::core::Error::from(e.to_hresult()).message())
    }

    fn is_missing(e: WIN32_ERROR) -> bool {
        e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND
    }

    /// Open a key; `Ok(None)` if it does not exist.
    fn open_key(path: &str, access: REG_SAM_FLAGS) -> Result<Option<Key>> {
        let (root, sub) = root_hkey(path)?;
        let w = wide(&sub);
        let mut h = HKEY::default();
        let r = unsafe { RegOpenKeyExW(root, PCWSTR(w.as_ptr()), None, access | KEY_WOW64_64KEY, &mut h) };
        if r == ERROR_SUCCESS {
            Ok(Some(Key(h)))
        } else if is_missing(r) {
            Ok(None)
        } else {
            Err(werr(r, || format!("opening {path}")))
        }
    }

    fn create_key(path: &str) -> Result<Key> {
        let (root, sub) = root_hkey(path)?;
        let w = wide(&sub);
        let mut h = HKEY::default();
        let r = unsafe {
            RegCreateKeyExW(
                root,
                PCWSTR(w.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_QUERY_VALUE | KEY_WOW64_64KEY,
                None,
                &mut h,
                None,
            )
        };
        if r != ERROR_SUCCESS {
            return Err(werr(r, || format!("creating {path}")));
        }
        Ok(Key(h))
    }

    fn query_value(key: &Key, name: &str) -> Result<Option<RegData>> {
        let wn = wide(name);
        let mut size: u32 = 0;
        let mut vtype = REG_VALUE_TYPE::default();
        let r = unsafe { RegQueryValueExW(key.0, PCWSTR(wn.as_ptr()), None, Some(&mut vtype), None, Some(&mut size)) };
        if is_missing(r) {
            return Ok(None);
        }
        if r != ERROR_SUCCESS && r != ERROR_MORE_DATA {
            return Err(werr(r, || format!("reading value {name}")));
        }
        loop {
            let mut buf = vec![0u8; size as usize + 2];
            let mut len = buf.len() as u32;
            let r = unsafe {
                RegQueryValueExW(key.0, PCWSTR(wn.as_ptr()), None, Some(&mut vtype), Some(buf.as_mut_ptr()), Some(&mut len))
            };
            if r == ERROR_MORE_DATA {
                size = len.max(size * 2);
                continue;
            }
            if is_missing(r) {
                return Ok(None);
            }
            if r != ERROR_SUCCESS {
                return Err(werr(r, || format!("reading value {name}")));
            }
            buf.truncate(len as usize);
            return Ok(Some(RegData::from_raw(vtype.0, &buf)));
        }
    }

    fn subkey_names(key: &Key) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let mut i = 0u32;
        loop {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let r = unsafe { RegEnumKeyExW(key.0, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
            if r == ERROR_NO_MORE_ITEMS {
                break;
            }
            if r != ERROR_SUCCESS {
                return Err(werr(r, || "enumerating subkeys".into()));
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
            i += 1;
        }
        Ok(out)
    }

    fn value_names(key: &Key) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let mut i = 0u32;
        loop {
            let mut buf = vec![0u16; 16384];
            let mut len = buf.len() as u32;
            let r = unsafe {
                RegEnumValueW(key.0, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None)
            };
            if r == ERROR_NO_MORE_ITEMS {
                break;
            }
            if r != ERROR_SUCCESS {
                return Err(werr(r, || "enumerating values".into()));
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
            i += 1;
        }
        Ok(out)
    }

    fn snapshot(path: &str) -> Result<Option<RegKeySnapshot>> {
        let Some(key) = open_key(path, KEY_READ)? else { return Ok(None) };
        let mut snap = RegKeySnapshot::default();
        for name in value_names(&key)? {
            if let Some(v) = query_value(&key, &name)? {
                snap.values.insert(name, v);
            }
        }
        for sub in subkey_names(&key)? {
            if let Some(child) = snapshot(&format!("{path}\\{sub}"))? {
                snap.subkeys.insert(sub, child);
            }
        }
        Ok(Some(snap))
    }

    fn reg_get_impl(path: &str, name: &str) -> Result<Option<RegData>> {
        match open_key(path, KEY_QUERY_VALUE)? {
            Some(k) => query_value(&k, name).with_context(|| path.to_string()),
            None => Ok(None),
        }
    }

    fn reg_set_impl(path: &str, name: &str, data: &RegData) -> Result<()> {
        let key = create_key(path)?;
        let (vtype, bytes) = data.to_raw();
        let wn = wide(name);
        let r = unsafe { RegSetValueExW(key.0, PCWSTR(wn.as_ptr()), None, REG_VALUE_TYPE(vtype), Some(&bytes)) };
        if r != ERROR_SUCCESS {
            return Err(werr(r, || format!("writing {path}\\{name}")));
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // processes

    fn system_dir() -> PathBuf {
        let mut buf = [0u16; 260];
        let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
        if n > 0 && n < buf.len() {
            PathBuf::from(String::from_utf16_lossy(&buf[..n]))
        } else {
            PathBuf::from(r"C:\Windows\System32")
        }
    }

    /// Absolute path of a program Leantune may run. Only fixed names.
    fn program_path(program: &str) -> Result<PathBuf> {
        let sys = system_dir();
        Ok(match program {
            "powershell" => sys.join(r"WindowsPowerShell\v1.0\powershell.exe"),
            "netsh" | "fsutil" | "powercfg" | "bcdedit" | "schtasks" | "sc" | "dism" => {
                sys.join(format!("{program}.exe"))
            }
            _ => bail!("program '{program}' is not allowlisted"),
        })
    }

    fn decode_output(bytes: &[u8]) -> String {
        if bytes.is_empty() {
            return String::new();
        }
        // UTF-16LE (some tools switch to it when redirected).
        let utf16 = bytes.starts_with(&[0xFF, 0xFE])
            || (bytes.len() >= 4 && bytes.len().is_multiple_of(2) && bytes[1] == 0 && bytes[3] == 0);
        if utf16 {
            let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
            let w: Vec<u16> = body.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            return String::from_utf16_lossy(&w);
        }
        if let Ok(s) = std::str::from_utf8(bytes) {
            return s.to_string();
        }
        // Console programs write in the OEM code page.
        unsafe {
            let cp = GetOEMCP();
            let n = MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
            if n > 0 {
                let mut w = vec![0u16; n as usize];
                let n = MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut w));
                if n > 0 {
                    w.truncate(n as usize);
                    return String::from_utf16_lossy(&w);
                }
            }
        }
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// Run a fixed program (no shell), hidden, with a timeout.
    fn run(program: &str, args: &[String]) -> Result<CommandOutput> {
        let exe = program_path(program)?;
        log::debug!("running {}", label(program, args));
        let mut child = Command::new(&exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .with_context(|| format!("starting {}", exe.display()))?;
        let mut so = child.stdout.take().expect("piped");
        let mut se = child.stderr.take().expect("piped");
        let t_out = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = so.read_to_end(&mut b);
            b
        });
        let t_err = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = se.read_to_end(&mut b);
            b
        });
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if start.elapsed() > COMMAND_TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                bail!("{} timed out", label(program, args));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let stdout = decode_output(&t_out.join().unwrap_or_default());
        let stderr = decode_output(&t_err.join().unwrap_or_default());
        Ok(CommandOutput { success: status.success(), code: status.code(), stdout, stderr })
    }

    fn run_ok(program: &str, args: &[&str]) -> Result<CommandOutput> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        run(program, &args)?.into_result(&label(program, &args))
    }

    /// Internal PowerShell script (fixed text written by Leantune, never from
    /// the catalog; any interpolated value is validated by the caller).
    fn run_ps_internal(script: &str) -> Result<CommandOutput> {
        let args = vec![
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-Command".to_string(),
            script.to_string(),
        ];
        run("powershell", &args)
    }

    // ------------------------------------------------------------------
    // devices

    const CLASS_DISPLAY: &str = "{4d36e968-e325-11ce-bfc1-08002be10318}";
    const CLASS_NET: &str = "{4d36e972-e325-11ce-bfc1-08002be10318}";
    const CLASS_USB: &str = "{36fc9e60-c465-11cf-8056-444553540000}";
    const CLASS_MEDIA: &str = "{4d36e96c-e325-11ce-bfc1-08002be10318}";
    const CLASS_SCSI: &str = "{4d36e97b-e325-11ce-bfc1-08002be10318}";
    const CLASS_HDC: &str = "{4d36e96a-e325-11ce-bfc1-08002be10318}";

    fn class_matches(class: DeviceClass, class_guid: &str, service: &str) -> bool {
        let g = class_guid.to_ascii_lowercase();
        match class {
            DeviceClass::Display => g == CLASS_DISPLAY,
            DeviceClass::Net => g == CLASS_NET,
            DeviceClass::Usb => g == CLASS_USB,
            // HD Audio controllers are PCI devices in the System class served
            // by HDAudBus; sound cards are in the Media class.
            DeviceClass::Audio => g == CLASS_MEDIA || service.eq_ignore_ascii_case("HDAudBus"),
            DeviceClass::Storage => g == CLASS_SCSI || g == CLASS_HDC,
        }
    }

    fn is_present(instance_id: &str) -> bool {
        let w = wide(instance_id);
        let mut inst = 0u32;
        unsafe { CM_Locate_DevNodeW(&mut inst, PCWSTR(w.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS }
    }

    fn reg_string(key: &Key, name: &str) -> Option<String> {
        match query_value(key, name).ok().flatten()? {
            RegData::String(s) | RegData::ExpandString(s) => Some(s),
            RegData::MultiString(v) => v.into_iter().next(),
            _ => None,
        }
    }

    // ------------------------------------------------------------------

    impl SystemOps for WindowsSystem {
        fn os_build(&self) -> u32 {
            os_build()
        }

        fn reg_get(&self, path: &str, name: &str) -> Result<Option<RegData>> {
            reg_get_impl(path, name)
        }

        fn reg_set(&self, path: &str, name: &str, data: &RegData) -> Result<()> {
            reg_set_impl(path, name, data)
        }

        fn reg_delete_value(&self, path: &str, name: &str) -> Result<()> {
            let Some(key) = open_key(path, KEY_SET_VALUE)? else { return Ok(()) };
            let wn = wide(name);
            let r = unsafe { RegDeleteValueW(key.0, PCWSTR(wn.as_ptr())) };
            if r == ERROR_SUCCESS || is_missing(r) {
                Ok(())
            } else {
                Err(werr(r, || format!("deleting {path}\\{name}")))
            }
        }

        fn reg_key_exists(&self, path: &str) -> Result<bool> {
            Ok(open_key(path, KEY_QUERY_VALUE)?.is_some())
        }

        fn reg_create_key(&self, path: &str) -> Result<()> {
            create_key(path).map(|_| ())
        }

        fn reg_delete_key(&self, path: &str) -> Result<()> {
            let (root, sub) = root_hkey(path)?;
            if sub.is_empty() || !sub.contains('\\') {
                bail!("refusing to delete top-level key {path}");
            }
            let w = wide(&sub);
            let r = unsafe { RegDeleteTreeW(root, PCWSTR(w.as_ptr())) };
            if r == ERROR_SUCCESS || is_missing(r) {
                Ok(())
            } else {
                Err(werr(r, || format!("deleting key {path}")))
            }
        }

        fn reg_delete_key_if_empty(&self, path: &str) -> Result<bool> {
            let Some(key) = open_key(path, KEY_READ)? else { return Ok(false) };
            let (mut subkeys, mut values) = (0u32, 0u32);
            let r = unsafe {
                RegQueryInfoKeyW(
                    key.0, None, None, None, Some(&mut subkeys), None, None, Some(&mut values), None, None, None, None,
                )
            };
            if r != ERROR_SUCCESS {
                return Err(werr(r, || format!("inspecting {path}")));
            }
            drop(key);
            if subkeys > 0 || values > 0 {
                return Ok(false);
            }
            let (root, sub) = root_hkey(path)?;
            let w = wide(&sub);
            let r = unsafe { RegDeleteKeyExW(root, PCWSTR(w.as_ptr()), KEY_WOW64_64KEY.0, None) };
            if r == ERROR_SUCCESS {
                Ok(true)
            } else if is_missing(r) {
                Ok(false)
            } else {
                Err(werr(r, || format!("deleting empty key {path}")))
            }
        }

        fn reg_snapshot(&self, path: &str) -> Result<Option<RegKeySnapshot>> {
            snapshot(path)
        }

        fn service_start(&self, name: &str) -> Result<Option<ServiceStart>> {
            let path = format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}");
            let Some(key) = open_key(&path, KEY_QUERY_VALUE)? else { return Ok(None) };
            match query_value(&key, "Start")? {
                Some(RegData::Dword(c)) => Ok(Some(service_start_from_code(c)?)),
                // A Services key without Start is not a usable service.
                None => Ok(None),
                Some(other) => bail!("service {name} has an unexpected Start value {}", other.display()),
            }
        }

        fn set_service_start(&self, name: &str, start: ServiceStart) -> Result<()> {
            let code = service_start_code(start);
            let scm_result = unsafe {
                (|| -> windows::core::Result<()> {
                    let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)?;
                    let wn = wide(name);
                    let svc = OpenServiceW(scm, PCWSTR(wn.as_ptr()), SERVICE_CHANGE_CONFIG);
                    let r = match svc {
                        Ok(svc) => {
                            let r = ChangeServiceConfigW(
                                svc,
                                ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                                SERVICE_START_TYPE(code),
                                SERVICE_ERROR(SERVICE_NO_CHANGE),
                                PCWSTR::null(),
                                PCWSTR::null(),
                                None,
                                PCWSTR::null(),
                                PCWSTR::null(),
                                PCWSTR::null(),
                                PCWSTR::null(),
                            );
                            let _ = CloseServiceHandle(svc);
                            r
                        }
                        Err(e) => Err(e),
                    };
                    let _ = CloseServiceHandle(scm);
                    r
                })()
            };
            match scm_result {
                Ok(()) => Ok(()),
                Err(e) => {
                    // The SCM refuses some services (per-user templates,
                    // protected services, boot/system start for Win32
                    // services); the Start value is what it would write.
                    log::info!("ChangeServiceConfigW({name}) failed ({e}); writing the Start value instead");
                    let path = format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}");
                    if open_key(&path, KEY_QUERY_VALUE)?.is_none() {
                        bail!("service {name} is not installed");
                    }
                    reg_set_impl(&path, "Start", &RegData::Dword(code))
                        .with_context(|| format!("changing service {name} (SCM said: {e})"))
                }
            }
        }

        fn task_enabled(&self, path: &str) -> Result<Option<bool>> {
            let out = run("schtasks", &["/Query".into(), "/TN".into(), path.into(), "/XML".into()])?;
            if !out.success {
                // schtasks reports a missing task with exit code 1.
                return Ok(None);
            }
            parse_task_xml_enabled(&out.stdout)
                .map(Some)
                .ok_or_else(|| anyhow!("could not read the definition of task {path}"))
        }

        fn set_task_enabled(&self, path: &str, enabled: bool) -> Result<()> {
            let flag = if enabled { "/ENABLE" } else { "/DISABLE" };
            run_ok("schtasks", &["/Change", "/TN", path, flag]).map(|_| ())
        }

        fn bcd_get(&self, name: &str) -> Result<Option<String>> {
            let out = run_ok("bcdedit", &["/enum", "{current}"])?;
            Ok(parse_bcd_value(&out.stdout, name))
        }

        fn bcd_set(&self, name: &str, value: &str) -> Result<()> {
            run_ok("bcdedit", &["/set", "{current}", name, value]).map(|_| ())
        }

        fn bcd_delete(&self, name: &str) -> Result<()> {
            if self.bcd_get(name)?.is_none() {
                return Ok(());
            }
            run_ok("bcdedit", &["/deletevalue", "{current}", name]).map(|_| ())
        }

        fn power_active_scheme(&self) -> Result<String> {
            let out = run_ok("powercfg", &["/getactivescheme"])?;
            find_guids(&out.stdout)
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("could not read the active power scheme"))
        }

        fn power_list_schemes(&self) -> Result<Vec<PowerSchemeInfo>> {
            let out = run_ok("powercfg", &["/list"])?;
            Ok(find_guids(&out.stdout)
                .into_iter()
                .map(|guid| {
                    let key = format!(r"HKLM\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes\{guid}");
                    let friendly_name = match reg_get_impl(&key, "FriendlyName") {
                        Ok(Some(RegData::String(s) | RegData::ExpandString(s))) => Some(s),
                        _ => None,
                    };
                    PowerSchemeInfo { guid, friendly_name }
                })
                .collect())
        }

        fn power_duplicate_scheme(&self, source: &str, dest: &str) -> Result<()> {
            if !is_guid(source) || !is_guid(dest) {
                bail!("invalid power scheme GUID");
            }
            self.clear_power_cache();
            run_ok("powercfg", &["/duplicatescheme", source, dest]).map(|_| ())
        }

        fn power_set_active(&self, guid: &str) -> Result<()> {
            if !is_guid(guid) {
                bail!("invalid power scheme GUID {guid:?}");
            }
            self.clear_power_cache();
            run_ok("powercfg", &["/setactive", guid]).map(|_| ())
        }

        fn power_delete_scheme(&self, guid: &str) -> Result<()> {
            if !is_guid(guid) {
                bail!("invalid power scheme GUID {guid:?}");
            }
            self.clear_power_cache();
            run_ok("powercfg", &["/delete", guid]).map(|_| ())
        }

        fn power_get_setting(&self, scheme: &str, subgroup: &str, setting: &str) -> Result<Option<(u32, u32)>> {
            if let Some(v) = self.cached_power_setting(scheme, subgroup, setting) {
                return Ok(Some(v));
            }
            // Not in the full dump: ask for it directly, as before.
            // /qh also shows settings that are hidden in the UI.
            let out = run_ok("powercfg", &["/qh", scheme, subgroup, setting])?;
            Ok(parse_powercfg_query(&out.stdout))
        }

        fn power_set_setting(&self, scheme: &str, subgroup: &str, setting: &str, ac: u32, dc: u32) -> Result<()> {
            self.clear_power_cache();
            let (ac, dc) = (ac.to_string(), dc.to_string());
            run_ok("powercfg", &["/setacvalueindex", scheme, subgroup, setting, &ac])?;
            run_ok("powercfg", &["/setdcvalueindex", scheme, subgroup, setting, &dc])?;
            if self.power_active_scheme()?.eq_ignore_ascii_case(scheme) {
                // Re-activating applies the new indexes immediately.
                run_ok("powercfg", &["/setactive", scheme])?;
            }
            Ok(())
        }

        fn devices(&self, class: DeviceClass) -> Result<Vec<DeviceInfo>> {
            let base = r"HKLM\SYSTEM\CurrentControlSet\Enum\PCI";
            let Some(pci) = open_key(base, KEY_READ)? else { return Ok(Vec::new()) };
            let mut out = Vec::new();
            for dev in subkey_names(&pci)? {
                let dev_path = format!("{base}\\{dev}");
                let Some(dev_key) = open_key(&dev_path, KEY_READ)? else { continue };
                for inst in subkey_names(&dev_key)? {
                    let inst_path = format!("{dev_path}\\{inst}");
                    let Ok(Some(k)) = open_key(&inst_path, KEY_QUERY_VALUE) else { continue };
                    let class_guid = reg_string(&k, "ClassGUID").unwrap_or_default();
                    let service = reg_string(&k, "Service").unwrap_or_default();
                    if !class_matches(class, &class_guid, &service) {
                        continue;
                    }
                    let instance_id = format!(r"PCI\{dev}\{inst}");
                    // Skip devices that were installed once but are not present.
                    if !is_present(&instance_id) {
                        continue;
                    }
                    let name = reg_string(&k, "FriendlyName")
                        .or_else(|| reg_string(&k, "DeviceDesc"))
                        .map(|s| s.rsplit(';').next().unwrap_or(&s).to_string());
                    out.push(DeviceInfo { instance_id, driver: reg_string(&k, "Driver"), name });
                }
            }
            Ok(out)
        }

        fn run_command(&self, program: &str, args: &[String]) -> Result<CommandOutput> {
            check_command_allowed(program, args)?;
            run(program, args)
        }

        fn appx_installed(&self, package: &str) -> Result<bool> {
            check_appx_package(package)?;
            // Same semantics as `Get-AppxPackage -AllUsers -Name <package>`
            // (wildcards allowed), but one PowerShell call for the whole catalog.
            let pattern = package.to_ascii_lowercase();
            Ok(self.installed_appx()?.iter().any(|name| wildcard_match(&pattern, name)))
        }

        fn appx_remove(&self, package: &str) -> Result<()> {
            check_appx_package(package)?;
            *lock(&self.appx) = None;
            run_ps_internal(&format!(
                "$ErrorActionPreference='Stop'; \
                 Get-AppxPackage -AllUsers -Name '{package}' | Remove-AppxPackage -AllUsers; \
                 Get-AppxProvisionedPackage -Online | Where-Object {{ $_.DisplayName -like '{package}' }} | \
                 Remove-AppxProvisionedPackage -Online -AllUsers | Out-Null"
            ))?
            .into_result("Remove-AppxPackage")
            .map(|_| ())
        }
    }

    // ------------------------------------------------------------------
    // free functions used by lib.rs

    pub fn is_elevated() -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elev = TOKEN_ELEVATION::default();
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elev as *mut _ as *mut core::ffi::c_void),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && elev.TokenIsElevated != 0
        }
    }

    pub fn os_build() -> u32 {
        let key = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        for name in ["CurrentBuildNumber", "CurrentBuild"] {
            if let Ok(Some(RegData::String(s))) = reg_get_impl(key, name) {
                if let Ok(b) = s.trim().parse() {
                    return b;
                }
            }
        }
        0
    }

    /// Outcome of the restore point script's marker line.
    pub(crate) fn interpret_restore_point_output(out: &CommandOutput) -> Result<bool> {
        if out.stdout.contains("LEANTUNE_THROTTLED") {
            Ok(false)
        } else if out.success && out.stdout.contains("LEANTUNE_CREATED") {
            Ok(true)
        } else {
            out.clone().into_result("Checkpoint-Computer")?;
            bail!("Checkpoint-Computer gave no result")
        }
    }

    pub fn create_restore_point(description: &str) -> Result<()> {
        // Only plain characters go into the script.
        let desc: String = description
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | ',' | ':'))
            .take(64)
            .collect();
        let desc = if desc.trim().is_empty() { "Leantune".to_string() } else { desc };
        let script = format!(
            "$ErrorActionPreference='Stop'; \
             Checkpoint-Computer -Description '{desc}' -RestorePointType MODIFY_SETTINGS \
             -WarningVariable ltw -WarningAction SilentlyContinue; \
             if ($ltw) {{ 'LEANTUNE_THROTTLED' }} else {{ 'LEANTUNE_CREATED' }}"
        );
        let out = run_ps_internal(&script)?;
        if interpret_restore_point_output(&out)? {
            log::info!("created restore point \"{desc}\"");
        } else {
            log::info!(
                "Windows skipped the restore point (one was already created in the last 24 hours); continuing"
            );
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        //! READ-ONLY checks against the real system. Nothing here changes
        //! anything on the machine.
        use super::*;

        #[test]
        fn reads_os_build() {
            assert!(os_build() >= 10240, "build {}", os_build());
            assert_eq!(WindowsSystem::new().os_build(), os_build());
        }

        #[test]
        fn is_elevated_does_not_panic() {
            let _ = is_elevated();
        }

        #[test]
        fn reads_registry() {
            let s = WindowsSystem::new();
            let key = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
            assert!(s.reg_key_exists(key).unwrap());
            assert!(matches!(s.reg_get(key, "CurrentBuildNumber").unwrap(), Some(RegData::String(_))));
            assert_eq!(s.reg_get(key, "LeantuneNoSuchValue").unwrap(), None);
            assert!(!s.reg_key_exists(r"HKLM\SOFTWARE\LeantuneNoSuchKey\Sub").unwrap());
            assert_eq!(s.reg_get(r"HKLM\SOFTWARE\LeantuneNoSuchKey", "x").unwrap(), None);
        }

        #[test]
        fn reads_services() {
            let s = WindowsSystem::new();
            assert!(s.service_start("EventLog").unwrap().is_some());
            assert_eq!(s.service_start("LeantuneNoSuchService").unwrap(), None);
        }

        #[test]
        fn reads_power_and_tasks() {
            let s = WindowsSystem::new();
            let active = s.power_active_scheme().unwrap();
            assert!(is_guid(&active));
            let list = s.power_list_schemes().unwrap();
            assert!(list.iter().any(|x| x.guid == active));
            let v = s.power_get_setting(&active, "SUB_PROCESSOR", "PROCTHROTTLEMAX").unwrap();
            assert!(v.is_some());
            assert_eq!(s.task_enabled(r"\Leantune\NoSuchTask").unwrap(), None);
        }

        #[test]
        fn enumerates_display_devices() {
            let s = WindowsSystem::new();
            let devs = s.devices(DeviceClass::Display).unwrap();
            for d in &devs {
                assert!(d.instance_id.starts_with(r"PCI\"), "{d:?}");
            }
            eprintln!("display devices: {devs:#?}");
        }

        #[test]
        fn runtime_allowlist_enforced() {
            let s = WindowsSystem::new();
            assert!(s.run_command("cmd", &["/c".into(), "echo".into()]).is_err());
            assert!(s
                .run_command("powershell", &["-NoProfile".into(), "-Command".into(), "Remove-Item x".into()])
                .is_err());
        }

        #[test]
        fn restore_point_output() {
            let ok = CommandOutput { success: true, code: Some(0), stdout: "LEANTUNE_CREATED\r\n".into(), stderr: String::new() };
            assert!(interpret_restore_point_output(&ok).unwrap());
            let thr = CommandOutput { stdout: "LEANTUNE_THROTTLED".into(), ..ok.clone() };
            assert!(!interpret_restore_point_output(&thr).unwrap());
            let bad = CommandOutput { success: false, code: Some(1), stdout: String::new(), stderr: "System Restore is disabled".into() };
            assert!(interpret_restore_point_output(&bad).is_err());
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use anyhow::{bail, Result};

    use super::WindowsSystem;
    use crate::model::{DeviceClass, ServiceStart};
    use crate::system::*;

    fn no<T>() -> Result<T> {
        bail!("Leantune only supports Windows")
    }

    impl SystemOps for WindowsSystem {
        fn os_build(&self) -> u32 { 0 }
        fn reg_get(&self, _: &str, _: &str) -> Result<Option<RegData>> { no() }
        fn reg_set(&self, _: &str, _: &str, _: &RegData) -> Result<()> { no() }
        fn reg_delete_value(&self, _: &str, _: &str) -> Result<()> { no() }
        fn reg_key_exists(&self, _: &str) -> Result<bool> { no() }
        fn reg_create_key(&self, _: &str) -> Result<()> { no() }
        fn reg_delete_key(&self, _: &str) -> Result<()> { no() }
        fn reg_delete_key_if_empty(&self, _: &str) -> Result<bool> { no() }
        fn reg_snapshot(&self, _: &str) -> Result<Option<RegKeySnapshot>> { no() }
        fn service_start(&self, _: &str) -> Result<Option<ServiceStart>> { no() }
        fn set_service_start(&self, _: &str, _: ServiceStart) -> Result<()> { no() }
        fn task_enabled(&self, _: &str) -> Result<Option<bool>> { no() }
        fn set_task_enabled(&self, _: &str, _: bool) -> Result<()> { no() }
        fn bcd_get(&self, _: &str) -> Result<Option<String>> { no() }
        fn bcd_set(&self, _: &str, _: &str) -> Result<()> { no() }
        fn bcd_delete(&self, _: &str) -> Result<()> { no() }
        fn power_active_scheme(&self) -> Result<String> { no() }
        fn power_list_schemes(&self) -> Result<Vec<PowerSchemeInfo>> { no() }
        fn power_duplicate_scheme(&self, _: &str, _: &str) -> Result<()> { no() }
        fn power_set_active(&self, _: &str) -> Result<()> { no() }
        fn power_delete_scheme(&self, _: &str) -> Result<()> { no() }
        fn power_get_setting(&self, _: &str, _: &str, _: &str) -> Result<Option<(u32, u32)>> { no() }
        fn power_set_setting(&self, _: &str, _: &str, _: &str, _: u32, _: u32) -> Result<()> { no() }
        fn devices(&self, _: DeviceClass) -> Result<Vec<DeviceInfo>> { no() }
        fn run_command(&self, _: &str, _: &[String]) -> Result<CommandOutput> { no() }
        fn appx_installed(&self, _: &str) -> Result<bool> { no() }
        fn appx_remove(&self, _: &str) -> Result<()> { no() }
    }

    pub fn is_elevated() -> bool { false }
    pub fn os_build() -> u32 { 0 }
    pub fn create_restore_point(_: &str) -> Result<()> { no() }
}

#[cfg(not(windows))]
pub use imp::{create_restore_point, is_elevated, os_build};
