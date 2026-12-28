//! Boost: while it's on, the background apps and services you picked (or
//! Boost's safe defaults) are closed or paused; when it ends, they come back.
//!
//! - Started by hand (`boost_start`) or by a game profile with `boost` on.
//!   It stays on until every holder has ended it (the manual one and every
//!   such running game).
//! - What was done is written to `data_dir()/boost-session.json` after every
//!   step, so if Leantune is killed mid-boost the next start puts it back
//!   (unless Windows restarted in between, which brings everything back by
//!   itself).
//! - While it's on it can also switch to a performance power plan, hold a
//!   0.5 ms timer resolution, keep the standby list clear and put the
//!   background apps it keeps into efficiency mode; all of it stops or is
//!   undone when Boost ends.
//! - `LEANTUNE_DRY_RUN=1`: works out the same plan and logs it; nothing is
//!   closed or stopped.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, TryLockError};

use leantune_boost::{AppGroup, ClosedApp, Protect, ServiceClass, ServiceInfo, Throttled};
use leantune_core::{SystemOps, WindowsSystem};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::autopilot::dry_run;
use crate::settings::BoostSettings;
use crate::state::{lock, AppState};

pub const MANUAL: &str = "manual";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub started_at: u64,
    pub dry_run: bool,
    /// Apps closed (or, in a dry run, that would be).
    pub closed_apps: Vec<ClosedApp>,
    /// Services stopped (or would be), by name.
    pub stopped_services: Vec<String>,
    /// Private memory of the closed apps plus what emptying the standby list freed.
    pub freed_bytes: u64,
    /// Things that couldn't be closed or stopped.
    pub problems: Vec<String>,
    /// The performance power plan that's on during Boost ("Ultimate
    /// Performance"): switched to, or already active (then the two below stay
    /// empty and there's nothing to put back).
    pub power_plan: Option<String>,
    pub power_plan_guid: Option<String>,
    /// The plan that was active before (GUID), put back when Boost ends.
    pub power_plan_before: Option<String>,
    /// Processes put into efficiency mode.
    pub throttled: Vec<Throttled>,
    /// Boost is holding the 0.5 ms timer resolution.
    pub timer: bool,
    /// Boost emptied the standby list and keeps it clear while it's on.
    pub standby: bool,
}

#[derive(Default)]
struct Inner {
    session: Option<Session>,
    /// Who wants Boost on: `MANUAL` and/or game profile ids.
    holders: BTreeSet<String>,
}

#[derive(Default)]
pub struct BoostRt {
    inner: Mutex<Inner>,
}

impl BoostRt {
    pub fn is_active(&self) -> Option<bool> {
        match self.inner.try_lock() {
            Ok(i) => Some(i.session.is_some()),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner().session.is_some()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BoostStatus {
    pub active: bool,
    /// Starting or ending right now.
    pub busy: bool,
    pub manual: bool,
    /// Game profile ids holding Boost on.
    pub profiles: Vec<String>,
    pub session: Option<Session>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppEntry {
    pub key: String,
    pub name: String,
    pub path: Option<String>,
    pub processes: usize,
    pub private_bytes: u64,
    pub has_window: bool,
    pub packaged: bool,
    pub protected: Option<Protect>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceEntry {
    pub name: String,
    /// Base name (per-user suffix removed); choices are remembered by this.
    pub key: String,
    pub display_name: String,
    pub recommended: bool,
    pub protected: Option<Protect>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BoostScan {
    pub apps: Vec<AppEntry>,
    pub services: Vec<ServiceEntry>,
    pub status: BoostStatus,
}

fn session_path() -> PathBuf {
    leantune_core::data_dir().join("boost-session.json")
}

fn save_session(s: &Session) {
    match serde_json::to_vec_pretty(s) {
        Ok(json) => {
            if let Err(e) = crate::settings::write_atomic(&session_path(), &json) {
                log::warn!("boost: could not save the session: {e:#}");
            }
        }
        Err(e) => log::warn!("boost: {e}"),
    }
}

fn clear_session_file() {
    let _ = std::fs::remove_file(session_path());
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Exe names of every game profile: never closed.
fn profile_games(st: &AppState) -> HashSet<String> {
    st.with_profiles(|p| p.list())
        .unwrap_or_default()
        .into_iter()
        .flat_map(|p| p.executables)
        .map(|e| leantune_memory::normalize_exe(&e))
        .collect()
}

fn app_selected(cfg: &BoostSettings, g: &AppGroup) -> bool {
    g.protected.is_none() && cfg.apps.get(&g.key).copied().unwrap_or_else(|| g.default_selected())
}

fn service_protect(s: &ServiceInfo) -> Option<Protect> {
    match s.class {
        ServiceClass::Protected(p) => Some(p),
        _ if !s.accepts_stop => Some(Protect::Windows),
        _ => None,
    }
}

fn service_selected(cfg: &BoostSettings, s: &ServiceInfo) -> bool {
    service_protect(s).is_none()
        && cfg
            .services
            .get(&leantune_boost::service_base(&s.name))
            .copied()
            .unwrap_or(s.class == ServiceClass::Recommended)
}

fn status_of(i: &Inner, busy: bool) -> BoostStatus {
    BoostStatus {
        active: i.session.is_some(),
        busy,
        manual: i.holders.contains(MANUAL),
        profiles: i.holders.iter().filter(|h| *h != MANUAL).cloned().collect(),
        session: i.session.clone(),
        dry_run: dry_run(),
    }
}

pub fn status(st: &AppState) -> BoostStatus {
    match st.boost.inner.try_lock() {
        Ok(i) => status_of(&i, false),
        Err(TryLockError::Poisoned(p)) => status_of(&p.into_inner(), false),
        Err(TryLockError::WouldBlock) => BoostStatus {
            active: false,
            busy: true,
            manual: false,
            profiles: Vec::new(),
            session: None,
            dry_run: dry_run(),
        },
    }
}

/// What Boost would do right now, with your choices applied.
pub fn scan(st: &AppState) -> BoostScan {
    let cfg = st.settings().boost;
    let apps = leantune_boost::scan_apps(&profile_games(st))
        .into_iter()
        .map(|g| AppEntry {
            selected: app_selected(&cfg, &g),
            key: g.key,
            name: g.name,
            path: g.path,
            processes: g.pids.len(),
            private_bytes: g.private_bytes,
            has_window: g.has_window,
            packaged: g.packaged,
            protected: g.protected,
        })
        .collect();
    let services = leantune_boost::scan_services()
        .into_iter()
        .map(|s| ServiceEntry {
            selected: service_selected(&cfg, &s),
            protected: service_protect(&s),
            recommended: s.class == ServiceClass::Recommended,
            key: leantune_boost::service_base(&s.name),
            display_name: s.display_name,
            name: s.name,
        })
        .collect();
    BoostScan { apps, services, status: status(st) }
}

fn emit(app: Option<&AppHandle>, st: &AppState) {
    if let Some(app) = app {
        let _ = app.emit("boost-updated", status(st));
    }
}

/// Turn Boost on for `holder` (or just add the holder if it's already on).
/// Sleep mode, if it's on, ends first: the two pull opposite ways.
pub fn start(app: Option<&AppHandle>, st: &AppState, holder: &str) -> BoostStatus {
    crate::sleep_rt::end_for_boost(app, st);
    let mut i = lock(&st.boost.inner);
    i.holders.insert(holder.to_string());
    if i.session.is_some() {
        let s = status_of(&i, false);
        drop(i);
        emit(app, st);
        return s;
    }

    let cfg = st.settings().boost;
    let dry = dry_run();
    let all_apps = leantune_boost::scan_apps(&profile_games(st));
    let apps: Vec<&AppGroup> = all_apps.iter().filter(|g| app_selected(&cfg, g)).collect();
    let closing: HashSet<String> = apps.iter().map(|g| g.key.clone()).collect();
    let to_throttle = if cfg.efficiency_mode {
        leantune_boost::throttle_candidates(&all_apps, &closing)
    } else {
        Vec::new()
    };
    let services: Vec<ServiceInfo> = leantune_boost::scan_services()
        .into_iter()
        .filter(|s| service_selected(&cfg, s))
        .collect();
    let mut session = Session { started_at: now_unix(), dry_run: dry, ..Default::default() };
    log::info!(
        "boost{} started by {holder}: {} app(s), {} service(s)",
        if dry { " (dry run)" } else { "" },
        apps.len(),
        services.len()
    );

    if dry {
        for g in &apps {
            log::info!("boost (dry run): would close {} ({} MB)", g.name, g.private_bytes / leantune_memory::MB);
            session.freed_bytes += g.private_bytes;
            session.closed_apps.push(ClosedApp {
                name: g.name.clone(),
                path: g.path.clone().unwrap_or_default(),
                command_line: None,
                relaunch: false,
            });
        }
        for s in &services {
            log::info!("boost (dry run): would stop {}", s.name);
            session.stopped_services.push(s.name.clone());
        }
        if cfg.power_plan && !crate::autopilot::has_battery() {
            if let Some((_, label)) = performance_plan(&WindowsSystem::new()) {
                log::info!("boost (dry run): would switch to the {label} power plan");
                session.power_plan = Some(label.to_string());
            }
        }
        for g in &to_throttle {
            log::info!("boost (dry run): would put {} into efficiency mode", g.name);
            session.throttled.extend(g.pids.iter().map(|&pid| Throttled {
                pid,
                name: g.name.clone(),
                created: 0,
                priority_class: 0,
            }));
        }
        session.timer = cfg.timer;
        session.standby = cfg.purge_standby;
    } else {
        save_session(&session);
        for s in &services {
            match leantune_boost::stop_service(&s.name) {
                Ok(()) => session.stopped_services.push(s.name.clone()),
                Err(e) => session.problems.push(format!("{}: {e:#}", s.display_name)),
            }
            save_session(&session);
        }
        for g in &apps {
            match leantune_boost::close_app(g) {
                Ok(closed) => {
                    session.freed_bytes += g.private_bytes;
                    session.closed_apps.push(closed);
                }
                Err(e) => session.problems.push(format!("{}: {e:#}", g.name)),
            }
            save_session(&session);
        }
        if cfg.purge_standby {
            let before = leantune_memory::stats().ok().and_then(|s| s.standby_bytes);
            match leantune_memory::purge_standby() {
                Ok(()) => {
                    session.standby = true;
                    let after = leantune_memory::stats().ok().and_then(|s| s.standby_bytes);
                    if let (Some(b), Some(a)) = (before, after) {
                        session.freed_bytes += b.saturating_sub(a);
                    }
                }
                Err(e) => session.problems.push(format!("Standby memory: {e:#}")),
            }
        }
        if cfg.power_plan {
            switch_power_plan(&mut session);
            save_session(&session);
        }
        for g in &to_throttle {
            let before = session.throttled.len();
            for &pid in &g.pids {
                match leantune_boost::throttle(pid, &g.name) {
                    Ok(t) => session.throttled.push(t),
                    // Usually a helper that just exited or one Windows protects.
                    Err(e) => log::debug!("boost: {e:#}"),
                }
            }
            if session.throttled.len() > before {
                log::info!("boost: {} is in efficiency mode", g.name);
            }
            save_session(&session);
        }
        session.timer = cfg.timer;
        save_session(&session);
        for p in &session.problems {
            log::warn!("boost: {p}");
        }
    }

    let (timer, standby) = (session.timer, session.standby);
    i.session = Some(session);
    let s = status_of(&i, false);
    drop(i);
    if timer || standby {
        crate::memory_rt::set_boost(st, timer, standby);
    }
    emit(app, st);
    s
}

/// The best performance plan Windows already has, as (GUID, name). Boost
/// never creates a plan; it only switches to one that exists.
fn performance_plan(sys: &WindowsSystem) -> Option<(String, &'static str)> {
    let schemes = sys.power_list_schemes().ok()?;
    [("ultimate", "Ultimate Performance"), ("high", "High performance")]
        .into_iter()
        .find_map(|(alias, label)| {
            let a = leantune_core::system::power_alias(alias)?;
            schemes.iter().find(|s| a.matches(s)).map(|s| (s.guid.clone(), label))
        })
}

/// Switch to the performance plan for the length of the Boost. Not on a PC
/// with a battery (it drains it), and not if it's already active.
fn switch_power_plan(session: &mut Session) {
    if crate::autopilot::has_battery() {
        return;
    }
    let sys = WindowsSystem::new();
    let Ok(active) = sys.power_active_scheme() else { return };
    let Some((guid, label)) = performance_plan(&sys) else {
        log::info!("boost: no Ultimate or High performance plan on this PC; power plan unchanged");
        return;
    };
    if active.eq_ignore_ascii_case(&guid) {
        session.power_plan = Some(label.to_string());
        return;
    }
    match sys.power_set_active(&guid) {
        Ok(()) => {
            log::info!("boost: switched to the {label} power plan");
            session.power_plan = Some(label.to_string());
            session.power_plan_guid = Some(guid);
            session.power_plan_before = Some(active);
        }
        Err(e) => session.problems.push(format!("Power plan: {e:#}")),
    }
}

/// What ending Boost put back.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RestoreReport {
    /// True if Boost is now off (false: someone else still holds it).
    pub ended: bool,
    pub restarted_apps: usize,
    pub restarted_services: usize,
    pub problems: Vec<String>,
}

fn restore(session: &Session) -> RestoreReport {
    let mut r = RestoreReport { ended: true, ..Default::default() };
    if session.dry_run {
        log::info!("boost (dry run): would restart {} service(s) and {} app(s)", session.stopped_services.len(), session.closed_apps.len());
        return r;
    }
    for name in session.stopped_services.iter().rev() {
        match leantune_boost::start_service(name) {
            Ok(()) => r.restarted_services += 1,
            Err(e) => r.problems.push(format!("{e:#}")),
        }
    }
    for t in &session.throttled {
        if let Err(e) = leantune_boost::unthrottle(t) {
            r.problems.push(format!("{e:#}"));
        }
    }
    if let (Some(before), Some(ours)) = (&session.power_plan_before, &session.power_plan_guid) {
        let sys = WindowsSystem::new();
        // If something else changed the plan since (you, or a game profile),
        // leave its choice alone.
        let still_ours = sys.power_active_scheme().is_ok_and(|a| a.eq_ignore_ascii_case(ours));
        if still_ours {
            if let Err(e) = sys.power_set_active(before) {
                r.problems.push(format!("Power plan: {e:#}"));
            }
        }
    }
    for a in &session.closed_apps {
        if !a.relaunch {
            continue;
        }
        match leantune_boost::relaunch(a) {
            Ok(()) => r.restarted_apps += 1,
            Err(e) => r.problems.push(format!("{}: {e:#}", a.name)),
        }
    }
    for p in &r.problems {
        log::warn!("boost restore: {p}");
    }
    log::info!("boost ended: restarted {} service(s), {} app(s)", r.restarted_services, r.restarted_apps);
    r
}

/// `holder` no longer wants Boost. When nobody does, put everything back.
pub fn end(app: Option<&AppHandle>, st: &AppState, holder: &str) -> RestoreReport {
    let mut i = lock(&st.boost.inner);
    i.holders.remove(holder);
    if !i.holders.is_empty() || i.session.is_none() {
        return RestoreReport { ended: i.session.is_none(), ..Default::default() };
    }
    let session = i.session.take().unwrap_or_default();
    let report = restore(&session);
    clear_session_file();
    drop(i);
    crate::memory_rt::set_boost(st, false, false);
    emit(app, st);
    report
}

/// Shutdown: end Boost whoever holds it.
pub fn end_all(st: &AppState) {
    let mut i = lock(&st.boost.inner);
    i.holders.clear();
    if let Some(session) = i.session.take() {
        restore(&session);
        clear_session_file();
        crate::memory_rt::set_boost(st, false, false);
    }
}

/// Unix time Windows last started.
fn boot_time() -> u64 {
    // SAFETY: trivial.
    let up = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    now_unix().saturating_sub(up)
}

/// At startup: put back a Boost that was cut short (Leantune killed or
/// crashed while it was on). After a Windows restart there's nothing to do.
pub fn recover() {
    let Ok(bytes) = std::fs::read(session_path()) else { return };
    let session: Session = match serde_json::from_slice(&bytes) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("boost: ignoring an unreadable session file: {e}");
            clear_session_file();
            return;
        }
    };
    if session.started_at + 60 < boot_time() {
        log::info!("boost: Windows restarted since the last Boost; nothing to put back");
    } else {
        log::warn!("boost: the last Boost didn't end cleanly; putting things back");
        restore(&session);
    }
    clear_session_file();
}
