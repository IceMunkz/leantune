//! Leantune doesn't overclock. Older versions could (GPU clock offsets and a
//! power limit, behind "Experimental features"), so at startup this puts
//! anything they left behind back to stock, once.

use crate::settings::settings_path;
use crate::state::{lock, AppState};

/// Reset overclocks made by an older version. Does nothing (and doesn't touch
/// the graphics driver) unless its overclocking switch was left on.
pub fn restore_once(st: &AppState) {
    if !st.settings().experimental {
        return;
    }
    if crate::autopilot::dry_run() {
        log::info!("gpu (dry run): would reset overclocked GPUs to stock");
        return;
    }
    let mut failed = false;
    for g in leantune_gpu::list().into_iter().filter(|g| g.oc_supported) {
        let stock = leantune_gpu::current(g.index).is_ok_and(|c| {
            c.core_offset_mhz == 0 && c.mem_offset_mhz == 0 && c.power_limit_pct.is_none_or(|p| p == 100)
        });
        if !stock {
            match leantune_gpu::reset(g.index) {
                Ok(()) => log::info!("{}: overclock from an older version reset to stock", g.name),
                Err(e) => {
                    failed = true;
                    log::warn!("{}: couldn't reset to stock: {e:#}", g.name);
                }
            }
        }
    }
    // Left on after a failure, so the next start tries again.
    if failed {
        return;
    }
    let mut s = lock(&st.settings);
    s.experimental = false;
    if let Err(e) = s.save(&settings_path()) {
        log::warn!("could not save settings: {e:#}");
    }
}

#[cfg(test)]
mod tests {
    /// Nothing in the app may set clocks or power limits, only reset them.
    #[test]
    fn the_app_never_overclocks() {
        let banned = concat!("leantune_gpu::", "apply");
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = f.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains(banned), "{} sets GPU clocks", path.display());
            }
        }
    }
}
