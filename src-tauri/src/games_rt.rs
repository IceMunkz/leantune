//! Game settings page: set games' own graphics settings for the highest FPS,
//! with a per-setting backup.
//!
//! Before a value is changed the first time, what it was is saved to
//! `data_dir()/games-backup.json`. "Put back" (and the uninstaller) write
//! exactly those values back. A game that's running is refused: it would
//! overwrite the file when it closes. `LEANTUNE_DRY_RUN=1` only logs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use leantune_games::{Found, Format, Replaced, SettingState};
use serde::{Deserialize, Serialize};

use crate::autopilot::dry_run;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    path: PathBuf,
    format: Format,
    replaced: Vec<Replaced>,
}

fn path() -> PathBuf {
    leantune_core::data_dir().join("games-backup.json")
}

fn load() -> BTreeMap<String, Entry> {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(b: &BTreeMap<String, Entry>) -> Result<(), String> {
    if b.is_empty() {
        let _ = std::fs::remove_file(path());
        return Ok(());
    }
    let json = serde_json::to_vec_pretty(b).map_err(|e| e.to_string())?;
    crate::settings::write_atomic(&path(), &json).map_err(|e| format!("{e:#}"))
}

#[derive(Debug, Clone, Serialize)]
pub struct GameEntry {
    pub id: String,
    pub game_id: String,
    pub name: String,
    pub path: String,
    pub note: Option<String>,
    pub settings: Vec<SettingState>,
    /// The game is running now (changes are refused until it's closed).
    pub running: bool,
    /// Leantune changed settings here and can put them back.
    pub changed: bool,
    /// Keys Leantune changed.
    pub changed_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GamesOverview {
    pub games: Vec<GameEntry>,
    pub dry_run: bool,
}

fn found() -> Result<Vec<Found>, String> {
    let defs = leantune_games::builtin().map_err(|e| format!("{e:#}"))?;
    Ok(leantune_games::find(&defs, &leantune_games::OsEnv))
}

fn running(f: &Found, names: &[String]) -> bool {
    f.processes.iter().any(|p| names.iter().any(|n| n.eq_ignore_ascii_case(p)))
}

pub fn overview() -> Result<GamesOverview, String> {
    let b = load();
    let names = crate::sysinfo::process_names().unwrap_or_default();
    let mut games = Vec::new();
    for f in found()? {
        let Ok(text) = std::fs::read_to_string(&f.path) else { continue };
        let settings = leantune_games::read_settings(&f, &text);
        // An Unreal settings file without graphics settings (a launcher, a
        // game that keeps them elsewhere) isn't worth listing.
        let graphics = settings.iter().filter(|s| s.key.starts_with("[ScalabilityGroups]")).count();
        if settings.is_empty() || (f.game_id.starts_with("unreal.") && graphics == 0) {
            continue;
        }
        let backup = b.get(&f.id);
        games.push(GameEntry {
            running: running(&f, &names),
            changed: backup.is_some(),
            changed_keys: backup.map(|e| e.replaced.iter().map(|r| r.key.clone()).collect()).unwrap_or_default(),
            id: f.id,
            game_id: f.game_id,
            name: f.name,
            path: f.path.to_string_lossy().into_owned(),
            note: f.note,
            settings,
        });
    }
    // Named games first, then Unreal ones, each by name.
    games.sort_by(|a, b| {
        a.game_id.starts_with("unreal.").cmp(&b.game_id.starts_with("unreal.")).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(GamesOverview { games, dry_run: dry_run() })
}

fn find_one(id: &str) -> Result<Found, String> {
    found()?.into_iter().find(|f| f.id == id).ok_or_else(|| "that game's settings file isn't there any more".to_string())
}

pub fn apply(id: &str, keys: Vec<String>) -> Result<GamesOverview, String> {
    let f = find_one(id)?;
    let names = crate::sysinfo::process_names().unwrap_or_default();
    if running(&f, &names) {
        return Err(format!("Close {} first: it saves its settings when it exits and would undo the change", f.name));
    }
    if dry_run() {
        log::info!("games (dry run): would set {} setting(s) for {}", keys.len(), f.name);
        return overview();
    }
    let replaced = leantune_games::apply(&f, &keys).map_err(|e| format!("{e:#}"))?;
    if !replaced.is_empty() {
        let mut b = load();
        let e = b.entry(f.id.clone()).or_insert(Entry { name: f.name.clone(), path: f.path.clone(), format: f.format, replaced: Vec::new() });
        for r in replaced {
            // Keep the value from before Leantune's first change.
            if !e.replaced.iter().any(|x| x.key == r.key) {
                e.replaced.push(r);
            }
        }
        save(&b)?;
    }
    log::info!("games: set {} setting(s) for {}", keys.len(), f.name);
    overview()
}

fn restore_entry(e: &Entry, names: &[String], processes: &[String]) -> Result<(), String> {
    if processes.iter().any(|p| names.iter().any(|n| n.eq_ignore_ascii_case(p))) {
        return Err(format!("Close {} first", e.name));
    }
    if !e.path.is_file() {
        // The game (or its settings) is gone: nothing to put back.
        return Ok(());
    }
    leantune_games::restore(&e.path, e.format, &e.replaced).map_err(|err| format!("{}: {err:#}", e.name))
}

/// Put one game's changed settings back.
pub fn restore(id: &str) -> Result<GamesOverview, String> {
    let mut b = load();
    let e = b.get(id).cloned().ok_or("Leantune hasn't changed this game's settings")?;
    if dry_run() {
        log::info!("games (dry run): would put back {} setting(s) for {}", e.replaced.len(), e.name);
        return overview();
    }
    let processes = found()?.into_iter().find(|f| f.id == id).map(|f| f.processes).unwrap_or_default();
    restore_entry(&e, &crate::sysinfo::process_names().unwrap_or_default(), &processes)?;
    b.remove(id);
    save(&b)?;
    overview()
}

/// Uninstaller: put every game back.
pub fn undo_all() {
    let mut b = load();
    if dry_run() {
        log::info!("undo-all (dry run): would put back settings for {} game(s)", b.len());
        return;
    }
    let names = crate::sysinfo::process_names().unwrap_or_default();
    let all = found().unwrap_or_default();
    for (id, e) in b.clone() {
        let processes = all.iter().find(|f| f.id == id).map(|f| f.processes.clone()).unwrap_or_default();
        match restore_entry(&e, &names, &processes) {
            Ok(()) => {
                b.remove(&id);
            }
            Err(err) => log::warn!("undo-all: game settings: {err}"),
        }
    }
    if let Err(e) = save(&b) {
        log::warn!("undo-all: game settings: {e}");
    }
}
