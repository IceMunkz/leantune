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
    /// Keep the window above other windows.
    #[serde(default)]
    pub always_on_top: bool,
    /// Turn on experimental features: GPU overclocking (the GPU page and game
    /// profiles). Off by default; with it off, no clock or power change is
    /// ever applied.
    #[serde(default)]
    pub experimental: bool,
    /// The Simple view's level. Autopilot keeps "safer" to safe-risk tweaks.
    #[serde(default)]
    pub simple_level: SimpleLevel,
    /// Standby list cleaner and timer resolution (memory_rt.rs).
    #[serde(default)]
    pub memory: MemorySettings,
    /// What Boost closes and pauses (boost_rt.rs).
    #[serde(default)]
    pub boost: BoostSettings,
    #[serde(default)]
    pub network: NetworkSettings,
    /// Sleep mode and switching modes by itself (sleep_rt.rs).
    #[serde(default)]
    pub sleep: SleepSettings,
}

/// How far the Simple view's one click goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimpleLevel {
    /// Only safe-risk recommended tweaks.
    Safer,
    /// The recommended preset.
    #[default]
    Balanced,
    /// Recommended plus the `max_preset` performance tweaks (applied once by
    /// the click; Autopilot maintains only the recommended ones).
    Max,
}

/// Network page settings (network_rt.rs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    /// Keep a DSCP 46 QoS policy for every game profile's executables.
    pub game_qos: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            background_enabled: true,
            start_with_windows: true,
            restore_point_before_apply: true,
            autopilot: true,
            always_on_top: false,
            experimental: false,
            simple_level: SimpleLevel::default(),
            memory: MemorySettings::default(),
            boost: BoostSettings::default(),
            network: NetworkSettings::default(),
            sleep: SleepSettings::default(),
        }
    }
}

/// Sleep mode and the automatic switches (sleep_rt.rs). The switches are on
/// by default; the bedtime timer is off until you turn it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SleepSettings {
    /// Turn Sleep mode on by itself while a video plays (and off after it).
    pub auto_sleep: bool,
    /// Turn Boost on by itself while a known game runs.
    pub auto_boost_games: bool,
    /// How far Sleep mode goes.
    pub strength: leantune_sleep::Strength,
    /// Put the PC to sleep once the video has ended and there has been no
    /// sound and no mouse or keyboard use for `bedtime_minutes`.
    pub bedtime: bool,
    pub bedtime_minutes: u32,
}

impl Default for SleepSettings {
    fn default() -> Self {
        SleepSettings {
            auto_sleep: true,
            auto_boost_games: true,
            strength: leantune_sleep::Strength::Gentle,
            bedtime: false,
            bedtime_minutes: 30,
        }
    }
}

impl SleepSettings {
    pub const BEDTIME_MINUTES: std::ops::RangeInclusive<u32> = 10..=180;

    pub fn sanitized(mut self) -> Self {
        self.bedtime_minutes = self.bedtime_minutes.clamp(*Self::BEDTIME_MINUTES.start(), *Self::BEDTIME_MINUTES.end());
        self
    }
}

/// Your Boost choices. Anything not listed uses Boost's default: close
/// background apps, pause the recommended services, keep the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoostSettings {
    /// By app (root exe name, lower-case): true = close, false = keep.
    pub apps: std::collections::BTreeMap<String, bool>,
    /// By service (base name, lower-case): true = pause, false = keep.
    pub services: std::collections::BTreeMap<String, bool>,
    /// Also empty the standby list when Boost starts.
    pub purge_standby: bool,
    /// Switch to the Ultimate or High performance power plan while Boost is
    /// on (if Windows has one; never on a PC with a battery).
    pub power_plan: bool,
    /// Hold a 0.5 ms timer resolution while Boost is on.
    pub timer: bool,
    /// Put background apps Boost keeps running into efficiency mode
    /// (EcoQoS, below-normal priority) while Boost is on.
    pub efficiency_mode: bool,
}

impl Default for BoostSettings {
    fn default() -> Self {
        BoostSettings {
            apps: Default::default(),
            services: Default::default(),
            purge_standby: true,
            power_plan: true,
            timer: true,
            efficiency_mode: true,
        }
    }
}

impl BoostSettings {
    /// Lower-case the keys (choices come from the UI).
    pub fn sanitized(self) -> Self {
        let lower = |m: std::collections::BTreeMap<String, bool>| {
            m.into_iter()
                .map(|(k, v)| (k.trim().to_lowercase(), v))
                .filter(|(k, _)| !k.is_empty())
                .collect()
        };
        BoostSettings { apps: lower(self.apps), services: lower(self.services), ..self }
    }
}

/// Off by default: both are disputed or have a cost (see the Memory page),
/// so they are the user's call rather than part of Autopilot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemorySettings {
    /// Empty the standby list when both limits below are crossed.
    pub standby_cleaner: bool,
    /// ...the standby list is at least this big (MB)
    pub standby_min_mb: u64,
    /// ...and free memory is below this (MB).
    pub free_below_mb: u64,
    /// How often to check, in milliseconds.
    pub poll_ms: u64,
    /// Never purge while one of these processes runs (e.g. "game.exe").
    pub exclusions: Vec<String>,
    /// Hold a finer system timer resolution while Leantune runs.
    pub timer_enabled: bool,
    /// Requested resolution in 100 ns units (5000 = 0.5 ms).
    pub timer_100ns: u32,
    /// What the memory cleaner frees ("Clean now", auto clean, tray).
    pub clean_areas: leantune_memory::CleanAreas,
    /// Clean automatically when RAM use reaches this % (0 = off).
    pub auto_clean_pct: u8,
    /// Clean automatically every N minutes (0 = off).
    pub auto_clean_minutes: u32,
    /// Show RAM use in the tray icon's tooltip.
    pub tray_usage: bool,
}

impl Default for MemorySettings {
    fn default() -> Self {
        MemorySettings {
            standby_cleaner: false,
            standby_min_mb: 1024,
            free_below_mb: 1024,
            poll_ms: 1000,
            exclusions: Vec::new(),
            timer_enabled: false,
            timer_100ns: 5000,
            clean_areas: leantune_memory::CleanAreas::NORMAL,
            auto_clean_pct: 0,
            auto_clean_minutes: 0,
            tray_usage: false,
        }
    }
}

impl MemorySettings {
    pub const POLL_MS: std::ops::RangeInclusive<u64> = 250..=60_000;
    pub const TIMER_100NS: std::ops::RangeInclusive<u32> = 5000..=156_250;
    const MAX_MB: u64 = 16 * 1024 * 1024;

    /// Clamp everything into range and tidy the exclusion list.
    pub fn sanitized(mut self) -> Self {
        self.standby_min_mb = self.standby_min_mb.min(Self::MAX_MB);
        self.free_below_mb = self.free_below_mb.min(Self::MAX_MB);
        self.poll_ms = self.poll_ms.clamp(*Self::POLL_MS.start(), *Self::POLL_MS.end());
        self.timer_100ns = self.timer_100ns.clamp(*Self::TIMER_100NS.start(), *Self::TIMER_100NS.end());
        if self.auto_clean_pct != 0 {
            self.auto_clean_pct = self.auto_clean_pct.clamp(50, 99);
        }
        self.auto_clean_minutes = self.auto_clean_minutes.min(24 * 60);
        let mut seen = std::collections::BTreeSet::new();
        self.exclusions = self
            .exclusions
            .iter()
            .map(|e| leantune_memory::normalize_exe(e))
            .filter(|e| !e.is_empty() && seen.insert(e.clone()))
            .collect();
        self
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_files_get_memory_defaults() {
        let s: AppSettings = serde_json::from_str(
            r#"{"background_enabled":true,"start_with_windows":false,"restore_point_before_apply":true,"autopilot":true}"#,
        )
        .unwrap();
        assert!(!s.start_with_windows);
        assert_eq!(s.memory, MemorySettings::default());
        assert!(!s.always_on_top);
        assert!(!s.experimental, "overclocking stays off until you turn on experimental features");
        assert_eq!(s.boost, BoostSettings::default());
        assert!(s.boost.purge_standby);
        assert!(!s.network.game_qos);
        assert_eq!(s.sleep, SleepSettings::default());
        assert!(s.sleep.auto_sleep && s.sleep.auto_boost_games, "switching by itself is on by default");
        assert!(!s.sleep.bedtime, "the bedtime timer is off until you turn it on");
        assert_eq!(s.sleep.strength, leantune_sleep::Strength::Gentle);
    }

    #[test]
    fn bedtime_minutes_are_clamped() {
        let s = SleepSettings { bedtime_minutes: 1, ..Default::default() }.sanitized();
        assert_eq!(s.bedtime_minutes, 10);
        let s = SleepSettings { bedtime_minutes: 9999, ..Default::default() }.sanitized();
        assert_eq!(s.bedtime_minutes, 180);
    }

    #[test]
    fn memory_settings_are_clamped_and_tidied() {
        let m = MemorySettings {
            poll_ms: 1,
            timer_100ns: 1,
            standby_min_mb: u64::MAX,
            exclusions: vec![" Game ".into(), "game.exe".into(), "".into(), "Other.EXE".into()],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(m.poll_ms, 250);
        assert_eq!(m.timer_100ns, 5000);
        assert_eq!(m.standby_min_mb, 16 * 1024 * 1024);
        assert_eq!(m.exclusions, vec!["game.exe", "other.exe"]);
        let c = MemorySettings { auto_clean_pct: 10, auto_clean_minutes: 99_999, ..Default::default() }.sanitized();
        assert_eq!((c.auto_clean_pct, c.auto_clean_minutes), (50, 1440));
        assert_eq!(MemorySettings::default().sanitized().auto_clean_pct, 0);
    }
}
