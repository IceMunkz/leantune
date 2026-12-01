//! Health check: look for settings and driver problems that cost
//! performance or cause stutter, each with a one-click fix where there is a
//! safe one.
//!
//! Checks (read-only; nothing changes until a fix is pressed):
//! - Network RSS: off, enabled-but-not-running (usually a third-party filter
//!   driver such as ExitLag's), or running on CPU 0.
//! - A live 2 s sample of per-core driver time (DPC + interrupts) and where
//!   each network card queues its work.
//! - Wired adapters linked below 1 Gbps.
//! - Graphics, network and USB controllers stuck on line-based interrupts.
//! - Safe recommended tweaks that aren't applied yet.
//!
//! Fixes go through the existing, undoable paths: catalog tweaks (journaled,
//! review dialog), and network filter unbinding (backed up in network_rt).

use std::time::Duration;

use leantune_core::model::{DeviceClass, Finding, Fix, Severity, TweakStatus};
use leantune_msi::IrqMode;
use leantune_network::health;
use serde::Serialize;

use crate::network_rt::FiltersOverview;
use crate::state::AppState;

const LIVE_FOR: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Serialize)]
pub struct HealthReport {
    /// Most severe first.
    pub findings: Vec<Finding>,
    pub is_admin: bool,
    /// Length of the live sample (0 if it failed).
    pub live_seconds: f64,
    /// Network filters on connected adapters, and those Leantune turned off.
    pub filters: FiltersOverview,
    /// Checks that couldn't run, with why.
    pub errors: Vec<String>,
}

fn logical_cpus() -> u32 {
    std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1)
}

pub fn scan(st: &AppState) -> HealthReport {
    let is_admin = leantune_core::is_elevated();
    let mut errors = Vec::new();
    let mut findings = Vec::new();

    // The live sample sleeps for 2 s: run the other probes meanwhile.
    let live = std::thread::spawn(|| leantune_network::live_sample(LIVE_FOR));
    let probes = leantune_network::rss_probe();
    let adapters = leantune_network::adapters();
    let msi = crate::msi_rt::overview();

    let filters = match &probes {
        Ok(p) => {
            findings.extend(health::diagnose_rss(p, logical_cpus()));
            crate::network_rt::filters_from(p)
        }
        Err(e) => {
            errors.push(format!("Network adapters (RSS): {e:#}"));
            crate::network_rt::filters()
        }
    };
    match &adapters {
        Ok(a) => findings.extend(health::diagnose_links(a)),
        Err(e) => errors.push(format!("Network links: {e:#}")),
    }

    let stuck: Vec<&leantune_msi::MsiDevice> = msi
        .devices
        .iter()
        .filter(|d| {
            d.mode == IrqMode::LineBased && !d.locked && matches!(d.class, DeviceClass::Display | DeviceClass::Net | DeviceClass::Usb)
        })
        .collect();
    if !stuck.is_empty() {
        findings.push(Finding {
            id: "msi_line_based".into(),
            severity: Severity::Low,
            title: format!(
                "{} {} still use{} line-based interrupts",
                stuck.len(),
                if stuck.len() == 1 { "controller" } else { "controllers" },
                if stuck.len() == 1 { "s" } else { "" }
            ),
            detail: "Graphics, network and USB controllers normally use Message Signaled Interrupts (MSI), which don't share a \
                     line with other devices and are handled with less delay. These are still on the old line-based kind."
                .into(),
            evidence: stuck.iter().map(|d| d.name.clone()).collect(),
            fix: Some(Fix::Open { page: "msi".into() }),
            fix_label: Some("Review on the MSI page".into()),
            caveat: Some("Takes effect after a restart; each change can be restored on that page.".into()),
        });
    }

    // Safe recommended tweaks not applied yet (the Autopilot set).
    let pending = st.with_engine(|e| {
        leantune_catalog::autopilot_tweaks(e.catalog(), leantune_core::os_build(), crate::autopilot::has_battery())
            .into_iter()
            .filter(|id| e.status(id) != TweakStatus::Applied && e.status(id) != TweakStatus::Unsupported)
            .collect::<Vec<_>>()
    });
    match pending {
        Ok(ids) if !ids.is_empty() => findings.push(Finding {
            id: "recommended_pending".into(),
            severity: Severity::Low,
            title: format!("{} safe recommended {} not applied yet", ids.len(), if ids.len() == 1 { "setting is" } else { "settings are" }),
            detail: "These are the low-risk, well-supported Windows settings Leantune recommends for every PC (the same set \
                     Automatic maintenance keeps applied). Each one is backed up first and can be undone from History."
                .into(),
            evidence: Vec::new(),
            fix: Some(Fix::Tweaks { ids }),
            fix_label: Some("Review and apply".into()),
            caveat: None,
        }),
        Ok(_) => {}
        Err(e) => errors.push(format!("Tweak status: {e}")),
    }

    let live = live.join().map_err(|_| anyhow::anyhow!("panicked")).and_then(|r| r);
    let live_seconds = match live {
        Ok(s) => {
            findings.extend(health::diagnose_live(&s));
            s.seconds
        }
        Err(e) => {
            errors.push(format!("Live driver check: {e:#}"));
            0.0
        }
    };

    // A tweak fix that's already applied is waiting for a restart.
    let _ = st.with_engine(|e| {
        for f in &mut findings {
            if let Some(Fix::Tweaks { ids }) = &f.fix {
                if !ids.is_empty() && ids.iter().all(|id| e.status(id) == TweakStatus::Applied) {
                    f.severity = Severity::Info;
                    f.title = format!("{} (fix applied: restart to finish)", f.title);
                    f.fix = None;
                    f.fix_label = None;
                }
            }
        }
    });

    if !is_admin {
        findings.push(Finding {
            id: "not_admin".into(),
            severity: Severity::Info,
            title: "Run Leantune as administrator for the full check".into(),
            detail: "Without administrator rights Windows hides the network adapters' RSS state, so those checks were skipped."
                .into(),
            evidence: Vec::new(),
            fix: None,
            fix_label: None,
            caveat: None,
        });
    }

    findings.sort_by_key(|f| f.severity);
    log::info!(
        "health: {} finding(s) ({} high), {} error(s)",
        findings.len(),
        findings.iter().filter(|f| f.severity == Severity::High).count(),
        errors.len()
    );
    HealthReport { findings, is_admin, live_seconds, filters, errors }
}
