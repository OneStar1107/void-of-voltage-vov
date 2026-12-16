use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

const PANELS: [(&str, &str); 3] = [
    ("void", "panel"),
    ("aurora", "panel-aurora"),
    ("porcelain", "panel-porcelain"),
];
static CURRENT: AtomicUsize = AtomicUsize::new(0);
/// Whether a panel window is on screen, tracked by show/hide instead of asked
/// (see panel_visible).
static PANEL_VISIBLE: AtomicBool = AtomicBool::new(false);
static LAST_FOCUS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Panels whose focus-loss handler is already installed; the handler is added
/// once per window, not once per show.
static AUTO_HIDE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
/// Panels whose next close must go through instead of being turned into a hide.
/// The skin swap retires the panels of the other skins; they are closed (not
/// destroyed) so WebView2 tears them down on its own turn, exactly like the
/// settings window, instead of blocking the event loop inside `destroy`.
static CLOSE_OK: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// When the panel was last hidden. The idle watcher closes the panel window
/// after a full minute off screen, which retires its WebView2 renderer; the
/// next open pays the 100-200 ms build again instead of keeping 60-100 MB
/// resident all day. Only set after a panel was actually shown, so a process
/// that never opened one never trims or closes anything.
static HIDDEN_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// One idle watcher per process.
static IDLE_WATCH: OnceLock<()> = OnceLock::new();
/// One close job may be queued at a time; the watcher ticks once a second and
/// must not pile up a job per tick while the event loop is busy.
static CLOSE_PENDING: AtomicBool = AtomicBool::new(false);

/// Page out the idle renderers a few seconds after the panel hides. Closing at
/// 60 s removes them anyway; this is the interim relief for a panel that was
/// opened once and then left hidden while the user keeps working.
const PANEL_IDLE_TRIM: Duration = Duration::from_secs(8);
/// Close (not hide) the panel after this long off screen.
const PANEL_IDLE_CLOSE: Duration = Duration::from_secs(60);

fn hidden_since() -> Option<Instant> {
    *HIDDEN_AT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn note_shown() {
    *HIDDEN_AT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    CLOSE_PENDING.store(false, Ordering::SeqCst);
}

fn note_hidden() {
    *HIDDEN_AT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
}

/// Start the idle watcher. Called once from setup; it does nothing until a
/// panel has been shown and hidden.
pub fn start_idle_watch(app: &AppHandle) {
    if IDLE_WATCH.set(()).is_err() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut trimmed = false;
        let close_after = std::env::var("VOV_PANEL_IDLE_SECS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .map(Duration::from_secs)
            .unwrap_or(PANEL_IDLE_CLOSE);
        loop {
            // Nothing hidden: there is no deadline to watch, so do not wake the
            // thread once a second for the whole session. 5 s granularity costs
            // nothing on an 8 s trim / 60 s close deadline.
            if hidden_since().is_none() {
                trimmed = false;
                std::thread::sleep(Duration::from_millis(5000));
                continue;
            }
            std::thread::sleep(Duration::from_millis(1000));
            let Some(since) = hidden_since() else {
                trimmed = false;
                continue;
            };
            let idle = since.elapsed();
            if !trimmed && idle >= PANEL_IDLE_TRIM {
                trimmed = true;
                let trimmed = crate::memtrim::trim_children();
                crate::boot::mark_t(&format!("panel-idle-trim:{trimmed}"));
            }
            if idle < close_after || CLOSE_PENDING.swap(true, Ordering::SeqCst) {
                continue;
            }
            crate::boot::mark_t(&format!("panel-idle-post:{}", idle.as_secs()));
            crate::uiop::defer_named(&app, "panel-idle-close", 0, move |app| {
                CLOSE_PENDING.store(false, Ordering::SeqCst);
                // A show that landed while this job was queued wins.
                if PANEL_VISIBLE.load(Ordering::SeqCst) {
                    crate::boot::mark("panel-idle-skip-visible");
                    return;
                }
                let Some(since) = hidden_since() else { return };
                if since.elapsed() < close_after {
                    crate::boot::mark("panel-idle-skip-reset");
                    return;
                }
                for (_, label) in PANELS {
                    if let Some(window) = app.get_webview_window(label) {
                        allow_close(label);
                        let _ = window.close();
                        crate::boot::mark("panel-idle-close");
                    }
                }
                *HIDDEN_AT
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                crate::boot::mark("panel-idle-closed");
            });
        }
    });
}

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
            // The hide path has to clear the tracked visibility too: leaving it
            // true made the tray toggle think a hidden panel was still up, and
            // the idle watcher refused to close a panel it believed visible.
            PANEL_VISIBLE.store(false, Ordering::SeqCst);
            note_hidden();
        }
    });
}


/// Page, label and the box each skin's panel was designed for.
fn panel_spec(skin: &str) -> (&'static str, &'static str, f64, f64) {
    match skin {
        "aurora" => ("panel-aurora", "aurora.html", 396.0, 460.0),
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

/// Build one panel window. Must run on the event-loop thread and inside a
/// window-gate job (crate::uiop): a WebView2 window created anywhere else comes
/// up blank, and one created while another window operation is in flight is how
/// the event loop wedged on 2026-12-12.
fn build_now(app: &AppHandle, skin: &str) -> Result<tauri::WebviewWindow, String> {
    let (label, page, width, height) = panel_spec(skin);
    if let Some(existing) = app.get_webview_window(label) {
        return Ok(existing);
    }
    let page_url = page.to_string();
    let window = tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::App(page_url.into()))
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
        .focused(false)
        .build()
        .map_err(|error| format!("E_PANEL: cannot build {label}: {error}"))?;
    // The builder's skip_taskbar does not always survive a hidden prebuild on
    // Windows (measured: the hidden panel still got an APPWINDOW taskbar button
    // titled "Void Of Voltage"). Fix the extended style on the real HWND too.
    let _ = window.set_skip_taskbar(true);
    #[cfg(windows)]
    if let Ok(raw) = window.hwnd() {
        let hwnd = raw.0 as *mut core::ffi::c_void;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_APPWINDOW,
            WS_EX_TOOLWINDOW,
        };
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let cleaned = (ex & !(WS_EX_APPWINDOW as isize)) | WS_EX_TOOLWINDOW as isize;
        if cleaned != ex {
            unsafe {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, cleaned);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED
                        | SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOZORDER
                        | SWP_NOACTIVATE,
                );
            }
        }
    }
    forget_auto_hide(label);
    /* Verification hook (--panel-sticky): the panel normally hides the moment it
       loses focus, and a headless screenshot cannot hold the foreground. With
       the hook it stays up so the real window can be captured. It changes
       nothing about focus, ordering or drawing. */
    if std::env::var_os("VOV_PANEL_STICKY").is_none() {
        ensure_auto_hide(&window);
    }
    Ok(window)
}

/// Build the panel for the selected skin if it does not exist yet.
///
/// Posted rather than built in place: the caller may be the startup path, a tray
/// handler or an IPC command, and every one of them has to take the window gate.
pub fn ensure_current(app: &AppHandle) -> Result<(), String> {
    let skin = current_skin();
    crate::uiop::defer_named(app, "panel-ensure", 0, move |app| {
        if let Err(error) = build_now(app, skin) {
            eprintln!("{error}");
        }
    });
    Ok(())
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

/// Whether a panel is on screen.
///
/// Tracked instead of asked: WebviewWindow::is_visible is a synchronous round
/// trip to the event loop, and a skin write must never wait on the loop it is
/// about to post work to. Asking the windows from an IPC thread is also what
/// made a stuck loop block every command that followed.
fn panel_visible() -> bool {
    PANEL_VISIBLE.load(Ordering::SeqCst)
}


/// Show the currently selected panel near the tray.
pub fn show(app: &AppHandle) -> Result<(), String> {
    clear_focus();
    show_label(app, PANELS[current_index()].1, false, None)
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
    /* No vov://skin broadcast here: this hook shows one skin's panel for a
       screenshot, it does not choose the app's skin. Broadcasting it made the
       tray menu and the taskbar follow a panel the preference never agreed
       with. */
    hide_all(app);
    show_label(app, label, false, None)
}

fn show_label(
    app: &AppHandle,
    label: &str,
    anchor_cursor: bool,
    anchor_x: Option<i32>,
) -> Result<(), String> {
    crate::boot::mark_t("panel-show-request");
    let Some(window) = app.get_webview_window(label) else {
        // Panels are built on demand: four hidden webviews used to cost a
        // renderer each before the first click. The build and the show are
        // posted together, through the window gate, so a click that lands while
        // another window is being built cannot nest a second creation.
        let name = label.to_string();
        let focus = LAST_FOCUS.lock().ok().and_then(|value| value.clone());
        crate::uiop::defer_named(app, "panel-build-show", 0, move |app| {
            let skin = PANELS
                .iter()
                .find(|(_, window_label)| **window_label == name)
                .map(|(skin, _)| *skin)
                .unwrap_or("void");
            match build_now(app, skin) {
                Ok(window) => {
                    let _ = present_window(app, &window, anchor_cursor, anchor_x);
                    crate::boot::mark_t("panel-show-presented");
                    if let Some(id) = focus.clone() {
                        let _ = app.emit("vov://panel-focus", id);
                    }
                    prewarm_settings(app);
                }
                Err(error) => eprintln!("{error}"),
            }
        });
        return Ok(());
    };
    ensure_auto_hide(&window);
    present_window(app, &window, anchor_cursor, anchor_x)?;
    crate::boot::mark_t("panel-show-presented");
    if let Some(id) = LAST_FOCUS.lock().ok().and_then(|value| value.clone()) {
        let _ = app.emit("vov://panel-focus", id);
    }
    // The gear in the panel is the other way into settings: warm that window
    // while the owner is looking at the panel, so the click shows it instantly.
    prewarm_settings(app);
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
    PANEL_VISIBLE.store(true, Ordering::SeqCst);
    note_shown();
    let _ = window.emit("vov://panel-shown", ());
    Ok(())
}

pub fn hide_all(app: &AppHandle) {
    let had_panel = PANEL_VISIBLE.load(Ordering::SeqCst);
    PANEL_VISIBLE.store(false, Ordering::SeqCst);
    let mut any = had_panel;
    for (_, label) in PANELS {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.hide();
            any = true;
        }
    }
    if any {
        note_hidden();
    }
}

pub fn hide(app: &AppHandle) -> Result<(), String> {
    hide_all(app);
    Ok(())
}

pub fn toggle(app: &AppHandle) {
    if panel_visible() {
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
    let was_visible = panel_visible();
    let settings_open = app.get_webview_window(SETTINGS_LABEL).is_some()
        && SETTINGS_WANT_SHOW.load(Ordering::SeqCst);
    let Some(label) = panel_label(skin) else { return };
    let index = PANELS
        .iter()
        .position(|(_, panel_label)| *panel_label == label)
        .unwrap_or(0);
    CURRENT.store(index, Ordering::SeqCst);
    let _ = app.emit("vov://skin", PANELS[index].0);

    /* Three separate turns, because WebView2 cannot survive two window
       operations in one: build the new panel, then retire the old ones, then let
       the settings window follow. Doing the build and the retire in one turn is
       what the 0.9.2.3 comment above used to allow; closing the settings window
       during that same turn is what wedged the UI thread on 2026-12-12. */
    /* The settings window is the surface the owner is looking at, so its swap is
       queued first and the invisible panel is built a moment later: the visible
       change should never wait behind a window nobody can see. The delay is what
       makes that order hold - two zero-delay jobs are posted by two threads and
       can arrive in either order. */
    if settings_open {
        let _ = open_settings(app);
    }
    let panel_delay = if settings_open { 600 } else { 0 };
    let next_skin = PANELS[index].0;
    crate::uiop::defer_named(app, "panel-skin-build", panel_delay, move |app| {
        crate::boot::mark_t("skin-apply-begin");
        let built = build_now(app, next_skin);
        crate::boot::mark_t("skin-apply-built");
        match built {
            Ok(window) => {
                // Hide the other skins' panels now (a hide is not a teardown) so
                // two panels are never on screen together, then show this one.
                hide_all(app);
                if was_visible {
                    let _ = present_window(app, &window, false, None);
                }
            }
            Err(error) => eprintln!("{error}"),
        }
        crate::uiop::defer_named(app, "panel-skin-retire", 300, move |app| {
            /* Read the selection when the job runs, not when it was posted: a
               second skin write while this one waited must not retire the panel
               that write has just built. */
            let keep = PANELS[current_index()].1;
            for (_, window_label) in PANELS {
                if window_label == keep {
                    continue;
                }
                if let Some(window) = app.get_webview_window(window_label) {
                    forget_auto_hide(window_label);
                    allow_close(window_label);
                    let _ = window.close();
                    crate::boot::mark_t(&format!("skin-apply-retire:{window_label}"));
                }
            }
            crate::boot::mark_t("skin-apply-done");
        });
    });
}

const SETTINGS_LABEL: &str = "settings";

/* One settings window, one box, one document at a time.
 *
 * The window used to be closed and rebuilt for every skin, which is what the
 * owner saw as a white flash, a jump to the middle of the screen and about two
 * seconds of waiting: the old surface vanished, a new WebView2 was created
 * (that alone is several hundred milliseconds), the new document loaded, and
 * center() put it somewhere else. A skin is a document, not a window, so the
 * window now stays and the document is swapped in place.
 *
 * All three skins are laid out in the same box. Their pages are fluid (grid and
 * flex with minmax), so they fill it without a redesign.
 */
const SETTINGS_WIDTH: f64 = 1120.0;
const SETTINGS_HEIGHT: f64 = 780.0;

/// The document the settings window is showing right now ("settings-void.html").
static SETTINGS_DOC: Mutex<Option<&'static str>> = Mutex::new(None);
/// The section the owner is on ("look"), reported by the page. It is carried
/// across a document swap, so a skin switch no longer throws them to page 01.
static SETTINGS_PAGE: Mutex<Option<String>> = Mutex::new(None);
/// The origin the page itself reported ("http://tauri.localhost"). A navigation
/// has to go to exactly that origin: it is where the asset protocol serves the
/// app from, and it is not the same string on every platform.
static SETTINGS_ORIGIN: Mutex<Option<String>> = Mutex::new(None);
static SETTINGS_REQ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// True from an open request until the user hides settings (close/Esc/Alt+F4).
static SETTINGS_WANT_SHOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// True once the loaded document has painted (reported by RP.settingsReady).
static SETTINGS_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn settings_doc(skin: &str) -> &'static str {
    match skin {
        "aurora" => "settings-aurora.html",
        "porcelain" => "settings-porcelain.html",
        _ => "settings-void.html",
    }
}

/// The ground each document paints itself, inline in its head.
///
/// The old document is covered with the NEW skin's ground just before the swap,
/// so the window never shows WebView2's white default between two documents.
fn settings_ground(skin: &str) -> &'static str {
    match skin {
        "aurora" => "#f5f5f7",
        "porcelain" => "#fafaf8",
        _ => "#0a0a0c",
    }
}

fn settings_query(page: Option<&str>) -> String {
    match page {
        Some(id) if !id.is_empty() => format!("?page={id}"),
        _ => String::new(),
    }
}

fn settings_url(origin: &str, doc: &str, page: Option<&str>) -> String {
    format!("{}/{}{}", origin.trim_end_matches('/'), doc, settings_query(page))
}

/// Deep link for verification: VOV_SETTINGS_PAGE=look opens on that section.
fn settings_env_page() -> Option<String> {
    match std::env::var("VOV_SETTINGS_PAGE") {
        Ok(page_id) if !page_id.is_empty() => Some(page_id),
        _ => None,
    }
}

/// The section to open on: what the page last reported, else the deep link.
fn settings_open_page() -> Option<String> {
    SETTINGS_PAGE
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .or_else(settings_env_page)
}

/// Record what the running settings page is showing.
///
/// The page reports its own origin and section; both are used by the next
/// navigation, so nothing here has to guess a URL or a page id.
pub(crate) fn note_settings_page(label: &str, page: &str, origin: &str) {
    if label != SETTINGS_LABEL {
        return;
    }
    if !page.is_empty() {
        if let Ok(mut slot) = SETTINGS_PAGE.lock() {
            *slot = Some(page.to_string());
        }
    }
    if !origin.is_empty() && origin != "null" {
        if let Ok(mut slot) = SETTINGS_ORIGIN.lock() {
            *slot = Some(origin.to_string());
        }
    }
}

/// Open the settings window, or bring the open one to the current skin.
///
/// Coalesced: a burst of requests produces one job, and that job reads the
/// current skin when it runs. It is a window-gate job like every other window
/// operation, so it can never execute inside another window being built.
fn settings_ground_color(skin: &str) -> tauri::window::Color {
    match skin {
        "aurora" => tauri::window::Color(0xf5, 0xf5, 0xf7, 0xff),
        "porcelain" => tauri::window::Color(0xfa, 0xfa, 0xf8, 0xff),
        _ => tauri::window::Color(0x0a, 0x0a, 0x0c, 0xff),
    }
}

fn show_settings_window(app: &AppHandle, window: &tauri::WebviewWindow, skin: &str) {
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit("vov://settings-open", skin);
}

/// Open the settings window, or bring the open one to the current skin.
///
/// Coalesced: a burst of requests produces one job, and that job reads the
/// current skin when it runs. It is a window-gate job like every other window
/// operation, so it can never execute inside another window being built.
///
/// The window is built HIDDEN with the skin's own ground as its WebView2
/// background, centred while hidden, and only shown once the document has
/// reported first paint (RP.settingsReady → vov_settings_ready). That removes
/// the white default frame and the visible jump the old visible-build +
/// centre-after-build path produced.
pub fn open_settings(app: &AppHandle) -> Result<(), String> {
    SETTINGS_WANT_SHOW.store(true, Ordering::SeqCst);
    if SETTINGS_REQ.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    crate::boot::mark_t("settings-open-request");
    crate::uiop::defer_named(app, "settings-open", 0, move |app| {
        SETTINGS_REQ.store(false, Ordering::SeqCst);
        if let Err(error) = reconcile_settings(app) {
            eprintln!("{error}");
        }
    });
    Ok(())
}

/// Make the one settings window show the current skin.
fn reconcile_settings(app: &AppHandle) -> Result<(), String> {
    let skin = current_skin();
    let doc = settings_doc(skin);
    let Some(window) = app.get_webview_window(SETTINGS_LABEL) else {
        return create_settings(app, skin);
    };
    let shown = SETTINGS_DOC
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|doc| (*doc).to_string()));
    if shown.as_deref() != Some(doc) {
        let page = settings_open_page();
        return navigate_settings(app, &window, skin, page.as_deref());
    }
    let _ = window.set_title(&format!("Void Of Voltage · {skin}"));
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    if SETTINGS_READY.load(Ordering::SeqCst) && SETTINGS_WANT_SHOW.load(Ordering::SeqCst) {
        show_settings_window(app, &window, skin);
    }
    // If the hidden preload is still loading, note_settings_ready() shows it.
    crate::adapt::prewarm(app);
    Ok(())
}

/// Swap the document of the open window in place.
///
/// The window itself never moves: same handle, same position, same box. The old
/// document covers itself in the new skin's ground first, and the new document
/// has that ground inline in its head, so no white frame can appear between the
/// two. Both calls are posted to the webview in this order, on one permit.
fn navigate_settings(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    skin: &str,
    page: Option<&str>,
) -> Result<(), String> {
    crate::boot::mark_t("settings-navigate-begin");
    let visible_before = window.is_visible().unwrap_or(false);
    let origin = SETTINGS_ORIGIN
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(|| "http://tauri.localhost".to_string());
    let url = settings_url(&origin, settings_doc(skin), page);
    let curtain = format!(
        "(function(){{var c=document.getElementById('vov-skin-curtain');if(!c){{c=document.createElement('div');c.id='vov-skin-curtain';document.documentElement.appendChild(c);}}c.style.cssText='position:fixed;inset:0;z-index:2147483647;pointer-events:none;background:{}';}})()",
        settings_ground(skin)
    );
    let _ = window.eval(&curtain);
    let parsed = tauri::Url::parse(&url)
        .map_err(|error| format!("E_SETTINGS: cannot parse {url}: {error}"))?;
    SETTINGS_READY.store(false, Ordering::SeqCst);
    window
        .navigate(parsed)
        .map_err(|error| format!("E_SETTINGS: cannot navigate: {error}"))?;
    crate::boot::mark_t("settings-navigate-posted");
    if let Ok(mut slot) = SETTINGS_DOC.lock() {
        *slot = Some(settings_doc(skin));
    }
    let _ = window.set_title(&format!("Void Of Voltage · {skin}"));
    if visible_before {
        /* A visible skin swap keeps the existing curtain + in-place navigate
           behaviour: the window stays where it is and never disappears. */
        let _ = window.show();
        crate::boot::mark_t("settings-show-returned");
        let _ = window.set_focus();
        crate::boot::mark_t("settings-focus-returned");
        let _ = app.emit("vov://settings-open", skin);
    }
    // A hidden preload is shown by note_settings_ready() once the new document
    // has painted; never show a half-loaded document.
    crate::boot::mark_t("settings-navigate-done");
    crate::adapt::prewarm(app);
    Ok(())
}

/// Build the window HIDDEN. Must run on the event loop, holding the window gate.
fn create_settings(app: &AppHandle, skin: &str) -> Result<(), String> {
    crate::boot::mark_t("settings-create");
    let doc = settings_doc(skin);
    let page = settings_open_page();
    let spec = format!("{doc}{}", settings_query(page.as_deref()));
    let window = tauri::WebviewWindowBuilder::new(
        app,
        SETTINGS_LABEL,
        tauri::WebviewUrl::App(spec.into()),
    )
    .title(format!("Void Of Voltage · {skin}"))
    .inner_size(SETTINGS_WIDTH, SETTINGS_HEIGHT)
    .decorations(false)
    .resizable(false)
    .visible(false)
    .background_color(settings_ground_color(skin))
    .build()
    .map_err(|error| format!("E_SETTINGS: {error}"))?;
    // Centre while hidden: the first visible frame is already at the final box.
    let _ = window.center();
    if let Ok(mut slot) = SETTINGS_DOC.lock() {
        *slot = Some(doc);
    }
    SETTINGS_READY.store(false, Ordering::SeqCst);
    crate::boot::mark_t("settings-built");
    crate::adapt::prewarm(app);
    // Safety net: if the page never reports ready (load error), reveal after a
    // bounded wait rather than leaving the window invisible forever. This only
    // runs when the owner actually asked for settings.
    crate::uiop::defer_named(app, "settings-reveal-fallback", 1800, move |app| {
        if !SETTINGS_WANT_SHOW.load(Ordering::SeqCst) || SETTINGS_READY.load(Ordering::SeqCst) {
            return;
        }
        if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
            if !window.is_visible().unwrap_or(false) {
                let skin = current_skin();
                SETTINGS_READY.store(true, Ordering::SeqCst);
                show_settings_window(app, &window, skin);
            }
        }
    });
    Ok(())
}

/// Called by the page once its first paint is done (vov_settings_ready). A
/// hidden preload just flips the flag; an open request is shown now.
pub fn note_settings_ready(app: &AppHandle) {
    SETTINGS_READY.store(true, Ordering::SeqCst);
    if !SETTINGS_WANT_SHOW.load(Ordering::SeqCst) {
        return;
    }
    crate::uiop::defer_named(app, "settings-show-ready", 0, move |app| {
        if !SETTINGS_WANT_SHOW.load(Ordering::SeqCst) || !SETTINGS_READY.load(Ordering::SeqCst) {
            return;
        }
        if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
            if !window.is_visible().unwrap_or(false) {
                let skin = current_skin();
                show_settings_window(app, &window, skin);
            }
        }
    });
}

/// Let a CloseRequested (Alt+F4) hide the window instead of destroying it.
pub fn note_settings_closed() {
    SETTINGS_WANT_SHOW.store(false, Ordering::SeqCst);
}

/// Create/refresh the hidden settings page when the tray menu opens, so choosing
/// “设置” shows an already painted window.
pub fn prewarm_settings(app: &AppHandle) {
    crate::uiop::defer_named(app, "settings-prewarm", 120, move |app| {
        let skin = current_skin();
        let doc = settings_doc(skin);
        if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
            let shown = SETTINGS_DOC.lock().ok().and_then(|slot| *slot);
            if shown != Some(doc) {
                let page = settings_open_page();
                if let Err(error) = navigate_settings(app, &window, skin, page.as_deref()) {
                    eprintln!("{error}");
                }
            }
            return;
        }
        if let Err(error) = create_settings(app, skin) {
            eprintln!("{error}");
        }
    });
}

/// Close the settings window on the event-loop thread. It is HIDDEN, not
/// destroyed: reopening shows the already loaded page without a new WebView2.
pub fn close_settings(app: &AppHandle) {
    SETTINGS_WANT_SHOW.store(false, Ordering::SeqCst);
    if app.get_webview_window(SETTINGS_LABEL).is_none() {
        return;
    }
    crate::uiop::defer_named(app, "settings-close", 0, move |app| {
        if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
            let _ = window.hide();
        }
        // Keep SETTINGS_PAGE and the loaded page: the section, scroll position
        // and reported origin stay valid because the document is not destroyed.
    });
}

/// Minimize the settings window to the taskbar. Unlike closing (which hides it
/// and removes the VOV taskbar button), the window stays a real minimized
/// window, so its taskbar icon remains until the owner closes it.
pub fn minimize_settings(app: &AppHandle) {
    if app.get_webview_window(SETTINGS_LABEL).is_none() {
        return;
    }
    crate::uiop::defer_named(app, "settings-minimize", 0, move |app| {
        if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
            let _ = window.minimize();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{settings_url, settings_query};

    /* The settings address is built from the origin the page reported and a
     * relative asset name. The old code cached a tauri::Url and turned the app
     * address into edge://settings-void.html/ - an empty path serialised as "/",
     * which WebView2 answered with ERR_INVALID_URL. Building the string from the
     * page's own origin cannot do that. */
    #[test]
    fn the_settings_url_keeps_the_reported_origin_and_the_section() {
        assert_eq!(
            settings_url("http://tauri.localhost", "settings-aurora.html", Some("look")),
            "http://tauri.localhost/settings-aurora.html?page=look"
        );
        assert_eq!(
            settings_url("http://tauri.localhost/", "settings-void.html", None),
            "http://tauri.localhost/settings-void.html"
        );
        assert_eq!(settings_query(None), "");
        assert_eq!(settings_query(Some("")), "");
        assert_eq!(settings_query(Some("about")), "?page=about");
        for skin in ["void", "aurora", "porcelain"] {
            let doc = super::settings_doc(skin);
            assert!(doc.starts_with("settings-") && doc.ends_with(".html"), "{doc}");
            assert!(!super::settings_ground(skin).is_empty());
        }
    }
}