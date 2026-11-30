//! The list of known cleanup targets, resolved against a set of base folders.
//!
//! The base folders come from [`Roots`], which is normally read from the
//! environment but can be built by hand (tests point every root at a temp dir).

use std::path::{Path, PathBuf};

use leantune_core::model::Risk;

/// Base folders the targets are resolved against. Any of them may be missing,
/// in which case the targets under it are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roots {
    /// `%TEMP%` of the current user.
    pub temp: Option<PathBuf>,
    /// `%SystemRoot%`, e.g. `C:\Windows`.
    pub windir: Option<PathBuf>,
    /// `%LOCALAPPDATA%`.
    pub local_appdata: Option<PathBuf>,
    /// `%USERPROFILE%\AppData\LocalLow`.
    pub local_appdata_low: Option<PathBuf>,
    /// `%ProgramData%`.
    pub program_data: Option<PathBuf>,
    /// `%USERPROFILE%`.
    pub user_profile: Option<PathBuf>,
    /// Extra folders that must never be cleaned wholesale (e.g. Program Files).
    pub extra_protected: Vec<PathBuf>,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl Roots {
    /// Read the base folders from the environment of the current process.
    pub fn from_env() -> Roots {
        let user_profile = env_path("USERPROFILE");
        let local_appdata = env_path("LOCALAPPDATA");
        let local_appdata_low = user_profile
            .as_ref()
            .map(|p| p.join("AppData").join("LocalLow"))
            .or_else(|| {
                local_appdata
                    .as_ref()
                    .and_then(|p| p.parent().map(|parent| parent.join("LocalLow")))
            });
        let mut extra_protected = Vec::new();
        for name in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "APPDATA"] {
            if let Some(p) = env_path(name) {
                extra_protected.push(p);
            }
        }
        Roots {
            temp: env_path("TEMP")
                .or_else(|| env_path("TMP"))
                .or_else(|| Some(std::env::temp_dir())),
            windir: env_path("SystemRoot").or_else(|| env_path("windir")),
            local_appdata,
            local_appdata_low,
            program_data: env_path("ProgramData"),
            user_profile,
            extra_protected,
        }
    }

    /// Folders that are never cleaned as a whole, nor any of their ancestors.
    /// Guards against a broken environment variable (e.g. `TEMP=C:\`) turning
    /// a cleanup into a disaster.
    pub fn protected(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        if let Some(w) = &self.windir {
            out.push(w.clone());
            out.push(w.join("System32"));
            out.push(w.join("SoftwareDistribution"));
        }
        for p in [&self.local_appdata, &self.local_appdata_low, &self.program_data]
            .into_iter()
            .flatten()
        {
            out.push(p.clone());
        }
        if let Some(u) = &self.user_profile {
            out.push(u.clone());
            out.push(u.join("Desktop"));
            out.push(u.join("Documents"));
            out.push(u.join("Downloads"));
        }
        out.extend(self.extra_protected.iter().cloned());
        out
    }
}

/// Which entries of a folder a target removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selector {
    /// Everything inside the folder, recursively (the folder itself stays).
    Contents,
    /// Files directly in the folder whose name starts with `prefix` and ends
    /// with `suffix` (case-insensitive). No recursion.
    TopLevelFiles {
        prefix: &'static str,
        suffix: &'static str,
    },
    /// One file directly in the folder (case-insensitive name).
    File(&'static str),
}

/// A folder plus what to remove from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSpec {
    pub dir: PathBuf,
    pub select: Selector,
}

impl PathSpec {
    pub fn contents(dir: impl Into<PathBuf>) -> PathSpec {
        PathSpec {
            dir: dir.into(),
            select: Selector::Contents,
        }
    }

    /// Human-readable form shown in the UI.
    pub fn display(&self) -> String {
        match self.select {
            Selector::Contents => self.dir.display().to_string(),
            Selector::TopLevelFiles { prefix, suffix } => self
                .dir
                .join(format!("{prefix}*{suffix}"))
                .display()
                .to_string(),
            Selector::File(name) => self.dir.join(name).display().to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetKind {
    Paths(Vec<PathSpec>),
    /// The Recycle Bin of every drive, emptied through the shell.
    RecycleBin,
}

/// A cleanup target before it is measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub risk: Risk,
    pub permanent: bool,
    pub kind: TargetKind,
}

fn under(base: &Option<PathBuf>, rel: &[&str]) -> Option<PathBuf> {
    base.as_ref().map(|b| {
        let mut p = b.clone();
        for part in rel {
            p.push(part);
        }
        p
    })
}

fn contents(paths: impl IntoIterator<Item = Option<PathBuf>>) -> TargetKind {
    TargetKind::Paths(paths.into_iter().flatten().map(PathSpec::contents).collect())
}

/// Case-insensitive path key for comparisons.
pub(crate) fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    s.trim_end_matches('\\').to_string()
}

/// Every known target, resolved against `roots`. Targets are not checked for
/// existence here; see [`crate::scan_with`].
pub fn target_defs(roots: &Roots) -> Vec<TargetDef> {
    let la = &roots.local_appdata;
    let lal = &roots.local_appdata_low;
    let pd = &roots.program_data;
    let win = &roots.windir;

    let windows_temp = under(win, &["Temp"]);
    // If %TEMP% points at the Windows temp folder (e.g. when running as
    // SYSTEM), only list it once.
    let user_temp = roots
        .temp
        .clone()
        .filter(|t| windows_temp.as_ref().map(|w| path_key(w)) != Some(path_key(t)));

    let mut defs = vec![
        TargetDef {
            id: "user_temp",
            name: "Temporary files (user)",
            description: "Files programs left in your temp folder. Files that are still in use are skipped.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([user_temp]),
        },
        TargetDef {
            id: "windows_temp",
            name: "Temporary files (Windows)",
            description: "Leftovers from installers and system components in the Windows temp folder. Files in use are skipped.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([windows_temp]),
        },
        TargetDef {
            id: "directx_shader_cache",
            name: "DirectX shader cache",
            description: "Compiled shaders kept by Windows. They are rebuilt as needed; games may stutter briefly the first time they run afterwards.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([under(la, &["D3DSCache"])]),
        },
        TargetDef {
            id: "nvidia_shader_cache",
            name: "NVIDIA shader cache",
            description: "Shaders compiled by the NVIDIA driver. Rebuilt automatically; expect a little stutter on the first run of each game.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([
                under(la, &["NVIDIA", "DXCache"]),
                under(la, &["NVIDIA", "GLCache"]),
                under(lal, &["NVIDIA", "PerDriverVersion", "DXCache"]),
                under(lal, &["NVIDIA", "PerDriverVersion", "GLCache"]),
                under(pd, &["NVIDIA Corporation", "NV_Cache"]),
            ]),
        },
        TargetDef {
            id: "amd_shader_cache",
            name: "AMD shader cache",
            description: "Shaders compiled by the AMD driver. Rebuilt automatically; expect a little stutter on the first run of each game.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([
                under(la, &["AMD", "DxCache"]),
                under(la, &["AMD", "DxcCache"]),
                under(la, &["AMD", "VkCache"]),
                under(la, &["AMD", "GLCache"]),
            ]),
        },
        TargetDef {
            id: "windows_update_cache",
            name: "Windows Update downloads",
            description: "Update files Windows already downloaded. Updates that are not installed yet will be downloaded again.",
            risk: Risk::Moderate,
            permanent: false,
            kind: contents([under(win, &["SoftwareDistribution", "Download"])]),
        },
        TargetDef {
            id: "delivery_optimization_cache",
            name: "Delivery Optimization cache",
            description: "Copies of updates and Store apps kept to share with other PCs. Windows downloads them again if it needs them.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([
                under(
                    win,
                    &[
                        "ServiceProfiles",
                        "NetworkService",
                        "AppData",
                        "Local",
                        "Microsoft",
                        "Windows",
                        "DeliveryOptimization",
                        "Cache",
                    ],
                ),
                under(win, &["SoftwareDistribution", "DeliveryOptimization"]),
            ]),
        },
        TargetDef {
            id: "error_reports",
            name: "Windows error reports",
            description: "Problem reports already sent to Microsoft or waiting to be sent. Only useful when troubleshooting a crash.",
            risk: Risk::Safe,
            permanent: false,
            kind: contents([
                under(pd, &["Microsoft", "Windows", "WER", "ReportArchive"]),
                under(pd, &["Microsoft", "Windows", "WER", "ReportQueue"]),
                under(pd, &["Microsoft", "Windows", "WER", "Temp"]),
                under(la, &["Microsoft", "Windows", "WER", "ReportArchive"]),
                under(la, &["Microsoft", "Windows", "WER", "ReportQueue"]),
            ]),
        },
        TargetDef {
            id: "thumbnail_cache",
            name: "Thumbnail cache",
            description: "Picture and video previews File Explorer keeps. They are recreated when you browse folders. Files Explorer has open are skipped.",
            risk: Risk::Safe,
            permanent: false,
            kind: TargetKind::Paths(
                under(la, &["Microsoft", "Windows", "Explorer"])
                    .map(|dir| PathSpec {
                        dir,
                        select: Selector::TopLevelFiles {
                            prefix: "thumbcache_",
                            suffix: ".db",
                        },
                    })
                    .into_iter()
                    .collect(),
            ),
        },
        TargetDef {
            id: "crash_dumps",
            name: "Crash dumps",
            description: "Memory dumps written when Windows or a program crashed. Only useful for diagnosing those crashes.",
            risk: Risk::Safe,
            permanent: false,
            kind: TargetKind::Paths(
                [
                    under(win, &["Minidump"]).map(PathSpec::contents),
                    under(win, &["LiveKernelReports"]).map(PathSpec::contents),
                    win.clone().map(|dir| PathSpec {
                        dir,
                        select: Selector::File("MEMORY.DMP"),
                    }),
                    under(la, &["CrashDumps"]).map(PathSpec::contents),
                ]
                .into_iter()
                .flatten()
                .collect(),
            ),
        },
        TargetDef {
            id: "recycle_bin",
            name: "Recycle Bin",
            description: "Empties the Recycle Bin on every drive. Deleted items cannot be restored afterwards.",
            risk: Risk::Safe,
            permanent: true,
            kind: TargetKind::RecycleBin,
        },
    ];

    // Drop duplicate folders across targets (first one wins) so nothing is
    // measured twice.
    let mut seen: Vec<(String, Selector)> = Vec::new();
    for def in &mut defs {
        if let TargetKind::Paths(specs) = &mut def.kind {
            specs.retain(|s| {
                let key = (path_key(&s.dir), s.select);
                if seen.contains(&key) {
                    false
                } else {
                    seen.push(key);
                    true
                }
            });
        }
    }
    defs
}
