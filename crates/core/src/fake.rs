//! An in-memory [`SystemOps`] for tests: registry, services, tasks, BCD,
//! power plans, devices, commands and Store apps, plus failure injection.
//!
//! ```
//! use leantune_core::fake::FakeSystem;
//! use leantune_core::system::RegData;
//! let sys = FakeSystem::new();
//! sys.set_reg(r"HKLM\SOFTWARE\Test", "Value", RegData::Dword(1));
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Result};

use crate::model::{DeviceClass, ServiceStart};
use crate::system::*;

pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FakeKey {
    /// lowercase name → (original name, data)
    pub values: BTreeMap<String, (String, RegData)>,
}

/// A command the fake understands: `apply` turns it on, `revert` off, and
/// `check` prints `on_text` / `off_text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeToggle {
    pub program: String,
    pub apply: Vec<String>,
    pub revert: Vec<String>,
    pub check: Vec<String>,
    pub on_text: String,
    pub off_text: String,
    pub on: bool,
}

/// Everything observable about the fake machine. Compare two snapshots to
/// check that a revert restored the exact prior state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FakeWorld {
    /// lowercase key path (`hklm\...`) → key
    pub keys: BTreeMap<String, FakeKey>,
    pub services: BTreeMap<String, ServiceStart>,
    pub tasks: BTreeMap<String, bool>,
    pub bcd: BTreeMap<String, String>,
    pub schemes: Vec<PowerSchemeInfo>,
    /// Hidden built-in templates that can be duplicated but not activated.
    pub templates: Vec<String>,
    pub active_scheme: String,
    /// (scheme, subgroup, setting) lowercase → (ac, dc)
    pub power_settings: BTreeMap<(String, String, String), (u32, u32)>,
    pub devices: Vec<(DeviceClass, DeviceInfo)>,
    pub toggles: Vec<FakeToggle>,
    pub appx: BTreeSet<String>,
}

type Observer = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Control {
    fail_writes: Vec<String>,
    fail_reads: Vec<String>,
    command_log: Vec<String>,
    writes: Vec<String>,
    observer: Option<Observer>,
    os_build: u32,
}

/// See the module docs.
pub struct FakeSystem {
    world: Mutex<FakeWorld>,
    ctl: Mutex<Control>,
}

impl Default for FakeSystem {
    fn default() -> Self {
        Self::new()
    }
}

fn norm_path(path: &str) -> Result<String> {
    let (root, sub) = split_reg_path(path)?;
    let r = match root {
        RegRoot::Hklm => "hklm",
        RegRoot::Hkcu => "hkcu",
    };
    Ok(if sub.is_empty() { r.to_string() } else { format!("{r}\\{}", sub.to_ascii_lowercase()) })
}

fn parent(p: &str) -> Option<&str> {
    p.rfind('\\').map(|i| &p[..i])
}

impl FakeSystem {
    /// Build 26100; Balanced active, High performance listed, Ultimate hidden.
    pub fn new() -> Self {
        let world = FakeWorld {
            schemes: vec![
                PowerSchemeInfo {
                    guid: BALANCED.into(),
                    friendly_name: Some(r"@%SystemRoot%\system32\powrprof.dll,-15,Balanced".into()),
                },
                PowerSchemeInfo {
                    guid: HIGH.into(),
                    friendly_name: Some(r"@%SystemRoot%\system32\powrprof.dll,-13,High performance".into()),
                },
            ],
            templates: vec![ULTIMATE.into()],
            active_scheme: BALANCED.into(),
            ..Default::default()
        };
        FakeSystem {
            world: Mutex::new(world),
            ctl: Mutex::new(Control { os_build: 26100, ..Default::default() }),
        }
    }

    fn w(&self) -> std::sync::MutexGuard<'_, FakeWorld> {
        self.world.lock().unwrap()
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Control> {
        self.ctl.lock().unwrap()
    }

    /// Record a mutation; fails if it matches an injected failure.
    fn write_op(&self, op: String) -> Result<()> {
        let observer = {
            let mut c = self.c();
            let lower = op.to_ascii_lowercase();
            if c.fail_writes.iter().any(|p| lower.contains(p)) {
                bail!("injected failure: {op}");
            }
            c.writes.push(op.clone());
            c.observer.clone()
        };
        if let Some(o) = observer {
            o(&op);
        }
        Ok(())
    }

    fn read_op(&self, op: String) -> Result<()> {
        let lower = op.to_ascii_lowercase();
        if self.c().fail_reads.iter().any(|p| lower.contains(p)) {
            bail!("injected read failure: {op}");
        }
        Ok(())
    }

    // ---- test helpers ----

    pub fn world(&self) -> FakeWorld {
        self.w().clone()
    }

    /// Replace the whole machine state (e.g. to carry it across an engine
    /// "restart" in tests).
    pub fn replace_world(&self, world: FakeWorld) {
        *self.w() = world;
    }

    pub fn set_os_build(&self, b: u32) {
        self.c().os_build = b;
    }

    /// Any later mutation whose description contains `pattern`
    /// (case-insensitive) fails, e.g. `"reg_set hklm\\software\\x"`,
    /// `"service foo"`, `"command netsh"`.
    pub fn fail_writes(&self, pattern: &str) {
        self.c().fail_writes.push(pattern.to_ascii_lowercase());
    }

    pub fn fail_reads(&self, pattern: &str) {
        self.c().fail_reads.push(pattern.to_ascii_lowercase());
    }

    pub fn clear_failures(&self) {
        let mut c = self.c();
        c.fail_writes.clear();
        c.fail_reads.clear();
    }

    /// Called with the description of every mutation, just before it happens.
    pub fn set_observer(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        self.c().observer = Some(Arc::new(f));
    }

    /// Descriptions of all successful mutations so far.
    pub fn writes(&self) -> Vec<String> {
        self.c().writes.clone()
    }

    pub fn command_log(&self) -> Vec<String> {
        self.c().command_log.clone()
    }

    pub fn set_reg(&self, path: &str, name: &str, data: RegData) {
        self.reg_set_inner(path, name, data).unwrap();
    }

    pub fn reg(&self, path: &str, name: &str) -> Option<RegData> {
        self.reg_get_inner(path, name).unwrap()
    }

    pub fn has_key(&self, path: &str) -> bool {
        self.w().keys.contains_key(&norm_path(path).unwrap())
    }

    pub fn add_key(&self, path: &str) {
        self.create_inner(&norm_path(path).unwrap());
    }

    pub fn set_service(&self, name: &str, start: ServiceStart) {
        self.w().services.insert(name.to_ascii_lowercase(), start);
    }

    pub fn service(&self, name: &str) -> Option<ServiceStart> {
        self.w().services.get(&name.to_ascii_lowercase()).copied()
    }

    pub fn set_task(&self, path: &str, enabled: bool) {
        self.w().tasks.insert(path.to_ascii_lowercase(), enabled);
    }

    pub fn task(&self, path: &str) -> Option<bool> {
        self.w().tasks.get(&path.to_ascii_lowercase()).copied()
    }

    pub fn set_bcd(&self, name: &str, value: &str) {
        self.w().bcd.insert(name.to_ascii_lowercase(), value.to_string());
    }

    pub fn bcd(&self, name: &str) -> Option<String> {
        self.w().bcd.get(&name.to_ascii_lowercase()).cloned()
    }

    pub fn add_scheme(&self, guid: &str, friendly_name: Option<&str>) {
        self.w().schemes.push(PowerSchemeInfo {
            guid: guid.to_ascii_lowercase(),
            friendly_name: friendly_name.map(str::to_owned),
        });
    }

    pub fn set_active_scheme(&self, guid: &str) {
        self.w().active_scheme = guid.to_ascii_lowercase();
    }

    pub fn active_scheme(&self) -> String {
        self.w().active_scheme.clone()
    }

    pub fn has_scheme(&self, guid: &str) -> bool {
        self.w().schemes.iter().any(|s| s.guid.eq_ignore_ascii_case(guid))
    }

    pub fn set_power_setting(&self, scheme: &str, subgroup: &str, setting: &str, ac: u32, dc: u32) {
        self.w().power_settings.insert(key3(scheme, subgroup, setting), (ac, dc));
    }

    pub fn power_setting(&self, scheme: &str, subgroup: &str, setting: &str) -> Option<(u32, u32)> {
        self.w().power_settings.get(&key3(scheme, subgroup, setting)).copied()
    }

    pub fn add_device(&self, class: DeviceClass, instance_id: &str, driver: Option<&str>) {
        self.w().devices.push((
            class,
            DeviceInfo {
                instance_id: instance_id.into(),
                driver: driver.map(str::to_owned),
                name: Some(format!("Fake device {instance_id}")),
            },
        ));
    }

    pub fn add_toggle(&self, t: FakeToggle) {
        self.w().toggles.push(t);
    }

    pub fn toggle_on(&self, program: &str, apply: &[String]) -> Option<bool> {
        self.w().toggles.iter().find(|t| t.program == program && t.apply == apply).map(|t| t.on)
    }

    pub fn add_appx(&self, package: &str) {
        self.w().appx.insert(package.to_ascii_lowercase());
    }

    // ---- registry internals ----

    fn create_inner(&self, key: &str) {
        let mut w = self.w();
        let mut cur = Some(key);
        while let Some(k) = cur {
            if !k.contains('\\') {
                break; // roots always exist
            }
            w.keys.entry(k.to_string()).or_default();
            cur = parent(k);
        }
    }

    fn reg_get_inner(&self, path: &str, name: &str) -> Result<Option<RegData>> {
        let k = norm_path(path)?;
        Ok(self
            .w()
            .keys
            .get(&k)
            .and_then(|key| key.values.get(&name.to_ascii_lowercase()))
            .map(|(_, d)| d.clone()))
    }

    fn reg_set_inner(&self, path: &str, name: &str, data: RegData) -> Result<()> {
        let k = norm_path(path)?;
        self.create_inner(&k);
        let mut w = self.w();
        w.keys
            .get_mut(&k)
            .ok_or_else(|| anyhow!("cannot write to a hive root"))?
            .values
            .insert(name.to_ascii_lowercase(), (name.to_string(), data));
        Ok(())
    }

    fn snapshot_inner(w: &FakeWorld, k: &str) -> Option<RegKeySnapshot> {
        let key = w.keys.get(k)?;
        let mut snap = RegKeySnapshot::default();
        for (orig, d) in key.values.values() {
            snap.values.insert(orig.clone(), d.clone());
        }
        let prefix = format!("{k}\\");
        for child in w.keys.keys().filter(|c| c.starts_with(&prefix) && !c[prefix.len()..].contains('\\')) {
            let name = child[prefix.len()..].to_string();
            if let Some(s) = Self::snapshot_inner(w, child) {
                snap.subkeys.insert(name, s);
            }
        }
        Some(snap)
    }
}

fn key3(a: &str, b: &str, c: &str) -> (String, String, String) {
    (a.to_ascii_lowercase(), b.to_ascii_lowercase(), c.to_ascii_lowercase())
}

impl SystemOps for FakeSystem {
    fn os_build(&self) -> u32 {
        self.c().os_build
    }

    fn reg_get(&self, path: &str, name: &str) -> Result<Option<RegData>> {
        self.read_op(format!("reg_get {path}\\{name}"))?;
        self.reg_get_inner(path, name)
    }

    fn reg_set(&self, path: &str, name: &str, data: &RegData) -> Result<()> {
        self.write_op(format!("reg_set {path}\\{name}"))?;
        self.reg_set_inner(path, name, data.clone())
    }

    fn reg_delete_value(&self, path: &str, name: &str) -> Result<()> {
        self.write_op(format!("reg_delete_value {path}\\{name}"))?;
        let k = norm_path(path)?;
        if let Some(key) = self.w().keys.get_mut(&k) {
            key.values.remove(&name.to_ascii_lowercase());
        }
        Ok(())
    }

    fn reg_key_exists(&self, path: &str) -> Result<bool> {
        self.read_op(format!("reg_key_exists {path}"))?;
        let k = norm_path(path)?;
        Ok(!k.contains('\\') || self.w().keys.contains_key(&k))
    }

    fn reg_create_key(&self, path: &str) -> Result<()> {
        self.write_op(format!("reg_create_key {path}"))?;
        self.create_inner(&norm_path(path)?);
        Ok(())
    }

    fn reg_delete_key(&self, path: &str) -> Result<()> {
        self.write_op(format!("reg_delete_key {path}"))?;
        let k = norm_path(path)?;
        if !k.contains('\\') {
            bail!("refusing to delete a hive root");
        }
        let prefix = format!("{k}\\");
        self.w().keys.retain(|p, _| p != &k && !p.starts_with(&prefix));
        Ok(())
    }

    fn reg_delete_key_if_empty(&self, path: &str) -> Result<bool> {
        let k = norm_path(path)?;
        let empty = {
            let w = self.w();
            let Some(key) = w.keys.get(&k) else { return Ok(false) };
            let prefix = format!("{k}\\");
            key.values.is_empty() && !w.keys.keys().any(|p| p.starts_with(&prefix))
        };
        if !empty {
            return Ok(false);
        }
        self.write_op(format!("reg_delete_key_if_empty {path}"))?;
        self.w().keys.remove(&k);
        Ok(true)
    }

    fn reg_snapshot(&self, path: &str) -> Result<Option<RegKeySnapshot>> {
        self.read_op(format!("reg_snapshot {path}"))?;
        let k = norm_path(path)?;
        Ok(Self::snapshot_inner(&self.w(), &k))
    }

    fn service_start(&self, name: &str) -> Result<Option<ServiceStart>> {
        self.read_op(format!("service_start {name}"))?;
        Ok(self.service(name))
    }

    fn set_service_start(&self, name: &str, start: ServiceStart) -> Result<()> {
        self.write_op(format!("service {name}"))?;
        let mut w = self.w();
        let s = w.services.get_mut(&name.to_ascii_lowercase()).ok_or_else(|| anyhow!("no service {name}"))?;
        *s = start;
        Ok(())
    }

    fn task_enabled(&self, path: &str) -> Result<Option<bool>> {
        self.read_op(format!("task_enabled {path}"))?;
        Ok(self.task(path))
    }

    fn set_task_enabled(&self, path: &str, enabled: bool) -> Result<()> {
        self.write_op(format!("task {path}"))?;
        let mut w = self.w();
        let t = w.tasks.get_mut(&path.to_ascii_lowercase()).ok_or_else(|| anyhow!("no task {path}"))?;
        *t = enabled;
        Ok(())
    }

    fn bcd_get(&self, name: &str) -> Result<Option<String>> {
        self.read_op(format!("bcd_get {name}"))?;
        Ok(self.bcd(name))
    }

    fn bcd_set(&self, name: &str, value: &str) -> Result<()> {
        self.write_op(format!("bcd_set {name} {value}"))?;
        self.set_bcd(name, value);
        Ok(())
    }

    fn bcd_delete(&self, name: &str) -> Result<()> {
        self.write_op(format!("bcd_delete {name}"))?;
        self.w().bcd.remove(&name.to_ascii_lowercase());
        Ok(())
    }

    fn power_active_scheme(&self) -> Result<String> {
        self.read_op("power_active_scheme".into())?;
        Ok(self.active_scheme())
    }

    fn power_list_schemes(&self) -> Result<Vec<PowerSchemeInfo>> {
        self.read_op("power_list_schemes".into())?;
        Ok(self.w().schemes.clone())
    }

    fn power_duplicate_scheme(&self, source: &str, dest: &str) -> Result<()> {
        self.write_op(format!("power_duplicate {source} {dest}"))?;
        let mut w = self.w();
        let src = source.to_ascii_lowercase();
        let dest = dest.to_ascii_lowercase();
        if !w.templates.contains(&src) && !w.schemes.iter().any(|s| s.guid == src) {
            bail!("no power scheme {source}");
        }
        if w.schemes.iter().any(|s| s.guid == dest) {
            bail!("power scheme {dest} already exists");
        }
        let friendly_name = if src == ULTIMATE {
            Some(r"@%SystemRoot%\system32\powrprof.dll,-19,Ultimate Performance".to_string())
        } else {
            w.schemes.iter().find(|s| s.guid == src).and_then(|s| s.friendly_name.clone())
        };
        w.schemes.push(PowerSchemeInfo { guid: dest.clone(), friendly_name });
        let copied: Vec<_> = w
            .power_settings
            .iter()
            .filter(|((s, _, _), _)| *s == src)
            .map(|((_, a, b), v)| ((dest.clone(), a.clone(), b.clone()), *v))
            .collect();
        w.power_settings.extend(copied);
        Ok(())
    }

    fn power_set_active(&self, guid: &str) -> Result<()> {
        self.write_op(format!("power_set_active {guid}"))?;
        let mut w = self.w();
        let g = guid.to_ascii_lowercase();
        if !w.schemes.iter().any(|s| s.guid == g) {
            bail!("power scheme {guid} does not exist");
        }
        w.active_scheme = g;
        Ok(())
    }

    fn power_delete_scheme(&self, guid: &str) -> Result<()> {
        self.write_op(format!("power_delete {guid}"))?;
        let mut w = self.w();
        let g = guid.to_ascii_lowercase();
        if w.active_scheme == g {
            bail!("cannot delete the active power scheme");
        }
        w.schemes.retain(|s| s.guid != g);
        w.power_settings.retain(|(s, _, _), _| *s != g);
        Ok(())
    }

    fn power_get_setting(&self, scheme: &str, subgroup: &str, setting: &str) -> Result<Option<(u32, u32)>> {
        self.read_op(format!("power_get_setting {scheme} {subgroup} {setting}"))?;
        Ok(self.power_setting(scheme, subgroup, setting))
    }

    fn power_set_setting(&self, scheme: &str, subgroup: &str, setting: &str, ac: u32, dc: u32) -> Result<()> {
        self.write_op(format!("power_set_setting {scheme} {subgroup} {setting}"))?;
        let mut w = self.w();
        let k = key3(scheme, subgroup, setting);
        let v = w.power_settings.get_mut(&k).ok_or_else(|| anyhow!("no power setting {subgroup}/{setting}"))?;
        *v = (ac, dc);
        Ok(())
    }

    fn devices(&self, class: DeviceClass) -> Result<Vec<DeviceInfo>> {
        self.read_op("devices".into())?;
        Ok(self.w().devices.iter().filter(|(c, _)| *c == class).map(|(_, d)| d.clone()).collect())
    }

    fn run_command(&self, program: &str, args: &[String]) -> Result<CommandOutput> {
        check_command_allowed(program, args)?;
        let line = label(program, args);
        self.c().command_log.push(line.clone());
        let lower = format!("command {line}").to_ascii_lowercase();
        let is_check = self.w().toggles.iter().any(|t| t.program == program && t.check == args);
        if !is_check && self.c().fail_writes.iter().any(|p| lower.contains(p)) {
            return Ok(CommandOutput {
                success: false,
                code: Some(1),
                stdout: String::new(),
                stderr: format!("injected failure: {line}"),
            });
        }
        if !is_check {
            self.write_op(format!("command {line}"))?;
        }
        let mut w = self.w();
        let mut stdout = String::new();
        for t in w.toggles.iter_mut().filter(|t| t.program == program) {
            if t.check == args {
                stdout = if t.on { t.on_text.clone() } else { t.off_text.clone() };
            } else if t.apply == args {
                t.on = true;
            } else if t.revert == args {
                t.on = false;
            }
        }
        Ok(CommandOutput { success: true, code: Some(0), stdout, stderr: String::new() })
    }

    fn appx_installed(&self, package: &str) -> Result<bool> {
        check_appx_package(package)?;
        self.read_op(format!("appx_installed {package}"))?;
        Ok(self.w().appx.contains(&package.to_ascii_lowercase()))
    }

    fn appx_remove(&self, package: &str) -> Result<()> {
        check_appx_package(package)?;
        self.write_op(format!("appx_remove {package}"))?;
        self.w().appx.remove(&package.to_ascii_lowercase());
        Ok(())
    }
}
