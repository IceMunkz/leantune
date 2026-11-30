//! Read-only probe of the real GPUs: prints list(), telemetry(i), current(i)
//! and the raw driver diagnostics. It never applies, resets or touches the
//! crash guard.
//!
//! cargo run -p leantune-gpu --example probe

fn main() {
    println!("== diagnostics (read-only) ==");
    println!("{}", leantune_gpu::diagnostics());

    println!("== list() ==");
    let gpus = leantune_gpu::list();
    println!("{}", serde_json::to_string_pretty(&gpus).unwrap_or_default());
    for g in &gpus {
        println!("== GPU {} ({}) ==", g.index, g.name);
        for _ in 0..2 {
            match leantune_gpu::telemetry(g.index) {
                Ok(t) => println!("telemetry: {}", serde_json::to_string(&t).unwrap_or_default()),
                Err(e) => println!("telemetry error: {e:#}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(1000));
        }
        match leantune_gpu::current(g.index) {
            Ok(s) => println!("current: {}", serde_json::to_string(&s).unwrap_or_default()),
            Err(e) => println!("current error: {e:#}"),
        }
    }
}
