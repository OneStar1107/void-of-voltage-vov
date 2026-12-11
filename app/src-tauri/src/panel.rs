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
/// Panels whose next close must go through instead of being turned into a hide.
/// The skin swap retires the panels of the other skins; they are closed (not
/// destroyed) so WebView2 tears them down on its own turn, exactly like the
/// settings window, instead of blocking the event loop inside `destroy`.
static CLOSE_OK: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub fn allow_close(label: &str) {
    let set = CLOSE_OK.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut guard) = set.lock() {
        guard.insert(label.to_string());
    }
}

/// Consume the permission: one close, then the window is back to "hide on close".
pub fn take_close_permission(label: &str) -> bool {
    CLOSE_OK
        .get()
        .and_then(|set| set.lock().ok().map(|mut guard| guard.remove(label)))
        .unwrap_or(false)
}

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


/// Page, label and the box each skin's panel was designed for.
fn panel_spec(skin: &str) -> (&'static str, &'static str, f64, f64) {
    match skin {
        "aurora" => ("panel-aurora", "aurora.html", 396.0, 449.0),
        "porcelain" => ("panel-porcelain", "porcelain.html", 320.0, 320.0),
        _ => ("panel", "panel.html", 308.0, 480.0),
    }
}

fn forget_auto_hide(label: &str) {
    if let Some(set) = AUTO_HIDE.get() {
        if let Ok(mut guard) = set.lock() {
            guard.remove(label);
        }
    }
}

/// Build one panel window. Must run on the event-loop thread: a WebView2 window
/// created from an IPC or worker thread comes up blank on Windows.
pub fn build(app: &AppHandle, skin: &str) -> Result<tauri::WebviewWindow, String> {
    let (label, page, width, height) = panel_spec(skin);
    if let Some(existing) = app.get_webview_window(label) {
        return Ok(existing);
    }
    let window = tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::App(page.into()))
        .title("Void Of Voltage")
        .inner_size(width, height)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .visible(false)
        .build()
        .map_err(|error| format!("E_PANEL: cannot build {label}: {error}"))?;
    forget_auto_hide(label);
    ensure_auto_hide(&window);
    Ok(window)
}

/// Build the panel for the selected skin if it does not exist yet.
pub fn ensure_current(app: &AppHandle) -> Result<(), String> {
    build(app, current_skin()).map(|_| ())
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
    // `show_label` emits `vov://panel-focus` once the window is actually up (it
    // may have to be built first), so the focus event is not sent into a page
    // that does not exist yet.
    show_label(app, label, true, anchor_x)?;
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
    let Some(window) = app.get_webview_window(label) else {
        // Panels are built on demand: four hidden webviews used to cost a
        // renderer each before the first click. A click that lands before the
        // deferred build posts the build and the show together on the event loop.
        let handle = app.clone();
        let label = label.to_string();
        let focus = LAST_FOCUS.lock().ok().and_then(|value| value.clone());
        return app
            .run_on_main_thread(move || {
                let skin = PANELS
                    .iter()
                    .find(|(_, window_label)| **window_label == label)
                    .map(|(skin, _)| *skin)
                    .unwrap_or("void");
                match build(&handle, skin) {
                    Ok(window) => {
                        let _ = present_window(&handle, &window, anchor_cursor, anchor_x);
                        if let Some(id) = focus {
                            let _ = handle.emit("vov://panel-focus", id);
                        }
                    }
                    Err(error) => eprintln!("{error}"),
                }
            })
            .map_err(|error| format!("E_PANEL: cannot post the panel build: {error}"));
    };
    ensure_auto_hide(&window);
    present_window(app, &window, anchor_cursor, anchor_x)?;
    if let Some(id) = LAST_FOCUS.lock().ok().and_then(|value| value.clone()) {
        let _ = app.emit("vov://panel-focus", id);
    }
    Ok(())
}

fn present_window(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    anchor_cursor: bool,
    anchor_x: Option<i32>,
) -> Result<(), String> {
    let _ = app;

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
    // One panel renderer at a time: destroy the panels of the skins that are not
    // selected and build the new one on the event loop. The window is built with
    // `visible(false)`, then shown only when a panel was already on screen, so a
    // skin write never flashes an empty frame over the old one.
    let handle = app.clone();
    let skin = PANELS[index].0.to_string();
    let built = app.run_on_main_thread(move || {
        crate::boot::mark("skin-apply-begin");
        // Build the new skin first: the old panel is still a live WebView, and
        // creating a window in the same turn as tearing another one down is what
        // made WebView2 wedge the event loop during a skin switch.
        match build(&handle, &skin) {
            Ok(window) => {
                crate::boot::mark("skin-apply-built");
                if was_visible {
                    let _ = present_window(&handle, &window, false, None);
                }
            }
            Err(error) => eprintln!("{error}"),
        }
        // Retire the other skins' panels with a normal close. The close is posted
        // by Tauri and the WebView2 teardown happens on its own turn, so nothing
        // here waits on it. One panel per skin is enough; a stale one is memory
        // for a surface that can no longer be shown.
        for (_, window_label) in PANELS {
            if window_label == label {
                continue;
            }
            if let Some(window) = handle.get_webview_window(window_label) {
                forget_auto_hide(window_label);
                allow_close(window_label);
                let _ = window.close();
                crate::boot::mark(&format!("skin-apply-retire:{window_label}"));
            }
        }
        crate::boot::mark("skin-apply-done");
    });
    if built.is_err() {
        eprintln!("E_PANEL: cannot post the skin rebuild");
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
/// The settings page as a relative asset spec, e.g.
/// `settings-void.html?page=devices`. It is what `WebviewUrl::App` takes when
/// the window is built.
///
/// This used to be a `tauri::Url` read back from `window.url()`. That was a
/// bug twice over: the getter is a synchronous WebView2 COM call, and a URL
/// round-trip through `url::Url` turns the app address into
/// `edge://settings-void.html/?page=devices` (an empty path is serialized as
/// `/`). Navigating to that form makes WebView2 show ERR_INVALID_URL because
/// the asset is addressed by host, not path. The window is rebuilt from this
/// relative spec instead of ever navigating an absolute app URL.
static SETTINGS_SPEC: Mutex<Option<String>> = Mutex::new(None);
static SETTINGS_REBUILDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn settings_spec_for(skin: &str, page_id: Option<&str>) -> String {
    let (page, _, _) = skin_page(skin);
    match page_id {
        Some(page_id) => format!("{page}?page={page_id}"),
        None => page.to_string(),
    }
}

fn settings_spec(skin: &str) -> String {
    let page_id = settings_page_id();
    settings_spec_for(skin, page_id.as_deref())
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
    if SETTINGS_REBUILDING.load(Ordering::SeqCst) {
        /* A rebuild is already waiting for the old window to go away. It reads
           the latest skin/page when it builds; queueing another one here would
           race the label. */
        return Ok(());
    }
    let skin = current_skin();
    let Some(window) = app.get_webview_window(SETTINGS_LABEL) else {
        return create_settings(app);
    };
    let spec = settings_spec(skin);
    let current = SETTINGS_SPEC.lock().ok().and_then(|slot| slot.clone());
    if current.as_deref() != Some(spec.as_str()) {
        return rebuild_settings(app, &window);
    }
    // The title carried the skin in the rebuild path too; keep the taskbar label
    // honest now that the window itself survives the swap.
    let _ = window.set_title(&format!("Void Of Voltage · {skin}"));
    let _ = window.set_focus();
    let _ = app.emit("vov://settings-open", skin);
    Ok(())
}

/// Replace a window that is showing a different skin/page. Closing and building
/// from `WebviewUrl::App` is the only safe way to change the asset: navigating
/// an absolute app URL fails because the app scheme serializes an empty path as
/// `/` and WebView2 then answers ERR_INVALID_URL. The rebuild is coalesced: a
/// second request while one is in flight just lets the in-flight build read the
/// latest skin/page.
fn rebuild_settings(app: &AppHandle, window: &tauri::WebviewWindow) -> Result<(), String> {
    if SETTINGS_REBUILDING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    if let Ok(mut slot) = SETTINGS_SPEC.lock() {
        *slot = None;
    }
    let _ = window.close();
    let handle = app.clone();
    std::thread::spawn(move || {
        // `close` is posted to the event loop; creating with the same label
        // before it lands fails with WebviewLabelAlreadyExists.
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if handle.get_webview_window(SETTINGS_LABEL).is_none() {
                break;
            }
        }
        let inner = handle.clone();
        let posted = handle.run_on_main_thread(move || {
            if inner.get_webview_window(SETTINGS_LABEL).is_none() {
                if let Err(error) = create_settings(&inner) {
                    eprintln!("{error}");
                }
            }
            SETTINGS_REBUILDING.store(false, Ordering::SeqCst);
        });
        if posted.is_err() {
            SETTINGS_REBUILDING.store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

/// Build and focus the settings window. Must run on the event-loop thread.
fn create_settings(app: &AppHandle) -> Result<(), String> {
    let skin = current_skin();
    let (_, width, height) = skin_page(skin);
    let title = format!("Void Of Voltage · {skin}");
    let spec = settings_spec(skin);
    let window = tauri::WebviewWindowBuilder::new(
        app,
        SETTINGS_LABEL,
        tauri::WebviewUrl::App(spec.clone().into()),
    )
    .title(title)
    .inner_size(width, height)
    .decorations(false)
    .resizable(false)
    .build()
    .map_err(|error| format!("E_SETTINGS: {error}"))?;
    let _ = window.center();
    if let Ok(mut slot) = SETTINGS_SPEC.lock() {
        *slot = Some(spec);
    }
    SETTINGS_REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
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
        if let Ok(mut slot) = SETTINGS_SPEC.lock() {
            *slot = None;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::settings_spec_for;

    /* Regression: the settings address is a relative asset spec. It used to be
       a tauri::Url cached from window.url(); navigating that value produced
       edge://settings-void.html/?page=devices and WebView2 answered
       ERR_INVALID_URL. Nothing that goes into WebviewUrl::App may be absolute. */
    #[test]
    fn the_settings_spec_is_a_relative_asset() {
        assert_eq!(settings_spec_for("void", None), "settings-void.html");
        assert_eq!(
            settings_spec_for("aurora", Some("devices")),
            "settings-aurora.html?page=devices"
        );
        for skin in ["void", "aurora", "porcelain"] {
            let spec = settings_spec_for(skin, Some("devices"));
            assert!(!spec.contains("://"), "{spec}");
            assert!(!spec.starts_with('/'), "{spec}");
            assert!(spec.ends_with("?page=devices"), "{spec}");
        }
    }
}
