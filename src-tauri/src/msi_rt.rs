//! MSI mode page: per-device MSI and interrupt priority, with a backup.
//!
//! Before a device is changed the first time, its original values are saved
//! to `data_dir()/msi-backup.json`. "Restore all" (and the uninstaller) put
//! them back. Changes apply after a restart. `LEANTUNE_DRY_RUN=1` only logs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use leantune_core::WindowsSystem;
use leantune_msi::{MsiDevice, Original, Priority};
use serde::{Deserialize, Serialize};

use crate::autopilot::dry_run;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Entry {
    name: String,
    original: Original,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Backup {
    #[serde(default)]
    devices: BTreeMap<String, Entry>,
    /// Unix time of the last change, to tell whether a restart is pending.
    #[serde(default)]
    changed_at: u64,
}

fn path() -> PathBuf {
    leantune_core::data_dir().join("msi-backup.json")
}

fn load() -> Backup {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(b: &Backup) -> Result<(), String> {
    // Keep an empty file while a restart is still pending, so the page says so.
    if b.devices.is_empty() && b.changed_at <= boot_time() {
        let _ = std::fs::remove_file(path());
        return Ok(());
    }
    let json = serde_json::to_vec_pretty(b).map_err(|e| e.to_string())?;
    crate::settings::write_atomic(&path(), &json).map_err(|e| format!("{e:#}"))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn boot_time() -> u64 {
    // SAFETY: trivial.
    let up = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    now().saturating_sub(up)
}

#[derive(Debug, Clone, Serialize)]
pub struct MsiOverview {
    pub devices: Vec<MsiDevice>,
    /// Instance ids Leantune changed (and can restore).
    pub changed: Vec<String>,
    /// A change was made since Windows last started.
    pub restart_needed: bool,
    pub dry_run: bool,
}

fn devices() -> Vec<MsiDevice> {
    leantune_msi::list(&WindowsSystem::new(), &leantune_msi::allocated_irqs)
}

pub fn overview() -> MsiOverview {
    let b = load();
    MsiOverview {
        devices: devices(),
        changed: b.devices.keys().cloned().collect(),
        restart_needed: b.changed_at > boot_time(),
        dry_run: dry_run(),
    }
}

/// Change one device. `msi`/`priority` `None` = leave as is.
pub fn set(instance_id: &str, msi: Option<bool>, priority: Option<Priority>) -> Result<MsiOverview, String> {
    let device = devices()
        .into_iter()
        .find(|d| d.instance_id.eq_ignore_ascii_case(instance_id))
        .ok_or("that device isn't present any more")?;
    if dry_run() {
        log::info!("msi (dry run): would set {} msi={msi:?} priority={priority:?}", device.name);
        return Ok(overview());
    }
    let sys = WindowsSystem::new();
    let original = leantune_msi::apply(&sys, &device, msi, priority).map_err(|e| format!("{e:#}"))?;
    let mut b = load();
    match b.devices.get_mut(&device.instance_id) {
        Some(e) => e.original.merge_later(original),
        None => {
            b.devices.insert(device.instance_id.clone(), Entry { name: device.name.clone(), original });
        }
    }
    b.changed_at = now();
    save(&b)?;
    log::info!("msi: {} msi={msi:?} priority={priority:?} (restart to apply)", device.name);
    Ok(overview())
}

/// Put every changed device back. Returns the names restored.
pub fn restore_all() -> Result<Vec<String>, String> {
    let mut b = load();
    if dry_run() {
        log::info!("msi (dry run): would restore {} device(s)", b.devices.len());
        return Ok(b.devices.values().map(|e| e.name.clone()).collect());
    }
    let sys = WindowsSystem::new();
    let mut restored = Vec::new();
    let mut errors = Vec::new();
    for (id, e) in b.devices.clone() {
        match leantune_msi::restore(&sys, &id, &e.original) {
            Ok(()) => {
                b.devices.remove(&id);
                restored.push(e.name);
            }
            Err(err) => errors.push(format!("{}: {err:#}", e.name)),
        }
    }
    if !restored.is_empty() {
        b.changed_at = now();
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
        log::warn!("undo-all: MSI restore: {e}");
    }
}
