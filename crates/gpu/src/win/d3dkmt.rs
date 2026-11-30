//! Vendor-neutral telemetry from the WDDM kernel interface (the same data
//! Task Manager shows): temperature and memory clock. WDDM 2.4+ drivers only.

use windows::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERADDRESS, D3DKMT_ADAPTERTYPE,
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO,
    KMTQAITYPE_ADAPTERADDRESS, KMTQAITYPE_ADAPTERPERFDATA, KMTQAITYPE_ADAPTERTYPE, KMTQUERYADAPTERINFOTYPE,
};
use windows::Win32::Foundation::LUID;

use crate::GpuTelemetry;

/// Open the adapter, run one KMTQAITYPE query into `T`, close it.
fn query<T: Copy>(luid: LUID, ty: KMTQUERYADAPTERINFOTYPE, mut data: T) -> Option<T> {
    let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: luid, hAdapter: 0 };
    if unsafe { D3DKMTOpenAdapterFromLuid(&mut open) }.is_err() {
        return None;
    }
    let mut q = D3DKMT_QUERYADAPTERINFO {
        hAdapter: open.hAdapter,
        Type: ty,
        pPrivateDriverData: &mut data as *mut T as *mut core::ffi::c_void,
        PrivateDriverDataSize: std::mem::size_of::<T>() as u32,
    };
    let ok = unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok();
    let close = D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter };
    unsafe {
        let _ = D3DKMTCloseAdapter(&close);
    }
    ok.then_some(data)
}

pub fn perf_data(luid: LUID) -> Option<D3DKMT_ADAPTER_PERFDATA> {
    query(luid, KMTQAITYPE_ADAPTERPERFDATA, D3DKMT_ADAPTER_PERFDATA { PhysicalAdapterIndex: 0, ..Default::default() })
}

/// D3DKMT_ADAPTERTYPE bits.
pub const TYPE_SOFTWARE_DEVICE: u32 = 1 << 2;
pub const TYPE_INDIRECT_DISPLAY: u32 = 1 << 6;
pub const TYPE_PARAVIRTUALIZED: u32 = 1 << 7;

pub fn adapter_type(luid: LUID) -> Option<u32> {
    query(luid, KMTQAITYPE_ADAPTERTYPE, D3DKMT_ADAPTERTYPE::default()).map(|t| unsafe { t.Anonymous.Value })
}

/// PCI (bus, device, function) of the adapter.
pub fn pci_address(luid: LUID) -> Option<(u32, u32, u32)> {
    query(luid, KMTQAITYPE_ADAPTERADDRESS, D3DKMT_ADAPTERADDRESS::default())
        // Non-PCI (software / indirect) adapters report all-ones.
        .filter(|a| a.BusNumber != u32::MAX)
        .map(|a| (a.BusNumber, a.DeviceNumber, a.FunctionNumber))
}

pub fn telemetry(luid: LUID) -> GpuTelemetry {
    let mut t = GpuTelemetry::default();
    if let Some(d) = perf_data(luid) {
        // Temperature is in tenths of a degree Celsius.
        if d.Temperature > 0 && d.Temperature < 2000 {
            t.temp_c = Some(d.Temperature as f32 / 10.0);
        }
        if d.MemoryFrequency > 0 {
            t.mem_clock_mhz = Some((d.MemoryFrequency / 1_000_000) as u32);
        }
    }
    t
}
