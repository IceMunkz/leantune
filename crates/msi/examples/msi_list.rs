//! Read-only: lists devices with their MSI setting and current interrupt
//! mode. Changes nothing. `cargo run -p leantune-msi --example msi_list`
fn main() {
    let sys = leantune_core::WindowsSystem::new();
    for d in leantune_msi::list(&sys, &leantune_msi::allocated_irqs) {
        println!(
            "{:<9?} {:<10?} x{:<2} msi_setting={:?} limit={:?} prio={:?} locked={} {}",
            d.class, d.mode, d.interrupts, d.msi_setting, d.message_limit, d.priority, d.locked, d.name
        );
    }
}
