//! NVIDIA Management Library (nvml.dll), loaded at runtime.
//!
//! Every entry point except init/count/handle is optional: a missing export
//! just means "not supported by this driver".

use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

use super::dll::{c_buf_to_string, Library};

pub type Ret = c_int;
pub type Device = *mut c_void;

pub const SUCCESS: Ret = 0;
pub const ERROR_NO_PERMISSION: Ret = 4;

pub const CLOCK_GRAPHICS: c_uint = 0;
pub const CLOCK_MEM: c_uint = 2;
pub const TEMPERATURE_GPU: c_uint = 0;
pub const PSTATE_0: c_uint = 0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Utilization {
    pub gpu: c_uint,
    pub memory: c_uint,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PciInfo {
    pub bus_id_legacy: [c_char; 16],
    pub domain: c_uint,
    pub bus: c_uint,
    pub device: c_uint,
    /// (device id << 16) | vendor id
    pub pci_device_id: c_uint,
    pub pci_sub_system_id: c_uint,
    pub bus_id: [c_char; 32],
}

/// `nvmlClockOffset_v1_t` (NVML r550+).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ClockOffset {
    pub version: c_uint,
    pub clock_type: c_uint,
    pub pstate: c_uint,
    pub clock_offset_mhz: c_int,
    pub min_clock_offset_mhz: c_int,
    pub max_clock_offset_mhz: c_int,
}

/// NVML memory clock offsets are in double-data-rate units: twice the MHz of
/// the memory clock NVML itself reports (and that NVAPI / Afterburner use).
/// Seen read-only on an RTX 3080 / driver 621.14: NVML memory offset range
/// -2000..+6000 vs. NVAPI P0 memory delta range -1000..+3000, with identical
/// core ranges (-1000..+1000) from both APIs. Leantune's memory offsets are
/// in the reported-clock (1x) scale, so NVML values are divided / multiplied
/// by this factor.
pub const MEM_OFFSET_SCALE: i32 = 2;

fn to_ui(dom: Domain, raw: i32) -> i32 {
    if dom == Domain::Mem {
        raw / MEM_OFFSET_SCALE
    } else {
        raw
    }
}

fn to_raw(dom: Domain, ui: i32) -> i32 {
    if dom == Domain::Mem {
        ui.saturating_mul(MEM_OFFSET_SCALE)
    } else {
        ui
    }
}

/// NVML_STRUCT_VERSION(ClockOffset, 1) = sizeof | (1 << 24)
pub const CLOCK_OFFSET_V1: c_uint = std::mem::size_of::<ClockOffset>() as c_uint | (1 << 24);

const _: () = assert!(std::mem::size_of::<ClockOffset>() == 24);
const _: () = assert!(std::mem::size_of::<PciInfo>() == 68);

type FnVoid = unsafe extern "C" fn() -> Ret;
type FnErrStr = unsafe extern "C" fn(Ret) -> *const c_char;
type FnStrBuf = unsafe extern "C" fn(*mut c_char, c_uint) -> Ret;
type FnCount = unsafe extern "C" fn(*mut c_uint) -> Ret;
type FnHandle = unsafe extern "C" fn(c_uint, *mut Device) -> Ret;
type FnDevStr = unsafe extern "C" fn(Device, *mut c_char, c_uint) -> Ret;
type FnDevPci = unsafe extern "C" fn(Device, *mut PciInfo) -> Ret;
type FnDevU32In = unsafe extern "C" fn(Device, c_uint, *mut c_uint) -> Ret;
type FnDevU32 = unsafe extern "C" fn(Device, *mut c_uint) -> Ret;
type FnDevU32x2 = unsafe extern "C" fn(Device, *mut c_uint, *mut c_uint) -> Ret;
type FnDevSetU32 = unsafe extern "C" fn(Device, c_uint) -> Ret;
type FnDevUtil = unsafe extern "C" fn(Device, *mut Utilization) -> Ret;
type FnDevOffset = unsafe extern "C" fn(Device, *mut ClockOffset) -> Ret;
type FnDevI32 = unsafe extern "C" fn(Device, *mut c_int) -> Ret;
type FnDevI32x2 = unsafe extern "C" fn(Device, *mut c_int, *mut c_int) -> Ret;
type FnDevSetI32 = unsafe extern "C" fn(Device, c_int) -> Ret;

pub struct Nvml {
    /// nvmlInit succeeded, so Drop must call nvmlShutdown (before `_lib`,
    /// the last field, unloads the DLL).
    initialized: bool,
    pub lib_path: String,
    shutdown: FnVoid,
    error_string: Option<FnErrStr>,
    driver_version: Option<FnStrBuf>,
    count: FnCount,
    handle_by_index: FnHandle,
    name: Option<FnDevStr>,
    pci_info: Option<FnDevPci>,
    clock_info: Option<FnDevU32In>,
    temperature: Option<FnDevU32In>,
    power_usage: Option<FnDevU32>,
    utilization: Option<FnDevUtil>,
    fan_speed: Option<FnDevU32>,
    power_constraints: Option<FnDevU32x2>,
    power_default: Option<FnDevU32>,
    power_limit: Option<FnDevU32>,
    set_power_limit: Option<FnDevSetU32>,
    get_clock_offsets: Option<FnDevOffset>,
    set_clock_offsets: Option<FnDevOffset>,
    gpc_vf_minmax: Option<FnDevI32x2>,
    mem_vf_minmax: Option<FnDevI32x2>,
    gpc_vf_get: Option<FnDevI32>,
    mem_vf_get: Option<FnDevI32>,
    gpc_vf_set: Option<FnDevSetI32>,
    mem_vf_set: Option<FnDevSetI32>,
    _lib: Library,
}

// NVML is documented as thread-safe; we also only use it behind a Mutex.
unsafe impl Send for Nvml {}

/// Which NVML API changes a clock domain's offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetApi {
    /// nvmlDeviceGet/SetClockOffsets (r550+), P0.
    ClockOffsets,
    /// nvmlDeviceGet/SetGpcClkVfOffset / MemClkVfOffset (r510+, deprecated).
    VfOffset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Core,
    Mem,
}

/// Result of probing one domain's offset support without writing.
#[derive(Debug, Clone)]
pub struct OffsetProbe {
    pub api: Option<OffsetApi>,
    pub range: Option<(i32, i32)>,
    pub current: Option<i32>,
    /// Raw results, for diagnostics and the unsupported reason.
    pub detail: String,
}

impl Nvml {
    pub fn load() -> Result<Nvml, String> {
        let lib = Library::system32("nvml.dll")
            .or_else(|| {
                let pf = std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles"))?;
                Library::absolute(&std::path::Path::new(&pf).join(r"NVIDIA Corporation\NVSMI\nvml.dll"))
            })
            .ok_or_else(|| "nvml.dll not found (NVIDIA driver not installed?)".to_string())?;
        macro_rules! req {
            ($name:literal) => {
                unsafe { lib.sym(CStr::from_bytes_with_nul(concat!($name, "\0").as_bytes()).unwrap()) }
                    .ok_or_else(|| format!("nvml.dll has no {}", $name))?
            };
        }
        macro_rules! opt {
            ($name:literal) => {
                unsafe { lib.sym(CStr::from_bytes_with_nul(concat!($name, "\0").as_bytes()).unwrap()) }
            };
        }
        let init: FnVoid = req!("nvmlInit_v2");
        let n = Nvml {
            lib_path: lib.path.clone(),
            shutdown: req!("nvmlShutdown"),
            error_string: opt!("nvmlErrorString"),
            driver_version: opt!("nvmlSystemGetDriverVersion"),
            count: req!("nvmlDeviceGetCount_v2"),
            handle_by_index: req!("nvmlDeviceGetHandleByIndex_v2"),
            name: opt!("nvmlDeviceGetName"),
            pci_info: opt!("nvmlDeviceGetPciInfo_v3"),
            clock_info: opt!("nvmlDeviceGetClockInfo"),
            temperature: opt!("nvmlDeviceGetTemperature"),
            power_usage: opt!("nvmlDeviceGetPowerUsage"),
            utilization: opt!("nvmlDeviceGetUtilizationRates"),
            fan_speed: opt!("nvmlDeviceGetFanSpeed"),
            power_constraints: opt!("nvmlDeviceGetPowerManagementLimitConstraints"),
            power_default: opt!("nvmlDeviceGetPowerManagementDefaultLimit"),
            power_limit: opt!("nvmlDeviceGetPowerManagementLimit"),
            set_power_limit: opt!("nvmlDeviceSetPowerManagementLimit"),
            get_clock_offsets: opt!("nvmlDeviceGetClockOffsets"),
            set_clock_offsets: opt!("nvmlDeviceSetClockOffsets"),
            gpc_vf_minmax: opt!("nvmlDeviceGetGpcClkMinMaxVfOffset"),
            mem_vf_minmax: opt!("nvmlDeviceGetMemClkMinMaxVfOffset"),
            gpc_vf_get: opt!("nvmlDeviceGetGpcClkVfOffset"),
            mem_vf_get: opt!("nvmlDeviceGetMemClkVfOffset"),
            gpc_vf_set: opt!("nvmlDeviceSetGpcClkVfOffset"),
            mem_vf_set: opt!("nvmlDeviceSetMemClkVfOffset"),
            initialized: false,
            _lib: lib,
        };
        let mut n = n;
        let r = unsafe { init() };
        if r != SUCCESS {
            // `n` drops here and unloads the DLL without calling shutdown.
            return Err(format!("nvmlInit failed: {}", n.err(r)));
        }
        n.initialized = true;
        Ok(n)
    }

    pub fn err(&self, r: Ret) -> String {
        let name = match r {
            0 => "SUCCESS",
            1 => "UNINITIALIZED",
            2 => "INVALID_ARGUMENT",
            3 => "NOT_SUPPORTED",
            4 => "NO_PERMISSION",
            9 => "DRIVER_NOT_LOADED",
            13 => "FUNCTION_NOT_FOUND",
            15 => "GPU_IS_LOST",
            17 => "OPERATING_SYSTEM",
            18 => "LIB_RM_VERSION_MISMATCH",
            25 => "ARGUMENT_VERSION_MISMATCH",
            26 => "DEPRECATED",
            999 => "UNKNOWN",
            _ => "",
        };
        let text = self
            .error_string
            .map(|f| unsafe { f(r) })
            .filter(|p| !p.is_null())
            .map(|p| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
        match (name, text) {
            ("", Some(t)) => format!("{t} ({r})"),
            (n, Some(t)) => format!("NVML_ERROR_{n}: {t}"),
            ("", None) => format!("NVML error {r}"),
            (n, None) => format!("NVML_ERROR_{n}"),
        }
    }

    fn check(&self, r: Ret, what: &str) -> anyhow::Result<()> {
        if r == SUCCESS {
            Ok(())
        } else if r == ERROR_NO_PERMISSION {
            anyhow::bail!("{what}: {} (run Leantune as administrator)", self.err(r))
        } else {
            anyhow::bail!("{what}: {}", self.err(r))
        }
    }

    pub fn driver_version(&self) -> Option<String> {
        let f = self.driver_version?;
        let mut buf = [0 as c_char; 96];
        (unsafe { f(buf.as_mut_ptr(), buf.len() as c_uint) } == SUCCESS).then(|| c_buf_to_string(&buf))
    }

    pub fn devices(&self) -> Vec<Device> {
        let mut n: c_uint = 0;
        if unsafe { (self.count)(&mut n) } != SUCCESS {
            return Vec::new();
        }
        (0..n.min(64))
            .filter_map(|i| {
                let mut d: Device = std::ptr::null_mut();
                (unsafe { (self.handle_by_index)(i, &mut d) } == SUCCESS && !d.is_null()).then_some(d)
            })
            .collect()
    }

    pub fn name(&self, d: Device) -> Option<String> {
        let f = self.name?;
        let mut buf = [0 as c_char; 96];
        (unsafe { f(d, buf.as_mut_ptr(), buf.len() as c_uint) } == SUCCESS).then(|| c_buf_to_string(&buf))
    }

    pub fn pci(&self, d: Device) -> Option<PciInfo> {
        let f = self.pci_info?;
        let mut p: PciInfo = unsafe { std::mem::zeroed() };
        (unsafe { f(d, &mut p) } == SUCCESS).then_some(p)
    }

    fn u32_in(&self, f: Option<FnDevU32In>, d: Device, arg: c_uint) -> Option<u32> {
        let f = f?;
        let mut v: c_uint = 0;
        (unsafe { f(d, arg, &mut v) } == SUCCESS).then_some(v)
    }

    fn u32_of(&self, f: Option<FnDevU32>, d: Device) -> Option<u32> {
        let f = f?;
        let mut v: c_uint = 0;
        (unsafe { f(d, &mut v) } == SUCCESS).then_some(v)
    }

    pub fn telemetry(&self, d: Device) -> crate::GpuTelemetry {
        crate::GpuTelemetry {
            core_clock_mhz: self.u32_in(self.clock_info, d, CLOCK_GRAPHICS),
            mem_clock_mhz: self.u32_in(self.clock_info, d, CLOCK_MEM),
            temp_c: self.u32_in(self.temperature, d, TEMPERATURE_GPU).map(|t| t as f32),
            power_w: self.u32_of(self.power_usage, d).map(|mw| mw as f32 / 1000.0),
            usage_pct: self.utilization.and_then(|f| {
                let mut u = Utilization::default();
                (unsafe { f(d, &mut u) } == SUCCESS).then_some(u.gpu)
            }),
            fan_pct: self.u32_of(self.fan_speed, d),
        }
    }

    /// (min, max, default) in mW, if the driver reports a power range and
    /// exports the setter.
    pub fn power_caps(&self, d: Device) -> Result<crate::backend::PowerCaps, String> {
        if self.set_power_limit.is_none() {
            return Err("nvml.dll has no nvmlDeviceSetPowerManagementLimit".into());
        }
        let f = self.power_constraints.ok_or("nvml.dll has no power limit constraints query")?;
        let (mut min, mut max) = (0, 0);
        let r = unsafe { f(d, &mut min, &mut max) };
        if r != SUCCESS {
            return Err(format!("nvmlDeviceGetPowerManagementLimitConstraints: {}", self.err(r)));
        }
        let fd = self.power_default.ok_or("nvml.dll has no default power limit query")?;
        let mut def = 0;
        let r = unsafe { fd(d, &mut def) };
        if r != SUCCESS {
            return Err(format!("nvmlDeviceGetPowerManagementDefaultLimit: {}", self.err(r)));
        }
        if def == 0 || min == 0 || max < min {
            return Err(format!("driver reported an unusable power range {min}..{max} mW (default {def} mW)"));
        }
        Ok(crate::backend::PowerCaps { min_mw: min, max_mw: max, default_mw: def })
    }

    pub fn power_limit(&self, d: Device) -> Option<u32> {
        self.u32_of(self.power_limit, d)
    }

    pub fn set_power_limit(&self, d: Device, mw: u32) -> anyhow::Result<()> {
        let f = self.set_power_limit.ok_or_else(|| anyhow::anyhow!("power limit setter missing"))?;
        self.check(unsafe { f(d, mw) }, "nvmlDeviceSetPowerManagementLimit")
    }

    fn clock_offset_query(&self, d: Device, dom: Domain) -> Result<ClockOffset, Ret> {
        let f = self.get_clock_offsets.ok_or(-1)?;
        let mut o = ClockOffset {
            version: CLOCK_OFFSET_V1,
            clock_type: if dom == Domain::Core { CLOCK_GRAPHICS } else { CLOCK_MEM },
            pstate: PSTATE_0,
            ..Default::default()
        };
        let r = unsafe { f(d, &mut o) };
        if r == SUCCESS {
            Ok(o)
        } else {
            Err(r)
        }
    }

    /// Read-only probe of a domain: which API (if any) reports a usable
    /// offset range. Nothing is written.
    pub fn probe_offset(&self, d: Device, dom: Domain) -> OffsetProbe {
        let mut detail = Vec::new();
        let label = if dom == Domain::Core { "GPC" } else { "Mem" };

        // Newer API first.
        match (self.get_clock_offsets, self.set_clock_offsets) {
            (Some(_), Some(_)) => match self.clock_offset_query(d, dom) {
                Ok(o) => {
                    detail.push(format!(
                        "nvmlDeviceGetClockOffsets(P0) = {}, range {}..{} (raw NVML units)",
                        o.clock_offset_mhz, o.min_clock_offset_mhz, o.max_clock_offset_mhz
                    ));
                    if o.min_clock_offset_mhz < o.max_clock_offset_mhz {
                        return OffsetProbe {
                            api: Some(OffsetApi::ClockOffsets),
                            range: Some((to_ui(dom, o.min_clock_offset_mhz), to_ui(dom, o.max_clock_offset_mhz))),
                            current: Some(to_ui(dom, o.clock_offset_mhz)),
                            detail: detail.join("; "),
                        };
                    }
                }
                Err(r) => detail.push(format!("nvmlDeviceGetClockOffsets(P0): {}", self.err(r))),
            },
            _ => detail.push("nvmlDeviceGet/SetClockOffsets not exported".into()),
        }

        // Older VF offset API.
        let (minmax, get, set) = match dom {
            Domain::Core => (self.gpc_vf_minmax, self.gpc_vf_get, self.gpc_vf_set.is_some()),
            Domain::Mem => (self.mem_vf_minmax, self.mem_vf_get, self.mem_vf_set.is_some()),
        };
        match (minmax, set) {
            (Some(f), true) => {
                let (mut min, mut max) = (0, 0);
                let r = unsafe { f(d, &mut min, &mut max) };
                if r == SUCCESS {
                    detail.push(format!("nvmlDeviceGet{label}ClkMinMaxVfOffset = {min}..{max} (raw NVML units)"));
                    let current = get.and_then(|g| {
                        let mut v = 0;
                        (unsafe { g(d, &mut v) } == SUCCESS).then_some(v)
                    });
                    if min < max {
                        return OffsetProbe {
                            api: Some(OffsetApi::VfOffset),
                            range: Some((to_ui(dom, min), to_ui(dom, max))),
                            current: current.map(|c| to_ui(dom, c)),
                            detail: detail.join("; "),
                        };
                    }
                } else {
                    detail.push(format!("nvmlDeviceGet{label}ClkMinMaxVfOffset: {}", self.err(r)));
                }
            }
            _ => detail.push(format!("nvmlDevice{label}ClkVfOffset API not exported")),
        }
        OffsetProbe { api: None, range: None, current: None, detail: detail.join("; ") }
    }

    /// Current offset in Leantune units (memory: reported-clock MHz).
    pub fn read_offset(&self, d: Device, dom: Domain, api: OffsetApi) -> Option<i32> {
        let raw = match api {
            OffsetApi::ClockOffsets => self.clock_offset_query(d, dom).ok().map(|o| o.clock_offset_mhz),
            OffsetApi::VfOffset => {
                let g = if dom == Domain::Core { self.gpc_vf_get } else { self.mem_vf_get }?;
                let mut v = 0;
                (unsafe { g(d, &mut v) } == SUCCESS).then_some(v)
            }
        };
        raw.map(|r| to_ui(dom, r))
    }

    /// Set an offset given in Leantune units (memory: reported-clock MHz).
    pub fn set_offset(&self, d: Device, dom: Domain, api: OffsetApi, mhz: i32) -> anyhow::Result<()> {
        let mhz = to_raw(dom, mhz);
        match api {
            OffsetApi::ClockOffsets => {
                let f = self.set_clock_offsets.ok_or_else(|| anyhow::anyhow!("nvmlDeviceSetClockOffsets missing"))?;
                let mut o = ClockOffset {
                    version: CLOCK_OFFSET_V1,
                    clock_type: if dom == Domain::Core { CLOCK_GRAPHICS } else { CLOCK_MEM },
                    pstate: PSTATE_0,
                    clock_offset_mhz: mhz,
                    ..Default::default()
                };
                self.check(unsafe { f(d, &mut o) }, "nvmlDeviceSetClockOffsets")
            }
            OffsetApi::VfOffset => {
                let (f, name) = match dom {
                    Domain::Core => (self.gpc_vf_set, "nvmlDeviceSetGpcClkVfOffset"),
                    Domain::Mem => (self.mem_vf_set, "nvmlDeviceSetMemClkVfOffset"),
                };
                let f = f.ok_or_else(|| anyhow::anyhow!("{name} missing"))?;
                self.check(unsafe { f(d, mhz) }, name)
            }
        }
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                (self.shutdown)();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_version_and_scale() {
        assert_eq!(CLOCK_OFFSET_V1, 0x0100_0018);
        assert_eq!(to_ui(Domain::Mem, 6000), 3000);
        assert_eq!(to_ui(Domain::Mem, -2001), -1000); // rounds toward 0 = narrower
        assert_eq!(to_raw(Domain::Mem, 1500), 3000);
        assert_eq!(to_ui(Domain::Core, -1000), -1000);
        assert_eq!(to_raw(Domain::Core, 250), 250);
    }
}
