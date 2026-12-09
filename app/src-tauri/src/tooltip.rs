//! Hover label for the taskbar band.
//!
//! The band window is a child of Shell_TrayWnd and is clipped to the taskbar
//! thickness, so a label cannot be painted above the chip inside it. This is one
//! shared transparent window, created at startup and hidden: the band asks for a
//! text, Rust places the window above the pointer and shows it, and mouse-leave
//! hides it again. It never takes focus and ignores the mouse.

use std::sync::atomic::{AtomicU64, Ordering};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl};

pub const LABEL: &str = "vov-tooltip";
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 40.0;
/// Bumped by every show so a stale auto-hide cannot close a newer tooltip.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn ensure(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let window = tauri::WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App("tooltip.html".into()),
    )
    .title("VOV tooltip")
    .inner_size(WIDTH, HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()
    .map_err(|error| format!("E_TOOLTIP: {error}"))?;
    let _ = window.set_ignore_cursor_events(true);
    Ok(())
}

pub fn show(app: &AppHandle, text: &str, state: &str, anchor: Option<(i32, i32)>) -> Result<(), String> {
    // Building a webview while the taskbar host is still creating its own is
    // what produces WebView2's ERROR_BUSY; the window is created on the event
    // loop after startup and this early hover simply waits for the next one.
    if app.get_webview_window(LABEL).is_none() {
        let app = app.clone();
        let _ = app.clone().run_on_main_thread(move || {
            let _ = ensure(&app);
        });
        return Ok(());
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let window = app
        .get_webview_window(LABEL)
        .ok_or_else(|| "E_TOOLTIP: window is missing".to_string())?;
    let cursor = match anchor {
        Some((x, y)) => PhysicalPosition::new(x as f64, y as f64),
        None => window
            .cursor_position()
            .unwrap_or(PhysicalPosition::new(0.0, 0.0)),
    };
    let size = window.outer_size().unwrap_or_default();
    let scale = window.scale_factor().unwrap_or(1.0);
    let monitors = window.available_monitors().unwrap_or_default();
    let monitor = monitors
        .into_iter()
        .find(|monitor| {
            let area = monitor.work_area();
            let left = area.position.x as f64;
            let top = area.position.y as f64;
            cursor.x >= left
                && cursor.x < left + area.size.width as f64
                && cursor.y >= top
                && cursor.y < top + area.size.height as f64
        })
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let left = area.position.x as i32;
        let top = area.position.y as i32;
        let right = left + area.size.width as i32;
        let bottom = top + area.size.height as i32;
        let gap = (10.0 * scale) as i32;
        let x = cursor.x as i32 - size.width as i32 / 2;
        let mut y = cursor.y as i32 - size.height as i32 - gap;
        if y < top {
            y = cursor.y as i32 + (18.0 * scale) as i32;
        }
        let y = y.clamp(top, (bottom - size.height as i32).max(top));
        let x = x.clamp(left, (right - size.width as i32).max(left));
        window
            .set_position(PhysicalPosition::new(x, y))
            .map_err(|error| format!("E_TOOLTIP: {error}"))?;
    }
    let _ = window.emit(
        "vov://tooltip-text",
        serde_json::json!({ "text": text, "state": state }),
    );
    window
        .show()
        .map_err(|error| format!("E_TOOLTIP: {error}"))?;
    let _ = window.set_always_on_top(true);
    // Do not rely on the event alone: a tooltip window that has just been
    // created/loaded can miss the emit, leaving the default "—" on screen. The
    // DOM write is idempotent and lands after the window is up.
    let text_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let state_class = match state {
        "ok" | "low" | "charging" | "asleep" | "unknown" => state,
        _ => "",
    };
    let _ = window.eval(format!(
        "(function(){{var t=document.getElementById('text');if(t)t.textContent={text_json};var d=document.getElementById('dot');if(d)d.className='d {state_class}';}})()"
    ));
    // The pointer can leave the band window through a path that never fires
    // mouseleave (Explorer re-layout, the band being rebuilt). Do not let a label
    // survive that: retire it unless a newer show has happened meanwhile.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(6));
        if GENERATION.load(Ordering::SeqCst) == generation {
            hide(&app);
        }
    });
    Ok(())
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}
