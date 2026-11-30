//! Adapter enumeration through DXGI, with virtual/software adapters removed.

use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::core::Interface;

use super::d3dkmt;

#[derive(Debug, Clone)]
pub struct Adapter {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub subsys_id: u32,
    pub luid: LUID,
    pub dedicated_mb: u64,
    pub software: bool,
    /// Windows driver version, e.g. "32.0.16.2114".
    pub umd_version: Option<String>,
    /// D3DKMT_ADAPTERTYPE flags.
    pub kmt_type: Option<u32>,
    /// PCI (bus, device, function).
    pub pci_addr: Option<(u32, u32, u32)>,
}

impl Adapter {
    pub fn is_virtual(&self) -> bool {
        is_virtual(&self.name, self.vendor_id, self.software, self.kmt_type)
    }
}

pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_AMD: u32 = 0x1002;
pub const VENDOR_AMD_ALT: u32 = 0x1022;
pub const VENDOR_INTEL: u32 = 0x8086;
pub const VENDOR_MICROSOFT: u32 = 0x1414;

/// Name fragments of virtual / remote / indirect display adapters.
const VIRTUAL_NAME_HINTS: &[&str] = &[
    "basic display",
    "basic render",
    "parsec",
    "virtual",
    "remote display",
    "indirect display",
    "iddsample",
    "spacedesk",
    "vmware",
    "virtualbox",
    "hyper-v",
    "citrix",
    "displaylink",
    "duet display",
    "splashtop",
    "sunshine",
    "usb mobile monitor",
];

/// True for adapters that are not a physical GPU we can tune.
pub fn is_virtual(name: &str, vendor_id: u32, software: bool, kmt_type: Option<u32>) -> bool {
    if software || vendor_id == VENDOR_MICROSOFT || vendor_id == 0 {
        return true;
    }
    let virt = d3dkmt::TYPE_SOFTWARE_DEVICE | d3dkmt::TYPE_INDIRECT_DISPLAY | d3dkmt::TYPE_PARAVIRTUALIZED;
    if kmt_type.is_some_and(|t| t & virt != 0) {
        return true;
    }
    let n = name.to_ascii_lowercase();
    VIRTUAL_NAME_HINTS.iter().any(|h| n.contains(h))
}

fn umd_version(v: i64) -> String {
    let v = v as u64;
    format!("{}.{}.{}.{}", (v >> 48) & 0xFFFF, (v >> 32) & 0xFFFF, (v >> 16) & 0xFFFF, v & 0xFFFF)
}

/// All adapters DXGI reports (unfiltered). Errors → empty list.
pub fn enumerate_all() -> Vec<Adapter> {
    let mut out = Vec::new();
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(f) => f,
        Err(e) => {
            log::warn!("CreateDXGIFactory1 failed: {e}");
            return out;
        }
    };
    for i in 0u32.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
        let software = desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
        let umd = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }.ok().map(umd_version);
        out.push(Adapter {
            name,
            vendor_id: desc.VendorId,
            device_id: desc.DeviceId,
            subsys_id: desc.SubSysId,
            luid: desc.AdapterLuid,
            dedicated_mb: desc.DedicatedVideoMemory as u64 / (1024 * 1024),
            software,
            umd_version: umd,
            kmt_type: d3dkmt::adapter_type(desc.AdapterLuid),
            pci_addr: d3dkmt::pci_address(desc.AdapterLuid),
        });
    }
    out
}

/// Identity of the physical device behind an adapter: its PCI address when
/// known (several DXGI adapters can share one GPU), else its LUID.
fn identity(a: &Adapter) -> (u32, u32, u32, u32, u32) {
    match a.pci_addr {
        Some((b, d, f)) => (1, a.vendor_id, b, d, f),
        None => (0, a.luid.LowPart, a.luid.HighPart as u32, 0, 0),
    }
}

/// Physical GPUs only, one entry per physical device.
pub fn enumerate_physical() -> Vec<Adapter> {
    dedupe(enumerate_all().into_iter().filter(|a| !a.is_virtual()).collect())
}

fn dedupe(adapters: Vec<Adapter>) -> Vec<Adapter> {
    let mut seen = Vec::new();
    adapters
        .into_iter()
        .filter(|a| {
            let key = identity(a);
            if seen.contains(&key) {
                false
            } else {
                seen.push(key);
                true
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, vendor: u32, luid: u32, pci: Option<(u32, u32, u32)>) -> Adapter {
        Adapter {
            name: name.into(),
            vendor_id: vendor,
            device_id: 0x2206,
            subsys_id: 0,
            luid: LUID { LowPart: luid, HighPart: 0 },
            dedicated_mb: 0,
            software: false,
            umd_version: None,
            kmt_type: Some(1),
            pci_addr: pci,
        }
    }

    #[test]
    fn virtual_adapters_are_recognised() {
        assert!(is_virtual("Parsec Virtual Display Adapter", 0x1234, false, None));
        assert!(is_virtual("Microsoft Basic Display Adapter", VENDOR_AMD, false, None));
        assert!(is_virtual("Microsoft Basic Render Driver", VENDOR_MICROSOFT, true, None));
        assert!(is_virtual("Some GPU", VENDOR_NVIDIA, false, Some(d3dkmt::TYPE_INDIRECT_DISPLAY | 1)));
        assert!(is_virtual("Some GPU", VENDOR_NVIDIA, false, Some(d3dkmt::TYPE_PARAVIRTUALIZED)));
        assert!(!is_virtual("NVIDIA GeForce RTX 3080", VENDOR_NVIDIA, false, Some(3)));
        assert!(!is_virtual("AMD Radeon RX 7900 XTX", VENDOR_AMD, false, None));
        assert!(!is_virtual("Intel(R) Arc(TM) A770 Graphics", VENDOR_INTEL, false, None));
    }

    #[test]
    fn duplicates_of_one_physical_gpu_are_merged() {
        let v = dedupe(vec![
            adapter("RTX", VENDOR_NVIDIA, 1, Some((1, 0, 0))),
            adapter("RTX", VENDOR_NVIDIA, 2, Some((1, 0, 0))),
            adapter("RTX", VENDOR_NVIDIA, 3, Some((2, 0, 0))),
            adapter("X", VENDOR_INTEL, 4, None),
            adapter("X", VENDOR_INTEL, 4, None),
            adapter("Y", VENDOR_INTEL, 5, None),
        ]);
        let luids: Vec<u32> = v.iter().map(|a| a.luid.LowPart).collect();
        assert_eq!(luids, vec![1, 3, 4, 5]);
    }
}
