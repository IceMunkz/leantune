//! New PC setup page: drivers, apps, display refresh rate and the Windows
//! steps to do on a fresh install.
//!
//! Going online: the driver check asks NVIDIA's driver service about an
//! NVIDIA card (only when you press the button), and app installs download
//! through winget. Nothing else here touches the network.
//! `LEANTUNE_DRY_RUN=1` logs installs and display changes instead.

use leantune_setup::{AppDef, Display, DriverItem};
use serde::Serialize;

use crate::autopilot::dry_run;

/// Windows was installed less than this many days ago: show the setup card.
const FRESH_DAYS: u64 = 30;

#[derive(Debug, Clone, Serialize)]
pub struct SetupStatus {
    /// Unix seconds, from the registry's `InstallDate`.
    pub windows_installed: Option<u64>,
    pub fresh: bool,
    pub dry_run: bool,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

pub fn status() -> SetupStatus {
    use leantune_core::system::RegData;
    use leantune_core::SystemOps;
    let sys = leantune_core::WindowsSystem::new();
    let installed = match sys.reg_get(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "InstallDate") {
        Ok(Some(RegData::Dword(t))) if t > 0 => Some(u64::from(t)),
        _ => None,
    };
    SetupStatus {
        fresh: installed.is_some_and(|t| now().saturating_sub(t) < FRESH_DAYS * 86_400),
        windows_installed: installed,
        dry_run: dry_run(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DriversReport {
    pub items: Vec<DriverItem>,
    pub board: String,
    pub bios_version: String,
    pub bios_date: Option<String>,
    pub laptop: bool,
    /// Errors from the online check, if any (the rest of the list is still valid).
    pub online_error: Option<String>,
}

/// The device list and where each driver comes from. With `online`, also
/// asks NVIDIA for the newest driver for NVIDIA cards.
pub fn drivers(online: bool) -> Result<DriversReport, String> {
    let inv = leantune_setup::inventory().map_err(|e| format!("{e:#}"))?;
    let mut items = leantune_setup::sources(&inv);
    let mut online_error = None;
    if online {
        for item in items.iter_mut().filter(|i| i.device.class == "display" && i.source.name == "NVIDIA") {
            match leantune_setup::nvidia_latest(&item.device) {
                Ok(Some(l)) => {
                    item.update_available = leantune_setup::version_cmp(&item.version, &l.version).map(|o| o.is_lt());
                    item.latest = Some(l);
                }
                Ok(None) => {}
                Err(e) => online_error = Some(format!("NVIDIA: {e:#}")),
            }
        }
    }
    let m = &inv.machine;
    let board = if m.laptop || m.board_model.trim().is_empty() {
        format!("{} {}", m.system_maker.trim(), m.system_model.trim())
    } else {
        format!("{} {}", m.board_maker.trim(), m.board_model.trim())
    };
    Ok(DriversReport { items, board: board.trim().to_string(), bios_version: m.bios_version.clone(), bios_date: m.bios_date.clone(), laptop: m.laptop, online_error })
}

#[derive(Debug, Clone, Serialize)]
pub struct AppEntry {
    #[serde(flatten)]
    pub app: AppDef,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppsReport {
    pub winget: bool,
    pub apps: Vec<AppEntry>,
}

pub fn apps() -> Result<AppsReport, String> {
    let defs = leantune_setup::builtin_apps().map_err(|e| format!("{e:#}"))?;
    if !leantune_setup::winget_available() {
        return Ok(AppsReport { winget: false, apps: defs.into_iter().map(|app| AppEntry { app, installed: false }).collect() });
    }
    let installed = leantune_setup::winget_installed().unwrap_or_default();
    Ok(AppsReport {
        winget: true,
        apps: defs.into_iter().map(|app| AppEntry { installed: installed.contains(&app.id.to_lowercase()), app }).collect(),
    })
}

/// Install one app from the list (nothing outside it).
pub fn install(id: &str) -> Result<(), String> {
    let defs = leantune_setup::builtin_apps().map_err(|e| format!("{e:#}"))?;
    let app = defs.iter().find(|a| a.id == id).ok_or("that app isn't on Leantune's list")?;
    if dry_run() {
        log::info!("setup (dry run): would install {}", app.name);
        std::thread::sleep(std::time::Duration::from_millis(800));
        return Ok(());
    }
    log::info!("setup: installing {} ({})", app.name, app.id);
    leantune_setup::winget_install(&app.id).inspect_err(|e| log::warn!("setup: {}: {e}", app.name))
}

pub fn displays() -> Vec<Display> {
    leantune_setup::displays()
}

/// Switch a screen's refresh rate. Returns the rate it had, so the page can
/// switch back if you don't confirm the new one.
pub fn set_refresh(device: &str, hz: u32) -> Result<u32, String> {
    let before = leantune_setup::current_mode(device).ok_or("that screen isn't attached any more")?;
    if dry_run() {
        log::info!("setup (dry run): would set {device} to {hz} Hz");
        return Ok(before);
    }
    leantune_setup::set_refresh(device, hz).map_err(|e| format!("{e:#}"))?;
    log::info!("setup: {device} {before} Hz -> {hz} Hz");
    Ok(before)
}

pub fn open_settings(page: &str) -> Result<(), String> {
    leantune_setup::open_settings(page).map_err(|e| format!("{e:#}"))
}
