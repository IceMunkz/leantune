//! The built-in tweak catalog. Data lives in `catalog/*.toml`; see docs/SPEC.md
//! for the schema. `cargo test -p leantune-catalog` validates every file.

use std::collections::HashSet;

use leantune_core::model::{Action, Catalog, Category, Evidence, Risk};
use leantune_core::system::check_command_allowed;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// Parse and merge every embedded catalog file.
pub fn builtin() -> anyhow::Result<Catalog> {
    let mut catalog = Catalog::default();
    for (name, text) in FILES {
        let part = Catalog::from_toml_str(text)
            .map_err(|e| anyhow::anyhow!("catalog/{name}: {e}"))?;
        catalog.merge(part);
    }
    Ok(catalog)
}

/// Tweaks that cost battery life outside the `power` category. Autopilot
/// leaves these (and all `power` tweaks) out on a PC with a battery.
pub const BATTERY_SENSITIVE: &[&str] = &["network.disable_nic_power_saving"];

/// The tweaks Autopilot applies unattended, in the order to apply them.
///
/// Only tweaks a user would accept without reading them: recommended (which
/// [`validate`] already limits to safe/moderate risk with measured/plausible
/// evidence), automatic (not manual), reversible, never security-lowering,
/// and supported on this Windows build. On a PC with a battery the power
/// tweaks are left out because they cost battery life. Power plan changes
/// come first: power-setting tweaks change whichever plan is active.
pub fn autopilot_tweaks(c: &Catalog, os_build: u32, has_battery: bool) -> Vec<String> {
    let mut picked: Vec<&leantune_core::model::Tweak> = c
        .tweaks
        .iter()
        .filter(|t| {
            t.recommended
                && !t.is_manual()
                && t.is_reversible()
                && matches!(t.risk, Risk::Safe | Risk::Moderate)
                && matches!(t.evidence, Evidence::Measured | Evidence::Plausible)
                && t.supports_build(os_build)
                && !(has_battery
                    && (t.category == Category::Power || BATTERY_SENSITIVE.contains(&t.id.as_str())))
        })
        .collect();
    // Stable sort: power plan switches first, everything else keeps catalog order.
    picked.sort_by_key(|t| !t.actions.iter().any(|a| matches!(a, Action::PowerScheme { .. })));
    picked.into_iter().map(|t| t.id.clone()).collect()
}

/// Every problem found in a catalog, as readable messages. Empty = valid.
pub fn validate(c: &Catalog) -> Vec<String> {
    let mut problems = Vec::new();
    let guide_ids: HashSet<_> = c.guides.iter().map(|g| g.id.as_str()).collect();
    let tweak_ids: HashSet<_> = c.tweaks.iter().map(|t| t.id.as_str()).collect();

    let mut seen_guides = HashSet::new();
    for g in &c.guides {
        if !seen_guides.insert(&g.id) {
            problems.push(format!("duplicate guide id {}", g.id));
        }
    }

    let mut seen = HashSet::new();
    for t in &c.tweaks {
        let id = &t.id;
        if !seen.insert(id) {
            problems.push(format!("duplicate tweak id {id}"));
        }
        if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '.' || ch == '_') {
            problems.push(format!("{id}: id must be lowercase dotted (a-z, 0-9, '.', '_')"));
        }
        if t.name.trim().is_empty() || t.description.trim().is_empty() {
            problems.push(format!("{id}: name and description are required"));
        }
        if t.sources.is_empty() {
            problems.push(format!("{id}: needs at least one source"));
        }
        for s in &t.sources {
            if !guide_ids.contains(s.guide.as_str()) {
                problems.push(format!("{id}: unknown guide '{}'", s.guide));
            }
        }
        for other in &t.conflicts {
            if !tweak_ids.contains(other.as_str()) {
                problems.push(format!("{id}: conflicts with unknown tweak '{other}'"));
            }
        }
        if t.recommended
            && (matches!(t.risk, Risk::Advanced | Risk::Security)
                || matches!(t.evidence, Evidence::Disputed | Evidence::Placebo))
        {
            problems.push(format!(
                "{id}: only safe/moderate tweaks with measured/plausible evidence can be recommended"
            ));
        }
        if t.max_preset
            && (t.recommended
                || t.risk == Risk::Security
                || t.is_manual()
                || !t.is_reversible()
                || matches!(t.evidence, Evidence::Disputed | Evidence::Placebo))
        {
            problems.push(format!(
                "{id}: max_preset is only for reversible, automatic, non-security tweaks with measured/plausible evidence that aren't recommended"
            ));
        }
        match (t.is_manual(), &t.manual_steps) {
            (true, None) => problems.push(format!("{id}: no actions and no manual_steps")),
            (false, Some(_)) => problems.push(format!("{id}: has both actions and manual_steps")),
            _ => {}
        }
        if t.category == Category::Bios && !t.is_manual() {
            problems.push(format!("{id}: bios tweaks must be manual"));
        }
        for a in &t.actions {
            check_action(id, a, &mut problems);
        }
    }
    check_overlaps(c, &mut problems);
    problems
}

/// What an action writes, for spotting two tweaks that change the same thing.
/// Undoing one would silently clobber the other unless they're declared as
/// conflicts (so the engine refuses to apply both).
fn target_key(a: &Action) -> Option<String> {
    match a {
        Action::Registry { path, name, .. } => {
            Some(format!("reg:{}\\{}", path.to_ascii_lowercase(), name.to_ascii_lowercase()))
        }
        Action::Service { name, .. } => Some(format!("svc:{}", name.to_ascii_lowercase())),
        Action::ScheduledTask { path, .. } => Some(format!("task:{}", path.to_ascii_lowercase())),
        Action::Bcdedit { name, .. } => Some(format!("bcd:{}", name.to_ascii_lowercase())),
        Action::PowercfgSetting { subgroup, setting, .. } => Some(format!(
            "pwr:{}\\{}",
            subgroup.to_ascii_lowercase(),
            setting.to_ascii_lowercase()
        )),
        Action::PowerScheme { .. } => Some("scheme".into()),
        Action::DeviceRegistry { class, key, subkey, name, .. } => Some(format!(
            "dev:{class:?}:{key:?}:{}\\{}",
            subkey.to_ascii_lowercase(),
            name.to_ascii_lowercase()
        )),
        _ => None,
    }
}

fn check_overlaps(c: &Catalog, problems: &mut Vec<String>) {
    let mut owners: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
    for t in &c.tweaks {
        let mut keys: Vec<String> = t.actions.iter().filter_map(target_key).collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            owners.entry(k).or_default().push(&t.id);
        }
    }
    let declared = |a: &str, b: &str| {
        let lists = |x: &str, y: &str| c.tweak(x).is_some_and(|t| t.conflicts.iter().any(|o| o == y));
        lists(a, b) || lists(b, a)
    };
    let mut reported = HashSet::new();
    for (key, ids) in &owners {
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                if !declared(a, b) && reported.insert((*a, *b)) {
                    problems.push(format!(
                        "{a} and {b} both change {key}: merge them or list each other in `conflicts`"
                    ));
                }
            }
        }
    }
}

fn check_action(id: &str, a: &Action, problems: &mut Vec<String>) {
    // The engine's own pre-apply check: registry paths and values, bcdedit,
    // power schemes, the command/PowerShell allowlist, Store package names.
    if let Err(e) = leantune_core::validate_action(a) {
        problems.push(format!("{id}: {e:#}"));
    }
    match a {
        Action::Registry { path, .. } | Action::RegistryDelete { path, .. } => {
            // The engine also accepts HKEY_LOCAL_MACHINE etc.; keep the catalog uniform.
            if !(path.starts_with(r"HKLM\") || path.starts_with(r"HKCU\")) {
                problems.push(format!("{id}: registry path must start with HKLM\\ or HKCU\\: {path}"));
            }
        }
        Action::Command { program, apply, revert, check } => {
            if apply.is_empty() || revert.is_empty() {
                problems.push(format!("{id}: command needs both apply and revert args"));
            }
            for (what, args) in [("apply", apply), ("revert", revert)] {
                if let Err(e) = check_command_allowed(program, args) {
                    problems.push(format!("{id}: {what}: {e:#}"));
                }
            }
            if let Some(c) = check {
                if let Err(e) = check_command_allowed(program, &c.args) {
                    problems.push(format!("{id}: check: {e:#}"));
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_valid() {
        let c = builtin().expect("catalog parses");
        let problems = validate(&c);
        assert!(problems.is_empty(), "catalog problems:\n{}", problems.join("\n"));
    }

    const BUILD: u32 = 26300;

    #[test]
    fn autopilot_only_picks_tweaks_safe_to_apply_unattended() {
        let c = builtin().unwrap();
        let ids = autopilot_tweaks(&c, BUILD, false);
        assert!(!ids.is_empty());
        for id in &ids {
            let t = c.tweak(id).unwrap();
            assert!(t.recommended, "{id} not recommended");
            assert!(!t.is_manual(), "{id} is manual");
            assert!(t.is_reversible(), "{id} can't be undone");
            assert!(matches!(t.risk, Risk::Safe | Risk::Moderate), "{id} risk {:?}", t.risk);
            assert!(matches!(t.evidence, Evidence::Measured | Evidence::Plausible), "{id} evidence {:?}", t.evidence);
            assert!(t.supports_build(BUILD));
            assert!(
                !t.actions.iter().any(|a| matches!(a, Action::AppxRemove { .. })),
                "{id} removes Store apps"
            );
        }
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len(), "duplicate ids");
    }

    #[test]
    fn max_preset_is_extra_reversible_and_never_security() {
        let c = builtin().unwrap();
        let max: Vec<_> = c.tweaks.iter().filter(|t| t.max_preset).collect();
        assert!(max.len() >= 10, "only {} max_preset tweaks", max.len());
        for t in max {
            assert!(!t.recommended, "{} is already recommended", t.id);
            assert!(t.risk != Risk::Security, "{} lowers security", t.id);
            assert!(t.is_reversible() && !t.is_manual(), "{}", t.id);
            // Game services and sign-in stay untouched at every level.
            assert!(!t.id.contains("xbox") && !t.id.contains("gameinput"), "{}", t.id);
        }
    }

    /// Optimize my PC, Autopilot and the Maximum level never turn on
    /// upscaling, frame generation, sharpening or vendor latency features:
    /// those change how games look and behave, so they stay your choice
    /// (the catalog only describes them as manual steps).
    #[test]
    fn presets_never_force_upscaling_or_vendor_features() {
        const BANNED: &[&str] = &[
            "dlss", "dlaa", "fsr", "xess", "upscal", "superres", "supersampl", "framegen", "frame gen", "reflex",
            "antilag", "anti-lag", "anti_lag", "sharpen", "imagescal", "image scal",
        ];
        let c = builtin().unwrap();
        for t in c.tweaks.iter().filter(|t| t.recommended || t.max_preset) {
            for a in &t.actions {
                let text = format!("{a:?}").to_lowercase();
                for b in BANNED {
                    assert!(!text.contains(b), "{} turns on {b}: {text}", t.id);
                }
            }
        }
        // The upscaling and latency-mode advice stays advice.
        for id in ["gaming.try_upscaling", "gaming.use_reflex_or_anti_lag"] {
            let t = c.tweak(id).unwrap();
            assert!(t.is_manual() && !t.recommended && !t.max_preset, "{id} must stay a manual step");
        }
    }

    #[test]
    fn autopilot_never_picks_security_or_irreversible_tweaks() {
        let c = builtin().unwrap();
        let ids = autopilot_tweaks(&c, BUILD, false);
        for t in &c.tweaks {
            if t.risk == Risk::Security || t.risk == Risk::Advanced || !t.is_reversible() {
                assert!(!ids.contains(&t.id), "{} must not be applied unattended", t.id);
            }
        }
    }

    #[test]
    fn autopilot_applies_power_plan_first() {
        let c = builtin().unwrap();
        let ids = autopilot_tweaks(&c, BUILD, false);
        let is_scheme = |id: &String| {
            c.tweak(id).unwrap().actions.iter().any(|a| matches!(a, Action::PowerScheme { .. }))
        };
        if let Some(last_scheme) = ids.iter().rposition(is_scheme) {
            let first_other = ids.iter().position(|id| !is_scheme(id)).unwrap_or(ids.len());
            assert!(last_scheme < first_other, "power plan tweaks must come first: {ids:?}");
        }
    }

    #[test]
    fn autopilot_skips_power_tweaks_on_battery_devices() {
        let c = builtin().unwrap();
        let desktop = autopilot_tweaks(&c, BUILD, false);
        let laptop = autopilot_tweaks(&c, BUILD, true);
        assert!(laptop.len() < desktop.len());
        for id in &laptop {
            let t = c.tweak(id).unwrap();
            assert_ne!(t.category, Category::Power, "{id}");
            assert!(!BATTERY_SENSITIVE.contains(&id.as_str()), "{id}");
        }
        for id in BATTERY_SENSITIVE {
            assert!(c.tweak(id).is_some(), "BATTERY_SENSITIVE lists unknown tweak {id}");
        }
    }
}
