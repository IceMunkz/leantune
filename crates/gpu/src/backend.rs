//! The interface between the policy layer ([`crate::GpuManager`]) and the
//! code that talks to drivers. The real implementation lives in `win`; tests
//! use [`crate::fake::FakeBackend`].

use crate::{GpuTelemetry, Range, Vendor};

/// Power limit range reported by the driver, in milliwatts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerCaps {
    pub min_mw: u32,
    pub max_mw: u32,
    pub default_mw: u32,
}

/// What the driver says it lets us change, before our own safety caps.
/// `None` means "can't be changed"; `notes` says why, in user-facing words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriverCaps {
    pub core_offset_mhz: Option<Range>,
    pub mem_offset_mhz: Option<Range>,
    pub power: Option<PowerCaps>,
    pub notes: Vec<String>,
}

/// One physical GPU as seen by a backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub vendor: Vendor,
    pub name: String,
    pub driver_version: Option<String>,
    pub caps: DriverCaps,
}

/// Raw current state. `None` = unknown / not readable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RawState {
    pub core_offset_mhz: Option<i32>,
    pub mem_offset_mhz: Option<i32>,
    pub power_limit_mw: Option<u32>,
}

/// Already-validated changes for one GPU. `None` = leave that domain alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WritePlan {
    pub core_offset_mhz: Option<i32>,
    pub mem_offset_mhz: Option<i32>,
    pub power_limit_mw: Option<u32>,
}

/// Driver access. Indices refer to the order of [`Backend::devices`].
/// Implementations must never panic when drivers or DLLs are missing.
pub trait Backend: Send {
    fn devices(&mut self) -> Vec<DeviceInfo>;
    fn telemetry(&mut self, index: u32) -> anyhow::Result<GpuTelemetry>;
    fn read_state(&mut self, index: u32) -> anyhow::Result<RawState>;
    /// Write the plan. Callers validate against the limits first.
    fn write(&mut self, index: u32, plan: &WritePlan) -> anyhow::Result<()>;
}

/// Backend with no GPUs (non-Windows builds).
#[derive(Debug, Default)]
pub struct NullBackend;

impl Backend for NullBackend {
    fn devices(&mut self) -> Vec<DeviceInfo> {
        Vec::new()
    }
    fn telemetry(&mut self, index: u32) -> anyhow::Result<GpuTelemetry> {
        anyhow::bail!("no GPU with index {index}")
    }
    fn read_state(&mut self, index: u32) -> anyhow::Result<RawState> {
        anyhow::bail!("no GPU with index {index}")
    }
    fn write(&mut self, index: u32, _plan: &WritePlan) -> anyhow::Result<()> {
        anyhow::bail!("no GPU with index {index}")
    }
}
