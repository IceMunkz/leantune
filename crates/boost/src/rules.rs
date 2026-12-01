//! Which processes and services Boost must never touch, and which it picks by
//! default. All names are compared lower-case.

use serde::{Deserialize, Serialize};

/// Why an app or service is never closed or stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protect {
    /// Part of Windows itself.
    Windows,
    /// Game launcher or store (games often depend on it).
    Launcher,
    /// Voice chat.
    Voice,
    /// Overlay, recording or monitoring.
    Overlay,
    /// Mouse, keyboard or headset software (DPI, macros, audio).
    Peripheral,
    AntiCheat,
    /// Fan, CPU or GPU control.
    Hardware,
    Audio,
    /// Graphics driver components.
    Gpu,
    Network,
    Security,
    /// One of your game profiles' games, or Leantune itself.
    Game,
    /// A command line, script or developer tool: it may be doing work.
    Work,
    /// Runs as administrator, so it couldn't be restarted the same way.
    Elevated,
    /// Windows wouldn't let Leantune look at it.
    Unknown,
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

/// Shells, script hosts and developer tools. Closing one could kill work in
/// progress (a build, a download, a server), so they're never touched.
const WORK: &[&str] = &[
    "cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "sh.exe", "zsh.exe", "wsl.exe", "wslhost.exe",
    "wslservice.exe", "wslrelay.exe", "node.exe", "python.exe", "pythonw.exe", "py.exe", "git.exe", "ssh.exe",
    "cargo.exe", "rustc.exe", "code.exe", "cursor.exe", "devenv.exe", "msbuild.exe", "java.exe", "javaw.exe",
    "dotnet.exe", "docker.exe", "docker desktop.exe", "com.docker.backend.exe", "claude.exe", "vmmem",
    "vmmemwsl", "idea64.exe", "rider64.exe", "pycharm64.exe", "clion64.exe", "sublime_text.exe",
    "notepad++.exe", "winscp.exe", "putty.exe", "filezilla.exe", "qbittorrent.exe", "utorrent.exe",
    "deluge.exe", "transmission-qt.exe", "idman.exe",
];

/// Folders that hold command-line tools (Git for Windows, MSYS2, toolchains).
const WORK_PATHS: &[&str] = &[
    "\\git\\usr\\bin\\",
    "\\git\\mingw64\\",
    "\\msys64\\",
    "\\cygwin",
    "\\.cargo\\bin\\",
    "\\nodejs\\",
    "\\python3",
];

/// Never closed because of where it lives on disk.
pub fn protect_path(path: &str) -> Option<Protect> {
    let p = path.to_lowercase();
    WORK_PATHS.iter().any(|w| p.contains(w)).then_some(Protect::Work)
}

const LAUNCHERS: &[&str] = &[
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "gameoverlayui.exe", "gameoverlayui64.exe",
    "epicgameslauncher.exe", "epicwebhelper.exe", "epiconlineservices.exe", "epiconlineserviceshost.exe",
    "battle.net.exe", "agent.exe", "riotclientservices.exe", "riotclientux.exe", "riotclientuxrender.exe",
    "riotclientcrashhandler.exe", "eadesktop.exe", "eabackgroundservice.exe", "ealauncher.exe",
    "origin.exe", "upc.exe", "ubisoftconnect.exe", "ubisoftgamelauncher.exe", "galaxyclient.exe",
    "galaxyclient helper.exe", "xboxpcapp.exe", "xboxappservices.exe", "gamingservices.exe",
    "gamingservicesnet.exe", "playnite.desktopapp.exe", "playnite.fullscreenapp.exe",
    "rockstarservice.exe", "socialclubhelper.exe", "launcher.exe", "bsglauncher.exe",
    "minecraftlauncher.exe", "itch.exe", "amazon games ui.exe", "heroic.exe",
];

const VOICE: &[&str] = &[
    "discord.exe", "discordptb.exe", "discordcanary.exe", "teamspeak.exe", "ts3client_win64.exe",
    "mumble.exe", "vesktop.exe", "guilded.exe",
];

const OVERLAY: &[&str] = &[
    "msiafterburner.exe", "rtss.exe", "rtsshooksloader64.exe", "rtsshooksloader.exe", "encoderserver.exe",
    "encoderserver64.exe", "obs64.exe", "obs32.exe", "streamlabs obs.exe", "medal.exe", "overwolf.exe",
    "capframex.exe", "presentmon.exe", "hwinfo64.exe", "hwinfo32.exe", "fpsmonitor.exe",
];

const HARDWARE: &[&str] = &[
    "throttlestop.exe", "fancontrol.exe", "argusmonitor.exe", "speedfan.exe", "amdryzenmaster.exe",
    "xtucli.exe", "xtu3service.exe", "nzxt cam.exe", "msi.centralserver.exe", "msi center.exe",
    "dragon center.exe", "lhm.exe", "librehardwaremonitor.exe", "openhardwaremonitor.exe",
];

const AUDIO: &[&str] = &[
    "voicemeeter.exe", "voicemeeterpro.exe", "voicemeeter8.exe", "voicemeeter8x64.exe",
    "voicemeeterpro_x64.exe", "voicemeeter_x64.exe", "krisp.exe", "nvidia broadcast.exe",
    "nvidia broadcast ui.exe", "eqapo.exe", "peace.exe", "sonar.exe",
];

const SECURITY: &[&str] = &["mbam.exe", "mbamtray.exe", "avp.exe", "avgui.exe", "avastui.exe", "bdagent.exe"];

/// Substrings that mark a whole vendor or category.
const PROTECT_CONTAINS: &[(&str, Protect)] = &[
    ("anticheat", Protect::AntiCheat),
    ("anti-cheat", Protect::AntiCheat),
    ("battleye", Protect::AntiCheat),
    ("beservice", Protect::AntiCheat),
    ("faceit", Protect::AntiCheat),
    ("vgtray", Protect::AntiCheat),
    ("vgc", Protect::AntiCheat),
    ("esea", Protect::AntiCheat),
    ("razer", Protect::Peripheral),
    ("rzsdk", Protect::Peripheral),
    ("lghub", Protect::Peripheral),
    ("logi", Protect::Peripheral),
    ("corsair", Protect::Peripheral),
    ("icue", Protect::Peripheral),
    ("steelseries", Protect::Peripheral),
    ("hyperx", Protect::Peripheral),
    ("ngenuity", Protect::Peripheral),
    ("wootility", Protect::Peripheral),
    ("glorious", Protect::Peripheral),
    ("armourycrate", Protect::Hardware),
    ("armoury crate", Protect::Hardware),
    ("asus", Protect::Hardware),
    ("nvidia", Protect::Gpu),
    ("nvcontainer", Protect::Gpu),
    ("nvsphelper", Protect::Gpu),
    ("nvdisplay", Protect::Gpu),
    ("radeon", Protect::Gpu),
    ("amdrs", Protect::Gpu),
    ("amdow", Protect::Gpu),
    ("atiecl", Protect::Gpu),
    ("cncmd", Protect::Gpu),
    ("igfx", Protect::Gpu),
    ("intelgraphics", Protect::Gpu),
    ("realtek", Protect::Audio),
    ("rtkaud", Protect::Audio),
    ("nahimic", Protect::Audio),
    ("dolby", Protect::Audio),
    ("vpn", Protect::Network),
    ("wireguard", Protect::Network),
    ("tailscale", Protect::Network),
    ("zerotier", Protect::Network),
    ("leantune", Protect::Game),
    ("xbox", Protect::Launcher),
    ("gamingservices", Protect::Launcher),
    ("gameinput", Protect::Peripheral),
    ("defender", Protect::Security),
    ("exitlag", Protect::Network),
    ("noping", Protect::Network),
];

/// Never closed: the reason, or `None` if Boost may close it.
pub fn protect_reason(exe: &str) -> Option<Protect> {
    let n = exe.to_lowercase();
    let lists: [(&[&str], Protect); 8] = [
        (WINDOWS_PROCS, Protect::Windows),
        (WORK, Protect::Work),
        (LAUNCHERS, Protect::Launcher),
        (VOICE, Protect::Voice),
        (OVERLAY, Protect::Overlay),
        (HARDWARE, Protect::Hardware),
        (AUDIO, Protect::Audio),
        (SECURITY, Protect::Security),
    ];
    for (list, why) in lists {
        if list.contains(&n.as_str()) {
            return Some(why);
        }
    }
    PROTECT_CONTAINS.iter().find(|(s, _)| n.contains(s)).map(|&(_, why)| why)
}

/// Part of Windows: never an "app", and app trees stop at it.
pub fn is_windows_process(exe: &str) -> bool {
    WINDOWS_PROCS.contains(&exe.to_lowercase().as_str())
}

/// Background apps people usually want to keep while playing (music, macros,
/// screen tools). Closable, but not picked unless you tick them.
const KEEP_BY_DEFAULT: &[&str] = &[
    "spotify.exe", "itunes.exe", "applemusic.exe", "vlc.exe", "foobar2000.exe", "tidal.exe", "deezer.exe",
    "amazon music.exe", "musicbee.exe", "aimp.exe", "autohotkey.exe", "autohotkey64.exe",
    "autohotkeyu64.exe", "sharex.exe", "flux.exe", "eartrumpet.exe", "translucenttb.exe",
    "powertoys.exe", "processlasso.exe", "processgovernor.exe", "displayfusion.exe", "1password.exe",
    "bitwarden.exe", "keepassxc.exe", "keepass.exe", "lightshot.exe", "greenshot.exe", "parsec.exe",
    "sunshine.exe", "moonlight.exe", "anydesk.exe", "teamviewer.exe", "rustdesk.exe",
];

pub fn keep_by_default(exe: &str) -> bool {
    KEEP_BY_DEFAULT.contains(&exe.to_lowercase().as_str())
}

/// How Boost treats a running service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceClass {
    /// Safe to pause during a game; picked by default.
    Recommended,
    /// Can be picked, but not by default.
    Other,
    /// Never stopped.
    Protected(Protect),
}

/// Per-user services carry a random suffix ("CDPUserSvc_4a1b2"); classify and
/// remember them by the base name.
pub fn service_base(name: &str) -> String {
    let n = name.to_lowercase();
    if let Some((base, suffix)) = n.rsplit_once('_') {
        if suffix.len() >= 4 && suffix.chars().all(|c| c.is_ascii_hexdigit()) {
            return base.to_string();
        }
    }
    n
}

const SERVICES_RECOMMENDED: &[&str] = &[
    "sysmain", "wsearch", "spooler", "diagtrack", "dmwappushservice", "wersvc", "dps", "wdiservicehost",
    "wdisystemhost", "pcasvc", "mapsbroker", "lfsvc", "wuauserv", "usosvc", "bits", "dosvc", "trkwks",
    "wmpnetworksvc", "fax", "retaildemo", "wisvc", "edgeupdate", "edgeupdatem", "gupdate", "gupdatem",
    "googleupdaterservice", "googleupdaterinternalservice", "mozillamaintenance", "adobearmservice",
    "agmservice", "agsservice", "adobeupdateservice", "onesyncsvc", "messagingservice",
    "pimindexmaintenancesvc", "stisvc", "remoteregistry", "phonesvc", "wpcmonsvc", "insvc",
    "diagsvc",
];

const SERVICES_PROTECTED: &[(&str, Protect)] = &[
    ("audiosrv", Protect::Audio),
    ("audioendpointbuilder", Protect::Audio),
    ("dhcp", Protect::Network),
    ("dnscache", Protect::Network),
    ("nlasvc", Protect::Network),
    ("nsi", Protect::Network),
    ("netprofm", Protect::Network),
    ("wlansvc", Protect::Network),
    ("wcmsvc", Protect::Network),
    ("wwansvc", Protect::Network),
    ("lanmanworkstation", Protect::Network),
    ("iphlpsvc", Protect::Network),
    ("ssdpsrv", Protect::Network),
    ("upnphost", Protect::Network),
    ("netman", Protect::Network),
    ("netlogon", Protect::Network),
    ("ncbservice", Protect::Network),
    ("dusmsvc", Protect::Network),
    ("dot3svc", Protect::Network),
    ("eaphost", Protect::Network),
    ("lmhosts", Protect::Network),
    ("ikeext", Protect::Network),
    ("policyagent", Protect::Network),
    ("rasman", Protect::Network),
    ("sstpsvc", Protect::Network),
    ("bfe", Protect::Security),
    ("mpssvc", Protect::Security),
    ("windefend", Protect::Security),
    ("wdnissvc", Protect::Security),
    ("securityhealthservice", Protect::Security),
    ("wscsvc", Protect::Security),
    ("sense", Protect::Security),
    ("mdcoresvc", Protect::Security),
    ("sgrmbroker", Protect::Security),
    ("cryptsvc", Protect::Security),
    ("keyiso", Protect::Security),
    ("samss", Protect::Security),
    ("appinfo", Protect::Security),
    ("seclogon", Protect::Windows),
    ("rpcss", Protect::Windows),
    ("rpceptmapper", Protect::Windows),
    ("dcomlaunch", Protect::Windows),
    ("plugplay", Protect::Windows),
    ("power", Protect::Windows),
    ("profsvc", Protect::Windows),
    ("schedule", Protect::Windows),
    ("sens", Protect::Windows),
    ("eventlog", Protect::Windows),
    ("eventsystem", Protect::Windows),
    ("winmgmt", Protect::Windows),
    ("gpsvc", Protect::Windows),
    ("usermanager", Protect::Windows),
    ("themes", Protect::Windows),
    ("shellhwdetection", Protect::Windows),
    ("hidserv", Protect::Peripheral),
    ("tabletinputservice", Protect::Peripheral),
    ("textinputmanagementservice", Protect::Peripheral),
    ("fontcache", Protect::Windows),
    ("brokerinfrastructure", Protect::Windows),
    ("coremessagingregistrar", Protect::Windows),
    ("staterepository", Protect::Windows),
    ("systemeventsbroker", Protect::Windows),
    ("timebrokersvc", Protect::Windows),
    ("camsvc", Protect::Windows),
    ("appxsvc", Protect::Windows),
    ("clipsvc", Protect::Windows),
    ("wlidsvc", Protect::Windows),
    ("tokenbroker", Protect::Windows),
    ("trustedinstaller", Protect::Windows),
    ("sppsvc", Protect::Windows),
    ("lsm", Protect::Windows),
    ("dispbrokerdesktopsvc", Protect::Windows),
    ("displayenhancementservice", Protect::Windows),
    ("deviceassociationservice", Protect::Peripheral),
    ("devicesflowusersvc", Protect::Peripheral),
    ("wpnservice", Protect::Windows),
    ("wpnuserservice", Protect::Windows),
    ("cdpusersvc", Protect::Windows),
    ("bcastdvruserservice", Protect::Overlay),
    ("webthreatdefsvc", Protect::Security),
    ("webthreatdefusersvc", Protect::Security),
    ("btagservice", Protect::Peripheral),
    ("bluetoothuserservice", Protect::Peripheral),
    ("lxssmanager", Protect::Work),
    ("vmcompute", Protect::Work),
    ("hns", Protect::Work),
    ("hvhost", Protect::Work),
    ("vmms", Protect::Work),
    ("wslservice", Protect::Work),
    ("coworkvmservice", Protect::Work),
    ("udkusersvc", Protect::Windows),
    ("unistoresvc", Protect::Windows),
    ("userdatasvc", Protect::Windows),
    ("steam client service", Protect::Launcher),
];

const SERVICES_PROTECT_CONTAINS: &[(&str, Protect)] = &[
    ("anticheat", Protect::AntiCheat),
    ("easyanticheat", Protect::AntiCheat),
    ("battleye", Protect::AntiCheat),
    ("beservice", Protect::AntiCheat),
    ("faceit", Protect::AntiCheat),
    ("vgc", Protect::AntiCheat),
    ("vgk", Protect::AntiCheat),
    ("esea", Protect::AntiCheat),
    ("xbox", Protect::Launcher),
    ("xbl", Protect::Launcher),
    ("gamingservices", Protect::Launcher),
    ("gameinput", Protect::Peripheral),
    ("nvidia", Protect::Gpu),
    ("nvcontainer", Protect::Gpu),
    ("nvdisplay", Protect::Gpu),
    ("amd", Protect::Gpu),
    ("radeon", Protect::Gpu),
    ("intel", Protect::Gpu),
    ("igfx", Protect::Gpu),
    ("realtek", Protect::Audio),
    ("rtkaudio", Protect::Audio),
    ("nahimic", Protect::Audio),
    ("dolby", Protect::Audio),
    ("audio", Protect::Audio),
    ("bluetooth", Protect::Peripheral),
    ("bth", Protect::Peripheral),
    ("razer", Protect::Peripheral),
    ("rzsdk", Protect::Peripheral),
    ("logi", Protect::Peripheral),
    ("lghub", Protect::Peripheral),
    ("corsair", Protect::Peripheral),
    ("steelseries", Protect::Peripheral),
    ("asus", Protect::Hardware),
    ("armoury", Protect::Hardware),
    ("msi", Protect::Hardware),
    ("vpn", Protect::Network),
    ("wireguard", Protect::Network),
    ("tailscale", Protect::Network),
    ("zerotier", Protect::Network),
    ("defender", Protect::Security),
    ("leantune", Protect::Game),
    ("exitlag", Protect::Network),
    ("noping", Protect::Network),
    ("docker", Protect::Work),
    ("sandbox", Protect::Work),
];

pub fn service_class(name: &str) -> ServiceClass {
    let base = service_base(name);
    if let Some(&(_, why)) = SERVICES_PROTECTED.iter().find(|(n, _)| *n == base) {
        return ServiceClass::Protected(why);
    }
    if SERVICES_RECOMMENDED.contains(&base.as_str()) {
        return ServiceClass::Recommended;
    }
    if let Some(&(_, why)) = SERVICES_PROTECT_CONTAINS.iter().find(|(s, _)| base.contains(s)) {
        return ServiceClass::Protected(why);
    }
    ServiceClass::Other
}
