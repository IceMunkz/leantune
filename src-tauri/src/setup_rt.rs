//! New PC setup page: drivers, apps, display refresh rate and the Windows
//! steps to do on a fresh install.
//!
//! Going online: the driver check asks NVIDIA's driver service (sending only
//! the card's PCI device id), reads AMD's driver pages and searches Windows
//! Update; app installs download through winget. Nothing else here touches
//! the network.
//! `LEANTUNE_DRY_RUN=1` logs installs and display changes instead.

use leantune_setup::{AppDef, Display, DriverItem, WuDriver};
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
    /// Drivers Windows Update offers for hardware not in the list above.
    pub other_updates: Vec<WuDriver>,
    /// The newest-version check ran.
    pub checked: bool,
    /// Parts of the check that failed (the rest of the list is still valid).
    pub errors: Vec<String>,
}

/// Where a device's newest version can be looked up.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Nvidia,
    AmdGraphics,
    AmdChipset,
    /// The maker doesn't let other apps read its newest version.
    None,
}

fn check_for(i: &DriverItem) -> Check {
    match (i.device.class.as_str(), i.source.name.as_str()) {
        ("display", "NVIDIA") => Check::Nvidia,
        ("display", "AMD") => Check::AmdGraphics,
        ("chipset", "AMD") => Check::AmdChipset,
        _ => Check::None,
    }
}

/// Compare an installed version with the newest one. A device on Windows'
/// stand-in driver always needs the maker's driver.
fn mark(item: &mut DriverItem, installed: Option<&str>, latest: leantune_setup::Latest, with: &str) {
    item.update_available = if item.generic {
        Some(true)
    } else {
        installed.and_then(|v| leantune_setup::version_cmp(v, &latest.version)).map(|o| o.is_lt())
    };
    if item.update_available.is_none() && !item.generic {
        item.check_note = Some(format!("{with}'s newest is {}; compare it with the version above.", latest.version));
    }
    item.latest = Some(latest);
    item.checked_with = Some(with.to_string());
}

/// The device list and where each driver comes from. With `online`, also
/// looks up the newest drivers: NVIDIA's driver service for NVIDIA cards,
/// AMD's driver pages for Radeon graphics and the AMD chipset, and Windows
/// Update for every device (it offers drivers matched to the exact
/// hardware). The lookups run at the same time.
pub fn drivers(online: bool) -> Result<DriversReport, String> {
    let inv = leantune_setup::inventory().map_err(|e| format!("{e:#}"))?;
    let mut items = leantune_setup::sources(&inv);
    let mut errors = Vec::new();
    let mut other_updates = Vec::new();
    if online {
        let m = &inv.machine;
        let wants = |c: Check| items.iter().any(|i| check_for(i) == c);
        let nvidia: Vec<(usize, leantune_setup::Device)> =
            items.iter().enumerate().filter(|(_, i)| check_for(i) == Check::Nvidia).map(|(n, i)| (n, i.device.clone())).collect();
        let (nv, amd_gfx, amd_chip, wu) = std::thread::scope(|sc| {
            let nv = sc.spawn(|| nvidia.iter().map(|(n, d)| (*n, leantune_setup::nvidia_latest(d, m.laptop))).collect::<Vec<_>>());
            let ag = sc.spawn(|| wants(Check::AmdGraphics).then(leantune_setup::amd_graphics_latest));
            let ac = sc.spawn(|| wants(Check::AmdChipset).then(|| leantune_setup::amd_chipset_latest(&m.board_model)));
            let wu = sc.spawn(leantune_setup::windows_update_drivers);
            let join = |e: Box<dyn std::any::Any + Send>| format!("lookup crashed: {e:?}");
            (
                nv.join().unwrap_or_default(),
                ag.join().map_err(join),
                ac.join().map_err(join),
                wu.join().map_err(join),
            )
        });
        for (n, r) in nv {
            match r {
                Ok(Some(l)) => {
                    let v = items[n].version.clone();
                    mark(&mut items[n], Some(&v), l, "NVIDIA");
                }
                Ok(None) => items[n].check_note = Some("NVIDIA's driver service doesn't list this card.".into()),
                Err(e) => errors.push(format!("NVIDIA: {e:#}")),
            }
        }
        match amd_gfx {
            Ok(Some(Ok(Some(l)))) => {
                for i in items.iter_mut().filter(|i| check_for(i) == Check::AmdGraphics) {
                    let v = i.device.vendor_version.clone();
                    mark(i, v.as_deref(), l.clone(), "AMD");
                }
            }
            Ok(Some(Ok(None))) => errors.push("AMD: its driver page didn't show a version".into()),
            Ok(Some(Err(e))) => errors.push(format!("AMD: {e:#}")),
            Ok(None) => {}
            Err(e) => errors.push(format!("AMD: {e}")),
        }
        match amd_chip {
            Ok(Some(Ok(Some(l)))) => {
                for i in items.iter_mut().filter(|i| check_for(i) == Check::AmdChipset) {
                    let v = (!i.version.is_empty()).then(|| i.version.clone());
                    mark(i, v.as_deref(), l.clone(), "AMD");
                }
            }
            Ok(Some(Ok(None))) => {
                for i in items.iter_mut().filter(|i| check_for(i) == Check::AmdChipset) {
                    i.check_note = Some("Leantune couldn't tell this board's chipset from its model name; pick it on AMD's page.".into());
                }
            }
            Ok(Some(Err(e))) => errors.push(format!("AMD chipset: {e:#}")),
            Ok(None) => {}
            Err(e) => errors.push(format!("AMD chipset: {e}")),
        }
        match wu {
            Ok(Ok(list)) => other_updates = leantune_setup::apply_windows_update(&mut items, list),
            Ok(Err(e)) => errors.push(format!("Windows Update: {e:#}")),
            Err(e) => errors.push(format!("Windows Update: {e}")),
        }
        // Where no maker can be asked, say so instead of implying "up to date".
        for i in items.iter_mut().filter(|i| check_for(i) == Check::None && i.latest.is_none()) {
            if i.windows_update.is_none() && i.check_note.is_none() {
                i.check_note = Some(if i.source.name.starts_with("Intel") {
                    "Intel doesn't let other apps read its newest versions: run Intel's assistant, which checks every Intel driver.".into()
                } else {
                    format!("Windows Update has no newer driver for it. {} doesn't let other apps read its newest version, so compare on its page.", i.source.name)
                });
            }
            i.checked_with = Some("Windows Update".into());
        }
    }
    let m = &inv.machine;
    let board = if m.laptop || m.board_model.trim().is_empty() {
        format!("{} {}", m.system_maker.trim(), m.system_model.trim())
    } else {
        format!("{} {}", m.board_maker.trim(), m.board_model.trim())
    };
    Ok(DriversReport {
        items,
        board: board.trim().to_string(),
        bios_version: m.bios_version.clone(),
        bios_date: m.bios_date.clone(),
        laptop: m.laptop,
        other_updates,
        checked: online,
        errors,
    })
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
