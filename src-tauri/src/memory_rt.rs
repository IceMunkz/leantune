//! Runs the standby list cleaner and holds the timer resolution, as set in
//! `settings.memory`. One small thread: it polls only while the cleaner is
//! on, and otherwise sleeps until the settings change.
//!
//! Both only work while Leantune runs, so they need background mode to keep
//! going after the window closes. The timer request ends with the process;
//! nothing is left behind on the system.

use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use leantune_memory::{CleanAreas, CleanReport, MemoryStats, TimerResolution};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::autopilot::dry_run;
use crate::settings::MemorySettings;
use crate::state::{lock, AppState};

/// Never purge more often than this, even if the limits are crossed again
/// right away (e.g. during a huge file copy).
const MIN_PURGE_GAP: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Inner {
    /// Bumped by [`notify`] so the thread re-reads the settings.
    generation: u64,
    purges: u64,
    last_purge: Option<u64>,
    last_purge_at: Option<Instant>,
    last_freed_bytes: u64,
    freed_total_bytes: u64,
    /// An excluded process that is running right now, if any.
    paused_for: Option<String>,
    last_error: Option<String>,
    /// The resolution the thread last synced to (`None` = no request).
    timer_target: Option<u32>,
    /// What we actually hold right now.
    timer_held: Option<u32>,
    /// Boost is on and wants the timer held (see [`set_boost`]).
    boost_timer: bool,
    /// Boost is on and wants the standby list kept clear.
    boost_standby: bool,
    /// Sleep mode is on: hold no timer at all (see [`set_sleep_quiet`]).
    sleep_quiet: bool,
    cleans: u64,
    last_clean: Option<u64>,
    last_clean_at: Option<Instant>,
    last_clean_report: Option<CleanReport>,
}

#[derive(Default)]
pub struct MemoryRt {
    inner: Mutex<Inner>,
    wake: Condvar,
}

/// `memory_status` result.
#[derive(Debug, Clone, Serialize)]
pub struct MemoryStatus {
    pub stats: Option<MemoryStats>,
    pub stats_error: Option<String>,
    pub timer: Option<TimerResolution>,
    /// The resolution Leantune is holding (100 ns units), if any.
    pub timer_held: Option<u32>,
    /// Purges since Leantune started.
    pub purges: u64,
    /// Unix seconds.
    pub last_purge: Option<u64>,
    pub last_freed_bytes: u64,
    pub freed_total_bytes: u64,
    pub paused_for: Option<String>,
    pub last_error: Option<String>,
    pub dry_run: bool,
    /// Memory cleaner runs since Leantune started.
    pub cleans: u64,
    pub last_clean: Option<u64>,
    pub last_clean_report: Option<CleanReport>,
}

/// `memory_purge_now` result.
#[derive(Debug, Clone, Serialize)]
pub struct PurgeResult {
    pub freed_bytes: u64,
    pub dry_run: bool,
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

pub fn status(st: &AppState) -> MemoryStatus {
    let (stats, stats_error) = match leantune_memory::stats() {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    let i = lock(&st.memory.inner);
    MemoryStatus {
        stats,
        stats_error,
        timer: leantune_memory::timer_resolution().ok(),
        timer_held: i.timer_held,
        purges: i.purges,
        last_purge: i.last_purge,
        last_freed_bytes: i.last_freed_bytes,
        freed_total_bytes: i.freed_total_bytes,
        paused_for: i.paused_for.clone(),
        last_error: i.last_error.clone(),
        dry_run: dry_run(),
        cleans: i.cleans,
        last_clean: i.last_clean,
        last_clean_report: i.last_clean_report.clone(),
    }
}

/// Run the memory cleaner with `areas` and record it.
fn clean_with(rt: &MemoryRt, areas: &CleanAreas, why: &str) -> CleanReport {
    let report = if dry_run() {
        log::info!("memory (dry run): would clean {areas:?} ({why})");
        CleanReport { done: vec!["dry run: nothing changed".into()], ..Default::default() }
    } else {
        let r = leantune_memory::clean(areas);
        log::info!(
            "memory: cleaned ({why}), {} MB more available{}",
            r.freed_bytes / leantune_memory::MB,
            if r.failed.is_empty() { String::new() } else { format!("; failed: {}", r.failed.join(", ")) }
        );
        r
    };
    let mut i = lock(&rt.inner);
    i.cleans += 1;
    i.last_clean = Some(now_unix());
    i.last_clean_at = Some(Instant::now());
    i.last_clean_report = Some(report.clone());
    report
}

/// "Clean now" (page or tray): the configured areas, right away.
pub fn clean_now(st: &AppState) -> Result<CleanReport, String> {
    let areas = st.settings().memory.clean_areas;
    if !areas.any() {
        return Err("no memory areas are selected".into());
    }
    Ok(clean_with(&st.memory, &areas, "by hand"))
}

/// Never auto-clean more often than this, even if RAM use stays high.
const MIN_AUTO_CLEAN_GAP: Duration = Duration::from_secs(120);

/// Auto clean by usage threshold or interval; update the tray tooltip.
fn auto_tick(app: &AppHandle, rt: &MemoryRt, cfg: &MemorySettings) {
    let Ok(stats) = leantune_memory::stats() else { return };
    let usage = leantune_memory::usage_pct(&stats);
    if cfg.tray_usage {
        if let Some(tray) = app.tray_by_id("main") {
            let _ = tray.set_tooltip(Some(format!(
                "Leantune · RAM {usage}% used ({} free of {})",
                gb(stats.available_bytes),
                gb(stats.total_bytes)
            )));
        }
    }
    if !cfg.clean_areas.any() {
        return;
    }
    let since = lock(&rt.inner).last_clean_at.map(|t| t.elapsed());
    let gap_ok = since.is_none_or(|e| e >= MIN_AUTO_CLEAN_GAP);
    if cfg.auto_clean_pct > 0 && usage >= cfg.auto_clean_pct && gap_ok {
        clean_with(rt, &cfg.clean_areas, &format!("RAM use {usage}%"));
    } else if cfg.auto_clean_minutes > 0
        && since.is_none_or(|e| e >= Duration::from_secs(u64::from(cfg.auto_clean_minutes) * 60))
    {
        clean_with(rt, &cfg.clean_areas, "on schedule");
    }
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

/// Wake the thread so it picks up changed settings (or shutdown).
pub fn notify(st: &AppState) {
    lock(&st.memory.inner).generation += 1;
    st.memory.wake.notify_all();
}

/// Resolution Boost holds while it's on (100 ns units): 0.5 ms.
pub const BOOST_TIMER_100NS: u32 = 5000;

/// Boost started or ended: hold the timer resolution and run the standby list
/// cleaner while it's on (or stop doing so). Your own settings on the Memory
/// page always win: its timer value, its cleaner limits and its exclusions.
pub fn set_boost(st: &AppState, timer: bool, standby: bool) {
    st.memory.set_boost(timer, standby);
}

impl MemoryRt {
    fn set_boost(&self, timer: bool, standby: bool) {
        let mut i = lock(&self.inner);
        i.boost_timer = timer;
        i.boost_standby = standby;
        i.generation += 1;
        drop(i);
        self.wake.notify_all();
    }

    /// The cleaner runs while it's on in the settings or Boost wants it.
    fn cleaner_on(&self, cfg: &MemorySettings) -> bool {
        cfg.standby_cleaner || lock(&self.inner).boost_standby
    }
}

/// Sleep mode started or ended. While it's on no finer timer is held (not
/// even your own Memory page setting), so the CPU can rest; it comes back
/// when Sleep mode ends.
pub fn set_sleep_quiet(st: &AppState, on: bool) {
    let mut i = lock(&st.memory.inner);
    i.sleep_quiet = on;
    i.generation += 1;
    drop(i);
    st.memory.wake.notify_all();
}

/// Empty the standby list now and record it. Returns the bytes freed.
fn purge(rt: &MemoryRt) -> anyhow::Result<u64> {
    let before = leantune_memory::stats().ok().and_then(|s| s.standby_bytes);
    leantune_memory::purge_standby()?;
    let after = leantune_memory::stats().ok().and_then(|s| s.standby_bytes);
    let freed = match (before, after) {
        (Some(b), Some(a)) => b.saturating_sub(a),
        _ => 0,
    };
    let mut i = lock(&rt.inner);
    i.purges += 1;
    i.last_purge = Some(now_unix());
    i.last_purge_at = Some(Instant::now());
    i.last_freed_bytes = freed;
    i.freed_total_bytes += freed;
    i.last_error = None;
    Ok(freed)
}

/// "Purge now": ignores the limits and the exclusion list.
pub fn purge_now(st: &AppState) -> Result<PurgeResult, String> {
    if dry_run() {
        log::info!("memory (dry run): would empty the standby list");
        return Ok(PurgeResult { freed_bytes: 0, dry_run: true });
    }
    let freed = purge(&st.memory).map_err(|e| format!("{e:#}"))?;
    log::info!("memory: emptied the standby list by hand, freed {} MB", freed / leantune_memory::MB);
    Ok(PurgeResult { freed_bytes: freed, dry_run: false })
}

fn set_error(rt: &MemoryRt, e: String) {
    let mut i = lock(&rt.inner);
    if i.last_error.as_deref() != Some(e.as_str()) {
        log::warn!("memory: {e}");
    }
    i.last_error = Some(e);
}

/// The timer resolution to hold: none in Sleep mode, else your setting, else
/// Boost's 0.5 ms while Boost is on.
fn timer_wanted(cfg: &MemorySettings, boost: bool, sleep_quiet: bool) -> Option<u32> {
    if sleep_quiet {
        return None;
    }
    cfg.timer_enabled.then_some(cfg.timer_100ns).or(boost.then_some(BOOST_TIMER_100NS))
}

/// Request, change or release the timer resolution to match the settings.
fn sync_timer(rt: &MemoryRt, cfg: &MemorySettings) {
    let (boost, quiet) = {
        let i = lock(&rt.inner);
        (i.boost_timer, i.sleep_quiet)
    };
    let want = timer_wanted(cfg, boost, quiet);
    if lock(&rt.inner).timer_target == want {
        return;
    }
    lock(&rt.inner).timer_target = want;
    if dry_run() {
        log::info!("memory (dry run): would set the timer resolution request to {want:?} (100 ns units)");
        return;
    }
    match want {
        Some(v) => match leantune_memory::request_timer_resolution(v) {
            Ok(now) => {
                log::info!("memory: holding timer resolution {v} (system timer now {now}, 100 ns units)");
                lock(&rt.inner).timer_held = Some(v);
            }
            Err(e) => {
                lock(&rt.inner).timer_held = None;
                set_error(rt, format!("{e:#}"));
            }
        },
        None => {
            leantune_memory::release_timer_resolution();
            lock(&rt.inner).timer_held = None;
            log::info!("memory: released the timer resolution request");
        }
    }
}

/// An excluded process that's running, if any.
fn excluded_running(exclusions: &[String]) -> Option<String> {
    if exclusions.is_empty() {
        return None;
    }
    let running = crate::sysinfo::process_names().ok()?;
    running
        .into_iter()
        .find(|name| exclusions.contains(&leantune_memory::normalize_exe(name)))
}

/// One cleaner check.
fn tick(rt: &MemoryRt, cfg: &MemorySettings, last_dry_log: &mut Option<Instant>) {
    let Ok(stats) = leantune_memory::stats() else { return };
    if !leantune_memory::should_purge(&stats, cfg.standby_min_mb, cfg.free_below_mb) {
        return;
    }
    if lock(&rt.inner).last_purge_at.is_some_and(|t| t.elapsed() < MIN_PURGE_GAP) {
        return;
    }
    // The process list is only read when a purge is actually due.
    let paused_for = excluded_running(&cfg.exclusions);
    let paused = paused_for.is_some();
    lock(&rt.inner).paused_for = paused_for;
    if paused {
        return;
    }
    if dry_run() {
        if last_dry_log.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            log::info!(
                "memory (dry run): would empty the standby list ({} MB standby, {} MB free)",
                stats.standby_bytes.unwrap_or(0) / leantune_memory::MB,
                stats.free_bytes.unwrap_or(0) / leantune_memory::MB
            );
            *last_dry_log = Some(Instant::now());
        }
        return;
    }
    match purge(rt) {
        Ok(freed) => log::info!("memory: emptied the standby list, freed {} MB", freed / leantune_memory::MB),
        Err(e) => set_error(rt, format!("{e:#}")),
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("memory".into())
        .stack_size(256 * 1024)
        .spawn(move || run(&app));
    if let Err(e) = spawned {
        log::error!("could not start the memory thread: {e}");
    }
}

fn run(app: &AppHandle) {
    let st = app.state::<AppState>();
    let rt = &st.memory;
    let mut last_dry_log = None;
    let mut tooltip_set = false;
    loop {
        if st.shut_down.load(Ordering::SeqCst) {
            leantune_memory::release_timer_resolution();
            return;
        }
        let cfg = st.settings().memory;
        sync_timer(rt, &cfg);
        let cleaner = rt.cleaner_on(&cfg);
        if cleaner {
            tick(rt, &cfg, &mut last_dry_log);
        } else {
            lock(&rt.inner).paused_for = None;
        }
        let auto = cfg.auto_clean_pct > 0 || cfg.auto_clean_minutes > 0 || cfg.tray_usage;
        if auto {
            auto_tick(app, rt, &cfg);
        }
        if cfg.tray_usage != tooltip_set {
            if !cfg.tray_usage {
                if let Some(tray) = app.tray_by_id("main") {
                    let _ = tray.set_tooltip(Some("Leantune"));
                }
            }
            tooltip_set = cfg.tray_usage;
        }

        let guard = lock(&rt.inner);
        let seen = guard.generation;
        if cleaner || auto {
            let poll = if cleaner { Duration::from_millis(cfg.poll_ms) } else { Duration::from_secs(2) };
            drop(rt.wake.wait_timeout_while(guard, poll, |i| i.generation == seen));
        } else {
            drop(rt.wake.wait_while(guard, |i| i.generation == seen));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boost_runs_the_cleaner_only_while_it_is_on() {
        let rt = MemoryRt::default();
        let off = MemorySettings::default();
        assert!(!rt.cleaner_on(&off));

        rt.set_boost(true, true);
        assert!(rt.cleaner_on(&off));
        assert_eq!(lock(&rt.inner).generation, 1, "wakes the thread");

        rt.set_boost(false, false);
        assert!(!rt.cleaner_on(&off));
        // Your own setting keeps it running after Boost ends.
        assert!(rt.cleaner_on(&MemorySettings { standby_cleaner: true, ..off }));
    }

    #[test]
    fn sleep_mode_holds_no_timer_and_gives_it_back_after() {
        let mine = MemorySettings { timer_enabled: true, timer_100ns: 10_000, ..Default::default() };
        let off = MemorySettings::default();
        assert_eq!(timer_wanted(&mine, false, false), Some(10_000), "your setting");
        assert_eq!(timer_wanted(&off, true, false), Some(BOOST_TIMER_100NS), "Boost's");
        assert_eq!(timer_wanted(&mine, true, true), None, "nothing in Sleep mode");
        assert_eq!(timer_wanted(&off, false, false), None);
    }
}
