//! Sleep mode and activity detection.
//!
//! - [`power`]: what Sleep mode changes in Windows' power settings (Balanced
//!   plan, CPU turbo off, optionally a CPU speed cap) and how exactly that is
//!   put back. Works on any [`leantune_core::SystemOps`], so it is tested
//!   against the fake system.
//! - [`activity`]: what the PC is doing (a game, a video, nothing special),
//!   from a [`Sample`] of process names, window titles and which apps are
//!   playing sound, plus the timing rules that decide when to switch.
//! - [`eco`]: which background apps go into efficiency mode, and
//!   [`throttle`] / [`unthrottle`] to do it and put it back.
//! - [`sample`] reads that from Windows. It never opens a handle to another
//!   process: process names come from a snapshot, window titles from the
//!   window manager and sound from the audio mixer, so anti-cheat sees
//!   nothing it could mistake for a cheat.

pub mod activity;
pub mod eco;
pub mod power;
#[cfg(windows)]
mod win;

pub use activity::{
    bedtime_due, classify, decide, keep_armed, streaming_site, video_player, Activity, AutoConfig, Detected,
    Detector, KnownGame, Sample, Wants,
};
pub use eco::{Proc, Throttled};
pub use power::{PowerChanges, SettingChange, Strength};

/// Background apps to put into efficiency mode right now, as `(pid, exe)`
/// (see [`eco::candidates`]). `games`: known games' exe names, lower-case.
pub fn eco_candidates(audible: &[u32], games: &std::collections::HashSet<String>) -> Vec<(u32, String)> {
    #[cfg(windows)]
    {
        let audible: std::collections::HashSet<u32> = audible.iter().copied().collect();
        eco::candidates(
            &win::scan_processes(),
            win::current_session(),
            std::process::id(),
            &win::windowed_pids(),
            &audible,
            games,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (audible, games);
        Vec::new()
    }
}

/// Efficiency mode for one process (EcoQoS, below-normal priority).
pub fn throttle(pid: u32, name: &str) -> anyhow::Result<Throttled> {
    #[cfg(windows)]
    {
        win::throttle(pid, name)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, name);
        anyhow::bail!("only supported on Windows")
    }
}

/// Put a process back as it was before [`throttle`].
pub fn unthrottle(t: &Throttled) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        win::unthrottle(t)
    }
    #[cfg(not(windows))]
    {
        let _ = t;
        Ok(())
    }
}

/// What the PC is doing right now (see [`Sample`]). Empty off Windows.
pub fn sample() -> Sample {
    #[cfg(windows)]
    {
        win::sample()
    }
    #[cfg(not(windows))]
    {
        Sample::default()
    }
}

/// Put the PC to sleep (Windows' own sleep, not hibernate).
pub fn suspend_pc() -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        win::suspend()
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!("only supported on Windows")
    }
}
