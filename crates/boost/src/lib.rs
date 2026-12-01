//! Boost: close background apps and pause services a game doesn't need, then
//! put everything back.
//!
//! - [`scan_apps`] groups your running processes into apps (a launcher and
//!   its helpers are one app) and marks the ones that must never be closed
//!   ([`rules`]).
//! - [`scan_services`] lists running services with a class: recommended to
//!   pause, other, or protected.
//! - [`close_app`] / [`relaunch`] and [`stop_service`] / [`start_service`]
//!   do the work. The shell decides what to pick and keeps the session.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

pub mod rules;
#[cfg(windows)]
mod win;

pub use rules::{keep_by_default, protect_reason, service_base, service_class, Protect, ServiceClass};

/// One running process, as read from the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub path: Option<String>,
    pub session: u32,
    pub private_bytes: u64,
    /// Owns a visible top-level window.
    pub has_window: bool,
    pub elevated: bool,
    /// A console (command-line) program.
    pub console: bool,
}

/// A running app: a root process and everything it started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppGroup {
    /// Root exe name, lower-case. Choices are remembered by this.
    pub key: String,
    /// Root exe name as Windows reports it.
    pub name: String,
    pub path: Option<String>,
    pub root_pids: Vec<u32>,
    pub pids: Vec<u32>,
    pub private_bytes: u64,
    pub has_window: bool,
    /// A Store / packaged app: Windows starts it again itself when needed.
    pub packaged: bool,
    pub protected: Option<Protect>,
    pub keep_by_default: bool,
}

impl AppGroup {
    /// Picked when you haven't chosen: background apps only, never one with
    /// an open window (you might be using it) or one usually kept.
    pub fn default_selected(&self) -> bool {
        self.protected.is_none() && !self.has_window && !self.keep_by_default
    }
}

/// A running service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub name: String,
    pub display_name: String,
    pub accepts_stop: bool,
    pub class: ServiceClass,
}

/// An app Boost closed, with what's needed to start it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedApp {
    pub name: String,
    pub path: String,
    pub command_line: Option<String>,
    /// False for packaged apps, which Windows restarts on its own.
    pub relaunch: bool,
}

fn packaged(path: &str) -> bool {
    let p = path.to_lowercase();
    p.contains("\\windowsapps\\") || p.contains("\\systemapps\\")
}

/// Group processes in `session` into apps. `extra_protected` holds exe names
/// that must never be closed (your game profiles' games). `self_pid` is
/// Leantune's own process.
pub fn group_apps(
    procs: &[ProcInfo],
    session: u32,
    self_pid: u32,
    extra_protected: &HashSet<String>,
) -> Vec<AppGroup> {
    let by_pid: HashMap<u32, &ProcInfo> = procs.iter().map(|p| (p.pid, p)).collect();
    let mine = |p: &ProcInfo| p.session == session && p.pid != 0;
    // An app tree stops at Windows' own processes (explorer, svchost, ...).
    let boundary = |p: &ProcInfo| rules::is_windows_process(&p.name);

    let root_of = |p: &ProcInfo| -> u32 {
        let mut cur = p;
        for _ in 0..64 {
            match by_pid.get(&cur.parent) {
                Some(parent) if parent.pid != cur.pid && mine(parent) && !boundary(parent) => cur = parent,
                _ => break,
            }
        }
        cur.pid
    };

    let mut groups: BTreeMap<String, AppGroup> = BTreeMap::new();
    let mut elevated: HashSet<String> = HashSet::new();
    for p in procs.iter().filter(|p| mine(p) && !boundary(p)) {
        let root = by_pid[&root_of(p)];
        let key = root.name.to_lowercase();
        let g = groups.entry(key.clone()).or_insert_with(|| AppGroup {
            key: key.clone(),
            name: root.name.clone(),
            path: root.path.clone(),
            root_pids: Vec::new(),
            pids: Vec::new(),
            private_bytes: 0,
            has_window: false,
            packaged: root.path.as_deref().is_some_and(packaged),
            protected: None,
            keep_by_default: rules::keep_by_default(&root.name),
        });
        if root.pid == p.pid {
            g.root_pids.push(p.pid);
            if g.path.is_none() {
                g.path = p.path.clone();
            }
        }
        g.pids.push(p.pid);
        g.private_bytes += p.private_bytes;
        g.has_window |= p.has_window;
        if p.elevated {
            elevated.insert(key.clone());
        }
        let member_protect = if p.pid == self_pid || extra_protected.contains(&p.name.to_lowercase()) {
            Some(Protect::Game)
        } else if p.console {
            Some(Protect::Work)
        } else {
            rules::protect_reason(&p.name).or_else(|| p.path.as_deref().and_then(rules::protect_path))
        };
        if g.protected.is_none() {
            g.protected = member_protect;
        }
    }

    let mut out: Vec<AppGroup> = groups
        .into_values()
        .map(|mut g| {
            if g.protected.is_none() {
                if elevated.contains(&g.key) {
                    g.protected = Some(Protect::Elevated);
                } else if g.path.is_none() {
                    g.protected = Some(Protect::Unknown);
                }
            }
            g
        })
        .collect();
    out.sort_by(|a, b| b.private_bytes.cmp(&a.private_bytes).then(a.key.cmp(&b.key)));
    out
}

/// A process Boost put into efficiency mode (EcoQoS and below-normal
/// priority), with what's needed to put it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Throttled {
    pub pid: u32,
    pub name: String,
    /// Process creation time (FILETIME): a reused pid is never touched.
    pub created: u64,
    /// Priority class before (a Win32 `*_PRIORITY_CLASS` value).
    pub priority_class: u32,
}

/// Apps Boost may put into efficiency mode: ones it keeps running, that
/// nothing protects, with no visible window. A game always has a window, and
/// launchers (whose child processes include the games they started) are
/// protected, so neither is ever slowed down.
pub fn throttle_candidates<'a>(groups: &'a [AppGroup], closing: &HashSet<String>) -> Vec<&'a AppGroup> {
    groups
        .iter()
        .filter(|g| g.protected.is_none() && !g.has_window && !closing.contains(&g.key))
        .collect()
}

#[cfg(windows)]
pub use win::{
    close_app, current_session, relaunch, scan_processes, scan_services, start_service, stop_service, throttle,
    unthrottle,
};

/// Apps in this session (see [`group_apps`]).
#[cfg(windows)]
pub fn scan_apps(extra_protected: &HashSet<String>) -> Vec<AppGroup> {
    let procs = scan_processes();
    group_apps(&procs, current_session(), std::process::id(), extra_protected)
}

#[cfg(not(windows))]
mod unsupported {
    use super::*;
    fn no() -> anyhow::Error {
        anyhow::anyhow!("only supported on Windows")
    }
    pub fn scan_apps(_extra: &HashSet<String>) -> Vec<AppGroup> {
        Vec::new()
    }
    pub fn scan_services() -> Vec<ServiceInfo> {
        Vec::new()
    }
    pub fn close_app(_g: &AppGroup) -> anyhow::Result<ClosedApp> {
        Err(no())
    }
    pub fn relaunch(_a: &ClosedApp) -> anyhow::Result<()> {
        Err(no())
    }
    pub fn stop_service(_name: &str) -> anyhow::Result<()> {
        Err(no())
    }
    pub fn start_service(_name: &str) -> anyhow::Result<()> {
        Err(no())
    }
    pub fn throttle(_pid: u32, _name: &str) -> anyhow::Result<Throttled> {
        Err(no())
    }
    pub fn unthrottle(_t: &Throttled) -> anyhow::Result<()> {
        Err(no())
    }
}
#[cfg(not(windows))]
pub use unsupported::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, name: &str) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: name.into(),
            path: Some(format!("C:\\Apps\\{name}")),
            session: 1,
            private_bytes: 100,
            has_window: false,
            elevated: false,
            console: false,
        }
    }

    fn find<'a>(g: &'a [AppGroup], key: &str) -> Option<&'a AppGroup> {
        g.iter().find(|a| a.key == key)
    }

    #[test]
    fn helpers_join_their_app_and_trees_stop_at_explorer() {
        let procs = vec![
            p(4, 0, "explorer.exe"),
            p(10, 4, "OneDrive.exe"),
            p(11, 10, "FileCoAuth.exe"),
            p(20, 4, "chrome.exe"),
            p(21, 20, "chrome.exe"),
        ];
        let g = group_apps(&procs, 1, 999, &HashSet::new());
        assert!(find(&g, "explorer.exe").is_none());
        let od = find(&g, "onedrive.exe").unwrap();
        assert_eq!(od.pids, vec![10, 11]);
        assert_eq!(od.root_pids, vec![10]);
        assert_eq!(od.private_bytes, 200);
        assert!(find(&g, "filecoauth.exe").is_none());
        assert_eq!(find(&g, "chrome.exe").unwrap().pids.len(), 2);
    }

    #[test]
    fn games_started_by_a_launcher_are_protected_with_it() {
        let procs = vec![p(4, 0, "explorer.exe"), p(10, 4, "steam.exe"), p(11, 10, "cs2.exe")];
        let g = group_apps(&procs, 1, 999, &HashSet::new());
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].protected, Some(Protect::Launcher));
        assert!(!g[0].default_selected());
    }

    #[test]
    fn profile_games_leantune_elevated_and_unknown_are_protected() {
        let mut admin = p(30, 4, "tool.exe");
        admin.elevated = true;
        let mut hidden = p(40, 4, "mystery.exe");
        hidden.path = None;
        let procs = vec![p(4, 0, "explorer.exe"), p(10, 4, "MyGame.exe"), p(20, 4, "leantune-app.exe"), admin, hidden];
        let extra: HashSet<String> = ["mygame.exe".to_string()].into();
        let g = group_apps(&procs, 1, 20, &extra);
        assert_eq!(find(&g, "mygame.exe").unwrap().protected, Some(Protect::Game));
        assert_eq!(find(&g, "leantune-app.exe").unwrap().protected, Some(Protect::Game));
        assert_eq!(find(&g, "tool.exe").unwrap().protected, Some(Protect::Elevated));
        assert_eq!(find(&g, "mystery.exe").unwrap().protected, Some(Protect::Unknown));
    }

    #[test]
    fn other_sessions_and_windows_processes_are_ignored() {
        let mut other = p(50, 0, "someone.exe");
        other.session = 2;
        let procs = vec![p(4, 0, "svchost.exe"), p(5, 4, "updater.exe"), other];
        let g = group_apps(&procs, 1, 999, &HashSet::new());
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].key, "updater.exe");
        assert!(g[0].default_selected());
    }

    #[test]
    fn windows_and_kept_apps_are_not_picked_by_default() {
        let mut browser = p(10, 4, "firefox.exe");
        browser.has_window = true;
        let procs = vec![p(4, 0, "explorer.exe"), browser, p(20, 4, "Spotify.exe")];
        let g = group_apps(&procs, 1, 999, &HashSet::new());
        let ff = find(&g, "firefox.exe").unwrap();
        assert!(ff.protected.is_none() && !ff.default_selected());
        let sp = find(&g, "spotify.exe").unwrap();
        assert!(sp.keep_by_default && !sp.default_selected());
    }

    #[test]
    fn command_line_and_dev_tools_are_protected() {
        let mut tool = p(10, 4, "mytool.exe");
        tool.console = true;
        let mut head = p(20, 4, "head.exe");
        head.path = Some("C:\\Program Files\\Git\\usr\\bin\\head.exe".into());
        let procs = vec![p(4, 0, "explorer.exe"), tool, head, p(30, 4, "bash.exe"), p(40, 4, "msedgewebview2.exe")];
        let g = group_apps(&procs, 1, 999, &HashSet::new());
        assert_eq!(find(&g, "mytool.exe").unwrap().protected, Some(Protect::Work));
        assert_eq!(find(&g, "head.exe").unwrap().protected, Some(Protect::Work));
        assert_eq!(find(&g, "bash.exe").unwrap().protected, Some(Protect::Work));
        // WebView2 belongs to whichever app hosts it; never closed on its own.
        assert!(find(&g, "msedgewebview2.exe").is_none());
    }

    #[test]
    fn efficiency_mode_spares_games_launchers_and_windows() {
        let mut game = p(10, 4, "MyGame.exe");
        game.has_window = true;
        let procs = vec![
            p(4, 0, "explorer.exe"),
            game,
            p(20, 4, "OneDrive.exe"),
            p(30, 4, "steam.exe"),
            p(31, 30, "SomeSteamGame.exe"),
            p(40, 4, "Discord.exe"),
            p(50, 4, "updater.exe"),
        ];
        let g = group_apps(&procs, 1, 999, &HashSet::new());
        let closing: HashSet<String> = ["updater.exe".to_string()].into();
        let keys: Vec<&str> = throttle_candidates(&g, &closing).iter().map(|g| g.key.as_str()).collect();
        // Only the windowless background app Boost keeps running.
        assert_eq!(keys, ["onedrive.exe"]);
    }

    #[test]
    fn packaged_apps_are_flagged() {
        let mut w = p(10, 4, "Widgets.exe");
        w.path = Some("C:\\Program Files\\WindowsApps\\MicrosoftWindows.Client.WebExperience\\Widgets.exe".into());
        let g = group_apps(&[p(4, 0, "explorer.exe"), w], 1, 999, &HashSet::new());
        assert!(g[0].packaged);
    }

    #[test]
    fn process_rules() {
        assert_eq!(protect_reason("Discord.exe"), Some(Protect::Voice));
        assert_eq!(protect_reason("lghub_agent.exe"), Some(Protect::Peripheral));
        assert_eq!(protect_reason("EasyAntiCheat_EOS.exe"), Some(Protect::AntiCheat));
        assert_eq!(protect_reason("NVIDIA Overlay.exe"), Some(Protect::Gpu));
        assert_eq!(protect_reason("MSIAfterburner.exe"), Some(Protect::Overlay));
        assert_eq!(protect_reason("XboxService.exe"), Some(Protect::Launcher));
        assert_eq!(protect_reason("GameInputRedistService.exe"), Some(Protect::Peripheral));
        assert_eq!(protect_reason("DefenderSessionHelper.exe"), Some(Protect::Security));
        assert_eq!(protect_reason("javaw.exe"), Some(Protect::Work));
        assert_eq!(protect_reason("OneDrive.exe"), None);
        assert_eq!(protect_reason("Teams.exe"), None);
    }

    #[test]
    fn service_rules() {
        assert_eq!(service_base("CDPUserSvc_4a1b2"), "cdpusersvc");
        assert_eq!(service_base("OneSyncSvc_9f3e1"), "onesyncsvc");
        assert_eq!(service_base("Steam Client Service"), "steam client service");
        assert_eq!(service_class("SysMain"), ServiceClass::Recommended);
        assert_eq!(service_class("OneSyncSvc_9f3e1"), ServiceClass::Recommended);
        assert_eq!(service_class("Audiosrv"), ServiceClass::Protected(Protect::Audio));
        assert_eq!(service_class("Dnscache"), ServiceClass::Protected(Protect::Network));
        assert_eq!(service_class("vgc"), ServiceClass::Protected(Protect::AntiCheat));
        assert_eq!(service_class("EasyAntiCheat_EOS"), ServiceClass::Protected(Protect::AntiCheat));
        assert_eq!(service_class("NVDisplay.ContainerLocalSystem"), ServiceClass::Protected(Protect::Gpu));
        assert_eq!(service_class("XboxNetApiSvc"), ServiceClass::Protected(Protect::Launcher));
        assert_eq!(service_class("BthAvctpSvc"), ServiceClass::Protected(Protect::Peripheral));
        assert_eq!(service_class("seclogon"), ServiceClass::Protected(Protect::Windows));
        assert_eq!(service_class("Spooler"), ServiceClass::Recommended);
        assert_eq!(service_class("webthreatdefsvc"), ServiceClass::Protected(Protect::Security));
        assert_eq!(service_class("BTAGService"), ServiceClass::Protected(Protect::Peripheral));
        assert_eq!(service_class("ExitLagPmService"), ServiceClass::Protected(Protect::Network));
        assert_eq!(service_class("SomeVendorUpdater"), ServiceClass::Other);
    }
}
