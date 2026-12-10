mod app_logo;
mod autostart;
mod commands;
mod instance;
mod menu;
mod notify;
mod probe;
mod metrics;
mod refresh;
mod theme;
mod tooltip;
mod panel;
mod pet;
mod taskbar;
mod updater;
mod widget;
mod brand_marks;
mod tray;
mod traydev;
mod traypromote;
mod type_marks;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::Manager;

use vov_core::StateStore;

pub struct AppState {
    pub store: Mutex<StateStore>,
}

/// One taskbar attach at a time; a second request while the retry loop runs is
/// dropped instead of stacking threads.
static ATTACHING: AtomicBool = AtomicBool::new(false);

/// The device set the tray is currently showing, so a pass only runs when the
/// icons it targets actually changed.
static TRAY_SET: Mutex<Option<String>> = Mutex::new(None);

/// Mirror every device the tray should show into its own tray icon.
///
/// Device icons are OFF after the 0.8.x migration (see `migrate_tray_devices`):
/// Windows' "Other system tray icons" page names every notifier after its
/// executable, so a per-device icon was indistinguishable from the application
/// icon. The per-device switch that turns one back on still works.
pub fn push_tray_devices(app: &tauri::AppHandle, snapshot: &vov_core::Snapshot) {
    let show_tray = snapshot.prefs.surfaces != "taskbar";
    let devices: Vec<traydev::TrayDevice> = if show_tray {
        snapshot
            .devices
            .iter()
            .filter(|view| !view.device.hidden && view.device.tray_show)
            .map(|view| traydev::TrayDevice {
                id: view.device.id.clone(),
                name: view.name_text.clone(),
                state: view.state_label.clone(),
                pct: view.device.battery.map(|value| value as f64),
                charging: view.state == "charging",
                brand: view.brand_abbr.clone(),
                kind: view.device.device_type.clone(),
                badge: snapshot.prefs.tray_glyph,
                skin: snapshot.prefs.skin.clone(),
            })
            .collect()
    } else {
        Vec::new()
    };
    let signature = devices
        .iter()
        .map(|device| device.id.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let unchanged = TRAY_SET
        .lock()
        .map(|current| current.as_deref() == Some(signature.as_str()))
        .unwrap_or(false);
    if !unchanged {
        if let Ok(mut current) = TRAY_SET.lock() {
            *current = Some(signature);
        }
        traydev::sync(app, devices);
    }
}

/// One-time migration: stop registering one tray icon per device.
///
/// The old per-device notifiers all appeared as "Void Of Voltage" in Windows'
/// tray settings, with no way to tell the application apart; the cleanup pass in
/// `traypromote` removes the keys they left. A marker file keeps this from
/// overriding a user who switches a device icon back on later.
fn migrate_tray_devices(app: &tauri::AppHandle) {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let dir = std::path::PathBuf::from(local).join("VOV");
    let marker = dir.join("tray-devices-off-v1");
    if marker.exists() {
        return;
    }
    let state = app.state::<AppState>();
    if let Ok(mut store) = state.store.lock() {
        let _ = store.set_all_tray_show(false);
    }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&marker, b"1");
}

/// Apply the two display preferences: which surface is shown, and whether the
/// taskbar band window exists. Safe to call after every state change.
pub fn apply_surfaces(app: &tauri::AppHandle, snapshot: &vov_core::Snapshot) {
    push_tray_devices(app, snapshot);
    if snapshot.prefs.surfaces == "tray" {
        taskbar::teardown(app);
    } else if !taskbar::present(app)
        || taskbar::bands_mismatch(app, snapshot.prefs.dual_screen)
    {
        // A preference change (dual screen, surfaces) can add or remove hosts;
        // setup is idempotent and closes the extras itself.
        spawn_taskbar_host(app.clone(), snapshot.prefs.dual_screen);
    }
}

/// Rebuild every hosted band after the display scale changed at run time.
///
/// A Windows scaling change moves the taskbar's real width, but the hosted
/// WebView keeps the size it was created with until it is torn down: the band
/// then clips in the middle of a chip. Explorer does not restart for a scaling
/// change, so nothing else recreates it. This is the one path that does.
pub fn rebuild_taskbar_bands(app: &tauri::AppHandle) {
    let dual = app
        .state::<AppState>()
        .store
        .lock()
        .map(|store| store.prefs().dual_screen)
        .unwrap_or(false);
    taskbar::teardown(app);
    spawn_taskbar_host(app.clone(), dual);
}

/// Attach the taskbar host off the setup path: WebView2 rejects a concurrent
/// environment creation with ERROR_BUSY (0x800700AA), which is what a release
/// build hits because it reaches the host creation faster than a debug build.
fn spawn_taskbar_host(app: tauri::AppHandle, dual_screen: bool) {
    if ATTACHING.swap(true, Ordering::SeqCst) {
        return;
    }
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
                    let result = taskbar::setup(&main, dual_screen);
                    if result.is_ok() {
                        taskbar::ensure_click_hook(&main);
                    }
                    let _ = tx.send(result);
                })
                .is_err()
            {
                return;
            }
            match rx.recv_timeout(std::time::Duration::from_secs(15)) {
                Ok(Ok(())) => {
                    ATTACHING.store(false, Ordering::SeqCst);
                    return;
                }
                Ok(Err(error)) => eprintln!("E_TASKBAR: attempt {attempt}: {error}"),
                Err(_) => eprintln!("E_TASKBAR: attempt {attempt}: timed out"),
            }
        }
        ATTACHING.store(false, Ordering::SeqCst);
        eprintln!("E_TASKBAR: giving up after retries");
    });
}

/// Command-line switches. They exist so a build can be verified from a terminal
/// (and so a user can drop a shortcut that opens one surface) without scripting a
/// click. Each one sets the same environment hook the development builds already
/// read, so there is still only one implementation behind each surface.
fn apply_cli() {
    for argument in std::env::args().skip(1) {
        // `--menu` opens the tray menu a moment after boot: the menu is otherwise
        // only reachable by right-clicking a tray icon, which a headless check
        // cannot do. Same hook as VOV_SHOW_MENU.
        if argument == "--menu" {
            std::env::set_var("VOV_SHOW_MENU", "1");
        }
        if let Some(value) = argument.strip_prefix("--panel=") {
            std::env::set_var("VOV_SHOW_PANEL", value);
        } else if argument == "--panel" {
            std::env::set_var("VOV_SHOW_PANEL", "1");
        } else if let Some(value) = argument.strip_prefix("--settings=") {
            std::env::set_var("VOV_SHOW_SETTINGS", "1");
            std::env::set_var("VOV_SETTINGS_PAGE", value);
        } else if argument == "--settings" {
            std::env::set_var("VOV_SHOW_SETTINGS", "1");
        } else if argument == "--read" {
            std::env::set_var("VOV_READ_NOW", "1");
        } else if let Some(value) = argument.strip_prefix("--widget=") {
            std::env::set_var("VOV_SHOW_WIDGET", "1");
            std::env::set_var("VOV_WIDGET_FORM", value);
        } else if argument == "--widget" {
            std::env::set_var("VOV_SHOW_WIDGET", "1");
        } else if let Some(value) = argument.strip_prefix("--pet=") {
            std::env::set_var("VOV_WIDGET_PET", value);
        } else if let Some(value) = argument.strip_prefix("--notify-test=") {
            // Verification hook: send one real notification (low / full / test)
            // without waiting for a level to cross a line.
            std::env::set_var("VOV_NOTIFY_TEST", value);
        } else if argument == "--notify-test" {
            std::env::set_var("VOV_NOTIFY_TEST", "test");
        } else if argument == "--menu" {
            // Verification hook: open the tray menu at the cursor without a
            // right click, so a build can be checked from a terminal.
            std::env::set_var("VOV_SHOW_MENU", "1");
        } else if argument == "--autostart" {
            // Written into the Run key by autostart.rs: a launch from Windows
            // must never pop a window.
            std::env::set_var("VOV_AUTOSTART", "1");
        }
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    // One copy only: a second one would duplicate every surface and the band.
    if instance::already_running() {
        eprintln!("VOV is already running");
        return Ok(());
    }
    apply_cli();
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
            commands::vov_reorder,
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
            commands::vov_taskbar_state,
            commands::vov_taskbar_side,
            commands::vov_taskbar_align,
            probe::vov_probe_scan,
            probe::vov_wizard_parse_capture,
            probe::vov_wizard_finish,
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
            commands::vov_set_device_surface,
            commands::vov_settings_show,
            commands::vov_settings_hide,
            commands::vov_settings_minimize,
            commands::vov_widget_show,
            commands::vov_widget_hide,
            commands::vov_widget_drag,
            commands::vov_widget_reset_position,
            commands::vov_pet_pick,
            commands::vov_pet_data,
            commands::vov_pet_clear,
            commands::vov_widget_open_panel,
            commands::vov_app_metrics,
            commands::vov_tooltip_show,
            commands::vov_tooltip_hide,
            menu::vov_menu_state,
            menu::vov_menu_close,
            menu::vov_menu_pick,
            commands::vov_update_check,
            commands::vov_update_apply,
            commands::vov_update_state,
        ])
        .setup(|app| {
            use tauri::Manager;

            migrate_tray_devices(app.handle());
            let snapshot = {
                let state = app.state::<AppState>();
                let store = state
                    .store
                    .lock()
                    .map_err(|_| std::io::Error::other("state lock poisoned"))?;
                store.snapshot()?
            };
            // Six-hour alert memory survives a restart through the stored
            // notification log; without this a reopen would re-announce a device
            // that is still low.
            crate::notify::seed(&snapshot);
            // The skin is a persisted preference (M4): the panel the user gets
            // is the one they last chose, not a fixed default.
            crate::panel::select_skin(&snapshot.prefs.skin);
            // "Start with Windows" has to match reality before the menu paints:
            // a release build makes the persisted preference true, a debug build
            // only reports what is already in the Run key.
            let _ = autostart::reconcile(snapshot.prefs.autostart);
            // Historical tray keys are removed BEFORE this run registers its
            // icon. When the pass ran after NIM_ADD, Explorer still had the
            // previous build's path stored for the same notifier and the pass
            // deleted the row it had just created.
            traypromote::prune_legacy_entries();
            tray::setup(app.handle(), &snapshot)?;
            // Follow the Windows mode live: the band and the tray icons are
            // painted once and would keep the old ink without this watch.
            theme::start(app.handle().clone());
            // The widget grip needs the same low-level hook the taskbar uses;
            // installing it once at startup keeps it available when the user
            // runs with the tray only.
            taskbar::ensure_click_hook(app.handle());
            // Both surfaces read the same snapshot: the tray icons right away,
            // the taskbar band after the event loop is up (WebView2 refuses a
            // concurrent environment creation, so that attach retries).
            apply_surfaces(app.handle(), &snapshot);
            // The one read timer. 0.6.0 stored refreshMin and never read it, so
            // a level only moved when 立即刷新 was pressed — and the six-state
            // machine never saw its second sample, which is why charging never
            // appeared. Started before any surface so the first wait is honest.
            refresh::start(app.handle());
            // One transparent window for chip hover labels; created after the
            // taskbar host has settled so the two WebView2 environments do not
            // race (ERROR_BUSY), then hidden until a chip asks for it.
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(4000));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = tooltip::ensure(&target);
                    });
                });
            }

            // The first real scan: VOV now starts with what is actually attached
            // instead of the prototype's sample table. It runs off the setup path
            // because a protocol read can wait on a sleeping device.
            if std::env::var_os("VOV_READ_NOW").is_none() {
                let handle = app.handle().clone();
                // The first read starts with the app, not 1.2 s later: a cold
                // launch should show the real level as soon as the protocols
                // answer, and the tray/band already have a surface to paint into.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    if let Err(error) = probe::discover(&handle) {
                        eprintln!("E_DISCOVER: {error}");
                    }
                });
            }

            // Verification hook: run one real read shortly after boot so a build
            // can be checked from the command line without clicking 立即刷新.
            if std::env::var_os("VOV_READ_NOW").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    match probe::refresh_now(&handle) {
                        Ok(snapshot) => {
                            for view in &snapshot.devices {
                                if let Some(value) = view.device.battery {
                                    eprintln!(
                                        "VOV_READ {} {} trust={} provider={}",
                                        view.device.id, value, view.device.trust, view.device.provider
                                    );
                                }
                            }
                        }
                        Err(error) => eprintln!("{error}"),
                    }
                });
            }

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

            // Verification hook: open the M4 settings window without waiting for a
            // click, so a build can be checked from the command line.
            if std::env::var_os("VOV_SHOW_SETTINGS").is_some() {
                if let Err(error) = panel::open_settings(app.handle()) {
                    eprintln!("{error}");
                }
            }

            // 启动后最小化到托盘. Off means a *manual* launch opens the panel
            // once; a launch from the Run key stays silent either way.
            let autostarted = std::env::var_os("VOV_AUTOSTART").is_some();
            let quiet = std::env::var_os("VOV_SHOW_PANEL").is_some()
                || std::env::var_os("VOV_SHOW_SETTINGS").is_some()
                || std::env::var_os("VOV_READ_NOW").is_some()
                || std::env::var_os("VOV_SHOW_WIDGET").is_some();
            if !snapshot.prefs.start_min && !autostarted && !quiet {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = panel::show(&target);
                    });
                });
            }

            // The launch update check: one quiet HTTPS GET to the public release
            // API, only while the preference is on. It reports a newer version;
            // it never installs without the user pressing the button.
            if snapshot.prefs.update_check_on_launch {
                updater::check_on_launch(app.handle());
            }

            // Tauri's notifier is GUID-based: Windows only writes a
            // NotifyIconSettings row for it when the owner opens the "other system
            // tray icons" page, so there is nothing to promote before that. The
            // icon itself is in the overflow list with a real tooltip; once the
            // row exists this pass puts it back on the taskbar.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(1600));
                traypromote::promote_app_icon();
            });

            // Verification hook: the skinned tray menu, opened at the cursor.
            menu::env_hook(app.handle());

            // Verification hook: one real Windows notification, so the toast
            // path can be checked from a terminal instead of waiting for a
            // battery to drop.
            if let Ok(kind) = std::env::var("VOV_NOTIFY_TEST") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    let kind = match kind.as_str() {
                        "low" | "full" | "test" => kind,
                        _ => "test".to_string(),
                    };
                    if let Err(error) = crate::notify::send_manual(&handle, &kind, None) {
                        eprintln!("E_NOTIFY_TEST: {error}");
                    }
                });
            }

            // Verification hook: run a pet import without driving the OS dialog.
            // A path written to %APPDATA%\VOV\pet-import.txt is imported once and
            // the marker is removed, so it can be used with app_launch (which
            // cannot pass environment variables).
            pet::import_marker(app.handle());

            // M5 widget: verification hooks first (a dev form/size override),
            // then the persisted on/off state.
            let mut widget_state = snapshot.clone();
            if let Some(next) = widget::env_overrides(app.handle()) {
                widget_state = next;
            }
            let forced = std::env::var_os("VOV_SHOW_WIDGET").is_some()
                || std::env::var_os("VOV_WIDGET_FORM").is_some();
            if forced {
                if let Err(error) = widget::set_visible(app.handle(), true) {
                    eprintln!("{error}");
                }
            } else if widget_state.widget.visible {
                // Off the setup path: WebView2 refuses a concurrent environment
                // creation, and the taskbar host is already racing for it.
                let handle = app.handle().clone();
                let bootstrap = widget_state.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1200));
                    crate::widget::apply(&handle, &bootstrap);
                });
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
            if window.label() == crate::widget::LABEL {
                if let tauri::WindowEvent::Moved(position) = event {
                    crate::widget::on_moved(window.app_handle(), position.x, position.y);
                }
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
