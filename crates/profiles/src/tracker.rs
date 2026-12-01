//! Pure matching/counting logic for the profile watcher, independent of how
//! process starts and exits are observed.
//!
//! A profile becomes active when the first process whose exe name matches one
//! of its executables starts, and inactive when the last such process exits.

use std::collections::{BTreeSet, HashMap};

use crate::{GameProfile, ProfileEvent};

/// Normalize an executable name for matching: file-name part only, trimmed,
/// lowercased, with `.exe` appended when there is no extension.
/// `"C:\Games\CS2.EXE"` → `"cs2.exe"`, `"cs2"` → `"cs2.exe"`.
pub fn normalize_exe(name: &str) -> Option<String> {
    let trimmed = name.trim().trim_matches('"').trim();
    let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    if file.is_empty() || file == "." || file == ".." {
        return None;
    }
    let lower = file.to_lowercase();
    if std::path::Path::new(&lower).extension().is_some() {
        Some(lower)
    } else {
        Some(format!("{lower}.exe"))
    }
}

#[derive(Debug, Clone)]
struct Watched {
    id: String,
    exes: Vec<String>,
}

/// Tracks which watched processes are running and which profiles are active.
#[derive(Debug, Default)]
pub struct Tracker {
    profiles: Vec<Watched>,
    /// Every running pid that matches at least one profile → normalized exe.
    pids: HashMap<u32, String>,
    /// Active profile id → its running pids (never empty).
    active: HashMap<String, BTreeSet<u32>>,
}

impl Tracker {
    /// Only enabled profiles with at least one valid executable are watched.
    /// Duplicate ids: the first one wins.
    pub fn new(profiles: &[GameProfile]) -> Tracker {
        let mut watched: Vec<Watched> = Vec::new();
        for p in profiles.iter().filter(|p| p.enabled) {
            if watched.iter().any(|w| w.id == p.id) {
                continue;
            }
            let mut exes: Vec<String> = Vec::new();
            for e in p.executables.iter().filter_map(|e| normalize_exe(e)) {
                if !exes.contains(&e) {
                    exes.push(e);
                }
            }
            if !exes.is_empty() {
                watched.push(Watched {
                    id: p.id.clone(),
                    exes,
                });
            }
        }
        Tracker {
            profiles: watched,
            ..Default::default()
        }
    }

    /// True when no profile is being watched.
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }

    /// True when some profile's process is running.
    pub fn has_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Does this exe name belong to any watched profile?
    pub fn is_watched(&self, exe: &str) -> bool {
        match normalize_exe(exe) {
            Some(n) => self.profiles.iter().any(|p| p.exes.contains(&n)),
            None => false,
        }
    }

    /// Ids of the active profiles, in profile order.
    pub fn active_profiles(&self) -> Vec<String> {
        self.profiles
            .iter()
            .filter(|p| self.active.contains_key(&p.id))
            .map(|p| p.id.clone())
            .collect()
    }

    /// Pids currently counted, sorted.
    pub fn tracked_pids(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.pids.keys().copied().collect();
        v.sort_unstable();
        v
    }

    /// A process started. Duplicate notifications are ignored.
    pub fn process_started(&mut self, pid: u32, exe: &str) -> Vec<ProfileEvent> {
        let Some(name) = normalize_exe(exe) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        match self.pids.get(&pid) {
            Some(existing) if *existing == name => return events,
            // Same pid, different exe: the old process is gone (pid reuse).
            Some(_) => events.extend(self.process_exited(pid)),
            None => {}
        }
        let mut matched = false;
        for p in &self.profiles {
            if !p.exes.contains(&name) {
                continue;
            }
            matched = true;
            let set = self.active.entry(p.id.clone()).or_default();
            let was_empty = set.is_empty();
            set.insert(pid);
            if was_empty {
                events.push(ProfileEvent::Started {
                    profile_id: p.id.clone(),
                    pid,
                });
            }
        }
        if matched {
            self.pids.insert(pid, name);
        }
        events
    }

    /// A process exited. Unknown pids are ignored.
    pub fn process_exited(&mut self, pid: u32) -> Vec<ProfileEvent> {
        let mut events = Vec::new();
        if self.pids.remove(&pid).is_none() {
            return events;
        }
        for p in &self.profiles {
            let now_empty = match self.active.get_mut(&p.id) {
                Some(set) => set.remove(&pid) && set.is_empty(),
                None => false,
            };
            if now_empty {
                self.active.remove(&p.id);
                events.push(ProfileEvent::Exited {
                    profile_id: p.id.clone(),
                });
            }
        }
        events
    }

    /// Reconcile with a full snapshot of running processes `(pid, exe)`:
    /// exits first, then starts, each in pid order.
    pub fn sync(&mut self, snapshot: &[(u32, String)]) -> Vec<ProfileEvent> {
        let current: HashMap<u32, Option<String>> = snapshot
            .iter()
            .map(|(pid, exe)| (*pid, normalize_exe(exe)))
            .collect();
        let mut events = Vec::new();
        for pid in self.tracked_pids() {
            let gone = match current.get(&pid) {
                Some(Some(n)) => self.pids.get(&pid) != Some(n),
                _ => true,
            };
            if gone {
                events.extend(self.process_exited(pid));
            }
        }
        let mut sorted: Vec<&(u32, String)> = snapshot.iter().collect();
        sorted.sort_by_key(|(pid, _)| *pid);
        for (pid, exe) in sorted {
            events.extend(self.process_started(*pid, exe));
        }
        events
    }

    /// Replace the watched profiles, rebuilding state from `snapshot`.
    /// Profiles that stop being active (removed, disabled, or their exe list no
    /// longer matches) get `Exited`; newly active ones get `Started`.
    pub fn set_profiles(
        &mut self,
        profiles: &[GameProfile],
        snapshot: &[(u32, String)],
    ) -> Vec<ProfileEvent> {
        let mut next = Tracker::new(profiles);
        let _ = next.sync(snapshot);
        let mut events = Vec::new();
        for p in &self.profiles {
            if self.active.contains_key(&p.id) && !next.active.contains_key(&p.id) {
                events.push(ProfileEvent::Exited {
                    profile_id: p.id.clone(),
                });
            }
        }
        for p in &next.profiles {
            if let Some(pids) = next.active.get(&p.id) {
                if !self.active.contains_key(&p.id) {
                    events.push(ProfileEvent::Started {
                        profile_id: p.id.clone(),
                        pid: pids.first().copied().unwrap_or(0),
                    });
                }
            }
        }
        *self = next;
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, exes: &[&str]) -> GameProfile {
        GameProfile {
            id: id.into(),
            name: id.into(),
            executables: exes.iter().map(|s| s.to_string()).collect(),
            tweak_ids: vec![],
            gpu: None,
            priority: None,
            enabled: true,
            boost: false,
        }
    }

    fn started(id: &str, pid: u32) -> ProfileEvent {
        ProfileEvent::Started {
            profile_id: id.into(),
            pid,
        }
    }

    fn exited(id: &str) -> ProfileEvent {
        ProfileEvent::Exited {
            profile_id: id.into(),
        }
    }

    fn snap(items: &[(u32, &str)]) -> Vec<(u32, String)> {
        items.iter().map(|(p, n)| (*p, n.to_string())).collect()
    }

    #[test]
    fn normalize() {
        assert_eq!(normalize_exe("CS2.EXE").as_deref(), Some("cs2.exe"));
        assert_eq!(normalize_exe("  cs2  ").as_deref(), Some("cs2.exe"));
        assert_eq!(
            normalize_exe(r#""C:\Games\Counter Strike\cs2.exe""#).as_deref(),
            Some("cs2.exe")
        );
        assert_eq!(normalize_exe("D:/x/Game.Bin").as_deref(), Some("game.bin"));
        assert_eq!(normalize_exe("   "), None);
        assert_eq!(normalize_exe(r"C:\Games\"), None);
    }

    #[test]
    fn case_insensitive_start_and_exit() {
        let mut t = Tracker::new(&[profile("cs", &["cs2.exe"])]);
        assert!(t.is_watched("CS2.exe"));
        assert!(!t.is_watched("notepad.exe"));
        assert_eq!(t.process_started(10, "CS2.EXE"), vec![started("cs", 10)]);
        assert_eq!(t.active_profiles(), vec!["cs".to_string()]);
        assert_eq!(t.process_exited(10), vec![exited("cs")]);
        assert!(!t.has_active());
    }

    #[test]
    fn counts_multiple_processes() {
        let mut t = Tracker::new(&[profile("g", &["game.exe", "helper.exe"])]);
        assert_eq!(t.process_started(1, "game.exe"), vec![started("g", 1)]);
        assert!(t.process_started(2, "Helper.exe").is_empty());
        assert!(t.process_started(3, "game.exe").is_empty());
        assert!(t.process_exited(1).is_empty());
        assert!(t.process_exited(3).is_empty());
        assert_eq!(t.process_exited(2), vec![exited("g")]);
        // Starts again later.
        assert_eq!(t.process_started(9, "game.exe"), vec![started("g", 9)]);
    }

    #[test]
    fn ignores_unrelated_duplicates_and_unknown_exits() {
        let mut t = Tracker::new(&[profile("g", &["game.exe"])]);
        assert!(t.process_started(5, "explorer.exe").is_empty());
        assert!(t.process_exited(5).is_empty());
        assert!(t.process_exited(77).is_empty());
        assert_eq!(t.process_started(6, "game.exe"), vec![started("g", 6)]);
        assert!(t.process_started(6, "game.exe").is_empty(), "duplicate start");
        assert_eq!(t.process_exited(6), vec![exited("g")]);
        assert!(t.process_exited(6).is_empty(), "duplicate exit");
        assert_eq!(t.tracked_pids(), Vec::<u32>::new());
    }

    #[test]
    fn pid_reuse_with_other_exe_counts_as_exit() {
        let mut t = Tracker::new(&[profile("a", &["a.exe"]), profile("b", &["b.exe"])]);
        t.process_started(4, "a.exe");
        assert_eq!(
            t.process_started(4, "b.exe"),
            vec![exited("a"), started("b", 4)]
        );
    }

    #[test]
    fn several_profiles_can_share_an_exe() {
        let mut t = Tracker::new(&[profile("x", &["game.exe"]), profile("y", &["GAME"])]);
        assert_eq!(
            t.process_started(1, "game.exe"),
            vec![started("x", 1), started("y", 1)]
        );
        assert_eq!(t.process_exited(1), vec![exited("x"), exited("y")]);
    }

    #[test]
    fn disabled_and_empty_profiles_are_not_watched() {
        let mut off = profile("off", &["game.exe"]);
        off.enabled = false;
        let mut t = Tracker::new(&[off, profile("none", &["  "]), profile("none2", &[])]);
        assert!(t.is_empty());
        assert!(t.process_started(1, "game.exe").is_empty());
    }

    #[test]
    fn sync_with_snapshots() {
        let mut t = Tracker::new(&[profile("g", &["game.exe"])]);
        assert_eq!(
            t.sync(&snap(&[(1, "System"), (20, "Game.exe"), (30, "game.exe")])),
            vec![started("g", 20)]
        );
        assert!(t.sync(&snap(&[(30, "game.exe")])).is_empty());
        // Pid 30 now belongs to something else: it exited.
        assert_eq!(t.sync(&snap(&[(30, "other.exe")])), vec![exited("g")]);
        assert!(t.sync(&snap(&[])).is_empty());
    }

    #[test]
    fn set_profiles_emits_transitions() {
        let running = snap(&[(10, "game.exe"), (11, "other.exe")]);
        let mut t = Tracker::new(&[profile("g", &["game.exe"]), profile("o", &["other.exe"])]);
        assert_eq!(t.sync(&running), vec![started("g", 10), started("o", 11)]);

        // Unchanged profiles: nothing happens.
        assert!(t
            .set_profiles(
                &[profile("g", &["game.exe"]), profile("o", &["other.exe"])],
                &running
            )
            .is_empty());

        // "o" disabled, "g" removed, "n" added and already running.
        let mut o = profile("o", &["other.exe"]);
        o.enabled = false;
        let ev = t.set_profiles(&[o, profile("n", &["GAME.EXE"])], &running);
        assert_eq!(ev, vec![exited("g"), exited("o"), started("n", 10)]);
        assert_eq!(t.active_profiles(), vec!["n".to_string()]);

        // Exe list edited so it no longer matches.
        let ev = t.set_profiles(&[profile("n", &["new.exe"])], &running);
        assert_eq!(ev, vec![exited("n")]);
        assert!(!t.has_active());
    }

    #[test]
    fn duplicate_profile_ids_first_wins() {
        let mut t = Tracker::new(&[profile("g", &["a.exe"]), profile("g", &["b.exe"])]);
        assert!(t.process_started(1, "b.exe").is_empty());
        assert_eq!(t.process_started(2, "a.exe"), vec![started("g", 2)]);
    }
}
