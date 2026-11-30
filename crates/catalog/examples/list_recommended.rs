//! Print every recommended tweak with its risk, evidence and actions (read-only).
//!
//!     cargo run -p leantune-catalog --example list_recommended

fn main() -> anyhow::Result<()> {
    let c = leantune_catalog::builtin()?;
    let mut n = 0;
    for t in c.tweaks.iter().filter(|t| t.recommended) {
        n += 1;
        let kinds: Vec<String> = t
            .actions
            .iter()
            .map(|a| serde_json::to_value(a).ok().and_then(|v| v["kind"].as_str().map(String::from)).unwrap_or_default())
            .collect();
        println!(
            "{:<48} {:?}/{:?} reboot={} reversible={} build={:?}-{:?} [{}]",
            t.id, t.risk, t.evidence, t.requires_reboot, t.is_reversible(), t.min_build, t.max_build, kinds.join(",")
        );
        if let Some(n) = &t.notes {
            println!("    notes: {n}");
        }
    }
    println!("\n{n} recommended of {}", c.tweaks.len());
    Ok(())
}
