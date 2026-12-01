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

use leantune_memory::{MemoryStats, TimerResolution};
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
    }
}

/// Wake the thread so it picks up changed settings (or shutdown).
pub fn notify(st: &AppState) {
    lock(&st.memory.inner).generation += 1;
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

/// Request, change or release the timer resolution to match the settings.
fn sync_timer(rt: &MemoryRt, cfg: &MemorySettings) {
    let want = cfg.timer_enabled.then_some(cfg.timer_100ns);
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
    loop {
        if st.shut_down.load(Ordering::SeqCst) {
            leantune_memory::release_timer_resolution();
            return;
        }
        let cfg = st.settings().memory;
        sync_timer(rt, &cfg);
        if cfg.standby_cleaner {
            tick(rt, &cfg, &mut last_dry_log);
        } else {
            lock(&rt.inner).paused_for = None;
        }

        let guard = lock(&rt.inner);
        let seen = guard.generation;
        if cfg.standby_cleaner {
            let poll = Duration::from_millis(cfg.poll_ms);
            drop(rt.wake.wait_timeout_while(guard, poll, |i| i.generation == seen));
        } else {
            drop(rt.wake.wait_while(guard, |i| i.generation == seen));
        }
    }
}
