//! Recycle Bin access, behind a trait so the clean flow can be tested without
//! touching the real bin.

use crate::fsops::Measure;

pub trait RecycleBin {
    /// Size and item count across all drives, or `None` if unavailable.
    fn query(&self) -> Option<Measure>;
    /// Permanently empty the bin on every drive, without UI.
    fn empty(&self) -> anyhow::Result<()>;
}

/// The real Recycle Bin (`SHQueryRecycleBinW` / `SHEmptyRecycleBinW`).
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRecycleBin;

#[cfg(windows)]
impl RecycleBin for SystemRecycleBin {
    fn query(&self) -> Option<Measure> {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a valid, correctly sized out-parameter; a null
        // root path means "all drives".
        match unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) } {
            Ok(()) => {
                let bytes = info.i64Size;
                let items = info.i64NumItems;
                Some(Measure {
                    bytes: bytes.max(0) as u64,
                    files: items.max(0) as u64,
                })
            }
            Err(e) => {
                log::warn!("SHQueryRecycleBinW failed: {e}");
                None
            }
        }
    }

    fn empty(&self) -> anyhow::Result<()> {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{
            SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
        };

        // SAFETY: no window, null root = all drives, flags suppress all UI.
        unsafe {
            SHEmptyRecycleBinW(
                None,
                PCWSTR::null(),
                SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
            )
        }
        .map_err(|e| anyhow::anyhow!("emptying the Recycle Bin failed: {e}"))
    }
}

#[cfg(not(windows))]
impl RecycleBin for SystemRecycleBin {
    fn query(&self) -> Option<Measure> {
        None
    }
    fn empty(&self) -> anyhow::Result<()> {
        anyhow::bail!("the Recycle Bin is only supported on Windows")
    }
}
