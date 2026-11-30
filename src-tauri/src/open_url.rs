//! Open an https link in the default browser.
//!
//! Leantune runs elevated, and a plain `ShellExecuteW` would start the
//! browser elevated too. So the URL is handed to the desktop shell
//! (explorer.exe, which runs unelevated) through `IShellDispatch2::ShellExecute`.
//! If that is unavailable (no explorer shell), it falls back to `ShellExecuteW`.

use std::mem::ManuallyDrop;

use anyhow::{anyhow, bail};
use windows::core::{Interface, BSTR, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, ShellExecuteW,
    ShellWindows, CSIDL_DESKTOP, SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP,
    SWFO_NEEDDISPATCH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Only plain `https://` URLs without whitespace, quotes or control characters.
pub fn validate(url: &str) -> anyhow::Result<()> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| anyhow!("only https:// links can be opened"))?;
    if rest.is_empty() || url.len() > 2048 {
        bail!("invalid link");
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}'))
    {
        bail!("invalid characters in link");
    }
    Ok(())
}

pub fn open(url: &str) -> anyhow::Result<()> {
    validate(url)?;
    let url = url.to_string();
    // Own thread so COM can be initialised as STA without affecting the pool.
    std::thread::spawn(move || {
        if let Err(e) = open_unelevated(&url) {
            log::warn!("shell dispatch failed ({e}); using ShellExecuteW");
            shell_execute(&url)
        } else {
            Ok(())
        }
    })
    .join()
    .map_err(|_| anyhow!("open_url thread panicked"))?
}

fn variant_i4(v: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: v },
            }),
        },
    }
}

fn open_unelevated(url: &str) -> windows::core::Result<()> {
    // SAFETY: standard COM calls on this thread; COM is uninitialised at the end
    // only if this call initialised it, and all interfaces are dropped first.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = (|| {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let loc = variant_i4(CSIDL_DESKTOP as i32);
            let empty = VARIANT::default();
            let mut hwnd = 0i32;
            let disp: IDispatch =
                windows.FindWindowSW(&loc, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let sp: IServiceProvider = disp.cast()?;
            let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
            let view = browser.QueryActiveShellView()?;
            let folder_view: IShellFolderViewDual = view.GetItemObject(SVGIO_BACKGROUND)?;
            let shell: IShellDispatch2 = folder_view.Application()?.cast()?;
            shell.ShellExecute(
                &BSTR::from(url),
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
                &variant_i4(SW_SHOWNORMAL.0),
            )
        })();
        if hr.is_ok() {
            CoUninitialize();
        }
        result
    }
}

fn shell_execute(url: &str) -> anyhow::Result<()> {
    let file = HSTRING::from(url);
    let verb = HSTRING::from("open");
    // SAFETY: valid null-terminated wide strings for the duration of the call.
    let h = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Per the docs, values <= 32 are errors.
    if h.0 as usize <= 32 {
        bail!("could not open the link (ShellExecute error {})", h.0 as usize);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;

    #[test]
    fn only_https() {
        assert!(validate("https://github.com/amitxv/PC-Tuning").is_ok());
        assert!(validate("https://example.com/a?b=c&d=e#f").is_ok());
        assert!(validate("http://example.com").is_err());
        assert!(validate("file:///C:/Windows").is_err());
        assert!(validate("https://").is_err());
        assert!(validate("https://a.com/ x").is_err());
        assert!(validate("https://a.com/\"&calc").is_err());
        assert!(validate("HTTPS://a.com").is_err());
    }
}
