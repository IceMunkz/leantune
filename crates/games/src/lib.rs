//! Game settings: a game's own graphics settings, set for the highest FPS.
//!
//! Most of the FPS a tuning app can find is in the game's own graphics
//! menu: shadows, effects, post processing and V-Sync. This crate finds the
//! settings file each supported game keeps on disk (see `games.toml`), shows
//! the current values next to the "Highest FPS" ones, and changes the ones
//! you pick. It never touches the game itself, only the same settings file
//! the game's menu writes, and only keys that are already in it.
//!
//! The values a change replaced are returned so the caller can keep them and
//! put exactly those back later ([`restore`]).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub mod format;

pub use format::Format;

const GAMES_TOML: &str = include_str!("../games.toml");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingDef {
    pub key: String,
    pub label: String,
    /// The "Highest FPS" value, written as the file writes it.
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GameDef {
    pub id: String,
    pub name: String,
    pub format: Format,
    pub paths: Vec<String>,
    #[serde(default)]
    pub processes: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
    pub settings: Vec<SettingDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnrealGame {
    pub folder: String,
    pub name: String,
    #[serde(default)]
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Unreal {
    #[serde(default)]
    pub note: Option<String>,
    pub settings: Vec<SettingDef>,
    #[serde(default)]
    pub game: Vec<UnrealGame>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Defs {
    pub game: Vec<GameDef>,
    pub unreal: Unreal,
}

pub fn builtin() -> Result<Defs> {
    toml::from_str(GAMES_TOML).context("games.toml")
}

/// Where to look: environment variables and Steam library folders.
pub trait Env {
    fn var(&self, name: &str) -> Option<String>;
    /// Steam's install folder first, then every other library folder.
    fn steam_libraries(&self) -> Vec<PathBuf>;
}

/// The real environment.
pub struct OsEnv;

impl Env for OsEnv {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }
    fn steam_libraries(&self) -> Vec<PathBuf> {
        let pf86 = self.var("ProgramFiles(x86)").unwrap_or_else(|| r"C:\Program Files (x86)".into());
        let root = PathBuf::from(pf86).join("Steam");
        let mut out = vec![root.clone()];
        if let Ok(vdf) = std::fs::read_to_string(root.join(r"steamapps\libraryfolders.vdf")) {
            for p in library_paths(&vdf) {
                let p = PathBuf::from(p);
                if !out.iter().any(|o| o.as_os_str().eq_ignore_ascii_case(p.as_os_str())) {
                    out.push(p);
                }
            }
        }
        out
    }
}

/// The `"path"` entries of Steam's `libraryfolders.vdf`.
pub fn library_paths(vdf: &str) -> Vec<String> {
    vdf.lines()
        .filter_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix("\"path\"")?.trim();
            let v = rest.strip_prefix('"')?.strip_suffix('"')?;
            Some(v.replace(r"\\", r"\"))
        })
        .collect()
}

/// Expand `%VAR%` and `{steam}`, then match `*` folder segments. Returns the
/// files that exist.
pub fn expand(pattern: &str, env: &dyn Env) -> Vec<PathBuf> {
    let mut s = pattern.to_string();
    while let Some(a) = s.find('%') {
        let Some(len) = s[a + 1..].find('%') else { break };
        let name = &s[a + 1..a + 1 + len];
        let Some(v) = env.var(name) else { return Vec::new() };
        s = format!("{}{}{}", &s[..a], v, &s[a + 2 + len..]);
    }
    let bases: Vec<String> = if s.contains("{steam}") {
        env.steam_libraries().iter().map(|l| s.replace("{steam}", &l.to_string_lossy())).collect()
    } else {
        vec![s]
    };
    let mut out = Vec::new();
    for b in bases {
        let segs: Vec<&str> = b.split(['\\', '/']).filter(|x| !x.is_empty()).collect();
        let Some((first, rest)) = segs.split_first() else { continue };
        let start = if first.ends_with(':') { PathBuf::from(format!("{first}\\")) } else { PathBuf::from(first) };
        walk(start, rest, &mut out);
    }
    out
}

fn walk(at: PathBuf, rest: &[&str], out: &mut Vec<PathBuf>) {
    let Some((seg, more)) = rest.split_first() else {
        if at.is_file() {
            out.push(at);
        }
        return;
    };
    if *seg == "*" {
        let Ok(rd) = std::fs::read_dir(&at) else { return };
        let mut dirs: Vec<PathBuf> = rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
        dirs.sort();
        for d in dirs {
            walk(d, more, out);
        }
    } else {
        walk(at.join(seg), more, out);
    }
}

/// One game's settings file found on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// `<game id>:<path, lower-case>`, stable across scans.
    pub id: String,
    pub game_id: String,
    pub name: String,
    pub path: PathBuf,
    pub format: Format,
    pub processes: Vec<String>,
    pub note: Option<String>,
    pub settings: Vec<SettingDef>,
}

fn found_id(game_id: &str, path: &Path) -> String {
    format!("{game_id}:{}", path.to_string_lossy().to_lowercase())
}

/// Every supported game's settings file on this PC.
pub fn find(defs: &Defs, env: &dyn Env) -> Vec<Found> {
    let mut out = Vec::new();
    for g in &defs.game {
        for pattern in &g.paths {
            for path in expand(pattern, env) {
                out.push(Found {
                    id: found_id(&g.id, &path),
                    game_id: g.id.clone(),
                    name: g.name.clone(),
                    path,
                    format: g.format,
                    processes: g.processes.clone(),
                    note: g.note.clone(),
                    settings: g.settings.clone(),
                });
            }
        }
    }
    // Unreal Engine games: %LOCALAPPDATA%\<project>\Saved\Config\Windows*\GameUserSettings.ini
    if let Some(local) = env.var("LOCALAPPDATA") {
        let Ok(rd) = std::fs::read_dir(&local) else { return out };
        let mut projects: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        projects.sort();
        for project in projects {
            let folder = project.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let Ok(cfg) = std::fs::read_dir(project.join(r"Saved\Config")) else { continue };
            let mut platforms: Vec<PathBuf> = cfg
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().starts_with("windows")))
                .collect();
            platforms.sort();
            for platform in platforms {
                let path = platform.join("GameUserSettings.ini");
                if !path.is_file() {
                    continue;
                }
                let known = defs.unreal.game.iter().find(|u| u.folder.eq_ignore_ascii_case(&folder));
                let processes = match known {
                    Some(u) if !u.processes.is_empty() => u.processes.clone(),
                    _ => vec![format!("{folder}-Win64-Shipping.exe"), format!("{folder}.exe")],
                };
                let game_id = format!("unreal.{}", folder.to_lowercase());
                out.push(Found {
                    id: found_id(&game_id, &path),
                    game_id,
                    name: known.map(|u| u.name.clone()).unwrap_or_else(|| folder.clone()),
                    path,
                    format: Format::Ini,
                    processes,
                    note: defs.unreal.note.clone(),
                    settings: defs.unreal.settings.clone(),
                });
            }
        }
    }
    out
}

/// A setting as it is in the file now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingState {
    pub key: String,
    pub label: String,
    pub current: String,
    pub target: String,
    pub at_target: bool,
}

/// The preset's settings that this file has, with their current values.
/// Settings the file doesn't have are left out.
pub fn read_settings(found: &Found, text: &str) -> Vec<SettingState> {
    found
        .settings
        .iter()
        .filter_map(|s| {
            let current = format::get(found.format, text, &s.key)?;
            Some(SettingState {
                at_target: format::same_value(&current, &s.value),
                key: s.key.clone(),
                label: s.label.clone(),
                target: s.value.clone(),
                current,
            })
        })
        .collect()
}

/// A value replaced by [`apply`]: put it back with [`restore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaced {
    pub key: String,
    pub original: String,
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    // Some games write UTF-8 with a BOM; keep it out of the parse and put it back.
    String::from_utf8(bytes).with_context(|| format!("{} isn't a text file Leantune can edit", path.display()))
}

fn write_text(path: &Path, text: &str) -> Result<()> {
    if std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        bail!("{} is read-only (set that way so the game can't change it); clear Read-only in its Properties first", path.display());
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".leantune.tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

/// Set the picked preset settings (by key). Returns what each replaced.
/// Keys the file doesn't have, or that are already at the preset value, are
/// skipped.
pub fn apply(found: &Found, keys: &[String]) -> Result<Vec<Replaced>> {
    let mut text = read_text(&found.path)?;
    let mut replaced = Vec::new();
    for s in found.settings.iter().filter(|s| keys.contains(&s.key)) {
        let Some(current) = format::get(found.format, &text, &s.key) else { continue };
        if format::same_value(&current, &s.value) {
            continue;
        }
        let Some(next) = format::set(found.format, &text, &s.key, &s.value) else { continue };
        text = next;
        replaced.push(Replaced { key: s.key.clone(), original: current });
    }
    if !replaced.is_empty() {
        write_text(&found.path, &text)?;
    }
    Ok(replaced)
}

/// Put back the values [`apply`] replaced. Keys the file no longer has are
/// skipped.
pub fn restore(path: &Path, format: Format, replaced: &[Replaced]) -> Result<()> {
    let mut text = read_text(path)?;
    let mut changed = false;
    for r in replaced {
        if let Some(next) = format::set(format, &text, &r.key, &r.original) {
            changed |= next != text;
            text = next;
        }
    }
    if changed {
        write_text(path, &text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct TestEnv {
        vars: HashMap<String, String>,
        steam: Vec<PathBuf>,
    }
    impl Env for TestEnv {
        fn var(&self, name: &str) -> Option<String> {
            self.vars.get(name).cloned()
        }
        fn steam_libraries(&self) -> Vec<PathBuf> {
            self.steam.clone()
        }
    }

    #[test]
    fn builtin_defs_follow_the_rules() {
        let d = builtin().unwrap();
        assert!(d.game.len() >= 5);
        let mut ids = std::collections::HashSet::new();
        for g in &d.game {
            assert!(ids.insert(g.id.clone()), "duplicate game id {}", g.id);
            assert!(!g.processes.is_empty(), "{} needs process names", g.id);
            for s in &g.settings {
                assert!(format::key_is_valid(g.format, &s.key), "{}: bad key {}", g.id, s.key);
            }
        }
        let all = d.game.iter().flat_map(|g| g.settings.iter()).chain(&d.unreal.settings);
        for s in all {
            // The setting's own name (an ini key's section is ignored).
            let k = s.key.rsplit(']').next().unwrap_or(&s.key).to_lowercase().replace(['_', '-', ' '], "");
            // Never touches what changes how far or clearly you see.
            for banned in ["texture", "resolution", "viewdistance", "drawdistance", "fov", "antialias", "visibility", "renderscale"] {
                assert!(!k.contains(banned), "{} lowers {banned}", s.key);
            }
            // Never forces upscaling, frame generation or vendor features on.
            for banned in [
                "dlss", "dlaa", "fsr", "xess", "upscal", "superres", "supersampl", "framegen", "reflex", "lowlatency",
                "antilag", "sharpen", "imagescal", "nis", "scaling",
            ] {
                assert!(!k.contains(banned), "{} is an upscaling or vendor feature ({banned})", s.key);
            }
            // Only ever turns things down or off.
            let v = s.value.trim().trim_matches('"').to_lowercase();
            assert!(["0", "false", "off"].contains(&v.as_str()), "{} = {} turns something on", s.key, s.value);
        }
    }

    #[test]
    fn library_folders() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"E:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(library_paths(vdf), vec![r"C:\Program Files (x86)\Steam", r"E:\SteamLibrary"]);
    }

    #[test]
    fn finds_named_and_unreal_games() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let steam = root.join("Steam");
        let cfg = steam.join(r"userdata\123\730\local\cfg");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join("cs2_video.txt"), "\"video.cfg\"\n{\n\t\"setting.mat_vsync\"\t\t\"1\"\n}\n").unwrap();
        let local = root.join("Local");
        let ue = local.join(r"Marvel\Saved\Config\Windows");
        std::fs::create_dir_all(&ue).unwrap();
        std::fs::write(ue.join("GameUserSettings.ini"), "[ScalabilityGroups]\nsg.ShadowQuality=3\n").unwrap();
        let other = local.join(r"SomeGame\Saved\Config\WindowsClient");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("GameUserSettings.ini"), "[ScalabilityGroups]\nsg.ShadowQuality=3\n").unwrap();
        std::fs::create_dir_all(local.join(r"NotAGame\Saved")).unwrap();

        let env = TestEnv {
            vars: [("LOCALAPPDATA".to_string(), local.to_string_lossy().into_owned())].into(),
            steam: vec![steam.clone()],
        };
        let found = find(&builtin().unwrap(), &env);
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["Counter-Strike 2", "Marvel Rivals", "SomeGame"]);
        assert_eq!(found[2].processes, vec!["SomeGame-Win64-Shipping.exe", "SomeGame.exe"]);
        // A missing %VAR% matches nothing rather than a relative path.
        assert!(expand(r"%NOPE%\x.ini", &env).is_empty());
    }

    #[test]
    fn apply_and_restore_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("GameUserSettings.ini");
        let original = "[ScalabilityGroups]\r\nsg.ShadowQuality=3\r\nsg.TextureQuality=3\r\nsg.EffectsQuality=0\r\n\r\n[/Script/Engine.GameUserSettings]\r\nbUseVSync=True\r\n";
        std::fs::write(&path, original).unwrap();
        let defs = builtin().unwrap();
        let found = Found {
            id: "x".into(),
            game_id: "unreal.x".into(),
            name: "X".into(),
            path: path.clone(),
            format: Format::Ini,
            processes: vec![],
            note: None,
            settings: defs.unreal.settings.clone(),
        };
        let text = std::fs::read_to_string(&path).unwrap();
        let states = read_settings(&found, &text);
        // Only keys in the file are listed; textures are never part of it.
        assert_eq!(states.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), vec!["Shadows", "Effects", "V-Sync"]);
        assert!(states[1].at_target);

        let keys: Vec<String> = states.iter().map(|s| s.key.clone()).collect();
        let replaced = apply(&found, &keys).unwrap();
        assert_eq!(replaced.len(), 2, "already-low effects aren't touched");
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(after, original.replace("sg.ShadowQuality=3", "sg.ShadowQuality=0").replace("bUseVSync=True", "bUseVSync=False"));

        restore(&path, Format::Ini, &replaced).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn read_only_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("client.cfg");
        std::fs::write(&path, "graphics.vsync \"1\"\n").unwrap();
        let mut perm = std::fs::metadata(&path).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&path, perm.clone()).unwrap();
        let found = Found {
            id: "r".into(),
            game_id: "rust".into(),
            name: "Rust".into(),
            path: path.clone(),
            format: Format::Convars,
            processes: vec![],
            note: None,
            settings: vec![SettingDef { key: "graphics.vsync".into(), label: "V-Sync".into(), value: "0".into() }],
        };
        let e = apply(&found, &["graphics.vsync".to_string()]).unwrap_err();
        assert!(format!("{e:#}").contains("read-only"));
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&path, perm).unwrap();
    }
}
