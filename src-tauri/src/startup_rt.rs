//! Startup apps page: turn entries off or on the way Task Manager does, with
//! a backup.
//!
//! Before an entry is changed the first time, its original on/off state value
//! is saved to `data_dir()/startup-backup.json`. "Restore" (and the
//! uninstaller) put exactly that back. `LEANTUNE_DRY_RUN=1` only logs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use leantune_core::system::RegData;
use leantune_core::WindowsSystem;
use leantune_startup::{Source, StartupItem};
use serde::{Deserialize, Serialize};

use crate::autopilot::dry_run;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    source: Source,
    /// The state value before Leantune's first change (`None`: there was none).
    original: Option<RegData>,
}

fn path() -> PathBuf {
    leantune_core::data_dir().join("startup-backup.json")
}

fn load() -> BTreeMap<String, Entry> {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(b: &BTreeMap<String, Entry>) -> Result<(), String> {
    if b.is_empty() {
        let _ = std::fs::remove_file(path());
        return Ok(());
    }
    let json = serde_json::to_vec_pretty(b).map_err(|e| e.to_string())?;
    crate::settings::write_atomic(&path(), &json).map_err(|e| format!("{e:#}"))
}

/// Now as a Windows FILETIME (100 ns ticks since 1601).
fn filetime_now() -> u64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (unix.as_secs() + 11_644_473_600) * 10_000_000 + u64::from(unix.subsec_nanos() / 100)
}

#[derive(Debug, Clone, Serialize)]
pub struct StartupOverview {
    pub items: Vec<StartupItem>,
    /// Ids Leantune changed (and can restore).
    pub changed: Vec<String>,
    pub dry_run: bool,
}

fn items() -> Vec<StartupItem> {
    leantune_startup::list(&WindowsSystem::new(), &leantune_startup::folder_entries(), &leantune_startup::describe)
}

pub fn overview() -> StartupOverview {
    let b = load();
    let items = items();
    // Only list backups for entries that still exist.
    let changed = b.keys().filter(|id| items.iter().any(|i| &i.id == *id)).cloned().collect();
    StartupOverview { items, changed, dry_run: dry_run() }
}

pub fn set(id: &str, enabled: bool) -> Result<StartupOverview, String> {
    let item = items().into_iter().find(|i| i.id == id).ok_or("that startup entry isn't there any more")?;
    if item.locked && !enabled {
        return Err(format!("{} is part of Windows or keeps your PC safe, so Leantune leaves it on", item.name));
    }
    if item.enabled == enabled {
        return Ok(overview());
    }
    if dry_run() {
        log::info!("startup (dry run): would turn {} {}", item.name, if enabled { "on" } else { "off" });
        return Ok(overview());
    }
    let sys = WindowsSystem::new();
    let before = leantune_startup::set_enabled(&sys, item.source, &item.name, enabled, filetime_now())
        .map_err(|e| format!("{e:#}"))?;
    let mut b = load();
    b.entry(item.id.clone()).or_insert(Entry { name: item.name.clone(), source: item.source, original: before });
    save(&b)?;
    log::info!("startup: {} {}", item.name, if enabled { "on" } else { "off" });
    Ok(overview())
}

/// Put every changed entry back. Returns the names restored.
pub fn restore_all() -> Result<Vec<String>, String> {
    let mut b = load();
    if dry_run() {
        log::info!("startup (dry run): would restore {} entr(ies)", b.len());
        return Ok(b.values().map(|e| e.name.clone()).collect());
    }
    let sys = WindowsSystem::new();
    let mut restored = Vec::new();
    let mut errors = Vec::new();
    for (id, e) in b.clone() {
        match leantune_startup::restore(&sys, e.source, &e.name, e.original.as_ref()) {
            Ok(()) => {
                b.remove(&id);
                restored.push(e.name);
            }
            Err(err) => errors.push(format!("{}: {err:#}", e.name)),
        }
    }
    save(&b)?;
    if !errors.is_empty() && restored.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(restored)
}

/// Uninstaller.
pub fn undo_all() {
    if let Err(e) = restore_all() {
        log::warn!("undo-all: startup restore: {e}");
    }
}
