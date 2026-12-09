use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

const PANELS: [(&str, &str); 3] = [
    ("void", "panel"),
    ("aurora", "panel-aurora"),
    ("porcelain", "panel-porcelain"),
];
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static LAST_FOCUS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Panels whose focus-loss handler is already installed; the handler is added
/// once per window, not once per show.
static AUTO_HIDE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Close the panel when it loses focus (click on the desktop, another app, the
/// settings window or the taskbar). This is the "click anywhere outside closes
/// it" behaviour the panel was missing; Esc and the panel's own X still work.
fn ensure_auto_hide(window: &tauri::WebviewWindow) {
    let set = AUTO_HIDE.get_or_init(|| Mutex::new(HashSet::new()));
    let label = window.label().to_string();
    let inserted = set.lock().map(|mut guard| guard.insert(label)).unwrap_or(false);
    if !inserted {
        return;
    }
    let target = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Focused(false) = event {
            let _ = target.hide();
        }
    });
}

fn panel_label(skin: &str) -> Option<&'static str> {
    let index = match skin {
        "void" | "panel" => 0,
        "aurora" | "panel-aurora" => 1,
        "porcelain" | "panel-porcelain" => 2,
        _ => return None,
    };
    Some(PANELS[index].1)
}

fn current_index() -> usize {
    CURRENT.load(Ordering::SeqCst).min(PANELS.len() - 1)
}

/// The canonical skin name of the currently selected panel.
pub fn current_skin() -> &'static str {
    PANELS[current_index()].0
}

fn visible_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    PANELS
        .iter()
        .filter_map(|(_, label)| app.get_webview_window(label))
        .find(|window| window.is_visible().unwrap_or(false))
}


/// Show the currently selected panel near the tray.
pub fn show(app: &AppHandle) -> Result<(), String> {
    clear_focus();
    show_label(app, PANELS[current_index()].1, false, None)
}

/// Show the panel anchored to the clicked taskbar chip and focus that device.
pub fn show_for(app: &AppHandle, device_id: &str) -> Result<(), String> {
    show_for_at(app, device_id, None)
}

/// Show the panel above a known click point and focus that device.
pub fn show_for_at(
    app: &AppHandle,
    device_id: &str,
    anchor_x: Option<i32>,
) -> Result<(), String> {
    let label = PANELS[current_index()].1;
    if let Ok(mut last) = LAST_FOCUS.lock() {
        *last = Some(device_id.to_string());
    }
    show_label(app, label, true, anchor_x)?;
    let _ = app.emit("vov://panel-focus", device_id);
    Ok(())
}

/// Show a specific panel skin by name.
pub fn show_skin(app: &AppHandle, skin: &str) -> Result<(), String> {
    let label = panel_label(skin).ok_or_else(|| format!("E_PANEL: unknown skin {skin}"))?;
    let index = PANELS
        .iter()
        .position(|(_, panel_label)| *panel_label == label)
        .unwrap_or(0);
    CURRENT.store(index, Ordering::SeqCst);
    clear_focus();
    let _ = app.emit("vov://skin", PANELS[index].0);
    hide_all(app);
    show_label(app, label, false, None)
}

fn show_label(
    app: &AppHandle,
    label: &str,
    anchor_cursor: bool,
    anchor_x: Option<i32>,
) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("E_PANEL: {label} window is missing"))?;
    ensure_auto_hide(&window);

    let visible = window.is_visible().unwrap_or(false);
    if !visible || anchor_cursor {
        let size = window
            .outer_size()
            .map_err(|error| format!("E_PANEL: cannot read panel size: {error}"))?;
        let cursor = window
            .cursor_position()
            .unwrap_or(PhysicalPosition::new(0.0, 0.0));
        let monitors = window.available_monitors().unwrap_or_default();
        let monitor = monitors
            .into_iter()
            .find(|monitor| {
                let area = monitor.work_area();
                let left = area.position.x as f64;
                let top = area.position.y as f64;
                let right = left + area.size.width as f64;
                let bottom = top + area.size.height as f64;
                cursor.x >= left && cursor.x < right && cursor.y >= top && cursor.y < bottom
            })
            .or_else(|| window.current_monitor().ok().flatten())
            .or_else(|| window.primary_monitor().ok().flatten());

        if let Some(monitor) = monitor {
            let area = monitor.work_area();
            let margin = (8.0 * monitor.scale_factor()) as i32;
            let right = area.position.x + area.size.width as i32;
            let x = if anchor_cursor {
                anchor_x.unwrap_or(cursor.x as i32) - size.width as i32 / 2
            } else {
                right - size.width as i32 - margin
            };
            let x = x.clamp(area.position.x, right - size.width as i32);
            let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
            window
                .set_position(PhysicalPosition::new(
                    x.max(area.position.x),
                    y.max(area.position.y),
                ))
                .map_err(|error| format!("E_PANEL: cannot position panel: {error}"))?;
        }

        if !visible {
            window
                .show()
                .map_err(|error| format!("E_PANEL: cannot show panel: {error}"))?;
        }
    }

    window
        .set_focus()
        .map_err(|error| format!("E_PANEL: cannot focus panel: {error}"))?;
    let _ = window.emit("vov://panel-shown", ());
    Ok(())
}

pub fn hide_all(app: &AppHandle) {
    for (_, label) in PANELS {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.hide();
        }
    }
}

pub fn hide(app: &AppHandle) -> Result<(), String> {
    hide_all(app);
    Ok(())
}

pub fn toggle(app: &AppHandle) {
    if visible_window(app).is_some() {
        hide_all(app);
    } else if let Err(error) = show(app) {
        eprintln!("{error}");
    }
}
fn clear_focus() {
    if let Ok(mut last) = LAST_FOCUS.lock() {
        *last = None;
    }
}

pub fn focus_target() -> Option<String> {
    LAST_FOCUS.lock().ok().and_then(|value| value.clone())
}

/// Point the panel selection at a skin without touching any window. Used at
/// startup so the persisted skin pref decides which panel opens first.
pub fn select_skin(skin: &str) -> Option<&'static str> {
    let label = panel_label(skin)?;
    let index = PANELS
        .iter()
        .position(|(_, panel_label)| *panel_label == label)
        .unwrap_or(0);
    CURRENT.store(index, Ordering::SeqCst);
    Some(PANELS[index].0)
}

/// Keep the shell in step with the persisted `skin` pref: move the selection,
/// move a panel that is already on screen, and reload an open settings window
/// with the matching skin so the two never disagree.
pub fn apply_pref_skin(app: &AppHandle, skin: &str) {
    if current_skin() == skin || panel_label(skin).is_none() {
        return;
    }
    let was_visible = visible_window(app).is_some();
    let settings_open = app.get_webview_window(SETTINGS_LABEL).is_some();
    let Some(label) = panel_label(skin) else { return };
    let index = PANELS
        .iter()
        .position(|(_, panel_label)| *panel_label == label)
        .unwrap_or(0);
    CURRENT.store(index, Ordering::SeqCst);
    let _ = app.emit("vov://skin", PANELS[index].0);
    hide_all(app);
    if was_visible {
        if let Err(error) = show_label(app, label, false, None) {
            eprintln!("{error}");
        }
    }
    if settings_open {
        let _ = open_settings(app);
    }
}

const SETTINGS_LABEL: &str = "settings";

fn skin_page(skin: &str) -> (&'static str, f64, f64) {
    match skin {
        "aurora" => ("settings-aurora.html", 1000.0, 720.0),
        "porcelain" => ("settings-porcelain.html", 980.0, 760.0),
        _ => ("settings-void.html", 1120.0, 780.0),
    }
}

/// Open (or rebuild) the settings window for the current skin. The window is
/// created on demand and destroyed on close, so no idle WebView is kept alive
/// for a surface the user is not looking at.
/// Open the settings window for the current skin.
///
/// The destroy of a previous window is asynchronous and the build must happen on
/// the event-loop thread: a window built straight from an IPC handler comes up
/// as an empty white WebView2 on Windows. So the close/wait runs on a worker and
/// the build is posted to the main thread, which is also what a menu click or
/// the startup hook goes through.
pub fn open_settings(app: &AppHandle) -> Result<(), String> {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
            let _ = window.close();
            for _ in 0..120 {
                if app.get_webview_window(SETTINGS_LABEL).is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
        let handle = app.clone();
        if let Err(error) = handle.clone().run_on_main_thread(move || {
            if let Err(error) = create_settings(&handle) {
                eprintln!("{error}");
            }
        }) {
            eprintln!("E_SETTINGS: cannot reach the event loop: {error}");
        }
    });
    Ok(())
}

/// Build and focus the settings window. Must run on the event-loop thread.
fn create_settings(app: &AppHandle) -> Result<(), String> {
    let skin = current_skin();
    let (page, width, height) = skin_page(skin);
    let title = format!("Void Of Voltage · {skin}");
    // Verification deep link (same family as VOV_SHOW_SETTINGS): open the window
    // on one page so a screenshot can check that page without scripting clicks.
    let url = match std::env::var("VOV_SETTINGS_PAGE") {
        Ok(page_id) if !page_id.is_empty() => format!("{page}?page={page_id}"),
        _ => page.to_string(),
    };
    let window = tauri::WebviewWindowBuilder::new(
        app,
        SETTINGS_LABEL,
        tauri::WebviewUrl::App(url.into()),
    )
    .title(title)
    .inner_size(width, height)
    .decorations(false)
    .resizable(false)
    .build()
    .map_err(|error| format!("E_SETTINGS: {error}"))?;
    let _ = window.center();
    window
        .set_focus()
        .map_err(|error| format!("E_SETTINGS: {error}"))?;
    let _ = app.emit("vov://settings-open", skin);
    Ok(())
}

pub fn close_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.close();
    }
}