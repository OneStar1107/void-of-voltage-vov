//! Hover label for the taskbar band, drawn by a native Win32 window.
//!
//! The band is a child of Shell_TrayWnd and is clipped to the taskbar, so it
//! cannot paint above the chip. The label is therefore one top-level popup owned
//! by a dedicated thread with its own message pump: the rest of the app only
//! posts "show this text at this anchor" or "hide". No WebView2 is involved, and
//! no window-gate job is needed either.
//!
//! Hiding does not depend on mouse events. While a label is up the reconcile
//! thread proves every 500 ms that the pointer still rests on the chip the label
//! names, and retires it otherwise; a 30 s cap retires it even then, so a hook
//! Windows silently dropped cannot leave a label on screen forever. Show and
//! hide are the only two ways in or out, and both are idempotent.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, Ellipse, EndPaint, GetDC, GetMonitorInfoW, GetStockObject, GetTextExtentPoint32W,
    GetTextFaceW, InvalidateRect, MonitorFromPoint, ReleaseDC, RoundRect, SelectObject, SetBkMode,
    SetTextColor, SetWindowRgn, UpdateWindow, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_GUI_FONT, DEFAULT_PITCH, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_DONTCARE, FW_MEDIUM, HDC, HFONT, HGDIOBJ, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, SetThreadDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW,
    GetSystemMetrics, PostMessageW, PostQuitMessage, RegisterClassW, SetWindowPos, ShowWindow,
    TranslateMessage, CS_DROPSHADOW, HTTRANSPARENT, HWND_TOPMOST, MA_NOACTIVATE, MSG, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNA, WM_APP, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// How often the watchdog re-proves a visible label. Fast enough that a label
/// left behind by a dropped hook is gone before the owner misses it, slow enough
/// that a resting pointer costs a handful of screen-point hit tests a second.
const RECONCILE_TICK: Duration = Duration::from_millis(500);
/// Hard ceiling on one appearance, measured from the moment it was shown and
/// never extended while the same chip stays hovered.
const MAX_VISIBLE_MS: u64 = 30_000;

/// Class name and window title of the popup. Kept in UTF-16 so the pointers
/// passed to Win32 stay valid for the life of the process.
const CLASS: [u16; 14] = [
    b'V' as u16,
    b'o' as u16,
    b'v' as u16,
    b'H' as u16,
    b'o' as u16,
    b'v' as u16,
    b'e' as u16,
    b'r' as u16,
    b'L' as u16,
    b'a' as u16,
    b'b' as u16,
    b'e' as u16,
    b'l' as u16,
    0,
];
/// The face the CSS names first. Segoe UI Variable ships with Windows 11;
/// when GDI substitutes another family the label falls back to the stack's
/// Chinese-capable face below.
const FACE: [u16; 23] = [
    b'S' as u16,
    b'e' as u16,
    b'g' as u16,
    b'o' as u16,
    b'e' as u16,
    b' ' as u16,
    b'U' as u16,
    b'I' as u16,
    b' ' as u16,
    b'V' as u16,
    b'a' as u16,
    b'r' as u16,
    b'i' as u16,
    b'a' as u16,
    b'b' as u16,
    b'l' as u16,
    b'e' as u16,
    b' ' as u16,
    b'T' as u16,
    b'e' as u16,
    b'x' as u16,
    b't' as u16,
    0,
];
/// Second face of the CSS stack, used when the variable face is missing.
const FALLBACK_FACE: [u16; 19] = [
    b'M' as u16,
    b'i' as u16,
    b'c' as u16,
    b'r' as u16,
    b'o' as u16,
    b's' as u16,
    b'o' as u16,
    b'f' as u16,
    b't' as u16,
    b' ' as u16,
    b'Y' as u16,
    b'a' as u16,
    b'H' as u16,
    b'e' as u16,
    b'i' as u16,
    b' ' as u16,
    b'U' as u16,
    b'I' as u16,
    0,
];
/// imm32.dll, resolved at run time so no extra windows-sys feature is needed.
const IMM32: [u16; 10] = [
    b'i' as u16,
    b'm' as u16,
    b'm' as u16,
    b'3' as u16,
    b'2' as u16,
    b'.' as u16,
    b'd' as u16,
    b'l' as u16,
    b'l' as u16,
    0,
];

const WM_HOVER_SHOW: u32 = WM_APP + 1;
const WM_HOVER_HIDE: u32 = WM_APP + 2;

// Layout, in logical pixels at 96 dpi, taken from app/ui/tooltip.html: a 6 px
// dot, an 8 px gap and the CSS shorthand 7px 12px 7px 10px around them.
const DOT_LOGICAL: f64 = 6.0;
const GAP_LOGICAL: f64 = 8.0;
const PAD_RIGHT_LOGICAL: f64 = 12.0;
const PAD_LEFT_LOGICAL: f64 = 10.0;
const HEIGHT_LOGICAL: f64 = 30.0;
const MIN_WIDTH_LOGICAL: f64 = 160.0;
const MAX_WIDTH_LOGICAL: f64 = 420.0;
const RADIUS_LOGICAL: f64 = 7.0;
const FONT_PX_LOGICAL: f64 = 12.0;
/// Gap between the pill's bottom edge and the anchor (the chip's top edge).
const ABOVE_GAP_LOGICAL: f64 = 2.0;
/// Fallback when there is no room above the anchor: the label drops below it by
/// this much, the same rule the old WebView placement used.
const BELOW_GAP_LOGICAL: f64 = 18.0;

/// One appearance. The reconcile pass reads it; the hover thread never changes
/// it. The start instant is what the 30 s cap is measured against.
struct Visible {
    /// The chip the label names. The watchdog compares this with the chip under
    /// the pointer, never the text, so a level update cannot defeat it.
    id: String,
    /// What is on screen, so a repeat show for the same chip is recognised and
    /// skipped instead of restarting the clock.
    text: String,
    /// The dot class that goes with the text; a state change alone still has to
    /// repaint, and the state word is part of the text.
    state: String,
    /// When this appearance started. A show for the same chip keeps the old
    /// value, otherwise a page that re-reports its hits could keep a label alive
    /// forever; only a different chip starts a new appearance.
    since: Instant,
    /// Identifies this appearance. show re-checks it after posting, so a hide
    /// that landed meanwhile still wins.
    stamp: u64,
}

/// What the hover thread needs to draw one label. Latest-wins: a later show
/// replaces it, and the posted WM_APP_SHOW only wakes the thread up.
#[derive(Clone)]
struct Payload {
    text: String,
    state: String,
    anchor: (i32, i32),
    dpi: u32,
    light: bool,
}

/// The label that is up right now. It is the only state that allows the window
/// to be visible: show records it before the window appears and hide takes it
/// before the window disappears, so the two can never disagree for long.
static VISIBLE: Mutex<Option<Visible>> = Mutex::new(None);
/// Bumped for every new appearance; used to tell one appearance from another
/// inside show and by the reconcile pass.
static STAMP: AtomicU64 = AtomicU64::new(0);
/// True while the reconcile thread runs. It is started once per process and
/// does nothing at all while no band surface is registered, so an app whose band
/// was torn down pays one lock and an is_empty per tick.
static RECONCILING: AtomicBool = AtomicBool::new(false);
/// True while one WM_APP_SHOW is queued. The payload is latest-wins, so a burst
/// of shows between two paints must post one wake-up, not one per show.
static PENDING: AtomicBool = AtomicBool::new(false);
/// True while the label thread is alive (or was handed the job of creating the
/// window). Guards start/ensure into creating exactly one window.
static HOVER_STARTED: AtomicBool = AtomicBool::new(false);
/// The popup's HWND as a raw integer, so PostMessageW can be called from any
/// thread without a WebView handle or an AppHandle.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The request the WndProc paints from.
static PAYLOAD: Mutex<Option<Payload>> = Mutex::new(None);
/// The label font, cached per DPI. The handle is stored as an integer because a
/// raw GDI handle is not Send; only the hover thread ever dereferences it.
static FONT: Mutex<Option<(u32, isize)>> = Mutex::new(None);

/// The shared state, recovered after a panic elsewhere: it is a plain Option,
/// so a poisoned lock cannot hold a half-written label.
fn visible() -> MutexGuard<'static, Option<Visible>> {
    VISIBLE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn payload() -> MutexGuard<'static, Option<Payload>> {
    PAYLOAD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn font_cache() -> MutexGuard<'static, Option<(u32, isize)>> {
    FONT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn window() -> HWND {
    WINDOW.load(Ordering::SeqCst) as HWND
}

/// The appearance the state records, as a stamp; None means nothing is up.
fn owner_stamp() -> Option<u64> {
    let state = visible();
    state.as_ref().map(|current| current.stamp)
}

/// What the reconcile pass needs from the state: which chip, what is on screen
/// and how long it has been up. Copied out under the lock so the poll never
/// holds it.
struct Showing {
    id: String,
    text: String,
    state: String,
    since: Instant,
    stamp: u64,
}

fn showing() -> Option<Showing> {
    let state = visible();
    state.as_ref().map(|current| Showing {
        id: current.id.clone(),
        text: current.text.clone(),
        state: current.state.clone(),
        since: current.since,
        stamp: current.stamp,
    })
}

/// Whether a label that has been up for age_ms may stay: it must still name the
/// chip under the pointer, and no label may outlive the safety cap.
///
/// Pure, so the rule is testable without a window, a pointer or a chip.
fn survives(shown_id: &str, cursor_chip_id: Option<&str>, age_ms: u64) -> bool {
    if age_ms >= MAX_VISIBLE_MS {
        return false;
    }
    cursor_chip_id == Some(shown_id)
}

/// Whether a show request names exactly the label that is already on screen.
/// Repeats are skipped: they must not restart the watchdog's clock.
fn is_repeat(shown: Option<(&str, &str, &str)>, id: &str, text: &str, state: &str) -> bool {
    matches!(
        shown,
        Some((shown_id, shown_text, shown_state))
            if shown_id == id && shown_text == text && shown_state == state
    )
}

/// Whether the label is already about id, so a show for it repaints the same
/// appearance instead of starting a new one with a fresh 30 s cap.
fn same_chip(shown: Option<&str>, id: &str) -> bool {
    shown == Some(id)
}

/// Ensure the label window exists, then return at once.
///
/// The window belongs to its own thread; this only hands that thread the job
/// when it has not been started yet. It takes no window gate: a native window
/// does not race WebView2 creation, so callers inside a gate job (lib.rs) are
/// safe here.
pub fn ensure(_app: &AppHandle) -> Result<(), String> {
    if !window().is_null() {
        return Ok(());
    }
    spawn_hover();
    Ok(())
}

/// Show the hover label for one chip.
///
/// The id is the chip the label belongs to, not a text: the watchdog retires the
/// label when the pointer stops resting on that chip, so the identity has to
/// come from the band's hit table rather than from the words on screen.
pub fn show(
    app: &AppHandle,
    id: &str,
    text: &str,
    state: &str,
    anchor: Option<(i32, i32)>,
) -> Result<(), String> {
    if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
        trace(&format!(
            "native: show called id={id} anchor={anchor:?} window={:?}",
            window()
        ));
    }
    let hwnd = window();
    if hwnd.is_null() {
        // The label thread may still be starting. The reconcile pass retries
        // every tick, so this hover is delayed, not lost.
        let _ = ensure(app);
        return Ok(());
    }
    // One appearance per chip. The band re-reports its hit rectangles on every
    // render and a resting pointer keeps crossing that bookkeeping again, so the
    // same chip can arrive here many times a second; folding those into a no-op
    // is what keeps the 30 s cap honest.
    let stamp = {
        let mut record = visible();
        let on_screen = record.as_ref().map(|current| {
            (
                current.id.as_str(),
                current.text.as_str(),
                current.state.as_str(),
            )
        });
        if is_repeat(on_screen, id, text, state) {
            return Ok(());
        }
        let stamp = STAMP.fetch_add(1, Ordering::SeqCst) + 1;
        let shown_id = record.as_ref().map(|current| current.id.as_str());
        if same_chip(shown_id, id) {
            // Same chip, new words: still one appearance, so the clock keeps
            // running and the cap expires it instead of being reset forever.
            if let Some(current) = record.as_mut() {
                current.text = text.to_string();
                current.state = state.to_string();
                current.stamp = stamp;
            }
        } else {
            *record = Some(Visible {
                id: id.to_string(),
                text: text.to_string(),
                state: state.to_string(),
                since: Instant::now(),
                stamp,
            });
        }
        stamp
    };
    let anchor = anchor.unwrap_or_else(cursor_point);
    // The taskbar's own theme decides the palette, not the app theme. The two
    // can disagree, and a white label over a white bar is the case this avoids.
    let light = crate::theme::system_uses_light();
    let request = Payload {
        text: text.to_string(),
        state: state.to_string(),
        anchor,
        dpi: dpi_at(anchor),
        light,
    };
    {
        // Hand the request over only while this appearance still owns the
        // label. A hide or a newer show in the meantime owns the window, and
        // painting this text over it would contradict that.
        let record = visible();
        if record.as_ref().map(|current| current.stamp) != Some(stamp) {
            return Ok(());
        }
        *payload() = Some(request);
    }
    if !PENDING.swap(true, Ordering::SeqCst) {
        if unsafe { PostMessageW(hwnd, WM_HOVER_SHOW, 0, 0) } == 0 {
            PENDING.store(false, Ordering::SeqCst);
            retire_if_ours(app, stamp);
            return Err("E_TOOLTIP: hover window is gone".to_string());
        }
    }
    Ok(())
}

/// Hide the label.
///
/// Safe from any thread and after the window is destroyed: the state is taken
/// first, which the watchdog and the painter both obey, and the window call is
/// posted rather than performed here.
pub fn hide(_app: &AppHandle) {
    let cleared = {
        let mut record = visible();
        let taken = record.take();
        // Cleared while the appearance lock is still held, so a show cannot
        // record a newer appearance and have its request wiped by this hide.
        *payload() = None;
        taken.map(|current| current.stamp).unwrap_or(0)
    };
    let hwnd = window();
    if !hwnd.is_null() {
        post_hide(hwnd, cleared);
    }
}

/// Post a hide that remembers which appearance it cleared. The hover thread
/// uses the stamp to ignore a hide that a newer show has already overtaken.
fn post_hide(hwnd: HWND, cleared: u64) {
    unsafe { PostMessageW(hwnd, WM_HOVER_HIDE, cleared as WPARAM, 0) };
}

/// True while a label is up. The click path reads it so the far more common
/// press with nothing to retire does not post anything at all.
pub fn is_visible() -> bool {
    visible().is_some()
}

/// Make the label agree with the chip under the pointer, once.
///
/// This is the only place that decides no label should be up, and it is a level
/// test: it needs no event, so it repairs every way an edge-driven path can lose
/// a step - a hook Windows dropped, a band rebuilt under a resting pointer, and a
/// pointer that was already on a chip when VOV started.
pub fn reconcile(app: &AppHandle) {
    // Verification hook only: the fixed-payload label has no chip under the
    // pointer, so the watchdog would retire it on its next pass.
    if std::env::var_os("VOV_HOVER_TEST").is_some() {
        return;
    }
    // The native window lives on its own thread. This only retries a creation
    // that has not happened yet; with a live window it is one atomic load.
    let _ = ensure(app);
    let surface = crate::taskbar::has_surface();
    let under = if surface {
        crate::taskbar::hover_target()
    } else {
        None
    };
    // VOV_DEBUG_HOVER=1 writes one line a second to hover.log so a hover that
    // produces nothing can be told apart from a hit test that finds no chip.
    // Off by default: an always-on log is a disk write per tick.
    if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
        debug_hover(surface, under.as_ref());
    }
    let (action, stamp) = decide(showing(), under.as_ref());
    let Some(action) = action else { return };
    if let Some(stamp) = stamp {
        // Stamp first, act second: a newer appearance may own the window by the
        // time this pass would touch it.
        if owner_stamp() != Some(stamp) {
            return;
        }
    }
    match action {
        Action::Hide => hide(app),
        Action::Show(id, tip, state, x, y) => {
            let _ = show(app, &id, &tip, &state, Some((x, y)));
        }
    }
}

/// Append one line to the hover log. Only called when VOV_DEBUG_HOVER is set,
/// by the debug pass and by the page's own trace command.
pub fn trace(message: &str) {
    use std::io::Write;
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("hover.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{} page: {message}", crate::taskbar::now_ms());
    }
}

/// One line a second about what this pass saw. A developer hook, not telemetry:
/// it only runs when the environment asks for it and it never leaves the machine.
fn debug_hover(surface: bool, under: Option<&(String, String, String, i32, i32)>) {
    use std::io::Write;
    use std::sync::atomic::AtomicI64;
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = crate::taskbar::now_ms();
    // Only the pass that actually writes moves the clock. Storing on every call
    // would make the difference always one tick and the log would never appear
    // again after its first line.
    if now - LAST.load(Ordering::Relaxed) < 1000 {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("hover.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    let under = under
        .map(|(id, _, _, x, y)| format!("{id}@{x},{y}"))
        .unwrap_or_else(|| "-".to_string());
    let shown = showing().map(|s| s.id).unwrap_or_else(|| "-".to_string());
    let (bands, rects) = crate::taskbar::hit_counts();
    let _ = writeln!(
        file,
        "{now} surface={surface} bands={bands} rects={rects} under={under} shown={shown}"
    );
}

/// What a reconcile pass decided to do, if anything.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    Hide,
    Show(String, String, String, i32, i32),
}

/// The decision, pure: what the label and the pointer say about each other.
///
/// Split out so the whole rule can be tested without a window, a pointer, a chip
/// or an event loop - the failures this thread exists for all come out of this
/// one table, not out of Windows.
fn decide(
    shown: Option<Showing>,
    under: Option<&(String, String, String, i32, i32)>,
) -> (Option<Action>, Option<u64>) {
    match (shown, under) {
        (None, None) => (None, None),
        // No label yet, but the pointer is on a chip: show it. This is the case a
        // crossing-only design loses - the pointer was already resting there.
        (None, Some((id, tip, state, x, y))) => (
            Some(Action::Show(id.clone(), tip.clone(), state.clone(), *x, *y)),
            None,
        ),
        (Some(current), Some((id, tip, state, x, y))) => {
            let age = current.since.elapsed().as_millis() as u64;
            if !survives(&current.id, Some(id), age) {
                // Two different reasons, two different answers: the cap is a
                // retire (the next pass shows the chip again), while a pointer
                // that moved to another chip is a repaint for that chip.
                return if age >= MAX_VISIBLE_MS {
                    (Some(Action::Hide), Some(current.stamp))
                } else {
                    (
                        Some(Action::Show(id.clone(), tip.clone(), state.clone(), *x, *y)),
                        Some(current.stamp),
                    )
                };
            }
            if current.text != *tip || current.state != *state {
                return (
                    Some(Action::Show(id.clone(), tip.clone(), state.clone(), *x, *y)),
                    Some(current.stamp),
                );
            }
            (None, None)
        }
        (Some(current), None) => (Some(Action::Hide), Some(current.stamp)),
    }
}

/// Start the label thread and the reconcile thread. Idempotent, cheap to call
/// from setup: both belong to the process, not to a band generation.
pub fn start(app: &AppHandle) {
    let _ = ensure(app);
    if RECONCILING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    if std::thread::Builder::new()
        .name("vov-hover-watch".into())
        .spawn(move || watch(app))
        .is_err()
    {
        RECONCILING.store(false, Ordering::SeqCst);
        eprintln!("E_TOOLTIP: hover reconcile thread failed to start");
    }
}

fn watch(app: AppHandle) {
    let mut last_cursor: Option<(i32, i32)> = None;
    let mut last_epoch = 0u64;
    loop {
        std::thread::sleep(RECONCILE_TICK);
        let cursor = crate::band_host::cursor_pos();
        let epoch = crate::band_host::surface_epoch();
        // No label showing, pointer resting on the same pixel, band not
        // repainted: nothing can have changed under the pointer. The old loop
        // still ran a full hit test twice a second in that state.
        if !is_visible() && Some(cursor) == last_cursor && epoch == last_epoch {
            continue;
        }
        last_cursor = Some(cursor);
        last_epoch = epoch;
        reconcile(&app);
    }
}

/// Create the label window exactly once. Called from start, ensure and
/// reconcile; the atomic check makes all three idempotent.
fn spawn_hover() {
    if HOVER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    if std::thread::Builder::new()
        .name("vov-hover-label".into())
        .spawn(hover_thread)
        .is_err()
    {
        HOVER_STARTED.store(false, Ordering::SeqCst);
        eprintln!("E_TOOLTIP: hover label thread failed to start");
    }
}

/// Own the popup: register the class, create the (hidden) window, then run a
/// normal message pump. The thread lives for the process.
fn hover_thread() {
    unsafe {
        // This thread owns a raw Win32 window, not a Tauri webview: without a
        // DPI context Windows virtualises its coordinates (a 2560x1600 screen
        // reports 1706x1066), and the pill would be clamped to the wrong place.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(std::ptr::null());
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = CS_DROPSHADOW;
        class.lpfnWndProc = Some(wnd_proc);
        class.hInstance = instance;
        class.lpszClassName = CLASS.as_ptr();
        // 0 here means already registered (the class is process-wide). The
        // CreateWindowExW below is what proves the class usable, so this result
        // is not treated as fatal.
        let _ = RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            CLASS.as_ptr(),
            CLASS.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            // A missing desktop or a broken class does not heal by retrying, so
            // the flag stays set and the failure is logged once.
            eprintln!("E_TOOLTIP: hover label window creation failed");
            return;
        }
        WINDOW.store(hwnd as isize, Ordering::SeqCst);
        disable_ime(hwnd);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        WINDOW.store(0, Ordering::SeqCst);
        HOVER_STARTED.store(false, Ordering::SeqCst);
    }
}

/// What a message needs. None means "not ours": the caller runs
/// DefWindowProcW. Every arm is total, so the procedure never unwinds.
fn handle(hwnd: HWND, msg: u32, wp: WPARAM, _lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_HOVER_SHOW => {
            // One queued wake-up is enough: the payload is latest-wins, and this
            // is where the coalescing flag is released.
            PENDING.store(false, Ordering::SeqCst);
            if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
                trace("native: WM_HOVER_SHOW");
            }
            layout_and_show(hwnd);
            Some(0)
        }
        WM_HOVER_HIDE => {
            // A hide that was overtaken by a newer show must not take that
            // label down: the message carries the stamp it cleared.
            let cleared = wp as u64;
            let stale = owner_stamp()
                .map(|current| current > cleared)
                .unwrap_or(false);
            if !stale {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
            Some(0)
        }
        WM_PAINT => {
            paint(hwnd);
            Some(0)
        }
        // We paint every pixel ourselves, so the default erase would only flash
        // the class background (there is none) over the pill.
        WM_ERASEBKGND => Some(1),
        // Click-through and never activated: the label must not steal a press
        // from the taskbar chip underneath it.
        WM_NCHITTEST => Some(HTTRANSPARENT as LRESULT),
        WM_MOUSEACTIVATE => Some(MA_NOACTIVATE as LRESULT),
        WM_DPICHANGED => {
            // Showing the window on a monitor with another scale sends this. The
            // size measured for the old scale is stale, so re-lay out at the DPI
            // Windows reports instead of hiding and waiting for the next tick.
            let dpi = (wp & 0xFFFF) as u32;
            if let Some(mut request) = payload().clone() {
                request.dpi = dpi;
                *payload() = Some(request);
                layout_and_show(hwnd);
            }
            Some(0)
        }
        WM_DESTROY => {
            WINDOW.store(0, Ordering::SeqCst);
            HOVER_STARTED.store(false, Ordering::SeqCst);
            PENDING.store(false, Ordering::SeqCst);
            *payload() = None;
            let _ = visible().take();
            unsafe { PostQuitMessage(0) };
            Some(0)
        }
        _ => None,
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // A panic must not unwind into user32: unwinding out of an extern "system"
    // callback is undefined behaviour. A caught panic falls back to the default
    // procedure, exactly like an unhandled message.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(hwnd, msg, wp, lp))) {
        Ok(Some(result)) => result,
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Measure the text, size and place the window, then show it.
fn layout_and_show(hwnd: HWND) {
    let Some(request) = payload().clone() else {
        if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
            trace("native: no payload to show");
        }
        return;
    };
    let text_width = measure_text(hwnd, &request.text, request.dpi).unwrap_or(0);
    let scale = scale_of(request.dpi);
    let (width, height) = layout_pill(text_width as f64, scale);
    let (x, y) = place_label(
        work_area_at(request.anchor),
        request.anchor,
        (width, height),
        scale,
    );
    if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
        trace(&format!(
            "native: show text={:?} dpi={} scale={:.2} size={}x{} at {},{} anchor={:?}",
            request.text, request.dpi, scale, width, height, x, y, request.anchor
        ));
    }
    // RoundRectRgn's ellipse is twice the corner radius.
    let corner = ((RADIUS_LOGICAL * scale).round() as i32).max(1) * 2;
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, corner, corner);
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            // Only on failure does the region stay ours to delete; on success
            // the system owns it.
            DeleteObject(region as HGDIOBJ);
        }
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(hwnd, std::ptr::null(), 0);
        // Paint before returning to the message loop so the first composed frame
        // already has the pill instead of a bare popup rectangle.
        UpdateWindow(hwnd);
        ShowWindow(hwnd, SW_SHOWNA);
    }
}

/// Draw the pill from the current payload. Called from WM_PAINT only.
fn paint(hwnd: HWND) {
    let Some(visual) = payload().clone() else {
        return;
    };
    unsafe {
        let mut state: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut state);
        if dc.is_null() {
            return;
        }
        let mut client: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut client) == 0 {
            EndPaint(hwnd, &state);
            return;
        }
        let scale = scale_of(visual.dpi);
        let palette = colors(&visual.state, visual.light);
        let previous_font = select_font(dc, visual.dpi);
        SetBkMode(dc, TRANSPARENT as i32);

        // Fill and border in one RoundRect: the interior takes the brush, the
        // outline takes the pen.
        let fill = CreateSolidBrush(palette.fill);
        let border = CreatePen(PS_SOLID, 1, palette.border);
        let old_brush = select(dc, fill as HGDIOBJ);
        let old_pen = select(dc, border as HGDIOBJ);
        let corner = ((RADIUS_LOGICAL * scale).round() as i32).max(1) * 2;
        RoundRect(dc, 0, 0, client.right, client.bottom, corner, corner);

        // The dot needs a brush and a pen of its own colour; a hollow pen would
        // leave a rim of the border colour around it.
        let dot_px = ((DOT_LOGICAL * scale).round() as i32).max(2);
        let pad_left = (PAD_LEFT_LOGICAL * scale).round() as i32;
        let pad_right = (PAD_RIGHT_LOGICAL * scale).round() as i32;
        let gap = (GAP_LOGICAL * scale).round() as i32;
        let dot_brush = CreateSolidBrush(palette.dot);
        let dot_pen = CreatePen(PS_SOLID, 1, palette.dot);
        let dot_old_brush = select(dc, dot_brush as HGDIOBJ);
        let dot_old_pen = select(dc, dot_pen as HGDIOBJ);
        let dot_top = ((client.bottom - dot_px) / 2).max(0);
        Ellipse(dc, pad_left, dot_top, pad_left + dot_px, dot_top + dot_px);
        restore(dc, dot_old_pen, dot_old_brush);

        SetTextColor(dc, palette.ink);
        let units: Vec<u16> = visual.text.encode_utf16().collect();
        let mut area = RECT {
            left: pad_left + dot_px + gap,
            top: 0,
            right: client.right - pad_right,
            bottom: client.bottom,
        };
        if !units.is_empty() && area.right > area.left {
            DrawTextW(
                dc,
                units.as_ptr(),
                units.len() as i32,
                &mut area,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        restore(dc, old_pen, old_brush);
        restore_font(dc, previous_font);
        for object in [
            fill as HGDIOBJ,
            border as HGDIOBJ,
            dot_brush as HGDIOBJ,
            dot_pen as HGDIOBJ,
        ] {
            if !object.is_null() {
                DeleteObject(object);
            }
        }
        EndPaint(hwnd, &state);
    }
}

/// The font for one DPI, cached. GDI font creation is the expensive part of a
/// repaint, and the DPI only changes between shows.
fn font_for(dpi: u32) -> HFONT {
    let mut cache = font_cache();
    if let Some((cached, handle)) = *cache {
        if cached == dpi {
            return handle as HFONT;
        }
        if handle != 0 {
            unsafe { DeleteObject(handle as HGDIOBJ) };
        }
        *cache = None;
    }
    let font = create_font(dpi);
    *cache = Some((dpi, font as isize));
    font
}

fn create_font(dpi: u32) -> HFONT {
    // Negative height asks GDI for a character height, which is what CSS font
    // sizes mean; a positive value would be a cell height.
    let height = ((FONT_PX_LOGICAL * scale_of(dpi)).round() as i32).max(9);
    let font = create_face(height, FACE.as_ptr());
    if font.is_null() {
        return std::ptr::null_mut();
    }
    if face_is(font, &FACE) {
        return font;
    }
    // CreateFontW substitutes a missing family without failing, so the face is
    // verified above. A substitution takes the next face of the CSS stack.
    let fallback = create_face(height, FALLBACK_FACE.as_ptr());
    if fallback.is_null() {
        return font;
    }
    unsafe { DeleteObject(font as HGDIOBJ) };
    fallback
}

fn create_face(height: i32, face: *const u16) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            FW_MEDIUM as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face,
        )
    }
}

/// Whether GDI kept the requested family. The face name is checked through a
/// desktop DC; an unverifiable DC is treated as a match so the label keeps the
/// font it just asked for.
fn face_is(font: HFONT, wanted: &[u16]) -> bool {
    let wanted = &wanted[..wanted.len().saturating_sub(1)];
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return true;
        }
        let previous = SelectObject(dc, font as HGDIOBJ);
        let mut buffer = [0u16; 64];
        let length = GetTextFaceW(dc, buffer.len() as i32, buffer.as_mut_ptr());
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
        ReleaseDC(std::ptr::null_mut(), dc);
        if length <= 0 {
            return false;
        }
        // GetTextFaceW counts the terminating NUL in its return value.
        let copied = (length as usize).min(buffer.len());
        &buffer[..copied.saturating_sub(1)] == wanted
    }
}

/// Select an object only when it exists; a null handle would make SelectObject
/// fail and leave the previous selection in place.
fn select(dc: HDC, object: HGDIOBJ) -> HGDIOBJ {
    if object.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { SelectObject(dc, object) }
    }
}

fn restore(dc: HDC, pen: HGDIOBJ, brush: HGDIOBJ) {
    if !pen.is_null() {
        unsafe { SelectObject(dc, pen) };
    }
    if !brush.is_null() {
        unsafe { SelectObject(dc, brush) };
    }
}

fn select_font(dc: HDC, dpi: u32) -> HGDIOBJ {
    let font = font_for(dpi);
    let chosen: HGDIOBJ = if font.is_null() {
        unsafe { GetStockObject(DEFAULT_GUI_FONT) }
    } else {
        font as HGDIOBJ
    };
    select(dc, chosen)
}

fn restore_font(dc: HDC, previous: HGDIOBJ) {
    if !previous.is_null() {
        unsafe { SelectObject(dc, previous) };
    }
}

fn measure_text(hwnd: HWND, text: &str, dpi: u32) -> Option<i32> {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() {
        return Some(0);
    }
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return None;
        }
        let previous = select_font(dc, dpi);
        let mut size = SIZE { cx: 0, cy: 0 };
        let measured = GetTextExtentPoint32W(dc, units.as_ptr(), units.len() as i32, &mut size);
        restore_font(dc, previous);
        ReleaseDC(hwnd, dc);
        if measured == 0 {
            None
        } else {
            Some(size.cx)
        }
    }
}

/// Window size, in physical pixels, from the measured text width. Extracted so
/// the clamp can be tested without a window.
fn layout_pill(text_width: f64, scale: f64) -> (i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let logical_text = if text_width.is_finite() && text_width > 0.0 {
        text_width / scale
    } else {
        0.0
    };
    let logical = (DOT_LOGICAL + GAP_LOGICAL + logical_text + PAD_LEFT_LOGICAL + PAD_RIGHT_LOGICAL)
        .clamp(MIN_WIDTH_LOGICAL, MAX_WIDTH_LOGICAL);
    (
        (logical * scale).round() as i32,
        (HEIGHT_LOGICAL * scale).round() as i32,
    )
}

/// A monitor's work area, in physical screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WorkArea {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Centre on the anchor horizontally, put the pill's bottom just above it, and
/// keep the whole pill inside the work area. The gap and the below-anchor
/// fallback are the ones the old WebView place used, so the on-screen position
/// does not change.
fn place_label(work: WorkArea, anchor: (i32, i32), size: (i32, i32), scale: f64) -> (i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let gap = (ABOVE_GAP_LOGICAL * scale).round() as i32;
    let below = (BELOW_GAP_LOGICAL * scale).round() as i32;
    let mut x = anchor.0 - size.0 / 2;
    let mut y = anchor.1 - size.1 - gap;
    if y < work.top {
        y = anchor.1 + below;
    }
    let max_x = (work.right - size.0).max(work.left);
    let max_y = (work.bottom - size.1).max(work.top);
    x = x.clamp(work.left, max_x);
    y = y.clamp(work.top, max_y);
    (x, y)
}

/// The work area of the monitor the anchor is on (nearest monitor when the
/// anchor sits exactly on a seam).
fn work_area_at(anchor: (i32, i32)) -> WorkArea {
    let monitor = monitor_of(anchor);
    if !monitor.is_null() {
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            return WorkArea {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            };
        }
    }
    // No monitor geometry (a session without a desktop): fall back to the
    // primary screen so the pill is at least bounded.
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
    WorkArea {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    }
}

fn monitor_of(anchor: (i32, i32)) -> HMONITOR {
    unsafe {
        MonitorFromPoint(
            POINT {
                x: anchor.0,
                y: anchor.1,
            },
            MONITOR_DEFAULTTONEAREST,
        )
    }
}

/// The effective DPI of the anchor's monitor, falling back to the system DPI.
fn dpi_at(anchor: (i32, i32)) -> u32 {
    let monitor = monitor_of(anchor);
    let mut x = 0u32;
    let mut y = 0u32;
    let measured = !monitor.is_null()
        && unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } == 0;
    let dpi = if measured {
        x
    } else {
        unsafe { GetDpiForSystem() }
    };
    if (96..=768).contains(&dpi) {
        dpi
    } else {
        96
    }
}

fn scale_of(dpi: u32) -> f64 {
    if dpi == 0 {
        1.0
    } else {
        dpi as f64 / 96.0
    }
}

/// The screen point the system reports for the cursor. Used only when a caller
/// could not supply the band's anchor.
fn cursor_point() -> (i32, i32) {
    let mut point = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | (g << 8) | (b << 16)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colors {
    fill: COLORREF,
    border: COLORREF,
    ink: COLORREF,
    dot: COLORREF,
}

/// The palette for one label state, from the inline CSS in
/// app/ui/tooltip.html. The CSS border is semi-transparent over the pill, so
/// the opaque native border uses that composite: rgba(255,255,255,.10) over
/// #1E1E22 is #353538, and rgba(29,29,31,.18) over #FFFFFF is #D6D6D7.
fn colors(state: &str, light: bool) -> Colors {
    let dot = |ok: COLORREF,
               low: COLORREF,
               charging: COLORREF,
               connecting: COLORREF,
               wired: COLORREF,
               neutral: COLORREF| match state {
        "ok" | "full" => ok,
        "low" => low,
        "charging" => charging,
        "connecting" => connecting,
        "wired" => wired,
        _ => neutral,
    };
    if light {
        Colors {
            fill: rgb(0xFF, 0xFF, 0xFF),
            border: rgb(0xD6, 0xD6, 0xD7),
            ink: rgb(0x1D, 0x1D, 0x1F),
            dot: dot(
                rgb(0x1B, 0x6F, 0x43),
                rgb(0xC4, 0x1E, 0x32),
                rgb(0x1B, 0x6F, 0xA8),
                rgb(0x4C, 0x6B, 0x7E),
                rgb(0x0B, 0x7A, 0x70),
                rgb(0x6E, 0x6E, 0x76),
            ),
        }
    } else {
        Colors {
            fill: rgb(0x1E, 0x1E, 0x22),
            border: rgb(0x35, 0x35, 0x38),
            ink: rgb(0xF5, 0xF5, 0xF7),
            dot: dot(
                rgb(0x37, 0xD6, 0x7A),
                rgb(0xFF, 0x5A, 0x6E),
                rgb(0x7F, 0xD8, 0xFF),
                rgb(0xA8, 0xC0, 0xD0),
                rgb(0x66, 0xE0, 0xCF),
                rgb(0x8A, 0x8A, 0x93),
            ),
        }
    }
}

/// ImmAssociateContext(hwnd, null): the label must never hold an IME context.
/// imm32.dll is resolved at run time so the crate needs no new cargo feature.
type ImmAssociateContextFn = unsafe extern "system" fn(HWND, *mut c_void) -> *mut c_void;

fn disable_ime(hwnd: HWND) {
    unsafe {
        let module = GetModuleHandleW(IMM32.as_ptr());
        if module.is_null() {
            return;
        }
        let Some(procedure) = GetProcAddress(module, b"ImmAssociateContext\0".as_ptr()) else {
            return;
        };
        let associate: ImmAssociateContextFn = std::mem::transmute(procedure);
        associate(hwnd, std::ptr::null_mut());
    }
}

/// Retire the appearance stamp, but only while it is still the recorded one: a
/// newer show may have painted the next chip in the microseconds since the
/// decision, and that label belongs to the pointer now.
fn retire_if_ours(app: &AppHandle, stamp: u64) {
    if owner_stamp() == Some(stamp) {
        hide(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under the cap, on the same chip: the label stays while the pointer rests
    /// there, which is the whole reason the old 6 s timer went away.
    #[test]
    fn a_label_follows_the_chip_under_the_pointer() {
        assert!(survives("rog", Some("rog"), 0));
        assert!(survives("rog", Some("rog"), 1_000));
        assert!(survives("rog", Some("rog"), MAX_VISIBLE_MS - 1));
    }

    /// Off that chip, or off every chip, or Windows cannot report the pointer:
    /// the label is retired on the next tick. Nothing here needs a mouse event.
    #[test]
    fn a_label_retires_when_its_chip_is_no_longer_under_the_pointer() {
        assert!(!survives("rog", None, RECONCILE_TICK.as_millis() as u64));
        assert!(!survives(
            "rog",
            Some("xiberia"),
            RECONCILE_TICK.as_millis() as u64
        ));
    }

    /// The cap fires on the same chip too. That is the guarantee a label can
    /// never be permanent, even when the hook that would report a mouse move has
    /// been dropped by Windows.
    #[test]
    fn the_safety_cap_retires_even_a_resting_pointer() {
        assert!(!survives("rog", Some("rog"), MAX_VISIBLE_MS));
        assert!(!survives("rog", Some("rog"), MAX_VISIBLE_MS + 3_600_000));
    }

    /// A repeat show for the same chip, words and state is a no-op: it must not
    /// restart the clock, because a reset clock is what used to keep the label
    /// alive for as long as the page kept re-reporting its hits.
    #[test]
    fn a_repeat_show_is_recognised() {
        let up = Some(("rog", "ROG 战刃 3 AP · 98%", "ok"));
        assert!(is_repeat(up, "rog", "ROG 战刃 3 AP · 98%", "ok"));
        assert!(!is_repeat(up, "rog", "ROG 战刃 3 AP · 97%", "ok"));
        assert!(!is_repeat(up, "rog", "ROG 战刃 3 AP · 98%", "charging"));
        assert!(!is_repeat(up, "xiberia", "ROG 战刃 3 AP · 98%", "ok"));
        assert!(!is_repeat(None, "rog", "ROG 战刃 3 AP · 98%", "ok"));
    }

    /// A level update on the chip that is already up is one appearance, not a
    /// new one, so the cap still expires it.
    #[test]
    fn a_level_update_on_the_same_chip_keeps_the_appearance() {
        assert!(same_chip(Some("rog"), "rog"));
        assert!(!is_repeat(
            Some(("rog", "ROG 战刃 3 AP · 98%", "ok")),
            "rog",
            "ROG 战刃 3 AP · 97%",
            "ok"
        ));
        assert!(!same_chip(Some("rog"), "xiberia"));
        assert!(!same_chip(None, "rog"));
    }

    /// The pass has to be far below the cap, or a label would sit there long
    /// after it stopped being true.
    #[test]
    fn the_reconcile_tick_is_far_below_the_cap() {
        assert!(RECONCILE_TICK.as_millis() as u64 * 50 < MAX_VISIBLE_MS);
    }

    // ---- the reconcile table --------------------------------------------

    fn showing_now(id: &str, text: &str, state: &str, age_ms: u64) -> Showing {
        Showing {
            id: id.to_string(),
            text: text.to_string(),
            state: state.to_string(),
            since: Instant::now() - Duration::from_millis(age_ms),
            stamp: 7,
        }
    }

    fn chip(id: &str, text: &str, state: &str) -> (String, String, String, i32, i32) {
        (
            id.to_string(),
            text.to_string(),
            state.to_string(),
            100,
            900,
        )
    }

    /// The failure the user hit: the pointer is already resting on a chip and no
    /// label is up. Nothing crossed, so a crossing-only design never asks; the
    /// reconcile table has to answer show every time until the label is there.
    #[test]
    fn a_pointer_already_on_a_chip_still_gets_a_label() {
        let under = chip("rog", "ROG 战刃 3 AP · 98% · 正常", "ok");
        let (action, _) = decide(None, Some(&under));
        assert!(
            matches!(action, Some(Action::Show(..))),
            "a resting pointer shows"
        );
    }

    /// Off every chip: whatever is up comes down, with no mouse event involved.
    #[test]
    fn a_pointer_off_every_chip_takes_the_label_down() {
        let (action, stamp) = decide(Some(showing_now("rog", "x", "ok", 500)), None);
        assert_eq!(action, Some(Action::Hide));
        assert_eq!(stamp, Some(7));
    }

    /// Crossing into another chip repaints, and the new words on the same chip do
    /// too; identical words are not a reason to touch the window again.
    #[test]
    fn only_a_real_change_repaints() {
        let up = Some(showing_now("rog", "ROG · 98% · 正常", "ok", 500));
        let same = chip("rog", "ROG · 98% · 正常", "ok");
        assert_eq!(decide(up, Some(&same)).0, None);

        let other = chip("xiberia", "T7 GT · 78% · 正常", "ok");
        assert!(matches!(
            decide(
                Some(showing_now("rog", "ROG · 98% · 正常", "ok", 500)),
                Some(&other)
            )
            .0,
            Some(Action::Show(..))
        ));

        let moved = chip("rog", "ROG · 97% · 正常", "ok");
        assert!(matches!(
            decide(
                Some(showing_now("rog", "ROG · 98% · 正常", "ok", 500)),
                Some(&moved)
            )
            .0,
            Some(Action::Show(..))
        ));
    }

    /// The cap is enforced by the same pass, so a dropped hook cannot leave a
    /// label up for the rest of the session.
    #[test]
    fn the_cap_is_enforced_by_the_pass_itself() {
        let up = Some(showing_now("rog", "ROG · 98% · 正常", "ok", MAX_VISIBLE_MS));
        let under = chip("rog", "ROG · 98% · 正常", "ok");
        assert_eq!(decide(up, Some(&under)).0, Some(Action::Hide));
    }

    // ---- the native label layout -----------------------------------------

    /// Width is dot + gap + text + left/right padding, clamped between 160 and 420
    /// logical pixels; the pill is 30 logical pixels tall.
    #[test]
    fn the_pill_width_is_clamped_in_logical_pixels() {
        assert_eq!(layout_pill(0.0, 1.0), (160, 30));
        assert_eq!(layout_pill(10.0, 1.0).0, 160);
        assert_eq!(layout_pill(200.0, 1.0).0, 236);
        assert_eq!(layout_pill(1_000.0, 1.0).0, 420);
    }

    /// The measured text is in physical pixels, so 300 px at 150 % is 200
    /// logical: 236 logical * 1.5 rounds to 354 physical.
    #[test]
    fn the_pill_scales_with_the_monitor_dpi() {
        assert_eq!(layout_pill(300.0, 1.5), (354, 45));
        assert_eq!(layout_pill(0.0, 1.5), (240, 45));
    }

    /// Centred on the anchor, bottom two logical pixels above it, and pushed
    /// back inside the work area at either end.
    #[test]
    fn the_label_is_centred_above_the_anchor_and_kept_on_screen() {
        let work = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(place_label(work, (960, 1040), (236, 30), 1.0), (842, 1008));
        assert_eq!(place_label(work, (10, 1040), (236, 30), 1.0), (0, 1008));
        assert_eq!(
            place_label(work, (1910, 1040), (236, 30), 1.0),
            (1684, 1008)
        );
    }

    /// A taskbar at the top leaves no room above the anchor, so the label drops
    /// below it instead of off-screen (the old place rule, in physical px).
    #[test]
    fn a_label_with_no_room_above_the_anchor_drops_below_it() {
        let work = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(place_label(work, (960, 0), (236, 30), 1.0), (842, 18));
        assert_eq!(place_label(work, (960, 0), (365, 45), 1.5).1, 27);
    }

    /// A work area smaller than the pill still gets a place inside itself.
    #[test]
    fn the_label_stays_inside_a_small_work_area() {
        let work = WorkArea {
            left: 100,
            top: 100,
            right: 400,
            bottom: 400,
        };
        assert_eq!(place_label(work, (150, 380), (236, 30), 1.0), (100, 348));
    }

    /// full must paint the healthy dot, not the neutral grey: 0.9.1.1 fixed a
    /// headset at 100 % showing the unknown dot.
    #[test]
    fn a_full_battery_keeps_the_healthy_dot_colour() {
        assert_eq!(colors("full", false).dot, colors("ok", false).dot);
        assert_ne!(colors("full", false).dot, colors("unknown", false).dot);
        assert_eq!(colors("full", true).dot, colors("ok", true).dot);
        assert_ne!(colors("full", true).dot, colors("unknown", true).dot);
        // The connecting tone is its own live-wait colour, not the neutral one.
        assert_ne!(
            colors("connecting", false).dot,
            colors("unknown", false).dot
        );
        assert_ne!(colors("connecting", true).dot, colors("unknown", true).dot);
    }
}
