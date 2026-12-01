//! Read-only: print the planned changes for the given tweak ids on this
//! machine. Uses a journal in the temp dir; nothing is applied.
//!
//!     cargo run -p leantune-catalog --example plan_ids -- network.disable_nagle
use leantune_core::{Engine, WindowsSystem};

fn main() {
    let ids: Vec<String> = std::env::args().skip(1).collect();
    let journal = std::env::temp_dir().join(format!("leantune-plan-{}.json", std::process::id()));
    let e = Engine::new(WindowsSystem::new(), leantune_catalog::builtin().expect("catalog"), journal.clone()).expect("engine");
    for id in &ids {
        println!("{id}: {:?}", e.status(id));
    }
    match e.plan(&ids) {
        Ok(p) => p.iter().for_each(|c| println!("  {}", c.description)),
        Err(err) => println!("plan failed: {err:#}"),
    }
    let _ = std::fs::remove_file(journal);
}
