//! In-memory backend for tests (here and in other crates). Never touches
//! hardware. Clones share state, so a test can keep a handle and inspect
//! the writes after handing a clone to a [`crate::GpuManager`].

use std::sync::{Arc, Mutex};

use crate::backend::{Backend, DeviceInfo, RawState, WritePlan};
use crate::GpuTelemetry;

#[derive(Debug, Default)]
pub struct FakeState {
    pub devices: Vec<DeviceInfo>,
    pub state: Vec<RawState>,
    pub telemetry: Vec<GpuTelemetry>,
    /// Every write, in order.
    pub writes: Vec<(u32, WritePlan)>,
    /// Make every write fail.
    pub fail_writes: bool,
    /// How many times the backend was constructed via [`FakeBackend::factory`].
    pub created: u32,
}

#[derive(Debug, Clone, Default)]
pub struct FakeBackend(pub Arc<Mutex<FakeState>>);

impl FakeBackend {
    pub fn new(devices: Vec<DeviceInfo>) -> Self {
        let n = devices.len();
        FakeBackend(Arc::new(Mutex::new(FakeState {
            devices,
            state: vec![RawState::default(); n],
            telemetry: vec![GpuTelemetry::default(); n],
            ..Default::default()
        })))
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A constructor closure for [`crate::GpuManager::new`] that counts calls.
    pub fn factory(&self) -> impl FnMut() -> FakeBackend + Send + 'static {
        let me = self.clone();
        move || {
            me.lock().created += 1;
            me.clone()
        }
    }

    fn check(&self, index: u32) -> anyhow::Result<()> {
        if (index as usize) < self.lock().devices.len() {
            Ok(())
        } else {
            anyhow::bail!("no GPU with index {index}")
        }
    }
}

impl Backend for FakeBackend {
    fn devices(&mut self) -> Vec<DeviceInfo> {
        self.lock().devices.clone()
    }

    fn telemetry(&mut self, index: u32) -> anyhow::Result<GpuTelemetry> {
        self.check(index)?;
        Ok(self.lock().telemetry[index as usize].clone())
    }

    fn read_state(&mut self, index: u32) -> anyhow::Result<RawState> {
        self.check(index)?;
        Ok(self.lock().state[index as usize])
    }

    fn write(&mut self, index: u32, plan: &WritePlan) -> anyhow::Result<()> {
        self.check(index)?;
        let mut s = self.lock();
        if s.fail_writes {
            anyhow::bail!("fake write failure");
        }
        s.writes.push((index, *plan));
        let st = &mut s.state[index as usize];
        if let Some(v) = plan.core_offset_mhz {
            st.core_offset_mhz = Some(v);
        }
        if let Some(v) = plan.mem_offset_mhz {
            st.mem_offset_mhz = Some(v);
        }
        if let Some(v) = plan.power_limit_mw {
            st.power_limit_mw = Some(v);
        }
        Ok(())
    }
}
