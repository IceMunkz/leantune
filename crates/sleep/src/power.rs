//! What Sleep mode changes in Windows' power settings, and how it is undone.
//!
//! 1. Switch to the Balanced plan (Autopilot normally keeps Ultimate or High
//!    performance on, which holds the CPU at high clocks).
//! 2. Turn CPU turbo off on that plan, the biggest source of heat and fan
//!    noise. Video is decoded by the graphics chip, so playback stays smooth.
//! 3. "Stronger" only: cap the CPU at 70% speed as well.
//!
//! Every change is recorded with the value it replaced. Undo puts back only
//! what is still the way Sleep mode left it: a plan or setting you changed in
//! the meantime is your choice and is kept.

use leantune_core::SystemOps;
use serde::{Deserialize, Serialize};

/// Windows' built-in Balanced plan.
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
/// Processor power management subgroup.
pub const PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
/// Processor performance boost mode (0 = turbo off). Hidden in the UI.
pub const TURBO: &str = "be337238-0d82-4146-a960-4f3749d470c7";
/// Maximum processor state (percent).
pub const MAX_STATE: &str = "bc5038f7-23e0-4960-96da-33abaf5935ec";
/// "Stronger" caps the CPU at this percentage.
pub const STRONGER_CPU_CAP: u32 = 70;

/// How far Sleep mode goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strength {
    /// Balanced plan and CPU turbo off.
    #[default]
    Gentle,
    /// Gentle, plus the CPU capped at [`STRONGER_CPU_CAP`]%.
    Stronger,
}

/// One power setting Sleep mode changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingChange {
    pub scheme: String,
    pub subgroup: String,
    pub setting: String,
    /// `(plugged in, on battery)` before.
    pub before: (u32, u32),
    /// What Sleep mode set.
    pub set: (u32, u32),
}

/// Everything Sleep mode changed in the power settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PowerChanges {
    /// The plan that was active before (GUID), when Sleep mode switched plans.
    pub plan_before: Option<String>,
    /// The plan Sleep mode switched to (Balanced).
    pub plan: Option<String>,
    pub settings: Vec<SettingChange>,
}

impl PowerChanges {
    pub fn is_empty(&self) -> bool {
        self.plan.is_none() && self.settings.is_empty()
    }

    /// Sleep mode turned CPU turbo off.
    pub fn turbo_off(&self) -> bool {
        self.settings.iter().any(|s| s.setting.eq_ignore_ascii_case(TURBO))
    }

    /// The CPU cap Sleep mode set (plugged-in value), if it set one.
    pub fn cpu_cap(&self) -> Option<u32> {
        self.settings
            .iter()
            .find(|s| s.setting.eq_ignore_ascii_case(MAX_STATE))
            .map(|s| s.set.0)
    }
}

/// Make the power changes for `strength`. `saved` is called after every
/// change so the caller can write the record to disk before the next one.
/// Problems (a setting Windows refused) are collected; the rest still runs.
pub fn apply<S: SystemOps + ?Sized>(
    sys: &S,
    strength: Strength,
    changes: &mut PowerChanges,
    problems: &mut Vec<String>,
    saved: &mut dyn FnMut(&PowerChanges),
) {
    let active = match sys.power_active_scheme() {
        Ok(a) => a,
        Err(e) => {
            problems.push(format!("Power plan: {e:#}"));
            return;
        }
    };
    let balanced = sys
        .power_list_schemes()
        .unwrap_or_default()
        .into_iter()
        .find(|s| s.guid.eq_ignore_ascii_case(BALANCED))
        .map(|s| s.guid);
    // Without a Balanced plan (some tuning scripts delete it) the settings
    // go on the active plan instead.
    let target = match balanced {
        Some(b) if !b.eq_ignore_ascii_case(&active) => match sys.power_set_active(&b) {
            Ok(()) => {
                changes.plan_before = Some(active);
                changes.plan = Some(b.clone());
                saved(changes);
                b
            }
            Err(e) => {
                problems.push(format!("Power plan: {e:#}"));
                active
            }
        },
        Some(b) => b,
        None => active,
    };

    set_setting(sys, &target, TURBO, |_| 0, changes, problems, saved);
    if strength == Strength::Stronger {
        // Never raises a cap that is already lower.
        set_setting(sys, &target, MAX_STATE, |v| v.min(STRONGER_CPU_CAP), changes, problems, saved);
    }
}

fn set_setting<S: SystemOps + ?Sized>(
    sys: &S,
    scheme: &str,
    setting: &str,
    want: impl Fn(u32) -> u32,
    changes: &mut PowerChanges,
    problems: &mut Vec<String>,
    saved: &mut dyn FnMut(&PowerChanges),
) {
    let before = match sys.power_get_setting(scheme, PROCESSOR, setting) {
        Ok(Some(v)) => v,
        // This PC's CPU driver doesn't offer the setting: nothing to change.
        Ok(None) => return,
        Err(e) => {
            problems.push(format!("{}: {e:#}", label(setting)));
            return;
        }
    };
    let set = (want(before.0), want(before.1));
    if set == before {
        return;
    }
    match sys.power_set_setting(scheme, PROCESSOR, setting, set.0, set.1) {
        Ok(()) => {
            changes.settings.push(SettingChange {
                scheme: scheme.to_string(),
                subgroup: PROCESSOR.to_string(),
                setting: setting.to_string(),
                before,
                set,
            });
            saved(changes);
        }
        Err(e) => problems.push(format!("{}: {e:#}", label(setting))),
    }
}

fn label(setting: &str) -> &'static str {
    if setting.eq_ignore_ascii_case(TURBO) {
        "CPU turbo"
    } else {
        "CPU speed cap"
    }
}

/// Put back what [`apply`] changed, newest first. Returns the problems.
pub fn restore<S: SystemOps + ?Sized>(sys: &S, changes: &PowerChanges) -> Vec<String> {
    let mut problems = Vec::new();
    for c in changes.settings.iter().rev() {
        match sys.power_get_setting(&c.scheme, &c.subgroup, &c.setting) {
            // Still what Sleep mode set: put the old value back.
            Ok(Some(now)) if now == c.set => {
                if let Err(e) = sys.power_set_setting(&c.scheme, &c.subgroup, &c.setting, c.before.0, c.before.1) {
                    problems.push(format!("{}: {e:#}", label(&c.setting)));
                }
            }
            // Changed since (by you or another app), or gone: leave it.
            Ok(_) => {}
            Err(e) => problems.push(format!("{}: {e:#}", label(&c.setting))),
        }
    }
    if let (Some(before), Some(ours)) = (&changes.plan_before, &changes.plan) {
        match sys.power_active_scheme() {
            Ok(active) if active.eq_ignore_ascii_case(ours) => {
                if let Err(e) = sys.power_set_active(before) {
                    problems.push(format!("Power plan: {e:#}"));
                }
            }
            // You picked another plan while Sleep mode was on: keep it.
            Ok(_) => {}
            Err(e) => problems.push(format!("Power plan: {e:#}")),
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use leantune_core::fake::{FakeSystem, HIGH};

    /// A desktop the way Autopilot leaves it: High performance active, turbo
    /// on (2 = aggressive) and full CPU speed on every plan.
    fn desktop() -> FakeSystem {
        let sys = FakeSystem::new();
        for plan in [BALANCED, HIGH] {
            sys.set_power_setting(plan, PROCESSOR, TURBO, 2, 2);
            sys.set_power_setting(plan, PROCESSOR, MAX_STATE, 100, 100);
        }
        sys.set_active_scheme(HIGH);
        sys
    }

    fn run(sys: &FakeSystem, strength: Strength) -> (PowerChanges, Vec<String>, usize) {
        let mut changes = PowerChanges::default();
        let mut problems = Vec::new();
        let mut saves = 0;
        apply(sys, strength, &mut changes, &mut problems, &mut |_| saves += 1);
        (changes, problems, saves)
    }

    #[test]
    fn gentle_switches_to_balanced_and_turns_turbo_off_then_undoes_exactly() {
        let sys = desktop();
        let before = sys.world();
        let (changes, problems, saves) = run(&sys, Strength::Gentle);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(sys.active_scheme(), BALANCED);
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, TURBO), Some((0, 0)));
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, MAX_STATE), Some((100, 100)), "gentle keeps full speed");
        assert_eq!(sys.power_setting(HIGH, PROCESSOR, TURBO), Some((2, 2)), "only the Balanced plan changes");
        assert!(changes.turbo_off());
        assert_eq!(changes.cpu_cap(), None);
        assert_eq!(saves, 2, "saved after the plan switch and after the setting");

        assert!(restore(&sys, &changes).is_empty());
        assert_eq!(sys.world(), before, "undo puts the PC back exactly");
    }

    #[test]
    fn stronger_also_caps_the_cpu_and_undoes_it() {
        let sys = desktop();
        let before = sys.world();
        let (changes, problems, _) = run(&sys, Strength::Stronger);
        assert!(problems.is_empty());
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, MAX_STATE), Some((70, 70)));
        assert_eq!(changes.cpu_cap(), Some(70));
        assert!(restore(&sys, &changes).is_empty());
        assert_eq!(sys.world(), before);
    }

    #[test]
    fn a_lower_cap_is_never_raised() {
        let sys = desktop();
        sys.set_power_setting(BALANCED, PROCESSOR, MAX_STATE, 50, 100);
        let (changes, _, _) = run(&sys, Strength::Stronger);
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, MAX_STATE), Some((50, 70)));
        assert_eq!(changes.cpu_cap(), Some(50));
    }

    #[test]
    fn already_on_balanced_leaves_the_plan_alone() {
        let sys = desktop();
        sys.set_active_scheme(BALANCED);
        let (changes, _, _) = run(&sys, Strength::Gentle);
        assert_eq!(changes.plan, None);
        assert!(changes.turbo_off());
        restore(&sys, &changes);
        assert_eq!(sys.active_scheme(), BALANCED);
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, TURBO), Some((2, 2)));
    }

    #[test]
    fn a_plan_you_picked_meanwhile_is_kept() {
        let sys = desktop();
        let (changes, _, _) = run(&sys, Strength::Gentle);
        sys.add_scheme("11111111-2222-3333-4444-555555555555", Some("Mine"));
        sys.set_active_scheme("11111111-2222-3333-4444-555555555555");
        assert!(restore(&sys, &changes).is_empty());
        assert_eq!(sys.active_scheme(), "11111111-2222-3333-4444-555555555555");
        // The setting Sleep mode changed still goes back.
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, TURBO), Some((2, 2)));
    }

    #[test]
    fn a_setting_changed_meanwhile_is_kept() {
        let sys = desktop();
        let (changes, _, _) = run(&sys, Strength::Gentle);
        sys.set_power_setting(BALANCED, PROCESSOR, TURBO, 1, 1);
        restore(&sys, &changes);
        assert_eq!(sys.power_setting(BALANCED, PROCESSOR, TURBO), Some((1, 1)));
        assert_eq!(sys.active_scheme(), HIGH, "the plan still goes back");
    }

    #[test]
    fn without_a_balanced_plan_the_active_plan_is_used() {
        let sys = FakeSystem::new();
        sys.add_scheme("aaaaaaaa-0000-0000-0000-000000000001", Some("Tuned"));
        sys.set_active_scheme("aaaaaaaa-0000-0000-0000-000000000001");
        sys.replace_world({
            let mut w = sys.world();
            w.schemes.retain(|s| s.guid != BALANCED);
            w
        });
        sys.set_power_setting("aaaaaaaa-0000-0000-0000-000000000001", PROCESSOR, TURBO, 1, 1);
        let before = sys.world();
        let (changes, problems, _) = run(&sys, Strength::Gentle);
        assert!(problems.is_empty());
        assert_eq!(changes.plan, None);
        assert_eq!(sys.power_setting("aaaaaaaa-0000-0000-0000-000000000001", PROCESSOR, TURBO), Some((0, 0)));
        restore(&sys, &changes);
        assert_eq!(sys.world(), before);
    }

    #[test]
    fn missing_settings_are_skipped_quietly() {
        let sys = FakeSystem::new();
        sys.set_active_scheme(HIGH);
        let (changes, problems, _) = run(&sys, Strength::Stronger);
        assert!(problems.is_empty(), "a CPU driver without turbo control is not a problem");
        assert!(changes.settings.is_empty());
        assert_eq!(changes.plan.as_deref(), Some(BALANCED));
    }

    #[test]
    fn a_refused_plan_switch_is_reported_and_the_rest_still_runs() {
        let sys = desktop();
        sys.fail_writes("power_set_active");
        let (changes, problems, _) = run(&sys, Strength::Gentle);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("Power plan"));
        assert_eq!(changes.plan, None);
        // Turbo went off on the plan that stayed active.
        assert_eq!(sys.power_setting(HIGH, PROCESSOR, TURBO), Some((0, 0)));
        sys.clear_failures();
        restore(&sys, &changes);
        assert_eq!(sys.power_setting(HIGH, PROCESSOR, TURBO), Some((2, 2)));
    }

    #[test]
    fn the_record_survives_a_round_trip_through_json() {
        let sys = desktop();
        let (changes, _, _) = run(&sys, Strength::Stronger);
        let json = serde_json::to_string(&changes).unwrap();
        let back: PowerChanges = serde_json::from_str(&json).unwrap();
        assert_eq!(back, changes);
        // A record from an older version (fields missing) still loads.
        let old: PowerChanges = serde_json::from_str("{}").unwrap();
        assert!(old.is_empty());
    }
}
