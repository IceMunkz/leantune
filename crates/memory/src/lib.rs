//! Standby list cleaner and system timer resolution.
//!
//! - [`stats`] reads the memory lists (free, zeroed, standby, modified).
//! - [`purge_standby`] empties the standby list, the way RAMMap's "Empty
//!   Standby List" does. Needs admin.
//! - [`request_timer_resolution`] holds a finer system timer resolution for as
//!   long as this process runs (or until [`release_timer_resolution`]).
//! - [`measure_sleep`] measures how long `Sleep(1)` really takes.
//!
//! The policy ("purge when standby is at least X MB and free memory is below
//! Y MB") is [`should_purge`], which is pure and tested.

use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod win;

pub const MB: u64 = 1024 * 1024;

/// Physical memory, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryStats {
    pub total_bytes: u64,
    /// Free + zeroed pages: memory nothing is using or caching.
    /// `None` when the memory lists can't be read (not elevated).
    pub free_bytes: Option<u64>,
    /// Cached pages Windows can hand out instantly (all priorities).
    pub standby_bytes: Option<u64>,
    /// Changed pages waiting to be written to disk.
    pub modified_bytes: Option<u64>,
    /// What Task Manager calls "Available" (free + standby).
    pub available_bytes: u64,
}

/// System timer resolution, in 100 ns units (5000 = 0.5 ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerResolution {
    /// Coarsest the hardware allows (usually 156250 = 15.625 ms).
    pub coarsest: u32,
    /// Finest the hardware allows (usually 5000 = 0.5 ms).
    pub finest: u32,
    /// What the system timer is running at right now.
    pub current: u32,
}

/// `Sleep(1)` timings, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SleepMeasurement {
    pub samples: u32,
    pub mean_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
}

/// What a memory clean-up touches (the areas Mem Reduct, EasyMem and Wise
/// Memory Optimizer offer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanAreas {
    /// Trim every process's working set (its pages move to standby/modified).
    pub working_sets: bool,
    /// Trim the system file cache's working set.
    pub system_cache: bool,
    /// Write changed pages to disk and free them.
    pub modified_list: bool,
    /// Drop only the lowest-priority cached pages.
    pub standby_low: bool,
    /// Drop all cached pages (overrides `standby_low`).
    pub standby_all: bool,
    /// Merge identical memory pages (Windows 10+).
    pub combine_pages: bool,
    /// Write pending registry changes and drop its cache (Windows 8.1+).
    pub registry_cache: bool,
}

impl CleanAreas {
    /// Quick and gentle: what apps aren't using right now.
    pub const LIGHT: CleanAreas = CleanAreas {
        working_sets: true,
        system_cache: false,
        modified_list: false,
        standby_low: true,
        standby_all: false,
        combine_pages: false,
        registry_cache: false,
    };
    /// The usual memory-cleaner run.
    pub const NORMAL: CleanAreas = CleanAreas {
        working_sets: true,
        system_cache: true,
        modified_list: true,
        standby_low: true,
        standby_all: false,
        combine_pages: false,
        registry_cache: true,
    };
    /// Everything, including all cached files.
    pub const DEEP: CleanAreas = CleanAreas {
        working_sets: true,
        system_cache: true,
        modified_list: true,
        standby_low: true,
        standby_all: true,
        combine_pages: true,
        registry_cache: true,
    };

    pub fn any(&self) -> bool {
        self.working_sets
            || self.system_cache
            || self.modified_list
            || self.standby_low
            || self.standby_all
            || self.combine_pages
            || self.registry_cache
    }
}

impl Default for CleanAreas {
    fn default() -> Self {
        CleanAreas::NORMAL
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanReport {
    /// How much more memory was available afterwards.
    pub freed_bytes: u64,
    pub done: Vec<String>,
    pub failed: Vec<String>,
}

/// Percentage of RAM in use (0-100).
pub fn usage_pct(stats: &MemoryStats) -> u8 {
    if stats.total_bytes == 0 {
        return 0;
    }
    let used = stats.total_bytes.saturating_sub(stats.available_bytes);
    ((used as f64 / stats.total_bytes as f64) * 100.0).round().clamp(0.0, 100.0) as u8
}

/// The cleaner's rule: purge only when the standby list has grown to at least
/// `standby_min_mb` AND free memory has dropped below `free_below_mb`. Both
/// must hold, so a PC with plenty of free memory is never touched. Unknown
/// values never trigger a purge.
pub fn should_purge(stats: &MemoryStats, standby_min_mb: u64, free_below_mb: u64) -> bool {
    match (stats.standby_bytes, stats.free_bytes) {
        (Some(standby), Some(free)) => {
            standby >= standby_min_mb.saturating_mul(MB) && free < free_below_mb.saturating_mul(MB)
        }
        _ => false,
    }
}

/// Summarise raw `Sleep(1)` durations.
pub fn summarize(samples_ms: &[f64]) -> Option<SleepMeasurement> {
    if samples_ms.is_empty() {
        return None;
    }
    let n = samples_ms.len() as f64;
    Some(SleepMeasurement {
        samples: samples_ms.len() as u32,
        mean_ms: samples_ms.iter().sum::<f64>() / n,
        min_ms: samples_ms.iter().copied().fold(f64::INFINITY, f64::min),
        max_ms: samples_ms.iter().copied().fold(0.0, f64::max),
    })
}

/// Lower-cased process name with `.exe` added if it has no extension, so
/// "Game" and "game.EXE" match the same process.
pub fn normalize_exe(name: &str) -> String {
    let n = name.trim().to_lowercase();
    if n.is_empty() || n.contains('.') {
        n
    } else {
        format!("{n}.exe")
    }
}

#[cfg(windows)]
pub use win::{
    clean, measure_sleep, purge_standby, release_timer_resolution, request_timer_resolution, stats,
    timer_resolution,
};

#[cfg(not(windows))]
mod unsupported {
    use super::*;
    fn no() -> anyhow::Error {
        anyhow::anyhow!("only supported on Windows")
    }
    pub fn stats() -> anyhow::Result<MemoryStats> {
        Err(no())
    }
    pub fn purge_standby() -> anyhow::Result<()> {
        Err(no())
    }
    pub fn timer_resolution() -> anyhow::Result<TimerResolution> {
        Err(no())
    }
    pub fn request_timer_resolution(_hns: u32) -> anyhow::Result<u32> {
        Err(no())
    }
    pub fn release_timer_resolution() {}
    pub fn measure_sleep(_samples: u32) -> Option<SleepMeasurement> {
        None
    }
    pub fn clean(_areas: &CleanAreas) -> CleanReport {
        CleanReport { failed: vec!["only supported on Windows".into()], ..Default::default() }
    }
}
#[cfg(not(windows))]
pub use unsupported::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn st(standby_mb: Option<u64>, free_mb: Option<u64>) -> MemoryStats {
        MemoryStats {
            total_bytes: 16 * 1024 * MB,
            free_bytes: free_mb.map(|m| m * MB),
            standby_bytes: standby_mb.map(|m| m * MB),
            modified_bytes: Some(0),
            available_bytes: 0,
        }
    }

    #[test]
    fn purges_only_when_both_limits_are_crossed() {
        assert!(should_purge(&st(Some(1024), Some(1023)), 1024, 1024));
        assert!(should_purge(&st(Some(4000), Some(10)), 1024, 1024));
        // Plenty free: leave the cache alone however big it is.
        assert!(!should_purge(&st(Some(8000), Some(1024)), 1024, 1024));
        // Low free memory but a small standby list: nothing worth freeing.
        assert!(!should_purge(&st(Some(1023), Some(10)), 1024, 1024));
    }

    #[test]
    fn unknown_values_never_purge() {
        assert!(!should_purge(&st(None, Some(0)), 0, 1024));
        assert!(!should_purge(&st(Some(9000), None), 0, 1024));
    }

    #[test]
    fn huge_limits_do_not_overflow() {
        assert!(!should_purge(&st(Some(9000), Some(10)), u64::MAX, 1024));
        assert!(should_purge(&st(Some(9000), Some(10)), 1024, u64::MAX));
    }

    #[test]
    fn summarize_sleeps() {
        assert_eq!(summarize(&[]), None);
        let m = summarize(&[1.0, 2.0, 1.5]).unwrap();
        assert_eq!(m.samples, 3);
        assert!((m.mean_ms - 1.5).abs() < 1e-9);
        assert_eq!(m.min_ms, 1.0);
        assert_eq!(m.max_ms, 2.0);
    }

    #[test]
    fn usage_and_presets() {
        let s = MemoryStats { total_bytes: 1000, free_bytes: None, standby_bytes: None, modified_bytes: None, available_bytes: 250 };
        assert_eq!(usage_pct(&s), 75);
        assert_eq!(usage_pct(&MemoryStats { total_bytes: 0, ..s }), 0);
        let (light, deep) = (CleanAreas::LIGHT, CleanAreas::DEEP);
        assert!(light.any() && !light.standby_all);
        assert!(deep.standby_all && deep.combine_pages);
        assert_eq!(CleanAreas::default(), CleanAreas::NORMAL);
        let none = CleanAreas { working_sets: false, standby_low: false, ..CleanAreas::LIGHT };
        assert!(!none.any());
    }

    #[test]
    fn exe_names_normalize() {
        assert_eq!(normalize_exe(" Game "), "game.exe");
        assert_eq!(normalize_exe("Game.EXE"), "game.exe");
        assert_eq!(normalize_exe("tool.bin"), "tool.bin");
        assert_eq!(normalize_exe("  "), "");
    }
}
