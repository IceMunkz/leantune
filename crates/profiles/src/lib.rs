//! Per-game profiles: a JSON store and a low-overhead process watcher that
//! reports when a profile's game starts and exits.
//!
//! The matching/counting logic lives in [`tracker`] and is independent of the
//! OS; the watcher thread feeds it from WMI events (elevated) or a 2 s process
//! snapshot (fallback).

use std::path::PathBuf;

use leantune_core::model::GpuSettings;
use serde::{Deserialize, Serialize};

mod os;
pub mod tracker;
mod watcher;
mod wmi;

pub use os::{probe as probe_process, process_priority, snapshot as process_snapshot, Probe};
pub use tracker::{normalize_exe, Tracker};
pub use watcher::WatchMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Normal,
    AboveNormal,
    High,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    /// Executable file names, matched case-insensitively (e.g. "cs2.exe").
    pub executables: Vec<String>,
    /// Tweaks applied while the game runs and reverted when it exits.
    #[serde(default)]
    pub tweak_ids: Vec<String>,
    #[serde(default)]
    pub gpu: Option<GpuSettings>,
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Turn Boost on while the game runs (close background apps, pause services).
    #[serde(default)]
    pub boost: bool,
}

/// Profiles persisted as JSON (normally `data_dir()/profiles.json`).
pub struct ProfileStore {
    path: PathBuf,
    profiles: Vec<GameProfile>,
}

impl ProfileStore {
    /// Opens the file, or starts empty if it doesn't exist.
    ///
    /// A file that exists but can't be parsed is renamed to
    /// `<name>.corrupt-<unix time>` (kept for the user) and the store starts
    /// empty, so a damaged file never stops the app from starting.
    pub fn open(path: PathBuf) -> anyhow::Result<Self> {
        let profiles = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Vec<GameProfile>>(&bytes) {
                Ok(p) => p,
                Err(e) => {
                    let backup = path.with_file_name(format!(
                        "{}.corrupt-{}",
                        file_name(&path),
                        unix_now()
                    ));
                    log::warn!(
                        "{} is not valid ({e}); moved to {} and starting empty",
                        path.display(),
                        backup.display()
                    );
                    std::fs::rename(&path, &backup).map_err(|re| {
                        anyhow::anyhow!(
                            "{} is corrupt ({e}) and could not be moved aside: {re}",
                            path.display()
                        )
                    })?;
                    Vec::new()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => anyhow::bail!("cannot read {}: {e}", path.display()),
        };
        Ok(ProfileStore { path, profiles })
    }

    pub fn list(&self) -> Vec<GameProfile> {
        self.profiles.clone()
    }

    /// Insert or replace by id; writes atomically. Returns the new list.
    ///
    /// An empty id gets a fresh unique one. Names and executables are
    /// trimmed; executables given as paths are reduced to the file name and
    /// duplicates (ignoring case) are dropped.
    pub fn save(&mut self, profile: GameProfile) -> anyhow::Result<Vec<GameProfile>> {
        let mut profile = clean_profile(profile);
        if profile.id.is_empty() {
            profile.id = self.new_id();
        }
        let mut next = self.profiles.clone();
        match next.iter_mut().find(|p| p.id == profile.id) {
            Some(existing) => *existing = profile,
            None => next.push(profile),
        }
        self.write(&next)?;
        self.profiles = next;
        Ok(self.list())
    }

    pub fn delete(&mut self, id: &str) -> anyhow::Result<Vec<GameProfile>> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Ok(self.list());
        }
        let next: Vec<GameProfile> = self.profiles.iter().filter(|p| p.id != id).cloned().collect();
        self.write(&next)?;
        self.profiles = next;
        Ok(self.list())
    }

    fn new_id(&self) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut n = nanos;
        loop {
            let id = format!("profile-{n:x}");
            if !self.profiles.iter().any(|p| p.id == id) {
                return id;
            }
            n += 1;
        }
    }

    fn write(&self, profiles: &[GameProfile]) -> anyhow::Result<()> {
        let json = serde_json::to_vec_pretty(profiles)?;
        write_atomic(&self.path, &json)
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "profiles.json".into())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn clean_profile(mut p: GameProfile) -> GameProfile {
    p.id = p.id.trim().to_string();
    p.name = p.name.trim().to_string();
    let mut exes: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for e in &p.executables {
        let Some(key) = normalize_exe(e) else { continue };
        if keys.contains(&key) {
            continue;
        }
        let trimmed = e.trim().trim_matches('"').trim();
        let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
        keys.push(key);
        exes.push(file.to_string());
    }
    p.executables = exes;
    let mut tweaks: Vec<String> = Vec::new();
    for t in p.tweak_ids.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        if !tweaks.iter().any(|x| x == t) {
            tweaks.push(t.to_string());
        }
    }
    p.tweak_ids = tweaks;
    if p.name.is_empty() {
        p.name = p
            .executables
            .first()
            .cloned()
            .unwrap_or_else(|| "Game profile".into());
    }
    p
}

/// Write `bytes` to a temp file next to `path`, flush it, then rename it over
/// `path`, so readers see either the old or the new file, never half of one.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)?;
        }
    }
    let tmp = path.with_file_name(format!("{}.tmp", file_name(path)));
    let result = (|| -> anyhow::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|e| anyhow::anyhow!("cannot write {}: {e:#}", path.display()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ProfileEvent {
    /// First process of an enabled profile started.
    Started { profile_id: String, pid: u32 },
    /// Last process of that profile exited.
    Exited { profile_id: String },
}

pub type EventCallback = Box<dyn Fn(ProfileEvent) + Send + Sync + 'static>;

/// Watches process starts/exits with ~0% idle CPU and calls back on profile
/// start/exit. Runs on its own thread until `stop` or drop.
///
/// Uses WMI process trace events when available (elevated), otherwise a 2 s
/// process snapshot while any profile is enabled. Games already running when
/// the watcher starts (or when a profile is added) get `Started` right away.
/// Stopping does not emit `Exited` for active profiles; the caller restores
/// its own state on shutdown. The callback runs on the watcher thread and is
/// never called after `stop` returns.
pub struct ProfileWatcher {
    inner: watcher::Inner,
}

impl ProfileWatcher {
    pub fn start(profiles: Vec<GameProfile>, on_event: EventCallback) -> anyhow::Result<Self> {
        Ok(ProfileWatcher {
            inner: watcher::Inner::start(profiles, on_event, true)?,
        })
    }

    /// Like [`ProfileWatcher::start`] but never uses WMI (snapshot polling).
    pub fn start_polling(
        profiles: Vec<GameProfile>,
        on_event: EventCallback,
    ) -> anyhow::Result<Self> {
        Ok(ProfileWatcher {
            inner: watcher::Inner::start(profiles, on_event, false)?,
        })
    }

    /// Which event source is in use (it can drop from WMI to polling if the
    /// WMI subscription fails later).
    pub fn mode(&self) -> WatchMode {
        self.inner.mode()
    }

    /// Replace the watched profiles (e.g. after the user edits them).
    pub fn set_profiles(&self, profiles: Vec<GameProfile>) {
        self.inner.set_profiles(profiles);
    }

    pub fn stop(self) {
        drop(self);
    }
}

pub fn set_process_priority(pid: u32, priority: Priority) -> anyhow::Result<()> {
    os::set_priority(pid, priority)
}

/// Sorted, de-duplicated exe names of running processes (for the profile
/// picker). System pseudo-processes are left out.
pub fn running_process_names() -> Vec<String> {
    let mut names: Vec<String> = os::snapshot()
        .into_iter()
        .filter(|(pid, _)| *pid > 4)
        .map(|(_, n)| n)
        .filter(|n| !n.is_empty() && n.contains('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

#[cfg(test)]
mod tests;
