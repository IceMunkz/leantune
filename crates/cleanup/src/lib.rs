//! Cleanup of temp files, shader caches, update leftovers, error reports,
//! crash dumps and the Recycle Bin.
//!
//! [`scan`] and [`clean`] work on the real machine. The logic underneath
//! ([`scan_with`], [`clean_with`]) takes the target list, protected folders
//! and Recycle Bin as parameters so it can be tested against temp dirs.

mod fsops;
mod recycle;
mod targets;

use std::path::PathBuf;

use leantune_core::model::Risk;
use serde::{Deserialize, Serialize};

pub use fsops::{
    clean_path, clean_spec, is_real_dir, measure_path, measure_spec, spec_exists,
    unsafe_root_reason, Measure,
};
pub use recycle::{RecycleBin, SystemRecycleBin};
pub use targets::{target_defs, PathSpec, Roots, Selector, TargetDef, TargetKind};

/// A group of files that can be cleaned, with its current size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupTarget {
    /// Stable id, e.g. "user_temp", "nvidia_shader_cache".
    pub id: String,
    pub name: String,
    pub description: String,
    pub risk: Risk,
    /// True when deletion skips the Recycle Bin and can't be undone in any way
    /// the user would expect (e.g. emptying the Recycle Bin itself).
    pub permanent: bool,
    /// Resolved folders that will be cleaned.
    pub paths: Vec<String>,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupReport {
    pub freed_bytes: u64,
    pub deleted_files: u64,
    /// Files in use or access-denied; left alone.
    pub skipped_files: u64,
    pub errors: Vec<String>,
}

/// What Autopilot cleans on its own (weekly). Leaves out shader caches
/// (deleting them only makes games stutter while they rebuild), the thumbnail
/// cache (rebuilt straight away), crash dumps (needed to diagnose crashes),
/// the Windows Update cache (moderate risk) and the Recycle Bin (permanent).
pub const AUTOPILOT_TARGETS: &[&str] =
    &["user_temp", "windows_temp", "delivery_optimization_cache", "error_reports"];

/// Measure every known target on this machine (read-only).
pub fn scan() -> Vec<CleanupTarget> {
    scan_with(&target_defs(&Roots::from_env()), &SystemRecycleBin)
}

/// Delete the contents of the given targets (never the folders themselves).
pub fn clean(ids: &[String]) -> CleanupReport {
    let roots = Roots::from_env();
    clean_with(
        &target_defs(&roots),
        &roots.protected(),
        ids,
        &SystemRecycleBin,
    )
}

/// Measure `defs` (read-only). Targets with nothing on disk are left out;
/// only the folders that exist are listed in `paths`.
pub fn scan_with(defs: &[TargetDef], recycle: &dyn RecycleBin) -> Vec<CleanupTarget> {
    let mut out = Vec::new();
    for def in defs {
        let (paths, total) = match &def.kind {
            TargetKind::Paths(specs) => {
                let mut total = Measure::default();
                let mut paths = Vec::new();
                for spec in specs.iter().filter(|s| spec_exists(s)) {
                    total.add(measure_spec(spec));
                    paths.push(spec.display());
                }
                if paths.is_empty() {
                    continue;
                }
                (paths, total)
            }
            TargetKind::RecycleBin => match recycle.query() {
                Some(m) => (vec!["Recycle Bin (all drives)".to_string()], m),
                None => continue,
            },
        };
        out.push(CleanupTarget {
            id: def.id.to_string(),
            name: def.name.to_string(),
            description: def.description.to_string(),
            risk: def.risk,
            permanent: def.permanent,
            paths,
            bytes: total.bytes,
            files: total.files,
        });
    }
    out
}

/// Clean the targets in `defs` whose id is in `ids`. Folders equal to (or
/// above) any of `protected` are refused. Unknown ids are reported as errors.
pub fn clean_with(
    defs: &[TargetDef],
    protected: &[PathBuf],
    ids: &[String],
    recycle: &dyn RecycleBin,
) -> CleanupReport {
    let mut report = CleanupReport::default();
    let mut done: Vec<&str> = Vec::new();
    for id in ids {
        if done.contains(&id.as_str()) {
            continue;
        }
        let Some(def) = defs.iter().find(|d| d.id == id) else {
            fsops::push_error(&mut report, format!("unknown cleanup target: {id}"));
            continue;
        };
        done.push(def.id);
        match &def.kind {
            TargetKind::Paths(specs) => {
                for spec in specs {
                    clean_spec(spec, protected, &mut report);
                }
            }
            TargetKind::RecycleBin => {
                let before = recycle.query().unwrap_or_default();
                if before.files == 0 && before.bytes == 0 {
                    continue; // already empty; the shell reports an error then
                }
                match recycle.empty() {
                    Ok(()) => {
                        report.freed_bytes += before.bytes;
                        report.deleted_files += before.files;
                    }
                    Err(e) => fsops::push_error(&mut report, e.to_string()),
                }
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::fs;
    use std::path::Path;

    fn write(path: &Path, bytes: usize) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, vec![7u8; bytes]).unwrap();
    }

    struct FakeBin {
        content: Cell<Measure>,
        emptied: Cell<u32>,
        fail: bool,
    }

    impl FakeBin {
        fn new(bytes: u64, files: u64) -> Self {
            FakeBin {
                content: Cell::new(Measure { bytes, files }),
                emptied: Cell::new(0),
                fail: false,
            }
        }
    }

    impl RecycleBin for FakeBin {
        fn query(&self) -> Option<Measure> {
            Some(self.content.get())
        }
        fn empty(&self) -> anyhow::Result<()> {
            if self.fail {
                anyhow::bail!("fake failure");
            }
            self.emptied.set(self.emptied.get() + 1);
            self.content.set(Measure::default());
            Ok(())
        }
    }

    fn fake_roots(base: &Path) -> Roots {
        let r = Roots {
            temp: Some(base.join("user").join("Temp")),
            windir: Some(base.join("Windows")),
            local_appdata: Some(base.join("user").join("AppData").join("Local")),
            local_appdata_low: Some(base.join("user").join("AppData").join("LocalLow")),
            program_data: Some(base.join("ProgramData")),
            user_profile: Some(base.join("user")),
            extra_protected: vec![],
        };
        fs::create_dir_all(base.join("Windows")).unwrap();
        r
    }

    fn ids(targets: &[CleanupTarget]) -> Vec<&str> {
        targets.iter().map(|t| t.id.as_str()).collect()
    }

    /// Create a directory junction with `mklink /J` (no privilege needed).
    fn make_junction(link: &Path, target: &Path) -> bool {
        let fix = |p: &Path| p.to_string_lossy().replace('/', "\\");
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(fix(link))
            .arg(fix(target))
            .output()
            .map(|o| {
                if !o.status.success() {
                    eprintln!(
                        "mklink failed: {} {}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    );
                }
                o.status.success()
            })
            .unwrap_or_else(|e| {
                eprintln!("mklink failed to start: {e}");
                false
            })
    }

    #[test]
    fn autopilot_targets_are_safe_and_not_permanent() {
        let tmp = tempfile::tempdir().unwrap();
        let defs = target_defs(&fake_roots(tmp.path()));
        for id in AUTOPILOT_TARGETS {
            let def = defs
                .iter()
                .find(|d| d.id == *id)
                .unwrap_or_else(|| panic!("AUTOPILOT_TARGETS lists unknown target {id}"));
            assert_eq!(def.risk, Risk::Safe, "{id}");
            assert!(!def.permanent, "{id}");
        }
        for never in ["recycle_bin", "directx_shader_cache", "nvidia_shader_cache", "amd_shader_cache", "crash_dumps"] {
            assert!(!AUTOPILOT_TARGETS.contains(&never), "{never} must not be cleaned automatically");
        }
    }

    #[test]
    fn measure_counts_nested_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("t");
        write(&root.join("a.bin"), 100);
        write(&root.join("sub/b.bin"), 50);
        write(&root.join("sub/deeper/c.bin"), 25);
        fs::create_dir_all(root.join("empty")).unwrap();
        assert_eq!(
            measure_path(&root),
            Measure {
                bytes: 175,
                files: 3
            }
        );
        assert_eq!(measure_path(&tmp.path().join("missing")), Measure::default());
    }

    #[test]
    fn clean_removes_contents_but_keeps_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("t");
        write(&root.join("a.bin"), 100);
        write(&root.join("sub/b.bin"), 50);
        write(&root.join("sub/deeper/c.bin"), 25);
        fs::create_dir_all(root.join("empty/nested")).unwrap();
        let mut r = CleanupReport::default();
        clean_path(&root, &mut r);
        assert_eq!(r.freed_bytes, 175);
        assert_eq!(r.deleted_files, 3);
        assert_eq!(r.skipped_files, 0);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(root.is_dir(), "root folder must survive");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn readonly_files_are_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("t");
        let f = root.join("ro.txt");
        write(&f, 10);
        let mut p = fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&f, p).unwrap();
        let mut r = CleanupReport::default();
        clean_path(&root, &mut r);
        assert_eq!(r.deleted_files, 1);
        assert!(!f.exists());
    }

    #[cfg(windows)]
    #[test]
    fn files_in_use_are_skipped() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("t");
        let locked = root.join("sub/locked.bin");
        write(&locked, 40);
        write(&root.join("free.bin"), 60);
        // No sharing at all: deletion must fail with a sharing violation.
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .unwrap();
        let mut r = CleanupReport::default();
        clean_path(&root, &mut r);
        assert_eq!(r.deleted_files, 1);
        assert_eq!(r.freed_bytes, 60);
        assert_eq!(r.skipped_files, 1);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(locked.exists());
        assert!(root.join("sub").is_dir(), "non-empty subfolder stays");
        drop(handle);
    }

    #[cfg(windows)]
    #[test]
    fn junctions_are_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("t");
        let outside = tmp.path().join("outside");
        write(&outside.join("precious.txt"), 1000);
        write(&outside.join("deep/precious2.txt"), 1000);
        write(&root.join("junk.bin"), 5);
        fs::create_dir_all(root.join("sub")).unwrap();
        if !make_junction(&root.join("sub/link"), &outside) {
            eprintln!("mklink /J unavailable; skipping");
            return;
        }
        assert!(root.join("sub/link/precious.txt").exists());

        assert_eq!(measure_path(&root), Measure { bytes: 5, files: 1 });

        let mut r = CleanupReport::default();
        clean_path(&root, &mut r);
        assert_eq!(r.freed_bytes, 5);
        assert!(outside.join("precious.txt").exists(), "junction target touched");
        assert!(outside.join("deep/precious2.txt").exists());
        assert!(!root.join("sub/link").exists(), "the link itself is removed");
    }

    #[cfg(windows)]
    #[test]
    fn root_that_is_a_junction_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        write(&outside.join("precious.txt"), 10);
        let link = tmp.path().join("cache");
        if !make_junction(&link, &outside) {
            return;
        }
        assert!(!is_real_dir(&link));
        assert_eq!(measure_path(&link), Measure::default());
        let mut r = CleanupReport::default();
        clean_path(&link, &mut r);
        assert_eq!(r.deleted_files, 0);
        assert!(outside.join("precious.txt").exists());
    }

    #[cfg(windows)]
    #[test]
    fn file_symlinks_are_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("t");
        fs::create_dir_all(&root).unwrap();
        let outside = tmp.path().join("precious.txt");
        write(&outside, 10);
        let link = root.join("link.txt");
        if std::os::windows::fs::symlink_file(&outside, &link).is_err() {
            eprintln!("symlink privilege unavailable; skipping");
            return;
        }
        let mut r = CleanupReport::default();
        clean_path(&root, &mut r);
        assert!(outside.exists());
        assert_eq!(fs::read(&outside).unwrap().len(), 10);
        assert!(fs::symlink_metadata(&link).is_err());
    }

    #[test]
    fn file_selectors_only_touch_matching_top_level_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Explorer");
        write(&dir.join("thumbcache_256.db"), 30);
        write(&dir.join("ThumbCache_idx.DB"), 20);
        write(&dir.join("iconcache_16.db"), 5);
        write(&dir.join("sub/thumbcache_x.db"), 7);
        let spec = PathSpec {
            dir: dir.clone(),
            select: Selector::TopLevelFiles {
                prefix: "thumbcache_",
                suffix: ".db",
            },
        };
        assert!(spec_exists(&spec));
        assert_eq!(measure_spec(&spec), Measure { bytes: 50, files: 2 });
        let mut r = CleanupReport::default();
        clean_spec(&spec, &[], &mut r);
        assert_eq!(r.deleted_files, 2);
        assert!(dir.join("iconcache_16.db").exists());
        assert!(dir.join("sub/thumbcache_x.db").exists());
        assert!(!spec_exists(&spec), "nothing left to clean");

        let win = tmp.path().join("Windows");
        write(&win.join("memory.dmp"), 9);
        write(&win.join("MEMORY.DMP.keep"), 9);
        write(&win.join("notepad.exe"), 9);
        let dump = PathSpec {
            dir: win.clone(),
            select: Selector::File("MEMORY.DMP"),
        };
        assert_eq!(measure_spec(&dump), Measure { bytes: 9, files: 1 });
        let mut r = CleanupReport::default();
        clean_spec(&dump, &[], &mut r);
        assert_eq!(r.deleted_files, 1);
        assert!(win.join("MEMORY.DMP.keep").exists());
        assert!(win.join("notepad.exe").exists());
    }

    #[test]
    fn unsafe_roots_are_detected_without_touching_them() {
        let protected = vec![
            PathBuf::from(r"C:\Windows"),
            PathBuf::from(r"C:\Users\Someone"),
        ];
        assert!(unsafe_root_reason(Path::new(r"C:\"), &protected).is_some());
        assert!(unsafe_root_reason(Path::new(r"D:\"), &protected).is_some());
        assert!(unsafe_root_reason(Path::new(r"c:\windows\"), &protected).is_some());
        assert!(unsafe_root_reason(Path::new(r"C:\Users"), &protected).is_some());
        assert!(unsafe_root_reason(Path::new(r"relative\dir"), &protected).is_some());
        assert!(unsafe_root_reason(Path::new(r"C:\Windows\Temp\..\.."), &protected).is_some());
        assert!(unsafe_root_reason(Path::new(r"C:\Windows\Temp"), &protected).is_none());
        assert!(
            unsafe_root_reason(Path::new(r"C:\Users\Someone\AppData\Local\Temp"), &protected)
                .is_none()
        );
    }

    #[test]
    fn clean_refuses_protected_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        write(&home.join("Documents/thesis.docx"), 100);
        let defs = vec![TargetDef {
            id: "bad",
            name: "bad",
            description: "",
            risk: Risk::Safe,
            permanent: false,
            kind: TargetKind::Paths(vec![PathSpec::contents(tmp.path())]),
        }];
        let r = clean_with(&defs, std::slice::from_ref(&home), &["bad".into()], &FakeBin::new(0, 0));
        assert_eq!(r.deleted_files, 0);
        assert_eq!(r.errors.len(), 1);
        assert!(home.join("Documents/thesis.docx").exists());
    }

    #[test]
    fn scan_lists_only_existing_targets_and_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = fake_roots(tmp.path());
        let la = roots.local_appdata.clone().unwrap();
        write(&roots.temp.clone().unwrap().join("x.tmp"), 10);
        write(&la.join("NVIDIA/DXCache/a.bin"), 20);
        write(&la.join("NVIDIA/GLCache/b.bin"), 30);
        write(&la.join("Microsoft/Windows/Explorer/thumbcache_1.db"), 4);
        let bin = FakeBin::new(123, 2);

        let targets = scan_with(&target_defs(&roots), &bin);
        assert_eq!(
            ids(&targets),
            ["user_temp", "nvidia_shader_cache", "thumbnail_cache", "recycle_bin"]
        );
        let nv = &targets[1];
        assert_eq!(nv.bytes, 50);
        assert_eq!(nv.files, 2);
        assert_eq!(nv.paths.len(), 2, "only existing folders are listed");
        let rb = targets.last().unwrap();
        assert!(rb.permanent);
        assert_eq!((rb.bytes, rb.files), (123, 2));
        assert!(targets.iter().filter(|t| t.id != "recycle_bin").all(|t| !t.permanent));
        // Scan is read-only.
        assert!(la.join("NVIDIA/DXCache/a.bin").exists());
        assert_eq!(bin.emptied.get(), 0);
    }

    #[test]
    fn all_known_targets_resolve() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = fake_roots(tmp.path());
        let defs = target_defs(&roots);
        let mut seen = Vec::new();
        for d in &defs {
            assert!(!seen.contains(&d.id), "duplicate id {}", d.id);
            seen.push(d.id);
            if let TargetKind::Paths(specs) = &d.kind {
                assert!(!specs.is_empty(), "{} has no paths", d.id);
                for s in specs {
                    assert!(s.dir.starts_with(tmp.path()), "{} escapes roots", d.id);
                    assert!(
                        unsafe_root_reason(&s.dir, &roots.protected()).is_none()
                            || s.select != Selector::Contents,
                        "{} would be refused",
                        d.id
                    );
                }
            }
        }
        for id in [
            "user_temp",
            "windows_temp",
            "directx_shader_cache",
            "nvidia_shader_cache",
            "amd_shader_cache",
            "windows_update_cache",
            "delivery_optimization_cache",
            "error_reports",
            "thumbnail_cache",
            "crash_dumps",
            "recycle_bin",
        ] {
            assert!(seen.contains(&id), "missing {id}");
        }
    }

    #[test]
    fn user_temp_equal_to_windows_temp_is_listed_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut roots = fake_roots(tmp.path());
        roots.temp = Some(tmp.path().join("WINDOWS").join("temp"));
        write(&tmp.path().join("Windows/Temp/a.tmp"), 3);
        let targets = scan_with(&target_defs(&roots), &FakeBin::new(0, 0));
        assert_eq!(ids(&targets), ["windows_temp", "recycle_bin"]);
    }

    #[test]
    fn clean_with_cleans_selected_targets_only() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = fake_roots(tmp.path());
        let temp = roots.temp.clone().unwrap();
        let la = roots.local_appdata.clone().unwrap();
        write(&temp.join("a/b.tmp"), 10);
        write(&la.join("D3DSCache/x/y.bin"), 20);
        let bin = FakeBin::new(500, 3);
        let defs = target_defs(&roots);

        let r = clean_with(
            &defs,
            &roots.protected(),
            &["user_temp".into(), "user_temp".into(), "nope".into()],
            &bin,
        );
        assert_eq!(r.deleted_files, 1);
        assert_eq!(r.freed_bytes, 10);
        assert_eq!(r.errors, vec!["unknown cleanup target: nope".to_string()]);
        assert!(temp.is_dir());
        assert!(la.join("D3DSCache/x/y.bin").exists());
        assert_eq!(bin.emptied.get(), 0);

        let r = clean_with(
            &defs,
            &roots.protected(),
            &["directx_shader_cache".into(), "recycle_bin".into()],
            &bin,
        );
        assert_eq!(r.deleted_files, 4);
        assert_eq!(r.freed_bytes, 520);
        assert!(la.join("D3DSCache").is_dir());
        assert_eq!(bin.emptied.get(), 1);

        // Empty bin: nothing to do, no shell call.
        let r = clean_with(&defs, &roots.protected(), &["recycle_bin".into()], &bin);
        assert_eq!(r, CleanupReport::default());
        assert_eq!(bin.emptied.get(), 1);
    }

    #[test]
    fn recycle_bin_failure_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = fake_roots(tmp.path());
        let mut bin = FakeBin::new(10, 1);
        bin.fail = true;
        let r = clean_with(&target_defs(&roots), &[], &["recycle_bin".into()], &bin);
        assert_eq!(r.freed_bytes, 0);
        assert_eq!(r.errors.len(), 1);
    }

    #[test]
    fn types_serialize_snake_case() {
        let v = serde_json::to_value(CleanupReport::default()).unwrap();
        assert!(v.get("freed_bytes").is_some() && v.get("skipped_files").is_some());
        let tmp = tempfile::tempdir().unwrap();
        let t = &scan_with(&target_defs(&fake_roots(tmp.path())), &FakeBin::new(1, 1))[0];
        let v = serde_json::to_value(t).unwrap();
        assert_eq!(v["id"], "recycle_bin");
        assert_eq!(v["risk"], "safe");
        assert_eq!(v["permanent"], true);
    }

    /// Read-only sanity check of the real machine. Run with `--ignored`.
    #[test]
    #[ignore]
    fn real_scan_smoke() {
        for t in scan() {
            println!(
                "{:<28} {:>12} bytes {:>8} files  {:?}",
                t.id, t.bytes, t.files, t.paths
            );
        }
    }
}
