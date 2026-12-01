//! Read-only: prints what Boost would pick on this PC. Closes and stops
//! nothing. `cargo run -p leantune-boost --example boost_scan`
use std::collections::HashSet;

fn main() {
    let apps = leantune_boost::scan_apps(&HashSet::new());
    println!("== apps ({}) ==", apps.len());
    for a in &apps {
        let state = match (a.protected, a.default_selected()) {
            (Some(p), _) => format!("keep: {p:?}"),
            (None, true) => "CLOSE".to_string(),
            (None, false) => if a.has_window { "keep: has a window".into() } else { "keep: usually kept".into() },
        };
        println!("{:>8.1} MB  {:<36} {:>3} procs  {}", a.private_bytes as f64 / 1048576.0, a.name, a.pids.len(), state);
    }
    let closing: HashSet<String> = apps.iter().filter(|a| a.default_selected()).map(|a| a.key.clone()).collect();
    let eco: Vec<&str> = leantune_boost::throttle_candidates(&apps, &closing).iter().map(|a| a.name.as_str()).collect();
    println!("== efficiency mode while boosting ({}) == {}", eco.len(), eco.join(", "));
    let svcs = leantune_boost::scan_services();
    println!("== services ({}) ==", svcs.len());
    for s in &svcs {
        if s.accepts_stop {
            println!("  {:<40} {:?}", s.name, s.class);
        }
    }
}
