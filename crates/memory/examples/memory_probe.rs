//! Read-only probe: prints memory stats, timer resolution and Sleep(1)
//! accuracy before and while holding 0.5 ms. Changes nothing lasting (the
//! timer request ends when this exits). `cargo run -p leantune-memory --example memory_probe`
fn main() {
    println!("stats: {:?}", leantune_memory::stats());
    println!("timer: {:?}", leantune_memory::timer_resolution());
    println!("sleep before: {:?}", leantune_memory::measure_sleep(50));
    println!("request 0.5ms -> {:?}", leantune_memory::request_timer_resolution(5000));
    println!("timer: {:?}", leantune_memory::timer_resolution());
    println!("sleep while held: {:?}", leantune_memory::measure_sleep(50));
    leantune_memory::release_timer_resolution();
}
