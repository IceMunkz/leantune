//! Sleep mode and activity detection.
//!
//! - [`power`]: what Sleep mode changes in Windows' power settings (Balanced
//!   plan, CPU turbo off, optionally a CPU speed cap) and how exactly that is
//!   put back. Works on any [`leantune_core::SystemOps`], so it is tested
//!   against the fake system.
//! - [`activity`]: what the PC is doing (a game, a video, nothing special),
//!   from a [`Sample`] of process names, window titles and which apps are
//!   playing sound, plus the timing rules that decide when to switch.
//! - [`sample`] reads that from Windows. It never opens a handle to another
//!   process: process names come from a snapshot, window titles from the
//!   window manager and sound from the audio mixer, so anti-cheat sees
//!   nothing it could mistake for a cheat.

pub mod activity;
pub mod power;
#[cfg(windows)]
mod win;

pub use activity::{
    bedtime_due, classify, decide, keep_armed, streaming_site, video_player, Activity, AutoConfig, Detected,
    Detector, KnownGame, Sample, Wants,
};
pub use power::{PowerChanges, SettingChange, Strength};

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
