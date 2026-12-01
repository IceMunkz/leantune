//! Read-only: print the RSS probe, a 2 s live sample and the findings.
//! `cargo run -p leantune-network --example health_probe` (elevate for the
//! full RSS state).

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use leantune_network::health::*;
    let probes = leantune_network::rss_probe()?;
    println!("{probes:#?}");
    let cpus = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
    let live = leantune_network::live_sample(std::time::Duration::from_secs(2))?;
    println!("live over {:.1}s: {} cpus, nic rows {:?}", live.seconds, live.cpus.len(), live.nic);
    for f in diagnose_rss(&probes, cpus).iter().chain(diagnose_live(&live).iter()).chain(diagnose_links(&leantune_network::adapters()?).iter()) {
        println!("[{:?}] {}\n    {:?}\n    fix: {:?}", f.severity, f.title, f.evidence, f.fix);
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
