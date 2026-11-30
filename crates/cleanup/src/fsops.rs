//! Measuring and deleting folder contents.
//!
//! Rules enforced here:
//! - The folder given as the root is never deleted, only its contents.
//! - Symlinks and junctions are never followed. A link inside a target is
//!   removed as a link (its target is untouched); it adds nothing to the size.
//! - Other reparse points (e.g. OneDrive placeholders) are left alone.
//! - Files that are in use or access-denied are skipped and counted.

use std::fs::{self, Metadata};
use std::io;
use std::path::Path;

use crate::targets::{path_key, PathSpec, Selector};
use crate::CleanupReport;

/// Recursion limit; deeper trees are left alone.
const MAX_DEPTH: usize = 256;
/// Cap on error strings per report so a huge failing tree can't flood the UI.
pub(crate) const MAX_ERRORS: usize = 25;

const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measure {
    pub bytes: u64,
    pub files: u64,
}

impl Measure {
    pub fn add(&mut self, other: Measure) {
        self.bytes += other.bytes;
        self.files += other.files;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    File,
    Dir,
    /// Symlink or junction (a name surrogate): removed as a link, never followed.
    Link { dir: bool },
    /// Any other reparse point: left alone.
    OtherReparse,
}

fn attributes(md: &Metadata) -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes()
    }
    #[cfg(not(windows))]
    {
        let _ = md;
        0
    }
}

/// Classify an entry from its `symlink_metadata` (which never follows links).
fn kind_of(md: &Metadata) -> EntryKind {
    let attrs = attributes(md);
    let ft = md.file_type();
    if ft.is_symlink() {
        return EntryKind::Link {
            dir: attrs & FILE_ATTRIBUTE_DIRECTORY != 0,
        };
    }
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return EntryKind::OtherReparse;
    }
    if ft.is_dir() {
        EntryKind::Dir
    } else {
        EntryKind::File
    }
}

/// True when `dir` exists and is a real folder (not a link or reparse point).
pub fn is_real_dir(dir: &Path) -> bool {
    match fs::symlink_metadata(dir) {
        Ok(md) => kind_of(&md) == EntryKind::Dir,
        Err(_) => false,
    }
}

fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn name_selected(select: Selector, name: &str) -> bool {
    match select {
        Selector::Contents => true,
        Selector::TopLevelFiles { prefix, suffix } => {
            let n = name.to_lowercase();
            n.len() >= prefix.len() + suffix.len()
                && n.starts_with(&prefix.to_lowercase())
                && n.ends_with(&suffix.to_lowercase())
        }
        Selector::File(f) => eq_ignore_case(name, f),
    }
}

/// True when a spec has something to clean: the folder exists, and for file
/// selectors at least one matching regular file exists.
pub fn spec_exists(spec: &PathSpec) -> bool {
    if !is_real_dir(&spec.dir) {
        return false;
    }
    match spec.select {
        Selector::Contents => true,
        _ => measure_spec(spec).files > 0,
    }
}

/// Size of everything a spec would remove (read-only).
pub fn measure_spec(spec: &PathSpec) -> Measure {
    match spec.select {
        Selector::Contents => measure_path(&spec.dir),
        _ => {
            let mut m = Measure::default();
            for (_, md) in selected_top_files(spec) {
                m.add(Measure {
                    bytes: md.len(),
                    files: 1,
                });
            }
            m
        }
    }
}

fn selected_top_files(spec: &PathSpec) -> Vec<(std::path::PathBuf, Metadata)> {
    let mut out = Vec::new();
    if !is_real_dir(&spec.dir) {
        return out;
    }
    let Ok(rd) = fs::read_dir(&spec.dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name_selected(spec.select, &name) {
            continue;
        }
        let path = entry.path();
        if let Ok(md) = fs::symlink_metadata(&path) {
            if kind_of(&md) == EntryKind::File {
                out.push((path, md));
            }
        }
    }
    out
}

/// Total size and file count under `root` (read-only, links not followed).
/// A missing or unreadable root measures as zero.
pub fn measure_path(root: &Path) -> Measure {
    let mut m = Measure::default();
    if is_real_dir(root) {
        measure_dir(root, 0, &mut m);
    }
    m
}

fn measure_dir(dir: &Path, depth: usize, m: &mut Measure) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(md) = entry.metadata() else {
            continue;
        };
        match kind_of(&md) {
            EntryKind::File => {
                m.bytes += md.len();
                m.files += 1;
            }
            EntryKind::Dir => measure_dir(&path, depth + 1, m),
            EntryKind::Link { .. } | EntryKind::OtherReparse => {}
        }
    }
}

/// Why a root may not be cleaned wholesale, if any.
pub fn unsafe_root_reason(root: &Path, protected: &[std::path::PathBuf]) -> Option<String> {
    use std::path::Component;
    if !root.is_absolute() {
        return Some(format!("{} is not an absolute path", root.display()));
    }
    let normal_parts = root
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if normal_parts == 0 {
        return Some(format!("{} is a drive root", root.display()));
    }
    if root
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Some(format!("{} contains relative parts", root.display()));
    }
    let key = path_key(root);
    for p in protected {
        let pk = path_key(p);
        if pk.is_empty() {
            continue;
        }
        if pk == key || pk.starts_with(&format!("{key}\\")) {
            return Some(format!(
                "{} is (or contains) the protected folder {}",
                root.display(),
                p.display()
            ));
        }
    }
    None
}

/// Delete what a spec selects. Never removes `spec.dir` itself.
pub fn clean_spec(spec: &PathSpec, protected: &[std::path::PathBuf], report: &mut CleanupReport) {
    match spec.select {
        Selector::Contents => {
            if let Some(reason) = unsafe_root_reason(&spec.dir, protected) {
                push_error(report, format!("refused to clean: {reason}"));
                return;
            }
            clean_path(&spec.dir, report);
        }
        _ => {
            for (path, md) in selected_top_files(spec) {
                delete_file(&path, &md, report);
            }
        }
    }
}

/// Delete everything inside `root` (never `root` itself) and add the result
/// to `report`. A missing root, or a root that is itself a link, is ignored.
pub fn clean_path(root: &Path, report: &mut CleanupReport) {
    if !is_real_dir(root) {
        return;
    }
    clean_dir(root, 0, report);
}

pub(crate) fn push_error(report: &mut CleanupReport, msg: String) {
    if report.errors.len() < MAX_ERRORS {
        report.errors.push(msg);
    } else if report.errors.len() == MAX_ERRORS {
        report.errors.push("more errors were not listed".to_string());
    }
}

fn clean_dir(dir: &Path, depth: usize, report: &mut CleanupReport) {
    if depth > MAX_DEPTH {
        return;
    }
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            if !is_skippable(&e) && e.kind() != io::ErrorKind::NotFound {
                push_error(report, format!("{}: {e}", dir.display()));
            }
            return;
        }
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(md) = entry.metadata() else {
            continue;
        };
        match kind_of(&md) {
            EntryKind::File => delete_file(&path, &md, report),
            EntryKind::Dir => {
                clean_dir(&path, depth + 1, report);
                // Fails harmlessly when something inside was skipped.
                let _ = fs::remove_dir(&path);
            }
            EntryKind::Link { dir } => {
                // Removes the link itself; the target is never touched.
                let res = if dir {
                    fs::remove_dir(&path)
                } else {
                    fs::remove_file(&path)
                };
                if let Err(e) = res {
                    log::debug!("could not remove link {}: {e}", path.display());
                }
            }
            EntryKind::OtherReparse => {
                log::debug!("left reparse point alone: {}", path.display());
            }
        }
    }
}

/// In use, locked, or access denied: skip quietly.
fn is_skippable(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1224)) || e.kind() == io::ErrorKind::PermissionDenied
}

fn delete_file(path: &Path, md: &Metadata, report: &mut CleanupReport) {
    let len = md.len();
    let mut res = fs::remove_file(path);
    if let Err(e) = &res {
        if e.kind() == io::ErrorKind::PermissionDenied
            && attributes(md) & FILE_ATTRIBUTE_READONLY != 0
        {
            let mut perms = md.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            if fs::set_permissions(path, perms).is_ok() {
                res = fs::remove_file(path);
            }
        }
    }
    match res {
        Ok(()) => {
            report.freed_bytes += len;
            report.deleted_files += 1;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) if is_skippable(&e) => report.skipped_files += 1,
        Err(e) => {
            report.skipped_files += 1;
            push_error(report, format!("{}: {e}", path.display()));
        }
    }
}
