//! MSI mode per device, like the MSI Mode Utility.
//!
//! Devices can signal interrupts the old way (a shared, line-based IRQ) or
//! with Message Signaled Interrupts (MSI/MSI-X), which avoid sharing and are
//! usually handled faster. Windows uses MSI when the driver opts in through
//! `MSISupported` under the device's `Interrupt Management` key; this crate
//! reads and changes that value and the interrupt priority next to it.
//!
//! Registry access goes through [`SystemOps`], so the logic is tested with
//! `FakeSystem`. Reading which mode is actually in use (from the device's
//! allocated resources) is in `win.rs`. Changes apply after a restart.

use leantune_core::system::SystemOps;
use leantune_core::system::RegData;
use leantune_core::DeviceClass;
use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::allocated_irqs;

#[cfg(not(windows))]
pub fn allocated_irqs(_instance_id: &str) -> Option<Vec<i64>> {
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Undefined,
    Low,
    Normal,
    High,
}

impl Priority {
    fn from_code(c: u32) -> Priority {
        match c {
            1 => Priority::Low,
            2 => Priority::Normal,
            3 => Priority::High,
            _ => Priority::Undefined,
        }
    }
    fn code(self) -> u32 {
        match self {
            Priority::Undefined => 0,
            Priority::Low => 1,
            Priority::Normal => 2,
            Priority::High => 3,
        }
    }
}

/// Which interrupt mode the device is using right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IrqMode {
    Msi,
    LineBased,
    /// No interrupt allocated (device idle or not started) or unreadable.
    Unknown,
}

/// Allocated IRQ numbers -> mode. MSI interrupts show up as negative numbers.
pub fn mode_from_irqs(irqs: Option<&[i64]>) -> IrqMode {
    match irqs {
        Some(v) if !v.is_empty() && v.iter().all(|&n| n < 0) => IrqMode::Msi,
        Some(v) if !v.is_empty() => IrqMode::LineBased,
        _ => IrqMode::Unknown,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MsiDevice {
    pub instance_id: String,
    pub name: String,
    pub class: DeviceClass,
    /// `MSISupported` as set now (`None` = not set; the driver decides).
    pub msi_setting: Option<u32>,
    /// `MessageNumberLimit`, if the driver set one.
    pub message_limit: Option<u32>,
    pub priority: Priority,
    pub mode: IrqMode,
    /// Number of interrupts allocated (MSI-X devices often have several).
    pub interrupts: u32,
    /// Storage controllers aren't offered: a wrong setting there can stop
    /// Windows from starting.
    pub locked: bool,
}

const ENUM: &str = r"HKLM\SYSTEM\CurrentControlSet\Enum";

fn im_key(instance: &str) -> String {
    format!(r"{ENUM}\{instance}\Device Parameters\Interrupt Management")
}
fn msi_key(instance: &str) -> String {
    format!(r"{}\MessageSignaledInterruptProperties", im_key(instance))
}
fn affinity_key(instance: &str) -> String {
    format!(r"{}\Affinity Policy", im_key(instance))
}

fn dword(d: Option<RegData>) -> Option<u32> {
    match d? {
        RegData::Dword(v) => Some(v),
        _ => None,
    }
}

const CLASSES: [DeviceClass; 5] =
    [DeviceClass::Display, DeviceClass::Net, DeviceClass::Usb, DeviceClass::Audio, DeviceClass::Storage];

/// Every present PCI device in the classes MSI matters for, with its
/// settings and current mode. `irqs` looks up allocated interrupts.
pub fn list<S: SystemOps>(sys: &S, irqs: &dyn Fn(&str) -> Option<Vec<i64>>) -> Vec<MsiDevice> {
    let mut out: Vec<MsiDevice> = Vec::new();
    for class in CLASSES {
        for d in sys.devices(class).unwrap_or_default() {
            if out.iter().any(|x| x.instance_id.eq_ignore_ascii_case(&d.instance_id)) {
                continue;
            }
            let id = d.instance_id.clone();
            let allocated = irqs(&id);
            out.push(MsiDevice {
                msi_setting: dword(sys.reg_get(&msi_key(&id), "MSISupported").ok().flatten()),
                message_limit: dword(sys.reg_get(&msi_key(&id), "MessageNumberLimit").ok().flatten()),
                priority: Priority::from_code(
                    dword(sys.reg_get(&affinity_key(&id), "DevicePriority").ok().flatten()).unwrap_or(0),
                ),
                mode: mode_from_irqs(allocated.as_deref()),
                interrupts: allocated.map_or(0, |v| v.len() as u32),
                locked: class == DeviceClass::Storage,
                name: d.name.unwrap_or_else(|| id.clone()),
                class,
                instance_id: id,
            });
        }
    }
    out
}

/// What a device had before Leantune changed it, so it can be put back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Original {
    pub msi: Option<RegData>,
    pub priority: Option<RegData>,
    /// Keys Leantune created (removed again on restore if empty).
    pub created_keys: Vec<String>,
}

impl Original {
    /// Keep the first-seen values; add keys created later.
    pub fn merge_later(&mut self, later: Original) {
        for k in later.created_keys {
            if !self.created_keys.contains(&k) {
                self.created_keys.push(k);
            }
        }
    }
}

/// Change a device: `msi` on/off and/or `priority`. Returns what it had
/// before (both values, whatever was changed). Refuses locked classes.
pub fn apply<S: SystemOps>(
    sys: &S,
    device: &MsiDevice,
    msi: Option<bool>,
    priority: Option<Priority>,
) -> anyhow::Result<Original> {
    if device.locked {
        anyhow::bail!("{} is a storage controller; Leantune doesn't change those", device.name);
    }
    let id = &device.instance_id;
    let mut orig = Original {
        msi: sys.reg_get(&msi_key(id), "MSISupported")?,
        priority: sys.reg_get(&affinity_key(id), "DevicePriority")?,
        created_keys: Vec::new(),
    };
    let ensure = |path: String, orig: &mut Original| -> anyhow::Result<()> {
        if !sys.reg_key_exists(&path)? {
            sys.reg_create_key(&path)?;
            orig.created_keys.push(path);
        }
        Ok(())
    };
    if let Some(on) = msi {
        ensure(im_key(id), &mut orig)?;
        ensure(msi_key(id), &mut orig)?;
        sys.reg_set(&msi_key(id), "MSISupported", &RegData::Dword(u32::from(on)))?;
    }
    match priority {
        Some(Priority::Undefined) => {
            if orig.priority.is_some() {
                sys.reg_delete_value(&affinity_key(id), "DevicePriority")?;
            }
        }
        Some(p) => {
            ensure(im_key(id), &mut orig)?;
            ensure(affinity_key(id), &mut orig)?;
            sys.reg_set(&affinity_key(id), "DevicePriority", &RegData::Dword(p.code()))?;
        }
        None => {}
    }
    Ok(orig)
}

/// Put a device back the way [`Original`] recorded it.
pub fn restore<S: SystemOps>(sys: &S, instance_id: &str, orig: &Original) -> anyhow::Result<()> {
    let put = |path: String, name: &str, value: &Option<RegData>| -> anyhow::Result<()> {
        match value {
            Some(v) => sys.reg_set(&path, name, v),
            None => {
                if sys.reg_get(&path, name)?.is_some() {
                    sys.reg_delete_value(&path, name)?;
                }
                Ok(())
            }
        }
    };
    put(msi_key(instance_id), "MSISupported", &orig.msi)?;
    put(affinity_key(instance_id), "DevicePriority", &orig.priority)?;
    // Deepest first, so a parent is empty by the time it's checked.
    let mut keys = orig.created_keys.clone();
    keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
    for k in keys {
        let _ = sys.reg_delete_key_if_empty(&k);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use leantune_core::fake::FakeSystem;

    const GPU: &str = r"PCI\VEN_10DE&DEV_2684&SUBSYS_0\4&1&0&0008";
    const NVME: &str = r"PCI\VEN_144D&DEV_A80A&SUBSYS_0\4&2&0&00E8";

    fn sys() -> FakeSystem {
        let s = FakeSystem::new();
        s.add_device(DeviceClass::Display, GPU, None);
        s.add_device(DeviceClass::Storage, NVME, None);
        s
    }

    fn find(list: &[MsiDevice], id: &str) -> MsiDevice {
        list.iter().find(|d| d.instance_id == id).cloned().unwrap()
    }

    #[test]
    fn modes_from_interrupts() {
        assert_eq!(mode_from_irqs(Some(&[-4294967294, -4294967293])), IrqMode::Msi);
        assert_eq!(mode_from_irqs(Some(&[16])), IrqMode::LineBased);
        assert_eq!(mode_from_irqs(Some(&[])), IrqMode::Unknown);
        assert_eq!(mode_from_irqs(None), IrqMode::Unknown);
    }

    #[test]
    fn lists_devices_with_settings() {
        let s = sys();
        s.set_reg(&msi_key(GPU), "MSISupported", RegData::Dword(0));
        s.set_reg(&affinity_key(GPU), "DevicePriority", RegData::Dword(3));
        let irq = |id: &str| (id == GPU).then(|| vec![16]);
        let l = list(&s, &irq);
        let gpu = find(&l, GPU);
        assert_eq!(gpu.msi_setting, Some(0));
        assert_eq!(gpu.priority, Priority::High);
        assert_eq!(gpu.mode, IrqMode::LineBased);
        assert!(!gpu.locked);
        let nvme = find(&l, NVME);
        assert!(nvme.locked);
        assert_eq!(nvme.msi_setting, None);
        assert_eq!(nvme.mode, IrqMode::Unknown);
    }

    #[test]
    fn apply_and_restore_round_trip_with_new_keys() {
        let s = sys();
        let gpu = find(&list(&s, &|_| None), GPU);
        assert!(!s.has_key(&im_key(GPU)));
        let orig = apply(&s, &gpu, Some(true), Some(Priority::High)).unwrap();
        assert_eq!(s.reg(&msi_key(GPU), "MSISupported"), Some(RegData::Dword(1)));
        assert_eq!(s.reg(&affinity_key(GPU), "DevicePriority"), Some(RegData::Dword(3)));
        assert_eq!(orig.msi, None);
        assert_eq!(orig.created_keys.len(), 3);
        restore(&s, GPU, &orig).unwrap();
        assert_eq!(s.reg(&msi_key(GPU), "MSISupported"), None);
        assert!(!s.has_key(&msi_key(GPU)));
        assert!(!s.has_key(&affinity_key(GPU)));
        assert!(!s.has_key(&im_key(GPU)));
    }

    #[test]
    fn restore_puts_back_existing_values_and_keeps_existing_keys() {
        let s = sys();
        s.set_reg(&msi_key(GPU), "MSISupported", RegData::Dword(0));
        s.set_reg(&msi_key(GPU), "MessageNumberLimit", RegData::Dword(16));
        let gpu = find(&list(&s, &|_| None), GPU);
        let orig = apply(&s, &gpu, Some(true), None).unwrap();
        assert_eq!(orig.msi, Some(RegData::Dword(0)));
        assert!(orig.created_keys.is_empty());
        restore(&s, GPU, &orig).unwrap();
        assert_eq!(s.reg(&msi_key(GPU), "MSISupported"), Some(RegData::Dword(0)));
        assert_eq!(s.reg(&msi_key(GPU), "MessageNumberLimit"), Some(RegData::Dword(16)));
    }

    #[test]
    fn undefined_priority_removes_the_value() {
        let s = sys();
        s.set_reg(&affinity_key(GPU), "DevicePriority", RegData::Dword(1));
        let gpu = find(&list(&s, &|_| None), GPU);
        let orig = apply(&s, &gpu, None, Some(Priority::Undefined)).unwrap();
        assert_eq!(s.reg(&affinity_key(GPU), "DevicePriority"), None);
        restore(&s, GPU, &orig).unwrap();
        assert_eq!(s.reg(&affinity_key(GPU), "DevicePriority"), Some(RegData::Dword(1)));
    }

    #[test]
    fn storage_is_refused() {
        let s = sys();
        let nvme = find(&list(&s, &|_| None), NVME);
        assert!(apply(&s, &nvme, Some(true), None).is_err());
        assert_eq!(s.reg(&msi_key(NVME), "MSISupported"), None);
    }

    #[test]
    fn merge_keeps_first_values() {
        let mut a = Original { msi: Some(RegData::Dword(0)), priority: None, created_keys: vec!["k1".into()] };
        a.merge_later(Original { msi: Some(RegData::Dword(1)), priority: None, created_keys: vec!["k1".into(), "k2".into()] });
        assert_eq!(a.msi, Some(RegData::Dword(0)));
        assert_eq!(a.created_keys, vec!["k1", "k2"]);
    }
}
