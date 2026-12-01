//! Startup apps: what starts when you sign in to Windows, and turning
//! entries off or on.
//!
//! Entries come from the `Run` registry keys (yours, all users', and the
//! 32-bit one) and the two Startup folders. They're turned off the way Task
//! Manager does it: a value under `Explorer\StartupApproved` marks the entry
//! as off, and the entry itself is never deleted or edited. Task Manager and
//! Windows Settings show the same on/off state, and turning it back on (here
//! or there) works the same.
//!
//! Registry access goes through [`SystemOps`], so the logic is tested with
//! `FakeSystem`. Reading the Startup folders and the programs' publisher is
//! in `win.rs`.

use anyhow::Result;
use leantune_boost::Protect;
use leantune_core::system::{RegData, SystemOps};
use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{current_user_sid, describe, folder_entries};

const CV: &str = r"Software\Microsoft\Windows\CurrentVersion";

/// Where an entry lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// `HKCU\...\Run`: only you.
    UserRun,
    /// `HKLM\...\Run`: everyone on this PC.
    MachineRun,
    /// `HKLM\...\WOW6432Node\...\Run`: everyone, 32-bit programs.
    MachineRun32,
    /// Your Startup folder.
    UserFolder,
    /// The all-users Startup folder.
    CommonFolder,
}

pub const SOURCES: [Source; 5] =
    [Source::UserRun, Source::MachineRun, Source::MachineRun32, Source::UserFolder, Source::CommonFolder];

impl Source {
    /// The `Run` key, for registry sources.
    pub fn run_key(self) -> Option<String> {
        match self {
            Source::UserRun => Some(format!(r"HKCU\{CV}\Run")),
            Source::MachineRun => Some(format!(r"HKLM\{CV}\Run")),
            Source::MachineRun32 => Some(r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run".into()),
            Source::UserFolder | Source::CommonFolder => None,
        }
    }

    /// Where Windows keeps the on/off state for this source's entries.
    pub fn approved_key(self) -> String {
        let (root, sub) = match self {
            Source::UserRun => ("HKCU", "Run"),
            Source::MachineRun => ("HKLM", "Run"),
            Source::MachineRun32 => ("HKLM", "Run32"),
            Source::UserFolder => ("HKCU", "StartupFolder"),
            Source::CommonFolder => ("HKLM", "StartupFolder"),
        };
        format!(r"{root}\{CV}\Explorer\StartupApproved\{sub}")
    }

    /// Lives under HKCU or the user's own folder: belongs to one account.
    pub fn per_user(self) -> bool {
        matches!(self, Source::UserRun | Source::UserFolder)
    }

    fn tag(self) -> &'static str {
        match self {
            Source::UserRun => "user_run",
            Source::MachineRun => "machine_run",
            Source::MachineRun32 => "machine_run32",
            Source::UserFolder => "user_folder",
            Source::CommonFolder => "common_folder",
        }
    }
}

/// A file in one of the Startup folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub source: Source,
    /// File name, e.g. `Spotify.lnk`. This is the name `StartupApproved` uses.
    pub file: String,
    /// Full path of the file.
    pub path: String,
}

/// What Leantune could find out about the program an entry starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    /// The program's path with environment variables expanded.
    pub path: String,
    pub exists: bool,
    pub publisher: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItem {
    /// `<source>:<name>`, stable across reads.
    pub id: String,
    /// The value or file name.
    pub name: String,
    pub source: Source,
    /// The command it runs (for folder entries, the shortcut's path).
    pub command: String,
    pub enabled: bool,
    pub info: Option<FileInfo>,
    /// Why it's better left on, if it is.
    pub keep: Option<Protect>,
    /// Can't be turned off here (Windows, security or anti-cheat).
    pub locked: bool,
}

pub fn item_id(source: Source, name: &str) -> String {
    format!("{}:{name}", source.tag())
}

/// The program part of a command line: `"C:\a b\x.exe" --flag` → `C:\a b\x.exe`,
/// `C:\x\y.exe -min` → `C:\x\y.exe`.
pub fn program_of(command: &str) -> String {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        return rest.split('"').next().unwrap_or("").to_string();
    }
    let lower = c.to_ascii_lowercase();
    if let Some(i) = lower.find(".exe") {
        return c[..i + 4].to_string();
    }
    c.split_whitespace().next().unwrap_or("").to_string()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Is this entry on? A missing state value means on; otherwise the low bit
/// of the first byte is set when it's off (Task Manager writes 02 / 03).
pub fn is_enabled(state: Option<&RegData>) -> bool {
    match state {
        Some(RegData::Binary(b)) | Some(RegData::Other { bytes: b, .. }) => b.first().is_none_or(|x| x & 1 == 0),
        _ => true,
    }
}

/// The state value for on or off. `filetime` is when it was turned off
/// (Windows FILETIME); Task Manager shows it as "Disabled on".
pub fn state_value(enabled: bool, filetime: u64) -> RegData {
    let mut b = vec![if enabled { 2 } else { 3 }, 0, 0, 0];
    b.extend_from_slice(&if enabled { 0 } else { filetime }.to_le_bytes());
    RegData::Binary(b)
}

/// Why an entry is better left on, from its program and entry name.
pub fn keep_reason(name: &str, program: &str) -> Option<Protect> {
    let exe = file_name(program);
    let stem = name.trim_end_matches(".lnk");
    leantune_boost::protect_reason(exe)
        .or_else(|| leantune_boost::protect_reason(stem))
        // Windows Security's tray icon is registered as "SecurityHealth".
        .or_else(|| stem.eq_ignore_ascii_case("SecurityHealth").then_some(Protect::Security))
        // Startup entries don't hold games open: Leantune itself starts
        // through a scheduled task, and launchers are fine to turn off.
        .filter(|p| !matches!(p, Protect::Game | Protect::Launcher | Protect::Work | Protect::Voice | Protect::Overlay))
}

fn is_locked(keep: Option<Protect>) -> bool {
    matches!(keep, Some(Protect::Windows | Protect::Security | Protect::AntiCheat))
}

/// Every startup entry. `describe` looks up the program a command starts.
pub fn list<S: SystemOps>(
    sys: &S,
    folders: &[FolderEntry],
    describe: &dyn Fn(&str) -> Option<FileInfo>,
) -> Vec<StartupItem> {
    let mut out = Vec::new();
    let mut push = |source: Source, name: String, command: String| {
        let state = sys.reg_get(&source.approved_key(), &name).ok().flatten();
        let program = program_of(&command);
        let info = if program.is_empty() { None } else { describe(&command) };
        let keep = keep_reason(&name, info.as_ref().map(|i| i.path.as_str()).unwrap_or(&program));
        out.push(StartupItem {
            id: item_id(source, &name),
            enabled: is_enabled(state.as_ref()),
            locked: is_locked(keep),
            keep,
            info,
            name,
            source,
            command,
        });
    };
    for source in SOURCES {
        let Some(key) = source.run_key() else { continue };
        let Ok(Some(snap)) = sys.reg_snapshot(&key) else { continue };
        for (name, data) in snap.values {
            let command = match data {
                RegData::String(s) | RegData::ExpandString(s) => s,
                _ => continue,
            };
            if name.is_empty() || command.trim().is_empty() {
                continue;
            }
            push(source, name, command);
        }
    }
    for f in folders {
        if f.file.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        push(f.source, f.file.clone(), f.path.clone());
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.source.cmp(&b.source)));
    out
}

/// The entry's state value now (`None`: there is none). Save it before
/// [`write_state`] so it can be put back.
pub fn read_state<S: SystemOps>(sys: &S, source: Source, name: &str) -> Result<Option<RegData>> {
    sys.reg_get(&source.approved_key(), name)
}

/// Turn one entry on or off.
pub fn write_state<S: SystemOps>(sys: &S, source: Source, name: &str, enabled: bool, filetime: u64) -> Result<()> {
    sys.reg_set(&source.approved_key(), name, &state_value(enabled, filetime))
}

/// [`read_state`] then [`write_state`]: returns the value it had before.
pub fn set_enabled<S: SystemOps>(sys: &S, source: Source, name: &str, enabled: bool, filetime: u64) -> Result<Option<RegData>> {
    let before = read_state(sys, source, name)?;
    write_state(sys, source, name, enabled, filetime)?;
    Ok(before)
}

/// Put an entry's state value back exactly as the backup recorded it.
pub fn restore<S: SystemOps>(sys: &S, source: Source, name: &str, original: Option<&RegData>) -> Result<()> {
    let key = source.approved_key();
    match original {
        Some(d) => sys.reg_set(&key, name, d),
        None => sys.reg_delete_value(&key, name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leantune_core::fake::FakeSystem;

    fn sys() -> FakeSystem {
        let s = FakeSystem::new();
        let run = Source::UserRun.run_key().unwrap();
        s.set_reg(&run, "Discord", RegData::String(r#""C:\Users\me\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#.into()));
        s.set_reg(&run, "OneDrive", RegData::String(r#"C:\Program Files\Microsoft OneDrive\OneDrive.exe /background"#.into()));
        s.set_reg(&run, "Broken", RegData::Dword(1));
        let hklm = Source::MachineRun.run_key().unwrap();
        s.set_reg(&hklm, "SecurityHealth", RegData::ExpandString(r"%windir%\system32\SecurityHealthSystray.exe".into()));
        s.set_reg(&hklm, "RtkAudUService", RegData::String(r#""C:\Windows\System32\DriverStore\RtkAudUService64.exe" -background"#.into()));
        s.set_reg(&Source::UserRun.approved_key(), "OneDrive", state_value(false, 0x01d9_0000_0000_0000));
        s
    }

    fn folders() -> Vec<FolderEntry> {
        vec![
            FolderEntry { source: Source::UserFolder, file: "Spotify.lnk".into(), path: r"C:\Users\me\Startup\Spotify.lnk".into() },
            FolderEntry { source: Source::UserFolder, file: "desktop.ini".into(), path: r"C:\Users\me\Startup\desktop.ini".into() },
        ]
    }

    fn none(_: &str) -> Option<FileInfo> {
        None
    }

    #[test]
    fn lists_registry_and_folder_entries() {
        let items = list(&sys(), &folders(), &none);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Discord", "OneDrive", "RtkAudUService", "SecurityHealth", "Spotify.lnk"]);
        let od = items.iter().find(|i| i.name == "OneDrive").unwrap();
        assert!(!od.enabled);
        assert_eq!(od.id, "user_run:OneDrive");
        assert!(items.iter().find(|i| i.name == "Discord").unwrap().enabled);
    }

    #[test]
    fn keep_and_lock() {
        let items = list(&sys(), &folders(), &none);
        let get = |n: &str| items.iter().find(|i| i.name == n).unwrap().clone();
        let sec = get("SecurityHealth");
        assert_eq!(sec.keep, Some(Protect::Windows));
        assert!(sec.locked);
        let audio = get("RtkAudUService");
        assert_eq!(audio.keep, Some(Protect::Audio));
        assert!(!audio.locked);
        // Voice chat is fine to start by hand.
        assert_eq!(get("Discord").keep, None);
        assert_eq!(keep_reason("vgtray", r"C:\Program Files\Riot Vanguard\vgtray.exe"), Some(Protect::AntiCheat));
    }

    #[test]
    fn program_parsing() {
        assert_eq!(program_of(r#""C:\a b\x.exe" --flag"#), r"C:\a b\x.exe");
        assert_eq!(program_of(r"C:\Program Files\App\app.EXE -min"), r"C:\Program Files\App\app.EXE");
        assert_eq!(program_of("rundll32 shell32.dll,Foo"), "rundll32");
        assert_eq!(program_of("  "), "");
    }

    #[test]
    fn state_bits() {
        assert!(is_enabled(None));
        assert!(is_enabled(Some(&state_value(true, 0))));
        assert!(!is_enabled(Some(&state_value(false, 5))));
        assert!(is_enabled(Some(&RegData::Binary(vec![6, 0, 0, 0]))));
        assert!(!is_enabled(Some(&RegData::Binary(vec![7, 0, 0, 0]))));
        let RegData::Binary(b) = state_value(false, 0x0102_0304_0506_0708) else { panic!() };
        assert_eq!(b, vec![3, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn off_then_restore_is_exact() {
        let s = sys();
        let key = Source::UserRun.approved_key();
        // Never had a state value: restoring deletes it again.
        let before = set_enabled(&s, Source::UserRun, "Discord", false, 42).unwrap();
        assert_eq!(before, None);
        assert!(!list(&s, &[], &none).iter().find(|i| i.name == "Discord").unwrap().enabled);
        restore(&s, Source::UserRun, "Discord", before.as_ref()).unwrap();
        assert_eq!(s.reg(&key, "Discord"), None);
        // Had one (off since a date): restoring puts those bytes back.
        let orig = s.reg(&key, "OneDrive");
        let before = set_enabled(&s, Source::UserRun, "OneDrive", true, 0).unwrap();
        assert_eq!(before, orig);
        assert!(list(&s, &[], &none).iter().find(|i| i.name == "OneDrive").unwrap().enabled);
        restore(&s, Source::UserRun, "OneDrive", before.as_ref()).unwrap();
        assert_eq!(s.reg(&key, "OneDrive"), orig);
        // The Run entries themselves are never touched.
        assert!(s.reg(&Source::UserRun.run_key().unwrap(), "Discord").is_some());
    }

    #[test]
    fn approved_keys() {
        assert_eq!(Source::MachineRun32.approved_key(), r"HKLM\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32");
        assert_eq!(Source::UserFolder.approved_key(), r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder");
    }
}
