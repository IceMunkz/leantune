//! Per-action logic: validate, read the current state, capture the prior
//! state, apply, restore and describe. Generic over [`SystemOps`].

use anyhow::{anyhow, bail, Context, Result};

use crate::journal::Prior;
use crate::model::{Action, DeviceClass};
use crate::system::*;

/// How one action relates to its target state right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionState {
    AtTarget,
    NotAtTarget,
    /// Some parts (devices) at target, some not.
    Partial,
    /// Nothing to act on here (service/task/device/setting not present).
    NotApplicable,
    /// State could not be read.
    Unknown(String),
}

/// Static checks that need no system access. Run before touching anything.
pub fn validate(action: &Action) -> Result<()> {
    match action {
        Action::Registry { path, value_type, value, .. } => {
            split_reg_path(path)?;
            RegData::from_action(*value_type, value)?;
        }
        Action::RegistryDelete { path, name } => {
            let (_, sub) = split_reg_path(path)?;
            // Refuse to delete a hive root or a top-level key.
            if name.is_none() && !sub.contains('\\') {
                bail!("refusing to delete top-level registry key {path:?}");
            }
        }
        Action::Service { name, .. } => {
            if name.trim().is_empty() || name.contains(['\\', '/']) {
                bail!("invalid service name {name:?}");
            }
        }
        Action::ScheduledTask { path, .. } => {
            if !path.starts_with('\\') || path.contains('"') {
                bail!("scheduled task path must start with '\\': {path:?}");
            }
        }
        Action::Bcdedit { name, value } => {
            let ok = |s: &str| !s.is_empty() && !s.contains(['\n', '\r', '\0', '"']) && !s.starts_with('/');
            if !ok(name) || name.contains(' ') || value.as_deref().is_some_and(|v| !ok(v)) {
                bail!("invalid bcdedit element {name:?}");
            }
        }
        Action::PowerScheme { scheme } => {
            if power_alias(scheme).is_none() && !is_guid(scheme.trim()) {
                bail!("power scheme must be a GUID or 'ultimate' / 'high', got {scheme:?}");
            }
        }
        Action::PowercfgSetting { subgroup, setting, .. } => {
            let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !ok(subgroup) || !ok(setting) {
                bail!("invalid powercfg subgroup/setting {subgroup:?} {setting:?}");
            }
        }
        Action::DeviceRegistry { value_type, value, subkey, .. } => {
            if subkey.contains(r"\\") || subkey.contains("..") {
                bail!("malformed device subkey {subkey:?}");
            }
            RegData::from_action(*value_type, value)?;
        }
        Action::Command { program, apply, revert, check } => {
            check_command_allowed(program, apply)?;
            check_command_allowed(program, revert)?;
            if apply.is_empty() || revert.is_empty() {
                bail!("command needs both apply and revert args");
            }
            if let Some(c) = check {
                check_command_allowed(program, &c.args)?;
            }
        }
        Action::AppxRemove { package } => check_appx_package(package)?,
    }
    Ok(())
}

fn class_name(c: DeviceClass) -> &'static str {
    match c {
        DeviceClass::Display => "display",
        DeviceClass::Net => "network",
        DeviceClass::Usb => "USB",
        DeviceClass::Audio => "audio",
        DeviceClass::Storage => "storage",
    }
}

/// Resolve the scheme a `power_scheme` action wants. Returns the GUID to
/// activate, and `Some(copy)` if the built-in must first be duplicated into it.
/// `Ok(None)` if an explicit GUID is not installed.
fn resolve_scheme<S: SystemOps + ?Sized>(sys: &S, scheme: &str) -> Result<Option<(String, Option<String>)>> {
    let list = sys.power_list_schemes()?;
    if let Some(alias) = power_alias(scheme) {
        // Prefer the built-in GUID, then Leantune's copy, then any copy.
        let pick = list
            .iter()
            .find(|s| s.guid.eq_ignore_ascii_case(alias.builtin))
            .or_else(|| list.iter().find(|s| s.guid.eq_ignore_ascii_case(alias.leantune_copy)))
            .or_else(|| list.iter().find(|s| alias.matches(s)));
        Ok(Some(match pick {
            Some(s) => (s.guid.clone(), None),
            None => (alias.leantune_copy.to_string(), Some(alias.leantune_copy.to_string())),
        }))
    } else {
        let g = scheme.trim().to_ascii_lowercase();
        Ok(list.iter().any(|s| s.guid == g).then_some((g, None)))
    }
}

fn scheme_is_target(active: &str, scheme: &str, list: &[PowerSchemeInfo]) -> bool {
    match power_alias(scheme) {
        Some(alias) => {
            active.eq_ignore_ascii_case(alias.builtin)
                || list.iter().any(|s| s.guid.eq_ignore_ascii_case(active) && alias.matches(s))
                || active.eq_ignore_ascii_case(alias.leantune_copy)
        }
        None => active.eq_ignore_ascii_case(scheme.trim()),
    }
}

/// Registry keys under `path` that do not exist yet, deepest first.
fn missing_keys<S: SystemOps + ?Sized>(sys: &S, path: &str) -> Result<Vec<String>> {
    let (_, sub) = split_reg_path(path)?;
    let root = path.split('\\').next().unwrap_or("");
    let parts: Vec<&str> = sub.split('\\').filter(|p| !p.is_empty()).collect();
    let mut missing = Vec::new();
    for n in (1..=parts.len()).rev() {
        let p = format!("{root}\\{}", parts[..n].join("\\"));
        if sys.reg_key_exists(&p)? {
            break;
        }
        missing.push(p);
    }
    Ok(missing)
}

struct DeviceTarget {
    path: String,
    label: String,
}

fn device_targets<S: SystemOps + ?Sized>(sys: &S, action: &Action) -> Result<Vec<DeviceTarget>> {
    let Action::DeviceRegistry { class, key, subkey, .. } = action else { unreachable!() };
    let mut out = Vec::new();
    for d in sys.devices(*class)? {
        let path = match key {
            crate::model::DeviceKey::TcpipInterface => crate::system::tcpip_interface_path(sys, &d, subkey)?,
            _ => device_key_path(&d, *key, subkey),
        };
        let Some(path) = path else { continue };
        let label = d.name.clone().unwrap_or_else(|| d.instance_id.clone());
        out.push(DeviceTarget { path, label });
    }
    Ok(out)
}

fn read_state<T>(r: Result<T>, f: impl FnOnce(T) -> ActionState) -> ActionState {
    match r {
        Ok(v) => f(v),
        Err(e) => ActionState::Unknown(format!("{e:#}")),
    }
}

fn at(b: bool) -> ActionState {
    if b {
        ActionState::AtTarget
    } else {
        ActionState::NotAtTarget
    }
}

/// Current state of one action. `in_journal`: the tweak is recorded as
/// applied (used for commands without a `check`).
pub fn check<S: SystemOps + ?Sized>(sys: &S, action: &Action, in_journal: bool) -> ActionState {
    match action {
        Action::Registry { path, name, value_type, value } => {
            let target = match RegData::from_action(*value_type, value) {
                Ok(t) => t,
                Err(e) => return ActionState::Unknown(e.to_string()),
            };
            read_state(sys.reg_get(path, name), |cur| at(cur.as_ref() == Some(&target)))
        }
        Action::RegistryDelete { path, name: Some(name) } => {
            read_state(sys.reg_get(path, name), |cur| at(cur.is_none()))
        }
        Action::RegistryDelete { path, name: None } => {
            read_state(sys.reg_key_exists(path), |exists| at(!exists))
        }
        Action::Service { name, start } => read_state(sys.service_start(name), |cur| match cur {
            None => ActionState::NotApplicable,
            Some(c) => at(c == *start),
        }),
        Action::ScheduledTask { path, enabled } => read_state(sys.task_enabled(path), |cur| match cur {
            None => ActionState::NotApplicable,
            Some(c) => at(c == *enabled),
        }),
        Action::Bcdedit { name, value } => read_state(sys.bcd_get(name), |cur| {
            at(match (cur, value) {
                (None, None) => true,
                (Some(c), Some(v)) => normalize_bcd(&c) == normalize_bcd(v),
                _ => false,
            })
        }),
        Action::PowerScheme { scheme } => read_state(
            (|| Ok((sys.power_active_scheme()?, sys.power_list_schemes()?)))(),
            |(active, list)| {
                if power_alias(scheme).is_none() && !list.iter().any(|s| s.guid.eq_ignore_ascii_case(scheme.trim())) {
                    ActionState::NotApplicable
                } else {
                    at(scheme_is_target(&active, scheme, &list))
                }
            },
        ),
        Action::PowercfgSetting { subgroup, setting, ac, dc } => read_state(
            (|| {
                let active = sys.power_active_scheme()?;
                sys.power_get_setting(&active, subgroup, setting)
            })(),
            |cur| match cur {
                None => ActionState::NotApplicable,
                Some((cac, cdc)) => at(cac == *ac && dc.is_none_or(|d| d == cdc)),
            },
        ),
        Action::DeviceRegistry { name, value_type, value, .. } => {
            let target = match RegData::from_action(*value_type, value) {
                Ok(t) => t,
                Err(e) => return ActionState::Unknown(e.to_string()),
            };
            let targets = match device_targets(sys, action) {
                Ok(t) => t,
                Err(e) => return ActionState::Unknown(format!("{e:#}")),
            };
            if targets.is_empty() {
                return ActionState::NotApplicable;
            }
            let mut hits = 0;
            for t in &targets {
                match sys.reg_get(&t.path, name) {
                    Ok(cur) => hits += usize::from(cur.as_ref() == Some(&target)),
                    Err(e) => return ActionState::Unknown(format!("{e:#}")),
                }
            }
            if hits == targets.len() {
                ActionState::AtTarget
            } else if hits == 0 {
                ActionState::NotAtTarget
            } else {
                ActionState::Partial
            }
        }
        Action::Command { program, check: Some(c), .. } => {
            if let Err(e) = check_command_allowed(program, &c.args) {
                return ActionState::Unknown(e.to_string());
            }
            match sys.run_command(program, &c.args) {
                Ok(out) if out.success => at(out.stdout.contains(&c.expect_contains)),
                Ok(out) => ActionState::Unknown(
                    out.into_result(&label(program, &c.args)).err().map(|e| e.to_string()).unwrap_or_default(),
                ),
                Err(e) => ActionState::Unknown(format!("{e:#}")),
            }
        }
        Action::Command { check: None, .. } => at(in_journal),
        Action::AppxRemove { package } => read_state(sys.appx_installed(package), |inst| at(!inst)),
    }
}

/// Record the prior state of an action that is about to be applied.
pub fn capture<S: SystemOps + ?Sized>(sys: &S, action: &Action) -> Result<Prior> {
    Ok(match action {
        Action::Registry { path, name, .. } => Prior::RegistryValue {
            path: path.clone(),
            name: name.clone(),
            value: sys.reg_get(path, name)?,
            created_keys: missing_keys(sys, path)?,
        },
        Action::RegistryDelete { path, name: Some(name) } => Prior::RegistryValue {
            path: path.clone(),
            name: name.clone(),
            value: sys.reg_get(path, name)?,
            created_keys: Vec::new(),
        },
        Action::RegistryDelete { path, name: None } => {
            Prior::RegistryKey { path: path.clone(), snapshot: sys.reg_snapshot(path)? }
        }
        Action::Service { name, .. } => Prior::Service {
            name: name.clone(),
            start: sys.service_start(name)?.ok_or_else(|| anyhow!("service {name} is not installed"))?,
        },
        Action::ScheduledTask { path, .. } => Prior::ScheduledTask {
            path: path.clone(),
            enabled: sys.task_enabled(path)?.ok_or_else(|| anyhow!("scheduled task {path} does not exist"))?,
        },
        Action::Bcdedit { name, .. } => Prior::Bcdedit { name: name.clone(), value: sys.bcd_get(name)? },
        Action::PowerScheme { scheme } => {
            let previous = sys.power_active_scheme()?;
            let (target, created) =
                resolve_scheme(sys, scheme)?.ok_or_else(|| anyhow!("power scheme {scheme} is not installed"))?;
            Prior::PowerScheme { previous, target, created }
        }
        Action::PowercfgSetting { subgroup, setting, .. } => {
            let scheme = sys.power_active_scheme()?;
            let (ac, dc) = sys
                .power_get_setting(&scheme, subgroup, setting)?
                .ok_or_else(|| anyhow!("power setting {subgroup}/{setting} does not exist"))?;
            Prior::PowercfgSetting { scheme, subgroup: subgroup.clone(), setting: setting.clone(), ac, dc }
        }
        Action::DeviceRegistry { name, value_type, value, .. } => {
            let target = RegData::from_action(*value_type, value)?;
            let mut values = Vec::new();
            for t in device_targets(sys, action)? {
                let cur = sys.reg_get(&t.path, name)?;
                if cur.as_ref() != Some(&target) {
                    values.push(Prior::RegistryValue {
                        created_keys: missing_keys(sys, &t.path)?,
                        path: t.path,
                        name: name.clone(),
                        value: cur,
                    });
                }
            }
            Prior::Devices { values }
        }
        Action::Command { program, revert, .. } => {
            Prior::Command { program: program.clone(), revert: revert.clone() }
        }
        Action::AppxRemove { package } => Prior::AppxRemove { package: package.clone() },
    })
}

/// Apply one action. `prior` is what [`capture`] returned (and what was
/// written to the journal) for it.
pub fn apply<S: SystemOps + ?Sized>(sys: &S, action: &Action, prior: &Prior) -> Result<()> {
    match (action, prior) {
        (Action::Registry { path, name, value_type, value }, _) => {
            sys.reg_set(path, name, &RegData::from_action(*value_type, value)?)
        }
        (Action::RegistryDelete { path, name: Some(name) }, _) => sys.reg_delete_value(path, name),
        (Action::RegistryDelete { path, name: None }, _) => sys.reg_delete_key(path),
        (Action::Service { name, start }, _) => sys.set_service_start(name, *start),
        (Action::ScheduledTask { path, enabled }, _) => sys.set_task_enabled(path, *enabled),
        (Action::Bcdedit { name, value: Some(v) }, _) => sys.bcd_set(name, v),
        (Action::Bcdedit { name, value: None }, _) => sys.bcd_delete(name),
        (Action::PowerScheme { scheme }, Prior::PowerScheme { target, created, .. }) => {
            if let Some(copy) = created {
                let alias = power_alias(scheme).ok_or_else(|| anyhow!("no built-in scheme for {scheme}"))?;
                let exists = sys.power_list_schemes()?.iter().any(|s| s.guid.eq_ignore_ascii_case(copy));
                if !exists {
                    sys.power_duplicate_scheme(alias.builtin, copy)?;
                }
            }
            sys.power_set_active(target)
        }
        (Action::PowercfgSetting { subgroup, setting, ac, dc }, Prior::PowercfgSetting { scheme, dc: pdc, .. }) => {
            sys.power_set_setting(scheme, subgroup, setting, *ac, dc.unwrap_or(*pdc))
        }
        (Action::DeviceRegistry { value_type, value, .. }, Prior::Devices { values }) => {
            let data = RegData::from_action(*value_type, value)?;
            for p in values {
                if let Prior::RegistryValue { path, name, .. } = p {
                    sys.reg_set(path, name, &data)?;
                }
            }
            Ok(())
        }
        (Action::Command { program, apply, .. }, _) => {
            check_command_allowed(program, apply)?;
            sys.run_command(program, apply)?.into_result(&label(program, apply)).map(|_| ())
        }
        (Action::AppxRemove { package }, _) => sys.appx_remove(package),
        _ => bail!("internal error: backup does not match action"),
    }
}

/// Put back a prior state. Returns an optional warning for the user.
pub fn restore<S: SystemOps + ?Sized>(sys: &S, prior: &Prior) -> Result<Option<String>> {
    match prior {
        Prior::RegistryValue { path, name, value, created_keys } => {
            match value {
                Some(v) => sys.reg_set(path, name, v)?,
                None => sys.reg_delete_value(path, name)?,
            }
            for k in created_keys {
                // Only remove keys we created that are still empty.
                if !sys.reg_delete_key_if_empty(k)? {
                    break;
                }
            }
        }
        Prior::RegistryKey { path, snapshot } => {
            if let Some(snap) = snapshot {
                restore_snapshot(sys, path, snap)?;
            }
        }
        Prior::Service { name, start } => sys.set_service_start(name, *start)?,
        Prior::ScheduledTask { path, enabled } => sys.set_task_enabled(path, *enabled)?,
        Prior::Bcdedit { name, value } => match value {
            Some(v) => sys.bcd_set(name, v)?,
            None => sys.bcd_delete(name)?,
        },
        Prior::PowerScheme { previous, created, .. } => {
            sys.power_set_active(previous)
                .with_context(|| format!("re-activating power scheme {previous}"))?;
            if let Some(copy) = created {
                let exists = sys.power_list_schemes()?.iter().any(|s| s.guid.eq_ignore_ascii_case(copy));
                if exists {
                    sys.power_delete_scheme(copy)?;
                }
            }
        }
        Prior::PowercfgSetting { scheme, subgroup, setting, ac, dc } => {
            sys.power_set_setting(scheme, subgroup, setting, *ac, *dc)?
        }
        Prior::Devices { values } => {
            for p in values.iter().rev() {
                restore(sys, p)?;
            }
        }
        Prior::Command { program, revert } => {
            check_command_allowed(program, revert)?;
            sys.run_command(program, revert)?.into_result(&label(program, revert))?;
        }
        Prior::AppxRemove { package } => {
            return Ok(Some(format!(
                "The Store app {package} cannot be restored automatically; reinstall it from the Microsoft Store if you need it."
            )))
        }
    }
    Ok(None)
}

fn restore_snapshot<S: SystemOps + ?Sized>(sys: &S, path: &str, snap: &RegKeySnapshot) -> Result<()> {
    sys.reg_create_key(path)?;
    for (name, data) in &snap.values {
        sys.reg_set(path, name, data)?;
    }
    for (sub, child) in &snap.subkeys {
        restore_snapshot(sys, &format!("{path}\\{sub}"), child)?;
    }
    Ok(())
}

fn value_label(path: &str, name: &str) -> String {
    if name.is_empty() {
        format!("{path}\\(Default)")
    } else {
        format!("{path}\\{name}")
    }
}

const NOT_SET: &str = "(not set)";

/// A human-readable line for the review dialog.
pub struct Change {
    pub description: String,
    pub current: Option<String>,
    pub target: Option<String>,
}

/// Describe what applying `action` would change. Parts already at target are
/// left out. `current` is `None` when it can't be read (or for commands
/// without a check); `"(not set)"` means the value/element does not exist.
pub fn describe<S: SystemOps + ?Sized>(sys: &S, action: &Action, in_journal: bool) -> Vec<Change> {
    let state = check(sys, action, in_journal);
    if matches!(state, ActionState::AtTarget | ActionState::NotApplicable) {
        return Vec::new();
    }
    let reg_cur = |path: &str, name: &str| match sys.reg_get(path, name) {
        Ok(Some(v)) => Some(v.display()),
        Ok(None) => Some(NOT_SET.to_string()),
        Err(_) => None,
    };
    let one = |description: String, current: Option<String>, target: Option<String>| {
        vec![Change { description, current, target }]
    };
    match action {
        Action::Registry { path, name, value_type, value } => {
            let target = RegData::from_action(*value_type, value).map(|d| d.display()).ok();
            one(
                format!("Set {} = {}", value_label(path, name), target.clone().unwrap_or_default()),
                reg_cur(path, name),
                target,
            )
        }
        Action::RegistryDelete { path, name: Some(name) } => one(
            format!("Delete registry value {}", value_label(path, name)),
            reg_cur(path, name),
            Some(NOT_SET.into()),
        ),
        Action::RegistryDelete { path, name: None } => one(
            format!("Delete registry key {path} (with all its values and subkeys)"),
            Some("exists".into()),
            Some("deleted".into()),
        ),
        Action::Service { name, start } => one(
            format!("Set service {name} start type to {}", service_start_name(*start)),
            sys.service_start(name).ok().flatten().map(|s| service_start_name(s).to_string()),
            Some(service_start_name(*start).into()),
        ),
        Action::ScheduledTask { path, enabled } => {
            let word = |b: bool| if b { "Enabled" } else { "Disabled" }.to_string();
            one(
                format!("{} scheduled task {path}", if *enabled { "Enable" } else { "Disable" }),
                sys.task_enabled(path).ok().flatten().map(word),
                Some(word(*enabled)),
            )
        }
        Action::Bcdedit { name, value } => {
            let cur = match sys.bcd_get(name) {
                Ok(Some(v)) => Some(v),
                Ok(None) => Some(NOT_SET.into()),
                Err(_) => None,
            };
            match value {
                Some(v) => one(format!("Boot setting: bcdedit /set {{current}} {name} {v}"), cur, Some(v.clone())),
                None => one(format!("Boot setting: bcdedit /deletevalue {{current}} {name}"), cur, Some(NOT_SET.into())),
            }
        }
        Action::PowerScheme { scheme } => {
            let resolved = resolve_scheme(sys, scheme).ok().flatten();
            let mut d = format!("Activate power plan {scheme}");
            if let Some((g, created)) = &resolved {
                if created.is_some() {
                    d = format!("Add the hidden \"{scheme}\" power plan as {g} and activate it");
                } else if !g.eq_ignore_ascii_case(scheme) {
                    d = format!("Activate power plan {scheme} ({g})");
                }
            }
            one(d, sys.power_active_scheme().ok(), resolved.map(|(g, _)| g))
        }
        Action::PowercfgSetting { subgroup, setting, ac, dc } => {
            let cur = sys
                .power_active_scheme()
                .and_then(|s| sys.power_get_setting(&s, subgroup, setting))
                .ok()
                .flatten();
            let fmt = |ac: u32, dc: Option<u32>| match dc {
                Some(dc) => format!("AC {ac}, DC {dc}"),
                None => format!("AC {ac}"),
            };
            one(
                format!("Power setting {subgroup} / {setting} on the active plan: {}", fmt(*ac, *dc)),
                cur.map(|(a, d)| fmt(a, if dc.is_some() { Some(d) } else { None })),
                Some(fmt(*ac, *dc)),
            )
        }
        Action::DeviceRegistry { class, name, value_type, value, .. } => {
            let Ok(target) = RegData::from_action(*value_type, value) else { return Vec::new() };
            let Ok(targets) = device_targets(sys, action) else {
                return one(
                    format!("Set {name} on every {} device", class_name(*class)),
                    None,
                    Some(target.display()),
                );
            };
            targets
                .into_iter()
                .filter_map(|t| {
                    let cur = sys.reg_get(&t.path, name).ok();
                    if cur.as_ref().is_some_and(|c| c.as_ref() == Some(&target)) {
                        return None;
                    }
                    Some(Change {
                        description: format!(
                            "Set {} = {} ({} device: {})",
                            value_label(&t.path, name),
                            target.display(),
                            class_name(*class),
                            t.label
                        ),
                        current: cur.map(|c| c.map(|v| v.display()).unwrap_or_else(|| NOT_SET.into())),
                        target: Some(target.display()),
                    })
                })
                .collect()
        }
        Action::Command { program, apply, check, .. } => {
            let current = check.as_ref().map(|_| match &state {
                ActionState::NotAtTarget => "not applied".to_string(),
                ActionState::Unknown(_) => "unknown".to_string(),
                _ => "partly applied".to_string(),
            });
            one(format!("Run: {}", label(program, apply)), current, Some("applied".into()))
        }
        Action::AppxRemove { package } => one(
            format!("Remove Store app {package} for all users (cannot be undone by Leantune; reinstall from the Microsoft Store)"),
            Some("installed".into()),
            Some("removed".into()),
        ),
    }
}
