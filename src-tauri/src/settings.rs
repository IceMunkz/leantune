//! `AppSettings`, persisted as `data_dir()/settings.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// Shell-owned settings (see the command interface in docs/SPEC.md).
///
/// Defaults are "hands off": Autopilot on, Leantune starts with Windows and
/// stays in the tray, so after the first launch the user never has to do
/// anything. Every default can be turned off in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    /// Tray + game-profile watcher + Autopilot keep running when the window is closed.
    #[serde(default = "default_true")]
    pub background_enabled: bool,
    /// A "Leantune" scheduled task starts `--background` at logon, elevated.
    #[serde(default = "default_true")]
    pub start_with_windows: bool,
    /// Restore point before applying (review dialog default and Autopilot).
    #[serde(default = "default_true")]
    pub restore_point_before_apply: bool,
    /// Keep the recommended tweaks applied and junk cleaned, unattended (autopilot.rs).
    #[serde(default = "default_true")]
    pub autopilot: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            background_enabled: true,
            start_with_windows: true,
            restore_point_before_apply: true,
            autopilot: true,
        }
    }
}

pub fn settings_path() -> PathBuf {
    leantune_core::data_dir().join("settings.json")
}

impl AppSettings {
    /// Missing or unreadable file = defaults (logged, never fatal).
    pub fn load(path: &Path) -> AppSettings {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("{}: {e}; using default settings", path.display());
                AppSettings::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => AppSettings::default(),
            Err(e) => {
                log::warn!("{}: {e}; using default settings", path.display());
                AppSettings::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        write_atomic(path, &json)
    }
}

/// Write a temp file next to `path`, then rename it over `path`.
pub fn write_atomic(path: &Path, data: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}
