//! Store tests (temp dirs only) and OS-layer tests that only touch processes
//! this test spawns itself.

use super::*;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

fn profile(id: &str, exes: &[&str]) -> GameProfile {
    GameProfile {
        id: id.into(),
        name: format!("Profile {id}"),
        executables: exes.iter().map(|s| s.to_string()).collect(),
        tweak_ids: vec![],
        gpu: None,
        priority: None,
        enabled: true,
        boost: false,
    }
}

// ---------------------------------------------------------------- store

#[test]
fn store_starts_empty_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("profiles.json");
    let mut store = ProfileStore::open(path.clone()).unwrap();
    assert!(store.list().is_empty());
    assert!(!path.exists(), "open must not create the file");

    let mut cs = profile("cs", &["cs2.exe"]);
    cs.tweak_ids = vec!["gaming.game_mode".into()];
    cs.gpu = Some(GpuSettings {
        core_offset_mhz: 50,
        mem_offset_mhz: 200,
        power_limit_pct: Some(105),
    });
    cs.priority = Some(Priority::High);
    let list = store.save(cs.clone()).unwrap();
    assert_eq!(list, vec![cs.clone()]);
    store.save(profile("other", &["x.exe"])).unwrap();

    let reopened = ProfileStore::open(path.clone()).unwrap();
    assert_eq!(reopened.list(), store.list());
    assert!(!dir.path().join("sub").join("profiles.json.tmp").exists());

    // Replace keeps position.
    let mut cs2 = cs.clone();
    cs2.name = "Counter-Strike 2".into();
    let list = store.save(cs2).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "Counter-Strike 2");

    let list = store.delete("cs").unwrap();
    assert_eq!(list.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["other"]);
    let list = store.delete("does-not-exist").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(ProfileStore::open(path).unwrap().list().len(), 1);
}

#[test]
fn store_cleans_input_and_assigns_ids() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProfileStore::open(dir.path().join("profiles.json")).unwrap();
    let mut p = profile("", &[" CS2.exe ", r"C:\Games\cs2.EXE", "", r#""D:\x\Helper.exe""#]);
    p.name = "  ".into();
    p.tweak_ids = vec!["a".into(), " a ".into(), "".into(), "b".into()];
    let list = store.save(p.clone()).unwrap();
    let saved = &list[0];
    assert!(saved.id.starts_with("profile-"));
    assert_eq!(saved.executables, vec!["CS2.exe", "Helper.exe"]);
    assert_eq!(saved.tweak_ids, vec!["a", "b"]);
    assert_eq!(saved.name, "CS2.exe");

    let list = store.save(p).unwrap();
    assert_eq!(list.len(), 2);
    assert_ne!(list[0].id, list[1].id);
}

#[test]
fn store_moves_corrupt_file_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    std::fs::write(&path, b"{ not json").unwrap();
    let store = ProfileStore::open(path.clone()).unwrap();
    assert!(store.list().is_empty());
    assert!(!path.exists());
    let kept: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("profiles.json.corrupt-"))
        .collect();
    assert_eq!(kept.len(), 1);
}

#[test]
fn json_shapes() {
    let v: serde_json::Value = serde_json::to_value(ProfileEvent::Started {
        profile_id: "cs".into(),
        pid: 42,
    })
    .unwrap();
    assert_eq!(v, serde_json::json!({"event": "started", "profile_id": "cs", "pid": 42}));
    let p: GameProfile = serde_json::from_value(serde_json::json!({
        "id": "a", "name": "A", "executables": ["a.exe"], "priority": "above_normal"
    }))
    .unwrap();
    assert!(p.enabled, "enabled defaults to true");
    assert_eq!(p.priority, Some(Priority::AboveNormal));
    assert!(p.tweak_ids.is_empty() && p.gpu.is_none());
}

#[test]
fn write_atomic_replaces_existing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.json");
    write_atomic(&path, b"one").unwrap();
    write_atomic(&path, b"two").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"two");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

// ---------------------------------------------------------------- OS layer

/// Watcher tests share the exe name "ping.exe", so run them one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

struct Ping(std::process::Child);

impl Ping {
    fn spawn(seconds: u32) -> Ping {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let child = std::process::Command::new("ping")
            .args(["-n", &seconds.to_string(), "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .expect("spawn ping");
        Ping(child)
    }
    fn pid(&self) -> u32 {
        self.0.id()
    }
    fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Ping {
    fn drop(&mut self) {
        self.end();
    }
}

fn channel_callback() -> (EventCallback, mpsc::Receiver<ProfileEvent>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let cb: EventCallback = Box::new(move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    });
    (cb, rx)
}

fn wait_for(rx: &mpsc::Receiver<ProfileEvent>, want: impl Fn(&ProfileEvent) -> bool) -> ProfileEvent {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(ev) if want(&ev) => return ev,
            Ok(other) => eprintln!("ignored event {other:?}"),
            Err(_) => panic!("timed out waiting for event"),
        }
    }
}

#[test]
fn snapshot_and_probe_see_this_process() {
    let me = std::process::id();
    let snap = process_snapshot();
    assert!(snap.len() > 10);
    let mine = snap.iter().find(|(pid, _)| *pid == me).expect("own pid in snapshot");
    let exe = std::env::current_exe().unwrap();
    let exe_name = exe.file_name().unwrap().to_string_lossy();
    assert!(mine.1.eq_ignore_ascii_case(&exe_name));
    let probe = probe_process(me);
    assert!(probe.alive);
    assert!(probe.exe.unwrap().eq_ignore_ascii_case(&exe_name));
    assert!(running_process_names()
        .iter()
        .any(|n| n.eq_ignore_ascii_case(&exe_name)));
}

#[test]
fn probe_reports_exited_child() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut ping = Ping::spawn(30);
    let pid = ping.pid();
    assert!(probe_process(pid).alive);
    assert!(probe_process(pid)
        .exe
        .unwrap()
        .eq_ignore_ascii_case("PING.EXE"));
    ping.end();
    assert!(!probe_process(pid).alive);
}

#[test]
fn priority_of_own_child() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut ping = Ping::spawn(30);
    let pid = ping.pid();
    // The child inherits this process's priority class, which isn't always
    // Normal (CI runners start jobs below normal), so start from a known one.
    set_process_priority(pid, Priority::Normal).unwrap();
    assert_eq!(process_priority(pid).unwrap(), Some(Priority::Normal));
    set_process_priority(pid, Priority::AboveNormal).unwrap();
    assert_eq!(process_priority(pid).unwrap(), Some(Priority::AboveNormal));
    set_process_priority(pid, Priority::High).unwrap();
    assert_eq!(process_priority(pid).unwrap(), Some(Priority::High));
    set_process_priority(pid, Priority::Normal).unwrap();
    assert_eq!(process_priority(pid).unwrap(), Some(Priority::Normal));
    ping.end();
    assert!(set_process_priority(pid, Priority::High).is_err());
    assert!(set_process_priority(0, Priority::High).is_err());
    assert!(set_process_priority(4, Priority::High).is_err());
}

fn watch_child(watcher_start: fn(Vec<GameProfile>, EventCallback) -> anyhow::Result<ProfileWatcher>) -> WatchMode {
    let (cb, rx) = channel_callback();
    let watcher = watcher_start(vec![profile("p", &["PING"])], cb).unwrap();
    let mode = watcher.mode();
    let t0 = Instant::now();
    let mut ping = Ping::spawn(30);
    let ev = wait_for(&rx, |e| matches!(e, ProfileEvent::Started { .. }));
    eprintln!("[{mode:?}] Started after {:?}: {ev:?}", t0.elapsed());
    assert_eq!(
        ev,
        ProfileEvent::Started {
            profile_id: "p".into(),
            pid: ping.pid()
        }
    );
    let t1 = Instant::now();
    ping.end();
    let ev = wait_for(&rx, |e| matches!(e, ProfileEvent::Exited { .. }));
    eprintln!("[{mode:?}] Exited after {:?}", t1.elapsed());
    assert_eq!(ev, ProfileEvent::Exited { profile_id: "p".into() });
    watcher.stop();
    mode
}

#[test]
fn polling_watcher_detects_own_child() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(watch_child(ProfileWatcher::start_polling), WatchMode::Poll);
}

#[test]
fn default_watcher_detects_own_child() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mode = watch_child(ProfileWatcher::start);
    eprintln!("default watcher mode (elevated = {}): {mode:?}", leantune_core::is_elevated());
}

#[test]
fn set_profiles_picks_up_running_child() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (cb, rx) = channel_callback();
    let watcher = ProfileWatcher::start(vec![], cb).unwrap();
    let ping = Ping::spawn(30);
    watcher.set_profiles(vec![profile("late", &["ping.exe"])]);
    let ev = wait_for(&rx, |_| true);
    assert_eq!(
        ev,
        ProfileEvent::Started {
            profile_id: "late".into(),
            pid: ping.pid()
        }
    );
    watcher.set_profiles(vec![]);
    assert_eq!(
        wait_for(&rx, |_| true),
        ProfileEvent::Exited {
            profile_id: "late".into()
        }
    );
    watcher.stop();
    drop(ping);
}

/// Reports whether the WMI subscription works in this process (it needs
/// elevation). Never fails; prints the outcome.
#[test]
fn wmi_subscription_probe() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let (tx, _rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let res = crate::wmi::spawn(crate::wmi::Trace::Start, tx, stop.clone(), Duration::from_secs(10));
    stop.store(true, Ordering::SeqCst);
    eprintln!(
        "WMI start-trace subscription (elevated = {}): {:?}",
        leantune_core::is_elevated(),
        res.map_err(|e| e.to_string())
    );
}

#[test]
fn stop_is_prompt_and_silent() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (cb, rx) = channel_callback();
    let watcher = ProfileWatcher::start(vec![profile("p", &["no-such-game.exe"])], cb).unwrap();
    let t = Instant::now();
    watcher.stop();
    assert!(t.elapsed() < Duration::from_secs(1), "stop took {:?}", t.elapsed());
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}
