//! The Tauri command interface (docs/SPEC.md, "Command interface").
//!
//! Every command is async and does its work on a blocking thread, so the UI
//! never waits on the main thread, and a panic in a crate becomes an error
//! string instead of taking the app down.

use std::collections::BTreeMap;

use leantune_cleanup::{CleanupReport, CleanupTarget};
use leantune_core::{Catalog, GpuSettings, HistoryItem, OperationReport, PlannedChange, TweakStatus};
use leantune_gpu::{GpuInfo, GpuTelemetry};
use leantune_profiles::GameProfile;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::settings::{settings_path, AppSettings};
use crate::state::{err_string, guarded, lock, AppState};
use crate::{autostart, open_url, profiles_rt, sysinfo};

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub os_name: String,
    pub os_build: u32,
    pub cpu: String,
    pub ram_gb: f64,
    pub gpus: Vec<String>,
    pub is_admin: bool,
    pub app_version: String,
}

/// Run `f` on a blocking thread with the app state.
async fn blocking<T, F>(app: AppHandle, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        /// Counts the command as running until it returns or panics.
        struct InFlight<'a>(&'a std::sync::atomic::AtomicUsize);
        impl Drop for InFlight<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let st = app.state::<AppState>();
        st.in_flight.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let _running = InFlight(&st.in_flight);
        f(&app, &st)
    })
    .await
    .map_err(|e| format!("internal error: {e}"))?
}

// ---- system ----------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn system_info(app: AppHandle) -> Result<SystemInfo, String> {
    blocking(app, |app, _| {
        let os_build = leantune_core::os_build();
        // DXGI names only: this runs every time the window opens, often with a
        // game running, so it must not load or query the GPU driver libraries.
        let gpus = guarded("gpu names", leantune_gpu::names).unwrap_or_default();
        Ok(SystemInfo {
            os_name: sysinfo::os_name(os_build),
            os_build,
            cpu: sysinfo::cpu_name(),
            ram_gb: sysinfo::ram_gb(),
            gpus,
            is_admin: leantune_core::is_elevated(),
            app_version: app.package_info().version.to_string(),
        })
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_processes(app: AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |_, _| sysinfo::process_names().map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    blocking(app, move |_, _| open_url::open(&url).map_err(err_string)).await
}

// ---- tweaks ----------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn get_catalog(app: AppHandle) -> Result<Catalog, String> {
    blocking(app, |_, st| {
        if let Some(e) = &st.catalog_error {
            return Err(format!("the tweak catalog failed to load: {e}"));
        }
        st.with_engine(|e| e.catalog().clone())
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_status(app: AppHandle) -> Result<BTreeMap<String, TweakStatus>, String> {
    blocking(app, |_, st| st.with_engine(|e| e.status_all())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn plan_tweaks(app: AppHandle, ids: Vec<String>) -> Result<Vec<PlannedChange>, String> {
    blocking(app, move |_, st| st.with_engine(|e| e.plan(&ids))?.map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn apply_tweaks(
    app: AppHandle,
    ids: Vec<String>,
    restore_point: bool,
) -> Result<OperationReport, String> {
    blocking(app, move |app, st| {
        if ids.is_empty() {
            return Ok(OperationReport::default());
        }
        // Fail fast before a slow restore point if the engine is unavailable.
        st.with_engine(|_| ())?;
        let mut restore_point_created = false;
        let mut restore_warning = None;
        if restore_point && !crate::autopilot::dry_run() {
            match leantune_core::create_restore_point("Leantune: before applying tweaks") {
                Ok(()) => restore_point_created = true,
                Err(e) => {
                    restore_warning = Some(format!("No restore point was created: {e:#}"))
                }
            }
        }
        let mut report = st.apply_tweaks(&ids)?;
        // Applied (or already applied) by hand: Autopilot may look after them again.
        let back: Vec<String> = report.succeeded.iter().chain(&report.skipped).cloned().collect();
        crate::autopilot::note_user_apply(app, st, &back);
        report.restore_point_created |= restore_point_created;
        if let Some(w) = restore_warning {
            report.warnings.insert(0, w);
        }
        Ok(report)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn revert_tweaks(app: AppHandle, ids: Vec<String>) -> Result<OperationReport, String> {
    blocking(app, move |app, st| {
        let report = st.revert_tweaks(&ids)?;
        // Undone by hand: Autopilot must not put these back.
        crate::autopilot::note_user_revert(app, st, &report.succeeded);
        Ok(report)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn revert_all(app: AppHandle) -> Result<OperationReport, String> {
    blocking(app, |app, st| {
        let report = st.revert_all_tweaks()?;
        crate::autopilot::note_user_revert(app, st, &report.succeeded);
        Ok(report)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_history(app: AppHandle) -> Result<Vec<HistoryItem>, String> {
    blocking(app, |_, st| st.with_engine(|e| e.history())).await
}

// ---- cleanup ---------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn cleanup_scan(app: AppHandle) -> Result<Vec<CleanupTarget>, String> {
    blocking(app, |_, _| Ok(leantune_cleanup::scan())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn cleanup_run(app: AppHandle, ids: Vec<String>) -> Result<CleanupReport, String> {
    blocking(app, move |_, _| {
        if crate::autopilot::dry_run() {
            log::info!("cleanup (dry run): would clean {}", ids.join(", "));
            return Ok(CleanupReport { errors: vec![crate::state::DRY_RUN_NOTE.to_string()], ..Default::default() });
        }
        Ok(leantune_cleanup::clean(&ids))
    })
    .await
}

// ---- game profiles ---------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn profiles_list(app: AppHandle) -> Result<Vec<GameProfile>, String> {
    blocking(app, |_, st| st.with_profiles(|p| p.list())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn profiles_save(app: AppHandle, profile: GameProfile) -> Result<Vec<GameProfile>, String> {
    blocking(app, move |app, st| {
        let mut profile = profile;
        profile.name = profile.name.trim().to_string();
        if profile.name.is_empty() {
            return Err("a profile needs a name".to_string());
        }
        profile.executables = profile
            .executables
            .iter()
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty())
            .collect();
        if profile.id.trim().is_empty() {
            profile.id = new_profile_id();
        }
        let list = st.with_profiles(|p| p.save(profile))?.map_err(err_string)?;
        profiles_rt::sync_profiles(app, &list);
        if st.settings().network.game_qos {
            if let Err(e) = crate::network_rt::sync_qos(st) {
                log::warn!("game QoS: {e}");
            }
        }
        Ok(list)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn profiles_delete(app: AppHandle, id: String) -> Result<Vec<GameProfile>, String> {
    blocking(app, move |app, st| {
        let list = st.with_profiles(|p| p.delete(&id))?.map_err(err_string)?;
        profiles_rt::sync_profiles(app, &list);
        if st.settings().network.game_qos {
            if let Err(e) = crate::network_rt::sync_qos(st) {
                log::warn!("game QoS: {e}");
            }
        }
        Ok(list)
    })
    .await
}

fn new_profile_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    format!("profile-{millis:x}")
}

// ---- autopilot -------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn autopilot_status(app: AppHandle) -> Result<crate::autopilot::AutopilotStatus, String> {
    blocking(app, |_, st| Ok(crate::autopilot::status(st))).await
}

/// Start a full pass (tweaks and cleanup) now; progress arrives as
/// `autopilot-updated` events.
#[tauri::command(rename_all = "snake_case")]
pub async fn autopilot_run_now(app: AppHandle) -> Result<(), String> {
    blocking(app, |app, st| {
        if !st.settings().autopilot {
            return Err("Autopilot is off".to_string());
        }
        crate::autopilot::run_now(app);
        Ok(())
    })
    .await
}

/// Undo every tweak Autopilot applied and turn Autopilot off (so it doesn't
/// redo them); with `remove_startup`, also stop starting with Windows.
#[tauri::command(rename_all = "snake_case")]
pub async fn autopilot_undo(app: AppHandle, remove_startup: bool) -> Result<OperationReport, String> {
    blocking(app, move |app, st| crate::autopilot::undo(app, st, remove_startup)).await
}

// ---- memory ----------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn memory_status(app: AppHandle) -> Result<crate::memory_rt::MemoryStatus, String> {
    blocking(app, |_, st| Ok(crate::memory_rt::status(st))).await
}

/// Empty the standby list now, ignoring the limits and exclusions.
#[tauri::command(rename_all = "snake_case")]
pub async fn memory_purge_now(app: AppHandle) -> Result<crate::memory_rt::PurgeResult, String> {
    blocking(app, |_, st| crate::memory_rt::purge_now(st)).await
}

#[derive(Debug, Clone, Serialize)]
pub struct SleepCheck {
    pub sleep: Option<leantune_memory::SleepMeasurement>,
    pub timer: Option<leantune_memory::TimerResolution>,
}

/// Time 100 calls to `Sleep(1)` (takes about 0.1 to 1.6 s).
#[tauri::command(rename_all = "snake_case")]
pub async fn memory_measure_sleep(app: AppHandle) -> Result<SleepCheck, String> {
    blocking(app, |_, _| {
        Ok(SleepCheck {
            sleep: leantune_memory::measure_sleep(100),
            timer: leantune_memory::timer_resolution().ok(),
        })
    })
    .await
}

/// Run the memory cleaner now with the configured areas.
#[tauri::command(rename_all = "snake_case")]
pub async fn memory_clean_now(app: AppHandle) -> Result<leantune_memory::CleanReport, String> {
    blocking(app, |_, st| crate::memory_rt::clean_now(st)).await
}

// ---- MSI mode --------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn msi_list(app: AppHandle) -> Result<crate::msi_rt::MsiOverview, String> {
    blocking(app, |_, _| Ok(crate::msi_rt::overview())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn msi_set(
    app: AppHandle,
    instance_id: String,
    msi: Option<bool>,
    priority: Option<leantune_msi::Priority>,
) -> Result<crate::msi_rt::MsiOverview, String> {
    blocking(app, move |_, _| crate::msi_rt::set(&instance_id, msi, priority)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn msi_restore(app: AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |_, _| crate::msi_rt::restore_all()).await
}

// ---- startup apps --------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn startup_list(app: AppHandle) -> Result<crate::startup_rt::StartupOverview, String> {
    blocking(app, |_, _| Ok(crate::startup_rt::overview())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn startup_set(app: AppHandle, id: String, enabled: bool) -> Result<crate::startup_rt::StartupOverview, String> {
    blocking(app, move |_, _| crate::startup_rt::set(&id, enabled)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn startup_restore(app: AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |_, _| crate::startup_rt::restore_all()).await
}

// ---- new PC setup ----------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn setup_status(app: AppHandle) -> Result<crate::setup_rt::SetupStatus, String> {
    blocking(app, |_, _| Ok(crate::setup_rt::status())).await
}

/// Drivers and where they come from; `online` also asks NVIDIA for the newest.
#[tauri::command(rename_all = "snake_case")]
pub async fn setup_drivers(app: AppHandle, online: bool) -> Result<crate::setup_rt::DriversReport, String> {
    blocking(app, move |_, _| crate::setup_rt::drivers(online)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn setup_apps(app: AppHandle) -> Result<crate::setup_rt::AppsReport, String> {
    blocking(app, |_, _| crate::setup_rt::apps()).await
}

/// Install one app from the list with winget (can take minutes).
#[tauri::command(rename_all = "snake_case")]
pub async fn setup_install(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |_, _| crate::setup_rt::install(&id)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn setup_displays(app: AppHandle) -> Result<Vec<leantune_setup::Display>, String> {
    blocking(app, |_, _| Ok(crate::setup_rt::displays())).await
}

/// Returns the refresh rate the screen had before.
#[tauri::command(rename_all = "snake_case")]
pub async fn setup_set_refresh(app: AppHandle, device: String, hz: u32) -> Result<u32, String> {
    blocking(app, move |_, _| crate::setup_rt::set_refresh(&device, hz)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn setup_open(app: AppHandle, page: String) -> Result<(), String> {
    blocking(app, move |_, _| crate::setup_rt::open_settings(&page)).await
}

// ---- PC health -------------------------------------------------------------

/// Drive health and space, pending restart, uptime, driver age (about 2 s).
#[tauri::command(rename_all = "snake_case")]
pub async fn health_check(app: AppHandle) -> Result<crate::health::HealthReport, String> {
    blocking(app, |_, _| crate::health::check()).await
}

// ---- game settings -------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn games_list(app: AppHandle) -> Result<crate::games_rt::GamesOverview, String> {
    blocking(app, |_, _| crate::games_rt::overview()).await
}

/// Set the picked settings (by key) of one game to their "Highest FPS" values.
#[tauri::command(rename_all = "snake_case")]
pub async fn games_apply(app: AppHandle, id: String, keys: Vec<String>) -> Result<crate::games_rt::GamesOverview, String> {
    blocking(app, move |_, _| crate::games_rt::apply(&id, keys)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn games_restore(app: AppHandle, id: String) -> Result<crate::games_rt::GamesOverview, String> {
    blocking(app, move |_, _| crate::games_rt::restore(&id)).await
}

// ---- FPS check -------------------------------------------------------------

/// Programs drawing frames right now (takes about 2 s).
#[tauri::command(rename_all = "snake_case")]
pub async fn fps_apps(app: AppHandle) -> Result<Vec<leantune_frames::Drawing>, String> {
    blocking(app, |_, _| crate::frames_rt::apps()).await
}

/// Wait `delay` s, then measure `pid` for `seconds`. Returns the saved run.
#[tauri::command(rename_all = "snake_case")]
pub async fn fps_measure(
    app: AppHandle,
    pid: u32,
    process: String,
    seconds: u64,
    delay: u64,
    label: String,
) -> Result<crate::frames_rt::FpsRun, String> {
    blocking(app, move |_, st| crate::frames_rt::measure(st, pid, process, seconds, delay, label)).await
}

/// Not through `blocking`: it must not wait behind anything.
#[tauri::command(rename_all = "snake_case")]
pub fn fps_cancel() {
    crate::frames_rt::cancel();
}

/// A measurement is running (e.g. started before the window was reopened).
#[tauri::command(rename_all = "snake_case")]
pub fn fps_busy() -> bool {
    crate::frames_rt::busy()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fps_runs(app: AppHandle) -> Result<Vec<crate::frames_rt::FpsRun>, String> {
    blocking(app, |_, _| Ok(crate::frames_rt::runs())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fps_delete(app: AppHandle, id: String) -> Result<Vec<crate::frames_rt::FpsRun>, String> {
    blocking(app, move |_, _| crate::frames_rt::delete(&id)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fps_rename(app: AppHandle, id: String, label: String) -> Result<Vec<crate::frames_rt::FpsRun>, String> {
    blocking(app, move |_, _| crate::frames_rt::rename(&id, &label)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fps_compare(app: AppHandle, a: String, b: String) -> Result<leantune_frames::Comparison, String> {
    blocking(app, move |_, _| crate::frames_rt::compare(&a, &b)).await
}

// ---- boost -----------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn boost_scan(app: AppHandle) -> Result<crate::boost_rt::BoostScan, String> {
    blocking(app, |_, st| Ok(crate::boost_rt::scan(st))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn boost_status(app: AppHandle) -> Result<crate::boost_rt::BoostStatus, String> {
    blocking(app, |_, st| Ok(crate::boost_rt::status(st))).await
}

/// Turn Boost on by hand. It stays on until `boost_stop`.
#[tauri::command(rename_all = "snake_case")]
pub async fn boost_start(app: AppHandle) -> Result<crate::boost_rt::BoostStatus, String> {
    blocking(app, |app, st| Ok(crate::boost_rt::start(Some(app), st, crate::boost_rt::MANUAL))).await
}

/// End the manual Boost. If a running game's profile also holds it, it stays
/// on until that game exits (`ended` is false).
#[tauri::command(rename_all = "snake_case")]
pub async fn boost_stop(app: AppHandle) -> Result<crate::boost_rt::RestoreReport, String> {
    blocking(app, |app, st| Ok(crate::boost_rt::end(Some(app), st, crate::boost_rt::MANUAL))).await
}

// ---- network ---------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn net_overview(app: AppHandle) -> Result<crate::network_rt::NetOverview, String> {
    blocking(app, |_, _| Ok(crate::network_rt::overview())).await
}

/// Ping the router, the DNS server and two internet hosts (about 3 s).
#[tauri::command(rename_all = "snake_case")]
pub async fn net_ping_test(app: AppHandle) -> Result<Vec<leantune_network::PingStats>, String> {
    blocking(app, |_, _| {
        let adapters = leantune_network::adapters().map_err(err_string)?;
        let mut targets: Vec<(String, std::net::Ipv4Addr)> = Vec::new();
        let first = |f: fn(&leantune_network::Adapter) -> &Vec<String>| {
            adapters.iter().flat_map(|a| f(a).iter()).find_map(|s| s.parse::<std::net::Ipv4Addr>().ok())
        };
        if let Some(gw) = first(|a| &a.gateways) {
            targets.push((format!("Your router ({gw})"), gw));
        }
        if let Some(dns) = first(|a| &a.dns_servers) {
            if !targets.iter().any(|(_, ip)| *ip == dns) {
                targets.push((format!("Your DNS server ({dns})"), dns));
            }
        }
        for (name, ip) in leantune_network::INTERNET_HOSTS {
            targets.push((name.to_string(), *ip));
        }
        Ok(leantune_network::ping_many(&targets, 30, std::time::Duration::from_millis(100)))
    })
    .await
}

/// About 22 s; downloads and uploads test data from speed.cloudflare.com.
#[tauri::command(rename_all = "snake_case")]
pub async fn net_bufferbloat(app: AppHandle) -> Result<leantune_network::BloatResult, String> {
    blocking(app, |_, _| leantune_network::bufferbloat().map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn net_dns_benchmark(app: AppHandle) -> Result<Vec<leantune_network::DnsResult>, String> {
    blocking(app, |_, _| {
        let current: Vec<String> = leantune_network::adapters()
            .map_err(err_string)?
            .into_iter()
            .flat_map(|a| a.dns_servers)
            .collect();
        Ok(leantune_network::dns_benchmark(&current))
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn net_dns_apply(app: AppHandle, provider: String) -> Result<Vec<String>, String> {
    blocking(app, move |_, _| crate::network_rt::apply_dns(&provider)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn net_dns_restore(app: AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |_, _| crate::network_rt::restore_dns()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn net_flush_dns(app: AppHandle) -> Result<(), String> {
    blocking(app, |_, _| leantune_network::flush_dns().map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn net_filters(app: AppHandle) -> Result<crate::network_rt::FiltersOverview, String> {
    blocking(app, |_, _| Ok(crate::network_rt::filters())).await
}

/// Turn off third-party filter bindings on one adapter (backed up first).
#[tauri::command(rename_all = "snake_case")]
pub async fn net_filter_off(app: AppHandle, adapter: String, component_ids: Vec<String>) -> Result<Vec<String>, String> {
    blocking(app, move |_, _| crate::network_rt::unbind(&adapter, &component_ids)).await
}

/// Turn filters Leantune turned off back on (both None = all of them).
#[tauri::command(rename_all = "snake_case")]
pub async fn net_filter_on(
    app: AppHandle,
    adapter: Option<String>,
    component_id: Option<String>,
) -> Result<Vec<String>, String> {
    blocking(app, move |_, _| crate::network_rt::rebind(adapter.as_deref(), component_id.as_deref())).await
}

// ---- health check ----------------------------------------------------------

/// Read-only scan for stutter and performance problems (about 3 s).
#[tauri::command(rename_all = "snake_case")]
pub async fn health_scan(app: AppHandle) -> Result<crate::health_rt::HealthReport, String> {
    blocking(app, |_, st| Ok(crate::health_rt::scan(st))).await
}

// ---- sleep mode ------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn sleep_status(app: AppHandle) -> Result<crate::sleep_rt::SleepStatus, String> {
    blocking(app, |_, st| Ok(crate::sleep_rt::status(st))).await
}

/// Turn Sleep mode on by hand. It stays on until `sleep_stop` (or a game starts).
#[tauri::command(rename_all = "snake_case")]
pub async fn sleep_start(app: AppHandle) -> Result<crate::sleep_rt::SleepStatus, String> {
    blocking(app, crate::sleep_rt::start_manual).await
}

/// Turn Sleep mode off and put everything back. Returns what couldn't be.
#[tauri::command(rename_all = "snake_case")]
pub async fn sleep_stop(app: AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |app, st| Ok(crate::sleep_rt::stop_manual(app, st))).await
}

// ---- settings --------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    blocking(app, |_, st| Ok(st.settings())).await
}

/// Applies each changed setting's side effect (scheduled task, watcher), then
/// saves whatever actually took effect. On a partial failure the saved state
/// is still consistent and the error is returned (the UI should re-read).
#[tauri::command(rename_all = "snake_case")]
pub async fn set_settings(app: AppHandle, settings: AppSettings) -> Result<AppSettings, String> {
    blocking(app, move |app, st| {
        let old = st.settings();
        let mut effective = old.clone();
        let mut errors = Vec::new();

        effective.restore_point_before_apply = settings.restore_point_before_apply;
        let autopilot_turned_on = settings.autopilot && !old.autopilot;
        effective.autopilot = settings.autopilot;
        effective.memory = settings.memory.sanitized();
        effective.boost = settings.boost.sanitized();
        let strength_changed = settings.sleep.strength != old.sleep.strength;
        effective.sleep = settings.sleep.clone().sanitized();
        let qos_changed = settings.network.game_qos != old.network.game_qos;
        effective.network = settings.network.clone();
        effective.simple_level = settings.simple_level;
        effective.experimental = settings.experimental;
        if old.experimental && !settings.experimental && crate::autopilot::dry_run() {
            log::info!("gpu (dry run): would reset overclocked GPUs to stock");
        } else if old.experimental && !settings.experimental {
            // Experimental features off: no overclock stays behind.
            for g in leantune_gpu::list().into_iter().filter(|g| g.oc_supported) {
                let stock = leantune_gpu::current(g.index).is_ok_and(|c| {
                    c.core_offset_mhz == 0 && c.mem_offset_mhz == 0 && c.power_limit_pct.is_none_or(|p| p == 100)
                });
                if !stock {
                    if let Err(e) = leantune_gpu::reset(g.index) {
                        errors.push(format!("Resetting {}: {e:#}", g.name));
                    }
                }
            }
        }

        if settings.always_on_top != old.always_on_top {
            effective.always_on_top = settings.always_on_top;
            if let Some(w) = app.get_webview_window(crate::lifecycle::MAIN_WINDOW) {
                if let Err(e) = w.set_always_on_top(settings.always_on_top) {
                    errors.push(format!("Always on top: {e}"));
                }
            }
        }

        if settings.start_with_windows != old.start_with_windows {
            match autostart::set_enabled(settings.start_with_windows) {
                Ok(()) => effective.start_with_windows = settings.start_with_windows,
                Err(e) => errors.push(format!("Start with Windows: {e:#}")),
            }
        }

        if settings.background_enabled != old.background_enabled {
            if settings.background_enabled {
                match profiles_rt::start_watcher(app) {
                    Ok(()) => effective.background_enabled = true,
                    Err(e) => errors.push(format!("Background mode: {e}")),
                }
            } else {
                profiles_rt::stop_watcher(app);
                effective.background_enabled = false;
            }
        }

        if let Err(e) = effective.save(&settings_path()) {
            errors.push(format!("could not save settings: {e:#}"));
        }
        *lock(&st.settings) = effective.clone();
        if effective.memory != old.memory {
            crate::memory_rt::notify(st);
        }
        if qos_changed {
            if let Err(e) = crate::network_rt::sync_qos(st) {
                errors.push(format!("Game QoS: {e}"));
            }
        }
        if autopilot_turned_on {
            crate::autopilot::run_now(app);
        }
        if strength_changed {
            crate::sleep_rt::reapply(app, st);
        }

        if errors.is_empty() {
            Ok(effective)
        } else {
            Err(errors.join("; "))
        }
    })
    .await
}

// ---- gpu -------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn gpu_list(app: AppHandle) -> Result<Vec<GpuInfo>, String> {
    blocking(app, |_, _| Ok(leantune_gpu::list())).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn gpu_telemetry(app: AppHandle, index: u32) -> Result<GpuTelemetry, String> {
    blocking(app, move |_, _| leantune_gpu::telemetry(index).map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn gpu_current(app: AppHandle, index: u32) -> Result<GpuSettings, String> {
    blocking(app, move |_, _| leantune_gpu::current(index).map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn gpu_apply(app: AppHandle, index: u32, settings: GpuSettings) -> Result<(), String> {
    blocking(app, move |_, st| {
        if !st.settings().experimental {
            return Err("GPU overclocking is experimental: turn on experimental features in Settings first".into());
        }
        if crate::autopilot::dry_run() {
            log::info!("gpu (dry run): would apply {settings:?} to GPU {index}");
            return Ok(());
        }
        leantune_gpu::apply(index, &settings).map_err(err_string)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn gpu_reset(app: AppHandle, index: u32) -> Result<(), String> {
    blocking(app, move |_, _| {
        if crate::autopilot::dry_run() {
            log::info!("gpu (dry run): would reset GPU {index}");
            return Ok(());
        }
        leantune_gpu::reset(index).map_err(err_string)
    })
    .await
}
