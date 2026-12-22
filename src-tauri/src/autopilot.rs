//! Autopilot: keeps the PC optimized with no input from the user.
//!
//! - At startup (if due) and then every 6 hours: apply the tweaks from
//!   [`leantune_catalog::autopilot_tweaks`] that aren't applied yet. The same
//!   pass re-applies anything a Windows update reset.
//! - Weekly: clean [`leantune_cleanup::AUTOPILOT_TARGETS`].
//! - While Sleep mode is on the tweak pass waits (it would switch the power
//!   plan back); it runs at the next check after Sleep mode ends.
//! - Makes sure "Start with Windows" is registered when it's on, so the tray
//!   app (and Autopilot) start at logon without a UAC prompt.
//!
//! Everything goes through the normal engine: each change is backed up first
//! and shows up in History, where it can be undone.
//!
//! `LEANTUNE_DRY_RUN=1` (for development): report what Autopilot *would* do,
//! and change nothing: no tweaks, no cleanup, no scheduled task.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use leantune_core::{Engine, Failure, WindowsSystem};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::settings::write_atomic;
use crate::state::{guarded, lock, AppState};

/// How often the tweak pass runs.
const TWEAK_INTERVAL_SECS: u64 = 6 * 3600;
/// How often the cleanup pass runs.
const CLEANUP_INTERVAL_SECS: u64 = 7 * 24 * 3600;
/// How often the background thread wakes up to see whether a pass is due.
const TICK: Duration = Duration::from_secs(15 * 60);

pub const EVENT: &str = "autopilot-updated";

pub fn dry_run() -> bool {
    std::env::var_os("LEANTUNE_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0")
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// What Autopilot has done, persisted as `data_dir()/autopilot.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// Unix seconds of the last tweak pass / cleanup pass.
    pub last_run: Option<u64>,
    pub last_cleanup: Option<u64>,
    /// The tweaks Autopilot looks after on this PC (in apply order).
    pub managed_ids: Vec<String>,
    /// Tweaks the last pass changed (or would change, in a dry run).
    pub applied_last_run: Vec<String>,
    pub failed_last_run: Vec<Failure>,
    /// Space the last cleanup freed (or would free, in a dry run).
    pub freed_bytes_last_cleanup: u64,
    /// When a pass last changed something that needs a restart.
    pub reboot_required_at: Option<u64>,
    /// Tweaks Windows refuses on this PC (access denied, or failed twice in a
    /// row). Autopilot stops retrying them, so there's nothing for the user to
    /// fix. Cleared when Autopilot is turned on again or run by hand.
    pub blocked: Vec<Failure>,
    /// Consecutive failed passes per tweak id.
    pub fail_counts: std::collections::BTreeMap<String, u32>,
    /// Autopilot tweaks the user undid themselves. Autopilot leaves them alone
    /// until the user applies them again (or uses "Undo Autopilot's changes",
    /// which resets this along with everything else).
    pub excluded: Vec<String>,
}

/// After this many failed passes in a row a tweak counts as blocked. Works
/// even when Windows' error text is translated.
const BLOCK_AFTER_FAILURES: u32 = 2;

fn is_access_denied(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    e.contains("access is denied") || e.contains("access denied") || e.contains("0x80070005") || e.contains("os error 5)")
}

/// Sort a pass's failures into "retry next time" and "blocked on this PC".
fn record_results(rec: &mut Record, succeeded: &[String], failed: Vec<Failure>) {
    for id in succeeded {
        rec.fail_counts.remove(id);
    }
    rec.failed_last_run.clear();
    for f in failed {
        let n = rec.fail_counts.entry(f.id.clone()).or_insert(0);
        *n += 1;
        if is_access_denied(&f.error) || *n >= BLOCK_AFTER_FAILURES {
            log::info!("autopilot: {} is blocked on this PC, not retrying: {}", f.id, f.error);
            rec.fail_counts.remove(&f.id);
            rec.blocked.retain(|b| b.id != f.id);
            rec.blocked.push(f);
        } else {
            rec.failed_last_run.push(f);
        }
    }
}

/// What the UI shows (command `autopilot_status`, event `autopilot-updated`).
#[derive(Debug, Clone, Serialize)]
pub struct AutopilotStatus {
    pub enabled: bool,
    pub dry_run: bool,
    pub running: bool,
    pub last_run: Option<u64>,
    pub last_cleanup: Option<u64>,
    pub next_run: Option<u64>,
    pub managed_ids: Vec<String>,
    pub applied_last_run: Vec<String>,
    pub failed_last_run: Vec<Failure>,
    pub freed_bytes_last_cleanup: u64,
    /// Something Autopilot changed takes effect after the next restart.
    pub reboot_pending: bool,
    /// This PC has a battery, so power tweaks are left out.
    pub battery_device: bool,
    /// Tweaks Windows refuses on this PC; Autopilot no longer tries them.
    pub blocked: Vec<Failure>,
    /// Autopilot tweaks Leantune can undo right now (they're in the backup journal).
    pub undoable_ids: Vec<String>,
    /// Autopilot tweaks the user undid; Autopilot leaves them alone.
    pub excluded: Vec<String>,
}

pub struct Autopilot {
    path: PathBuf,
    record: Mutex<Record>,
    running: AtomicBool,
}

impl Autopilot {
    pub fn load(path: PathBuf) -> Autopilot {
        let record = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Autopilot { path, record: Mutex::new(record), running: AtomicBool::new(false) }
    }

    fn save(&self, record: &Record) {
        match serde_json::to_vec_pretty(record) {
            Ok(json) => {
                if let Err(e) = write_atomic(&self.path, &json) {
                    log::warn!("could not save {}: {e:#}", self.path.display());
                }
            }
            Err(e) => log::warn!("could not serialise the autopilot record: {e}"),
        }
    }
}

/// Every tweak Autopilot may ever apply on any PC (the battery filter off, so
/// it's a superset), in apply order. Used to find what Autopilot can undo.
fn full_set(e: &Engine<WindowsSystem>) -> Vec<String> {
    leantune_catalog::autopilot_tweaks(e.catalog(), leantune_core::os_build(), false)
}

/// Autopilot tweaks that are in the backup journal, in apply order.
fn undoable(e: &Engine<WindowsSystem>) -> Vec<String> {
    full_set(e).into_iter().filter(|id| e.is_journaled(id)).collect()
}

fn update_record(st: &AppState, f: impl FnOnce(&mut Record)) {
    let mut rec = lock(&st.autopilot.record);
    f(&mut rec);
    st.autopilot.save(&rec);
}

/// The user undid these tweaks: Autopilot must not put them back.
pub fn note_user_revert(app: &AppHandle, st: &AppState, reverted: &[String]) {
    let Ok(set) = st.with_engine(|e| full_set(e)) else { return };
    let ours: Vec<&String> = reverted.iter().filter(|id| set.contains(id)).collect();
    if ours.is_empty() {
        return;
    }
    update_record(st, |r| {
        for id in ours {
            if !r.excluded.contains(id) {
                r.excluded.push(id.clone());
            }
        }
    });
    let _ = app.emit(EVENT, status(st));
}

/// The user applied these tweaks again: Autopilot may look after them again.
pub fn note_user_apply(app: &AppHandle, st: &AppState, applied: &[String]) {
    let had = lock(&st.autopilot.record).excluded.iter().any(|id| applied.contains(id));
    if had {
        update_record(st, |r| r.excluded.retain(|id| !applied.contains(id)));
        let _ = app.emit(EVENT, status(st));
    }
}

/// "Undo Autopilot's changes": turn Autopilot off (so it doesn't redo them),
/// optionally stop starting with Windows, then revert every Autopilot tweak in
/// the journal, newest-applied first (the power plan goes back last).
/// Cleaned-up files can't be restored; the UI says so.
pub fn undo(app: &AppHandle, st: &AppState, remove_startup: bool) -> Result<leantune_core::OperationReport, String> {
    if dry_run() {
        // Report only: no settings change, no record change, no task change.
        let mut ids: Vec<String> = st.with_engine(|e| undoable(e))?;
        ids.reverse();
        log::info!("autopilot (dry run): would undo {} and turn Autopilot off", ids.join(", "));
        return Ok(leantune_core::OperationReport {
            skipped: ids,
            warnings: vec!["Dry run: nothing was undone and Autopilot was left on.".into()],
            ..Default::default()
        });
    }
    let mut warnings = Vec::new();
    let mut settings = st.settings();
    settings.autopilot = false;
    if remove_startup && settings.start_with_windows {
        match crate::autostart::set_enabled(false) {
            Ok(()) => settings.start_with_windows = false,
            Err(e) => warnings.push(format!("Leantune still starts with Windows: {e:#}")),
        }
    }
    if let Err(e) = settings.save(&crate::settings::settings_path()) {
        warnings.push(format!("could not save settings: {e:#}"));
    }
    *lock(&st.settings) = settings;

    // A pass that already started finishes first, so its changes get undone too.
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while st.autopilot.running.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }

    let mut ids: Vec<String> = st.with_engine(|e| undoable(e))?;
    ids.reverse();
    let mut report = if ids.is_empty() {
        leantune_core::OperationReport::default()
    } else {
        st.with_engine(|e| e.revert(&ids))?
    };
    report.warnings.extend(warnings);
    log::info!("autopilot undo: reverted {}, failed {}", report.succeeded.len(), report.failed.len());

    update_record(st, |r| {
        r.excluded.clear();
        r.blocked.clear();
        r.fail_counts.clear();
        r.applied_last_run.clear();
        r.failed_last_run.clear();
    });
    update_tray(app);
    let _ = app.emit(EVENT, status(st));
    Ok(report)
}

pub fn status(st: &AppState) -> AutopilotStatus {
    let rec = lock(&st.autopilot.record).clone();
    let undoable_ids = st.with_engine(|e| undoable(e)).unwrap_or_default();
    let enabled = st.settings().autopilot;
    let boot_time = now().saturating_sub(uptime_secs());
    AutopilotStatus {
        enabled,
        dry_run: dry_run(),
        running: st.autopilot.running.load(Ordering::SeqCst),
        last_run: rec.last_run,
        last_cleanup: rec.last_cleanup,
        next_run: enabled.then(|| rec.last_run.map_or(now(), |t| t + TWEAK_INTERVAL_SECS)),
        managed_ids: rec.managed_ids,
        applied_last_run: rec.applied_last_run,
        failed_last_run: rec.failed_last_run,
        freed_bytes_last_cleanup: rec.freed_bytes_last_cleanup,
        reboot_pending: rec.reboot_required_at.is_some_and(|t| t > boot_time),
        battery_device: has_battery(),
        blocked: rec.blocked,
        undoable_ids,
        excluded: rec.excluded,
    }
}

/// Start the background thread. It registers "Start with Windows" if that
/// setting is on but the task is missing, then runs a pass whenever one is due.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("autopilot".into()).spawn(move || {
        ensure_autostart(&app);
        loop {
            if app.state::<AppState>().shut_down.load(Ordering::SeqCst) {
                return;
            }
            run_pass(&app, false);
            std::thread::sleep(TICK);
        }
    });
    if let Err(e) = spawned {
        log::error!("could not start autopilot: {e}");
    }
}

/// Run a pass now on a worker thread (e.g. the user just turned Autopilot on).
pub fn run_now(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("autopilot-now".into()).spawn(move || run_pass(&app, true));
}

fn ensure_autostart(app: &AppHandle) {
    let st = app.state::<AppState>();
    if !st.settings().start_with_windows || dry_run() {
        return;
    }
    // Also re-register when the task starts a different copy (installed to a
    // new folder, or an older portable copy registered it).
    if !crate::autostart::is_registered() || !crate::autostart::points_here() {
        match crate::autostart::set_enabled(true) {
            Ok(()) => log::info!("registered the Start with Windows task"),
            Err(e) => log::warn!("could not register the Start with Windows task: {e:#}"),
        }
    }
}

/// Marks a pass as running and counts it as in-flight work (so the tray
/// handoff in respawn.rs waits for it), undoing both when dropped.
struct PassGuard<'a>(&'a AppState);
impl Drop for PassGuard<'_> {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::SeqCst);
        self.0.autopilot.running.store(false, Ordering::SeqCst);
    }
}

/// One pass: tweaks if due (or `force`), cleanup if due (or `force`).
fn run_pass(app: &AppHandle, force: bool) {
    let st = app.state::<AppState>();
    if st.shut_down.load(Ordering::SeqCst) || !st.settings().autopilot {
        return;
    }
    if st.autopilot.running.swap(true, Ordering::SeqCst) {
        return; // another pass is already running
    }
    st.in_flight.fetch_add(1, Ordering::SeqCst);
    let _guard = PassGuard(&st);

    let t = now();
    let mut rec = lock(&st.autopilot.record).clone();
    let tweaks_due = force || rec.last_run.is_none_or(|last| t.saturating_sub(last) >= TWEAK_INTERVAL_SECS);
    // Sleep mode switched to the Balanced plan on purpose: the tweak pass
    // would switch it straight back. It runs once Sleep mode has ended.
    let tweaks_due = tweaks_due && !sleep_postpones(&st);
    let cleanup_due =
        force || rec.last_cleanup.is_none_or(|last| t.saturating_sub(last) >= CLEANUP_INTERVAL_SECS);
    if !tweaks_due && !cleanup_due {
        return;
    }
    let _ = app.emit(EVENT, status(&st)); // shows "running"

    if force {
        // Turned on again or run by hand: give blocked tweaks another chance.
        rec.blocked.clear();
        rec.fail_counts.clear();
    }
    if tweaks_due {
        guarded("autopilot tweaks", || tweak_pass(&st, &mut rec, t));
        rec.last_run = Some(t);
    }
    if cleanup_due {
        guarded("autopilot cleanup", || cleanup_pass(&mut rec));
        rec.last_cleanup = Some(t);
    }

    {
        // Keep exclusions the user made while this pass ran.
        let mut current = lock(&st.autopilot.record);
        rec.excluded = current.excluded.clone();
        st.autopilot.save(&rec);
        *current = rec;
    }
    drop(_guard);
    update_tray(app);
    let _ = app.emit(EVENT, status(&st));
}

/// True while Sleep mode is on (or starting/ending).
fn sleep_postpones(st: &AppState) -> bool {
    let on = st.sleep.is_active() != Some(false);
    if on {
        log::info!("autopilot: Sleep mode is on; the tweak pass waits until it ends");
    }
    on
}

fn tweak_pass(st: &AppState, rec: &mut Record, t: u64) {
    let build = leantune_core::os_build();
    let battery = has_battery();
    let safer = st.settings().simple_level == crate::settings::SimpleLevel::Safer;
    let ids = match st.with_engine(|e| {
        let ids = leantune_catalog::autopilot_tweaks(e.catalog(), build, battery);
        if !safer {
            return ids;
        }
        // "Safer" level: leave out the moderate-risk recommended tweaks.
        ids.into_iter()
            .filter(|id| e.catalog().tweak(id).is_some_and(|t| t.risk == leantune_core::Risk::Safe))
            .collect()
    }) {
        Ok(ids) => ids,
        Err(e) => {
            rec.applied_last_run.clear();
            rec.failed_last_run = vec![Failure { id: "autopilot".into(), error: e }];
            return;
        }
    };
    let ids: Vec<String> = ids
        .into_iter()
        .filter(|id| !rec.blocked.iter().any(|b| &b.id == id) && !rec.excluded.contains(id))
        .collect();
    rec.managed_ids = ids.clone();

    // What isn't applied yet, in apply order (plan lists only pending changes).
    let pending: Vec<String> = match st.with_engine(|e| e.plan(&ids)) {
        Ok(Ok(plan)) => {
            let mut seen = Vec::new();
            for c in plan {
                if !seen.contains(&c.tweak_id) {
                    seen.push(c.tweak_id);
                }
            }
            // Keep the apply order of `ids` (power plan first).
            ids.iter().filter(|id| seen.contains(id)).cloned().collect()
        }
        Ok(Err(e)) => {
            rec.failed_last_run = vec![Failure { id: "autopilot".into(), error: format!("{e:#}") }];
            rec.applied_last_run.clear();
            return;
        }
        Err(e) => {
            rec.failed_last_run = vec![Failure { id: "autopilot".into(), error: e }];
            rec.applied_last_run.clear();
            return;
        }
    };

    if dry_run() {
        log::info!("autopilot (dry run): would apply {} of {} tweaks", pending.len(), ids.len());
        rec.applied_last_run = pending;
        rec.failed_last_run.clear();
        return;
    }
    if pending.is_empty() {
        rec.applied_last_run.clear();
        rec.failed_last_run.clear();
        return;
    }
    if st.settings().restore_point_before_apply {
        if let Err(e) = leantune_core::create_restore_point("Leantune Autopilot") {
            log::warn!("autopilot: no restore point: {e:#}");
        }
    }
    match st.with_engine(|e| e.apply(&pending)) {
        Ok(report) => {
            log::info!(
                "autopilot: applied {}, failed {}",
                report.succeeded.len(),
                report.failed.len()
            );
            if report.reboot_required {
                rec.reboot_required_at = Some(t);
            }
            record_results(rec, &report.succeeded, report.failed);
            rec.managed_ids.retain(|id| !rec.blocked.iter().any(|b| &b.id == id));
            rec.applied_last_run = report.succeeded;
        }
        Err(e) => {
            rec.applied_last_run.clear();
            rec.failed_last_run = vec![Failure { id: "autopilot".into(), error: e }];
        }
    }
}

fn cleanup_pass(rec: &mut Record) {
    let ids: Vec<String> = leantune_cleanup::AUTOPILOT_TARGETS.iter().map(|s| s.to_string()).collect();
    rec.freed_bytes_last_cleanup = if dry_run() {
        leantune_cleanup::scan()
            .iter()
            .filter(|t| ids.contains(&t.id))
            .map(|t| t.bytes)
            .sum()
    } else {
        let report = leantune_cleanup::clean(&ids);
        log::info!("autopilot: cleanup freed {} bytes", report.freed_bytes);
        report.freed_bytes
    };
}

fn update_tray(app: &AppHandle) {
    crate::lifecycle::refresh_tray(app);
}

fn uptime_secs() -> u64 {
    #[cfg(windows)]
    {
        // SAFETY: no arguments, no side effects.
        unsafe { windows::Win32::System::SystemInformation::GetTickCount64() / 1000 }
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// True on PCs with a system battery (laptops, tablets).
pub fn has_battery() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: writes into a struct we own.
        if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
            return false;
        }
        // 128 = no system battery, 255 = unknown status.
        !matches!(s.BatteryFlag, 128 | 255)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fail(id: &str, error: &str) -> Failure {
        Failure { id: id.into(), error: error.into() }
    }

    #[test]
    fn access_denied_blocks_at_once() {
        let mut rec = Record::default();
        let err = "action 1 failed: writing HKLM\\SOFTWARE\\Policies\\Microsoft\\Dsh\\AllowNewsAndInterests: Access is denied..";
        record_results(&mut rec, &[], vec![fail("debloat.disable_widgets", err)]);
        assert!(rec.failed_last_run.is_empty());
        assert_eq!(rec.blocked.len(), 1);
        assert_eq!(rec.blocked[0].id, "debloat.disable_widgets");
        assert!(rec.fail_counts.is_empty());
    }

    #[test]
    fn other_failures_retry_once_then_block() {
        let mut rec = Record::default();
        record_results(&mut rec, &[], vec![fail("a", "the service did not respond")]);
        assert_eq!(rec.failed_last_run.len(), 1);
        assert!(rec.blocked.is_empty());
        record_results(&mut rec, &[], vec![fail("a", "the service did not respond")]);
        assert!(rec.failed_last_run.is_empty());
        assert_eq!(rec.blocked.len(), 1);
    }

    #[test]
    fn success_resets_the_failure_count() {
        let mut rec = Record::default();
        record_results(&mut rec, &[], vec![fail("a", "timeout")]);
        record_results(&mut rec, &["a".to_string()], vec![]);
        record_results(&mut rec, &[], vec![fail("a", "timeout")]);
        assert!(rec.blocked.is_empty(), "one failure after a success must not block");
        assert_eq!(rec.failed_last_run.len(), 1);
    }

    #[test]
    fn blocked_entries_are_not_duplicated() {
        let mut rec = Record::default();
        record_results(&mut rec, &[], vec![fail("a", "Access is denied.")]);
        record_results(&mut rec, &[], vec![fail("a", "Access is denied.")]);
        assert_eq!(rec.blocked.len(), 1);
    }

    #[test]
    fn recognises_access_denied_variants() {
        assert!(is_access_denied("Access is denied. (0x80070005)"));
        assert!(is_access_denied("ACCESS DENIED"));
        assert!(is_access_denied("Zugriff verweigert (os error 5)"));
        assert!(!is_access_denied("The system cannot find the file specified. (os error 2)"));
    }
}
