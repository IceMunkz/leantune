//! What the PC is doing, and when to switch modes.
//!
//! [`classify`] looks at one [`Sample`]:
//! - **Game**: a process from the known games list (games.toml and your game
//!   profiles) is running. A game always wins.
//! - **Video**: a video player, or a browser showing a streaming site in its
//!   window title, *and* that app is playing sound right now.
//! - **Idle**: anything else.
//!
//! [`Detector`] smooths that over time so a pause or a quiet scene doesn't
//! flip modes: video counts after about a minute of playing and stops
//! counting three minutes after it was last seen; a game counts at once and
//! stops counting 20 seconds after it closed. [`decide`] turns the result
//! into what should be on.

use std::collections::{HashMap, HashSet};

use leantune_profiles::normalize_exe;
use serde::{Deserialize, Serialize};

/// Video must be seen this long (seconds) before it counts.
pub const VIDEO_ON_AFTER: u64 = 60;
/// A gap longer than this (seconds) restarts that wait.
pub const VIDEO_GAP: u64 = 45;
/// Video stops counting this long (seconds) after it was last seen.
pub const VIDEO_OFF_AFTER: u64 = 180;
/// A game stops counting this long (seconds) after its process was last seen.
pub const GAME_OFF_AFTER: u64 = 20;

/// Video players, by exe name (lower-case), with a friendly name.
pub const VIDEO_PLAYERS: &[(&str, &str)] = &[
    ("vlc.exe", "VLC"),
    ("mpc-hc64.exe", "MPC-HC"),
    ("mpc-hc.exe", "MPC-HC"),
    ("mpc-be64.exe", "MPC-BE"),
    ("mpc-be.exe", "MPC-BE"),
    ("potplayermini64.exe", "PotPlayer"),
    ("potplayermini.exe", "PotPlayer"),
    ("potplayer64.exe", "PotPlayer"),
    ("mpv.exe", "mpv"),
    ("mpvnet.exe", "mpv.net"),
    ("smplayer.exe", "SMPlayer"),
    ("kmplayer64x.exe", "KMPlayer"),
    ("plex.exe", "Plex"),
    ("plex htpc.exe", "Plex"),
    ("kodi.exe", "Kodi"),
    ("stremio.exe", "Stremio"),
    ("jellyfinmediaplayer.exe", "Jellyfin"),
    ("wmplayer.exe", "Windows Media Player"),
    ("microsoft.media.player.exe", "Media Player"),
    ("video.ui.exe", "Movies & TV"),
];

/// Browsers, by exe name (lower-case).
pub const BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "librewolf.exe",
    "waterfox.exe",
    "zen.exe",
    "arc.exe",
];

/// Streaming sites, as they show up in a browser's window title (matched
/// lower-case, as whole words), with a friendly name.
pub const STREAMING_SITES: &[(&str, &str)] = &[
    ("youtube", "YouTube"),
    ("netflix", "Netflix"),
    ("prime video", "Prime Video"),
    ("disney+", "Disney+"),
    ("twitch", "Twitch"),
    ("hulu", "Hulu"),
    ("crunchyroll", "Crunchyroll"),
    ("plex", "Plex"),
    ("jellyfin", "Jellyfin"),
    ("vimeo", "Vimeo"),
    ("apple tv", "Apple TV"),
    ("paramount+", "Paramount+"),
    ("peacock", "Peacock"),
    ("dailymotion", "Dailymotion"),
    ("bbc iplayer", "BBC iPlayer"),
];

/// One look at the PC.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sample {
    /// Every process as `(pid, exe name)`.
    pub processes: Vec<(u32, String)>,
    /// Windows you can see, as `(owning pid, title)`.
    pub windows: Vec<(u32, String)>,
    /// Pids of apps playing sound right now.
    pub audible: Vec<u32>,
    /// Seconds since the last keyboard or mouse input.
    pub input_idle_secs: u64,
}

/// A game Leantune knows about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownGame {
    /// Normalized exe name (lower-case, with `.exe`).
    pub exe: String,
    pub name: String,
}

impl KnownGame {
    /// `None` for an empty exe name.
    pub fn new(exe: &str, name: &str) -> Option<KnownGame> {
        Some(KnownGame { exe: normalize_exe(exe)?, name: name.trim().to_string() })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Activity {
    Idle,
    /// `app` is the player or site, e.g. "VLC" or "YouTube".
    Video { app: String },
    Game { name: String },
}

/// Friendly name of a video player exe, if it is one.
pub fn video_player(exe: &str) -> Option<&'static str> {
    let n = normalize_exe(exe)?;
    VIDEO_PLAYERS.iter().find(|(e, _)| *e == n).map(|(_, name)| *name)
}

fn is_browser(exe: &str) -> bool {
    normalize_exe(exe).is_some_and(|n| BROWSERS.contains(&n.as_str()))
}

/// Does `word` appear in `text` as a whole word (not inside another word)?
fn has_word(text: &str, word: &str) -> bool {
    let bounded = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let mut from = 0;
    while let Some(i) = text[from..].find(word) {
        let start = from + i;
        let end = start + word.len();
        if bounded(text[..start].chars().next_back()) && bounded(text[end..].chars().next()) {
            return true;
        }
        from = start + word.len().max(1);
        if from >= text.len() {
            break;
        }
    }
    false
}

/// The streaming site a browser window title shows, if any.
pub fn streaming_site(title: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    STREAMING_SITES.iter().find(|(kw, _)| has_word(&t, kw)).map(|(_, name)| *name)
}

/// What the PC is doing in this sample.
pub fn classify(sample: &Sample, games: &[KnownGame]) -> Activity {
    let names: HashMap<u32, String> = sample
        .processes
        .iter()
        .filter_map(|(pid, exe)| Some((*pid, normalize_exe(exe)?)))
        .collect();
    let mut running: Vec<&String> = names.values().collect();
    running.sort();
    for exe in running {
        if let Some(g) = games.iter().find(|g| &g.exe == exe) {
            return Activity::Game { name: g.name.clone() };
        }
    }

    let audible: HashSet<&String> = sample.audible.iter().filter_map(|p| names.get(p)).collect();
    for (pid, title) in &sample.windows {
        let Some(exe) = names.get(pid) else { continue };
        if !audible.contains(exe) {
            continue;
        }
        if let Some(app) = video_player(exe) {
            return Activity::Video { app: app.to_string() };
        }
        if is_browser(exe) {
            if let Some(site) = streaming_site(title) {
                return Activity::Video { app: site.to_string() };
            }
        }
    }
    Activity::Idle
}

/// What the [`Detector`] has settled on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Detected {
    /// The game that is running.
    pub game: Option<String>,
    /// The player or site that has been playing video.
    pub video: Option<String>,
    /// Seconds since any app last played sound (or video was last seen).
    pub quiet_secs: u64,
}

/// Smooths [`classify`] results over time (see the module docs).
#[derive(Debug, Clone, Default)]
pub struct Detector {
    video_first: Option<u64>,
    video_last: Option<u64>,
    video: Option<String>,
    game: Option<String>,
    game_last: u64,
    sound_last: Option<u64>,
}

impl Detector {
    /// Feed one sample's activity. `sound` = some app is playing sound.
    pub fn update(&mut self, activity: &Activity, sound: bool, now: u64) -> Detected {
        let since = |t: u64| now.saturating_sub(t);
        if sound || self.sound_last.is_none() {
            self.sound_last = Some(now);
        }

        match activity {
            Activity::Game { name } => {
                self.game = Some(name.clone());
                self.game_last = now;
            }
            _ if self.game.is_some() && since(self.game_last) >= GAME_OFF_AFTER => self.game = None,
            _ => {}
        }

        match activity {
            Activity::Video { app } => {
                if self.video.is_none() && self.video_last.is_some_and(|l| since(l) > VIDEO_GAP) {
                    self.video_first = None;
                }
                let first = *self.video_first.get_or_insert(now);
                self.video_last = Some(now);
                if self.video.is_some() || since(first) >= VIDEO_ON_AFTER {
                    self.video = Some(app.clone());
                }
            }
            _ => {
                let last = self.video_last;
                if self.video.is_some() && last.is_none_or(|l| since(l) >= VIDEO_OFF_AFTER) {
                    self.video = None;
                    self.video_first = None;
                } else if self.video.is_none() && last.is_some_and(|l| since(l) > VIDEO_GAP) {
                    self.video_first = None;
                }
            }
        }

        let heard = match (self.sound_last, self.video.as_ref().and(self.video_last)) {
            (Some(s), Some(v)) => s.max(v),
            (Some(s), None) => s,
            (None, v) => v.unwrap_or(now),
        };
        Detected { game: self.game.clone(), video: self.video.clone(), quiet_secs: since(heard) }
    }

    pub fn video_on(&self) -> bool {
        self.video.is_some()
    }
}

/// The automatic switches, as set in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoConfig {
    /// Sleep mode on while a video plays.
    pub auto_sleep: bool,
    /// Boost on while a known game runs.
    pub auto_boost_games: bool,
    /// Put the PC to sleep once a video has ended and nothing has happened
    /// for `bedtime_after_secs`.
    pub bedtime: bool,
    pub bedtime_after_secs: u64,
}

/// What should be on right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wants {
    /// Sleep mode, held by the automatic switch.
    pub auto_sleep: bool,
    /// Boost, held by the automatic switch.
    pub auto_boost: bool,
    /// A game started while Sleep mode is on (however it was turned on): end it.
    pub end_sleep_for_game: bool,
}

/// `snoozed`: you turned Sleep mode off while this video was playing, so it
/// stays off until the video ends.
pub fn decide(d: &Detected, cfg: &AutoConfig, sleep_on: bool, snoozed: bool) -> Wants {
    let gaming = d.game.is_some();
    Wants {
        auto_sleep: cfg.auto_sleep && d.video.is_some() && !gaming && !snoozed,
        auto_boost: cfg.auto_boost_games && gaming,
        end_sleep_for_game: gaming && sleep_on,
    }
}

/// The bedtime timer is armed while Sleep mode is on, and stays armed after
/// it ends only while nobody has touched the mouse or keyboard since the last
/// sound (you fell asleep, rather than got up and kept using the PC).
pub fn keep_armed(sleep_on: bool, armed: bool, input_idle_secs: u64, quiet_secs: u64) -> bool {
    sleep_on || (armed && input_idle_secs >= quiet_secs)
}

/// Time to put the PC to sleep: the timer is on and armed, no game and no
/// video, and no sound and no input for the whole wait.
pub fn bedtime_due(cfg: &AutoConfig, armed: bool, d: &Detected, input_idle_secs: u64) -> bool {
    cfg.bedtime
        && armed
        && d.game.is_none()
        && d.video.is_none()
        && d.quiet_secs >= cfg.bedtime_after_secs
        && input_idle_secs >= cfg.bedtime_after_secs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn games() -> Vec<KnownGame> {
        vec![KnownGame::new("RustClient.exe", "Rust").unwrap(), KnownGame::new("cs2", "Counter-Strike 2").unwrap()]
    }

    fn sample(procs: &[(u32, &str)], windows: &[(u32, &str)], audible: &[u32]) -> Sample {
        Sample {
            processes: procs.iter().map(|(p, n)| (*p, n.to_string())).collect(),
            windows: windows.iter().map(|(p, t)| (*p, t.to_string())).collect(),
            audible: audible.to_vec(),
            input_idle_secs: 0,
        }
    }

    fn video(app: &str) -> Activity {
        Activity::Video { app: app.into() }
    }

    const CFG: AutoConfig = AutoConfig { auto_sleep: true, auto_boost_games: true, bedtime: true, bedtime_after_secs: 1800 };

    #[test]
    fn a_known_game_is_a_game_and_beats_video() {
        let s = sample(
            &[(10, "RustClient.exe"), (20, "vlc.exe")],
            &[(10, "Rust"), (20, "Movie.mkv - VLC media player")],
            &[10, 20],
        );
        assert_eq!(classify(&s, &games()), Activity::Game { name: "Rust".into() });
        let s = sample(&[(10, "CS2.EXE")], &[], &[]);
        assert_eq!(classify(&s, &games()), Activity::Game { name: "Counter-Strike 2".into() });
    }

    #[test]
    fn a_player_playing_sound_is_video() {
        let s = sample(&[(20, "vlc.exe")], &[(20, "Movie.mkv - VLC media player")], &[20]);
        assert_eq!(classify(&s, &games()), video("VLC"));
        let s = sample(&[(5, "PotPlayerMini64.exe")], &[(5, "film.mp4")], &[5]);
        assert_eq!(classify(&s, &games()), video("PotPlayer"));
    }

    #[test]
    fn a_silent_or_windowless_player_is_not_video() {
        let silent = sample(&[(20, "vlc.exe")], &[(20, "Movie.mkv - VLC media player")], &[]);
        assert_eq!(classify(&silent, &games()), Activity::Idle);
        let no_window = sample(&[(20, "vlc.exe")], &[], &[20]);
        assert_eq!(classify(&no_window, &games()), Activity::Idle);
    }

    #[test]
    fn a_browser_on_a_streaming_site_with_sound_is_video() {
        // Chrome plays sound from a helper process, not the window's process.
        let s = sample(
            &[(30, "chrome.exe"), (31, "chrome.exe")],
            &[(30, "Lo-fi beats to sleep to - YouTube - Google Chrome")],
            &[31],
        );
        assert_eq!(classify(&s, &games()), video("YouTube"));
        let s = sample(&[(40, "msedge.exe")], &[(40, "Netflix and 2 more pages - Personal - Microsoft Edge")], &[40]);
        assert_eq!(classify(&s, &games()), video("Netflix"));
        let s = sample(&[(50, "firefox.exe")], &[(50, "Watch Andor | Disney+ — Mozilla Firefox")], &[50]);
        assert_eq!(classify(&s, &games()), video("Disney+"));
    }

    #[test]
    fn a_browser_elsewhere_or_without_sound_is_not_video() {
        let other_site = sample(&[(30, "chrome.exe")], &[(30, "Inbox - Gmail - Google Chrome")], &[30]);
        assert_eq!(classify(&other_site, &games()), Activity::Idle);
        let muted = sample(&[(30, "chrome.exe")], &[(30, "Trailer - YouTube - Google Chrome")], &[]);
        assert_eq!(classify(&muted, &games()), Activity::Idle);
        // A site name inside another word doesn't count ("complex" isn't Plex).
        let word = sample(&[(30, "chrome.exe")], &[(30, "A complex topic - Wikipedia")], &[30]);
        assert_eq!(classify(&word, &games()), Activity::Idle);
        // Another app's window with a streaming title isn't a browser.
        let editor = sample(&[(60, "notepad.exe")], &[(60, "youtube links.txt - Notepad")], &[60]);
        assert_eq!(classify(&editor, &games()), Activity::Idle);
    }

    #[test]
    fn site_matching() {
        assert_eq!(streaming_site("Twitch"), Some("Twitch"));
        assert_eq!(streaming_site("Episode 3 - Crunchyroll"), Some("Crunchyroll"));
        assert_eq!(streaming_site("Amazon.com: Prime Video: The Boys"), Some("Prime Video"));
        assert_eq!(streaming_site("Plex"), Some("Plex"));
        assert_eq!(streaming_site("Perplexity"), None);
        assert_eq!(streaming_site("youtuber news"), None);
        assert_eq!(video_player(r"C:\Program Files\VideoLAN\VLC\VLC.EXE"), Some("VLC"));
        assert_eq!(video_player("spotify.exe"), None);
    }

    #[test]
    fn video_counts_after_a_minute_and_survives_pauses() {
        let mut d = Detector::default();
        assert_eq!(d.update(&video("YouTube"), true, 0).video, None);
        assert_eq!(d.update(&video("YouTube"), true, 30).video, None);
        assert_eq!(d.update(&video("YouTube"), true, 60).video.as_deref(), Some("YouTube"));
        // Paused for two minutes: still on.
        assert!(d.update(&Activity::Idle, false, 120).video.is_some());
        assert!(d.update(&Activity::Idle, false, 230).video.is_some());
        // Three minutes after it was last seen: off.
        assert_eq!(d.update(&Activity::Idle, false, 240).video, None);
    }

    #[test]
    fn a_long_gap_restarts_the_wait() {
        let mut d = Detector::default();
        d.update(&video("VLC"), true, 0);
        d.update(&Activity::Idle, false, 20);
        // Seen again 50 s after it was last seen: the minute starts over.
        assert_eq!(d.update(&video("VLC"), true, 50).video, None);
        assert_eq!(d.update(&video("VLC"), true, 80).video, None);
        assert_eq!(d.update(&video("VLC"), true, 110).video.as_deref(), Some("VLC"));
    }

    #[test]
    fn a_short_gap_does_not_restart_the_wait() {
        let mut d = Detector::default();
        d.update(&video("VLC"), true, 0);
        d.update(&Activity::Idle, true, 30);
        assert_eq!(d.update(&video("VLC"), true, 40).video, None);
        assert_eq!(d.update(&video("VLC"), true, 60).video.as_deref(), Some("VLC"));
    }

    #[test]
    fn games_count_at_once_and_end_twenty_seconds_after_closing() {
        let mut d = Detector::default();
        let rust = Activity::Game { name: "Rust".into() };
        assert_eq!(d.update(&rust, false, 0).game.as_deref(), Some("Rust"));
        assert!(d.update(&Activity::Idle, false, 10).game.is_some(), "one missed snapshot isn't an exit");
        assert_eq!(d.update(&Activity::Idle, false, 20).game, None);
    }

    #[test]
    fn quiet_time_counts_from_the_last_sound() {
        let mut d = Detector::default();
        assert_eq!(d.update(&Activity::Idle, false, 100).quiet_secs, 0, "starts counting when watching starts");
        assert_eq!(d.update(&Activity::Idle, true, 200).quiet_secs, 0);
        assert_eq!(d.update(&Activity::Idle, false, 500).quiet_secs, 300);
    }

    #[test]
    fn decisions() {
        let watching = Detected { video: Some("YouTube".into()), ..Default::default() };
        let playing = Detected { game: Some("Rust".into()), video: Some("YouTube".into()), ..Default::default() };
        let idle = Detected::default();

        let w = decide(&watching, &CFG, false, false);
        assert!(w.auto_sleep && !w.auto_boost && !w.end_sleep_for_game);
        assert!(!decide(&watching, &CFG, false, true).auto_sleep, "snoozed by you");
        let off = AutoConfig { auto_sleep: false, ..CFG };
        assert!(!decide(&watching, &off, false, false).auto_sleep, "switch turned off");

        // A game wins over video, Boosts, and ends Sleep mode however it was turned on.
        let g = decide(&playing, &CFG, true, false);
        assert!(!g.auto_sleep && g.auto_boost && g.end_sleep_for_game);
        let no_boost = AutoConfig { auto_boost_games: false, ..CFG };
        let g = decide(&playing, &no_boost, true, false);
        assert!(!g.auto_boost && g.end_sleep_for_game, "Sleep mode always ends for a game");

        assert_eq!(decide(&idle, &CFG, true, false), Wants::default());
    }

    #[test]
    fn bedtime_timer() {
        let quiet = Detected { quiet_secs: 1800, ..Default::default() };
        assert!(bedtime_due(&CFG, true, &quiet, 1800));
        assert!(!bedtime_due(&CFG, false, &quiet, 1800), "not armed");
        assert!(!bedtime_due(&AutoConfig { bedtime: false, ..CFG }, true, &quiet, 1800), "timer off");
        assert!(!bedtime_due(&CFG, true, &quiet, 60), "someone used the mouse");
        let short = Detected { quiet_secs: 600, ..Default::default() };
        assert!(!bedtime_due(&CFG, true, &short, 1800), "sound 10 minutes ago");
        let video = Detected { quiet_secs: 1800, video: Some("VLC".into()), ..Default::default() };
        assert!(!bedtime_due(&CFG, true, &video, 1800));
        let game = Detected { quiet_secs: 1800, game: Some("Rust".into()), ..Default::default() };
        assert!(!bedtime_due(&CFG, true, &game, 1800), "never while a game runs");
    }

    #[test]
    fn arming() {
        assert!(keep_armed(true, false, 0, 0), "Sleep mode on arms it");
        // Sleep mode ended by itself after the film, nobody touched anything.
        assert!(keep_armed(false, true, 900, 600));
        // You moved the mouse after the last sound: you're up, timer off.
        assert!(!keep_armed(false, true, 30, 600));
        assert!(!keep_armed(false, false, 900, 600), "never armed");
    }
}
