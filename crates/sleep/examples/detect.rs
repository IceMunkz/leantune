//! Prints what Sleep mode's activity detection sees right now:
//! `cargo run -p leantune-sleep --example detect`.

fn main() {
    let s = leantune_sleep::sample();
    println!("{} processes, {} windows, input idle {} s", s.processes.len(), s.windows.len(), s.input_idle_secs);
    for pid in &s.audible {
        let name = s.processes.iter().find(|(p, _)| p == pid).map(|(_, n)| n.as_str()).unwrap_or("?");
        println!("playing sound: {name} ({pid})");
    }
    println!("activity: {:?}", leantune_sleep::classify(&s, &[]));
}
