//! Policy layer: limits, validation, crash guard. Generic over the backend so
//! it can be tested with [`crate::fake::FakeBackend`] and a temp guard path.

use std::path::{Path, PathBuf};

use anyhow::Context;

use crate::backend::{Backend, DeviceInfo};
use crate::caps::{self, EffectiveLimits};
use crate::guard::{self, GuardEntry, GuardFile, GuardRead};
use crate::{GpuInfo, GpuSettings, GpuTelemetry, OcLimits};

type MakeBackend<B> = Box<dyn FnMut() -> B + Send>;
type AliveProbe = Box<dyn Fn(u32, Option<u64>) -> bool + Send>;

pub struct GpuManager<B: Backend> {
    guard_path: PathBuf,
    make: MakeBackend<B>,
    backend: Option<B>,
    devices: Option<Vec<DeviceInfo>>,
    is_alive: AliveProbe,
    self_pid: u32,
    self_start: Option<u64>,
}

impl<B: Backend> GpuManager<B> {
    /// `make` builds the backend lazily, on the first call that needs the
    /// GPU (so e.g. a startup crash-guard check with no guard file never
    /// loads any driver DLL).
    pub fn new(guard_path: impl Into<PathBuf>, make: impl FnMut() -> B + Send + 'static) -> Self {
        GpuManager {
            guard_path: guard_path.into(),
            make: Box::new(make),
            backend: None,
            devices: None,
            is_alive: Box::new(crate::process::is_alive),
            self_pid: std::process::id(),
            self_start: crate::process::current_start_time(),
        }
    }

    /// Replace the "is this process still running" check (tests).
    pub fn with_alive_probe(mut self, f: impl Fn(u32, Option<u64>) -> bool + Send + 'static) -> Self {
        self.is_alive = Box::new(f);
        self
    }

    /// Pretend to be a different process (tests).
    pub fn with_identity(mut self, pid: u32, start: Option<u64>) -> Self {
        self.self_pid = pid;
        self.self_start = start;
        self
    }

    pub fn guard_path(&self) -> &Path {
        &self.guard_path
    }

    fn backend(&mut self) -> &mut B {
        if self.backend.is_none() {
            self.backend = Some((self.make)());
        }
        self.backend.as_mut().expect("backend just created")
    }

    fn devices(&mut self) -> &[DeviceInfo] {
        if self.devices.is_none() {
            let d = self.backend().devices();
            self.devices = Some(d);
        }
        self.devices.as_deref().unwrap_or(&[])
    }

    fn device(&mut self, index: u32) -> anyhow::Result<DeviceInfo> {
        self.devices()
            .get(index as usize)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no GPU with index {index}"))
    }

    /// Drop the backend (unloads driver DLLs). The next call re-detects GPUs.
    pub fn release(&mut self) {
        self.devices = None;
        self.backend = None;
    }

    pub fn list(&mut self) -> Vec<GpuInfo> {
        self.devices()
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let lim = EffectiveLimits::from_caps(&d.caps);
                let supported = lim.oc_supported();
                GpuInfo {
                    index: i as u32,
                    vendor: d.vendor,
                    name: d.name.clone(),
                    driver_version: d.driver_version.clone(),
                    oc_supported: supported,
                    limits: supported.then(|| lim.to_oc_limits()),
                    unsupported_reason: lim.reason(),
                }
            })
            .collect()
    }

    pub fn limits(&mut self, index: u32) -> anyhow::Result<Option<OcLimits>> {
        let d = self.device(index)?;
        let lim = EffectiveLimits::from_caps(&d.caps);
        Ok(lim.oc_supported().then(|| lim.to_oc_limits()))
    }

    pub fn telemetry(&mut self, index: u32) -> anyhow::Result<GpuTelemetry> {
        self.device(index)?;
        self.backend().telemetry(index)
    }

    pub fn current(&mut self, index: u32) -> anyhow::Result<GpuSettings> {
        let d = self.device(index)?;
        let raw = self.backend().read_state(index)?;
        Ok(GpuSettings {
            core_offset_mhz: raw.core_offset_mhz.unwrap_or(0),
            mem_offset_mhz: raw.mem_offset_mhz.unwrap_or(0),
            power_limit_pct: match (d.caps.power.as_ref(), raw.power_limit_mw) {
                (Some(p), Some(mw)) => caps::mw_to_pct(p, mw),
                _ => None,
            },
        })
    }

    /// Validate, record the crash guard, then write.
    pub fn apply(&mut self, index: u32, settings: &GpuSettings) -> anyhow::Result<()> {
        let d = self.device(index)?;
        let plan = caps::plan_apply(&d.caps, settings).with_context(|| d.name.clone())?;
        self.guard_add(index, &d.name, settings)
            .context("could not write the GPU crash guard; nothing was applied")?;
        log::info!("gpu {index} ({}): applying {settings:?} as {plan:?}", d.name);
        self.backend().write(index, &plan)
    }

    /// Back to stock offsets and the default power limit.
    pub fn reset(&mut self, index: u32) -> anyhow::Result<()> {
        let d = self.device(index)?;
        let plan = caps::plan_reset(&d.caps);
        if plan != Default::default() {
            log::info!("gpu {index} ({}): reset to stock {plan:?}", d.name);
            self.backend().write(index, &plan)?;
        }
        self.guard_remove(index);
        Ok(())
    }

    fn guard_add(&mut self, index: u32, name: &str, settings: &GpuSettings) -> anyhow::Result<()> {
        let mut g = match guard::read(&self.guard_path) {
            GuardRead::Ok(g) if g.is_owned_by(self.self_pid, self.self_start) => g,
            _ => GuardFile::new(self.self_pid, self.self_start),
        };
        g.upsert(GuardEntry { index, name: name.to_string(), settings: *settings });
        guard::write(&self.guard_path, &g)
    }

    fn guard_remove(&mut self, index: u32) {
        match guard::read(&self.guard_path) {
            GuardRead::Missing => {}
            GuardRead::Ok(mut g) if g.is_owned_by(self.self_pid, self.self_start) => {
                g.remove(index);
                if g.gpus.is_empty() {
                    guard::delete(&self.guard_path);
                } else if let Err(e) = guard::write(&self.guard_path, &g) {
                    log::warn!("could not update GPU crash guard: {e:#}");
                }
            }
            // Another (dead) process's guard or a corrupt file: we just
            // reset this GPU, but the others may still be overclocked, so
            // leave it for crash_guard_check.
            _ => {}
        }
    }

    /// At startup: if a guard exists and its process is gone, reset every
    /// GPU that can be changed and delete the guard. Returns Ok(true) then.
    /// On a reset failure the guard is kept (retried next start) and the
    /// error is returned.
    pub fn crash_guard_check(&mut self) -> anyhow::Result<bool> {
        let why = match guard::read(&self.guard_path) {
            GuardRead::Missing => return Ok(false),
            GuardRead::Ok(g) => {
                if g.is_owned_by(self.self_pid, self.self_start) {
                    return Ok(false);
                }
                if (self.is_alive)(g.pid, g.process_start) {
                    log::info!("GPU crash guard belongs to running process {}; leaving it", g.pid);
                    return Ok(false);
                }
                format!("process {} ended without a clean shutdown", g.pid)
            }
            GuardRead::Corrupt(e) => format!("guard file unreadable ({e})"),
        };
        log::warn!("GPU crash guard found: {why}; resetting GPUs to stock");
        let mut errors = Vec::new();
        let n = self.devices().len() as u32;
        for i in 0..n {
            let d = self.device(i)?;
            let plan = caps::plan_reset(&d.caps);
            if plan == Default::default() {
                continue;
            }
            if let Err(e) = self.backend().write(i, &plan) {
                errors.push(format!("{} (GPU {i}): {e:#}", d.name));
            }
        }
        if errors.is_empty() {
            guard::delete(&self.guard_path);
            Ok(true)
        } else {
            anyhow::bail!("resetting GPUs after an unclean shutdown failed: {}", errors.join("; "))
        }
    }

    /// Clean shutdown: forget the guard.
    pub fn crash_guard_clear(&mut self) {
        guard::delete(&self.guard_path);
    }
}
