//! Lists startup entries with their on/off state. Only reads.
//! `cargo run -p leantune-startup --example startup_list`
fn main() {
    let sys = leantune_core::WindowsSystem::new();
    let items = leantune_startup::list(&sys, &leantune_startup::folder_entries(), &leantune_startup::describe);
    for i in items {
        let info = i.info.as_ref();
        println!(
            "{:<4} {:<28} {:<14} keep={:<12} locked={:<5} publisher={:?} exists={:?}\n       {}",
            if i.enabled { "on" } else { "OFF" },
            i.name,
            format!("{:?}", i.source),
            format!("{:?}", i.keep),
            i.locked,
            info.and_then(|f| f.publisher.clone()),
            info.map(|f| f.exists),
            i.command
        );
    }
}
