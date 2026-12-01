//! Read-only: this PC's drivers and where they come from (asks NVIDIA for
//! the newest driver if there's an NVIDIA card), installed winget apps and
//! display refresh rates. Changes nothing.
//! `cargo run -p leantune-setup --example setup_probe`
fn main() {
    let inv = leantune_setup::inventory().expect("inventory");
    println!("{:?}", inv.machine);
    for mut item in leantune_setup::sources(&inv) {
        if item.device.hardware_id.to_uppercase().contains("VEN_10DE") && item.device.class == "display" {
            match leantune_setup::nvidia_latest(&item.device) {
                Ok(l) => item.latest = l,
                Err(e) => println!("  nvidia lookup failed: {e:#}"),
            }
        }
        println!(
            "{:<9} {:<55} {:<16} {:?} -> {} ({})\n          {}",
            item.device.class,
            item.device.name,
            item.version,
            item.device.driver_date,
            item.source.name,
            item.source.url,
            item.latest.map(|l| format!("latest {} {:?} {}", l.version, l.date, l.download_url)).unwrap_or_default()
        );
    }
    println!("winget available: {}", leantune_setup::winget_available());
    let installed = leantune_setup::winget_installed().unwrap_or_default();
    for a in leantune_setup::builtin_apps().unwrap() {
        if installed.contains(&a.id.to_lowercase()) {
            println!("  installed: {}", a.name);
        }
    }
    for d in leantune_setup::displays() {
        println!("display {:?}", d);
    }
}
