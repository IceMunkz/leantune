//! Read-only: time `Engine::status` for every built-in tweak on this machine.
//! Uses a journal path in the temp dir, so the real journal is never touched.
//!
//!     cargo run --release -p leantune-catalog --example status_timing

use std::time::Instant;

use leantune_core::{Action, Engine, WindowsSystem};

fn kind(a: &Action) -> &'static str {
    match a {
        Action::Registry { .. } => "registry",
        Action::RegistryDelete { .. } => "registry_delete",
        Action::Service { .. } => "service",
        Action::ScheduledTask { .. } => "scheduled_task",
        Action::Bcdedit { .. } => "bcdedit",
        Action::PowerScheme { .. } => "power_scheme",
        Action::PowercfgSetting { .. } => "powercfg_setting",
        Action::DeviceRegistry { .. } => "device_registry",
        Action::Command { program, check, .. } => {
            if check.is_some() {
                if program == "powershell" { "command+check(powershell)" } else { "command+check" }
            } else {
                "command"
            }
        }
        Action::AppxRemove { .. } => "appx_remove",
    }
}

fn main() -> anyhow::Result<()> {
    let catalog = leantune_catalog::builtin()?;
    let journal = std::env::temp_dir().join("leantune-status-timing-journal.json");
    let _ = std::fs::remove_file(&journal);
    let engine = Engine::new(WindowsSystem::new(), catalog.clone(), journal)?;

    let total = Instant::now();
    let mut rows = Vec::new();
    let mut by_kind: std::collections::BTreeMap<&str, (u32, f64)> = Default::default();
    for t in &catalog.tweaks {
        let s = Instant::now();
        let st = engine.status(&t.id);
        let ms = s.elapsed().as_secs_f64() * 1000.0;
        let kinds: Vec<&str> = t.actions.iter().map(kind).collect();
        for k in &kinds {
            let e = by_kind.entry(k).or_default();
            e.0 += 1;
            e.1 += ms / kinds.len().max(1) as f64;
        }
        rows.push((ms, t.id.clone(), format!("{st:?}"), kinds.join(",")));
    }
    let total_ms = total.elapsed().as_secs_f64() * 1000.0;

    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("status for {} tweaks: {:.0} ms total\n", rows.len(), total_ms);
    println!("slowest:");
    for (ms, id, st, kinds) in rows.iter().take(20) {
        println!("{ms:8.1} ms  {id:<50} {st:<11} {kinds}");
    }
    println!("\nby action kind (count, approx ms):");
    for (k, (n, ms)) in by_kind {
        println!("  {k:<28} {n:4}  {ms:8.0} ms");
    }
    Ok(())
}
