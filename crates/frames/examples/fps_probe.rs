//! Lists the programs drawing frames now, then measures the busiest one for
//! a few seconds. Only reads. Needs an elevated shell.
//! `cargo run -p leantune-frames --example fps_probe [seconds]`
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5);
    let drawing = match leantune_frames::probe(Duration::from_secs(2)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("probe failed: {e:#}");
            std::process::exit(1);
        }
    };
    for d in &drawing {
        println!("{:>7} {:<32} {:>7.1} fps  {:?}", d.pid, d.name, d.fps, d.api);
    }
    let Some(top) = drawing.first() else {
        println!("nothing is drawing frames");
        return;
    };
    println!("measuring {} ({}) for {secs} s...", top.name, top.pid);
    let (frames, ended) = leantune_frames::capture(top.pid, Duration::from_secs(secs), &AtomicBool::new(false)).expect("capture");
    println!("ended: {ended:?}, {} presents", frames.len());
    match leantune_frames::analyze(&frames) {
        Some(s) => println!(
            "avg {:.1} fps, 1% low {:.1}, 0.1% low {:.1}, median {:.2} ms, p99 {:.2} ms, max {:.2} ms, stutters {}, vsync {}",
            s.avg_fps, s.low1_fps, s.low01_fps, s.median_ms, s.p99_ms, s.max_ms, s.stutters, s.vsync
        ),
        None => println!("too few frames"),
    }
}
