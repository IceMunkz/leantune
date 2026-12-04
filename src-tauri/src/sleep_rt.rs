//! Sleep mode, and the activity check that switches modes by itself.
//!
//! Sleep mode makes the PC quieter, cooler and use less power while you
//! watch something, and puts everything back when it ends:
//! - Balanced power plan and CPU turbo off ("Stronger" also caps the CPU at
//!   70%), see [`leantune_sleep::power`];
//! - background apps without a window into efficiency mode (Boost's EcoQoS
//!   and below-normal priority; never a game, launcher, anti-cheat, voice,
//!   audio or anything playing sound);
//! - the 0.5 ms timer Leantune may hold is let go, so the CPU can rest.
//!
//! It never closes apps, stops services, touches a running game or changes
//! graphics settings. Like Boost it has holders: you (`MANUAL`) and the
//! automatic switch (`AUTO`). What it changed is written to
//! `data_dir()/sleep-session.json` after every step; if Leantune is killed,
//! or Windows restarts while it's on, the next start puts it all back (a
//! power plan stays switched across a restart, so this runs either way).
//!
//! The activity check (every 10 s, only while one of the switches is on or
//! Sleep mode / an automatic Boost is on) reads process names, window titles
//! and which apps play sound, never a handle to another process:
//! - a video plays → Sleep mode on, off again once it has ended;
//! - a known game runs → Sleep mode off (however it was turned on) and,
//!   with "Boost games by themselves", Boost on until the game closes;
//! - bedtime timer (off by default): once Sleep mode was on and the video
//!   has ended, no sound and no mouse or keyboard for N minutes → Sleep mode
//!   ends and the PC goes to sleep.
//!
//! `LEANTUNE_DRY_RUN=1`: works out and logs the same steps; nothing changes.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::Duration;

use leantune_boost::{AppGroup, Throttled};
use leantune_core::WindowsSystem;
use leantune_sleep::{Activity, AutoConfig, Detected, Detector, KnownGame, PowerChanges, Sample, Strength};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::autopilot::dry_run;
use crate::state::{guarded, lock, AppState};

pub const MANUAL: &str = "manual";
pub const AUTO: &str = "auto";
/// The Boost holder for "Boost games by themselves".
pub const AUTO_BOOST: &str = "auto-game";
pub const EVENT: &str = "sleep-updated";
/// How often the activity check runs.
const TICK: Duration = Duration::from_secs(10);

/// What Sleep mode changed, so exactly that can be put back.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub started_at: u64,
    pub dry_run: bool,
    pub strength: Strength,
    pub power: PowerChanges,
    /// Background apps put into efficiency mode.
    pub throttled: Vec<Throttled>,
    /// Things Windows refused.
    pub problems: Vec<String>,
}

#[derive(Default)]
struct Inner {
    session: Option<Session>,
    /// Who wants Sleep mode on: `MANUAL` and/or `AUTO`.
    holders: BTreeSet<String>,
    /// Why the automatic switch turned it on ("YouTube is playing").
    reason: Option<String>,
    /// You turned Sleep mode off while this video played: the automatic
    /// switch leaves it off until the video has ended.
    snoozed: bool,
    bedtime_armed: bool,
    detected: Detected,
    /// The last thing that happened by itself, for the UI.
    note: Option<String>,
    /// The activity check is holding Boost for a game.
    boosting: bool,
}

#[derive(Default)]
pub struct SleepRt {
    inner: Mutex<Inner>,
}

impl SleepRt {
    /// `None` while Sleep mode is starting or ending.
    pub fn is_active(&self) -> Option<bool> {
        match self.inner.try_lock() {
            Ok(i) => Some(i.session.is_some()),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner().session.is_some()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

/// What the UI shows (command `sleep_status`, event `sleep-updated`).
#[derive(Debug, Clone, Serialize)]
pub struct SleepStatus {
    pub active: bool,
    /// Starting or ending right now.
    pub busy: bool,
    /// You turned it on.
    pub manual: bool,
    /// The automatic switch turned it on.
    pub auto: bool,
    /// Why the automatic switch turned it on.
    pub reason: Option<String>,
    pub session: Option<Session>,
    /// What the activity check sees.
    pub detected: Detected,
    /// The last thing that happened by itself.
    pub note: Option<String>,
    pub bedtime_armed: bool,
    pub dry_run: bool,
}

fn status_of(i: &Inner, busy: bool) -> SleepStatus {
    SleepStatus {
        active: i.session.is_some(),
        busy,
        manual: i.holders.contains(MANUAL),
        auto: i.holders.contains(AUTO),
        reason: i.reason.clone(),
        session: i.session.clone(),
        detected: i.detected.clone(),
        note: i.note.clone(),
        bedtime_armed: i.bedtime_armed,
        dry_run: dry_run(),
    }
}

pub fn status(st: &AppState) -> SleepStatus {
    match st.sleep.inner.try_lock() {
        Ok(i) => status_of(&i, false),
        Err(TryLockError::Poisoned(p)) => status_of(&p.into_inner(), false),
        Err(TryLockError::WouldBlock) => SleepStatus {
            active: false,
            busy: true,
            manual: false,
            auto: false,
            reason: None,
            session: None,
            detected: Detected::default(),
            note: None,
            bedtime_armed: false,
            dry_run: dry_run(),
        },
    }
}

fn emit(app: Option<&AppHandle>, st: &AppState) {
    if let Some(app) = app {
        crate::lifecycle::refresh_tray(app);
        let _ = app.emit(EVENT, status(st));
    }
}

fn session_path() -> PathBuf {
    leantune_core::data_dir().join("sleep-session.json")
}

fn save_session(s: &Session) {
    match serde_json::to_vec_pretty(s) {
        Ok(json) => {
            if let Err(e) = crate::settings::write_atomic(&session_path(), &json) {
                log::warn!("sleep: could not save the session: {e:#}");
            }
        }
        Err(e) => log::warn!("sleep: {e}"),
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

/// Every game Leantune knows: the games list (games.toml, with its Unreal
/// games) and your game profiles.
pub fn known_games(st: &AppState) -> Vec<KnownGame> {
    static BUILTIN: OnceLock<Vec<KnownGame>> = OnceLock::new();
    let builtin = BUILTIN.get_or_init(|| {
        let Ok(defs) = leantune_games::builtin() else { return Vec::new() };
        let named = defs.game.iter().flat_map(|g| g.processes.iter().map(move |p| (p, &g.name)));
        let unreal = defs.unreal.game.iter().flat_map(|g| g.processes.iter().map(move |p| (p, &g.name)));
        named.chain(unreal).filter_map(|(p, n)| KnownGame::new(p, n)).collect()
    });
    let mut games = builtin.clone();
    for p in st.with_profiles(|p| p.list()).unwrap_or_default() {
        for exe in &p.executables {
            if let Some(g) = KnownGame::new(exe, &p.name) {
                if !games.iter().any(|k| k.exe == g.exe) {
                    games.push(g);
                }
            }
        }
    }
    games
}

/// The game running in `sample`, if any.
fn game_in(sample: &Sample, st: &AppState) -> Option<String> {
    match leantune_sleep::classify(sample, &known_games(st)) {
        Activity::Game { name } => Some(name),
        _ => None,
    }
}

/// Turn Sleep mode on by hand. Refused while a game runs or Boost is on for
/// a game; a Boost you started by hand is ended first.
pub fn start_manual(app: &AppHandle, st: &AppState) -> Result<SleepStatus, String> {
    start(Some(app), st, MANUAL, None, &leantune_sleep::sample())
}

fn start(
    app: Option<&AppHandle>,
    st: &AppState,
    holder: &str,
    reason: Option<String>,
    sample: &Sample,
) -> Result<SleepStatus, String> {
    if let Some(game) = game_in(sample, st) {
        return Err(format!("{game} is running. Sleep mode stays off while you play."));
    }
    let boost = crate::boost_rt::status(st);
    if boost.active && !boost.profiles.is_empty() {
        return Err("Boost is on for a game. Sleep mode can start once the game has closed.".into());
    }
    if boost.active && boost.manual {
        log::info!("sleep: ending the Boost you started, Sleep mode replaces it");
        crate::boost_rt::end(app, st, crate::boost_rt::MANUAL);
    }

    let strength = st.settings().sleep.strength;
    let mut i = lock(&st.sleep.inner);
    i.holders.insert(holder.to_string());
    if holder == MANUAL {
        i.snoozed = false;
    }
    if holder == AUTO {
        i.reason = reason;
    }
    if i.session.is_some() {
        drop(i);
        emit(app, st);
        return Ok(status(st));
    }
    let session = begin(st, strength, sample);
    i.session = Some(session);
    i.bedtime_armed = true;
    drop(i);
    crate::memory_rt::set_sleep_quiet(st, true);
    emit(app, st);
    Ok(status(st))
}

/// Apps to put into efficiency mode: Boost's candidates (no window, nothing
/// protected, never a game), minus anything playing sound right now.
fn eco_candidates<'a>(groups: &'a [AppGroup], audible: &HashSet<u32>) -> Vec<&'a AppGroup> {
    leantune_boost::throttle_candidates(groups, &HashSet::new())
        .into_iter()
        .filter(|g| !g.pids.iter().any(|p| audible.contains(p)))
        .collect()
}

fn begin(st: &AppState, strength: Strength, sample: &Sample) -> Session {
    let dry = dry_run();
    let mut s = Session { started_at: now_unix(), dry_run: dry, strength, ..Default::default() };
    let groups = leantune_boost::scan_apps(&crate::boost_rt::protected_exes(st));
    let audible: HashSet<u32> = sample.audible.iter().copied().collect();
    let eco = eco_candidates(&groups, &audible);
    log::info!("sleep mode{} on ({strength:?}): {} background app(s) to efficiency mode", if dry { " (dry run)" } else { "" }, eco.len());

    if dry {
        log::info!("sleep (dry run): would switch to the Balanced plan and turn CPU turbo off");
        if strength == Strength::Stronger {
            log::info!("sleep (dry run): would cap the CPU at {}%", leantune_sleep::power::STRONGER_CPU_CAP);
        }
        for g in &eco {
            log::info!("sleep (dry run): would put {} into efficiency mode", g.name);
            s.throttled.extend(g.pids.iter().map(|&pid| Throttled { pid, name: g.name.clone(), created: 0, priority_class: 0 }));
        }
        return s;
    }

    save_session(&s);
    let base = s.clone();
    let mut power = PowerChanges::default();
    leantune_sleep::power::apply(&WindowsSystem::new(), strength, &mut power, &mut s.problems, &mut |p| {
        save_session(&Session { power: p.clone(), ..base.clone() })
    });
    s.power = power;
    save_session(&s);
    for g in &eco {
        for &pid in &g.pids {
            match leantune_boost::throttle(pid, &g.name) {
                Ok(t) => s.throttled.push(t),
                // Usually a helper that just exited or one Windows protects.
                Err(e) => log::debug!("sleep: {e:#}"),
            }
        }
        save_session(&s);
    }
    for p in &s.problems {
        log::warn!("sleep: {p}");
    }
    s
}

fn restore(session: &Session) -> Vec<String> {
    if session.dry_run {
        log::info!("sleep (dry run): would put the power plan back and {} process(es) out of efficiency mode", session.throttled.len());
        return Vec::new();
    }
    let mut problems = Vec::new();
    for t in &session.throttled {
        if let Err(e) = leantune_boost::unthrottle(t) {
            problems.push(format!("{e:#}"));
        }
    }
    problems.extend(leantune_sleep::power::restore(&WindowsSystem::new(), &session.power));
    for p in &problems {
        log::warn!("sleep restore: {p}");
    }
    log::info!("sleep mode off: everything is back");
    problems
}

/// Take the session out and put everything back (caller holds the lock).
fn finish(i: &mut Inner) -> Option<Vec<String>> {
    let session = i.session.take()?;
    let problems = restore(&session);
    clear_session_file();
    i.reason = None;
    Some(problems)
}

/// After Sleep mode ended: give the timer back and tell the UI.
fn ended(app: Option<&AppHandle>, st: &AppState) {
    crate::memory_rt::set_sleep_quiet(st, false);
    emit(app, st);
}

/// `holder` no longer wants Sleep mode. When nobody does, put everything back.
fn end(app: Option<&AppHandle>, st: &AppState, holder: &str) -> bool {
    let mut i = lock(&st.sleep.inner);
    i.holders.remove(holder);
    if holder == AUTO {
        i.reason = None;
    }
    if !i.holders.is_empty() {
        drop(i);
        emit(app, st);
        return false;
    }
    let done = finish(&mut i).is_some();
    drop(i);
    if done {
        ended(app, st);
    }
    done
}

/// End Sleep mode whoever holds it. Returns the problems, `None` if it was off.
fn end_all(app: Option<&AppHandle>, st: &AppState, note: Option<String>) -> Option<Vec<String>> {
    let mut i = lock(&st.sleep.inner);
    i.holders.clear();
    let problems = finish(&mut i);
    if problems.is_some() && note.is_some() {
        i.note = note;
    }
    drop(i);
    if problems.is_some() {
        ended(app, st);
    }
    problems
}

/// You turned Sleep mode off. If a video is playing, the automatic switch
/// leaves it off until that video has ended, and the bedtime timer is off.
pub fn stop_manual(app: &AppHandle, st: &AppState) -> Vec<String> {
    {
        let mut i = lock(&st.sleep.inner);
        i.snoozed = i.detected.video.is_some();
        i.bedtime_armed = false;
        i.note = None;
    }
    let problems = end_all(Some(app), st, None).unwrap_or_default();
    emit(Some(app), st);
    problems
}

/// Boost is starting: Sleep mode can't be on at the same time.
pub fn end_for_boost(app: Option<&AppHandle>, st: &AppState) {
    if end_all(app, st, Some("Sleep mode turned off because Boost started.".into())).is_some() {
        log::info!("sleep: ended for Boost");
    }
}

/// Strength changed in Settings: if Sleep mode is on, redo it the new way.
pub fn reapply(app: &AppHandle, st: &AppState) {
    let holders = {
        let mut i = lock(&st.sleep.inner);
        if i.session.is_none() {
            return;
        }
        let holders = i.holders.clone();
        finish(&mut i);
        holders
    };
    let strength = st.settings().sleep.strength;
    let sample = leantune_sleep::sample();
    let mut i = lock(&st.sleep.inner);
    i.holders = holders;
    i.session = Some(begin(st, strength, &sample));
    drop(i);
    emit(Some(app), st);
}

/// Shutdown: put everything back (no events).
pub fn shutdown(st: &AppState) {
    let mut i = lock(&st.sleep.inner);
    i.holders.clear();
    finish(&mut i);
}

/// At startup: put back a Sleep mode that was cut short (Leantune killed or
/// Windows restarted while it was on). Unlike Boost this always runs: the
/// power plan stays switched across a restart.
pub fn recover() {
    let Ok(bytes) = std::fs::read(session_path()) else { return };
    match serde_json::from_slice::<Session>(&bytes) {
        Ok(session) => {
            log::warn!("sleep: the last Sleep mode didn't end cleanly; putting things back");
            restore(&session);
        }
        Err(e) => log::warn!("sleep: ignoring an unreadable session file: {e}"),
    }
    clear_session_file();
}

/// Start the activity check on its own thread.
pub fn start_loop(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("activity".into()).spawn(move || {
        let st = app.state::<AppState>();
        let mut detector = Detector::default();
        loop {
            if st.shut_down.load(Ordering::SeqCst) {
                return;
            }
            guarded("activity check", || tick(&app, &st, &mut detector));
            std::thread::sleep(TICK);
        }
    });
    if let Err(e) = spawned {
        log::error!("could not start the activity check: {e}");
    }
}

fn set_note(st: &AppState, note: String) {
    log::info!("auto: {note}");
    lock(&st.sleep.inner).note = Some(note);
}

fn tick(app: &AppHandle, st: &AppState, detector: &mut Detector) {
    let cfg = st.settings().sleep;
    let Some(active) = st.sleep.is_active() else { return };
    let (boosting, armed) = {
        let i = lock(&st.sleep.inner);
        (i.boosting, i.bedtime_armed)
    };
    if !(cfg.auto_sleep || cfg.auto_boost_games || active || boosting || armed) {
        // Nothing to watch for: don't look at the PC at all.
        *detector = Detector::default();
        lock(&st.sleep.inner).detected = Detected::default();
        return;
    }

    let sample = leantune_sleep::sample();
    let activity = leantune_sleep::classify(&sample, &known_games(st));
    let d = detector.update(&activity, !sample.audible.is_empty(), now_unix());
    let auto = AutoConfig {
        auto_sleep: cfg.auto_sleep,
        auto_boost_games: cfg.auto_boost_games,
        bedtime: cfg.bedtime,
        bedtime_after_secs: u64::from(cfg.bedtime_minutes) * 60,
    };
    let (snoozed, holds_auto, armed, changed) = {
        let mut i = lock(&st.sleep.inner);
        if d.video.is_none() {
            i.snoozed = false;
        }
        i.bedtime_armed =
            leantune_sleep::keep_armed(i.session.is_some(), i.bedtime_armed, sample.input_idle_secs, d.quiet_secs);
        let changed = i.detected.game != d.game || i.detected.video != d.video;
        i.detected = d.clone();
        (i.snoozed, i.holders.contains(AUTO), i.bedtime_armed, changed)
    };
    let wants = leantune_sleep::decide(&d, &auto, active, snoozed);

    if wants.end_sleep_for_game {
        let game = d.game.clone().unwrap_or_default();
        lock(&st.sleep.inner).bedtime_armed = false;
        end_all(Some(app), st, Some(format!("Sleep mode turned off because {game} started.")));
    } else if wants.auto_sleep && !holds_auto {
        let what = d.video.clone().unwrap_or_default();
        match start(Some(app), st, AUTO, Some(format!("{what} is playing")), &sample) {
            Ok(_) => set_note(st, format!("Sleep mode turned on because {what} is playing.")),
            Err(e) => log::info!("auto: Sleep mode not started: {e}"),
        }
    } else if !wants.auto_sleep && holds_auto && end(Some(app), st, AUTO) {
        set_note(st, "Sleep mode turned off: the video ended.".into());
    }

    if wants.auto_boost && !boosting {
        let game = d.game.clone().unwrap_or_default();
        crate::boost_rt::start(Some(app), st, AUTO_BOOST);
        lock(&st.sleep.inner).boosting = true;
        set_note(st, format!("Boost turned on for {game}."));
    } else if !wants.auto_boost && boosting {
        crate::boost_rt::end(Some(app), st, AUTO_BOOST);
        lock(&st.sleep.inner).boosting = false;
    }

    if leantune_sleep::bedtime_due(&auto, armed, &d, sample.input_idle_secs) {
        lock(&st.sleep.inner).bedtime_armed = false;
        end_all(Some(app), st, None);
        set_note(st, "Bedtime: the PC went to sleep after the video ended.".into());
        if dry_run() {
            log::info!("sleep (dry run): would put the PC to sleep now");
        } else if let Err(e) = leantune_sleep::suspend_pc() {
            log::warn!("sleep: could not put the PC to sleep: {e:#}");
        }
        // After waking up, start watching afresh.
        *detector = Detector::default();
    }

    if changed {
        emit(Some(app), st);
    }
}

/// Tray menu: Sleep mode on or off.
pub fn toggle_from_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.sleep.is_active() == Some(true) {
        stop_manual(app, &st);
    } else if let Err(e) = start_manual(app, &st) {
        log::info!("tray: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(key: &str, pids: &[u32], has_window: bool) -> AppGroup {
        AppGroup {
            key: key.into(),
            name: key.into(),
            path: Some(format!("C:\\Apps\\{key}")),
            root_pids: pids.to_vec(),
            pids: pids.to_vec(),
            private_bytes: 1,
            has_window,
            packaged: false,
            protected: None,
            keep_by_default: false,
        }
    }

    #[test]
    fn efficiency_mode_spares_windows_protected_apps_and_sound() {
        let mut launcher = group("steam.exe", &[30], false);
        launcher.protected = Some(leantune_boost::Protect::Launcher);
        let groups = vec![
            group("onedrive.exe", &[10], false),
            group("chrome.exe", &[20, 21], true),
            launcher,
            group("spotify.exe", &[40, 41], false),
        ];
        let audible: HashSet<u32> = [41].into();
        let keys: Vec<&str> = eco_candidates(&groups, &audible).iter().map(|g| g.key.as_str()).collect();
        // Chrome has a window, Steam is protected, Spotify is playing music.
        assert_eq!(keys, ["onedrive.exe"]);
    }

    #[test]
    fn sessions_from_older_versions_still_load() {
        let s: Session = serde_json::from_str(r#"{"started_at": 5}"#).unwrap();
        assert_eq!(s.started_at, 5);
        assert!(s.power.is_empty() && s.throttled.is_empty());
        assert_eq!(s.strength, Strength::Gentle);
    }

    #[test]
    fn the_games_list_includes_rust() {
        let defs = leantune_games::builtin().unwrap();
        let rust = defs.game.iter().find(|g| g.id == "rust").unwrap();
        let k = KnownGame::new(&rust.processes[0], &rust.name).unwrap();
        assert_eq!(k.exe, "rustclient.exe");
    }
}
