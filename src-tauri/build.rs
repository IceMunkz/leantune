//! Embeds the requireAdministrator manifest and registers the app commands so
//! the capability file can allow exactly these (nothing else is reachable
//! from the WebView).

/// Every `#[tauri::command]` in `src/commands.rs`. Keep in sync with
/// `generate_handler!` in `main.rs` and `capabilities/main.json`.
const COMMANDS: &[&str] = &[
    "system_info",
    "get_catalog",
    "get_status",
    "plan_tweaks",
    "apply_tweaks",
    "revert_tweaks",
    "revert_all",
    "get_history",
    "cleanup_scan",
    "cleanup_run",
    "profiles_list",
    "profiles_save",
    "profiles_delete",
    "list_processes",
    "get_settings",
    "set_settings",
    "gpu_list",
    "gpu_telemetry",
    "gpu_current",
    "gpu_apply",
    "gpu_reset",
    "open_url",
    "autopilot_status",
    "autopilot_run_now",
    "autopilot_undo",
    "memory_status",
    "memory_purge_now",
    "memory_measure_sleep",
    "boost_scan",
    "boost_status",
    "boost_start",
    "boost_stop",
    "net_overview",
    "net_ping_test",
    "net_bufferbloat",
    "net_dns_benchmark",
    "net_dns_apply",
    "net_dns_restore",
    "net_flush_dns",
    "memory_clean_now",
    "msi_list",
    "msi_set",
    "msi_restore",
];

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-env-changed=LEANTUNE_AS_INVOKER");
    // Dev only: `LEANTUNE_AS_INVOKER=1` builds a copy that runs without admin,
    // so it can be tested and driven from a normal shell. Combine with
    // `--config src-tauri/tauri.dev-unelevated.conf.json` (own identifier, so it
    // doesn't hand off to an installed, elevated instance). Applying tweaks
    // fails in such a build; reading status works.
    let mut manifest = include_str!("app.manifest").to_string();
    if std::env::var_os("LEANTUNE_AS_INVOKER").is_some() {
        manifest = manifest.replace("requireAdministrator", "asInvoker");
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(windows)
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attributes).expect("tauri-build failed");
}
