//! Prints what Sleep mode's activity detection sees right now, and which
//! background apps it would put into efficiency mode (changes nothing):
//! `cargo run -p leantune-sleep --example detect`.

fn main() {
    let s = leantune_sleep::sample();
    println!("{} processes, {} windows, input idle {} s", s.processes.len(), s.windows.len(), s.input_idle_secs);
    for pid in &s.audible {
        let name = s.processes.iter().find(|(p, _)| p == pid).map(|(_, n)| n.as_str()).unwrap_or("?");
        println!("playing sound: {name} ({pid})");
    }
    println!("activity: {:?}", leantune_sleep::classify(&s, &[]));
    let eco = leantune_sleep::eco_candidates(&s.audible, &Default::default());
    let mut names: Vec<&str> = eco.iter().map(|(_, n)| n.as_str()).collect();
    names.dedup();
    println!("efficiency mode would take {} process(es): {}", eco.len(), names.join(", "));
}
