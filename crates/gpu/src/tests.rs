//! Unit tests. All of them use the fake backend and temp guard paths; none
//! touch real hardware or the real data directory.

use std::path::PathBuf;

use crate::backend::{DeviceInfo, DriverCaps, PowerCaps, RawState, WritePlan};
use crate::caps::{mw_to_pct, pct_to_mw, plan_apply, plan_reset, power_pct_range, EffectiveLimits};
use crate::fake::FakeBackend;
use crate::guard::{self, GuardEntry, GuardFile, GuardRead};
use crate::{GpuManager, GpuSettings, Range, Vendor};

const POWER: PowerCaps = PowerCaps { min_mw: 100_000, max_mw: 370_000, default_mw: 320_000 };

fn oc_caps() -> DriverCaps {
    DriverCaps {
        core_offset_mhz: Some(Range { min: -1000, max: 1000 }),
        mem_offset_mhz: Some(Range { min: -2000, max: 6000 }),
        power: Some(POWER),
        notes: vec![],
    }
}

fn nvidia() -> DeviceInfo {
    DeviceInfo { vendor: Vendor::Nvidia, name: "Fake RTX".into(), driver_version: Some("1.0".into()), caps: oc_caps() }
}

fn intel() -> DeviceInfo {
    DeviceInfo {
        vendor: Vendor::Intel,
        name: "Fake Arc".into(),
        driver_version: None,
        caps: DriverCaps { notes: vec!["no OC API".into()], ..Default::default() },
    }
}

fn settings(core: i32, mem: i32, pct: Option<u32>) -> GpuSettings {
    GpuSettings { core_offset_mhz: core, mem_offset_mhz: mem, power_limit_pct: pct }
}

struct Env {
    _dir: tempfile::TempDir,
    path: PathBuf,
    fake: FakeBackend,
}

fn env(devices: Vec<DeviceInfo>) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("gpu-guard.json");
    Env { _dir: dir, path, fake: FakeBackend::new(devices) }
}

/// Manager that believes it is pid 1000 and that only `alive` pids run.
fn manager(e: &Env, alive: &'static [u32]) -> GpuManager<FakeBackend> {
    GpuManager::new(e.path.clone(), e.fake.factory())
        .with_identity(1000, Some(42))
        .with_alive_probe(move |pid, _| alive.contains(&pid))
}

fn foreign_guard(pid: u32) -> GuardFile {
    let mut g = GuardFile::new(pid, Some(7));
    g.upsert(GuardEntry { index: 0, name: "Fake RTX".into(), settings: settings(100, 500, Some(110)) });
    g
}

// ---- limits -------------------------------------------------------------

#[test]
fn driver_range_is_intersected_with_hard_caps() {
    let lim = EffectiveLimits::from_caps(&oc_caps());
    assert_eq!(lim.core, Some(Range { min: -500, max: 250 }));
    assert_eq!(lim.mem, Some(Range { min: -1000, max: 1500 }));
    assert_eq!(lim.power_pct, Some(Range { min: 32, max: 115 }));
    assert!(lim.oc_supported());
    assert_eq!(lim.reason(), None);
}

#[test]
fn narrower_driver_range_wins() {
    let mut c = oc_caps();
    c.core_offset_mhz = Some(Range { min: -200, max: 150 });
    c.mem_offset_mhz = Some(Range { min: 0, max: 1000 });
    let lim = EffectiveLimits::from_caps(&c);
    assert_eq!(lim.core, Some(Range { min: -200, max: 150 }));
    assert_eq!(lim.mem, Some(Range { min: 0, max: 1000 }));
}

#[test]
fn ranges_without_stock_or_empty_are_unsupported() {
    let mut c = oc_caps();
    c.core_offset_mhz = Some(Range { min: 300, max: 900 }); // no overlap with cap
    c.mem_offset_mhz = Some(Range { min: 0, max: 0 });
    let lim = EffectiveLimits::from_caps(&c);
    assert_eq!(lim.core, None);
    assert_eq!(lim.mem, None);
    let reason = lim.reason().unwrap();
    assert!(reason.contains("Core offset"), "{reason}");
    assert!(reason.contains("Memory offset"), "{reason}");
    // Power is still adjustable, so OC as a whole is supported.
    assert!(lim.oc_supported());
    let l = lim.to_oc_limits();
    assert_eq!(l.core_offset_mhz, Range::ZERO);
    assert_eq!(l.mem_offset_mhz, Range::ZERO);
}

#[test]
fn power_percent_math() {
    assert_eq!(power_pct_range(&POWER), Some(Range { min: 32, max: 115 }));
    assert_eq!(pct_to_mw(&POWER, 100), 320_000);
    assert_eq!(pct_to_mw(&POWER, 110), 352_000);
    // Clamped to the driver range even if asked for more.
    assert_eq!(pct_to_mw(&POWER, 200), 370_000);
    assert_eq!(pct_to_mw(&POWER, 1), 100_000);
    assert_eq!(mw_to_pct(&POWER, 352_000), Some(110));
    assert_eq!(mw_to_pct(&POWER, 321_000), Some(100));
    // Fixed power limit → not adjustable.
    let fixed = PowerCaps { min_mw: 320_000, max_mw: 320_000, default_mw: 320_000 };
    assert_eq!(power_pct_range(&fixed), None);
    let broken = PowerCaps { min_mw: 1, max_mw: 2, default_mw: 0 };
    assert_eq!(power_pct_range(&broken), None);
}

// ---- validation ---------------------------------------------------------

#[test]
fn apply_plan_accepts_edges_and_rejects_out_of_range() {
    let c = oc_caps();
    let p = plan_apply(&c, &settings(250, -1000, Some(115))).unwrap();
    assert_eq!(p, WritePlan { core_offset_mhz: Some(250), mem_offset_mhz: Some(-1000), power_limit_mw: Some(368_000) });
    let p = plan_apply(&c, &settings(-500, 1500, None)).unwrap();
    assert_eq!(p.power_limit_mw, None);

    for bad in [settings(251, 0, None), settings(-501, 0, None), settings(0, 1501, None), settings(0, -1001, None)] {
        let e = plan_apply(&c, &bad).unwrap_err().to_string();
        assert!(e.contains("outside the allowed range"), "{e}");
    }
    for pct in [31, 116, u32::MAX] {
        assert!(plan_apply(&c, &settings(0, 0, Some(pct))).is_err(), "{pct}% accepted");
    }
}

#[test]
fn unsupported_domains_only_accept_stock() {
    let c = DriverCaps { power: Some(POWER), ..Default::default() };
    let p = plan_apply(&c, &settings(0, 0, Some(105))).unwrap();
    assert_eq!(p, WritePlan { core_offset_mhz: None, mem_offset_mhz: None, power_limit_mw: Some(336_000) });
    assert!(plan_apply(&c, &settings(50, 0, None)).is_err());
    assert!(plan_apply(&c, &settings(0, -50, None)).is_err());

    let c = DriverCaps { core_offset_mhz: Some(Range { min: -100, max: 100 }), ..Default::default() };
    let e = plan_apply(&c, &settings(0, 0, Some(100))).unwrap_err().to_string();
    assert!(e.contains("power limit"), "{e}");
}

#[test]
fn nothing_supported_is_an_error() {
    let c = DriverCaps { notes: vec!["because reasons".into()], ..Default::default() };
    let e = plan_apply(&c, &settings(0, 0, None)).unwrap_err().to_string();
    assert!(e.contains("because reasons"), "{e}");
}

#[test]
fn reset_plan_restores_stock() {
    assert_eq!(
        plan_reset(&oc_caps()),
        WritePlan { core_offset_mhz: Some(0), mem_offset_mhz: Some(0), power_limit_mw: Some(320_000) }
    );
    assert_eq!(plan_reset(&DriverCaps::default()), WritePlan::default());
}

// ---- manager: list / current --------------------------------------------

#[test]
fn list_reports_limits_and_reasons() {
    let e = env(vec![nvidia(), intel()]);
    let mut m = manager(&e, &[]);
    let l = m.list();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].index, 0);
    assert!(l[0].oc_supported);
    let lim = l[0].limits.as_ref().unwrap();
    assert_eq!(lim.core_offset_mhz, Range { min: -500, max: 250 });
    assert_eq!(lim.power_limit_pct, Some(Range { min: 32, max: 115 }));
    assert!(!l[1].oc_supported);
    assert_eq!(l[1].limits, None);
    assert_eq!(l[1].unsupported_reason.as_deref(), Some("no OC API"));
    assert_eq!(m.limits(1).unwrap(), None);
    assert!(m.telemetry(5).is_err());
    assert!(m.current(5).is_err());
    assert!(m.apply(5, &GpuSettings::default()).is_err());
}

#[test]
fn current_converts_power_to_percent() {
    let e = env(vec![nvidia(), intel()]);
    e.fake.lock().state[0] = RawState { core_offset_mhz: Some(75), mem_offset_mhz: None, power_limit_mw: Some(288_000) };
    let mut m = manager(&e, &[]);
    assert_eq!(m.current(0).unwrap(), settings(75, 0, Some(90)));
    assert_eq!(m.current(1).unwrap(), settings(0, 0, None));
}

// ---- manager: apply / reset + guard -------------------------------------

#[test]
fn apply_writes_guard_then_applies() {
    let e = env(vec![nvidia()]);
    let mut m = manager(&e, &[]);
    m.apply(0, &settings(100, 500, Some(110))).unwrap();
    let GuardRead::Ok(g) = guard::read(&e.path) else { panic!("guard missing") };
    assert_eq!(g.pid, 1000);
    assert_eq!(g.process_start, Some(42));
    assert!(g.timestamp > 0);
    assert_eq!(g.gpus, vec![GuardEntry { index: 0, name: "Fake RTX".into(), settings: settings(100, 500, Some(110)) }]);
    let w = e.fake.lock().writes.clone();
    assert_eq!(w, vec![(0, WritePlan { core_offset_mhz: Some(100), mem_offset_mhz: Some(500), power_limit_mw: Some(352_000) })]);
    assert_eq!(m.current(0).unwrap(), settings(100, 500, Some(110)));
}

#[test]
fn guard_survives_a_failed_write() {
    let e = env(vec![nvidia()]);
    e.fake.lock().fail_writes = true;
    let mut m = manager(&e, &[]);
    assert!(m.apply(0, &settings(50, 0, None)).is_err());
    assert!(matches!(guard::read(&e.path), GuardRead::Ok(_)), "guard must exist before the write is attempted");
}

#[test]
fn invalid_apply_writes_nothing() {
    let e = env(vec![nvidia(), intel()]);
    let mut m = manager(&e, &[]);
    assert!(m.apply(0, &settings(300, 0, None)).is_err());
    assert!(m.apply(1, &settings(0, 0, None)).is_err());
    assert!(matches!(guard::read(&e.path), GuardRead::Missing));
    assert!(e.fake.lock().writes.is_empty());
}

#[test]
fn reset_restores_stock_and_deletes_guard() {
    let e = env(vec![nvidia(), nvidia()]);
    let mut m = manager(&e, &[]);
    m.apply(0, &settings(100, 0, None)).unwrap();
    m.apply(1, &settings(0, 200, Some(105))).unwrap();
    let GuardRead::Ok(g) = guard::read(&e.path) else { panic!() };
    assert_eq!(g.gpus.len(), 2);

    m.reset(0).unwrap();
    let GuardRead::Ok(g) = guard::read(&e.path) else { panic!("guard for GPU 1 must remain") };
    assert_eq!(g.gpus.iter().map(|x| x.index).collect::<Vec<_>>(), vec![1]);
    m.reset(1).unwrap();
    assert!(matches!(guard::read(&e.path), GuardRead::Missing));

    let stock = WritePlan { core_offset_mhz: Some(0), mem_offset_mhz: Some(0), power_limit_mw: Some(320_000) };
    let w = e.fake.lock().writes.clone();
    assert_eq!(&w[2..], &[(0, stock), (1, stock)]);
}

#[test]
fn apply_replaces_a_foreign_guard() {
    let e = env(vec![nvidia()]);
    guard::write(&e.path, &foreign_guard(55)).unwrap();
    let mut m = manager(&e, &[]);
    m.apply(0, &settings(10, 0, None)).unwrap();
    let GuardRead::Ok(g) = guard::read(&e.path) else { panic!() };
    assert_eq!(g.pid, 1000);
    assert_eq!(g.gpus.len(), 1);
}

#[test]
fn clear_deletes_guard() {
    let e = env(vec![nvidia()]);
    let mut m = manager(&e, &[]);
    m.apply(0, &settings(10, 0, None)).unwrap();
    m.crash_guard_clear();
    assert!(matches!(guard::read(&e.path), GuardRead::Missing));
    m.crash_guard_clear(); // idempotent
}

// ---- crash guard check --------------------------------------------------

#[test]
fn no_guard_means_no_reset_and_no_driver_load() {
    let e = env(vec![nvidia()]);
    let mut m = manager(&e, &[]);
    assert!(!m.crash_guard_check().unwrap());
    let s = e.fake.lock();
    assert_eq!(s.created, 0, "backend must not be created when there is no guard");
    assert!(s.writes.is_empty());
}

#[test]
fn dead_owner_resets_every_capable_gpu() {
    let e = env(vec![nvidia(), intel(), nvidia()]);
    guard::write(&e.path, &foreign_guard(55)).unwrap();
    let mut m = manager(&e, &[]);
    assert!(m.crash_guard_check().unwrap());
    assert!(matches!(guard::read(&e.path), GuardRead::Missing));
    let w = e.fake.lock().writes.clone();
    let stock = WritePlan { core_offset_mhz: Some(0), mem_offset_mhz: Some(0), power_limit_mw: Some(320_000) };
    assert_eq!(w, vec![(0, stock), (2, stock)]);
    // Second check: nothing left to do.
    assert!(!m.crash_guard_check().unwrap());
}

#[test]
fn live_owner_is_left_alone() {
    let e = env(vec![nvidia()]);
    guard::write(&e.path, &foreign_guard(55)).unwrap();
    let mut m = manager(&e, &[55]);
    assert!(!m.crash_guard_check().unwrap());
    assert!(matches!(guard::read(&e.path), GuardRead::Ok(_)));
    assert!(e.fake.lock().writes.is_empty());
}

#[test]
fn own_guard_is_not_a_crash() {
    let e = env(vec![nvidia()]);
    let mut m = manager(&e, &[]);
    m.apply(0, &settings(10, 0, None)).unwrap();
    assert!(!m.crash_guard_check().unwrap());
    assert_eq!(e.fake.lock().writes.len(), 1);
}

#[test]
fn reused_pid_with_other_start_time_counts_as_dead() {
    let e = env(vec![nvidia()]);
    // Same pid as us but a different process start time: a previous
    // instance whose pid got reused by this one.
    let mut g = foreign_guard(1000);
    g.process_start = Some(999);
    guard::write(&e.path, &g).unwrap();
    let mut m = manager(&e, &[]);
    assert!(m.crash_guard_check().unwrap());
}

#[test]
fn corrupt_guard_resets() {
    let e = env(vec![nvidia()]);
    std::fs::create_dir_all(e.path.parent().unwrap()).unwrap();
    std::fs::write(&e.path, b"{not json").unwrap();
    let mut m = manager(&e, &[]);
    assert!(m.crash_guard_check().unwrap());
    assert!(matches!(guard::read(&e.path), GuardRead::Missing));
    assert_eq!(e.fake.lock().writes.len(), 1);
}

#[test]
fn failed_reset_keeps_guard_for_next_start() {
    let e = env(vec![nvidia()]);
    guard::write(&e.path, &foreign_guard(55)).unwrap();
    e.fake.lock().fail_writes = true;
    let mut m = manager(&e, &[]);
    assert!(m.crash_guard_check().is_err());
    assert!(matches!(guard::read(&e.path), GuardRead::Ok(_)));
}

#[test]
fn guard_json_shape() {
    let g = foreign_guard(55);
    let v: serde_json::Value = serde_json::to_value(&g).unwrap();
    assert_eq!(v["pid"], 55);
    assert_eq!(v["version"], 1);
    assert!(v["timestamp"].as_u64().unwrap() > 0);
    assert_eq!(v["gpus"][0]["settings"]["core_offset_mhz"], 100);
    assert_eq!(v["gpus"][0]["settings"]["power_limit_pct"], 110);
    let back: GuardFile = serde_json::from_value(v).unwrap();
    assert_eq!(back, g);
}

#[test]
fn release_recreates_backend() {
    let e = env(vec![nvidia()]);
    let mut m = manager(&e, &[]);
    assert_eq!(m.list().len(), 1);
    m.release();
    assert_eq!(m.list().len(), 1);
    assert_eq!(e.fake.lock().created, 2);
}

// ---- real process probe (read-only) -------------------------------------

#[cfg(windows)]
#[test]
fn process_probe_sees_itself() {
    let pid = std::process::id();
    let start = crate::process::current_start_time();
    assert!(start.is_some());
    assert!(crate::process::is_alive(pid, start));
    assert!(crate::process::is_alive(pid, None));
    assert!(!crate::process::is_alive(pid, start.map(|s| s + 1)));
    assert!(!crate::process::is_alive(0, None));
}
