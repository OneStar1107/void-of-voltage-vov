//! The tray's right-click menu, drawn by VOV instead of by Windows.
//!
//! Windows paints its own context menus in the system style, so no skin could
//! ever own that surface. This module pops a real window on the cursor instead:
//! one borderless, transparent, always-on-top page per skin, loaded from the skin
//! that is selected at the moment the menu opens, so a skin switch is visible the
//! very next time the menu appears.
//!
//! The page behaves like a menu, not like a dialog: it takes the keyboard while
//! it is up (Esc closes it, the arrow keys walk it), it collapses the moment it
//! loses focus, and it never joins the taskbar or Alt+Tab. Every row runs the
//! same Rust action the old native menu ran, and an action that fails is reported
//! on the menu's own status line instead of disappearing into stderr.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow};
use vov_core::Snapshot;

use crate::AppState;

const LABEL_BASE: &str = "vov-menu";
/// The label of the live menu window. A skin change builds a window under the
/// next generation and destroys the old one afterwards, so the new build never
/// races a label that is still being torn down; `close`/`destroy` are posted to
/// the event loop and can land a frame later.
static MENU_LABEL: Mutex<Option<String>> = Mutex::new(None);
static MENU_LABEL_GEN: AtomicU64 = AtomicU64::new(1);

fn current_label() -> String {
    MENU_LABEL
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_else(|| format!("{LABEL_BASE}-1"))
}

fn set_label(label: &str) {
    if let Ok(mut slot) = MENU_LABEL.lock() {
        *slot = Some(label.to_string());
    }
}
/// One window, one hide handler; a rebuilt window clears this first.
static AUTO_HIDE: AtomicBool = AtomicBool::new(false);
/// WebView2 answers ERROR_BUSY while the taskbar host is still building its own
/// environment, which is exactly when a first right click can arrive.
const ATTEMPTS: u8 = 3;

/// When the menu was last shown, in epoch milliseconds. The blur that Windows
/// sends while the previous foreground window is giving the focus up must not
/// close a menu that has not been seen yet.
static SHOWN_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// Bumped on every show so a watchdog from an earlier appearance retires itself.
static MENU_GENERATION: AtomicU64 = AtomicU64::new(0);
/// The relative asset spec the menu window was built from, e.g.
/// `menu-aurora.html`. Remembered instead of read back every open: the getter is
/// a synchronous WebView2 COM call, and the absolute URL does not round-trip
/// (WebView2 serialises the asset path as `edge://menu-*.html/`), so a string the
/// shell itself wrote is the only stable way to tell which skin is on screen.
static MENU_PAGE: Mutex<Option<String>> = Mutex::new(None);

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_millis() as i64)
        .unwrap_or(0)
}

/// The page and the box it was drawn in, per skin.
///
/// The three menus are three different documents with three different heights
/// (a list, a floating card and a paper slip), so the window is sized by the
/// skin rather than measured from its content.
fn skin_page(skin: &str) -> (&'static str, f64, f64) {
    match skin {
        // Three sizes, each trimmed to the rows it actually draws: the report
        // line no longer reserves a footer row (see each menu CSS), and the
        // menu is a command list, not a panel.
        "aurora" => ("menu-aurora.html", 292.0, 318.0),
        "porcelain" => ("menu-porcelain.html", 276.0, 336.0),
        _ => ("menu-void.html", 240.0, 218.0),
    }
}

/// Open the menu at the cursor. Called from the tray event, which already runs on
/// the event-loop thread: the work is posted so the click that asked for the menu
/// is never blocked by the WebView being built.
pub fn popup(app: &AppHandle) {
    // Right-click → 设置 should open an already painted window; build the hidden
    // settings page while the menu is showing.
    crate::panel::prewarm_settings(app);
    schedule(app.clone(), 0);
}

fn schedule(app: AppHandle, attempt: u8) {
    /* Through the window gate: the popup builds (and on a skin change replaces)
       a WebView2 window, so it must not run inside another window operation. */
    crate::uiop::defer_named(&app, "menu-present", 0, move |app| {
        if let Err(error) = present(app) {
            eprintln!("{error}");
            // Only a window that never came up is worth another round: a
            // placement error would fail the same way again.
            if app.get_webview_window(&current_label()).is_none() && attempt < ATTEMPTS {
                retry(app.clone(), attempt + 1);
            }
        }
    });
}

fn retry(app: AppHandle, attempt: u8) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        schedule(app, attempt);
    });
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(&current_label()) {
        let _ = window.hide();
    }
}

/// Verification hook, in the same family as `VOV_SHOW_PANEL` and
/// `VOV_SHOW_SETTINGS`: `VOV_SHOW_MENU=1` opens the menu a moment after boot, so
/// a build can be screenshotted without driving a right click on the tray icon.
/// It opens at the cursor, which is also how the real menu is placed.
#[allow(dead_code)] // only called when the shell wires it up (see the report)
pub fn env_hook(app: &AppHandle) {
    if std::env::var_os("VOV_SHOW_MENU").is_none() {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2500));
        popup(&handle);
        // Regression hook for the "menu opens on another skin" bug: open the
        // menu, switch the skin through the same path a settings write uses,
        // then open it again in the same process. The second open must rebuild
        // the document, and boot.log records which page each open used.
        if std::env::var_os("VOV_MENU_CYCLE").is_some() {
            std::thread::sleep(Duration::from_millis(1400));
            /* Switch through the preference write, not through apply_pref_skin:
               the menu, the widget and the taskbar read the persisted skin, so a
               hook that only moved the panel's runtime selection would no longer
               exercise the path that matters. */
            let current = crate::panel::current_skin();
            let next = match current {
                "void" => "aurora",
                "aurora" => "porcelain",
                _ => "void",
            };
            let target = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                match crate::commands::set_pref_value(&target, "skin", serde_json::json!(next)) {
                    Ok(_) => crate::boot::mark("menu-cycle-skin"),
                    Err(error) => eprintln!("E_MENU_CYCLE: {error}"),
                }
            });
            std::thread::sleep(Duration::from_millis(1600));
            popup(&handle);
        }
    });
}

/// Bring the window up for the current skin, near the cursor. Runs on the
/// event-loop thread: a WebView2 built anywhere else comes up blank on Windows.
/// The skin the user chose, read from the store.
///
/// Every other surface takes its document from the persisted preference: the
/// widget, the taskbar page and the settings window. The panel also keeps a
/// runtime selection (panel::current_skin) because a build can fail and the
/// panel test hook can point it at another skin, so a menu that read *that*
/// selection could show one skin while the widget on the same desktop showed
/// another. One preference, one answer.
fn pref_skin(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    let skin = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.snapshot().ok())
        .map(|snapshot| snapshot.prefs.skin);
    skin.unwrap_or_else(|| crate::panel::current_skin().to_string())
}

fn present(app: &AppHandle) -> Result<(), String> {
    let (page, width, height) = skin_page(&pref_skin(app));
    crate::boot::mark(&format!("menu-page:{page}"));
    // A window that was just built already points at this page; only a window
    // that survived a skin switch needs the document swapped. Deriving the new
    // address from the current URL at creation time was the bug that made the
    // menu open on WebView2's "cannot reach this page": the URL of a window that
    // has not navigated yet is about:blank, and a path pasted onto that is not
    // an asset URL.
    let label = current_label();
    let window = match app.get_webview_window(&label) {
        Some(window) => {
            // The menu window outlives every appearance (it is only hidden), so
            // the next open after a skin switch still points at the old skin's
            // document. Navigating it was the bug behind "the tray menu shows a
            // different skin": the asset URL does not survive a URL round-trip
            // (it serialises as `edge://menu-*.html/`), and the old code only
            // navigated when the scheme started with "http", which it does not on
            // this WebView2. Rebuild the window from the skin's relative spec
            // instead - the same rule the settings and widget windows already
            // follow - and its size comes from the same table, so the box and the
            // page can never disagree again.
            let stale = MENU_PAGE
                .lock()
                .ok()
                .map(|slot| slot.as_deref() != Some(page))
                .unwrap_or(true);
            if stale {
                // Build the new skin under the next label, then retire the old
                // window. Destroying and immediately rebuilding the same label is
                // what the settings window had to work around with a wait loop;
                // a fresh label makes the menu open in the same right-click.
                let next = format!(
                    "{LABEL_BASE}-{}",
                    MENU_LABEL_GEN.fetch_add(1, Ordering::SeqCst) + 1
                );
                let fresh = create(app, page, width, height, &next)?;
                let _ = window.destroy();
                fresh
            } else {
                window
            }
        }
        None => create(app, page, width, height, &label)?,
    };
    size_to(&window, width, height)?;
    place(&window, width, height)?;
    // Stamp the show before the blur can arrive, not after: the event handler
    // reads this to tell "the focus has not landed yet" from "the user left".
    SHOWN_AT.store(now_ms(), Ordering::SeqCst);
    window
        .show()
        .map_err(|error| format!("E_MENU: cannot show the menu: {error}"))?;
    let _ = window.set_always_on_top(true);
    // The menu owns the keyboard while it is up. skip_taskbar also sets
    // WS_EX_TOOLWINDOW, which is what keeps it out of Alt+Tab even focused.
    let _ = window.set_focus();
    // Focus alone proved unreliable here: when Windows refuses the foreground
    // hand-off from the tray icon, the menu never owns focus, so the
    // Focused(false) handler below never fires and a click on the desktop left
    // the menu floating. The watchdog closes it on the first press outside the
    // window no matter who owns the foreground.
    spawn_outside_watch(app, &window);
    // The page can still be loading on its first open and would miss this; it
    // reads the state when it loads, and this covers an already warm window.
    let _ = window.eval("window.__vovMenuOpen && window.__vovMenuOpen();");
    Ok(())
}

/// Hide the menu on the first physical mouse press outside its window.
///
/// This is deliberately a small poll rather than another global hook: the menu
/// is open for a few seconds at most, a 30 ms cadence catches every human click,
/// and it does not depend on focus, message pump ownership or the taskbar band
/// being alive (the tray menu also works when the band is off).
fn spawn_outside_watch(app: &AppHandle, window: &WebviewWindow) {
    let generation = MENU_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let window = window.clone();
    std::thread::spawn(move || {
        // Let the opening right-click finish before watching for buttons.
        std::thread::sleep(Duration::from_millis(220));
        let mut was_down = false;
        for _ in 0..900 {
            if MENU_GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if !window.is_visible().unwrap_or(false) {
                return;
            }
            let down = mouse_pressed();
            if down && !was_down {
                let inside = window
                    .hwnd()
                    .ok()
                    .and_then(|hwnd| cursor_inside(hwnd.0 as isize))
                    .unwrap_or(true);
                if !inside {
                    let target = app.clone();
                    let _ = app.clone().run_on_main_thread(move || hide(&target));
                    return;
                }
            }
            was_down = down;
            std::thread::sleep(Duration::from_millis(30));
        }
    });
}

/// Either mouse button currently held down.
fn mouse_pressed() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    let left = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000 != 0 };
    let right = unsafe { GetAsyncKeyState(VK_RBUTTON as i32) as u16 & 0x8000 != 0 };
    left || right
}

/// Whether the cursor is inside a window's physical-pixel rectangle.
fn cursor_inside(hwnd: isize) -> Option<bool> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
    let mut point = POINT { x: 0, y: 0 };
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return None;
    }
    if unsafe { GetWindowRect(hwnd as *mut core::ffi::c_void, &mut rect) } == 0 {
        return None;
    }
    Some(
        point.x >= rect.left
            && point.x < rect.right
            && point.y >= rect.top
            && point.y < rect.bottom,
    )
}

fn create(
    app: &AppHandle,
    page: &str,
    width: f64,
    height: f64,
    label: &str,
) -> Result<WebviewWindow, String> {
    let window = tauri::WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title("Void Of Voltage \u{b7} Menu")
        .inner_size(width, height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(true)
        .focusable(true)
        .visible(false)
        .build()
        .map_err(|error| format!("E_MENU: cannot build the menu window: {error}"))?;
    // The builder's logical size is not honoured as-is for this transparent,
    // non-resizable window, so pin the physical size once it exists.
    size_to(&window, width, height)?;
    set_label(label);
    if let Ok(mut slot) = MENU_PAGE.lock() {
        *slot = Some(page.to_string());
    }
    AUTO_HIDE.store(false, Ordering::SeqCst);
    ensure_auto_hide(&window);
    Ok(window)
}

/// Give the window the exact box the skin was drawn for, in physical pixels.
fn size_to(window: &WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    let scale = window
        .scale_factor()
        .map_err(|error| format!("E_MENU: cannot read the scale factor: {error}"))?;
    let wanted = PhysicalSize::new(
        (width * scale).round() as u32,
        (height * scale).round() as u32,
    );
    let current = window
        .outer_size()
        .map_err(|error| format!("E_MENU: cannot read the menu size: {error}"))?;
    if current.width == wanted.width && current.height == wanted.height {
        return Ok(());
    }
    window
        .set_size(wanted)
        .map_err(|error| format!("E_MENU: cannot size the menu: {error}"))
}

/// Put the menu at the cursor, opening up and to the left when the cursor sits
/// near the right or bottom edge (which is where a tray icon lives), and never
/// outside the work area of the monitor the cursor is on.
///
/// The box comes from the skin table, not from `outer_size`: a window that was
/// just resized for a different skin can still report the old box for a frame,
/// and the menu would then be placed as if it were the previous size.
fn place(window: &WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    let scale = window.scale_factor().unwrap_or(1.0);
    let width = (width * scale).round() as i32;
    let height = (height * scale).round() as i32;
    let cursor = window
        .cursor_position()
        .unwrap_or(PhysicalPosition::new(0.0, 0.0));
    let gap = (2.0 * scale) as i32;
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
    let mut x = cursor.x as i32 + gap;
    let mut y = cursor.y as i32 + gap;
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let left = area.position.x;
        let top = area.position.y;
        let right = left + area.size.width as i32;
        let bottom = top + area.size.height as i32;
        if x + width > right {
            x = cursor.x as i32 - width - gap;
        }
        if y + height > bottom {
            y = cursor.y as i32 - height - gap;
        }
        x = x.clamp(left, (right - width).max(left));
        y = y.clamp(top, (bottom - height).max(top));
    }
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|error| format!("E_MENU: cannot position the menu: {error}"))
}

/// Click outside, or anything that takes the focus away, closes the menu - the
/// same rule the panel follows, so the two never stack.
fn ensure_auto_hide(window: &WebviewWindow) {
    if AUTO_HIDE.swap(true, Ordering::SeqCst) {
        return;
    }
    let target = window.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(false) => {
            // A window that has just been shown reports a blur before the focus
            // it was given lands (the old foreground is still giving it up), and
            // acting on that first event hid the menu the instant it opened.
            let elapsed = now_ms() - SHOWN_AT.load(Ordering::SeqCst);
            if elapsed < 700 {
                return;
            }
            let _ = target.hide();
        }
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = target.hide();
        }
        _ => {}
    });
}

/* ------------------------------------------------------------------ data --- */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuLabels {
    pub refresh: String,
    pub autostart: String,
    pub taskbar: String,
    pub align_left: String,
    pub align_center: String,
    pub align_right: String,
    pub settings: String,
    pub quit: String,
}

/// Everything the three menu pages render. One shape for all three skins, so a
/// row can never show a value the other two would contradict.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuState {
    pub skin: String,
    pub lang: String,
    pub autostart: bool,
    pub side: String,
    pub align: String,
    pub last_read_ms: i64,
    pub labels: MenuLabels,
}

/// What one row did: the state to paint, whether the menu should close now, and
/// how many devices the refresh actually found (real count, never a guess).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuReply {
    pub state: MenuState,
    pub close: bool,
    pub refreshed: Option<usize>,
}

fn label(snapshot: &Snapshot, key: &str) -> String {
    snapshot
        .i18n
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

fn state_of(app: &AppHandle) -> Result<MenuState, String> {
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    let snapshot = store
        .snapshot()
        .map_err(|error| format!("E_SNAPSHOT: {error}"))?;
    drop(store);
    Ok(MenuState {
        skin: pref_skin(app),
        lang: snapshot.lang.clone(),
        // The Run key is the truth for "starts with Windows", the same source the
        // native menu used, so the check mark cannot drift from reality.
        autostart: crate::autostart::read(),
        side: crate::taskbar::current_side(),
        align: crate::taskbar::current_align(),
        // The *timestamp* of the last read, not how long it took: the header
        // prints a clock, and last_read_ms is the duration of the scan.
        last_read_ms: snapshot.last_read,
        labels: MenuLabels {
            refresh: label(&snapshot, "ctxRefresh"),
            autostart: label(&snapshot, "genAutostart"),
            taskbar: label(&snapshot, "taskbarPos"),
            align_left: label(&snapshot, "alignLeft"),
            align_center: label(&snapshot, "alignCenter"),
            align_right: label(&snapshot, "alignRight"),
            settings: label(&snapshot, "settingsTitle"),
            quit: label(&snapshot, "quitApp"),
        },
    })
}

/* -------------------------------------------------------------- commands --- */

#[tauri::command]
pub fn vov_menu_state(app: AppHandle) -> Result<MenuState, String> {
    state_of(&app)
}

#[tauri::command]
pub fn vov_menu_close(app: AppHandle) -> Result<(), String> {
    hide(&app);
    Ok(())
}

/// Run one menu row. Every arm calls the same command or module the native menu
/// called; an arm that fails returns its error text, which the page prints on its
/// status line. Nothing is swallowed.
#[tauri::command]
pub async fn vov_menu_pick(app: AppHandle, action: String) -> Result<MenuReply, String> {
    match action.as_str() {
        "refresh" => {
            // A scan talks to hardware and waits for answers, so it runs off the
            // async thread; the store lock is only taken once it is done.
            let handle = app.clone();
            let snapshot =
                tauri::async_runtime::spawn_blocking(move || crate::probe::refresh_now(&handle))
                    .await
                    .map_err(|error| format!("E_READ: {error}"))??;
            Ok(MenuReply {
                state: state_of(&app)?,
                close: true,
                refreshed: Some(snapshot.devices.len()),
            })
        }
        "autostart" => {
            let next = !crate::autostart::read();
            crate::commands::set_pref_value(&app, "autostart", serde_json::json!(next))?;
            Ok(MenuReply {
                state: state_of(&app)?,
                close: true,
                refreshed: None,
            })
        }
        "settings" => {
            crate::panel::open_settings(&app)?;
            Ok(MenuReply {
                state: state_of(&app)?,
                close: true,
                refreshed: None,
            })
        }
        "quit" => {
            // Read the state before asking the app to stop: after exit(0) the
            // store is on its way out and a snapshot read could fail for a menu
            // that is about to disappear anyway.
            let state = state_of(&app)?;
            app.exit(0);
            Ok(MenuReply {
                state,
                close: true,
                refreshed: None,
            })
        }
        other => {
            if let Some(side) = other.strip_prefix("side:") {
                // The band is rebuilt in place (no process restart); the menu
                // still closes so the new band is not covered by it.
                let state = state_of(&app)?;
                crate::commands::vov_taskbar_side(app.clone(), side.to_string())?;
                return Ok(MenuReply {
                    state,
                    close: true,
                    refreshed: None,
                });
            }
            if let Some(align) = other.strip_prefix("align:") {
                crate::commands::vov_taskbar_align(app.clone(), align.to_string())?;
                return Ok(MenuReply {
                    state: state_of(&app)?,
                    close: true,
                    refreshed: None,
                });
            }
            Err(format!("E_MENU: unknown action {other}"))
        }
    }
}
