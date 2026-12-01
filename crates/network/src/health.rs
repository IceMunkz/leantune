//! Health checks for the network stack and driver load.
//!
//! - [`diagnose_rss`]: Receive Side Scaling (RSS) spreads a network card's
//!   receive work over several CPUs. A third-party filter driver bound to
//!   the adapter (ExitLag's is a known one) can leave RSS "enabled" but not
//!   running: every packet is then processed on one core, usually CPU 0,
//!   and mouse/keyboard input queued on that core stutters during
//!   downloads and busy online games.
//! - [`diagnose_live`]: a short per-core sample of DPC and interrupt time,
//!   plus where each network card queues its DPCs.
//! - [`diagnose_links`]: wired adapters connected below 1 Gbps.
//!
//! Everything here is pure; `win.rs` gathers the inputs.

use std::collections::BTreeMap;

use leantune_core::model::{Finding, Fix, Severity};
use serde::{Deserialize, Serialize};

use crate::{Adapter, AdapterKind};

/// Catalog tweak that turns RSS on and starts it at CPU 2 (off CPU 0/1).
pub const RSS_TWEAK: &str = "network.rss_base_cpu";

/// Below this many network DPCs a second the live check has too little
/// traffic to judge where it lands.
pub const BUSY_NIC_DPCS: f64 = 300.0;

/// A core spending this much of its time in DPCs + interrupts is a problem.
/// (Heavy but well-spread traffic peaks around 20-25% per core; the
/// stutter case this check was written for sat at ~90% on CPU 0.)
pub const HOT_CORE_PCT: f64 = 35.0;
pub const SWAMPED_CORE_PCT: f64 = 60.0;

/// One protocol or filter bound to an adapter (`Get-NetAdapterBinding`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub component_id: String,
    pub display_name: String,
}

/// RSS state of one connected physical adapter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RssProbe {
    pub name: String,
    pub description: String,
    pub wifi: bool,
    /// The driver offers RSS at all.
    pub rss_supported: bool,
    /// RSS is switched on (driver setting).
    pub rss_enabled: bool,
    /// The runtime state could be read (needs administrator rights).
    pub readable: bool,
    pub base_processor: Option<u32>,
    pub queues: Option<u32>,
    /// CPUs in the RSS indirection table: where received packets are
    /// processed. Empty while RSS is enabled = RSS isn't actually running.
    pub processors: Vec<u32>,
    /// Bindings that are turned on.
    pub bindings: Vec<Binding>,
}

/// Filter drivers known to stop RSS from working, with a friendly name.
pub const KNOWN_RSS_BREAKERS: &[(&str, &str)] = &[("nt_ndextlag", "ExitLag")];

/// Microsoft's own bindings (TCP/IP, file sharing, QoS, Hyper-V, ...).
pub fn is_microsoft(component_id: &str) -> bool {
    let c = component_id.to_ascii_lowercase();
    c.starts_with("ms_") || c.starts_with("vms_")
}

/// Bindings that come from other vendors (VPNs, game routers, VM software,
/// packet capture, antivirus).
pub fn third_party(bindings: &[Binding]) -> Vec<&Binding> {
    bindings.iter().filter(|b| !is_microsoft(&b.component_id)).collect()
}

pub fn known_breaker(component_id: &str) -> Option<&'static str> {
    KNOWN_RSS_BREAKERS
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(component_id))
        .map(|(_, name)| *name)
}

fn cpu_list(cpus: &[u32]) -> String {
    cpus.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// RSS findings for every wired adapter whose state could be read.
pub fn diagnose_rss(probes: &[RssProbe], logical_cpus: u32) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in probes.iter().filter(|p| p.rss_supported && !p.wifi && p.readable) {
        let n = &p.name;
        if !p.rss_enabled {
            out.push(Finding {
                id: format!("rss_off:{n}"),
                severity: Severity::Medium,
                title: format!("Receive Side Scaling is turned off on {n}"),
                detail: "Without RSS every received packet is processed on a single CPU core. During downloads or busy online \
                         games that core gets swamped, and mouse and keyboard input handled on it stutters."
                    .into(),
                evidence: vec![format!("{}: RSS disabled in the driver", p.description)],
                fix: Some(Fix::Tweaks { ids: vec![RSS_TWEAK.into()] }),
                fix_label: Some("Turn on RSS".into()),
                caveat: Some("The adapter restarts to apply it (a few seconds offline), or it applies at the next restart.".into()),
            });
            continue;
        }
        if p.processors.is_empty() {
            let third = third_party(&p.bindings);
            let breakers: Vec<&Binding> = third.iter().copied().filter(|b| known_breaker(&b.component_id).is_some()).collect();
            let mut evidence = vec![format!(
                "{}: RSS is enabled{} but has no CPUs assigned",
                p.description,
                p.queues.map(|q| format!(" with {q} queues")).unwrap_or_default()
            )];
            if !third.is_empty() {
                evidence.push(format!(
                    "Third-party network filters attached: {}",
                    third.iter().map(|b| format!("{} ({})", b.display_name, b.component_id)).collect::<Vec<_>>().join(", ")
                ));
            }
            let (detail, fix, fix_label, caveat) = if !breakers.is_empty() {
                let names: Vec<&str> = breakers.iter().filter_map(|b| known_breaker(&b.component_id)).collect();
                let names = names.join(" and ");
                (
                    format!(
                        "The {names} network filter attached to this adapter stops RSS from running, so all network traffic is \
                         processed on one CPU core. While something downloads (or an online game is busy) that core is swamped \
                         and mouse input queued behind it stutters. Turning the filter off brings RSS back immediately."
                    ),
                    Some(Fix::Unbind {
                        adapter: n.clone(),
                        component_ids: breakers.iter().map(|b| b.component_id.clone()).collect(),
                    }),
                    Some(format!("Turn off the {names} filter")),
                    Some(format!(
                        "{names} may not route your games through its servers without its filter. If you need it, turn the \
                         filter back on from the Network page (Network filters) while you use it."
                    )),
                )
            } else if !third.is_empty() {
                (
                    "RSS is enabled but isn't running, so all network traffic is processed on one CPU core and input can stutter \
                     during downloads. A third-party network filter attached to the adapter is the usual cause. Turn them off one \
                     at a time on the Network page and run the health check again to find the culprit."
                        .into(),
                    Some(Fix::Open { page: "network".into() }),
                    Some("Review network filters".into()),
                    Some("Don't turn off filters that belong to your antivirus or a VPN you rely on.".into()),
                )
            } else {
                (
                    "RSS is enabled but isn't running, so all network traffic is processed on one CPU core. No third-party \
                     filter is attached, so the network driver is the likely cause: install the latest driver from the \
                     adapter or motherboard maker's website."
                        .into(),
                    None,
                    None,
                    None,
                )
            };
            out.push(Finding {
                id: format!("rss_broken:{n}"),
                severity: Severity::High,
                title: format!("RSS isn't working on {n}: all network traffic lands on one core"),
                detail,
                evidence,
                fix,
                fix_label,
                caveat,
            });
            continue;
        }
        if logical_cpus >= 4 && p.processors.contains(&0) {
            out.push(Finding {
                id: format!("rss_cpu0:{n}"),
                severity: Severity::Low,
                title: format!("{n} processes network traffic on CPU 0"),
                detail: "CPU 0 already handles most other drivers' work, including many USB controllers. Starting RSS at CPU 2 \
                         keeps network work off CPU 0 and its Hyper-Threading sibling, so downloads can't delay mouse input there."
                    .into(),
                evidence: vec![format!("RSS CPUs now: {}", cpu_list(&p.processors))],
                fix: Some(Fix::Tweaks { ids: vec![RSS_TWEAK.into()] }),
                fix_label: Some("Move RSS off CPU 0".into()),
                caveat: Some("The adapter restarts to apply it (a few seconds offline), or it applies at the next restart.".into()),
            });
        }
    }
    out
}

// ---- live sample -----------------------------------------------------------

/// Raw `Win32_PerfRawData_PerfOS_Processor` row (100 ns units).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CpuRaw {
    pub name: String,
    pub dpc: u64,
    pub interrupt: u64,
    pub ts: u64,
}

/// Raw `Win32_PerfRawData_Counters_PerProcessorNetworkInterfaceCardActivity`
/// row. `name` is "<cpu>, <adapter>" (or "Total, <adapter>" / "_Total").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NicRaw {
    pub name: String,
    pub dpcs: u64,
    pub packets: u64,
    pub ts: u64,
    pub freq: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RawSample {
    pub cpus: Vec<CpuRaw>,
    pub nics: Vec<NicRaw>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CpuLoad {
    pub cpu: u32,
    pub dpc_pct: f64,
    pub interrupt_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NicCpu {
    pub adapter: String,
    pub cpu: u32,
    pub dpcs_per_sec: f64,
    pub packets_per_sec: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveSample {
    pub seconds: f64,
    pub cpus: Vec<CpuLoad>,
    /// Per adapter and CPU, only where something happened.
    pub nic: Vec<NicCpu>,
}

/// Difference of a counter that may be 32-bit and wrap.
fn delta(before: u64, after: u64) -> u64 {
    if after >= before {
        after - before
    } else if before <= u64::from(u32::MAX) {
        after + (1u64 << 32) - before
    } else {
        0
    }
}

/// Turn two raw samples into per-core percentages and per-core NIC rates.
pub fn live_from_raw(before: &RawSample, after: &RawSample) -> LiveSample {
    let mut seconds = 0.0f64;
    let mut cpus = Vec::new();
    for a in &after.cpus {
        let (Ok(cpu), Some(b)) = (a.name.trim().parse::<u32>(), before.cpus.iter().find(|b| b.name == a.name)) else {
            continue;
        };
        let dt = a.ts.saturating_sub(b.ts);
        if dt == 0 {
            continue;
        }
        seconds = seconds.max(dt as f64 / 1e7);
        let pct = |x: u64, y: u64| (100.0 * delta(x, y) as f64 / dt as f64).clamp(0.0, 100.0);
        cpus.push(CpuLoad { cpu, dpc_pct: pct(b.dpc, a.dpc), interrupt_pct: pct(b.interrupt, a.interrupt) });
    }
    cpus.sort_by_key(|c| c.cpu);

    let mut nic = Vec::new();
    for a in &after.nics {
        let Some((cpu, adapter)) = a.name.split_once(',') else { continue };
        let Ok(cpu) = cpu.trim().parse::<u32>() else { continue };
        let Some(b) = before.nics.iter().find(|b| b.name == a.name) else { continue };
        let freq = if a.freq == 0 { 10_000_000 } else { a.freq };
        let secs = a.ts.saturating_sub(b.ts) as f64 / freq as f64;
        if secs <= 0.0 {
            continue;
        }
        let dpcs = delta(b.dpcs, a.dpcs) as f64 / secs;
        let packets = delta(b.packets, a.packets) as f64 / secs;
        if dpcs >= 1.0 || packets >= 1.0 {
            nic.push(NicCpu { adapter: adapter.trim().to_string(), cpu, dpcs_per_sec: dpcs, packets_per_sec: packets });
        }
    }
    nic.sort_by(|x, y| x.adapter.cmp(&y.adapter).then(x.cpu.cmp(&y.cpu)));
    LiveSample { seconds, cpus, nic }
}

/// Findings from a live sample: network work stuck on one core, and cores
/// buried in driver work.
pub fn diagnose_live(s: &LiveSample) -> Vec<Finding> {
    let mut out = Vec::new();
    let load = |cpu: u32| s.cpus.iter().find(|c| c.cpu == cpu).map(|c| c.dpc_pct + c.interrupt_pct).unwrap_or(0.0);

    let mut by_adapter: BTreeMap<&str, Vec<&NicCpu>> = BTreeMap::new();
    for n in &s.nic {
        by_adapter.entry(n.adapter.as_str()).or_default().push(n);
    }
    let mut busy_traffic = false;
    for (adapter, rows) in &by_adapter {
        let total: f64 = rows.iter().map(|r| r.dpcs_per_sec).sum();
        if total < BUSY_NIC_DPCS {
            continue;
        }
        busy_traffic = true;
        let top = rows.iter().max_by(|a, b| a.dpcs_per_sec.total_cmp(&b.dpcs_per_sec)).expect("non-empty");
        let share = top.dpcs_per_sec / total;
        if s.cpus.len() >= 2 && share >= 0.85 {
            let core = load(top.cpu);
            out.push(Finding {
                id: format!("nic_one_core:{adapter}"),
                severity: if core >= HOT_CORE_PCT { Severity::High } else { Severity::Medium },
                title: format!("All of {adapter}'s network work is on CPU {}", top.cpu),
                detail: "Right now one core handles nearly every packet this adapter receives. When traffic is heavy that core \
                         can't keep up and input handled on it (mouse, keyboard) stutters. See the RSS finding for the fix."
                    .into(),
                evidence: vec![
                    format!("CPU {}: {:.0} network DPCs/s ({:.0}% of the adapter's)", top.cpu, top.dpcs_per_sec, share * 100.0),
                    format!("CPU {} driver time: {:.0}%", top.cpu, core),
                ],
                fix: None,
                fix_label: None,
                caveat: None,
            });
        }
    }

    let mut hot: Vec<&CpuLoad> = s.cpus.iter().filter(|c| c.dpc_pct + c.interrupt_pct >= HOT_CORE_PCT).collect();
    hot.sort_by(|a, b| (b.dpc_pct + b.interrupt_pct).total_cmp(&(a.dpc_pct + a.interrupt_pct)));
    if let Some(worst) = hot.first() {
        let w = worst.dpc_pct + worst.interrupt_pct;
        out.push(Finding {
            id: "dpc_hot".into(),
            severity: if w >= SWAMPED_CORE_PCT { Severity::High } else { Severity::Medium },
            title: format!("CPU {} spends {w:.0}% of its time in driver work", worst.cpu),
            detail: "Drivers (network, storage, USB, audio, graphics) do their urgent work in interrupts and DPCs, which run \
                     ahead of every program. A core this busy delays everything queued on it, which feels like mouse stutter \
                     and frame-time spikes. If a network finding is shown above, that's the cause; otherwise check for driver \
                     updates and what was busy while the check ran."
                .into(),
            evidence: hot
                .iter()
                .take(4)
                .map(|c| format!("CPU {}: {:.0}% DPC, {:.0}% interrupts", c.cpu, c.dpc_pct, c.interrupt_pct))
                .collect(),
            fix: None,
            fix_label: None,
            caveat: None,
        });
    }

    if out.is_empty() {
        out.push(if busy_traffic {
            Finding {
                id: "live_ok".into(),
                severity: Severity::Info,
                title: "Driver work is spread out well".into(),
                detail: format!(
                    "Over {:.0} s of live network traffic no core was swamped by driver work.",
                    s.seconds.max(1.0)
                ),
                evidence: Vec::new(),
                fix: None,
                fix_label: None,
                caveat: None,
            }
        } else {
            Finding {
                id: "live_idle".into(),
                severity: Severity::Info,
                title: "Tip: run the check again during a download".into(),
                detail: "There was almost no network traffic while the check ran, so it couldn't see where downloads land. \
                         Start a big download (a game update works well) and press Check again to catch network stutter live."
                    .into(),
                evidence: Vec::new(),
                fix: None,
                fix_label: None,
                caveat: None,
            }
        });
    }
    out
}

/// Wired adapters linked slower than gigabit: usually a cable or port fault.
pub fn diagnose_links(adapters: &[Adapter]) -> Vec<Finding> {
    adapters
        .iter()
        .filter(|a| a.kind == AdapterKind::Ethernet && a.link_speed_bps > 0 && a.link_speed_bps < 1_000_000_000)
        .map(|a| Finding {
            id: format!("link_slow:{}", a.name),
            severity: Severity::Medium,
            title: format!("{} is connected at only {} Mbps", a.name, a.link_speed_bps / 1_000_000),
            detail: "Wired connections should link at 1 Gbps or more. 100 Mbps usually means a damaged or old cable (one with \
                     a broken pair), a loose plug, or a slow port on the router or switch. Try another cable and port."
                .into(),
            evidence: vec![format!("{}: {} Mbps link", a.description, a.link_speed_bps / 1_000_000)],
            fix: None,
            fix_label: None,
            caveat: Some("Some older routers and powerline adapters only have 100 Mbps ports.".into()),
        })
        .collect()
}

/// PowerShell single-quoted string literal (quotes doubled).
pub fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Names that are safe to pass to `Get/Set-NetAdapterBinding`.
pub fn valid_binding_arg(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(|c| c.is_control() || matches!(c, '*' | '?' | '[' | ']' | '`'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(id: &str, name: &str) -> Binding {
        Binding { component_id: id.into(), display_name: name.into() }
    }

    fn probe(processors: Vec<u32>, bindings: Vec<Binding>) -> RssProbe {
        RssProbe {
            name: "Ethernet 2".into(),
            description: "Realtek PCIe 5GbE Family Controller".into(),
            rss_supported: true,
            rss_enabled: true,
            readable: true,
            base_processor: Some(0),
            queues: Some(8),
            processors,
            bindings,
            ..Default::default()
        }
    }

    #[test]
    fn exitlag_breaking_rss_gets_an_unbind_fix() {
        let p = probe(vec![], vec![b("ms_tcpip", "IPv4"), b("oracle_VBoxNetLwf", "VirtualBox"), b("nt_ndextlag", "ExitLag LightWeight Filter")]);
        let f = diagnose_rss(&[p], 16);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::High);
        assert_eq!(
            f[0].fix,
            Some(Fix::Unbind { adapter: "Ethernet 2".into(), component_ids: vec!["nt_ndextlag".into()] }),
            "only the known culprit is unbound, not VirtualBox"
        );
        assert!(f[0].caveat.as_deref().unwrap().contains("ExitLag"));
    }

    #[test]
    fn unknown_filters_send_you_to_the_network_page() {
        let p = probe(vec![], vec![b("ms_tcpip", "IPv4"), b("acme_lwf", "Acme Filter")]);
        let f = diagnose_rss(&[p], 16);
        assert_eq!(f[0].fix, Some(Fix::Open { page: "network".into() }));
        let p = probe(vec![], vec![b("ms_tcpip", "IPv4")]);
        assert_eq!(diagnose_rss(&[p], 16)[0].fix, None, "driver problem: nothing to click");
    }

    #[test]
    fn working_rss_on_cpu0_suggests_the_tweak_only_with_enough_cores() {
        let p = probe(vec![0, 2, 4, 6], vec![]);
        let f = diagnose_rss(std::slice::from_ref(&p), 16);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].fix, Some(Fix::Tweaks { ids: vec![RSS_TWEAK.into()] }));
        assert!(diagnose_rss(&[p], 2).is_empty());
        assert!(diagnose_rss(&[probe(vec![2, 4, 6, 8], vec![])], 16).is_empty(), "healthy");
    }

    #[test]
    fn disabled_unreadable_and_wifi() {
        let mut off = probe(vec![], vec![]);
        off.rss_enabled = false;
        assert_eq!(diagnose_rss(&[off], 8)[0].id, "rss_off:Ethernet 2");
        let mut unreadable = probe(vec![], vec![]);
        unreadable.readable = false;
        assert!(diagnose_rss(&[unreadable], 8).is_empty(), "no admin = no guess");
        let mut wifi = probe(vec![], vec![]);
        wifi.wifi = true;
        assert!(diagnose_rss(&[wifi], 8).is_empty());
    }

    fn cpu(name: &str, dpc: u64, interrupt: u64, ts: u64) -> CpuRaw {
        CpuRaw { name: name.into(), dpc, interrupt, ts }
    }
    fn nicraw(name: &str, dpcs: u64, packets: u64, ts: u64) -> NicRaw {
        NicRaw { name: name.into(), dpcs, packets, ts, freq: 10_000_000 }
    }

    /// The real numbers from the stutter this was written for: CPU 0 at
    /// ~90% DPC time with every Realtek DPC on it.
    fn swamped() -> LiveSample {
        let t0 = 1_000_000_000;
        let t1 = t0 + 20_000_000; // 2 s
        let before = RawSample {
            cpus: vec![cpu("0", 0, 0, t0), cpu("1", 0, 0, t0), cpu("_Total", 0, 0, t0)],
            nics: vec![nicraw("0, Realtek PCIe 5GbE Family Controller", 4_294_967_000, 0, t0), nicraw("_Total", 0, 0, t0)],
        };
        let after = RawSample {
            cpus: vec![cpu("0", 18_000_000, 600_000, t1), cpu("1", 600_000, 0, t1), cpu("_Total", 1, 1, t1)],
            // 32-bit counter wrapped: 8_520 DPCs in 2 s.
            nics: vec![nicraw("0, Realtek PCIe 5GbE Family Controller", 8_224, 8_000, t1), nicraw("_Total", 1, 1, t1)],
        };
        live_from_raw(&before, &after)
    }

    #[test]
    fn live_maths() {
        let s = swamped();
        assert!((s.seconds - 2.0).abs() < 1e-9);
        assert_eq!(s.cpus.len(), 2, "_Total skipped");
        assert!((s.cpus[0].dpc_pct - 90.0).abs() < 1e-9);
        assert!((s.cpus[0].interrupt_pct - 3.0).abs() < 1e-9);
        assert_eq!(s.nic.len(), 1);
        assert_eq!(s.nic[0].cpu, 0);
        assert!((s.nic[0].dpcs_per_sec - 4260.0).abs() < 1e-6, "{}", s.nic[0].dpcs_per_sec);
    }

    #[test]
    fn live_flags_one_core_and_hot_core() {
        let f = diagnose_live(&swamped());
        let ids: Vec<&str> = f.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["nic_one_core:Realtek PCIe 5GbE Family Controller", "dpc_hot"]);
        assert!(f.iter().all(|x| x.severity == Severity::High));
    }

    #[test]
    fn live_spread_or_idle_is_info() {
        let spread = LiveSample {
            seconds: 2.0,
            cpus: (0..8).map(|c| CpuLoad { cpu: c, dpc_pct: 5.0, interrupt_pct: 1.0 }).collect(),
            nic: [2, 4, 6, 8].iter().map(|&c| NicCpu { adapter: "A".into(), cpu: c, dpcs_per_sec: 700.0, packets_per_sec: 1800.0 }).collect(),
        };
        assert_eq!(diagnose_live(&spread)[0].id, "live_ok");
        let idle = LiveSample { seconds: 2.0, cpus: spread.cpus.clone(), nic: vec![] };
        assert_eq!(diagnose_live(&idle)[0].id, "live_idle");
    }

    #[test]
    fn slow_links() {
        let a = |kind, bps| Adapter {
            id: "{x}".into(),
            name: "Ethernet".into(),
            description: "NIC".into(),
            kind,
            link_speed_bps: bps,
            ipv4: vec![],
            ipv6: vec![],
            gateways: vec![],
            dns_servers: vec![],
        };
        assert_eq!(diagnose_links(&[a(AdapterKind::Ethernet, 100_000_000)]).len(), 1);
        assert!(diagnose_links(&[a(AdapterKind::Ethernet, 1_000_000_000)]).is_empty());
        assert!(diagnose_links(&[a(AdapterKind::WiFi, 54_000_000)]).is_empty());
    }

    #[test]
    fn quoting() {
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert!(valid_binding_arg("Ethernet 2"));
        assert!(valid_binding_arg("nt_ndextlag"));
        assert!(!valid_binding_arg("*"), "wildcards would hit every adapter");
        assert!(!valid_binding_arg("a`b"));
        assert!(!valid_binding_arg(""));
    }
}
