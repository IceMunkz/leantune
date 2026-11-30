//! Command-line modes that run without the window, tray or single-instance
//! lock. Used by the uninstaller.
//!
//! `leantune-app --undo-all`: revert every change in the backup journal
//! (newest first) and remove the Start with Windows task. With
//! `LEANTUNE_DRY_RUN=1` it only lists what it would undo.

use leantune_core::{data_dir, Engine, WindowsSystem};

pub const UNDO_ALL_FLAG: &str = "--undo-all";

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
        return 0;
    }

    let report = engine.revert_all();
    log::info!("undo-all: undid {}, failed {}", report.succeeded.len(), report.failed.len());
    for f in &report.failed {
        log::warn!("undo-all: {}: {}", f.id, f.error);
    }
    if let Err(e) = crate::autostart::set_enabled(false) {
        log::warn!("undo-all: could not remove the Start with Windows task: {e:#}");
    }
    if report.failed.is_empty() {
        0
    } else {
        1
    }
}
