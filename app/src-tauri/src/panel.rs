use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

/// Show the panel near the tray, on the monitor that holds the cursor.
pub fn show(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("panel")
        .ok_or_else(|| "E_PANEL: panel window is missing".to_string())?;

    if !window.is_visible().unwrap_or(false) {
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
            let x = area.position.x + area.size.width as i32 - size.width as i32 - margin;
            let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
            window
                .set_position(PhysicalPosition::new(
                    x.max(area.position.x),
                    y.max(area.position.y),
                ))
                .map_err(|error| format!("E_PANEL: cannot position panel: {error}"))?;
        }

        window
            .show()
            .map_err(|error| format!("E_PANEL: cannot show panel: {error}"))?;
    }

    window
        .set_focus()
        .map_err(|error| format!("E_PANEL: cannot focus panel: {error}"))?;
    let _ = window.emit("vov://panel-shown", ());
    Ok(())
}

pub fn hide(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("panel")
        .ok_or_else(|| "E_PANEL: panel window is missing".to_string())?;
    window
        .hide()
        .map_err(|error| format!("E_PANEL: cannot hide panel: {error}"))
}

pub fn toggle(app: &AppHandle) {
    let visible = app
        .get_webview_window("panel")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    let result = if visible { hide(app) } else { show(app) };
    if let Err(error) = result {
        eprintln!("{error}");
    }
}
