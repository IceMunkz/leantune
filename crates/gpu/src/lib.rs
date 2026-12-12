//! leantune-gpu: GPU detection, telemetry and guarded overclocking.
//!
//! Layout:
//! - [`GpuManager`] holds the policy (safety caps, validation, crash guard)
//!   and is generic over a [`Backend`].
//! - The real Windows backend enumerates adapters with DXGI (virtual and
//!   software adapters skipped) and talks to NVIDIA GPUs through NVML
//!   (`nvml.dll`) with an NVAPI (`nvapi64.dll`) P-state 2.0 fallback for clock
//!   offsets, both loaded at runtime. Other vendors get WDDM telemetry only.
//! - [`fake::FakeBackend`] is an in-memory backend for tests.
//!
//! The free functions below use one process-wide manager with the real
//! backend, created on first use. Public signatures in this file are frozen.

use std::sync::{Mutex, MutexGuard, OnceLock};

use leantune_core::model::GpuSettings;
use serde::{Deserialize, Serialize};

pub use leantune_core::model::GpuSettings as Settings;

mod backend;
mod caps;
pub mod fake;
mod guard;
mod manager;
mod process;
#[cfg(windows)]
mod win;

pub use backend::{Backend, DeviceInfo, DriverCaps, NullBackend, PowerCaps, RawState, WritePlan};
pub use caps::{plan_apply, plan_reset, EffectiveLimits, HARD_CORE_OFFSET_MHZ, HARD_MEM_OFFSET_MHZ};
pub use guard::{GuardEntry, GuardFile};
pub use manager::GpuManager;

#[cfg(windows)]
pub use win::RealBackend;
#[cfg(not(windows))]
pub type RealBackend = NullBackend;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub min: i32,
    pub max: i32,
}

/// What this GPU accepts, already intersected with our own hard safety caps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcLimits {
    pub core_offset_mhz: Range,
    pub mem_offset_mhz: Range,
    /// Percent of default power limit; None if the driver doesn't allow changes.
    pub power_limit_pct: Option<Range>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuInfo {
    pub index: u32,
    pub vendor: Vendor,
    pub name: String,
    pub driver_version: Option<String>,
    pub oc_supported: bool,
    pub limits: Option<OcLimits>,
    /// Why OC isn't available, shown in the UI.
    #[serde(default)]
    pub unsupported_reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GpuTelemetry {
    pub core_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
    pub usage_pct: Option<u32>,
    pub fan_pct: Option<u32>,
}

/// `data_dir()\gpu-guard.json`, the crash guard used by the free functions.
pub fn default_guard_path() -> std::path::PathBuf {
    leantune_core::data_dir().join("gpu-guard.json")
}

fn global() -> MutexGuard<'static, GpuManager<RealBackend>> {
    static GLOBAL: OnceLock<Mutex<GpuManager<RealBackend>>> = OnceLock::new();
    GLOBAL
        .get_or_init(|| Mutex::new(GpuManager::new(default_guard_path(), RealBackend::default)))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Names of the physical GPUs, read through DXGI only. Unlike [`list`], this
/// never loads or initializes NVAPI, NVML or ADL and never queries clocks,
/// P-states or power limits, so it is safe to call while a game is running
/// (opening the window used to do that driver-level probing in the middle
/// of a game).
#[cfg(windows)]
pub fn names() -> Vec<String> {
    win::physical_adapter_names()
}

#[cfg(not(windows))]
pub fn names() -> Vec<String> {
    Vec::new()
}

/// Physical GPUs only (virtual adapters like Parsec / Basic Display are skipped).
/// Loads the vendor driver libraries and reads overclocking capabilities:
/// use [`names`] when only the names are needed.
pub fn list() -> Vec<GpuInfo> {
    global().list()
}

pub fn telemetry(index: u32) -> anyhow::Result<GpuTelemetry> {
    global().telemetry(index)
}

pub fn current(index: u32) -> anyhow::Result<GpuSettings> {
    global().current(index)
}

/// Validate against limits, record the crash guard, then apply.
pub fn apply(index: u32, settings: &GpuSettings) -> anyhow::Result<()> {
    global().apply(index, settings)
}

/// Back to stock clocks and power limit.
pub fn reset(index: u32) -> anyhow::Result<()> {
    global().reset(index)
}

/// Call once at startup. If the previous session ended uncleanly while an
/// overclock was active, reset every GPU and return Ok(true).
pub fn crash_guard_check() -> anyhow::Result<bool> {
    global().crash_guard_check()
}

/// Call on clean shutdown so the next start doesn't treat it as a crash.
pub fn crash_guard_clear() {
    global().crash_guard_clear()
}

/// Unload the driver libraries (NVML / NVAPI) to free memory, e.g. when the
/// window closes. The next call detects GPUs again. Applied settings stay.
pub fn release() {
    global().release()
}

/// Read-only, human-readable dump of what the drivers report (adapters,
/// NVML and NVAPI results). Useful for bug reports. Never changes anything.
pub fn diagnostics() -> String {
    #[cfg(windows)]
    {
        win::diagnostics()
    }
    #[cfg(not(windows))]
    {
        "GPU support is Windows-only.".to_string()
    }
}

#[cfg(test)]
mod tests;
