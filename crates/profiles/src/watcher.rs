//! The watcher thread: feeds process starts/exits into a [`Tracker`] and
//! calls back on profile transitions.
//!
//! Event sources:
//! - **WMI** (elevated): start/stop trace subscriptions push messages; the
//!   watcher thread blocks on its channel with no timeout while no profile is
//!   active. While one is, it re-checks the tracked pids every 30 s in case an
//!   exit event was lost.
//! - **Poll** (fallback, e.g. not elevated): a process snapshot every 2 s, and
//!   none at all while there are no enabled profiles.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::os;
use crate::tracker::Tracker;
use crate::{EventCallback, GameProfile, ProfileEvent};

pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(2);
const RECONCILE_INTERVAL: Duration = Duration::from_secs(30);
const WMI_READY_TIMEOUT: Duration = Duration::from_secs(10);

/// How the watcher learns about process starts and exits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchMode {
    /// WMI process trace events (needs elevation); idle cost ~0.
    Wmi,
    /// Process snapshot every 2 s (only while a profile is enabled).
    Poll,
}

impl WatchMode {
    fn to_u8(self) -> u8 {
        match self {
            WatchMode::Wmi => 0,
            WatchMode::Poll => 1,
        }
    }
    fn from_u8(v: u8) -> WatchMode {
        if v == 0 {
            WatchMode::Wmi
        } else {
            WatchMode::Poll
        }
    }
}

pub(crate) enum Msg {
    ProcessStarted { pid: u32, exe: String },
    ProcessExited { pid: u32 },
    SetProfiles(Vec<GameProfile>),
    /// The WMI source died; switch to polling.
    SourceFailed(String),
    Shutdown,
}

pub(crate) struct Inner {
    tx: Sender<Msg>,
    wmi_stop: Arc<AtomicBool>,
    mode: Arc<AtomicU8>,
    thread: Option<JoinHandle<()>>,
}

impl Inner {
    pub(crate) fn start(
        profiles: Vec<GameProfile>,
        on_event: EventCallback,
        try_wmi: bool,
    ) -> anyhow::Result<Inner> {
        let (tx, rx) = mpsc::channel::<Msg>();
        let wmi_stop = Arc::new(AtomicBool::new(false));

        let mut mode = WatchMode::Poll;
        if try_wmi {
            match start_wmi(&tx, &wmi_stop) {
                Ok(()) => mode = WatchMode::Wmi,
                Err(e) => {
                    wmi_stop.store(true, Ordering::SeqCst);
                    log::info!("WMI process events unavailable ({e:#}); polling every 2 s");
                }
            }
        }
        let mode = Arc::new(AtomicU8::new(mode.to_u8()));
        let thread_mode = mode.clone();
        let thread_stop = wmi_stop.clone();
        let thread = std::thread::Builder::new()
            .name("leantune-profile-watcher".into())
            .stack_size(256 * 1024)
            .spawn(move || run(rx, profiles, on_event, thread_mode, thread_stop))?;
        Ok(Inner {
            tx,
            wmi_stop,
            mode,
            thread: Some(thread),
        })
    }

    pub(crate) fn mode(&self) -> WatchMode {
        WatchMode::from_u8(self.mode.load(Ordering::SeqCst))
    }

    pub(crate) fn set_profiles(&self, profiles: Vec<GameProfile>) {
        let _ = self.tx.send(Msg::SetProfiles(profiles));
    }

    pub(crate) fn shutdown(&mut self) {
        self.wmi_stop.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Msg::Shutdown);
        if let Some(t) = self.thread.take() {
            // Don't deadlock when stopped from inside the callback.
            if t.thread().id() != std::thread::current().id() {
                let _ = t.join();
            }
        }
        // The WMI threads notice the flag within a few seconds and exit on
        // their own; they no longer call back once the watcher thread is gone.
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn start_wmi(tx: &Sender<Msg>, stop: &Arc<AtomicBool>) -> anyhow::Result<()> {
    use crate::wmi::{spawn, Trace};
    spawn(Trace::Start, tx.clone(), stop.clone(), WMI_READY_TIMEOUT)?;
    spawn(Trace::Stop, tx.clone(), stop.clone(), WMI_READY_TIMEOUT)?;
    Ok(())
}

fn emit(on_event: &EventCallback, events: Vec<ProfileEvent>) {
    for ev in events {
        log::info!("profile event: {ev:?}");
        let cb = std::panic::AssertUnwindSafe(|| on_event(ev));
        if std::panic::catch_unwind(cb).is_err() {
            log::error!("profile event callback panicked");
        }
    }
}

fn run(
    rx: Receiver<Msg>,
    profiles: Vec<GameProfile>,
    on_event: EventCallback,
    mode: Arc<AtomicU8>,
    wmi_stop: Arc<AtomicBool>,
) {
    let mut tracker = Tracker::new(&profiles);
    // Profiles whose game is already running become active right away.
    if !tracker.is_empty() {
        emit(&on_event, tracker.sync(&os::snapshot()));
    }

    loop {
        let current = WatchMode::from_u8(mode.load(Ordering::SeqCst));
        let timeout = match current {
            _ if tracker.is_empty() => None,
            WatchMode::Poll => Some(POLL_INTERVAL),
            WatchMode::Wmi if tracker.has_active() => Some(RECONCILE_INTERVAL),
            WatchMode::Wmi => None,
        };
        let msg = match timeout {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(t) => rx.recv_timeout(t),
        };
        match msg {
            Ok(Msg::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Msg::SetProfiles(p)) => {
                let snap = os::snapshot();
                emit(&on_event, tracker.set_profiles(&p, &snap));
            }
            Ok(Msg::ProcessStarted { pid, exe }) => {
                if current != WatchMode::Wmi || tracker.is_empty() {
                    continue;
                }
                // The trace's name can be truncated; prefer the real image name.
                // This also tells us if the process already exited (events
                // from the two subscriptions can arrive out of order).
                let probe = os::probe(pid);
                let name = probe.exe.unwrap_or(exe);
                if probe.alive && tracker.is_watched(&name) {
                    emit(&on_event, tracker.process_started(pid, &name));
                }
            }
            Ok(Msg::ProcessExited { pid }) => {
                if current == WatchMode::Wmi {
                    emit(&on_event, tracker.process_exited(pid));
                }
            }
            Ok(Msg::SourceFailed(e)) => {
                if current == WatchMode::Wmi {
                    log::warn!("WMI process events failed ({e}); falling back to polling");
                    wmi_stop.store(true, Ordering::SeqCst);
                    mode.store(WatchMode::Poll.to_u8(), Ordering::SeqCst);
                    emit(&on_event, tracker.sync(&os::snapshot()));
                }
            }
            Err(RecvTimeoutError::Timeout) => match current {
                WatchMode::Poll => emit(&on_event, tracker.sync(&os::snapshot())),
                WatchMode::Wmi => {
                    for pid in tracker.tracked_pids() {
                        if !os::probe(pid).alive {
                            emit(&on_event, tracker.process_exited(pid));
                        }
                    }
                }
            },
        }
    }
}
