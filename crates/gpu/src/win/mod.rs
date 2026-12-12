//! Real backend: DXGI enumeration + NVML / NVAPI for NVIDIA, WDDM perf data
//! for everything else.

mod d3dkmt;
mod dll;
mod dxgi;
mod nvapi;
mod nvml;

use crate::backend::{Backend, DeviceInfo, DriverCaps, RawState, WritePlan};
use crate::{GpuTelemetry, Range, Vendor};

use nvml::{Domain, Nvml, OffsetApi};
use nvapi::NvApi;

const AMD_REASON: &str = "AMD overclocking isn't available in Leantune yet: the ADLX / ADL Overdrive code path \
hasn't been validated on real AMD hardware, so it is disabled rather than risk writing wrong values. \
Use AMD Software: Adrenalin Edition to tune this GPU.";
const INTEL_REASON: &str = "Intel GPUs have no public clock-offset or power-limit API that Leantune supports; \
telemetry only.";
const UNKNOWN_REASON: &str = "Unknown GPU vendor; overclocking is not supported.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OffsetPath {
    Nvml(OffsetApi),
    Nvapi,
}

#[derive(Debug, Default)]
struct NvDevice {
    nvml: Option<usize>,
    nvapi: Option<usize>,
    core: Option<OffsetPath>,
    mem: Option<OffsetPath>,
}

struct RealDevice {
    adapter: dxgi::Adapter,
    info: DeviceInfo,
    nv: Option<NvDevice>,
}

pub struct RealBackend {
    // Declared before the libraries so device data is gone first (not that
    // it holds anything that needs them on drop).
    devices: Vec<RealDevice>,
    nvml: Option<Nvml>,
    nvapi: Option<NvApi>,
}

fn vendor_of(id: u32) -> Vendor {
    match id {
        dxgi::VENDOR_NVIDIA => Vendor::Nvidia,
        dxgi::VENDOR_AMD | dxgi::VENDOR_AMD_ALT => Vendor::Amd,
        dxgi::VENDOR_INTEL | 0x8087 => Vendor::Intel,
        _ => Vendor::Unknown,
    }
}

fn nv_dev(p: usize) -> nvml::Device {
    p as nvml::Device
}

/// Pick, for each adapter, the first unused candidate with the same PCI
/// device + subsystem id, else the first unused one with the same device id.
fn match_by_pci(adapters: &[&dxgi::Adapter], cands: &[(u32, u32)]) -> Vec<Option<usize>> {
    let mut used = vec![false; cands.len()];
    let mut out = Vec::new();
    for a in adapters {
        let want = (a.device_id << 16) | a.vendor_id;
        let pick = cands
            .iter()
            .enumerate()
            .position(|(i, &(dev, sub))| !used[i] && dev == want && sub == a.subsys_id)
            .or_else(|| cands.iter().enumerate().position(|(i, &(dev, _))| !used[i] && dev == want));
        if let Some(i) = pick {
            used[i] = true;
        }
        out.push(pick);
    }
    out
}

impl RealBackend {
    pub fn new() -> RealBackend {
        let adapters = dxgi::enumerate_physical();
        let mut me = RealBackend { devices: Vec::new(), nvml: None, nvapi: None };
        let has_nvidia = adapters.iter().any(|a| a.vendor_id == dxgi::VENDOR_NVIDIA);

        let mut nvml_err = None;
        if has_nvidia {
            match Nvml::load() {
                Ok(n) => me.nvml = Some(n),
                Err(e) => {
                    log::warn!("NVML unavailable: {e}");
                    nvml_err = Some(e);
                }
            }
        }
        let nv_adapters: Vec<&dxgi::Adapter> = adapters.iter().filter(|a| a.vendor_id == dxgi::VENDOR_NVIDIA).collect();
        let nvml_devs: Vec<nvml::Device> = me.nvml.as_ref().map(|n| n.devices()).unwrap_or_default();
        let nvml_match = {
            let cands: Vec<(u32, u32)> = nvml_devs
                .iter()
                .map(|&d| {
                    me.nvml
                        .as_ref()
                        .and_then(|n| n.pci(d))
                        .map(|p| (p.pci_device_id, p.pci_sub_system_id))
                        .unwrap_or((0, 0))
                })
                .collect();
            match_by_pci(&nv_adapters, &cands)
        };

        let driver_nv = me.nvml.as_ref().and_then(|n| n.driver_version());
        let mut nv_i = 0usize;
        for a in &adapters {
            let vendor = vendor_of(a.vendor_id);
            let driver_version = match (&vendor, &driver_nv, &a.umd_version) {
                (Vendor::Nvidia, Some(nv), Some(umd)) => Some(format!("{nv} ({umd})")),
                (Vendor::Nvidia, Some(nv), None) => Some(nv.clone()),
                (_, _, umd) => umd.clone(),
            };
            let mut caps = DriverCaps::default();
            let mut nv = None;
            match vendor {
                Vendor::Nvidia => {
                    let mut d = NvDevice { nvml: nvml_match.get(nv_i).copied().flatten().map(|i| nvml_devs[i] as usize), ..Default::default() };
                    nv_i += 1;
                    me.probe_nvidia(a, &mut d, &mut caps, nvml_err.as_deref());
                    nv = Some(d);
                }
                Vendor::Amd => caps.notes.push(AMD_REASON.into()),
                Vendor::Intel => caps.notes.push(INTEL_REASON.into()),
                Vendor::Unknown => caps.notes.push(UNKNOWN_REASON.into()),
            }
            me.devices.push(RealDevice {
                adapter: a.clone(),
                info: DeviceInfo { vendor, name: a.name.clone(), driver_version, caps },
                nv,
            });
        }
        me
    }

    fn ensure_nvapi(&mut self) -> Result<&NvApi, String> {
        if self.nvapi.is_none() {
            self.nvapi = Some(NvApi::load()?);
        }
        Ok(self.nvapi.as_ref().expect("just loaded"))
    }

    fn nvapi_handle_for(&mut self, a: &dxgi::Adapter, taken: &[usize]) -> Result<usize, String> {
        let api = self.ensure_nvapi()?;
        let gpus: Vec<_> = api.gpus().into_iter().filter(|g| !taken.contains(&g.handle)).collect();
        let cands: Vec<(u32, u32)> = gpus.iter().map(|g| (g.pci_device_id, g.pci_subsys_id)).collect();
        match_by_pci(&[a], &cands)[0].map(|i| gpus[i].handle).ok_or_else(|| "no matching NVAPI GPU".to_string())
    }

    fn probe_nvidia(&mut self, a: &dxgi::Adapter, d: &mut NvDevice, caps: &mut DriverCaps, nvml_err: Option<&str>) {
        let mut core_why = Vec::new();
        let mut mem_why = Vec::new();

        // Power limit and offsets through NVML.
        match (&self.nvml, d.nvml) {
            (Some(n), Some(h)) => {
                let h = nv_dev(h);
                match n.power_caps(h) {
                    Ok(p) => caps.power = Some(p),
                    Err(e) => caps.notes.push(format!("Power limit: not adjustable ({e}).")),
                }
                for (dom, why) in [(Domain::Core, &mut core_why), (Domain::Mem, &mut mem_why)] {
                    let p = n.probe_offset(h, dom);
                    match (p.api, p.range) {
                        (Some(api), Some((min, max))) => {
                            let r = Some(Range { min, max });
                            if dom == Domain::Core {
                                caps.core_offset_mhz = r;
                                d.core = Some(OffsetPath::Nvml(api));
                            } else {
                                caps.mem_offset_mhz = r;
                                d.mem = Some(OffsetPath::Nvml(api));
                            }
                        }
                        _ => why.push(format!("NVML: {}", p.detail)),
                    }
                }
            }
            (Some(_), None) => {
                let m = "NVML: no NVML device matches this adapter".to_string();
                caps.notes.push("Power limit: not adjustable (no NVML device matches this adapter).".into());
                core_why.push(m.clone());
                mem_why.push(m);
            }
            (None, _) => {
                let e = nvml_err.unwrap_or("nvml.dll not loaded");
                caps.notes.push(format!("Power limit: not adjustable ({e})."));
                core_why.push(format!("NVML: {e}"));
                mem_why.push(format!("NVML: {e}"));
            }
        }

        // NVAPI P-state 2.0 offsets for any domain NVML can't change.
        if d.core.is_none() || d.mem.is_none() {
            let taken: Vec<usize> = self.devices.iter().filter_map(|x| x.nv.as_ref().and_then(|n| n.nvapi)).collect();
            match self.nvapi_handle_for(a, &taken) {
                Err(e) => {
                    core_why.push(format!("NVAPI: {e}"));
                    mem_why.push(format!("NVAPI: {e}"));
                }
                Ok(h) => {
                    d.nvapi = Some(h);
                    let api = self.nvapi.as_ref().expect("loaded");
                    let has_set = api.has_set_pstates20();
                    match api.get_pstates20(h as nvapi::GpuHandle) {
                        Err(e) => {
                            core_why.push(format!("NVAPI: {e}"));
                            mem_why.push(format!("NVAPI: {e}"));
                        }
                        Ok(info) => {
                            for (dom, nvdom) in [(Domain::Core, nvapi::CLOCK_GRAPHICS), (Domain::Mem, nvapi::CLOCK_MEMORY)] {
                                let (slot, why) = match dom {
                                    Domain::Core => (&mut d.core, &mut core_why),
                                    Domain::Mem => (&mut d.mem, &mut mem_why),
                                };
                                if slot.is_some() {
                                    continue;
                                }
                                match nvapi::p0_offset_info(&info, nvdom) {
                                    Ok(((min, max), _)) if has_set => {
                                        *slot = Some(OffsetPath::Nvapi);
                                        let r = Some(Range { min, max });
                                        if dom == Domain::Core {
                                            caps.core_offset_mhz = r;
                                        } else {
                                            caps.mem_offset_mhz = r;
                                        }
                                    }
                                    Ok(_) => why.push("NVAPI: NvAPI_GPU_SetPstates20 not available".into()),
                                    Err(e) => why.push(format!("NVAPI: {e}")),
                                }
                            }
                        }
                    }
                }
            }
        }
        if d.core.is_none() {
            caps.notes.push(format!("Core offset: not adjustable on this driver ({}).", core_why.join("; ")));
        }
        if d.mem.is_none() {
            caps.notes.push(format!("Memory offset: not adjustable on this driver ({}).", mem_why.join("; ")));
        }
    }

    fn dev(&self, index: u32) -> anyhow::Result<&RealDevice> {
        self.devices.get(index as usize).ok_or_else(|| anyhow::anyhow!("no GPU with index {index}"))
    }

    fn read_offset(&self, nv: &NvDevice, dom: Domain) -> Option<i32> {
        let path = if dom == Domain::Core { nv.core } else { nv.mem }?;
        match path {
            OffsetPath::Nvml(api) => self.nvml.as_ref()?.read_offset(nv_dev(nv.nvml?), dom, api),
            OffsetPath::Nvapi => {
                let info = self.nvapi.as_ref()?.get_pstates20(nv.nvapi? as nvapi::GpuHandle).ok()?;
                let d = if dom == Domain::Core { nvapi::CLOCK_GRAPHICS } else { nvapi::CLOCK_MEMORY };
                info.p0_clock(d).map(|c| c.freq_delta_khz.value / 1000)
            }
        }
    }

    fn write_offset(&self, nv: &NvDevice, dom: Domain, mhz: i32) -> anyhow::Result<()> {
        let path = if dom == Domain::Core { nv.core } else { nv.mem }
            .ok_or_else(|| anyhow::anyhow!("this clock offset can't be changed on this GPU"))?;
        match path {
            OffsetPath::Nvml(api) => {
                let n = self.nvml.as_ref().ok_or_else(|| anyhow::anyhow!("NVML not loaded"))?;
                let h = nv.nvml.ok_or_else(|| anyhow::anyhow!("no NVML device"))?;
                n.set_offset(nv_dev(h), dom, api, mhz)
            }
            OffsetPath::Nvapi => {
                let a = self.nvapi.as_ref().ok_or_else(|| anyhow::anyhow!("NVAPI not loaded"))?;
                let h = nv.nvapi.ok_or_else(|| anyhow::anyhow!("no NVAPI GPU"))?;
                let d = if dom == Domain::Core { nvapi::CLOCK_GRAPHICS } else { nvapi::CLOCK_MEMORY };
                a.set_p0_offset(h as nvapi::GpuHandle, d, mhz)
            }
        }
    }
}

impl Default for RealBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for RealBackend {
    fn devices(&mut self) -> Vec<DeviceInfo> {
        self.devices.iter().map(|d| d.info.clone()).collect()
    }

    fn telemetry(&mut self, index: u32) -> anyhow::Result<GpuTelemetry> {
        let d = self.dev(index)?;
        let mut t = match (&self.nvml, d.nv.as_ref().and_then(|n| n.nvml)) {
            (Some(n), Some(h)) => n.telemetry(nv_dev(h)),
            _ => GpuTelemetry::default(),
        };
        if t.temp_c.is_none() || t.mem_clock_mhz.is_none() {
            let k = d3dkmt::telemetry(d.adapter.luid);
            t.temp_c = t.temp_c.or(k.temp_c);
            t.mem_clock_mhz = t.mem_clock_mhz.or(k.mem_clock_mhz);
        }
        Ok(t)
    }

    fn read_state(&mut self, index: u32) -> anyhow::Result<RawState> {
        let d = self.dev(index)?;
        let Some(nv) = d.nv.as_ref() else { return Ok(RawState::default()) };
        Ok(RawState {
            core_offset_mhz: self.read_offset(nv, Domain::Core),
            mem_offset_mhz: self.read_offset(nv, Domain::Mem),
            power_limit_mw: match (&self.nvml, nv.nvml) {
                (Some(n), Some(h)) => n.power_limit(nv_dev(h)),
                _ => None,
            },
        })
    }

    fn write(&mut self, index: u32, plan: &WritePlan) -> anyhow::Result<()> {
        let d = self.dev(index)?;
        let nv = d.nv.as_ref().ok_or_else(|| anyhow::anyhow!("{}: overclocking is not supported", d.info.name))?;
        let mut errors = Vec::new();
        if let Some(mw) = plan.power_limit_mw {
            let r = match (&self.nvml, nv.nvml) {
                (Some(n), Some(h)) => n.set_power_limit(nv_dev(h), mw),
                _ => Err(anyhow::anyhow!("NVML not available")),
            };
            if let Err(e) = r {
                errors.push(format!("power limit: {e:#}"));
            }
        }
        if let Some(v) = plan.core_offset_mhz {
            if let Err(e) = self.write_offset(nv, Domain::Core, v) {
                errors.push(format!("core offset: {e:#}"));
            }
        }
        if let Some(v) = plan.mem_offset_mhz {
            if let Err(e) = self.write_offset(nv, Domain::Mem, v) {
                errors.push(format!("memory offset: {e:#}"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            anyhow::bail!("{}: {}", d.info.name, errors.join("; "))
        }
    }
}

/// Physical adapter names from DXGI alone: no vendor library is loaded.
pub fn physical_adapter_names() -> Vec<String> {
    dxgi::enumerate_physical().into_iter().map(|a| a.name).collect()
}

/// Read-only report of everything the backends can see (for bug reports and
/// the probe example). Never writes to the GPU.
pub fn diagnostics() -> String {
    let mut s = String::new();
    s.push_str("DXGI adapters:\n");
    for a in dxgi::enumerate_all() {
        let skip = a.is_virtual();
        s.push_str(&format!(
            "  {} [{:04X}:{:04X} subsys {:08X}] luid {:08X}:{:08X}, {} MB, software={}, kmt_type={:?}, pci={:?}, umd={:?} -> {}\n",
            a.name,
            a.vendor_id,
            a.device_id,
            a.subsys_id,
            a.luid.HighPart,
            a.luid.LowPart,
            a.dedicated_mb,
            a.software,
            a.kmt_type.map(|t| format!("{t:#06x}")),
            a.pci_addr,
            a.umd_version,
            if skip { "skipped (virtual)" } else { "physical" }
        ));
        if !skip {
            if let Some(p) = d3dkmt::perf_data(a.luid) {
                s.push_str(&format!(
                    "    d3dkmt: temp={} dC, mem={} Hz (max {}, OC max {}), fan={} rpm, power={} (1/10 %)\n",
                    p.Temperature, p.MemoryFrequency, p.MaxMemoryFrequency, p.MaxMemoryFrequencyOC, p.FanRPM, p.Power
                ));
            } else {
                s.push_str("    d3dkmt: perf data unavailable\n");
            }
        }
    }
    match Nvml::load() {
        Err(e) => s.push_str(&format!("NVML: {e}\n")),
        Ok(n) => {
            s.push_str(&format!("NVML: loaded from {}, driver {:?}\n", n.lib_path, n.driver_version()));
            for (i, d) in n.devices().into_iter().enumerate() {
                let pci = n.pci(d);
                s.push_str(&format!(
                    "  [{i}] {:?} pci={:?}\n",
                    n.name(d),
                    pci.map(|p| format!("{:08X}/{:08X}", p.pci_device_id, p.pci_sub_system_id))
                ));
                s.push_str(&format!("    telemetry: {:?}\n", n.telemetry(d)));
                s.push_str(&format!("    power caps: {:?}, current limit {:?} mW\n", n.power_caps(d), n.power_limit(d)));
                for dom in [Domain::Core, Domain::Mem] {
                    let p = n.probe_offset(d, dom);
                    s.push_str(&format!("    {dom:?} offset: api={:?} range={:?} current={:?} | {}\n", p.api, p.range, p.current, p.detail));
                }
            }
        }
    }
    match NvApi::load() {
        Err(e) => s.push_str(&format!("NVAPI: {e}\n")),
        Ok(a) => {
            s.push_str(&format!("NVAPI: loaded, SetPstates20 available={}\n", a.has_set_pstates20()));
            for g in a.gpus() {
                s.push_str(&format!("  {:?} pci={:08X}/{:08X}\n", g.name, g.pci_device_id, g.pci_subsys_id));
                match a.get_pstates20(g.handle()) {
                    Ok(info) => {
                        for line in nvapi::describe(&info).lines() {
                            s.push_str(&format!("    {line}\n"));
                        }
                    }
                    Err(e) => s.push_str(&format!("    {e}\n")),
                }
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::LUID;

    fn a(dev: u32, sub: u32) -> dxgi::Adapter {
        dxgi::Adapter {
            name: "x".into(),
            vendor_id: dxgi::VENDOR_NVIDIA,
            device_id: dev,
            subsys_id: sub,
            luid: LUID::default(),
            dedicated_mb: 0,
            software: false,
            umd_version: None,
            kmt_type: None,
            pci_addr: None,
        }
    }

    #[test]
    fn pci_matching_prefers_exact_then_device_and_never_reuses() {
        let (x, y) = (a(0x2206, 0x1111), a(0x2206, 0x2222));
        let cands = [(0x2206_10DE, 0x2222), (0x2206_10DE, 0x1111)];
        assert_eq!(match_by_pci(&[&x, &y], &cands), vec![Some(1), Some(0)]);
        // Same model, unknown subsystem: fall back to device id, in order.
        let cands = [(0x2206_10DE, 0), (0x2206_10DE, 0)];
        assert_eq!(match_by_pci(&[&x, &y], &cands), vec![Some(0), Some(1)]);
        // More adapters than devices.
        assert_eq!(match_by_pci(&[&x, &y], &[(0x2206_10DE, 0x1111)]), vec![Some(0), None]);
        assert_eq!(match_by_pci(&[&x], &[(0x2484_10DE, 0x1111)]), vec![None]);
    }

    #[test]
    fn pstates20_layout_constants() {
        assert_eq!(nvapi::PSTATES20_VER1, 0x0001_1C94);
    }
}
