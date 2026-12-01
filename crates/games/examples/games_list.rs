//! Lists the supported games found on this PC with their current and
//! "Highest FPS" values. Only reads.
//! `cargo run -p leantune-games --example games_list`
fn main() {
    let defs = leantune_games::builtin().expect("games.toml");
    for f in leantune_games::find(&defs, &leantune_games::OsEnv) {
        let text = std::fs::read_to_string(&f.path).unwrap_or_default();
        let states = leantune_games::read_settings(&f, &text);
        println!("{} ({} of {} settings) {}", f.name, states.len(), f.settings.len(), f.path.display());
        for s in states {
            println!("    {:<28} {:>10} -> {:<8}{}", s.label, s.current, s.target, if s.at_target { " (already)" } else { "" });
        }
    }
}
