//! Command-line modes that run without the window, tray or single-instance
//! lock.
//!
//! `leantune-app --register-startup`: point the Start with Windows task at
//! this exe (used by the installer).
//!
//! `leantune-app --purge-standby` (or `-purge`): empty the standby list once
//! and exit, e.g. from a script or a shortcut.
//!
//! `leantune-app --undo-all`: restore DNS, MSI, startup app and game settings, remove game QoS
//! policies, revert
//! every change in the backup journal (newest first) and remove the Start with Windows task. With
//! `LEANTUNE_DRY_RUN=1` it only lists what it would undo.

use leantune_core::{data_dir, Engine, WindowsSystem};

pub const UNDO_ALL_FLAG: &str = "--undo-all";
pub const PURGE_FLAGS: &[&str] = &["--purge-standby", "-purge"];
pub const REGISTER_STARTUP_FLAG: &str = "--register-startup";

/// Installer: point the Start with Windows task at this exe, if that setting
/// is on. Exit code 0 = done or nothing to do, 1 = failed.
pub fn register_startup() -> i32 {
    let settings = crate::settings::AppSettings::load(&crate::settings::settings_path());
    if !settings.start_with_windows || crate::autopilot::dry_run() {
        return 0;
    }
    match crate::autostart::set_enabled(true) {
        Ok(()) => {
            log::info!("register-startup: Start with Windows now runs this copy");
            0
        }
        Err(e) => {
            log::error!("register-startup: {e:#}");
            1
        }
    }
}

/// Exit code: 0 = emptied (or dry run), 1 = failed.
pub fn purge_standby() -> i32 {
    if crate::autopilot::dry_run() {
        log::info!("purge (dry run): would empty the standby list");
        return 0;
    }
    match leantune_memory::purge_standby() {
        Ok(()) => {
            log::info!("purge: emptied the standby list");
            0
        }
        Err(e) => {
            log::error!("purge: {e:#}");
            1
        }
    }
}

/// Exit code: 0 = everything undone (or nothing to undo), 1 = something failed.
pub fn undo_all() -> i32 {
    let catalog = match leantune_catalog::builtin() {
        Ok(c) => c,
        Err(e) => {
            log::error!("undo-all: catalog failed to load: {e:#}");
            return 1;
        }
    };
    let mut engine = match Engine::new(WindowsSystem::new(), catalog, data_dir().join("journal.json")) {
        Ok(e) => e,
        Err(e) => {
            log::error!("undo-all: could not open the backup journal: {e:#}");
            return 1;
        }
    };

    let ids: Vec<String> = engine.history().into_iter().map(|h| h.tweak_id).collect();
    if crate::autopilot::dry_run() {
        log::info!("undo-all (dry run): would undo {} change(s): {}", ids.len(), ids.join(", "));
        crate::network_rt::undo_all();
        crate::msi_rt::undo_all();
        let _ = crate::startup_rt::undo_all();
        let _ = crate::games_rt::undo_all();
        return 0;
    }

    crate::network_rt::undo_all();
    crate::msi_rt::undo_all();
    let startup_ok = crate::startup_rt::undo_all();
    let games_ok = crate::games_rt::undo_all();
    let report = engine.revert_all();
    log::info!("undo-all: undid {}, failed {}", report.succeeded.len(), report.failed.len());
    for f in &report.failed {
        log::warn!("undo-all: {}: {}", f.id, f.error);
    }
    if let Err(e) = crate::autostart::set_enabled(false) {
        log::warn!("undo-all: could not remove the Start with Windows task: {e:#}");
    }
    if !startup_ok || !games_ok {
        log::warn!("undo-all: some startup app or game settings couldn't be put back (see above)");
    }
    if report.failed.is_empty() && startup_ok && games_ok {
        0
    } else {
        1
    }
}
