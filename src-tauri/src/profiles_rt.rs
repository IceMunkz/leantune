//! Game-profile runtime: the process watcher (only while background mode is
//! on) and what happens when a profile's game starts or exits.
//!
//! Watcher callbacks only push events into a channel; a single worker thread
//! handles them in order (it sleeps on the channel, so it costs nothing idle).
//! That keeps slow work (applying tweaks, GPU calls) off the watcher thread
//! and avoids re-entering the watcher from its own callback.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

use leantune_core::GpuSettings;
use leantune_profiles::{GameProfile, ProfileEvent, ProfileWatcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{guarded, lock, ActiveProfile, AppState};

#[derive(Debug, Clone, Serialize)]
struct ProfileActivated {
    profile_id: String,
    name: String,
}

#[derive(Debug, Clone, Serialize)]
struct ProfileDeactivated {
    profile_id: String,
}

pub fn start_worker(app: AppHandle, rx: Receiver<ProfileEvent>) {
    let spawned = std::thread::Builder::new()
        .name("profile-events".into())
        .spawn(move || {
            for event in rx {
                guarded("profile event", || handle_event(&app, event));
            }
        });
    if let Err(e) = spawned {
        log::error!("could not start the profile event thread: {e}");
    }
}

/// Start the watcher if it isn't running.
pub fn start_watcher(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut slot = lock(&st.watcher);
    if slot.is_some() {
        return Ok(());
    }
    let profiles = st.with_profiles(|p| p.list())?;
    let tx = st.events_tx.clone();
    let watcher = ProfileWatcher::start(
        profiles,
        Box::new(move |event| {
            let _ = tx.send(event);
        }),
    )
    .map_err(|e| format!("could not start the game-profile watcher: {e:#}"))?;
    *slot = Some(watcher);
    log::info!("game-profile watcher started");
    Ok(())
}

/// Stop the watcher and undo every active profile (no exit event would
/// arrive for them any more).
pub fn stop_watcher(app: &AppHandle) {
    let st = app.state::<AppState>();
    let watcher = lock(&st.watcher).take();
    if let Some(w) = watcher {
        guarded("stop watcher", || w.stop());
        log::info!("game-profile watcher stopped");
    }
    let mut active = lock(&st.active);
    let ids: Vec<String> = active.keys().cloned().collect();
    for id in ids {
        if let Some(a) = active.remove(&id) {
            deactivate(&st, &id, a);
            emit_deactivated(app, &id);
        }
    }
}

/// After profiles were saved/deleted: update the watcher and undo active
/// profiles that were deleted or disabled.
pub fn sync_profiles(app: &AppHandle, profiles: &[GameProfile]) {
    let st = app.state::<AppState>();
    if let Some(w) = lock(&st.watcher).as_ref() {
        let list = profiles.to_vec();
        guarded("watcher set_profiles", || w.set_profiles(list));
    }
    let enabled: HashSet<&str> = profiles
        .iter()
        .filter(|p| p.enabled)
        .map(|p| p.id.as_str())
        .collect();
    let mut active = lock(&st.active);
    let gone: Vec<String> = active
        .keys()
        .filter(|id| !enabled.contains(id.as_str()))
        .cloned()
        .collect();
    for id in gone {
        if let Some(a) = active.remove(&id) {
            deactivate(&st, &id, a);
            emit_deactivated(app, &id);
        }
    }
}

/// Shutdown: undo every active profile (no events emitted).
pub fn deactivate_all(st: &AppState) {
    let mut active = lock(&st.active);
    for (id, a) in active.drain() {
        deactivate(st, &id, a);
    }
}

fn handle_event(app: &AppHandle, event: ProfileEvent) {
    let st = app.state::<AppState>();
    // Holding `active` for the whole event serialises this with shutdown and
    // with sync/stop; check `shut_down` only once we hold it.
    let mut active = lock(&st.active);
    if st.shut_down.load(Ordering::SeqCst) {
        return;
    }
    match event {
        ProfileEvent::Started { profile_id, pid } => {
            if active.contains_key(&profile_id) {
                return;
            }
            let profile = match st.with_profiles(|p| p.list()) {
                Ok(list) => list.into_iter().find(|p| p.id == profile_id),
                Err(e) => {
                    log::error!("{e}");
                    None
                }
            };
            let Some(profile) = profile.filter(|p| p.enabled) else {
                return;
            };
            let a = activate(app, &st, &profile, pid);
            active.insert(profile_id.clone(), a);
            drop(active);
            let _ = app.emit(
                "profile-activated",
                ProfileActivated {
                    profile_id,
                    name: profile.name,
                },
            );
        }
        ProfileEvent::Exited { profile_id } => {
            if let Some(a) = active.remove(&profile_id) {
                deactivate(&st, &profile_id, a);
                drop(active);
                emit_deactivated(app, &profile_id);
            }
        }
    }
}

fn emit_deactivated(app: &AppHandle, profile_id: &str) {
    let _ = app.emit(
        "profile-deactivated",
        ProfileDeactivated {
            profile_id: profile_id.to_string(),
        },
    );
}

fn activate(app: &AppHandle, st: &AppState, profile: &GameProfile, pid: u32) -> ActiveProfile {
    log::info!("profile '{}' started (pid {pid})", profile.name);

    let mut changed_ids = Vec::new();
    if !profile.tweak_ids.is_empty() {
        match st.apply_tweaks(&profile.tweak_ids) {
            Ok(report) => {
                for f in &report.failed {
                    log::warn!("profile '{}': {} failed: {}", profile.name, f.id, f.error);
                }
                changed_ids = report.succeeded;
            }
            Err(e) => log::error!("profile '{}': {e}", profile.name),
        }
    }

    if let Some(priority) = profile.priority.filter(|p| {
        let dry = crate::autopilot::dry_run();
        if dry {
            log::info!("profile '{}' (dry run): would set priority {p:?}", profile.name);
        }
        !dry
    }) {
        if let Err(e) = leantune_profiles::set_process_priority(pid, priority) {
            log::warn!("profile '{}': could not set priority: {e:#}", profile.name);
        }
    }

    let mut gpu_restore = None;
    if profile.gpu.is_some() && !st.settings().experimental {
        log::info!(
            "profile '{}': GPU overclocking is experimental and turned off in Settings; GPU settings skipped",
            profile.name
        );
    } else if profile.gpu.is_some() && crate::autopilot::dry_run() {
        log::info!("profile '{}' (dry run): would apply its GPU settings", profile.name);
    } else if let Some(target) = profile.gpu {
        match oc_gpu_index() {
            Some(index) => match leantune_gpu::current(index) {
                // Only apply when the current state could be saved first.
                Ok(previous) => match leantune_gpu::apply(index, &target) {
                    Ok(()) => gpu_restore = Some((index, previous)),
                    Err(e) => log::warn!("profile '{}': GPU apply failed: {e:#}", profile.name),
                },
                Err(e) => log::warn!(
                    "profile '{}': could not read GPU settings, not applying: {e:#}",
                    profile.name
                ),
            },
            None => log::warn!(
                "profile '{}': no GPU supports overclocking; GPU settings skipped",
                profile.name
            ),
        }
    }

    if profile.boost {
        crate::boost_rt::start(Some(app), st, &profile.id);
    }

    ActiveProfile {
        name: profile.name.clone(),
        changed_ids,
        gpu_restore,
        boosted: profile.boost,
    }
}

fn deactivate(st: &AppState, profile_id: &str, a: ActiveProfile) {
    log::info!("profile '{}' ({profile_id}) ended", a.name);
    if !a.changed_ids.is_empty() {
        match guarded("profile revert", || st.revert_tweaks(&a.changed_ids)) {
            Some(Ok(report)) => {
                for f in &report.failed {
                    log::warn!("profile '{}': revert {} failed: {}", a.name, f.id, f.error);
                }
            }
            Some(Err(e)) => log::error!("profile '{}': {e}", a.name),
            None => {}
        }
    }
    if let Some((index, previous)) = a.gpu_restore {
        if let Some(Err(e)) = guarded("gpu restore", || restore_gpu(index, &previous)) {
            log::warn!("profile '{}': GPU restore failed: {e:#}", a.name);
        }
    }
    if a.boosted {
        guarded("boost end", || crate::boost_rt::end(None, st, profile_id));
    }
}

/// First GPU that supports overclocking (profiles don't name a GPU).
fn oc_gpu_index() -> Option<u32> {
    leantune_gpu::list()
        .into_iter()
        .find(|g| g.oc_supported)
        .map(|g| g.index)
}

/// Back to what the GPU had before the profile. Stock settings use `reset`
/// (which also clears the crash guard); anything else is re-applied.
fn restore_gpu(index: u32, previous: &GpuSettings) -> anyhow::Result<()> {
    let stock = previous.core_offset_mhz == 0
        && previous.mem_offset_mhz == 0
        && previous.power_limit_pct.is_none_or(|p| p == 100);
    if stock {
        leantune_gpu::reset(index)
    } else {
        leantune_gpu::apply(index, previous)
    }
}
