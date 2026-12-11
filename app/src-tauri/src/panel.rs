use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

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

struct SettingsWork {
    running: bool,
    pending: bool,
}

/// The URL the settings window is on, remembered instead of asked.
///
/// `WebviewWindow::url()` is a synchronous COM getter on Windows: on the event
/// loop it calls `ICoreWebView2::get_Source` inline, and that call waits for the
/// browser process. Reading it on every skin change (the old path) put a
/// cross-process wait on the UI thread for no reason. The value is written when
/// the window is built and whenever this file navigates it; if it is ever
/// unknown (the window predates this process's bookkeeping), it is read once and
/// remembered.
static SETTINGS_URL: Mutex<Option<tauri::Url>> = Mutex::new(None);

fn remember_settings_url(window: &tauri::WebviewWindow) {
    if let Ok(url) = window.url() {
        if let Ok(mut slot) = SETTINGS_URL.lock() {
            *slot = Some(url);
        }
    }
}

/// The settings window is reconciled one round at a time.
///
/// Every open used to spawn its own close/poll/build thread, so clicking the skin
/// a few times queued that many WebView2 builds on the event loop: the main
/// thread sat inside them for hundreds of milliseconds each, which is what made
/// the pointer stop and the window flash. A request that arrives while a round is
/// running now only marks the round dirty, and the round repeats once with
/// whatever the state is by then - one extra pass at most, never a queue.
static SETTINGS_WORK: Mutex<SettingsWork> = Mutex::new(SettingsWork {
    running: false,
    pending: false,
});

fn settings_work() -> MutexGuard<'static, SettingsWork> {
    SETTINGS_WORK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Verification deep link (same family as VOV_SHOW_SETTINGS): open the window on
/// one page so a screenshot can check that page without scripting clicks.
fn settings_page_id() -> Option<String> {
    match std::env::var("VOV_SETTINGS_PAGE") {
        Ok(page_id) if !page_id.is_empty() => Some(page_id),
        _ => None,
    }
}

/// Bring the settings window to the current skin.
///
/// A skin switch reuses the open window: it is resized to the skin's size, moved
/// to the skin's page and focused. Only a missing window is built, and that build
/// runs on the event-loop thread, because a WebView2 created from an IPC or
/// worker thread comes up blank on Windows.
pub fn open_settings(app: &AppHandle) -> Result<(), String> {
    let start = {
        let mut work = settings_work();
        if work.running {
            work.pending = true;
            false
        } else {
            work.running = true;
            true
        }
    };
    if !start {
        return Ok(());
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        if let Err(error) = sync_settings(&app) {
            eprintln!("{error}");
        }
        let again = {
            let mut work = settings_work();
            if work.pending {
                work.pending = false;
                true
            } else {
                work.running = false;
                false
            }
        };
        if !again {
            return;
        }
    });
    Ok(())
}

/// One round of the settings window, posted to the event loop and awaited. The
/// worker never touches a window itself: the loop owns every window operation
/// here, which keeps the creation thread and the swap thread the same one.
fn sync_settings(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = reconcile_settings(&handle);
        let _ = tx.send(result);
    })
    .map_err(|error| format!("E_SETTINGS: cannot reach the event loop: {error}"))?;
    match rx.recv_timeout(std::time::Duration::from_secs(20)) {
        Ok(result) => result,
        Err(_) => Err("E_SETTINGS: the event loop did not answer".to_string()),
    }
}

/// Swap the page of an open settings window, or build it when it is missing.
/// Must run on the event-loop thread.
fn reconcile_settings(app: &AppHandle) -> Result<(), String> {
    let skin = current_skin();
    let Some(window) = app.get_webview_window(SETTINGS_LABEL) else {
        return create_settings(app);
    };
    let (page, width, height) = skin_page(skin);
    let want_query = settings_page_id().map(|page_id| format!("page={page_id}"));
    let mut target = SETTINGS_URL.lock().ok().and_then(|slot| slot.clone());
    if target.is_none() {
        /* Only a window this process did not build can land here. Reading the
           URL once is still cheaper than doing it on every reconcile. */
        remember_settings_url(&window);
        target = SETTINGS_URL.lock().ok().and_then(|slot| slot.clone());
    }
    let stale = match target.as_ref() {
        Some(url) => {
            !url.path().trim_start_matches('/').ends_with(page)
                || url.query() != want_query.as_deref()
        }
        None => true,
    };
    if stale {
        if let Some(mut next) = target {
            next.set_path(page);
            next.set_query(want_query.as_deref());
            // The size is per skin, so the page gets the room it was designed for
            // without the window ever being closed and reopened.
            let _ = window.set_size(tauri::LogicalSize::new(width, height));
            let _ = window.navigate(next.clone());
            if let Ok(mut slot) = SETTINGS_URL.lock() {
                *slot = Some(next);
            }
        }
    }
    // The title carried the skin in the rebuild path too; keep the taskbar label
    // honest now that the window itself survives the swap.
    let _ = window.set_title(&format!("Void Of Voltage · {skin}"));
    let _ = window.set_focus();
    let _ = app.emit("vov://settings-open", skin);
    Ok(())
}

/// Build and focus the settings window. Must run on the event-loop thread.
fn create_settings(app: &AppHandle) -> Result<(), String> {
    let skin = current_skin();
    let (page, width, height) = skin_page(skin);
    let title = format!("Void Of Voltage · {skin}");
    let url = match settings_page_id() {
        Some(page_id) => format!("{page}?page={page_id}"),
        None => page.to_string(),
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
    remember_settings_url(&window);
    window
        .set_focus()
        .map_err(|error| format!("E_SETTINGS: {error}"))?;
    let _ = app.emit("vov://settings-open", skin);
    Ok(())
}

/// Close the settings window on the event-loop thread.
///
/// The command used to call window.close() straight from the IPC thread.
/// Tearing a WebView2 window down anywhere but the loop wedges the loop, and a
/// wedged loop is a wedged low-level mouse hook: the pointer stops and the app
/// looks crashed (reported on 0.6.0: open settings, close it, pointer freezes).
/// Teardown is therefore posted, never called, and the caller returns at once.
pub fn close_settings(app: &AppHandle) {
    if app.get_webview_window(SETTINGS_LABEL).is_none() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(SETTINGS_LABEL) {
            let _ = window.close();
        }
    });
}