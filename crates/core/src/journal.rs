//! The backup journal: for every tweak Leantune changed, the exact prior state
//! of each action it changed. Persisted as JSON with atomic replace.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::model::{Action, ServiceStart};
use crate::system::{RegData, RegKeySnapshot};

pub const JOURNAL_VERSION: u32 = 1;

/// The state an action replaced, with everything needed to put it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Prior {
    /// A registry value (`None` = did not exist). `created_keys` are keys that
    /// did not exist before, deepest first; revert removes them if empty.
    RegistryValue {
        path: String,
        name: String,
        value: Option<RegData>,
        #[serde(default)]
        created_keys: Vec<String>,
    },
    /// A whole key that was deleted (`None` = did not exist).
    RegistryKey { path: String, snapshot: Option<RegKeySnapshot> },
    Service { name: String, start: ServiceStart },
    ScheduledTask { path: String, enabled: bool },
    Bcdedit { name: String, value: Option<String> },
    /// `previous` was active; `target` was activated; `created` is a scheme
    /// Leantune duplicated for this (deleted again on revert).
    PowerScheme { previous: String, target: String, created: Option<String> },
    PowercfgSetting { scheme: String, subgroup: String, setting: String, ac: u32, dc: u32 },
    /// One `RegistryValue` prior per device that was changed.
    Devices { values: Vec<Prior> },
    /// Commands have no readable prior state; revert runs `revert`.
    Command { program: String, revert: Vec<String> },
    /// Not reversible by the engine.
    AppxRemove { package: String },
}

/// One changed action of a tweak.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    /// Index of the action in the tweak.
    pub index: usize,
    pub action: Action,
    pub prior: Prior,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub tweak_id: String,
    pub name: String,
    /// Unix seconds.
    pub applied_at: u64,
    pub reversible: bool,
    #[serde(default)]
    pub requires_reboot: bool,
    /// False while the tweak is being applied. An incomplete entry left behind
    /// by a crash can still be reverted.
    #[serde(default)]
    pub complete: bool,
    /// In application order.
    pub backups: Vec<Backup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalData {
    pub version: u32,
    /// In application order (oldest first).
    pub entries: Vec<JournalEntry>,
}

impl Default for JournalData {
    fn default() -> Self {
        JournalData { version: JOURNAL_VERSION, entries: Vec::new() }
    }
}

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    pub data: JournalData,
}

impl Journal {
    /// Load the journal. A missing file is an empty journal. A file that
    /// cannot be parsed is moved aside (`journal.json.corrupt-<time>`) and a
    /// warning is returned, so the backups stay recoverable by hand.
    pub fn load(path: &Path) -> Result<(Journal, Option<String>)> {
        let mut warning = None;
        let data = match fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<JournalData>(&bytes) {
                Ok(d) => {
                    if d.version > JOURNAL_VERSION {
                        bail!(
                            "journal {} was written by a newer Leantune (version {}); refusing to touch it",
                            path.display(),
                            d.version
                        );
                    }
                    d
                }
                Err(e) => {
                    let aside = path.with_extension(format!("json.corrupt-{}", crate::engine::now_unix()));
                    fs::rename(path, &aside).with_context(|| {
                        format!("journal {} is unreadable ({e}) and could not be moved aside", path.display())
                    })?;
                    let msg = format!(
                        "The backup journal was unreadable ({e}); it was moved to {} and a new one was started.",
                        aside.display()
                    );
                    log::error!("{msg}");
                    warning = Some(msg);
                    JournalData::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => JournalData::default(),
            Err(e) => return Err(e).with_context(|| format!("reading journal {}", path.display())),
        };
        Ok((Journal { path: path.to_path_buf(), data }, warning))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Write atomically: temp file in the same directory, fsync, rename.
    pub fn save(&self) -> Result<()> {
        write_atomic(&self.path, &serde_json::to_vec_pretty(&self.data)?)
            .with_context(|| format!("writing journal {}", self.path.display()))
    }

    pub fn get(&self, id: &str) -> Option<&JournalEntry> {
        self.data.entries.iter().find(|e| e.tweak_id == id)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    /// Insert or replace (keeping the entry's position if it exists).
    pub fn upsert(&mut self, entry: JournalEntry) {
        match self.data.entries.iter_mut().find(|e| e.tweak_id == entry.tweak_id) {
            Some(e) => *e = entry,
            None => self.data.entries.push(entry),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.data.entries.retain(|e| e.tweak_id != id);
    }
}

/// Atomically replace `path` with `bytes`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{file_name}.tmp-{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}
