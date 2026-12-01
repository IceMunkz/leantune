//! Startup apps page: turn entries off or on the way Task Manager does, with
//! a backup.
//!
//! Before an entry is changed the first time, its original on/off state value
//! is saved to `data_dir()/startup-backup.json`, and only then is the entry
//! changed. Entries in HKCU or a user's Startup folder belong to one Windows
//! account: their backups carry that account's SID and are only restored
//! from that account. "Restore" (and the uninstaller) put exactly the saved
//! value back. `LEANTUNE_DRY_RUN=1` only logs.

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
    /// The account a per-user entry belongs to. `None` for machine-wide
    /// entries (and for backups written before SIDs were recorded, which
    /// count as the current account's).
    #[serde(default)]
    sid: Option<String>,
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

/// Backup key: per-user entries are kept apart per account.
fn backup_key(id: &str, source: Source, sid: Option<&str>) -> String {
    match (source.per_user(), sid) {
        (true, Some(sid)) => format!("{sid}|{id}"),
        _ => id.to_string(),
    }
}

/// Is this backup this account's (or machine-wide)?
fn is_mine(e: &Entry, sid: Option<&str>) -> bool {
    !e.source.per_user() || e.sid.is_none() || e.sid.as_deref() == sid
}

/// The item id a backup key stands for.
fn item_id_of(key: &str) -> &str {
    key.rsplit('|').next().unwrap_or(key)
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
    let sid = leantune_startup::current_user_sid();
    let items = items();
    // Only list this account's backups for entries that still exist.
    let changed = b
        .iter()
        .filter(|(_, e)| is_mine(e, sid.as_deref()))
        .map(|(k, _)| item_id_of(k).to_string())
        .filter(|id| items.iter().any(|i| &i.id == id))
        .collect();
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
    let sid = leantune_startup::current_user_sid();
    let key = backup_key(&item.id, item.source, sid.as_deref());
    // The original goes to disk before the entry changes.
    let mut b = load();
    if !b.contains_key(&key) && !b.contains_key(&item.id) {
        let original = leantune_startup::read_state(&sys, item.source, &item.name).map_err(|e| format!("{e:#}"))?;
        let sid = item.source.per_user().then(|| sid.clone()).flatten();
        b.insert(key, Entry { name: item.name.clone(), source: item.source, original, sid });
        save(&b)?;
    }
    leantune_startup::write_state(&sys, item.source, &item.name, enabled, filetime_now()).map_err(|e| format!("{e:#}"))?;
    log::info!("startup: {} {}", item.name, if enabled { "on" } else { "off" });
    Ok(overview())
}

/// Put every entry this account changed (and every machine-wide one) back.
/// Returns the names restored.
pub fn restore_all() -> Result<Vec<String>, String> {
    let mut b = load();
    let sid = leantune_startup::current_user_sid();
    let mine: Vec<(String, Entry)> = b.iter().filter(|(_, e)| is_mine(e, sid.as_deref())).map(|(k, e)| (k.clone(), e.clone())).collect();
    if dry_run() {
        log::info!("startup (dry run): would restore {} entr(ies)", mine.len());
        return Ok(mine.into_iter().map(|(_, e)| e.name).collect());
    }
    let sys = WindowsSystem::new();
    let mut restored = Vec::new();
    let mut errors = Vec::new();
    for (key, e) in mine {
        match leantune_startup::restore(&sys, e.source, &e.name, e.original.as_ref()) {
            Ok(()) => {
                b.remove(&key);
                restored.push(e.name);
            }
            Err(err) => errors.push(format!("{}: {err:#}", e.name)),
        }
    }
    let others = b.values().filter(|e| !is_mine(e, sid.as_deref())).count();
    if others > 0 {
        log::info!("startup: {others} entr(ies) belong to other Windows accounts; they're restored from those accounts");
    }
    save(&b)?;
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(restored)
}

/// Uninstaller. `false` if something couldn't be put back.
pub fn undo_all() -> bool {
    match restore_all() {
        Ok(_) => true,
        Err(e) => {
            log::warn!("undo-all: startup restore: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(source: Source, sid: Option<&str>) -> Entry {
        Entry { name: "Discord".into(), source, original: None, sid: sid.map(str::to_string) }
    }

    #[test]
    fn per_user_backups_are_kept_per_account() {
        assert_eq!(backup_key("user_run:Discord", Source::UserRun, Some("S-1-5-21-1")), "S-1-5-21-1|user_run:Discord");
        assert_eq!(backup_key("machine_run:X", Source::MachineRun, Some("S-1-5-21-1")), "machine_run:X");
        assert_eq!(item_id_of("S-1-5-21-1|user_run:Discord"), "user_run:Discord");
        assert_eq!(item_id_of("machine_run:X"), "machine_run:X");
        let me = Some("S-1-5-21-1");
        assert!(is_mine(&entry(Source::UserRun, Some("S-1-5-21-1")), me));
        assert!(!is_mine(&entry(Source::UserRun, Some("S-1-5-21-2")), me));
        assert!(is_mine(&entry(Source::MachineRun, None), me));
        // Backups from before SIDs were recorded count as this account's.
        assert!(is_mine(&entry(Source::UserFolder, None), me));
    }
}
