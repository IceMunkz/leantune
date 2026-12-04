//! App-wide state and the startup sequence.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard};

use leantune_core::{data_dir, Catalog, Engine, GpuSettings, OperationReport, WindowsSystem};
use leantune_profiles::{ProfileEvent, ProfileStore, ProfileWatcher};

use crate::settings::{settings_path, AppSettings};

/// Lock, recovering from poisoning (a panic in one command must not brick
/// every later command).
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Run `f`, turning a panic into `None` (logged). Used around calls into the
/// other crates at startup/shutdown and in the profile worker.
pub fn guarded<R>(what: &str, f: impl FnOnce() -> R) -> Option<R> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(p) => {
            let msg = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic".to_string());
            log::error!("{what}: panicked: {msg}");
            None
        }
    }
}

pub fn err_string(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// What a running game profile changed, so exactly that can be undone.
#[derive(Debug, Clone)]
pub struct ActiveProfile {
    pub name: String,
    /// `OperationReport.succeeded` of the profile's apply.
    pub changed_ids: Vec<String>,
    /// GPU index and the settings it had before the profile's GPU settings.
    pub gpu_restore: Option<(u32, GpuSettings)>,
    /// This profile holds Boost on.
    pub boosted: bool,
}

pub struct AppState {
    pub engine: Mutex<Option<Engine<WindowsSystem>>>,
    pub engine_error: Option<String>,
    pub catalog_error: Option<String>,
    pub profiles: Mutex<Option<ProfileStore>>,
    pub profiles_error: Option<String>,
    pub settings: Mutex<AppSettings>,
    pub watcher: Mutex<Option<ProfileWatcher>>,
    /// Active profiles by id. Also serialises profile activation/deactivation.
    pub active: Mutex<HashMap<String, ActiveProfile>>,
    pub events_tx: Sender<ProfileEvent>,
    /// Set by tray "Quit" so `ExitRequested` is not prevented.
    pub quitting: AtomicBool,
    /// Set once shutdown cleanup has started; profile events are ignored after.
    pub shut_down: AtomicBool,
    /// Commands currently running (see `commands::blocking`). The process is
    /// only swapped for a fresh tray process when this is zero.
    pub in_flight: AtomicUsize,
    pub autopilot: crate::autopilot::Autopilot,
    pub memory: crate::memory_rt::MemoryRt,
    pub boost: crate::boost_rt::BoostRt,
    pub sleep: crate::sleep_rt::SleepRt,
}

impl AppState {
    pub fn settings(&self) -> AppSettings {
        lock(&self.settings).clone()
    }

    pub fn with_engine<R>(
        &self,
        f: impl FnOnce(&mut Engine<WindowsSystem>) -> R,
    ) -> Result<R, String> {
        let mut guard = lock(&self.engine);
        match guard.as_mut() {
            Some(engine) => Ok(f(engine)),
            None => Err(format!(
                "the tweak engine failed to start: {}",
                self.engine_error.as_deref().unwrap_or("unknown error")
            )),
        }
    }

    /// Apply tweaks through the engine. With `LEANTUNE_DRY_RUN` nothing is
    /// changed: the plan is logged and every id comes back as skipped.
    pub fn apply_tweaks(&self, ids: &[String]) -> Result<OperationReport, String> {
        if crate::autopilot::dry_run() {
            let plan = self.with_engine(|e| e.plan(ids))?.map_err(|e| format!("{e:#}"))?;
            log::info!("tweaks (dry run): would apply {} change(s) for {}", plan.len(), ids.join(", "));
            return Ok(dry_report(ids));
        }
        self.with_engine(|e| e.apply(ids))
    }

    /// Undo tweaks through the engine (logged only under `LEANTUNE_DRY_RUN`).
    pub fn revert_tweaks(&self, ids: &[String]) -> Result<OperationReport, String> {
        if crate::autopilot::dry_run() {
            log::info!("tweaks (dry run): would undo {}", ids.join(", "));
            return Ok(dry_report(ids));
        }
        self.with_engine(|e| e.revert(ids))
    }

    /// Undo every tweak Leantune changed (logged only under `LEANTUNE_DRY_RUN`).
    pub fn revert_all_tweaks(&self) -> Result<OperationReport, String> {
        if crate::autopilot::dry_run() {
            log::info!("tweaks (dry run): would undo everything");
            return Ok(dry_report(&[]));
        }
        self.with_engine(|e| e.revert_all())
    }

    pub fn with_profiles<R>(&self, f: impl FnOnce(&mut ProfileStore) -> R) -> Result<R, String> {
        let mut guard = lock(&self.profiles);
        match guard.as_mut() {
            Some(store) => Ok(f(store)),
            None => Err(format!(
                "game profiles could not be loaded: {}",
                self.profiles_error.as_deref().unwrap_or("unknown error")
            )),
        }
    }
}

/// What a tweak operation reports under `LEANTUNE_DRY_RUN`: nothing changed.
pub fn dry_report(ids: &[String]) -> OperationReport {
    OperationReport {
        skipped: ids.to_vec(),
        warnings: vec![DRY_RUN_NOTE.to_string()],
        ..Default::default()
    }
}

pub const DRY_RUN_NOTE: &str = "Dry run (LEANTUNE_DRY_RUN): nothing was changed.";

/// Startup sequence (SPEC "shell"): GPU crash guard, catalog, engine,
/// profiles, settings. Never fails: errors are kept and reported by the
/// commands that need the missing part.
pub fn init() -> (AppState, Receiver<ProfileEvent>) {
    // A dry run never touches the GPU, so it can't have left an overclock behind.
    let crash_check = if crate::autopilot::dry_run() {
        log::info!("gpu (dry run): crash guard check skipped");
        None
    } else {
        guarded("gpu crash guard check", leantune_gpu::crash_guard_check)
    };
    match crash_check {
        Some(Ok(true)) => {
            log::warn!("previous session ended while a GPU overclock was active; GPUs were reset")
        }
        Some(Ok(false)) | None => {}
        Some(Err(e)) => log::error!("gpu crash guard check failed: {e:#}"),
    }

    let (catalog, catalog_error) = match guarded("catalog", leantune_catalog::builtin) {
        Some(Ok(c)) => (c, None),
        Some(Err(e)) => (Catalog::default(), Some(format!("{e:#}"))),
        None => (Catalog::default(), Some("catalog loader panicked".to_string())),
    };
    if let Some(e) = &catalog_error {
        log::error!("catalog failed to load: {e}");
    }

    let dir = data_dir();
    let journal = dir.join("journal.json");
    let (engine, engine_error) =
        match guarded("engine", || Engine::new(WindowsSystem::new(), catalog, journal)) {
            Some(Ok(e)) => (Some(e), None),
            Some(Err(e)) => (None, Some(format!("{e:#}"))),
            None => (None, Some("engine panicked while starting".to_string())),
        };
    if let Some(e) = &engine_error {
        log::error!("engine failed to start: {e}");
    }

    let (profiles, profiles_error) =
        match guarded("profiles", || ProfileStore::open(dir.join("profiles.json"))) {
            Some(Ok(p)) => (Some(p), None),
            Some(Err(e)) => (None, Some(format!("{e:#}"))),
            None => (None, Some("profile store panicked while opening".to_string())),
        };
    if let Some(e) = &profiles_error {
        log::error!("profiles failed to load: {e}");
    }

    let settings = AppSettings::load(&settings_path());
    let (events_tx, events_rx) = mpsc::channel();

    let state = AppState {
        engine: Mutex::new(engine),
        engine_error,
        catalog_error,
        profiles: Mutex::new(profiles),
        profiles_error,
        settings: Mutex::new(settings),
        watcher: Mutex::new(None),
        active: Mutex::new(HashMap::new()),
        events_tx,
        quitting: AtomicBool::new(false),
        shut_down: AtomicBool::new(false),
        in_flight: AtomicUsize::new(0),
        autopilot: crate::autopilot::Autopilot::load(dir.join("autopilot.json")),
        memory: Default::default(),
        boost: Default::default(),
        sleep: Default::default(),
    };
    (state, events_rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_report_changes_nothing_and_says_so() {
        let ids = vec!["a".to_string(), "b".to_string()];
        let r = dry_report(&ids);
        assert!(r.succeeded.is_empty() && r.failed.is_empty());
        assert_eq!(r.skipped, ids);
        assert!(!r.reboot_required && !r.restore_point_created);
        assert_eq!(r.warnings, vec![DRY_RUN_NOTE.to_string()]);
    }
}
