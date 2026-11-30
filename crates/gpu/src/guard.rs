//! Crash guard file (`gpu-guard.json`). Written before any overclock is
//! applied; if the process that wrote it is gone at the next start, the app
//! did not shut down cleanly and the GPUs are reset to stock.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::GpuSettings;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardEntry {
    pub index: u32,
    #[serde(default)]
    pub name: String,
    pub settings: GpuSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardFile {
    pub version: u32,
    /// Process that applied the settings.
    pub pid: u32,
    /// That process's creation time (FILETIME ticks), to detect pid reuse.
    #[serde(default)]
    pub process_start: Option<u64>,
    /// Unix seconds of the last apply.
    pub timestamp: u64,
    pub gpus: Vec<GuardEntry>,
}

impl GuardFile {
    pub const VERSION: u32 = 1;

    pub fn new(pid: u32, process_start: Option<u64>) -> Self {
        GuardFile { version: Self::VERSION, pid, process_start, timestamp: now_unix(), gpus: Vec::new() }
    }

    pub fn is_owned_by(&self, pid: u32, process_start: Option<u64>) -> bool {
        self.pid == pid && (self.process_start.is_none() || process_start.is_none() || self.process_start == process_start)
    }

    pub fn upsert(&mut self, entry: GuardEntry) {
        self.gpus.retain(|e| e.index != entry.index);
        self.gpus.push(entry);
        self.gpus.sort_by_key(|e| e.index);
        self.timestamp = now_unix();
    }

    pub fn remove(&mut self, index: u32) {
        self.gpus.retain(|e| e.index != index);
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// What's on disk.
#[derive(Debug)]
pub enum GuardRead {
    Missing,
    Ok(GuardFile),
    /// Present but unreadable/corrupt. Treated like a crash (reset is safe).
    Corrupt(String),
}

pub fn read(path: &Path) -> GuardRead {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => GuardRead::Missing,
        Err(e) => GuardRead::Corrupt(e.to_string()),
        Ok(bytes) => match serde_json::from_slice::<GuardFile>(&bytes) {
            Ok(g) => GuardRead::Ok(g),
            Err(e) => GuardRead::Corrupt(e.to_string()),
        },
    }
}

/// Atomic write: temp file in the same directory, flushed, then renamed over.
pub fn write(path: &Path, guard: &GuardFile) -> anyhow::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec_pretty(guard)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&json)?;
        f.sync_all()?;
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

pub fn delete(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("could not delete GPU crash guard {}: {e}", path.display()),
    }
}
