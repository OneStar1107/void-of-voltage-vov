use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

const PANELS: [(&str, &str); 3] = [
    ("void", "panel"),
    ("aurora", "panel-aurora"),
    ("porcelain", "panel-porcelain"),
];
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static LAST_FOCUS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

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

/// Switch the visible panel skin. Used by the tray submenu and dev startup.
pub fn switch(app: &AppHandle, skin: &str) {
    let Some(label) = panel_label(skin) else {
        eprintln!("E_PANEL: unknown skin {skin}");
        return;
    };
    let index = PANELS
        .iter()
        .position(|(_, panel_label)| *panel_label == label)
        .unwrap_or(0);
    CURRENT.store(index, Ordering::SeqCst);
    let _ = app.emit("vov://skin", PANELS[index].0);
    hide_all(app);
    if let Err(error) = show_label(app, label, false, None) {
        eprintln!("{error}");
    }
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
