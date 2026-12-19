//! Engine tests. Everything here runs against `FakeSystem` and temp dirs only.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::json;

use crate::fake::{FakeSystem, FakeToggle, BALANCED, HIGH, ULTIMATE};
use crate::journal::{JournalData, Prior};
use crate::model::*;
use crate::system::{RegData, POWER_ALIASES};
use crate::Engine;

const KEY: &str = r"HKLM\SOFTWARE\LeantuneTest";

fn tweak(id: &str, actions: Vec<Action>) -> Tweak {
    Tweak {
        id: id.into(),
        name: format!("Tweak {id}"),
        category: Category::System,
        description: "test".into(),
        risk: Risk::Safe,
        evidence: Evidence::Plausible,
        recommended: false,
        max_preset: false,
        requires_reboot: false,
        sources: vec![],
        notes: None,
        min_build: None,
        max_build: None,
        blocked_by_service: None,
        manual_steps: None,
        conflicts: vec![],
        actions,
    }
}

fn reg(path: &str, name: &str, t: RegType, value: serde_json::Value) -> Action {
    Action::Registry { path: path.into(), name: name.into(), value_type: t, value }
}

fn dword(path: &str, name: &str, v: u32) -> Action {
    reg(path, name, RegType::Dword, json!(v))
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn args(v: &[&str]) -> Vec<String> {
    ids(v)
}

struct Harness {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

impl Harness {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        Harness { _dir: dir, path }
    }

    fn engine(&self, sys: FakeSystem, tweaks: Vec<Tweak>) -> Engine<FakeSystem> {
        Engine::new(sys, Catalog { guides: vec![], tweaks }, self.path.clone()).unwrap()
    }

    fn journal(&self) -> JournalData {
        serde_json::from_slice(&std::fs::read(&self.path).unwrap()).unwrap()
    }
}

/// apply → Applied → revert → exact original world, journal empty.
fn round_trip(sys: FakeSystem, t: Tweak) -> Engine<FakeSystem> {
    let h = Harness::new();
    let before = sys.world();
    let id = t.id.clone();
    let mut e = h.engine(sys, vec![t]);
    assert_eq!(e.status(&id), TweakStatus::NotApplied, "status before apply");
    let plan = e.plan(&ids(&[&id])).unwrap();
    assert!(!plan.is_empty(), "plan should list changes");
    let r = e.apply(&ids(&[&id]));
    assert_eq!(r.succeeded, vec![id.clone()], "{r:?}");
    assert!(r.failed.is_empty());
    assert_eq!(e.status(&id), TweakStatus::Applied);
    assert_ne!(e.system().world(), before, "apply changed nothing");
    assert_eq!(e.history().len(), 1);
    assert!(e.plan(&ids(&[&id])).unwrap().is_empty(), "applied tweak should plan nothing");
    let r = e.revert(&ids(&[&id]));
    assert_eq!(r.succeeded, vec![id.clone()], "{r:?}");
    assert_eq!(e.system().world(), before, "revert must restore the exact prior state");
    assert_eq!(e.status(&id), TweakStatus::NotApplied);
    assert!(e.history().is_empty());
    assert!(h.journal().entries.is_empty());
    e
}

// ---------------------------------------------------------------- registry

#[test]
fn registry_value_missing_key_round_trip() {
    let sys = FakeSystem::new();
    sys.add_key(r"HKLM\SOFTWARE");
    // Key does not exist: revert must remove the value and the created keys.
    let t = tweak("t.reg", vec![dword(&format!(r"{KEY}\Deep\Er"), "Val", 1)]);
    let e = round_trip(sys, t);
    assert!(!e.system().has_key(KEY));
    assert!(e.system().has_key(r"HKLM\SOFTWARE"));
}

#[test]
fn registry_value_existing_round_trip_all_types() {
    let cases = vec![
        (RegType::Dword, json!(0), RegData::Dword(5)),
        (RegType::Qword, json!(1u64 << 40), RegData::Qword(3)),
        (RegType::String, json!("new"), RegData::String("old".into())),
        (RegType::ExpandString, json!("%SystemRoot%\\x"), RegData::ExpandString("%TEMP%".into())),
        (RegType::MultiString, json!(["a", "b"]), RegData::MultiString(vec!["z".into()])),
        (RegType::Binary, json!("00ff10"), RegData::Binary(vec![1, 2])),
    ];
    for (t, v, old) in cases {
        let sys = FakeSystem::new();
        sys.set_reg(KEY, "Val", old.clone());
        // An unrelated value in the same key must survive.
        sys.set_reg(KEY, "Other", RegData::Dword(9));
        let target = RegData::from_action(t, &v).unwrap();
        let h = Harness::new();
        let mut e = h.engine(sys, vec![tweak("t.reg", vec![reg(KEY, "Val", t, v)])]);
        assert!(e.apply(&ids(&["t.reg"])).failed.is_empty());
        assert_eq!(e.system().reg(KEY, "Val"), Some(target));
        e.revert(&ids(&["t.reg"]));
        assert_eq!(e.system().reg(KEY, "Val"), Some(old));
        assert_eq!(e.system().reg(KEY, "Other"), Some(RegData::Dword(9)));
    }
}

#[test]
fn registry_value_type_change_restores_original_type() {
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "Val", RegData::String("1".into()));
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![dword(KEY, "Val", 1)])]);
    assert_eq!(e.status("t"), TweakStatus::NotApplied, "string \"1\" is not dword 1");
    e.apply(&ids(&["t"]));
    assert_eq!(e.system().reg(KEY, "Val"), Some(RegData::Dword(1)));
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().reg(KEY, "Val"), Some(RegData::String("1".into())));
}

#[test]
fn missing_value_restore_keeps_key_with_other_content() {
    let sys = FakeSystem::new();
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![dword(&format!(r"{KEY}\Sub"), "Val", 1)])]);
    e.apply(&ids(&["t"]));
    // Something else writes into the key Leantune created.
    e.system().set_reg(KEY, "Foreign", RegData::Dword(1));
    e.revert(&ids(&["t"]));
    assert!(!e.system().has_key(&format!(r"{KEY}\Sub")), "created empty subkey removed");
    assert!(e.system().has_key(KEY), "non-empty key kept");
    assert_eq!(e.system().reg(KEY, "Foreign"), Some(RegData::Dword(1)));
}

#[test]
fn registry_default_value() {
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "", RegData::String("old".into()));
    let t = tweak("t", vec![reg(KEY, "", RegType::String, json!("new"))]);
    round_trip(sys, t);
}

#[test]
fn registry_delete_value_round_trip() {
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "Val", RegData::Qword(77));
    let t = tweak("t", vec![Action::RegistryDelete { path: KEY.into(), name: Some("Val".into()) }]);
    let e = round_trip(sys, t);
    assert_eq!(e.system().reg(KEY, "Val"), Some(RegData::Qword(77)));
}

#[test]
fn registry_delete_key_round_trip() {
    let sys = FakeSystem::new();
    let k = format!(r"{KEY}\Gone");
    sys.set_reg(&k, "A", RegData::Dword(1));
    sys.set_reg(&k, "", RegData::String("default".into()));
    sys.set_reg(&format!(r"{k}\Child\Grand"), "B", RegData::Binary(vec![9, 9]));
    sys.add_key(&format!(r"{k}\EmptyChild"));
    let t = tweak("t", vec![Action::RegistryDelete { path: k.clone(), name: None }]);
    let e = round_trip(sys, t);
    assert!(e.system().has_key(&format!(r"{k}\EmptyChild")));
}

#[test]
fn registry_delete_of_missing_is_already_applied() {
    let sys = FakeSystem::new();
    let h = Harness::new();
    let mut e = h.engine(
        sys,
        vec![
            tweak("v", vec![Action::RegistryDelete { path: KEY.into(), name: Some("Nope".into()) }]),
            tweak("k", vec![Action::RegistryDelete { path: format!(r"{KEY}\Nope"), name: None }]),
        ],
    );
    assert_eq!(e.status("v"), TweakStatus::Applied);
    assert_eq!(e.status("k"), TweakStatus::Applied);
    let r = e.apply(&ids(&["v", "k"]));
    assert_eq!(r.skipped, ids(&["v", "k"]));
    assert!(e.system().writes().is_empty());
    assert!(e.history().is_empty());
}

#[test]
fn refuses_top_level_key_delete() {
    let h = Harness::new();
    let mut e = h.engine(
        FakeSystem::new(),
        vec![tweak("t", vec![Action::RegistryDelete { path: r"HKLM\SOFTWARE".into(), name: None }])],
    );
    e.system().add_key(r"HKLM\SOFTWARE\X");
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.failed.len(), 1);
    assert!(e.system().has_key(r"HKLM\SOFTWARE\X"));
}

// ---------------------------------------------------------------- services, tasks, bcd

#[test]
fn service_round_trip() {
    let sys = FakeSystem::new();
    sys.set_service("SysMain", ServiceStart::Automatic);
    let t = tweak("t", vec![Action::Service { name: "SysMain".into(), start: ServiceStart::Disabled }]);
    let e = round_trip(sys, t);
    assert_eq!(e.system().service("SysMain"), Some(ServiceStart::Automatic));
}

#[test]
fn missing_service_is_unsupported() {
    let h = Harness::new();
    let mut e = h.engine(
        FakeSystem::new(),
        vec![tweak("t", vec![Action::Service { name: "NoSuch".into(), start: ServiceStart::Disabled }])],
    );
    assert_eq!(e.status("t"), TweakStatus::Unsupported);
    assert_eq!(e.apply(&ids(&["t"])).skipped, ids(&["t"]));
}

/// A tweak Windows guards (UCPD) is skipped, not failed, while the guard is
/// on, and works normally once the guard is disabled or absent.
#[test]
fn tweak_blocked_by_a_running_service_is_unsupported() {
    let h = Harness::new();
    let sys = FakeSystem::new();
    sys.set_service("UCPD", ServiceStart::System);
    let mut t = tweak("t", vec![dword(KEY, "V", 0)]);
    t.blocked_by_service = Some("UCPD".into());
    let mut e = h.engine(sys, vec![t]);
    assert_eq!(e.status("t"), TweakStatus::Unsupported);
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.skipped, ids(&["t"]));
    assert!(r.failed.is_empty());
    assert_eq!(e.system().reg(KEY, "V"), None);
    assert!(e.plan(&ids(&["t"])).unwrap().is_empty());

    e.system().set_service("UCPD", ServiceStart::Disabled);
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
    assert_eq!(e.apply(&ids(&["t"])).succeeded, ids(&["t"]));
    assert_eq!(e.system().reg(KEY, "V"), Some(RegData::Dword(0)));
}

#[test]
fn tweak_blocked_by_a_missing_service_applies() {
    let h = Harness::new();
    let mut t = tweak("t", vec![dword(KEY, "V", 0)]);
    t.blocked_by_service = Some("UCPD".into());
    let mut e = h.engine(FakeSystem::new(), vec![t]);
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
    assert_eq!(e.apply(&ids(&["t"])).succeeded, ids(&["t"]));
}

#[test]
fn missing_parts_are_ignored_when_others_exist() {
    let sys = FakeSystem::new();
    sys.set_service("A", ServiceStart::Manual);
    let t = tweak(
        "t",
        vec![
            Action::Service { name: "A".into(), start: ServiceStart::Disabled },
            Action::Service { name: "NotInstalled".into(), start: ServiceStart::Disabled },
        ],
    );
    round_trip(sys, t);
}

#[test]
fn scheduled_task_round_trip() {
    let sys = FakeSystem::new();
    let p = r"\Microsoft\Windows\Application Experience\ProgramDataUpdater";
    sys.set_task(p, true);
    let t = tweak("t", vec![Action::ScheduledTask { path: p.into(), enabled: false }]);
    let e = round_trip(sys, t);
    assert_eq!(e.system().task(p), Some(true));
}

#[test]
fn bcdedit_round_trips() {
    // Element not set before → /deletevalue on revert.
    let t = tweak("t", vec![Action::Bcdedit { name: "disabledynamictick".into(), value: Some("yes".into()) }]);
    let e = round_trip(FakeSystem::new(), t);
    assert_eq!(e.system().bcd("disabledynamictick"), None);

    // Element set before → original value back.
    let sys = FakeSystem::new();
    sys.set_bcd("useplatformclock", "Yes");
    let t = tweak("t", vec![Action::Bcdedit { name: "useplatformclock".into(), value: None }]);
    let e = round_trip(sys, t);
    assert_eq!(e.system().bcd("useplatformclock").as_deref(), Some("Yes"));

    // Display form "Yes" counts as target "yes" / "on".
    let sys = FakeSystem::new();
    sys.set_bcd("disabledynamictick", "Yes");
    let h = Harness::new();
    let e = h.engine(
        sys,
        vec![tweak("t", vec![Action::Bcdedit { name: "disabledynamictick".into(), value: Some("on".into()) }])],
    );
    assert_eq!(e.status("t"), TweakStatus::Applied);
}

// ---------------------------------------------------------------- power

#[test]
fn power_alias_guids_verified() {
    let u = POWER_ALIASES.iter().find(|a| a.alias == "ultimate").unwrap();
    let h = POWER_ALIASES.iter().find(|a| a.alias == "high").unwrap();
    assert_eq!(u.builtin, "e9a42b02-d5df-448d-aa00-03f14749eb61");
    assert_eq!(h.builtin, "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");
    for a in POWER_ALIASES {
        assert!(crate::system::is_guid(a.leantune_copy));
    }
}

#[test]
fn power_scheme_ultimate_duplicates_and_cleans_up() {
    let sys = FakeSystem::new();
    sys.set_power_setting(ULTIMATE, "sub_processor", "cpmincores", 100, 100);
    let t = tweak("t", vec![Action::PowerScheme { scheme: "ultimate".into() }]);
    let h = Harness::new();
    let before = sys.world();
    let mut e = h.engine(sys, vec![t]);
    let plan = e.plan(&ids(&["t"])).unwrap();
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].current.as_deref(), Some(BALANCED));
    e.apply(&ids(&["t"]));
    let copy = POWER_ALIASES[0].leantune_copy;
    assert_eq!(e.system().active_scheme(), copy);
    assert!(e.system().has_scheme(copy));
    assert_eq!(e.status("t"), TweakStatus::Applied);
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().active_scheme(), BALANCED);
    assert!(!e.system().has_scheme(copy), "duplicated plan deleted on revert");
    assert_eq!(e.system().world(), before);
}

#[test]
fn power_scheme_existing_copy_by_friendly_name() {
    // Like the target PC: an Ultimate copy with a random GUID is active.
    let sys = FakeSystem::new();
    let g = "d3017211-8a11-4871-b857-cefb33b0ce34";
    sys.add_scheme(g, Some(r"@%SystemRoot%\system32\powrprof.dll,-19,Ultimate Performance"));
    sys.set_active_scheme(g);
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![Action::PowerScheme { scheme: "ultimate".into() }])]);
    assert_eq!(e.status("t"), TweakStatus::Applied);
    // When not active, it reuses that copy rather than creating another.
    e.system().set_active_scheme(BALANCED);
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
    e.apply(&ids(&["t"]));
    assert_eq!(e.system().active_scheme(), g);
    assert_eq!(e.system().world().schemes.len(), 3);
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().active_scheme(), BALANCED);
    assert!(e.system().has_scheme(g), "a pre-existing plan is never deleted");
}

#[test]
fn power_scheme_high_and_guid() {
    let t = tweak("t", vec![Action::PowerScheme { scheme: "high".into() }]);
    let e = round_trip(FakeSystem::new(), t);
    assert!(!e.system().writes().iter().any(|w| w.contains("power_duplicate")));

    let t = tweak("g", vec![Action::PowerScheme { scheme: HIGH.to_uppercase() }]);
    round_trip(FakeSystem::new(), t);

    let h = Harness::new();
    let e = h.engine(
        FakeSystem::new(),
        vec![tweak("x", vec![Action::PowerScheme { scheme: "11111111-2222-3333-4444-555555555555".into() }])],
    );
    assert_eq!(e.status("x"), TweakStatus::Unsupported);
}

#[test]
fn powercfg_setting_round_trip() {
    let sys = FakeSystem::new();
    sys.set_power_setting(BALANCED, "SUB_PROCESSOR", "CPMINCORES", 10, 5);
    let t = tweak(
        "t",
        vec![Action::PowercfgSetting {
            subgroup: "SUB_PROCESSOR".into(),
            setting: "CPMINCORES".into(),
            ac: 100,
            dc: Some(100),
        }],
    );
    let e = round_trip(sys, t);
    assert_eq!(e.system().power_setting(BALANCED, "SUB_PROCESSOR", "CPMINCORES"), Some((10, 5)));
}

#[test]
fn powercfg_setting_without_dc_leaves_dc() {
    let sys = FakeSystem::new();
    sys.set_power_setting(BALANCED, "sub", "set", 1, 7);
    let h = Harness::new();
    let mut e = h.engine(
        sys,
        vec![tweak("t", vec![Action::PowercfgSetting { subgroup: "sub".into(), setting: "set".into(), ac: 0, dc: None }])],
    );
    e.apply(&ids(&["t"]));
    assert_eq!(e.system().power_setting(BALANCED, "sub", "set"), Some((0, 7)));
    assert_eq!(e.status("t"), TweakStatus::Applied);
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().power_setting(BALANCED, "sub", "set"), Some((1, 7)));
}

#[test]
fn power_scheme_then_setting_in_one_tweak() {
    // The setting must be backed up from (and restored to) the plan that
    // was active when it was changed: the new one.
    let sys = FakeSystem::new();
    sys.set_power_setting(BALANCED, "sub", "set", 1, 1);
    sys.set_power_setting(HIGH, "sub", "set", 2, 2);
    let t = tweak(
        "t",
        vec![
            Action::PowerScheme { scheme: "high".into() },
            Action::PowercfgSetting { subgroup: "sub".into(), setting: "set".into(), ac: 9, dc: Some(9) },
        ],
    );
    let h = Harness::new();
    let before = sys.world();
    let mut e = h.engine(sys, vec![t]);
    e.apply(&ids(&["t"]));
    assert_eq!(e.system().power_setting(HIGH, "sub", "set"), Some((9, 9)));
    assert_eq!(e.system().power_setting(BALANCED, "sub", "set"), Some((1, 1)));
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().world(), before);
}

// ---------------------------------------------------------------- devices

#[test]
fn device_registry_round_trip_both_keys() {
    let sys = FakeSystem::new();
    sys.add_device(DeviceClass::Display, r"PCI\VEN_10DE&DEV_2206\4&1&0&0008", Some(r"{4d36e968-e325-11ce-bfc1-08002be10318}\0000"));
    sys.add_device(DeviceClass::Display, r"PCI\VEN_1002&DEV_1234\4&2&0&0010", None);
    sys.add_device(DeviceClass::Net, r"PCI\VEN_8086&DEV_15F3\1", Some(r"{4d36e972-e325-11ce-bfc1-08002be10318}\0001"));
    let gpu0 = r"HKLM\SYSTEM\CurrentControlSet\Enum\PCI\VEN_10DE&DEV_2206\4&1&0&0008\Device Parameters";
    sys.add_key(gpu0);
    let msi = tweak(
        "msi",
        vec![Action::DeviceRegistry {
            class: DeviceClass::Display,
            key: DeviceKey::DeviceParameters,
            subkey: r"Interrupt Management\MessageSignaledInterruptProperties".into(),
            name: "MSISupported".into(),
            value_type: RegType::Dword,
            value: json!(1),
        }],
    );
    let e = round_trip(sys, msi);
    assert!(e.system().has_key(gpu0), "pre-existing Device Parameters key kept");
    assert!(!e.system().has_key(&format!(r"{gpu0}\Interrupt Management")));

    let sys = FakeSystem::new();
    sys.add_device(DeviceClass::Net, r"PCI\VEN_8086&DEV_15F3\1", Some(r"{4d36e972-e325-11ce-bfc1-08002be10318}\0001"));
    sys.add_device(DeviceClass::Net, r"PCI\VEN_8086&DEV_15F3\2", None); // no driver key: skipped
    let drv = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}\0001";
    sys.set_reg(drv, "*InterruptModeration", RegData::String("1".into()));
    let t = tweak(
        "nic",
        vec![Action::DeviceRegistry {
            class: DeviceClass::Net,
            key: DeviceKey::Driver,
            subkey: String::new(),
            name: "*InterruptModeration".into(),
            value_type: RegType::String,
            value: json!("0"),
        }],
    );
    let e = round_trip(sys, t);
    assert_eq!(e.system().reg(drv, "*InterruptModeration"), Some(RegData::String("1".into())));
}

#[test]
fn device_registry_tcpip_interface() {
    let sys = FakeSystem::new();
    sys.add_device(DeviceClass::Net, r"PCI\VEN_8086&DEV_15F3\1", Some(r"{4d36e972-e325-11ce-bfc1-08002be10318}\0001"));
    sys.add_device(DeviceClass::Net, r"PCI\VEN_8086&DEV_15F3\2", Some(r"{4d36e972-e325-11ce-bfc1-08002be10318}\0002"));
    let drv1 = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}\0001";
    sys.set_reg(drv1, "NetCfgInstanceId", RegData::String("{AAAA}".into()));
    // The second adapter has no NetCfgInstanceId: skipped.
    let iface = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{AAAA}";
    sys.add_key(iface);
    let t = tweak(
        "nagle",
        vec![Action::DeviceRegistry {
            class: DeviceClass::Net,
            key: DeviceKey::TcpipInterface,
            subkey: String::new(),
            name: "TcpAckFrequency".into(),
            value_type: RegType::Dword,
            value: json!(1),
        }],
    );
    let h = Harness::new();
    let mut e = h.engine(sys, vec![t]);
    assert_eq!(e.status("nagle"), TweakStatus::NotApplied);
    let r = e.apply(&ids(&["nagle"]));
    assert!(r.failed.is_empty(), "{r:?}");
    assert_eq!(e.system().reg(iface, "TcpAckFrequency"), Some(RegData::Dword(1)));
    assert_eq!(e.status("nagle"), TweakStatus::Applied);
    e.revert(&ids(&["nagle"]));
    assert_eq!(e.system().reg(iface, "TcpAckFrequency"), None);
}

#[test]
fn device_registry_partial_and_no_devices() {
    let sys = FakeSystem::new();
    sys.add_device(DeviceClass::Usb, r"PCI\A\1", None);
    sys.add_device(DeviceClass::Usb, r"PCI\B\1", None);
    let p1 = r"HKLM\SYSTEM\CurrentControlSet\Enum\PCI\A\1\Device Parameters";
    let p2 = r"HKLM\SYSTEM\CurrentControlSet\Enum\PCI\B\1\Device Parameters";
    sys.set_reg(p1, "X", RegData::Dword(1));
    let t = || {
        tweak(
            "t",
            vec![Action::DeviceRegistry {
                class: DeviceClass::Usb,
                key: DeviceKey::DeviceParameters,
                subkey: String::new(),
                name: "X".into(),
                value_type: RegType::Dword,
                value: json!(1),
            }],
        )
    };
    let h = Harness::new();
    let mut e = h.engine(sys, vec![t()]);
    assert_eq!(e.status("t"), TweakStatus::Partial);
    let plan = e.plan(&ids(&["t"])).unwrap();
    assert_eq!(plan.len(), 1, "only the device not at target: {plan:?}");
    assert!(plan[0].description.contains(r"PCI\B\1"));
    e.apply(&ids(&["t"]));
    assert_eq!(e.status("t"), TweakStatus::Applied);
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().reg(p1, "X"), Some(RegData::Dword(1)), "device already at target untouched");
    assert_eq!(e.system().reg(p2, "X"), None);

    let h = Harness::new();
    let e = h.engine(FakeSystem::new(), vec![t()]);
    assert_eq!(e.status("t"), TweakStatus::Unsupported);
}

// ---------------------------------------------------------------- commands, appx

fn netsh_toggle() -> FakeToggle {
    FakeToggle {
        program: "netsh".into(),
        apply: args(&["int", "tcp", "set", "global", "rss=enabled"]),
        revert: args(&["int", "tcp", "set", "global", "rss=disabled"]),
        check: args(&["int", "tcp", "show", "global"]),
        on_text: "Receive-Side Scaling State : enabled".into(),
        off_text: "Receive-Side Scaling State : disabled".into(),
        on: false,
    }
}

fn netsh_action(with_check: bool) -> Action {
    let t = netsh_toggle();
    Action::Command {
        program: t.program,
        apply: t.apply,
        revert: t.revert,
        check: with_check.then(|| CommandCheck { args: t.check, expect_contains: "State : enabled".into() }),
    }
}

#[test]
fn command_with_check_round_trip() {
    let sys = FakeSystem::new();
    sys.add_toggle(netsh_toggle());
    let e = round_trip(sys, tweak("t", vec![netsh_action(true)]));
    let log = e.system().command_log();
    assert!(log.iter().any(|l| l.ends_with("rss=enabled")));
    assert!(log.iter().any(|l| l.ends_with("rss=disabled")));
}

#[test]
fn command_without_check_uses_journal() {
    let sys = FakeSystem::new();
    sys.add_toggle(netsh_toggle());
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![netsh_action(false)])]);
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
    assert_eq!(e.apply(&ids(&["t"])).succeeded, ids(&["t"]));
    assert_eq!(e.status("t"), TweakStatus::Applied);
    assert_eq!(e.apply(&ids(&["t"])).skipped, ids(&["t"]), "second apply is a no-op");
    assert_eq!(e.system().command_log().len(), 1);
    e.revert(&ids(&["t"]));
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
    assert_eq!(e.system().toggle_on("netsh", &netsh_toggle().apply), Some(false));
}

#[test]
fn allowlist_rejected_at_runtime() {
    let bad = vec![
        tweak("prog", vec![Action::Command { program: "cmd".into(), apply: args(&["/c", "x"]), revert: args(&["/c", "y"]), check: None }]),
        tweak(
            "cmdlet",
            vec![Action::Command {
                program: "powershell".into(),
                apply: args(&["-NoProfile", "-Command", "Remove-Item C:\\x"]),
                revert: args(&["-NoProfile", "-Command", "Get-MMAgent"]),
                check: None,
            }],
        ),
        tweak(
            "inject",
            vec![Action::Command {
                program: "powershell".into(),
                apply: args(&["-NoProfile", "-Command", "Disable-MMAgent -MemoryCompression; Remove-Item x"]),
                revert: args(&["-NoProfile", "-Command", "Enable-MMAgent -MemoryCompression"]),
                check: None,
            }],
        ),
        tweak(
            "check",
            vec![Action::Command {
                program: "powershell".into(),
                apply: args(&["-NoProfile", "-Command", "Disable-MMAgent -MemoryCompression"]),
                revert: args(&["-NoProfile", "-Command", "Enable-MMAgent -MemoryCompression"]),
                check: Some(CommandCheck { args: args(&["-NoProfile", "-Command", "Get-Process"]), expect_contains: "x".into() }),
            }],
        ),
    ];
    let h = Harness::new();
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "Val", RegData::Dword(0));
    let mut all = bad.clone();
    // Allowed action first, so the rejection must also leave it untouched.
    for t in &mut all {
        t.actions.insert(0, dword(KEY, "Val", 1));
    }
    let mut e = h.engine(sys, all);
    let r = e.apply(&ids(&["prog", "cmdlet", "inject", "check"]));
    assert_eq!(r.failed.len(), 4, "{r:?}");
    assert!(r.failed.iter().all(|f| f.error.contains("allowlisted") || f.error.contains("forbidden")), "{r:?}");
    assert!(e.system().command_log().is_empty());
    assert!(e.system().writes().is_empty());
    assert_eq!(e.system().reg(KEY, "Val"), Some(RegData::Dword(0)));
    // The fake (like WindowsSystem) also refuses on its own.
    use crate::system::SystemOps;
    assert!(e.system().run_command("cmd", &args(&["/c", "x"])).is_err());
}

#[test]
fn appx_remove_is_irreversible() {
    let sys = FakeSystem::new();
    sys.add_appx("Microsoft.BingWeather");
    let h = Harness::new();
    let mut t = tweak("t", vec![Action::AppxRemove { package: "Microsoft.BingWeather".into() }]);
    t.category = Category::Debloat;
    let mut e = h.engine(sys, vec![t]);
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
    let plan = e.plan(&ids(&["t"])).unwrap();
    assert!(plan[0].description.contains("cannot be undone"));
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.succeeded, ids(&["t"]));
    assert!(!r.warnings.is_empty());
    assert_eq!(e.status("t"), TweakStatus::Applied);
    assert!(!e.history()[0].reversible);
    let r = e.revert(&ids(&["t"]));
    assert_eq!(r.succeeded, ids(&["t"]));
    assert!(r.warnings.iter().any(|w| w.contains("Microsoft Store")));
    assert!(e.history().is_empty());
}

// ---------------------------------------------------------------- engine behaviour

#[test]
fn skip_already_applied() {
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "Val", RegData::Dword(1));
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![dword(KEY, "Val", 1)]), tweak("u", vec![dword(KEY, "U", 2)])]);
    // Already at target without Leantune: skipped, not journaled.
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.skipped, ids(&["t"]));
    assert!(e.history().is_empty());
    assert!(e.system().writes().is_empty());
    // Applied by Leantune, then applied again: skipped, journal unchanged.
    e.apply(&ids(&["u"]));
    let j1 = h.journal();
    let writes = e.system().writes().len();
    let r = e.apply(&ids(&["u", "u"]));
    assert_eq!(r.skipped, ids(&["u"]), "duplicates collapse");
    assert_eq!(h.journal(), j1);
    assert_eq!(e.system().writes().len(), writes);
}

#[test]
fn manual_and_unsupported() {
    let mut manual = tweak("m", vec![]);
    manual.manual_steps = Some("Enter the BIOS".into());
    let mut old = tweak("old", vec![dword(KEY, "A", 1)]);
    old.max_build = Some(19045);
    let mut new = tweak("new", vec![dword(KEY, "B", 1)]);
    new.min_build = Some(26100);
    let h = Harness::new();
    let mut e = h.engine(FakeSystem::new(), vec![manual, old, new]);
    let s = e.status_all();
    assert_eq!(s["m"], TweakStatus::Manual);
    assert_eq!(s["old"], TweakStatus::Unsupported);
    assert_eq!(s["new"], TweakStatus::NotApplied);
    assert_eq!(e.status("nope"), TweakStatus::Unknown);
    let r = e.apply(&ids(&["m", "old", "new", "nope"]));
    assert_eq!(r.skipped, ids(&["m", "old"]));
    assert_eq!(r.succeeded, ids(&["new"]));
    assert_eq!(r.failed[0].id, "nope");
    assert!(e.plan(&ids(&["m", "old"])).unwrap().is_empty());
    assert!(e.plan(&ids(&["nope"])).is_err());
    e.system().set_os_build(19045);
    assert_eq!(e.status("old"), TweakStatus::NotApplied);
}

#[test]
fn partial_status_and_reapply_keeps_original_backup() {
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "A", RegData::Dword(0));
    sys.set_reg(KEY, "B", RegData::Dword(0));
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![dword(KEY, "A", 1), dword(KEY, "B", 1)])]);
    e.apply(&ids(&["t"]));
    // Something (e.g. Windows Update) resets B to another value.
    e.system().set_reg(KEY, "B", RegData::Dword(5));
    assert_eq!(e.status("t"), TweakStatus::Partial);
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.succeeded, ids(&["t"]));
    assert_eq!(e.status("t"), TweakStatus::Applied);
    e.revert(&ids(&["t"]));
    // Restored to the state before Leantune first touched it.
    assert_eq!(e.system().reg(KEY, "A"), Some(RegData::Dword(0)));
    assert_eq!(e.system().reg(KEY, "B"), Some(RegData::Dword(0)));
}

#[test]
fn rollback_on_mid_tweak_failure() {
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "A", RegData::Dword(0));
    sys.set_service("Svc", ServiceStart::Manual);
    sys.fail_writes(r"reg_set hklm\software\leantunetest\c");
    let before = sys.world();
    let t = tweak(
        "t",
        vec![
            dword(KEY, "A", 1),
            Action::Service { name: "Svc".into(), start: ServiceStart::Disabled },
            dword(KEY, "C", 1),
        ],
    );
    let h = Harness::new();
    let mut e = h.engine(sys, vec![t, tweak("ok", vec![dword(KEY, "Ok", 1)])]);
    let r = e.apply(&ids(&["t", "ok"]));
    assert_eq!(r.failed.len(), 1, "{r:?}");
    assert_eq!(r.failed[0].id, "t");
    assert!(r.failed[0].error.contains("action 3"), "{}", r.failed[0].error);
    assert!(r.failed[0].error.contains("rolled back"));
    assert_eq!(r.succeeded, ids(&["ok"]), "other tweaks still applied");
    let mut w = e.system().world();
    // Ignore the unrelated tweak's value.
    w.keys.get_mut(r"hklm\software\leantunetest").unwrap().values.remove("ok");
    assert_eq!(w, before, "partial changes rolled back");
    assert!(!h.journal().entries.iter().any(|x| x.tweak_id == "t"));
    assert_eq!(e.status("t"), TweakStatus::NotApplied);
}

#[test]
fn rollback_on_failing_command() {
    let sys = FakeSystem::new();
    sys.add_toggle(netsh_toggle());
    sys.fail_writes("rss=enabled");
    let before = sys.world();
    let h = Harness::new();
    let mut e = h.engine(sys, vec![tweak("t", vec![dword(KEY, "A", 1), netsh_action(true)])]);
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.failed.len(), 1);
    assert!(r.failed[0].error.contains("injected failure"), "{}", r.failed[0].error);
    assert_eq!(e.system().world(), before);
    // The failed command is not "reverted" (it never ran).
    assert!(!e.system().command_log().iter().any(|l| l.ends_with("rss=disabled")));
    assert!(e.history().is_empty());
}

#[test]
fn backup_read_failure_changes_nothing() {
    let sys = FakeSystem::new();
    sys.set_service("Svc", ServiceStart::Manual);
    sys.fail_reads(r"reg_get hklm\software\leantunetest\b");
    let before = sys.world();
    let h = Harness::new();
    let mut e = h.engine(
        sys,
        vec![tweak("t", vec![Action::Service { name: "Svc".into(), start: ServiceStart::Disabled }, dword(KEY, "B", 1)])],
    );
    assert_eq!(e.status("t"), TweakStatus::Unknown);
    let r = e.apply(&ids(&["t"]));
    assert_eq!(r.failed.len(), 1);
    assert_eq!(e.system().world(), before);
}

#[test]
fn journal_is_written_before_each_change() {
    let sys = FakeSystem::new();
    let h = Harness::new();
    let path = h.path.clone();
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen2 = seen.clone();
    sys.set_observer(move |op| {
        let data: JournalData = serde_json::from_slice(&std::fs::read(&path).expect("journal exists before change")).unwrap();
        let entry = data.entries.iter().find(|e| e.tweak_id == "t").expect("entry written first");
        let names: Vec<String> = entry
            .backups
            .iter()
            .filter_map(|b| match &b.prior {
                Prior::RegistryValue { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        if op.starts_with("reg_set") {
            let changed = op.rsplit('\\').next().unwrap().to_string();
            assert!(names.contains(&changed), "{op}: backups {names:?}");
            seen2.lock().unwrap().push(changed);
        }
    });
    let mut e = h.engine(sys, vec![tweak("t", vec![dword(KEY, "A", 1), dword(KEY, "B", 2)])]);
    assert!(e.apply(&ids(&["t"])).failed.is_empty());
    assert_eq!(*seen.lock().unwrap(), ids(&["A", "B"]));
    let j = h.journal();
    assert!(j.entries[0].complete);
    assert_eq!(j.entries[0].backups.len(), 2);
    assert!(matches!(&j.entries[0].backups[0].prior, Prior::RegistryValue { value: None, created_keys, .. } if !created_keys.is_empty()));
}

#[test]
fn journal_survives_reload() {
    let h = Harness::new();
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "A", RegData::String("orig".into()));
    sys.set_service("Svc", ServiceStart::Automatic);
    let tweaks = vec![
        tweak("t", vec![reg(KEY, "A", RegType::String, json!("new")), Action::Service { name: "Svc".into(), start: ServiceStart::Disabled }]),
    ];
    let mut e = h.engine(sys, tweaks.clone());
    e.apply(&ids(&["t"]));
    let applied_at = e.history()[0].applied_at;
    // "Restart the app": take the system state over to a new engine.
    let world = e.system().world();
    drop(e);
    let sys2 = FakeSystem::new();
    sys2.replace_world(world);
    let mut e2 = h.engine(sys2, tweaks);
    assert!(e2.load_warnings().is_empty());
    assert_eq!(e2.history().len(), 1);
    assert_eq!(e2.history()[0].applied_at, applied_at);
    assert_eq!(e2.status("t"), TweakStatus::Applied);
    let r = e2.revert(&ids(&["t"]));
    assert_eq!(r.succeeded, ids(&["t"]));
    assert_eq!(e2.system().reg(KEY, "A"), Some(RegData::String("orig".into())));
    assert_eq!(e2.system().service("Svc"), Some(ServiceStart::Automatic));
}

#[test]
fn revert_after_reverted_tweak_and_unknown_ids() {
    let h = Harness::new();
    let mut e = h.engine(FakeSystem::new(), vec![tweak("t", vec![dword(KEY, "A", 1)])]);
    let r = e.revert(&ids(&["t", "ghost"]));
    assert_eq!(r.skipped, ids(&["t"]));
    assert_eq!(r.failed[0].id, "ghost");
}

#[test]
fn revert_works_for_tweaks_removed_from_catalog() {
    let h = Harness::new();
    let mut e = h.engine(FakeSystem::new(), vec![tweak("t", vec![dword(KEY, "A", 1)])]);
    e.apply(&ids(&["t"]));
    let world = e.system().world();
    drop(e);
    let sys = FakeSystem::new();
    sys.replace_world(world);
    let mut e = h.engine(sys, vec![]);
    assert_eq!(e.history()[0].name, "Tweak t");
    assert_eq!(e.revert(&ids(&["t"])).succeeded, ids(&["t"]));
    assert_eq!(e.system().reg(KEY, "A"), None);
}

#[test]
fn revert_all_unwinds_newest_first() {
    let h = Harness::new();
    let sys = FakeSystem::new();
    let before = sys.world();
    let mut e = h.engine(
        sys,
        vec![tweak("a", vec![dword(KEY, "X", 1)]), tweak("b", vec![dword(KEY, "X", 2)]), tweak("c", vec![dword(KEY, "Y", 3)])],
    );
    e.apply(&ids(&["a"]));
    e.apply(&ids(&["b", "c"]));
    let hist: Vec<String> = e.history().into_iter().map(|h| h.tweak_id).collect();
    assert_eq!(hist, ids(&["c", "b", "a"]));
    let r = e.revert_all();
    assert_eq!(r.succeeded, ids(&["c", "b", "a"]));
    assert_eq!(e.system().world(), before);
    assert!(e.history().is_empty());
}

#[test]
fn revert_failure_keeps_remaining_backups() {
    let sys = FakeSystem::new();
    sys.set_service("Svc", ServiceStart::Manual);
    let h = Harness::new();
    let mut e = h.engine(
        sys,
        vec![tweak("t", vec![dword(KEY, "A", 1), Action::Service { name: "Svc".into(), start: ServiceStart::Disabled }])],
    );
    e.apply(&ids(&["t"]));
    e.system().fail_writes("service svc");
    let r = e.revert(&ids(&["t"]));
    assert_eq!(r.failed.len(), 1);
    assert_eq!(e.system().reg(KEY, "A"), None, "the other action was still restored");
    assert_eq!(h.journal().entries[0].backups.len(), 1, "only the failed backup remains");
    e.system().clear_failures();
    let r = e.revert(&ids(&["t"]));
    assert_eq!(r.succeeded, ids(&["t"]));
    assert_eq!(e.system().service("Svc"), Some(ServiceStart::Manual));
    assert!(h.journal().entries.is_empty());
}

#[test]
fn conflicts_block_apply() {
    let mut a = tweak("a", vec![Action::PowerScheme { scheme: "high".into() }]);
    a.conflicts = ids(&["b"]);
    let mut b = tweak("b", vec![Action::PowerScheme { scheme: "ultimate".into() }]);
    b.conflicts = ids(&["a"]);
    let h = Harness::new();
    let mut e = h.engine(FakeSystem::new(), vec![a, b]);
    let r = e.apply(&ids(&["a", "b"]));
    assert_eq!(r.succeeded, ids(&["a"]));
    assert!(r.failed[0].error.contains("conflicts"));
    assert_eq!(e.system().active_scheme(), HIGH);
}

#[test]
fn reboot_flag_and_plan_text() {
    let mut t = tweak("t", vec![dword(KEY, "A", 0)]);
    t.requires_reboot = true;
    let h = Harness::new();
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "A", RegData::Dword(1));
    let mut e = h.engine(sys, vec![t]);
    let plan = e.plan(&ids(&["t"])).unwrap();
    assert_eq!(plan[0].description, format!(r"Set {KEY}\A = 0 (DWORD)"));
    assert_eq!(plan[0].current.as_deref(), Some("1 (DWORD)"));
    assert_eq!(plan[0].target.as_deref(), Some("0 (DWORD)"));
    assert!(e.apply(&ids(&["t"])).reboot_required);
    assert!(e.revert(&ids(&["t"])).reboot_required);
}

#[test]
fn corrupt_journal_is_moved_aside() {
    let h = Harness::new();
    std::fs::write(&h.path, b"{ not json").unwrap();
    let e = h.engine(FakeSystem::new(), vec![]);
    assert_eq!(e.load_warnings().len(), 1);
    let aside: Vec<_> = std::fs::read_dir(h.path.parent().unwrap())
        .unwrap()
        .filter_map(|d| d.ok())
        .filter(|d| d.file_name().to_string_lossy().contains("corrupt"))
        .collect();
    assert_eq!(aside.len(), 1);
}

#[test]
fn newer_journal_version_is_refused() {
    let h = Harness::new();
    std::fs::write(&h.path, br#"{"version": 99, "entries": []}"#).unwrap();
    assert!(Engine::new(FakeSystem::new(), Catalog::default(), h.path.clone()).is_err());
}

#[test]
fn interrupted_apply_is_reported_and_revertible() {
    // Simulate a crash: the journal has an incomplete entry.
    let h = Harness::new();
    let sys = FakeSystem::new();
    sys.set_reg(KEY, "A", RegData::Dword(0));
    let t = tweak("t", vec![dword(KEY, "A", 1), dword(KEY, "B", 1)]);
    let mut e = h.engine(sys, vec![t.clone()]);
    e.apply(&ids(&["t"]));
    let mut data = h.journal();
    data.entries[0].complete = false;
    std::fs::write(&h.path, serde_json::to_vec(&data).unwrap()).unwrap();
    let world = e.system().world();
    drop(e);
    let sys = FakeSystem::new();
    sys.replace_world(world);
    let mut e = h.engine(sys, vec![t]);
    assert_eq!(e.load_warnings().len(), 1);
    e.revert(&ids(&["t"]));
    assert_eq!(e.system().reg(KEY, "A"), Some(RegData::Dword(0)));
    assert_eq!(e.system().reg(KEY, "B"), None);
}

#[test]
fn invalid_values_fail_without_changes() {
    let h = Harness::new();
    let mut e = h.engine(
        FakeSystem::new(),
        vec![
            tweak("bad_val", vec![dword(KEY, "A", 1), reg(KEY, "B", RegType::Dword, json!("nope"))]),
            tweak("bad_root", vec![dword(r"HKCR\Foo", "A", 1)]),
        ],
    );
    let r = e.apply(&ids(&["bad_val", "bad_root"]));
    assert_eq!(r.failed.len(), 2);
    assert!(e.system().writes().is_empty());
}

#[test]
fn builtin_catalog_statuses_do_not_panic() {
    // Parse whatever catalog files exist and compute statuses on the fake.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../catalog/catalog");
    let mut cat = Catalog::default();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for f in rd.flatten() {
            if f.path().extension().is_some_and(|x| x == "toml") {
                if let Ok(c) = Catalog::from_toml_str(&std::fs::read_to_string(f.path()).unwrap()) {
                    cat.merge(c);
                }
            }
        }
    }
    let h = Harness::new();
    let e = Engine::new(FakeSystem::new(), cat.clone(), h.path.clone()).unwrap();
    let s = e.status_all();
    assert_eq!(s.len(), cat.tweaks.len());
    let all: Vec<String> = cat.tweaks.iter().map(|t| t.id.clone()).collect();
    let _ = e.plan(&all).unwrap();
}

#[test]
fn device_text_resolves_indirect_strings() {
    use crate::system::device_text;
    assert_eq!(
        device_text(r"@usbxhci.inf,%pci\cc_0c0330.devicedesc%;%1 USB %2 eXtensible Host Controller - %3 (Microsoft);(AMD,3.10,1.20)"),
        "AMD USB 3.10 eXtensible Host Controller - 1.20 (Microsoft)"
    );
    assert_eq!(device_text("@oem12.inf,%nvidia%;NVIDIA GeForce RTX 3080"), "NVIDIA GeForce RTX 3080");
    assert_eq!(device_text("Realtek PCIe 5GbE Family Controller"), "Realtek PCIe 5GbE Family Controller");
}
