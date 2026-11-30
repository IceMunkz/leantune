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
        let gpus = guarded("gpu list", leantune_gpu::list)
            .unwrap_or_default()
            .into_iter()
            .map(|g| g.name)
            .collect();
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
        if restore_point {
            match leantune_core::create_restore_point("Leantune: before applying tweaks") {
                Ok(()) => restore_point_created = true,
                Err(e) => {
                    restore_warning = Some(format!("No restore point was created: {e:#}"))
                }
            }
        }
        let mut report = st.with_engine(|e| e.apply(&ids))?;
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
        let report = st.with_engine(|e| e.revert(&ids))?;
        // Undone by hand: Autopilot must not put these back.
        crate::autopilot::note_user_revert(app, st, &report.succeeded);
        Ok(report)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn revert_all(app: AppHandle) -> Result<OperationReport, String> {
    blocking(app, |app, st| {
        let report = st.with_engine(|e| e.revert_all())?;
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
    blocking(app, move |_, _| Ok(leantune_cleanup::clean(&ids))).await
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
        Ok(list)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn profiles_delete(app: AppHandle, id: String) -> Result<Vec<GameProfile>, String> {
    blocking(app, move |app, st| {
        let list = st.with_profiles(|p| p.delete(&id))?.map_err(err_string)?;
        profiles_rt::sync_profiles(app, &list);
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
        if autopilot_turned_on {
            crate::autopilot::run_now(app);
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
    blocking(app, move |_, _| leantune_gpu::apply(index, &settings).map_err(err_string)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn gpu_reset(app: AppHandle, index: u32) -> Result<(), String> {
    blocking(app, move |_, _| leantune_gpu::reset(index).map_err(err_string)).await
}
