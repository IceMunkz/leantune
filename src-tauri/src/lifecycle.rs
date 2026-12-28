//! Window, tray and process lifecycle.
//!
//! - The WebView window is created on demand and destroyed (not hidden) when
//!   closed, so a closed window costs no WebView memory.
//! - When the last window closes, the process exits unless background mode is
//!   on (see `ExitRequested` in main.rs); then only the tray (and the
//!   game-profile watcher) stays.
//! - Tray "Quit" always exits.

use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::state::{guarded, lock, AppState};

pub const MAIN_WINDOW: &str = "main";

/// Serialises get-or-create so two quick tray clicks can't race.
static WINDOW_LOCK: Mutex<()> = Mutex::new(());

/// Focus the main window, creating it if needed. Must not be called from a
/// synchronous event handler on the main thread (WebView2 creation would
/// deadlock); use [`show_main_window_later`] there.
pub fn show_main_window(app: &AppHandle) {
    let _guard = lock(&WINDOW_LOCK);
    if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let on_top = app.state::<AppState>().settings().always_on_top;
    let built = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
        .title("Leantune")
        .always_on_top(on_top)
        .inner_size(1120.0, 740.0)
        .min_inner_size(820.0, 560.0)
        .center()
        .focused(true)
        .build();
    match built {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => log::error!("could not create the window: {e}"),
    }
}

/// Same as [`show_main_window`], from a worker thread.
pub fn show_main_window_later(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || show_main_window(&app));
}

/// The tray's Sleep mode item, relabelled when Sleep mode turns on or off.
static SLEEP_ITEM: OnceLock<MenuItem<tauri::Wry>> = OnceLock::new();

const SLEEP_ON_LABEL: &str = "Sleep mode (quiet, for movies)";
const SLEEP_OFF_LABEL: &str = "Turn off Sleep mode";

/// Tray tooltip and Sleep mode item, from what's on right now.
pub fn refresh_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    let sleeping = st.sleep.is_active() == Some(true);
    let text = if sleeping {
        "Leantune: Sleep mode on"
    } else if st.settings().autopilot {
        "Leantune: Autopilot on"
    } else {
        "Leantune"
    };
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(text));
    }
    if let Some(item) = SLEEP_ITEM.get() {
        let _ = item.set_text(if sleeping { SLEEP_OFF_LABEL } else { SLEEP_ON_LABEL });
    }
}

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Leantune", true, None::<&str>)?;
    let sleep = MenuItem::with_id(app, "sleep", SLEEP_ON_LABEL, true, None::<&str>)?;
    let clean = MenuItem::with_id(app, "clean", "Clean memory now", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &sleep, &clean, &quit])?;
    let _ = SLEEP_ITEM.set(sleep);

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Leantune")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window_later(app),
            "sleep" => {
                let app = app.clone();
                std::thread::spawn(move || crate::sleep_rt::toggle_from_tray(&app));
            }
            "clean" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let st = app.state::<AppState>();
                    if let Err(e) = crate::memory_rt::clean_now(&st) {
                        log::warn!("tray clean: {e}");
                    }
                });
            }
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window_later(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    // The tray manager keeps the icon alive; the handle can be dropped.
    builder.build(app)?;
    Ok(())
}

pub fn quit_app(app: &AppHandle) {
    app.state::<AppState>().quitting.store(true, Ordering::SeqCst);
    app.exit(0);
}

/// Called once from `RunEvent::Exit`: stop the watcher, undo active game
/// profiles (tweaks and GPU), Sleep mode and Boost, drop the timer resolution
/// request, then clear
/// the GPU crash guard.
pub fn shutdown(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.shut_down.swap(true, Ordering::SeqCst) {
        return;
    }
    let watcher = lock(&st.watcher).take();
    if let Some(w) = watcher {
        guarded("stop watcher", || w.stop());
    }
    crate::profiles_rt::deactivate_all(&st);
    crate::sleep_rt::shutdown(&st);
    crate::boost_rt::end_all(&st);
    crate::memory_rt::notify(&st);
    leantune_memory::release_timer_resolution();
    guarded("gpu crash guard clear", leantune_gpu::crash_guard_clear);
}
