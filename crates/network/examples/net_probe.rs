//! Read-only checks: adapters, current DNS, pings, a DNS benchmark, Leantune
//! QoS policies, and a short (2 s per phase) bufferbloat run. Changes nothing.
//! `cargo run -p leantune-network --example net_probe`
use std::time::Duration;

fn main() {
    let adapters = leantune_network::adapters().unwrap_or_default();
    for a in &adapters {
        println!("{} [{:?}] {} Mbps ipv4={:?} v6={} gw={:?} dns={:?}", a.name, a.kind, a.link_speed_bps / 1_000_000, a.ipv4, a.ipv6.len(), a.gateways, a.dns_servers);
        println!("   static dns: {:?}", leantune_network::get_dns(&a.id));
    }
    let mut targets: Vec<(String, std::net::Ipv4Addr)> = Vec::new();
    if let Some(gw) = adapters.iter().flat_map(|a| a.gateways.iter()).find_map(|g| g.parse().ok()) {
        targets.push(("Router".into(), gw));
    }
    for (n, ip) in leantune_network::INTERNET_HOSTS {
        targets.push((n.to_string(), *ip));
    }
    for p in leantune_network::ping_many(&targets, 10, Duration::from_millis(100)) {
        println!("ping {:<22} avg {:?} jitter {:?} loss {}%", p.host, p.avg_ms.map(|v| (v * 10.0).round() / 10.0), p.jitter_ms.map(|v| (v * 10.0).round() / 10.0), p.loss_pct);
    }
    let current: Vec<String> = adapters.iter().flat_map(|a| a.dns_servers.clone()).collect();
    for r in leantune_network::dns_benchmark(&current) {
        println!("dns {:<32} {:<16} cached {:?} uncached {:?} fail {}/{}", r.name, r.server, r.cached_ms.map(|v| v.round()), r.uncached_ms.map(|v| v.round()), r.failures, r.queries);
    }
    println!("qos: {:?}", leantune_network::qos_policies());
    match leantune_network::bufferbloat_for(Duration::from_secs(2), Duration::from_secs(2)) {
        Ok(b) => println!("bloat {} idle {:?} down {:?} @ {:?} Mbps, up {:?} @ {:?} Mbps, {} MB used", b.grade, b.idle.latency_ms, b.download.latency_ms, b.download.mbps.map(|v| v.round()), b.upload.latency_ms, b.upload.mbps.map(|v| v.round()), b.data_bytes / 1_000_000),
        Err(e) => println!("bloat error: {e:#}"),
    }
}
