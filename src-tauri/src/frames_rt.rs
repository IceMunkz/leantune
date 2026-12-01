//! FPS check page: find what's drawing frames, measure one program, keep the
//! results to compare (before / after a tweak, Boost on / off).
//!
//! Measuring only reads (an event trace), so it also runs in dry-run mode.
//! Results are kept in `data_dir()/fps-runs.json`, newest first, at most
//! `MAX_RUNS`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use leantune_frames::{Comparison, Drawing, Ended, FrameStats};
use serde::{Deserialize, Serialize};

use crate::settings::SimpleLevel;
use crate::state::AppState;

const MAX_RUNS: usize = 50;
pub const MIN_SECONDS: u64 = 10;
pub const MAX_SECONDS: u64 = 300;
const MAX_DELAY: u64 = 60;

static CANCEL: AtomicBool = AtomicBool::new(false);
/// Held for a whole measurement (countdown included), so a second one can't
/// start or clear the first one's cancel request.
static MEASURING: Mutex<()> = Mutex::new(());
/// Held for each load, change and save of `fps-runs.json`.
static STORE: Mutex<()> = Mutex::new(());

fn store_lock() -> MutexGuard<'static, ()> {
    crate::state::lock(&STORE)
}

/// What was going on during a run, so two runs can be told apart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunContext {
    pub boost_active: bool,
    /// Changes in Leantune's backup journal (tweaks it applied).
    pub tweaks_applied: usize,
    pub level: Option<SimpleLevel>,
    pub timer_held: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FpsRun {
    pub id: String,
    pub label: String,
    pub process: String,
    /// Unix time the measurement ended.
    pub at: u64,
    pub ended: Ended,
    pub stats: FrameStats,
    pub context: RunContext,
}

fn path() -> PathBuf {
    leantune_core::data_dir().join("fps-runs.json")
}

pub fn runs() -> Vec<FpsRun> {
    let _g = store_lock();
    load()
}

fn load() -> Vec<FpsRun> {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(runs: &[FpsRun]) -> Result<(), String> {
    let json = serde_json::to_vec(runs).map_err(|e| e.to_string())?;
    crate::settings::write_atomic(&path(), &json).map_err(|e| format!("{e:#}"))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

/// Windows' own drawing processes and Leantune's window aren't games.
fn worth_listing(d: &Drawing) -> bool {
    d.pid != std::process::id() && !leantune_boost::rules::is_windows_process(&d.name) && d.fps >= 1.0
}

/// Programs drawing frames now (a 2 s look).
pub fn apps() -> Result<Vec<Drawing>, String> {
    let all = leantune_frames::probe(Duration::from_secs(2)).map_err(|e| format!("{e:#}"))?;
    Ok(all.into_iter().filter(worth_listing).collect())
}

fn context(st: &AppState) -> RunContext {
    let settings = st.settings();
    RunContext {
        boost_active: crate::boost_rt::status(st).active,
        tweaks_applied: st.with_engine(|e| e.history().len()).unwrap_or_default(),
        level: Some(settings.simple_level),
        timer_held: settings.memory.timer_enabled,
    }
}

/// Wait `delay` s (time to switch to the game), then measure `pid` for
/// `seconds`. Saves and returns the run. `fps_cancel` stops either part.
pub fn measure(st: &AppState, pid: u32, process: String, seconds: u64, delay: u64, label: String) -> Result<FpsRun, String> {
    let _measuring = MEASURING.try_lock().map_err(|_| "another FPS measurement is already running".to_string())?;
    CANCEL.store(false, Ordering::SeqCst);
    let seconds = seconds.clamp(MIN_SECONDS, MAX_SECONDS);
    for _ in 0..delay.min(MAX_DELAY) * 10 {
        if CANCEL.load(Ordering::SeqCst) {
            return Err("Cancelled".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !leantune_frames::is_running(pid) {
        return Err(format!("{process} isn't running any more"));
    }
    let ctx = context(st);
    let (frames, ended) =
        leantune_frames::capture(pid, Duration::from_secs(seconds), &CANCEL).map_err(|e| format!("{e:#}"))?;
    if ended == Ended::Cancelled {
        return Err("Cancelled".into());
    }
    let stats = leantune_frames::analyze(&frames).ok_or_else(|| {
        format!(
            "{process} drew {} frame(s), too few to measure. Is it in front and not paused or minimised?",
            frames.len().saturating_sub(1)
        )
    })?;
    let at = now();
    let label = match label.trim() {
        "" if ctx.boost_active => "Boost on".to_string(),
        "" => "Run".to_string(),
        l => l.chars().take(60).collect(),
    };
    let run = FpsRun { id: format!("run-{at:x}-{pid:x}"), label, process, at, ended, stats, context: ctx };
    {
        let _g = store_lock();
        let mut all = load();
        all.insert(0, run.clone());
        all.truncate(MAX_RUNS);
        save(&all)?;
    }
    log::info!("fps: {} {:.1} avg, {:.1} 1% low over {:.0} s", run.process, run.stats.avg_fps, run.stats.low1_fps, run.stats.seconds);
    Ok(run)
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// A measurement is running (or counting down).
pub fn busy() -> bool {
    MEASURING.try_lock().is_err()
}

pub fn delete(id: &str) -> Result<Vec<FpsRun>, String> {
    let _g = store_lock();
    let mut all = load();
    all.retain(|r| r.id != id);
    save(&all)?;
    Ok(all)
}

pub fn rename(id: &str, label: &str) -> Result<Vec<FpsRun>, String> {
    let _g = store_lock();
    let mut all = load();
    let r = all.iter_mut().find(|r| r.id == id).ok_or("that run isn't there any more")?;
    let l = label.trim();
    if !l.is_empty() {
        r.label = l.chars().take(60).collect();
    }
    save(&all)?;
    Ok(all)
}

/// How run `b` compares with run `a`.
pub fn compare(a: &str, b: &str) -> Result<Comparison, String> {
    let all = runs();
    let find = |id: &str| all.iter().find(|r| r.id == id).ok_or("that run isn't there any more");
    Ok(leantune_frames::compare(&find(a)?.stats, &find(b)?.stats))
}
