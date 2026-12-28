//! Which background apps Sleep mode puts into efficiency mode.
//!
//! Efficiency mode is Windows' EcoQoS (the process runs on efficient cores at
//! lower clocks) plus below-normal priority. Nothing is closed or paused, and
//! it's undone when Sleep mode ends.
//!
//! An app is a process tree in your session, rooted just below Windows' own
//! processes (Explorer, svchost...). A tree is slowed down only when none of
//! its processes has a window you can see, none plays sound, and nothing in it
//! is on the never-slowed list: Windows, games and launchers, anti-cheat, voice
//! chat, overlays and recorders, audio, graphics, peripheral, hardware,
//! network/VPN and security software, command-line and developer tools, apps
//! running as administrator, and apps Windows won't let Leantune look at.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// One running process, as read from the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    /// Exe name as Windows reports it.
    pub name: String,
    /// Full path; `None` if Windows wouldn't say.
    pub path: Option<String>,
    pub session: u32,
    /// Runs as administrator.
    pub elevated: bool,
}

/// A process Sleep mode put into efficiency mode, with what's needed to put
/// it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Throttled {
    pub pid: u32,
    pub name: String,
    /// Process creation time (FILETIME): a reused pid is never touched.
    pub created: u64,
    /// Priority class before (a Win32 `*_PRIORITY_CLASS` value).
    pub priority_class: u32,
}

const WINDOWS_PROCS: &[&str] = &[
    "system", "registry", "memcompression", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe",
    "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe", "dwm.exe", "explorer.exe", "sihost.exe",
    "ctfmon.exe", "taskhostw.exe", "runtimebroker.exe", "searchhost.exe", "searchapp.exe", "searchui.exe",
    "searchindexer.exe", "searchprotocolhost.exe", "searchfilterhost.exe", "startmenuexperiencehost.exe",
    "shellexperiencehost.exe", "shellhost.exe", "textinputhost.exe", "applicationframehost.exe",
    "lockapp.exe", "logonui.exe", "userinit.exe", "fontdrvhost.exe", "conhost.exe", "openconsole.exe",
    "windowsterminal.exe", "smartscreen.exe", "dllhost.exe", "wudfhost.exe", "audiodg.exe", "wmiprvse.exe",
    "backgroundtaskhost.exe", "dashost.exe", "systemsettings.exe", "systemsettingsbroker.exe",
    "useroobebroker.exe", "securityhealthsystray.exe", "securityhealthservice.exe", "msmpeng.exe",
    "nissrv.exe", "mpdefendercoreservice.exe", "sppsvc.exe", "spoolsv.exe", "taskmgr.exe",
    "gamebar.exe", "gamebarftserver.exe", "gamebarpresencewriter.exe", "gameinputsvc.exe",
    "osk.exe", "magnify.exe", "narrator.exe", "consent.exe", "werfault.exe", "dataexchangehost.exe",
    "crossdeviceservice.exe", "widgetservice.exe", "pickerhost.exe", "credentialuibroker.exe",
    "msedgewebview2.exe", "crossdeviceresume.exe", "phoneexperiencehost.exe", "usocoreworker.exe",
    "musnotification.exe", "musnotifyicon.exe", "mobsync.exe", "rundll32.exe", "msiexec.exe",
];

/// Never slowed down, by exe name.
const NEVER: &[&str] = &[
    // Shells, script hosts and developer tools: they may be doing work.
    "cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "sh.exe", "zsh.exe", "wsl.exe", "wslhost.exe",
    "wslservice.exe", "wslrelay.exe", "node.exe", "python.exe", "pythonw.exe", "py.exe", "git.exe", "ssh.exe",
    "cargo.exe", "rustc.exe", "code.exe", "cursor.exe", "devenv.exe", "msbuild.exe", "java.exe", "javaw.exe",
    "dotnet.exe", "docker.exe", "docker desktop.exe", "com.docker.backend.exe", "claude.exe", "vmmem",
    "vmmemwsl", "idea64.exe", "rider64.exe", "pycharm64.exe", "clion64.exe", "sublime_text.exe",
    "notepad++.exe", "winscp.exe", "putty.exe", "filezilla.exe", "qbittorrent.exe", "utorrent.exe",
    "deluge.exe", "transmission-qt.exe", "idman.exe",
    // Game launchers and stores.
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "gameoverlayui.exe", "gameoverlayui64.exe",
    "epicgameslauncher.exe", "epicwebhelper.exe", "epiconlineservices.exe", "epiconlineserviceshost.exe",
    "battle.net.exe", "agent.exe", "riotclientservices.exe", "riotclientux.exe", "riotclientuxrender.exe",
    "riotclientcrashhandler.exe", "eadesktop.exe", "eabackgroundservice.exe", "ealauncher.exe",
    "origin.exe", "upc.exe", "ubisoftconnect.exe", "ubisoftgamelauncher.exe", "galaxyclient.exe",
    "galaxyclient helper.exe", "xboxpcapp.exe", "xboxappservices.exe", "gamingservices.exe",
    "gamingservicesnet.exe", "playnite.desktopapp.exe", "playnite.fullscreenapp.exe",
    "rockstarservice.exe", "socialclubhelper.exe", "launcher.exe", "bsglauncher.exe",
    "minecraftlauncher.exe", "itch.exe", "amazon games ui.exe", "heroic.exe",
    // Voice chat.
    "discord.exe", "discordptb.exe", "discordcanary.exe", "teamspeak.exe", "ts3client_win64.exe",
    "mumble.exe", "vesktop.exe", "guilded.exe",
    // Overlays, recording and monitoring.
    "msiafterburner.exe", "rtss.exe", "rtsshooksloader64.exe", "rtsshooksloader.exe", "encoderserver.exe",
    "encoderserver64.exe", "obs64.exe", "obs32.exe", "streamlabs obs.exe", "medal.exe", "overwolf.exe",
    "capframex.exe", "presentmon.exe", "hwinfo64.exe", "hwinfo32.exe", "fpsmonitor.exe",
    // Fan, CPU and GPU control.
    "throttlestop.exe", "fancontrol.exe", "argusmonitor.exe", "speedfan.exe", "amdryzenmaster.exe",
    "xtucli.exe", "xtu3service.exe", "nzxt cam.exe", "msi.centralserver.exe", "msi center.exe",
    "dragon center.exe", "lhm.exe", "librehardwaremonitor.exe", "openhardwaremonitor.exe",
    // Audio.
    "voicemeeter.exe", "voicemeeterpro.exe", "voicemeeter8.exe", "voicemeeter8x64.exe",
    "voicemeeterpro_x64.exe", "voicemeeter_x64.exe", "krisp.exe", "nvidia broadcast.exe",
    "nvidia broadcast ui.exe", "eqapo.exe", "peace.exe", "sonar.exe",
    // Security.
    "mbam.exe", "mbamtray.exe", "avp.exe", "avgui.exe", "avastui.exe", "bdagent.exe",
];

/// Never slowed down: whole vendors or categories, by part of the exe name.
const NEVER_CONTAINS: &[&str] = &[
    "anticheat", "anti-cheat", "battleye", "beservice", "faceit", "vgtray", "vgc", "esea", "razer", "rzsdk",
    "lghub", "logi", "corsair", "icue", "steelseries", "hyperx", "ngenuity", "wootility", "glorious",
    "armourycrate", "armoury crate", "asus", "nvidia", "nvcontainer", "nvsphelper", "nvdisplay", "radeon",
    "amdrs", "amdow", "atiecl", "cncmd", "igfx", "intelgraphics", "realtek", "rtkaud", "nahimic", "dolby",
    "vpn", "wireguard", "tailscale", "zerotier", "leantune", "xbox", "gamingservices", "gameinput",
    "defender", "exitlag", "noping",
];

/// Folders that hold command-line tools (Git for Windows, MSYS2, toolchains).
const NEVER_PATHS: &[&str] =
    &["\\git\\usr\\bin\\", "\\git\\mingw64\\", "\\msys64\\", "\\cygwin", "\\.cargo\\bin\\", "\\nodejs\\", "\\python3"];

fn is_windows_process(exe: &str) -> bool {
    WINDOWS_PROCS.contains(&exe.to_lowercase().as_str())
}

/// Never put into efficiency mode, whatever else is true.
fn never_slowed(p: &Proc, games: &HashSet<String>) -> bool {
    let n = p.name.to_lowercase();
    p.elevated
        || p.path.is_none()
        || games.contains(&n)
        || NEVER.contains(&n.as_str())
        || NEVER_CONTAINS.iter().any(|s| n.contains(s))
        || p.path.as_deref().is_some_and(|path| {
            let path = path.to_lowercase();
            NEVER_PATHS.iter().any(|w| path.contains(w))
        })
}

/// Processes to put into efficiency mode, as `(pid, exe name)`.
///
/// `windowed`: pids that own a window you can see. `audible`: pids playing
/// sound. `games`: known games' exe names, lower-case. `self_pid`: Leantune.
pub fn candidates(
    procs: &[Proc],
    session: u32,
    self_pid: u32,
    windowed: &HashSet<u32>,
    audible: &HashSet<u32>,
    games: &HashSet<String>,
) -> Vec<(u32, String)> {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let mine = |p: &Proc| p.session == session && p.pid > 4;
    let root_of = |p: &Proc| -> u32 {
        let mut cur = p;
        for _ in 0..64 {
            match by_pid.get(&cur.parent) {
                Some(parent) if parent.pid != cur.pid && mine(parent) && !is_windows_process(&parent.name) => {
                    cur = parent
                }
                _ => break,
            }
        }
        cur.pid
    };

    // Root pid → (members, may be slowed down).
    let mut trees: BTreeMap<u32, (Vec<&Proc>, bool)> = BTreeMap::new();
    for p in procs.iter().filter(|p| mine(p) && !is_windows_process(&p.name)) {
        let t = trees.entry(root_of(p)).or_insert_with(|| (Vec::new(), true));
        t.0.push(p);
        if p.pid == self_pid || windowed.contains(&p.pid) || audible.contains(&p.pid) || never_slowed(p, games) {
            t.1 = false;
        }
    }
    trees
        .into_values()
        .filter(|(_, ok)| *ok)
        .flat_map(|(members, _)| members.into_iter().map(|p| (p.pid, p.name.clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, name: &str) -> Proc {
        Proc { pid, parent, name: name.into(), path: Some(format!("C:\\Apps\\{name}")), session: 1, elevated: false }
    }

    fn set(v: &[u32]) -> HashSet<u32> {
        v.iter().copied().collect()
    }

    fn names(c: &[(u32, String)]) -> Vec<&str> {
        c.iter().map(|(_, n)| n.as_str()).collect()
    }

    #[test]
    fn only_windowless_unprotected_background_apps() {
        let procs = vec![
            p(10, 0, "explorer.exe"),
            p(20, 10, "OneDrive.exe"),
            p(21, 20, "FileCoAuth.exe"),
            p(30, 10, "chrome.exe"),
            p(31, 30, "chrome.exe"),
            p(40, 10, "steam.exe"),
            p(50, 10, "Discord.exe"),
            p(60, 10, "EasyAntiCheat_EOS.exe"),
            p(70, 10, "lghub_agent.exe"),
            p(80, 10, "cmd.exe"),
            p(90, 10, "svchost.exe"),
        ];
        let c = candidates(&procs, 1, 999, &set(&[30]), &HashSet::new(), &HashSet::new());
        // OneDrive and its helper; Chrome has a window (its helpers too), the
        // rest are launchers, voice, anti-cheat, peripherals, a shell or Windows.
        assert_eq!(names(&c), ["OneDrive.exe", "FileCoAuth.exe"]);
    }

    #[test]
    fn apps_playing_sound_games_leantune_and_admin_apps_are_spared() {
        let mut admin = p(50, 10, "tool.exe");
        admin.elevated = true;
        let mut hidden = p(60, 10, "mystery.exe");
        hidden.path = None;
        let procs = vec![
            p(10, 0, "explorer.exe"),
            p(20, 10, "Spotify.exe"),
            p(21, 20, "Spotify.exe"),
            p(30, 10, "RustClient.exe"),
            p(40, 10, "leantune-app.exe"),
            admin,
            hidden,
            p(70, 10, "updater.exe"),
        ];
        let games: HashSet<String> = ["rustclient.exe".to_string()].into();
        let c = candidates(&procs, 1, 40, &HashSet::new(), &set(&[21]), &games);
        assert_eq!(names(&c), ["updater.exe"]);
    }

    #[test]
    fn other_sessions_and_tool_folders_are_left_alone() {
        let mut other = p(20, 0, "someone.exe");
        other.session = 2;
        let mut head = p(30, 10, "head.exe");
        head.path = Some("C:\\Program Files\\Git\\usr\\bin\\head.exe".into());
        let procs = vec![p(10, 0, "explorer.exe"), other, head];
        assert!(candidates(&procs, 1, 999, &HashSet::new(), &HashSet::new(), &HashSet::new()).is_empty());
    }
}
