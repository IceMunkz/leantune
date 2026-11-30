//! Safety caps, limit intersection and validation. Pure logic, no hardware.

use crate::backend::{DriverCaps, PowerCaps, WritePlan};
use crate::{GpuSettings, OcLimits, Range};

/// Hard cap for the core clock offset, whatever the driver allows.
pub const HARD_CORE_OFFSET_MHZ: Range = Range { min: -500, max: 250 };
/// Hard cap for the memory clock offset, whatever the driver allows.
pub const HARD_MEM_OFFSET_MHZ: Range = Range { min: -1000, max: 1500 };

impl Range {
    pub fn contains(&self, v: i32) -> bool {
        v >= self.min && v <= self.max
    }

    /// Overlap of two ranges, or None if they don't overlap.
    pub fn intersect(&self, other: &Range) -> Option<Range> {
        let min = self.min.max(other.min);
        let max = self.max.min(other.max);
        (min <= max).then_some(Range { min, max })
    }

    /// The "nothing can change" range used for unsupported domains.
    pub const ZERO: Range = Range { min: 0, max: 0 };
}

fn fmt_signed(v: i32) -> String {
    if v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    }
}

fn fmt_range(r: &Range) -> String {
    format!("{}..{}", fmt_signed(r.min), fmt_signed(r.max))
}

/// Driver offset range ∩ hard cap. The result must contain 0 (stock), or
/// resetting would be impossible, so such a range counts as unsupported.
fn cap_offset(driver: Option<Range>, hard: Range, what: &str, notes: &mut Vec<String>) -> Option<Range> {
    let driver = driver?;
    match driver.intersect(&hard) {
        Some(r) if r.contains(0) && r != Range::ZERO => Some(r),
        Some(r) if r == Range::ZERO => {
            notes.push(format!("{what}: the driver allows no change (range 0..0)."));
            None
        }
        _ => {
            notes.push(format!(
                "{what}: the driver range {} MHz doesn't include stock (0) within Leantune's safety cap {} MHz.",
                fmt_range(&driver),
                fmt_range(&hard)
            ));
            None
        }
    }
}

/// Power limit range in percent of the default limit, from milliwatt caps.
pub fn power_pct_range(p: &PowerCaps) -> Option<Range> {
    if p.default_mw == 0 || p.min_mw > p.max_mw {
        return None;
    }
    let def = p.default_mw as u64;
    // ceil(min * 100 / def), floor(max * 100 / def)
    let min = (p.min_mw as u64 * 100).div_ceil(def);
    let max = p.max_mw as u64 * 100 / def;
    if min > max || max > i32::MAX as u64 {
        return None;
    }
    let r = Range { min: min as i32, max: max as i32 };
    (r.min < r.max).then_some(r)
}

/// Percent of default → milliwatts, clamped to the driver range.
pub fn pct_to_mw(p: &PowerCaps, pct: u32) -> u32 {
    let mw = p.default_mw as u64 * pct as u64 / 100;
    (mw.min(u32::MAX as u64) as u32).clamp(p.min_mw, p.max_mw)
}

/// Milliwatts → percent of default, rounded.
pub fn mw_to_pct(p: &PowerCaps, mw: u32) -> Option<u32> {
    if p.default_mw == 0 {
        return None;
    }
    Some(((mw as u64 * 100 + p.default_mw as u64 / 2) / p.default_mw as u64) as u32)
}

/// Result of intersecting what the driver reports with our caps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveLimits {
    pub core: Option<Range>,
    pub mem: Option<Range>,
    pub power_pct: Option<Range>,
    pub notes: Vec<String>,
}

impl EffectiveLimits {
    pub fn from_caps(caps: &DriverCaps) -> Self {
        let mut notes = caps.notes.clone();
        let core = cap_offset(caps.core_offset_mhz, HARD_CORE_OFFSET_MHZ, "Core offset", &mut notes);
        let mem = cap_offset(caps.mem_offset_mhz, HARD_MEM_OFFSET_MHZ, "Memory offset", &mut notes);
        let power_pct = match &caps.power {
            Some(p) => {
                let r = power_pct_range(p);
                if r.is_none() {
                    notes.push(format!(
                        "Power limit: the driver range {}..{} W (default {} W) allows no change.",
                        p.min_mw / 1000,
                        p.max_mw / 1000,
                        p.default_mw / 1000
                    ));
                }
                r
            }
            None => None,
        };
        EffectiveLimits { core, mem, power_pct, notes }
    }

    pub fn oc_supported(&self) -> bool {
        self.core.is_some() || self.mem.is_some() || self.power_pct.is_some()
    }

    pub fn to_oc_limits(&self) -> OcLimits {
        OcLimits {
            core_offset_mhz: self.core.unwrap_or(Range::ZERO),
            mem_offset_mhz: self.mem.unwrap_or(Range::ZERO),
            power_limit_pct: self.power_pct,
        }
    }

    pub fn reason(&self) -> Option<String> {
        (!self.notes.is_empty()).then(|| self.notes.join(" "))
    }
}

/// Check `settings` against the effective limits and turn it into a write
/// plan for the backend. Domains the GPU can't change are only accepted at
/// their stock value (0 offset / no power change) and are not written.
pub fn plan_apply(caps: &DriverCaps, settings: &GpuSettings) -> anyhow::Result<WritePlan> {
    let lim = EffectiveLimits::from_caps(caps);
    if !lim.oc_supported() {
        anyhow::bail!(
            "overclocking isn't supported on this GPU{}",
            lim.reason().map(|r| format!(": {r}")).unwrap_or_default()
        );
    }
    let core = check_offset("core", settings.core_offset_mhz, lim.core)?;
    let mem = check_offset("memory", settings.mem_offset_mhz, lim.mem)?;
    let power_mw = match settings.power_limit_pct {
        None => None,
        Some(pct) => {
            let (Some(range), Some(p)) = (lim.power_pct, caps.power.as_ref()) else {
                anyhow::bail!("this GPU's power limit can't be changed (requested {pct}%)");
            };
            if pct > i32::MAX as u32 || !range.contains(pct as i32) {
                anyhow::bail!(
                    "power limit {pct}% is outside the allowed range {}..{}%",
                    range.min,
                    range.max
                );
            }
            Some(pct_to_mw(p, pct))
        }
    };
    Ok(WritePlan { core_offset_mhz: core, mem_offset_mhz: mem, power_limit_mw: power_mw })
}

fn check_offset(what: &str, value: i32, range: Option<Range>) -> anyhow::Result<Option<i32>> {
    match range {
        Some(r) if r.contains(value) => Ok(Some(value)),
        Some(r) => anyhow::bail!(
            "{what} offset {} MHz is outside the allowed range {} MHz",
            fmt_signed(value),
            fmt_range(&r)
        ),
        None if value == 0 => Ok(None),
        None => anyhow::bail!("this GPU's {what} clock offset can't be changed (requested {} MHz)", fmt_signed(value)),
    }
}

/// Plan that puts every changeable domain back to stock.
pub fn plan_reset(caps: &DriverCaps) -> WritePlan {
    let lim = EffectiveLimits::from_caps(caps);
    WritePlan {
        core_offset_mhz: lim.core.map(|_| 0),
        mem_offset_mhz: lim.mem.map(|_| 0),
        power_limit_mw: match (&caps.power, lim.power_pct) {
            (Some(p), Some(_)) => Some(p.default_mw.clamp(p.min_mw, p.max_mw)),
            _ => None,
        },
    }
}
