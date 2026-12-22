//! Leantune desktop shell (Tauri v2).
//!
//! Normal launch opens the window. `--background` starts with only the tray
//! (and the game-profile watcher when background mode is on). See
//! `lifecycle.rs` for how windows and exit work. `--undo-all` and
//! `--purge-standby` run once without a window (cli.rs).

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autopilot;
mod autostart;
mod boost_rt;
mod cli;
mod commands;
mod frames_rt;
mod games_rt;
mod health;
mod health_rt;
mod lifecycle;
mod logger;
mod memory_rt;
mod msi_rt;
mod network_rt;
mod open_url;
mod profiles_rt;
mod respawn;
mod settings;
mod setup_rt;
mod sleep_rt;
mod startup_rt;
mod stock_clocks;
mod state;
mod sysinfo;

use std::sync::atomic::Ordering;

use tauri::{Manager, RunEvent};

use crate::state::AppState;

pub(crate) const BACKGROUND_FLAG: &str = "--background";

fn main() {
    logger::init();
    // Uninstaller: undo everything without starting the app (no window, no
    // tray, no single-instance hand-off).
    if std::env::args().skip(1).any(|a| a == cli::UNDO_ALL_FLAG) {
        std::process::exit(cli::undo_all());
    }
    if std::env::args().skip(1).any(|a| a == cli::REGISTER_STARTUP_FLAG) {
        std::process::exit(cli::register_startup());
    }
    if std::env::args().skip(1).any(|a| cli::PURGE_FLAGS.contains(&a.as_str())) {
        std::process::exit(cli::purge_standby());
    }
    // A tray replacement (see respawn.rs) waits for the process it replaces,
    // so the single-instance plugin below doesn't hand off to the old one.
    respawn::wait_for_predecessor();
    let background_launch = std::env::args().skip(1).any(|a| a == BACKGROUND_FLAG);

    let app = tauri::Builder::default()
        // Must be the first plugin. A second launch focuses (or opens) the
        // window, except a `--background` launch (e.g. the logon task).
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if !argv.iter().skip(1).any(|a| a == BACKGROUND_FLAG) {
                lifecycle::show_main_window_later(app);
            }
        }))
        .setup(move |app| {
            let handle = app.handle().clone();
            let (state, events_rx) = state::init();
            let background_enabled = state.settings().background_enabled;
            app.manage(state);

            profiles_rt::start_worker(handle.clone(), events_rx);
            if background_enabled {
                if let Err(e) = profiles_rt::start_watcher(&handle) {
                    log::error!("{e}");
                }
            }
            lifecycle::create_tray(&handle)?;
            // Runs its first pass right away if one is due, on its own thread.
            autopilot::start(&handle);
            memory_rt::start(&handle);
            // A Boost or Sleep mode cut short last time (Leantune killed, or
            // Windows restarted) is put back, then the activity check starts.
            std::thread::spawn(boost_rt::recover);
            sleep_rt::recover();
            sleep_rt::start_loop(&handle);
            let h = handle.clone();
            std::thread::spawn(move || stock_clocks::restore_once(&h.state()));
            if !background_launch {
                lifecycle::show_main_window(&handle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system_info,
            commands::get_catalog,
            commands::get_status,
            commands::plan_tweaks,
            commands::apply_tweaks,
            commands::revert_tweaks,
            commands::revert_all,
            commands::get_history,
            commands::cleanup_scan,
            commands::cleanup_run,
            commands::profiles_list,
            commands::profiles_save,
            commands::profiles_delete,
            commands::list_processes,
            commands::get_settings,
            commands::set_settings,
            commands::gpu_list,
            commands::gpu_telemetry,
            commands::open_url,
            commands::autopilot_status,
            commands::autopilot_run_now,
            commands::autopilot_undo,
            commands::memory_status,
            commands::memory_purge_now,
            commands::memory_measure_sleep,
            commands::boost_scan,
            commands::boost_status,
            commands::boost_start,
            commands::boost_stop,
            commands::sleep_status,
            commands::sleep_start,
            commands::sleep_stop,
            commands::net_overview,
            commands::net_ping_test,
            commands::net_bufferbloat,
            commands::net_dns_benchmark,
            commands::net_dns_apply,
            commands::net_dns_restore,
            commands::net_flush_dns,
            commands::memory_clean_now,
            commands::msi_list,
            commands::msi_set,
            commands::msi_restore,
            commands::startup_list,
            commands::startup_set,
            commands::startup_restore,
            commands::health_check,
            commands::setup_status,
            commands::setup_drivers,
            commands::setup_apps,
            commands::setup_install,
            commands::setup_displays,
            commands::setup_set_refresh,
            commands::setup_open,
            commands::games_list,
            commands::games_apply,
            commands::games_restore,
            commands::fps_apps,
            commands::fps_measure,
            commands::fps_cancel,
            commands::fps_busy,
            commands::fps_runs,
            commands::fps_delete,
            commands::fps_rename,
            commands::fps_compare,
            commands::net_filters,
            commands::net_filter_off,
            commands::net_filter_on,
            commands::health_scan,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Leantune");

    app.run(|app, event| match event {
        // `code == None`: the last window was closed (it is destroyed, not
        // hidden). Stay in the tray only when background mode is on: by
        // handing over to a fresh ~4 MB tray process if nothing is in
        // progress (respawn.rs), otherwise by keeping this one alive.
        // `Some(_)`: an explicit `exit` (tray "Quit"), never prevented.
        RunEvent::ExitRequested { code, api, .. } => {
            if code.is_none() {
                let st = app.state::<AppState>();
                if !st.quitting.load(Ordering::SeqCst)
                    && st.settings().background_enabled
                    && !respawn::spawn_replacement(&st)
                {
                    api.prevent_exit();
                }
            }
        }
        RunEvent::Exit => lifecycle::shutdown(app),
        _ => {}
    });
}
