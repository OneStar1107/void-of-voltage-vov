mod commands;
mod panel;
mod taskbar;
mod tray;

use std::sync::Mutex;

use vov_core::StateStore;

pub struct AppState {
    pub store: Mutex<StateStore>,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut store = StateStore::open_default()?;
    let offset_minutes = chrono::Local::now().offset().local_minus_utc() / 60;
    store.set_utc_offset_minutes(offset_minutes);
    tauri::Builder::default()
        .plugin(tauri_plugin_deskband11lib::init())
        .manage(AppState {
            store: Mutex::new(store),
        })
        .invoke_handler(tauri::generate_handler![
            commands::vov_bootstrap,
            commands::vov_snapshot,
            commands::vov_set_pref,
            commands::vov_reset_prefs,
            commands::vov_set_lang,
            commands::vov_pin,
            commands::vov_rename,
            commands::vov_hide,
            commands::vov_forget,
            commands::vov_set_battery,
            commands::vov_set_device,
            commands::vov_wizard_set,
            commands::vov_wizard_reset,
            commands::vov_wizard_next,
            commands::vov_wizard_back,
            commands::vov_add_log,
            commands::vov_notify,
            commands::vov_refresh,
            commands::vov_history,
            commands::vov_log_text,
            commands::vov_diag_text,
            commands::vov_export_log,
            commands::vov_panel_show,
            commands::vov_panel_focus_target,
            commands::vov_panel_hide,
            commands::vov_panel_filter,
            commands::vov_panel_skin,
            commands::vov_taskbar_metrics,
            commands::vov_taskbar_hits,
        ])
        .setup(|app| {
            use tauri::Manager;

            let snapshot = {
                let state = app.state::<AppState>();
                let store = state
                    .store
                    .lock()
                    .map_err(|_| std::io::Error::other("state lock poisoned"))?;
                store.snapshot()?
            };
            tray::setup(app.handle(), &snapshot)?;
            taskbar::setup(app.handle())?;
            taskbar::install_click_hook(app.handle());

            if let Ok(value) = std::env::var("VOV_SHOW_PANEL") {
                let skin = if value.is_empty() || value == "1" {
                    "void"
                } else {
                    value.as_str()
                };
                let _ = panel::show_skin(app.handle(), skin);
            } else {
                panel::hide_all(app.handle());
            }

            // M1 ships no product window. Set VOV_SHOW_DEV_WINDOW=1 to inspect
            // the data-layer harness at app/ui/index.html.
            if std::env::var_os("VOV_SHOW_DEV_WINDOW").is_some() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label().starts_with("panel") {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
