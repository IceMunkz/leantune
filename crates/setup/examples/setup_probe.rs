//! Read-only: this PC's drivers and where they come from (asks NVIDIA for
//! the newest driver if there's an NVIDIA card), installed winget apps and
//! display refresh rates. Changes nothing.
//! `cargo run -p leantune-setup --example setup_probe`
fn main() {
    let inv = leantune_setup::inventory().expect("inventory");
    println!("{:?}", inv.machine);
    let mut items = leantune_setup::sources(&inv);
    match leantune_setup::windows_update_drivers() {
        Ok(wu) => {
            let rest = leantune_setup::apply_windows_update(&mut items, wu);
            println!("windows update: {} other driver(s): {:?}", rest.len(), rest.iter().map(|w| &w.title).collect::<Vec<_>>());
        }
        Err(e) => println!("windows update failed: {e:#}"),
    }
    println!("amd graphics latest: {:?}", leantune_setup::amd_graphics_latest().map_err(|e| format!("{e:#}")));
    println!("amd chipset latest: {:?}", leantune_setup::amd_chipset_latest(&inv.machine.board_model).map_err(|e| format!("{e:#}")));
    for mut item in items {
        if item.device.hardware_id.to_uppercase().contains("VEN_10DE") && item.device.class == "display" {
            match leantune_setup::nvidia_latest(&item.device, inv.machine.laptop) {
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
                + &item.windows_update.map(|w| format!(" | Windows Update: {} {:?}", w.title, w.date)).unwrap_or_default()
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
