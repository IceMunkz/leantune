//! NVAPI (nvapi64.dll) loaded at runtime, used for the P-state 2.0 clock
//! offsets when NVML can't change them.
//!
//! nvapi64.dll exports a single function, `nvapi_QueryInterface(id)`, that
//! returns entry points by 32-bit id. The ids below are the well-known ones
//! used by open-source tools (cross-checked against the `nvapi-sys` crate's
//! `nvid.rs`). `NvAPI_GPU_GetPstates20` and its structs are in NVIDIA's
//! public NVAPI SDK; `NvAPI_GPU_SetPstates20` is not publicly documented.

use std::ffi::{c_char, c_void};

use super::dll::{c_buf_to_string, Library};

pub type Status = i32;
pub type GpuHandle = *mut c_void;

const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_UNLOAD: u32 = 0xD22B_DD7E;
const ID_GET_ERROR_MESSAGE: u32 = 0x6C2D_048C;
const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_GPU_GET_FULL_NAME: u32 = 0xCEEE_8E9F;
const ID_GPU_GET_PCI_IDENTIFIERS: u32 = 0x2DDF_B66E;
const ID_GPU_GET_PSTATES20: u32 = 0x6FF8_1213;
const ID_GPU_SET_PSTATES20: u32 = 0x0F4D_AE6B;

pub const MAX_PHYSICAL_GPUS: usize = 64;
const MAX_PSTATES: usize = 16;
const MAX_CLOCKS: usize = 8;
const MAX_BASE_VOLTAGES: usize = 4;

/// NVAPI_GPU_PUBLIC_CLOCK_GRAPHICS / _MEMORY
pub const CLOCK_GRAPHICS: u32 = 0;
pub const CLOCK_MEMORY: u32 = 4;
/// NVAPI_GPU_PERF_PSTATE_P0
pub const PSTATE_P0: u32 = 0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ParamDelta {
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ClockEntry {
    pub domain_id: u32,
    pub type_id: u32,
    /// bit 0 = bIsEditable
    pub flags: u32,
    pub freq_delta_khz: ParamDelta,
    /// single: [freq_kHz, ..]; range: [minFreq_kHz, maxFreq_kHz, domainId, minV_uV, maxV_uV]
    pub data: [u32; 5],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct BaseVoltageEntry {
    pub domain_id: u32,
    pub flags: u32,
    pub volt_uv: u32,
    pub volt_delta_uv: ParamDelta,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Pstate {
    pub pstate_id: u32,
    pub flags: u32,
    pub clocks: [ClockEntry; MAX_CLOCKS],
    pub base_voltages: [BaseVoltageEntry; MAX_BASE_VOLTAGES],
}

/// NV_GPU_PERF_PSTATES20_INFO_V1
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Pstates20 {
    pub version: u32,
    pub flags: u32,
    pub num_pstates: u32,
    pub num_clocks: u32,
    pub num_base_voltages: u32,
    pub pstates: [Pstate; MAX_PSTATES],
}

const _: () = assert!(std::mem::size_of::<ClockEntry>() == 44);
const _: () = assert!(std::mem::size_of::<BaseVoltageEntry>() == 24);
const _: () = assert!(std::mem::size_of::<Pstates20>() == 0x1C94);
/// MAKE_NVAPI_VERSION(NV_GPU_PERF_PSTATES20_INFO_V1, 1)
pub const PSTATES20_VER1: u32 = std::mem::size_of::<Pstates20>() as u32 | (1 << 16);

impl Pstates20 {
    pub fn zeroed() -> Box<Pstates20> {
        // Plain-old-data; all-zero is a valid value.
        Box::new(unsafe { std::mem::zeroed() })
    }

    /// The P0 entry for a clock domain, if present.
    pub fn p0_clock(&self, domain: u32) -> Option<&ClockEntry> {
        let np = (self.num_pstates as usize).min(MAX_PSTATES);
        let nc = (self.num_clocks as usize).min(MAX_CLOCKS);
        let p = self.pstates[..np].iter().find(|p| p.pstate_id == PSTATE_P0)?;
        p.clocks[..nc].iter().find(|c| c.domain_id == domain)
    }
}

type FnQuery = unsafe extern "C" fn(u32) -> *mut c_void;
type FnVoid = unsafe extern "C" fn() -> Status;
type FnErrMsg = unsafe extern "C" fn(Status, *mut c_char) -> Status;
type FnEnum = unsafe extern "C" fn(*mut GpuHandle, *mut u32) -> Status;
type FnName = unsafe extern "C" fn(GpuHandle, *mut c_char) -> Status;
type FnPciIds = unsafe extern "C" fn(GpuHandle, *mut u32, *mut u32, *mut u32, *mut u32) -> Status;
type FnPstates = unsafe extern "C" fn(GpuHandle, *mut Pstates20) -> Status;

pub struct NvApi {
    initialized: bool,
    unload: Option<FnVoid>,
    error_message: Option<FnErrMsg>,
    enum_gpus: Option<FnEnum>,
    full_name: Option<FnName>,
    pci_ids: Option<FnPciIds>,
    get_pstates20: Option<FnPstates>,
    set_pstates20: Option<FnPstates>,
    _lib: Library,
}

unsafe impl Send for NvApi {}

#[derive(Debug, Clone)]
pub struct NvGpu {
    pub handle: usize,
    pub name: Option<String>,
    /// (device id << 16) | vendor id
    pub pci_device_id: u32,
    pub pci_subsys_id: u32,
}

impl NvGpu {
    pub fn handle(&self) -> GpuHandle {
        self.handle as GpuHandle
    }
}

impl NvApi {
    pub fn load() -> Result<NvApi, String> {
        let lib = Library::system32("nvapi64.dll").ok_or("nvapi64.dll not found")?;
        let query: FnQuery = unsafe { lib.sym(c"nvapi_QueryInterface") }.ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
        /// Resolve an id to a function pointer of type `T` (an extern fn
        /// pointer type matching that entry point), or None if unknown.
        fn resolve<T: Copy>(query: FnQuery, id: u32) -> Option<T> {
            debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
            let p = unsafe { query(id) };
            (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
        }
        macro_rules! get {
            ($id:expr) => {
                resolve(query, $id)
            };
        }
        let init: Option<FnVoid> = get!(ID_INITIALIZE);
        let mut n = NvApi {
            initialized: false,
            unload: get!(ID_UNLOAD),
            error_message: get!(ID_GET_ERROR_MESSAGE),
            enum_gpus: get!(ID_ENUM_PHYSICAL_GPUS),
            full_name: get!(ID_GPU_GET_FULL_NAME),
            pci_ids: get!(ID_GPU_GET_PCI_IDENTIFIERS),
            get_pstates20: get!(ID_GPU_GET_PSTATES20),
            set_pstates20: get!(ID_GPU_SET_PSTATES20),
            _lib: lib,
        };
        let init = init.ok_or("NvAPI_Initialize not available")?;
        let s = unsafe { init() };
        if s != 0 {
            return Err(format!("NvAPI_Initialize failed: {}", n.err(s)));
        }
        n.initialized = true;
        Ok(n)
    }

    pub fn err(&self, s: Status) -> String {
        if let Some(f) = self.error_message {
            let mut buf = [0 as c_char; 64];
            if unsafe { f(s, buf.as_mut_ptr()) } == 0 {
                let m = c_buf_to_string(&buf);
                if !m.is_empty() {
                    return format!("{m} ({s})");
                }
            }
        }
        format!("NvAPI status {s}")
    }

    pub fn has_set_pstates20(&self) -> bool {
        self.set_pstates20.is_some()
    }

    pub fn gpus(&self) -> Vec<NvGpu> {
        let Some(e) = self.enum_gpus else { return Vec::new() };
        let mut handles = [std::ptr::null_mut::<c_void>(); MAX_PHYSICAL_GPUS];
        let mut count = 0u32;
        if unsafe { e(handles.as_mut_ptr(), &mut count) } != 0 {
            return Vec::new();
        }
        handles[..(count as usize).min(MAX_PHYSICAL_GPUS)]
            .iter()
            .filter(|h| !h.is_null())
            .map(|&h| {
                let name = self.full_name.and_then(|f| {
                    let mut buf = [0 as c_char; 64];
                    (unsafe { f(h, buf.as_mut_ptr()) } == 0).then(|| c_buf_to_string(&buf))
                });
                let (mut dev, mut sub, mut rev, mut ext) = (0, 0, 0, 0);
                if let Some(f) = self.pci_ids {
                    if unsafe { f(h, &mut dev, &mut sub, &mut rev, &mut ext) } != 0 {
                        dev = 0;
                        sub = 0;
                    }
                }
                NvGpu { handle: h as usize, name, pci_device_id: dev, pci_subsys_id: sub }
            })
            .collect()
    }

    /// Read-only: NvAPI_GPU_GetPstates20.
    pub fn get_pstates20(&self, h: GpuHandle) -> Result<Box<Pstates20>, String> {
        let f = self.get_pstates20.ok_or("NvAPI_GPU_GetPstates20 not available")?;
        let mut info = Pstates20::zeroed();
        info.version = PSTATES20_VER1;
        let s = unsafe { f(h, &mut *info) };
        if s != 0 {
            return Err(format!("NvAPI_GPU_GetPstates20: {}", self.err(s)));
        }
        Ok(info)
    }

    /// Set the P0 frequency offset of one clock domain (kHz in the API).
    pub fn set_p0_offset(&self, h: GpuHandle, domain: u32, mhz: i32) -> anyhow::Result<()> {
        let f = self.set_pstates20.ok_or_else(|| anyhow::anyhow!("NvAPI_GPU_SetPstates20 not available"))?;
        let mut info = Pstates20::zeroed();
        info.version = PSTATES20_VER1;
        info.num_pstates = 1;
        info.num_clocks = 1;
        info.num_base_voltages = 0;
        info.pstates[0].pstate_id = PSTATE_P0;
        info.pstates[0].clocks[0].domain_id = domain;
        info.pstates[0].clocks[0].freq_delta_khz.value = mhz.saturating_mul(1000);
        let s = unsafe { f(h, &mut *info) };
        if s != 0 {
            anyhow::bail!("NvAPI_GPU_SetPstates20: {}", self.err(s));
        }
        Ok(())
    }
}

impl Drop for NvApi {
    fn drop(&mut self) {
        if self.initialized {
            if let Some(u) = self.unload {
                unsafe {
                    u();
                }
            }
        }
    }
}

/// Offset support for one domain from a pstates20 snapshot: (range in MHz,
/// current offset in MHz) when P0 has an editable entry with a real range.
pub fn p0_offset_info(info: &Pstates20, domain: u32) -> Result<((i32, i32), i32), String> {
    if info.flags & 1 == 0 {
        return Err("P-states are not editable on this GPU (pstates20 bIsEditable = 0)".into());
    }
    let c = info.p0_clock(domain).ok_or("no P0 entry for this clock domain")?;
    if c.flags & 1 == 0 {
        return Err("P0 clock entry is not editable".into());
    }
    let d = c.freq_delta_khz;
    if d.min >= d.max {
        return Err(format!("driver offset range is empty ({}..{} kHz)", d.min, d.max));
    }
    Ok(((d.min / 1000, d.max / 1000), d.value / 1000))
}

/// Human-readable dump of the P0 clock entries (diagnostics).
pub fn describe(info: &Pstates20) -> String {
    let mut s = format!(
        "pstates20: editable={} pstates={} clocks={} voltages={}",
        info.flags & 1,
        info.num_pstates,
        info.num_clocks,
        info.num_base_voltages
    );
    let np = (info.num_pstates as usize).min(MAX_PSTATES);
    let nc = (info.num_clocks as usize).min(MAX_CLOCKS);
    for p in &info.pstates[..np] {
        s.push_str(&format!("\n  P{} editable={}", p.pstate_id, p.flags & 1));
        for c in &p.clocks[..nc] {
            let dom = match c.domain_id {
                CLOCK_GRAPHICS => "graphics",
                CLOCK_MEMORY => "memory",
                7 => "processor",
                8 => "video",
                _ => "other",
            };
            let freq = if c.type_id == 0 {
                format!("{} MHz", c.data[0] / 1000)
            } else {
                format!("{}..{} MHz", c.data[0] / 1000, c.data[1] / 1000)
            };
            s.push_str(&format!(
                "\n    {dom}: {freq}, editable={}, delta {} MHz (range {}..{} MHz)",
                c.flags & 1,
                c.freq_delta_khz.value / 1000,
                c.freq_delta_khz.min / 1000,
                c.freq_delta_khz.max / 1000
            ));
        }
    }
    s
}
