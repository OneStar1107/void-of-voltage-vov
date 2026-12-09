mod commands;
mod panel;
mod taskbar;
mod brand_marks;
mod tray;
mod traydev;
mod traypromote;

use std::sync::Mutex;

use vov_core::StateStore;

pub struct AppState {
    pub store: Mutex<StateStore>,
}

/// Mirror every visible device into its own tray icon, so Explorer lays them
/// out and pushes the hidden-icons caret left on its own.
pub fn push_tray_devices(app: &tauri::AppHandle, snapshot: &vov_core::Snapshot) {
    let devices = snapshot
        .devices
        .iter()
        .filter(|view| !view.device.hidden)
        .map(|view| traydev::TrayDevice {
            id: view.device.id.clone(),
            label: view.name_text.clone(),
            pct: view.device.battery.map(|value| value as f64),
            charging: view.state == "charging",
            tint: view.brand_color.clone(),
            brand: view.brand_abbr.clone(),
        })
        .collect();
    traydev::sync(app, devices);
    // Promotion keys only exist after the first NIM_ADD, so give the tray
    // thread a moment before writing IsPromoted.
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        traypromote::promote_first(0x5100);
        let _ = handle;
    });
}

/// Attach the taskbar host off the setup path: WebView2 rejects a concurrent
/// environment creation with ERROR_BUSY (0x800700AA), which is what a release
/// build hits because it reaches the host creation faster than a debug build.
fn spawn_taskbar_host(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        for attempt in 0..12u32 {
            std::thread::sleep(std::time::Duration::from_millis(500 + u64::from(attempt) * 400));
            let main = app.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            if app
                .run_on_main_thread(move || {
                    // The low-level mouse hook is serviced by the thread that
                    // installs it, so it has to be this one (the event loop),
                    // not the retry thread.
                    let result = taskbar::setup(&main);
                    if result.is_ok() {
                        taskbar::install_click_hook(&main);
                    }
                    let _ = tx.send(result);
                })
                .is_err()
            {
                return;
            }
            match rx.recv_timeout(std::time::Duration::from_secs(15)) {
                Ok(Ok(())) => return,
                Ok(Err(error)) => eprintln!("E_TASKBAR: attempt {attempt}: {error}"),
                Err(_) => eprintln!("E_TASKBAR: attempt {attempt}: timed out"),
            }
        }
        eprintln!("E_TASKBAR: giving up after retries");
    });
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
            push_tray_devices(app.handle(), &snapshot);
            // WebView2 refuses a second environment with the same user data
            // folder while the config windows are still being created, so the
            // taskbar host is attached after the event loop is up, with retries.
            spawn_taskbar_host(app.handle().clone());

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
