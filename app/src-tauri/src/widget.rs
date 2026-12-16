//! The M5 desktop widget: one floating, borderless card on the wallpaper.
//!
//! Form, size, filter, lock, click-through and the animation switch live in
//! prefs (M4 already wrote them); the position and the on/off state live in the
//! state store because neither has a sensible default. The window is built on
//! first show and closed when the widget is turned off, so an idle app carries
//! no extra WebView for a surface nobody is looking at.
//!
//! Drag is a cursor poll rather than a native move loop: it keeps the snap and
//! the work-area clamp in one place, works on a transparent window, and never
//! touches the keyboard focus.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow};
use vov_core::Snapshot;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
};

use crate::AppState;

pub const LABEL: &str = "widget";
/// Transparent padding inside the window so the card shadow is not clipped.
pub const MARGIN: f64 = 8.0;
/// Snap step on release, in physical pixels at 100%.
const GRID: f64 = 8.0;
/// The corner grip that stays clickable while click-through is on.
const GRIP: f64 = 24.0;
const GRIP_INSET: f64 = 6.0;
/// Default distance from the work-area corner, in logical pixels.
const DEFAULT_INSET: f64 = 24.0;

#[derive(Clone, Copy)]
struct Live {
    left: i32,
    top: i32,
    width: i32,
    scale: f64,
    click_through: bool,
    locked: bool,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// URL the widget window is on. Remembered instead of read back through
/// `WebviewWindow::url()`: that getter is a synchronous WebView2 COM call on
/// Windows, and from an IPC thread it waits for the event loop. Written when the
/// window is built (on the event loop) and on each skin swap.
/// The widget page as a relative asset spec, e.g. `widget-void.html`.
///
/// It is deliberately not a `tauri::Url`: a URL round-trip turns the app
/// address into `edge://widget-void.html/`, and navigating that form makes
/// WebView2 answer ERR_INVALID_URL. The window is rebuilt from this spec when
/// the skin changes instead.
static WIDGET_SPEC: Mutex<Option<String>> = Mutex::new(None);
static WIDGET_REBUILDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static DRAGGING: AtomicBool = AtomicBool::new(false);
static BUILDING: AtomicBool = AtomicBool::new(false);
/// One reconcile waiting at a time: a burst of state writes folds into one pass.
static WIDGET_QUEUED: AtomicBool = AtomicBool::new(false);
static APPLYING: AtomicBool = AtomicBool::new(false);
/// True between a swallowed grip press and its release. A grip drag runs on the
/// hook's own button state, because the card is transparent to the mouse and
/// the polled key state is not a reliable witness of an injected press.
static GRIP_HELD: AtomicBool = AtomicBool::new(false);

/// Base geometry per form, logical pixels at size M (DESIGN-SPEC 4.5). The three
/// widget pages repeat this table; keep the two in step.
pub fn base(form: &str) -> (f64, f64) {
    match form {
        "ring" => (152.0, 158.0),
        "squircle" => (136.0, 148.0),
        "capsule" => (208.0, 112.0),
        "battery" => (224.0, 118.0),
        "digits" => (190.0, 110.0),
        _ => (220.0, 120.0),
    }
}

pub fn factor(size: &str) -> f64 {
    match size {
        "s" => 0.8,
        "l" => 1.25,
        _ => 1.0,
    }
}

fn page(skin: &str) -> &'static str {
    match skin {
        "aurora" => "widget-aurora.html",
        "porcelain" => "widget-porcelain.html",
        _ => "widget-void.html",
    }
}

pub fn mode_of(snapshot: &Snapshot) -> &str {
    snapshot.prefs.display_mode.as_str()
}

/// The card's own geometry, before the transparent padding.
fn content_size(snapshot: &Snapshot) -> (f64, f64) {
    let (width, height) = base(&snapshot.prefs.widget_form);
    let k = factor(&snapshot.prefs.widget_size);
    (width * k, height * k)
}

pub fn logical_size(snapshot: &Snapshot) -> (f64, f64) {
    let (width, height) = content_size(snapshot);
    (width + MARGIN * 2.0, height + MARGIN * 2.0)
}

/// The two fixed placements (taskbar, right edge). "card" is free and remembers
/// its drag, so it answers None and the caller keeps the stored position.
fn chosen_monitor(window: &WebviewWindow, target: &str) -> Option<tauri::Monitor> {
    let primary = window.primary_monitor().ok().flatten();
    if target == "secondary" || target.starts_with("mon:") {
        if let Ok(list) = window.available_monitors() {
            if let Some(want) = target.strip_prefix("mon:") {
                for monitor in list {
                    if monitor.name().map(|name| name == want).unwrap_or(false) {
                        return Some(monitor);
                    }
                }
                return primary.or_else(|| window.current_monitor().ok().flatten());
            }
            for monitor in list {
                let is_primary = primary
                    .as_ref()
                    .map(|p| p.position() == monitor.position() && p.size() == monitor.size())
                    .unwrap_or(false);
                if !is_primary {
                    return Some(monitor);
                }
            }
        }
    }
    primary.or_else(|| window.current_monitor().ok().flatten())
}

fn anchored(window: &WebviewWindow, snapshot: &Snapshot, width: i32, height: i32, scale: f64) -> Option<(i32, i32)> {
    let monitor = chosen_monitor(window, &snapshot.prefs.display_target)?;
    let area = monitor.work_area();
    let left = area.position.x;
    let top = area.position.y;
    let right = left + area.size.width as i32;
    let bottom = top + area.size.height as i32;
    let inset = (24.0 * scale) as i32;
    let gap = (16.0 * scale) as i32;
    match mode_of(snapshot) {
        "taskbar" => Some((left + (area.size.width as i32 - width) / 2, bottom - height - inset)),
        "right" => Some((right - width - inset, top + (area.size.height as i32 - height) / 2)),
        _ => {
            let _ = gap;
            None
        }
    }
}

/// Reconcile the window with the snapshot. Safe to call after every state
/// change: it only builds, resizes, moves or closes when something differs.
pub fn apply(app: &AppHandle, _snapshot: &Snapshot) {
    request(app);
}

/// Reconcile against the store as it is right now.
pub fn apply_current(app: &AppHandle) {
    request(app);
}

/// Ask for one reconcile, on the event loop, behind the window gate.
///
/// The reconcile moves, resizes, builds and closes a window, so it cannot run on
/// an IPC thread (every window getter there is a synchronous round trip to the
/// loop) and it cannot run inside another window operation (that is the 2026-12-12
/// freeze). It reads the store itself when it runs, so the snapshot a caller
/// holds is deliberately ignored: the newest preference wins.
fn request(app: &AppHandle) {
    let _ = APP.set(app.clone());
    if WIDGET_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::uiop::defer_named(app, "widget-apply", 0, move |app| {
        WIDGET_QUEUED.store(false, Ordering::SeqCst);
        if let Some(snapshot) = latest_snapshot(app) {
            reconcile(app, &snapshot);
        }
    });
}

fn latest_snapshot(app: &AppHandle) -> Option<Snapshot> {
    let state = app.state::<AppState>();
    let store = state.store.lock().ok()?;
    store.snapshot().ok()
}

/// Runs on the event loop, holding the window gate.
fn reconcile(app: &AppHandle, snapshot: &Snapshot) {
    if !snapshot.widget.visible {
        close(app);
        if let Ok(mut live) = LIVE.lock() {
            *live = None;
        }
        return;
    }
    match app.get_webview_window(LABEL) {
        Some(window) => {
            // The widget page is per skin. A skin write used to resize the old
            // page and leave VOID's card on an AURORA desktop; swap the document
            // in place so the card follows the skin immediately.
            let want = page(&snapshot.prefs.skin);
            let current = WIDGET_SPEC.lock().ok().and_then(|slot| slot.clone());
            if current.as_deref() != Some(want) {
                /* The page is an asset name, not a navigable absolute URL. A
                   skin change is a rebuild; a session that just opened the
                   widget has the spec already, so this only fires for a real
                   skin change. */
                rebuild(app);
                return;
            }
            sync(app, &window, snapshot)
        }
        None => build(app.clone()),
    }
}

fn build(app: AppHandle) {
    if BUILDING.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::uiop::defer_named(&app, "widget-build", 0, move |app| {
        crate::boot::mark("widget-build-begin");
        // Read the preference on the event loop, immediately before the window
        // is built: a build scheduled a second earlier must not carry a skin the
        // user has already replaced.
        let result = match latest_snapshot(app) {
            Some(snapshot) => create(app, &snapshot),
            None => Err("E_WIDGET: no state for the widget".to_string()),
        };
        match result {
            Ok(()) => {
                if let Some(window) = app.get_webview_window(LABEL) {
                    let _ = window.show();
                    crate::boot::mark("widget-shown");
                    let _ = app.emit("vov://widget-shown", ());
                }
            }
            Err(error) => eprintln!("{error}"),
        }
        BUILDING.store(false, Ordering::SeqCst);
        // A skin write that landed while this window was being built is picked
        // up on a later turn, so a widget cannot stay on the previous skin until
        // the next unrelated state change.
        crate::uiop::defer_named(app, "widget-recheck", 120, |app| apply_current(app));
    });
}

fn create(app: &AppHandle, snapshot: &Snapshot) -> Result<(), String> {
    let (width, height) = logical_size(snapshot);
    crate::boot::mark("widget-create-begin");
    let window = tauri::WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App(page(&snapshot.prefs.skin).into()),
    )
    .title("Void Of Voltage · Widget")
    .inner_size(width, height)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    .skip_taskbar(true)
    .always_on_top(snapshot.prefs.widget_topmost)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()
    .map_err(|error| format!("E_WIDGET: {error}"))?;
    crate::boot::mark("widget-created");
    // The builder's logical size is not honoured as-is for this transparent,
    // non-resizable window (the width came back wider than asked), so pin the
    // physical size once the window exists.
    if let Ok(scale) = window.scale_factor() {
        let wanted = tauri::PhysicalSize::new(
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        );
        let _ = window.set_size(wanted);
    }
    place(&window, snapshot)?;
    window
        .set_ignore_cursor_events(snapshot.prefs.widget_click_through)
        .map_err(|error| format!("E_WIDGET: click-through: {error}"))?;
    if let Ok(mut slot) = WIDGET_SPEC.lock() {
        *slot = Some(page(&snapshot.prefs.skin).to_string());
    }
    WIDGET_REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// Put the window at the remembered position, or at the default corner the
/// first time, and clamp it into a work area either way.
fn place(window: &WebviewWindow, snapshot: &Snapshot) -> Result<(), String> {
    APPLYING.store(true, Ordering::SeqCst);
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    let size = window
        .outer_size()
        .map_err(|error| format!("E_WIDGET: size: {error}"))?;
    let (width, height) = (size.width as i32, size.height as i32);
    let (x, y) = match anchored(window, snapshot, width, height, scale) {
        Some(position) => position,
        None => {
            let target = snapshot.prefs.display_target.as_str();
            let on_target = match (snapshot.widget.x, snapshot.widget.y) {
                // The default stays "primary" for existing installs: a card the
                // owner already dragged to another monitor keeps its remembered
                // position instead of being yanked home by the new preference.
                (Some(_x), Some(_y)) if target != "secondary" && !target.starts_with("mon:") => true,
                (Some(x), Some(y)) => chosen_monitor(window, target)
                    .map(|monitor| {
                        let area = monitor.work_area();
                        let cx = x + width / 2;
                        let cy = y + height / 2;
                        cx >= area.position.x
                            && cx < area.position.x + area.size.width as i32
                            && cy >= area.position.y
                            && cy < area.position.y + area.size.height as i32
                    })
                    .unwrap_or(false),
                _ => false,
            };
            if on_target {
                (snapshot.widget.x.unwrap(), snapshot.widget.y.unwrap())
            } else {
                default_position_for(window, snapshot, width, height, scale)
            }
        }
    };
    let (x, y) = clamp(window, x, y, width, height, scale);
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|error| format!("E_WIDGET: position: {error}"))?;
    remember(x, y, width, height, scale, snapshot);
    APPLYING.store(false, Ordering::SeqCst);
    Ok(())
}

fn default_position_for(window: &WebviewWindow, snapshot: &Snapshot, width: i32, _height: i32, scale: f64) -> (i32, i32) {
    let monitor = chosen_monitor(window, &snapshot.prefs.display_target);
    match monitor {
        Some(monitor) => {
            let area = monitor.work_area();
            let inset = (DEFAULT_INSET * scale) as i32;
            (
                area.position.x + area.size.width as i32 - width - inset,
                area.position.y + inset,
            )
        }
        None => (0, 0),
    }
}

fn default_position(window: &WebviewWindow, width: i32, _height: i32, scale: f64) -> (i32, i32) {
    let monitor = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten());
    match monitor {
        Some(monitor) => {
            let area = monitor.work_area();
            let inset = (DEFAULT_INSET * scale) as i32;
            (
                area.position.x + area.size.width as i32 - width - inset,
                area.position.y + inset,
            )
        }
        None => (0, 0),
    }
}

/// Keep the whole card inside a work area. A position left on a monitor that no
/// longer exists falls back to the primary work area instead of staying lost.
fn clamp(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32, scale: f64) -> (i32, i32) {
    let monitors = window.available_monitors().unwrap_or_default();
    if monitors.is_empty() {
        return (x, y);
    }
    let cx = x + width / 2;
    let cy = y + height / 2;
    let target = monitors.iter().find(|monitor| {
        let area = monitor.work_area();
        let left = area.position.x;
        let top = area.position.y;
        cx >= left
            && cx < left + area.size.width as i32
            && cy >= top
            && cy < top + area.size.height as i32
    });
    let Some(monitor) = target else {
        return default_position(window, width, height, scale);
    };
    let area = monitor.work_area();
    let left = area.position.x;
    let top = area.position.y;
    let max_x = (left + area.size.width as i32 - width).max(left);
    let max_y = (top + area.size.height as i32 - height).max(top);
    (x.clamp(left, max_x), y.clamp(top, max_y))
}

fn remember(x: i32, y: i32, width: i32, _height: i32, scale: f64, snapshot: &Snapshot) {
    if let Ok(mut live) = LIVE.lock() {
        *live = Some(Live {
            left: x,
            top: y,
            width,
            scale,
            click_through: snapshot.prefs.widget_click_through,
            locked: snapshot.prefs.widget_locked,
        });
    }
}

fn sync(app: &AppHandle, window: &WebviewWindow, snapshot: &Snapshot) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let (want_w, want_h) = logical_size(snapshot);
    let current = window.inner_size().unwrap_or_default();
    let want_w_px = (want_w * scale).round() as u32;
    let want_h_px = (want_h * scale).round() as u32;
    let size_changed = (current.width as i64 - want_w_px as i64).abs() > 1
        || (current.height as i64 - want_h_px as i64).abs() > 1;
    if size_changed {
        let _ = window.set_size(tauri::LogicalSize::new(want_w, want_h));
        /* set_size is asynchronous and this runs on the event loop, where a
           sleep would stall every other message. The placement is a follow-up
           job instead: the shell has the new width by then, and an idle app is
           never parked inside a sleep loop. */
        let next = snapshot.clone();
        crate::uiop::defer_named(app, "widget-place", 180, move |app| {
            if let Some(window) = app.get_webview_window(LABEL) {
                place_window(&window, &next);
            }
        });
        return;
    }
    place_window(window, snapshot);
}

/// Put the card where the preference says, and remember the result.
fn place_window(window: &WebviewWindow, snapshot: &Snapshot) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let (want_w, want_h) = logical_size(snapshot);
    let want_w_px = (want_w * scale).round() as u32;
    let want_h_px = (want_h * scale).round() as u32;
    APPLYING.store(true, Ordering::SeqCst);
    let size = window
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new(want_w_px, want_h_px));
    let (width, height) = (size.width as i32, size.height as i32);
    let current_pos = window
        .outer_position()
        .unwrap_or(PhysicalPosition::new(0, 0));
    let (x, y) = match anchored(window, snapshot, width, height, scale) {
        Some(position) => position,
        None => match (snapshot.widget.x, snapshot.widget.y) {
            (Some(x), Some(y)) => (x, y),
            _ => (current_pos.x, current_pos.y),
        },
    };
    let (x, y) = clamp(window, x, y, width, height, scale);
    if (current_pos.x - x).abs() > 1 || (current_pos.y - y).abs() > 1 {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    let _ = window.set_ignore_cursor_events(snapshot.prefs.widget_click_through);
    let want_top = snapshot.prefs.widget_topmost;
    if window
        .is_always_on_top()
        .map(|on| on != want_top)
        .unwrap_or(true)
    {
        let _ = window.set_always_on_top(want_top);
    }
    remember(x, y, width, height, scale, snapshot);
    APPLYING.store(false, Ordering::SeqCst);
}

fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
    if let Ok(mut slot) = WIDGET_SPEC.lock() {
        *slot = None;
    }
}

/// Replace the widget window after a skin change. Closing and rebuilding from
/// `WebviewUrl::App` avoids the absolute-URL navigation that produced
/// `edge://widget-void.html/` and WebView2's ERR_INVALID_URL.
fn rebuild(app: &AppHandle) {
    if WIDGET_REBUILDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    close(app);
    let handle = app.clone();
    std::thread::spawn(move || {
        // The replacement is built only after the old window object is gone, and
        // the build itself takes the window gate: creating a WebView2 inside the
        // teardown of another one is what wedges the loop (same class of bug as
        // the settings window).
        for _ in 0..80 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if handle.get_webview_window(LABEL).is_none() {
                break;
            }
        }
        crate::uiop::defer_named(&handle, "widget-rebuild", 180, move |app| {
            WIDGET_REBUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
            build(app.clone());
        });
    });
}

/// Turn the widget on or off: persist first, then let the shell reconcile.
pub fn set_visible(app: &AppHandle, on: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let snapshot = {
        let mut store = state
            .store
            .lock()
            .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
        store
            .set_widget_visible(on)
            .map_err(|error| format!("E_WIDGET: {error}"))?;
        store
            .snapshot()
            .map_err(|error| format!("E_WIDGET: {error}"))?
    };
    let _ = app.emit("vov://state", &snapshot);
    crate::band_host::refresh(app);
    apply(app, &snapshot);
    Ok(())
}

/// Put the widget back at its default corner and forget the drag, so the next
/// launch also comes up there.
pub fn reset_position(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let snapshot = {
        let mut store = state
            .store
            .lock()
            .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
        store
            .clear_widget_position()
            .map_err(|error| format!("E_WIDGET: {error}"))?;
        store
            .snapshot()
            .map_err(|error| format!("E_WIDGET: {error}"))?
    };
    let _ = app.emit("vov://state", &snapshot);
    crate::band_host::refresh(app);
    if let Some(window) = app.get_webview_window(LABEL) {
        place(&window, &snapshot)?;
    }
    Ok(())
}


/// Start a drag from the current pointer. Runs off the event loop and writes
/// the snapped position back when the button is released.
pub fn drag(app: AppHandle, from_grip: bool) {
    if from_grip {
        GRIP_HELD.store(true, Ordering::SeqCst);
    }
    if DRAGGING.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(window) = app.get_webview_window(LABEL) else {
        DRAGGING.store(false, Ordering::SeqCst);
        GRIP_HELD.store(false, Ordering::SeqCst);
        return;
    };
    let (locked, free) = app
        .state::<AppState>()
        .store
        .lock()
        .map(|store| (store.prefs().widget_locked, store.prefs().display_mode == "card"))
        .unwrap_or((true, false));
    if locked || !free {
        DRAGGING.store(false, Ordering::SeqCst);
        GRIP_HELD.store(false, Ordering::SeqCst);
        return;
    }
    std::thread::spawn(move || {
        let Ok(hwnd) = window.hwnd() else {
            DRAGGING.store(false, Ordering::SeqCst);
            GRIP_HELD.store(false, Ordering::SeqCst);
            return;
        };
        let hwnd = hwnd.0 as isize as *mut core::ffi::c_void;
        let mut cursor = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut cursor) };
        let mut start = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe { GetWindowRect(hwnd, &mut start) };
        let offset_x = cursor.x - start.left;
        let offset_y = cursor.y - start.top;
        let started = std::time::Instant::now();
        loop {
            let down = if from_grip {
                GRIP_HELD.load(Ordering::SeqCst)
            } else {
                (unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } as u16) & 0x8000 != 0
            };
            if !down || started.elapsed() > Duration::from_secs(60) {
                break;
            }
            let mut point = POINT { x: 0, y: 0 };
            if unsafe { GetCursorPos(&mut point) } != 0 {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        point.x - offset_x,
                        point.y - offset_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        let mut end = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe { GetWindowRect(hwnd, &mut end) };
        let width = end.right - end.left;
        let height = end.bottom - end.top;
        let scale = window.scale_factor().unwrap_or(1.0);
        let grid = GRID * scale;
        let snapped_x = ((end.left as f64) / grid).round() * grid;
        let snapped_y = ((end.top as f64) / grid).round() * grid;
        let (x, y) = clamp(
            &window,
            snapped_x.round() as i32,
            snapped_y.round() as i32,
            width,
            height,
            scale,
        );
        settle(&window, end.left, end.top, x, y);
        if let Ok(mut store) = app.state::<AppState>().store.lock() {
            if let Err(error) = store.set_widget_position(x, y) {
                eprintln!("E_WIDGET: {error}");
            }
            if let Ok(snapshot) = store.snapshot() {
                remember(x, y, width, height, scale, &snapshot);
            }
        }
        DRAGGING.store(false, Ordering::SeqCst);
    });
}

/// Ease the window from where the pointer left it to the snapped position.
fn settle(window: &WebviewWindow, from_x: i32, from_y: i32, to_x: i32, to_y: i32) {
    if from_x == to_x && from_y == to_y {
        return;
    }
    let steps = 8;
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let eased = 1.0 - (1.0 - t).powi(3);
        let x = from_x as f64 + (to_x - from_x) as f64 * eased;
        let y = from_y as f64 + (to_y - from_y) as f64 * eased;
        let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// A left-button press anywhere on the desktop. The low-level hook calls this
/// before the click reaches whatever is under the pointer: with click-through on
/// the card ignores the mouse, so the corner grip is the only way to move it.
/// Returns true when the press belonged to the grip and must be swallowed.
pub fn handle_global_click(x: i32, y: i32) -> bool {
    // Called from the low-level mouse hook: a blocking lock here would stall the
    // pointer of the whole machine, so a busy geometry snapshot simply means
    // "not the grip this time" (the next press hits a settled one).
    let live = LIVE.try_lock().ok().and_then(|live| *live);
    let Some(live) = live else { return false };
    if !live.click_through || live.locked {
        return false;
    }
    let grip = (GRIP * live.scale) as i32;
    let inset = (GRIP_INSET * live.scale) as i32;
    let left = live.left + live.width - grip - inset;
    let top = live.top + inset;
    if x >= left && x < left + grip && y >= top && y < top + grip {
        if let Some(app) = APP.get() {
            let app = app.clone();
            std::thread::spawn(move || drag(app, true));
        }
        return true;
    }
    false
}

/// The hook saw the grip release; the drag loop reads this instead of polling
/// the key state, which an injected press does not reliably update.
pub fn grip_released() {
    GRIP_HELD.store(false, Ordering::SeqCst);
}


/// Verification hook: force form/size/pet/click-through at startup so a build
/// can be checked from the command line without editing prefs by hand.
pub fn env_overrides(app: &AppHandle) -> Option<Snapshot> {
    let form = std::env::var("VOV_WIDGET_FORM").ok();
    let size = std::env::var("VOV_WIDGET_SIZE").ok();
    let pet = std::env::var("VOV_WIDGET_PET").ok();
    let click = std::env::var("VOV_WIDGET_CLICK").ok();
    if form.is_none() && size.is_none() && pet.is_none() && click.is_none() {
        return None;
    }
    let state = app.state::<AppState>();
    let mut store = state.store.lock().ok()?;
    if let Some(form) = form {
        let _ = store.set_pref("widgetForm", &serde_json::json!(form));
    }
    if let Some(size) = size {
        let _ = store.set_pref("widgetSize", &serde_json::json!(size));
    }
    if let Some(pet) = pet {
        let _ = store.set_pref("pet", &serde_json::json!(pet));
    }
    if let Some(click) = click {
        let on = click == "1" || click.eq_ignore_ascii_case("true");
        let _ = store.set_pref("widgetClickThrough", &serde_json::json!(on));
    }
    store.snapshot().ok()
}

pub fn is_dragging() -> bool {
    DRAGGING.load(Ordering::SeqCst)
}

pub fn is_applying() -> bool {
    APPLYING.load(Ordering::SeqCst)
}

/// Snap and persist after the OS moved the window in a way that did not come
/// from our own drag.
pub fn on_moved(app: &AppHandle, x: i32, y: i32) {
    if is_dragging() || is_applying() {
        return;
    }
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    let size = window.outer_size().unwrap_or_default();
    let (width, height) = (size.width as i32, size.height as i32);
    let (x, y) = clamp(&window, x, y, width, height, scale);
    if let Ok(mut store) = app.state::<AppState>().store.lock() {
        if let Err(error) = store.set_widget_position(x, y) {
            eprintln!("E_WIDGET: {error}");
        }
    }
}
