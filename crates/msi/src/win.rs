//! Which interrupts a device has been given, from its allocated resources
//! (Configuration Manager). MSI messages appear as negative IRQ numbers.

use std::ffi::c_void;

#[link(name = "cfgmgr32", kind = "raw-dylib")]
extern "system" {
    fn CM_Locate_DevNodeW(devinst: *mut u32, id: *const u16, flags: u32) -> u32;
    fn CM_Get_First_Log_Conf(log_conf: *mut usize, devinst: u32, flags: u32) -> u32;
    fn CM_Get_Next_Res_Des(res_des: *mut usize, current: usize, for_resource: u32, resource_id: *mut u32, flags: u32) -> u32;
    fn CM_Get_Res_Des_Data_Size(size: *mut u32, res_des: usize, flags: u32) -> u32;
    fn CM_Get_Res_Des_Data(res_des: usize, buffer: *mut c_void, len: u32, flags: u32) -> u32;
    fn CM_Free_Res_Des_Handle(res_des: usize) -> u32;
    fn CM_Free_Log_Conf_Handle(log_conf: usize) -> u32;
}

const CR_SUCCESS: u32 = 0;
const ALLOC_LOG_CONF: u32 = 2;
const RES_TYPE_IRQ: u32 = 4;

/// Allocated IRQ numbers (negative = MSI), or `None` if the device has no
/// allocated resources or can't be found.
pub fn allocated_irqs(instance_id: &str) -> Option<Vec<i64>> {
    let id: Vec<u16> = instance_id.encode_utf16().chain(std::iter::once(0)).collect();
    let mut devinst = 0u32;
    // SAFETY: valid NUL-terminated id and out pointers; handles freed below.
    unsafe {
        if CM_Locate_DevNodeW(&mut devinst, id.as_ptr(), 0) != CR_SUCCESS {
            return None;
        }
        let mut log_conf = 0usize;
        if CM_Get_First_Log_Conf(&mut log_conf, devinst, ALLOC_LOG_CONF) != CR_SUCCESS {
            return None;
        }
        let mut out = Vec::new();
        let mut current = log_conf;
        let mut first = true;
        loop {
            let mut next = 0usize;
            if CM_Get_Next_Res_Des(&mut next, current, RES_TYPE_IRQ, std::ptr::null_mut(), 0) != CR_SUCCESS {
                break;
            }
            if !first {
                CM_Free_Res_Des_Handle(current);
            }
            first = false;
            current = next;
            let mut size = 0u32;
            if CM_Get_Res_Des_Data_Size(&mut size, current, 0) == CR_SUCCESS && size >= 16 {
                let mut buf = vec![0u64; (size as usize).div_ceil(8)];
                if CM_Get_Res_Des_Data(current, buf.as_mut_ptr().cast(), size, 0) == CR_SUCCESS {
                    // IRQ_DES: Count, Type, Flags, Alloc_Num (u32 each), then affinity.
                    let alloc = (buf[1] >> 32) as u32;
                    out.push(i64::from(alloc as i32));
                }
            }
        }
        if !first {
            CM_Free_Res_Des_Handle(current);
        }
        CM_Free_Log_Conf_Handle(log_conf);
        Some(out)
    }
}
