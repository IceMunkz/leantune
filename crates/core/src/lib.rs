//! leantune-core: the tweak model and the engine that plans, applies (with a
//! backup journal) and reverts tweaks.
//!
//! The public signatures in this file and in `engine.rs` are a contract used by
//! other crates. Add new items freely; don't change existing signatures.

pub mod engine;
pub mod fake;
pub mod journal;
pub mod model;
mod ops;
pub mod system;
mod windows_system;

#[cfg(test)]
mod tests;

pub use engine::{Engine, SystemOps, WindowsSystem};
pub use model::*;

use std::path::PathBuf;

/// The same per-action check the engine runs before applying. Catalog
/// validation uses it so a bad entry fails `cargo test`, not a user's click.
pub fn validate_action(action: &Action) -> anyhow::Result<()> {
    ops::validate(action)
}

/// `%ProgramData%\Leantune`, created if missing. All app state lives here
/// (journal.json, profiles.json, settings.json, gpu-guard.json).
pub fn data_dir() -> PathBuf {
    // Development/testing: point a test copy at its own folder so it never
    // touches the real app's backups, settings or Autopilot record.
    if let Some(dir) = std::env::var_os("LEANTUNE_DATA_DIR").filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let dir = base.join("Leantune");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// True when the current process runs with administrator rights.
pub fn is_elevated() -> bool {
    engine::is_elevated_impl()
}

/// Windows build number (e.g. 26100).
pub fn os_build() -> u32 {
    engine::os_build_impl()
}

/// Create a System Restore point. Windows throttles these (one per 24h by
/// default); that case should return Ok with a log line, not an error.
pub fn create_restore_point(description: &str) -> anyhow::Result<()> {
    engine::create_restore_point_impl(description)
}
