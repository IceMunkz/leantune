//! Network page: DNS switching with a backup, and QoS for games.
//!
//! - Before changing an adapter's DNS for the first time, its original
//!   setting (manual servers, or "" for automatic) is saved to
//!   `data_dir()/network-backup.json`. "Restore" (and the uninstaller) put
//!   that back.
//! - Game QoS keeps one DSCP 46 policy per game profile executable while the
//!   setting is on. It also applies the catalog tweak
//!   `network.qos_ignore_nla` (journaled, so History can undo it), and
//!   reverts it when QoS is turned off if Leantune applied it.
//! - Network filters: third-party filter drivers bound to an adapter (game
//!   routers like ExitLag, VM bridges, packet capture) can stop RSS from
//!   working. Turning one off records it in the same backup file first;
//!   "Turn back on" (and the uninstaller) re-enable it.
//! - `LEANTUNE_DRY_RUN=1`: DNS, QoS and filter changes are only logged.

use std::collections::BTreeMap;
use std::path::PathBuf;

use leantune_network::health::{self, Binding, RssProbe};
use leantune_network::{Adapter, DnsProvider, PROVIDERS};
use serde::{Deserialize, Serialize};

use crate::autopilot::dry_run;
use crate::state::AppState;

const NLA_TWEAK: &str = "network.qos_ignore_nla";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DnsBackup {
    pub name: String,
    /// Manual IPv4 DNS before Leantune changed it ("" = automatic).
    pub v4: String,
    pub v6: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Backup {
    #[serde(default)]
    dns: BTreeMap<String, DnsBackup>,
    /// Leantune applied `network.qos_ignore_nla` for game QoS.
    #[serde(default)]
    nla_by_qos: bool,
    /// Filter bindings Leantune turned off.
    #[serde(default)]
    filters: Vec<UnboundFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnboundFilter {
    pub adapter: String,
    pub component_id: String,
    pub display_name: String,
}

fn backup_path() -> PathBuf {
    leantune_core::data_dir().join("network-backup.json")
}

fn load() -> Backup {
    std::fs::read(backup_path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(b: &Backup) -> Result<(), String> {
    if b.dns.is_empty() && !b.nla_by_qos && b.filters.is_empty() {
        let _ = std::fs::remove_file(backup_path());
        return Ok(());
    }
    let json = serde_json::to_vec_pretty(b).map_err(|e| e.to_string())?;
    crate::settings::write_atomic(&backup_path(), &json).map_err(|e| format!("{e:#}"))
}

#[derive(Debug, Clone, Serialize)]
pub struct NetOverview {
    pub adapters: Vec<Adapter>,
    pub adapters_error: Option<String>,
    pub providers: Vec<DnsProvider>,
    /// Adapters whose DNS Leantune changed (and can restore).
    pub dns_changed: BTreeMap<String, DnsBackup>,
    /// Exe names that have a Leantune QoS policy right now.
    pub qos_policies: Vec<String>,
    pub qos_error: Option<String>,
    pub dry_run: bool,
}

pub fn overview() -> NetOverview {
    let (adapters, adapters_error) = match leantune_network::adapters() {
        Ok(a) => (a, None),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    };
    let (qos_policies, qos_error) = match leantune_network::qos_policies() {
        Ok(p) => (p, None),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    };
    NetOverview {
        adapters,
        adapters_error,
        providers: PROVIDERS.to_vec(),
        dns_changed: load().dns,
        qos_policies,
        qos_error,
        dry_run: dry_run(),
    }
}

/// Switch every connected adapter to `provider_id`'s servers. Returns the
/// adapter names changed.
pub fn apply_dns(provider_id: &str) -> Result<Vec<String>, String> {
    let p = leantune_network::provider(provider_id).ok_or("unknown DNS provider")?;
    let adapters = leantune_network::adapters().map_err(|e| format!("{e:#}"))?;
    if adapters.is_empty() {
        return Err("no connected network adapter".into());
    }
    let v4 = p.v4.join(",");
    let v6 = p.v6.join(",");
    if dry_run() {
        for a in &adapters {
            log::info!("network (dry run): would set {} DNS to {v4}", a.name);
        }
        return Ok(adapters.into_iter().map(|a| a.name).collect());
    }
    let mut backup = load();
    let mut changed = Vec::new();
    let mut errors = Vec::new();
    for a in &adapters {
        if !backup.dns.contains_key(&a.id) {
            match leantune_network::get_dns(&a.id) {
                Ok((old4, old6)) => {
                    backup.dns.insert(a.id.clone(), DnsBackup { name: a.name.clone(), v4: old4, v6: old6 });
                    save(&backup)?;
                }
                Err(e) => {
                    errors.push(format!("{}: couldn't read its DNS first, left alone: {e:#}", a.name));
                    continue;
                }
            }
        }
        match leantune_network::set_dns(&a.id, &v4, a.has_ipv6().then_some(v6.as_str())) {
            Ok(()) => {
                log::info!("network: {} DNS set to {}", a.name, p.name);
                changed.push(a.name.clone());
            }
            Err(e) => errors.push(format!("{}: {e:#}", a.name)),
        }
    }
    if changed.is_empty() {
        return Err(errors.join("; "));
    }
    for e in &errors {
        log::warn!("network: {e}");
    }
    Ok(changed)
}

/// Put every adapter's DNS back the way it was before Leantune changed it.
pub fn restore_dns() -> Result<Vec<String>, String> {
    let mut backup = load();
    if dry_run() {
        log::info!("network (dry run): would restore DNS on {} adapter(s)", backup.dns.len());
        return Ok(backup.dns.values().map(|b| b.name.clone()).collect());
    }
    let mut restored = Vec::new();
    let mut errors = Vec::new();
    for (id, b) in backup.dns.clone() {
        match leantune_network::set_dns(&id, &b.v4, Some(&b.v6)) {
            Ok(()) => {
                backup.dns.remove(&id);
                restored.push(b.name);
            }
            // An adapter that's gone (unplugged USB NIC) keeps its backup.
            Err(e) => errors.push(format!("{}: {e:#}", b.name)),
        }
    }
    save(&backup)?;
    if !errors.is_empty() && restored.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(restored)
}

fn profile_exes(st: &AppState) -> Vec<String> {
    let mut exes: Vec<String> = st
        .with_profiles(|p| p.list())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.enabled)
        .flat_map(|p| p.executables)
        .filter(|e| leantune_network::valid_exe(e))
        .collect();
    exes.sort_by_key(|e| e.to_lowercase());
    exes.dedup_by_key(|e| e.to_lowercase());
    exes
}

/// Make the QoS policies match the setting and the current game profiles.
pub fn sync_qos(st: &AppState) -> Result<(), String> {
    let on = st.settings().network.game_qos;
    let exes = if on { profile_exes(st) } else { Vec::new() };
    if dry_run() {
        log::info!("network (dry run): would set game QoS policies for {exes:?}");
        return Ok(());
    }
    leantune_network::set_game_qos(&exes).map_err(|e| format!("{e:#}"))?;
    let mut backup = load();
    if on && !backup.nla_by_qos {
        let applied = st
            .with_engine(|e| e.apply(&[NLA_TWEAK.to_string()]))?;
        if applied.succeeded.iter().any(|id| id == NLA_TWEAK) {
            backup.nla_by_qos = true;
            save(&backup)?;
        }
    } else if !on && backup.nla_by_qos {
        let _ = st.with_engine(|e| e.revert(&[NLA_TWEAK.to_string()]));
        backup.nla_by_qos = false;
        save(&backup)?;
    }
    log::info!("network: game QoS {} ({} game(s))", if on { "on" } else { "off" }, exes.len());
    Ok(())
}

// ---- network filters -------------------------------------------------------

/// Third-party filters on one connected adapter.
#[derive(Debug, Clone, Serialize)]
pub struct AdapterFilters {
    pub adapter: String,
    pub description: String,
    /// Turned on now.
    pub active: Vec<Binding>,
    /// Turned off by Leantune (can be turned back on).
    pub off_by_leantune: Vec<UnboundFilter>,
    /// Component ids among `active` known to stop RSS from working.
    pub known_breakers: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FiltersOverview {
    pub adapters: Vec<AdapterFilters>,
    /// Leantune turned these off on adapters that aren't connected now.
    pub off_elsewhere: Vec<UnboundFilter>,
    pub error: Option<String>,
    pub dry_run: bool,
}

pub fn filters_from(probes: &[RssProbe]) -> FiltersOverview {
    let backup = load();
    let mut adapters = Vec::new();
    for p in probes {
        let active: Vec<Binding> = health::third_party(&p.bindings).into_iter().cloned().collect();
        let off: Vec<UnboundFilter> = backup.filters.iter().filter(|f| f.adapter == p.name).cloned().collect();
        if active.is_empty() && off.is_empty() {
            continue;
        }
        let known_breakers = active
            .iter()
            .filter(|b| health::known_breaker(&b.component_id).is_some())
            .map(|b| b.component_id.clone())
            .collect();
        adapters.push(AdapterFilters {
            adapter: p.name.clone(),
            description: p.description.clone(),
            active,
            off_by_leantune: off,
            known_breakers,
        });
    }
    let off_elsewhere = backup.filters.iter().filter(|f| !probes.iter().any(|p| p.name == f.adapter)).cloned().collect();
    FiltersOverview { adapters, off_elsewhere, error: None, dry_run: dry_run() }
}

pub fn filters() -> FiltersOverview {
    match leantune_network::rss_probe() {
        Ok(p) => filters_from(&p),
        Err(e) => FiltersOverview {
            adapters: Vec::new(),
            off_elsewhere: load().filters,
            error: Some(format!("{e:#}")),
            dry_run: dry_run(),
        },
    }
}

/// Turn off `component_ids` on `adapter`, recording each one first.
/// Returns the display names turned off.
pub fn unbind(adapter: &str, component_ids: &[String]) -> Result<Vec<String>, String> {
    let probes = leantune_network::rss_probe().map_err(|e| format!("{e:#}"))?;
    let p = probes.iter().find(|p| p.name == adapter).ok_or_else(|| format!("{adapter} isn't connected"))?;
    let mut backup = load();
    let mut done = Vec::new();
    let mut errors = Vec::new();
    for id in component_ids {
        // Not in the list = already off.
        let Some(b) = p.bindings.iter().find(|b| b.component_id.eq_ignore_ascii_case(id)) else { continue };
        if health::is_microsoft(&b.component_id) {
            errors.push(format!("{}: Windows' own bindings are left alone here", b.display_name));
            continue;
        }
        if dry_run() {
            log::info!("network (dry run): would turn off {} on {adapter}", b.display_name);
            done.push(b.display_name.clone());
            continue;
        }
        let rec = UnboundFilter {
            adapter: adapter.to_string(),
            component_id: b.component_id.clone(),
            display_name: b.display_name.clone(),
        };
        if !backup.filters.contains(&rec) {
            backup.filters.push(rec.clone());
            save(&backup)?;
        }
        match leantune_network::set_binding(adapter, &b.component_id, false) {
            Ok(()) => {
                log::info!("network: turned off {} ({}) on {adapter}", b.display_name, b.component_id);
                done.push(b.display_name.clone());
            }
            Err(e) => {
                backup.filters.retain(|f| f != &rec);
                save(&backup)?;
                errors.push(format!("{}: {e:#}", b.display_name));
            }
        }
    }
    if done.is_empty() && !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(done)
}

/// Turn filters Leantune turned off back on: one (`component_id` set), all
/// on `adapter`, or every one (both None).
pub fn rebind(adapter: Option<&str>, component_id: Option<&str>) -> Result<Vec<String>, String> {
    let mut backup = load();
    let picked: Vec<UnboundFilter> = backup
        .filters
        .iter()
        .filter(|f| adapter.is_none_or(|a| f.adapter == a) && component_id.is_none_or(|c| f.component_id == c))
        .cloned()
        .collect();
    if dry_run() {
        for f in &picked {
            log::info!("network (dry run): would turn {} back on for {}", f.display_name, f.adapter);
        }
        return Ok(picked.into_iter().map(|f| f.display_name).collect());
    }
    let mut done = Vec::new();
    let mut errors = Vec::new();
    for f in picked {
        match leantune_network::set_binding(&f.adapter, &f.component_id, true) {
            Ok(()) => {
                log::info!("network: turned {} back on for {}", f.display_name, f.adapter);
                backup.filters.retain(|x| x != &f);
                done.push(f.display_name);
            }
            // Adapter not connected (unplugged USB NIC): keep the record.
            Err(e) => errors.push(format!("{} on {}: {e:#}", f.display_name, f.adapter)),
        }
    }
    save(&backup)?;
    if done.is_empty() && !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(done)
}

/// Uninstaller: restore DNS and filters, and remove Leantune's QoS policies.
pub fn undo_all() {
    if let Err(e) = restore_dns() {
        log::warn!("undo-all: DNS restore: {e}");
    }
    if let Err(e) = rebind(None, None) {
        log::warn!("undo-all: network filters: {e}");
    }
    if !dry_run() {
        if let Err(e) = leantune_network::set_game_qos(&[]) {
            log::warn!("undo-all: removing QoS policies: {e:#}");
        }
    }
}
