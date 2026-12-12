use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Manager, Monitor, WebviewUrl, WebviewWindow};
use tauri_plugin_deskband11lib::{
    HostEvent, TaskbarContentHostOptions, TaskbarContentPlacement, TaskbarWindowController,
    TaskbarWindowHandle, taskbar_window_builder,
};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, FindWindowW, GetCursorPos, GetMessageW, GetWindowRect,
    IsHungAppWindow, TranslateMessage, MSG,
};

/// Every band window label starts with this; `present` and `teardown` rely on it.
const BASE_LABEL: &str = "taskbar-";

// The live controllers, so a teardown can stop them and not just close their
// windows. A controller keeps recreating its window after an Explorer restart,
// so a closed-but-running controller would come back over the rebuilt band.
// Controllers belong to the main thread, which is where setup/teardown run.
thread_local! {
    static BAND_HANDLES: RefCell<Vec<TaskbarWindowHandle<tauri::Wry>>> = const { RefCell::new(Vec::new()) };
}

/// Every rebuild gives its controller a new label prefix. Tauri keeps the label
/// of a window that was destroyed registered, so reusing "taskbar-0" made the
/// second controller fail to build its window and the band never came back (the
/// side switch, the tray/taskbar switch and the DPI rebuild all rebuild it).
static NEXT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
// The right-hand strip is sized for four plates, the ceiling the page and the
// desktop widget share (device cap 4). A sleeping device keeps its chip now (its
// last level is real information, and the panel lists it anyway), so a desk with
// a mouse, a keyboard, a headset and a controller is four plates on every
// machine. Four capsules of the widest skin are 4 x 96 + 3 x 6 + 12 px of band
// padding = 414, and the extra room covers the host's fractional scale so a
// re-measure does not drop the last device. The strip paints nothing of its own
// and the host still clamps it to the free stretch before the notification area,
// so on a narrow taskbar the page keeps its own fitting and draws fewer plates.
const WIDTH_LOGICAL_RIGHT: f64 = 420.0;
const WIDTH_LOGICAL_LEFT: f64 = 543.0;
const HEIGHT_LOGICAL: f64 = 54.0;

#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn height(self) -> i32 {
        self.bottom - self.top
    }
    fn overlaps(self, monitor: &Monitor) -> bool {
        let position = monitor.position();
        let size = monitor.size();
        self.right > position.x
            && self.left < position.x + size.width as i32
            && self.bottom > position.y
            && self.top < position.y + size.height as i32
    }
}

#[derive(Clone, Copy)]
struct Taskbar {
    hwnd: HWND,
    rect: Rect,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarMetrics {
    /// Horizontal space between the taskbar app list and the tray, in CSS px.
    pub available: f64,
    /// Taskbar height in CSS px.
    pub height: f64,
    /// "light" or "dark", read from Windows personalization.
    pub theme: String,
    /// True when the user turned "follow system" off: the band paints each
    /// skin's own material instead of borrowing the taskbar's ink.
    pub fixed: bool,
    /// Width of the band window itself, in CSS px: the limit the band actually
    /// lays out in, and the width VOVBand.fit() is called with.
    pub band_width: f64,
    /// "left" or "right": which side of the taskbar the band sits on.
    pub side: String,
    /// "left" | "center" | "right": where the chips sit inside the band window.
    /// A preview that always right-aligned would disagree the moment the owner
    /// moved the chips with the tray menu's alignment.
    pub align: String,
}

#[derive(Clone, serde::Deserialize)]
pub struct TaskbarHit {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Hover label: "name · 82% · state". Supplied by the page because only the
    /// snapshot knows the localized name and state word.
    #[serde(default)]
    pub tip: String,
    #[serde(default)]
    pub state: String,
}

#[derive(Clone, Copy)]
struct HitSurface {
    scale: f64,
    /// Raw HWND as an isize: the hit test runs on the hook worker and the
    /// tooltip watchdog, and asking Tauri for `hwnd()`/`scale_factor()` there
    /// is a message to the event loop with no timeout. Cached here, the walk
    /// never waits on the UI thread.
    hwnd: isize,
}

static CLICK_APP: OnceLock<AppHandle> = OnceLock::new();
static HITS: OnceLock<Mutex<HashMap<String, Vec<TaskbarHit>>>> = OnceLock::new();
static SURFACES: OnceLock<Mutex<HashMap<String, HitSurface>>> = OnceLock::new();

fn hits() -> &'static Mutex<HashMap<String, Vec<TaskbarHit>>> {
    HITS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn surfaces() -> &'static Mutex<HashMap<String, HitSurface>> {
    SURFACES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Wall clock in milliseconds. Kept here so the hover debug log and the input
/// clock read the same source.
pub(crate) fn now_ms() -> i64 {
    vov_core::rules::now_millis()
}

/// True when the owner moved or clicked the mouse within `window_ms`.
pub fn recent_input(window_ms: i64) -> bool {
    let at = INPUT_MS.load(Ordering::SeqCst);
    at > 0 && vov_core::rules::now_millis() - at <= window_ms
}

pub fn set_hits(label: &str, next: Vec<TaskbarHit>) {
    if let Ok(mut map) = hits().lock() {
        map.insert(label.to_string(), next);
    }
    // A re-layout can move a chip out from under the pointer; the next move
    // re-resolves the hover label from the new rectangles. Clearing this does not
    // hide the label - the tooltip watchdog owns hiding and drops a label whose
    // chip the pointer no longer rests on - and it is what lets the next pointer
    // jitter look like a fresh crossing, which `show` folds into a no-op.
    if let Ok(mut hover) = HOVER.lock() {
        *hover = None;
    }
}

pub fn set_surface(label: &str, scale: f64, hwnd: isize) {
    if let Ok(mut map) = surfaces().lock() {
        map.insert(
            label.to_string(),
            HitSurface {
                scale: scale.max(0.1),
                hwnd,
            },
        );
    }
}

#[link(name = "imm32")]
extern "system" {
    fn ImmAssociateContext(
        hwnd: *mut core::ffi::c_void,
        himc: *mut core::ffi::c_void,
    ) -> *mut core::ffi::c_void;
}

/// Keep the input method out of the taskbar band.
///
/// The band only paints chips; it never accepts text. An IME that attaches to
/// its WebView2 renderer can hold tens of MB for nothing. The panel and the
/// settings window keep their IME because their search boxes need it, so this
/// is called for the band window only (and the hover label, which is a native
/// window now).
pub(crate) fn unbind_ime(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ImmAssociateContext(hwnd as *mut core::ffi::c_void, std::ptr::null_mut());
    }
}

#[repr(C)]
struct MsllHookStruct {
    x: i32,
    y: i32,
    mouse_data: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

const WH_MOUSE_LL: i32 = 14;
const WM_MOUSEMOVE: usize = 0x0200;
const WM_LBUTTONDOWN: usize = 0x0201;
const WM_LBUTTONUP: usize = 0x0202;

/// The widget grip has to swallow both the press and its release, otherwise the
/// desktop or the window below it would see half a gesture.
static GRIP_DOWN: AtomicBool = AtomicBool::new(false);
/// The chip the pointer is currently over, so a hover label is only rebuilt when
/// the pointer crosses into a different chip. The band window itself is hosted
/// over the taskbar and does not receive reliable DOM mouse events, which is why
/// hover is driven by the same low-level hook as the clicks.
static HOVER: Mutex<Option<(String, String, String, i32, i32)>> = Mutex::new(None);
/// Button events leave the hook through this channel. The callback itself must
/// never take a lock, allocate a label or touch a window: Windows calls a
/// low-level hook on the installing thread and, while that callback runs, *every*
/// pointer event on the machine waits for it. A callback that blocks for longer
/// than LowLevelHooksTimeout gets the hook dropped and the user is left with a
/// pointer that will not move (the 0.6.0 settings-close hang).
static CLICK_TX: OnceLock<Sender<(bool, i32, i32)>> = OnceLock::new();
/// Latest pointer position for hover, coalesced into one atomic pair: the hook
/// only stores it and sets a flag, the worker does the hit test.
static MOVE_PACKED: AtomicI64 = AtomicI64::new(i64::MIN);
/// Wall clock of the last real mouse event the hook saw. The wake watcher reads
/// it to probe a sleeping mouse the moment the owner touches it instead of
/// waiting for its next slow tick.
static INPUT_MS: AtomicI64 = AtomicI64::new(0);
static MOVE_DIRTY: AtomicBool = AtomicBool::new(false);

fn pack(x: i32, y: i32) -> i64 {
    ((x as i64) << 32) | (y as u32 as i64)
}

fn unpack(value: i64) -> (i32, i32) {
    ((value >> 32) as i32, (value & 0xFFFF_FFFF) as i32)
}

/// The hook callback. It runs on the hook thread for every pointer event on the
/// machine, so it only does atomic work and hands everything else to a worker.
unsafe extern "system" fn mouse_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let info = unsafe { &*(lparam as *const MsllHookStruct) };
        match wparam {
            WM_LBUTTONDOWN => {
                INPUT_MS.store(vov_core::rules::now_millis(), Ordering::SeqCst);
                // The grip decision has to be synchronous: returning 1 is what
                // swallows the press. It is a rectangle test on an atomic.
                if crate::widget::handle_global_click(info.x, info.y) {
                    GRIP_DOWN.store(true, Ordering::SeqCst);
                    return 1;
                }
                if let Some(tx) = CLICK_TX.get() {
                    let _ = tx.send((false, info.x, info.y));
                }
            }
            WM_LBUTTONUP => {
                if GRIP_DOWN.swap(false, Ordering::SeqCst) {
                    crate::widget::grip_released();
                    return 1;
                }
                if let Some(tx) = CLICK_TX.get() {
                    let _ = tx.send((true, info.x, info.y));
                }
            }
            WM_MOUSEMOVE => {
                INPUT_MS.store(vov_core::rules::now_millis(), Ordering::SeqCst);
                MOVE_PACKED.store(pack(info.x, info.y), Ordering::Relaxed);
                MOVE_DIRTY.store(true, Ordering::Release);
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(0, code, wparam, lparam) }
}

/// The chip under a screen point: id, hover label and state.
///
/// The coordinate conversion belongs to Windows, not to this file. Asking the
/// band's own window for its client point through [ScreenToClient] is the same
/// call the OS makes when it decides which control a click belongs to, so DPI,
/// a child window inside Shell_TrayWnd, and a band that moved all come out
/// right; the previous version kept a rectangle from the host's bounds event and
/// silently hovered nothing whenever that event had not arrived yet (which is
/// exactly what made a click on the taskbar appear to "fix" the hover).
fn hit_at(x: i32, y: i32) -> Option<(String, String, String, i32, i32)> {
    /* Copy the table under the lock and release it before the walk. The old
       version called `window.hwnd()` / `window.scale_factor()` while holding
       `HITS`; those are unbounded messages to the event loop, and teardown on
       the event loop takes `HITS` — the ABBA that froze Explorer and VOV
       together on 2026-12-11. The rectangle now carries its native handle and
       scale, written by `set_surface` when the host reports a new box. */
    let surfaces: Vec<(String, isize, f64)> = {
        let Ok(map) = surfaces().lock() else { return None };
        map.iter()
            .map(|(label, surface)| (label.clone(), surface.hwnd, surface.scale))
            .collect()
    };
    let entries: Vec<(String, Vec<TaskbarHit>, isize, f64)> = {
        let Ok(map) = hits().lock() else { return None };
        map.iter()
            .map(|(label, list)| {
                let (hwnd, scale) = surfaces
                    .iter()
                    .find(|(name, _, _)| name == label)
                    .map(|(_, hwnd, scale)| (*hwnd, *scale))
                    .unwrap_or((0, 1.0));
                (label.clone(), list.clone(), hwnd, scale)
            })
            .collect()
    };
    for (label, list, hwnd, scale) in entries {
        if hwnd == 0 {
            continue;
        }
        let hwnd: HWND = hwnd as HWND;
        let scale = scale.max(0.1);
        let mut local = POINT { x, y };
        if unsafe { ScreenToClient(hwnd, &mut local) } == 0 {
            continue;
        }
        let cx = local.x as f64 / scale;
        let cy = local.y as f64 / scale;
        if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
            let rects: Vec<String> = list
                .iter()
                .map(|hit| {
                    format!(
                        "{}[{:.1},{:.1} {:.1}x{:.1}]",
                        hit.id.chars().take(12).collect::<String>(),
                        hit.x,
                        hit.y,
                        hit.w,
                        hit.h
                    )
                })
                .collect();
            crate::tooltip::trace(&format!(
                "band {label}: cursor=({x},{y}) css=({cx:.1},{cy:.1}) scale={scale:.2} chips={} {rects:?}",
                list.len()
            ));
        }
        if let Some(hit) = list
            .iter()
            .find(|hit| cx >= hit.x && cx <= hit.x + hit.w && cy >= hit.y && cy <= hit.y + hit.h)
        {
            // The label sits above the chip, centred on it: the anchor is the
            // chip's top centre in screen pixels.
            let anchor_x = x - ((cx - (hit.x + hit.w / 2.0)) * scale).round() as i32;
            let anchor_y = y - (cy * scale).round() as i32;
            return Some((
                hit.id.clone(),
                hit.tip.clone(),
                hit.state.clone(),
                anchor_x,
                anchor_y,
            ));
        }
    }
    None
}

/// The chip under the pointer right now, or `None` when the pointer is over
/// empty taskbar or Windows cannot report it. The tooltip reconcile pass polls
/// this to prove that a visible label still names the chip the pointer rests on;
/// it reads the same hit snapshot the hook worker reads, so "the same chip"
/// means one thing in both places, and it holds the maps only long enough to
/// copy what it needs.
pub(crate) fn cursor_hover_id() -> Option<String> {
    hover_target().map(|(id, _, _, _, _)| id)
}

/// Everything the hover label needs about the chip under the pointer: id, the
/// words, the state class, and the anchor the label should sit above.
///
/// The reconcile pass uses this instead of waiting for a crossing, so a pointer
/// that was already resting on a chip when VOV started still gets a label, and a
/// label whose window was still being built is retried on the next pass.
pub(crate) fn hover_target() -> Option<(String, String, String, i32, i32)> {
    let mut point = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return None;
    }
    hit_at(point.x, point.y)
}

/// True while at least one band has reported its chips. The reconcile pass does
/// nothing at all when this is false, so a torn-down band (tray-only mode, side
/// switch, Explorer restart) costs it one lock per tick and nothing more.
///
/// This reads the hit table rather than the host's bounds event on purpose: the
/// hit table is reported by the page itself on every render, so it is the one
/// piece of geometry that is never waiting on a window message.
pub(crate) fn has_surface() -> bool {
    hit_counts().0 > 0
}

/// Remember that the page did call, and how many chips it sent. The count is
/// kept apart from the map so a pass that stores nothing still leaves a trace.
pub(crate) fn note_hits(label: &str, count: usize) {
    if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
        crate::tooltip::trace(&format!("hits from {label}: {count} chips"));
    }
}

/// How many bands reported chips, and how many reported their rectangle. The
/// two come from different places (the page's own call, and the host's bounds
/// event), so telling them apart is what says whether a dead hover is a page
/// that never called, or a host that never fired.
pub(crate) fn hit_counts() -> (usize, usize) {
    let hits = hits().lock().map(|map| map.len()).unwrap_or(0);
    let surfaces = surfaces().lock().map(|map| map.len()).unwrap_or(0);
    (hits, surfaces)
}

/// A press retires the hover label. It used to also open the panel for the chip
/// under the pointer; that behaviour is gone (0.9.4.0.1.3): a click on the
/// taskbar band now leaves the pointer on the taskbar instead of popping a
/// window over it.
fn on_global_click(_x: i32, _y: i32) {
    if !crate::tooltip::is_visible() {
        return;
    }
    let Some(app) = CLICK_APP.get().cloned() else { return };
    let _ = app.clone().run_on_main_thread(move || {
        let _ = crate::tooltip::hide(&app);
    });
}

/// Move the hover label with the pointer, one update per chip crossing. Runs on
/// the hook worker, never in the hook callback.
///
/// This is the only path that shows the label and the only one that retires it
/// early; hiding does not depend on it, because the tooltip's own watchdog drops
/// a label whose chip the pointer left even when no mouse event arrives at all.
fn on_global_move(x: i32, y: i32) {
    let next = hit_at(x, y);
    let next_id = next.as_ref().map(|(id, _, _, _, _)| id.clone());
    let changed = HOVER
        .lock()
        .map(|mut current| {
            let same = current.as_ref().map(|(id, _, _, _, _)| Some(id.clone())) == Some(next_id.clone());
            if !same {
                *current = next.clone();
            }
            !same
        })
        .unwrap_or(false);
    if !changed {
        return;
    }
    let Some(app) = CLICK_APP.get().cloned() else { return; };
    let _ = app.clone().run_on_main_thread(move || match next {
        Some((id, tip, state, anchor_x, anchor_y)) => {
            let _ = crate::tooltip::show(&app, &id, &tip, &state, Some((anchor_x, anchor_y)));
        }
        None => crate::tooltip::hide(&app),
    });
}

/// Everything the hook cannot do itself: hit tests, the panel call, the hover
/// label. Coalesced so a fast pointer does not queue hundreds of hit tests.
fn spawn_hook_worker(rx: Receiver<(bool, i32, i32)>) {
    std::thread::spawn(move || loop {
        match rx.recv_timeout(Duration::from_millis(16)) {
            Ok((released, x, y)) => {
                if released {
                    on_global_click(x, y);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if MOVE_DIRTY.swap(false, Ordering::AcqRel) {
            let (x, y) = unpack(MOVE_PACKED.load(Ordering::Relaxed));
            on_global_move(x, y);
        }
    });
}

/// Install the one global mouse hook the app uses. Idempotent: the taskbar host
/// and the desktop widget both need it, and the hook must not be installed
/// twice (each install would add a second callback).
pub(crate) fn ensure_click_hook(app: &AppHandle) {
    static HOOKED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if HOOKED.get().is_some() {
        return;
    }
    HOOKED.set(()).ok();
    let _ = CLICK_APP.set(app.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = CLICK_TX.set(tx);
    spawn_hook_worker(rx);
    // The hook is a fast path, not the truth: this thread reconciles the label
    // against the chip under the pointer whether or not any event arrives.
    crate::tooltip::start(app);
    // The hook lives on its own thread, with its own message loop, so the
    // pointer is never waiting on a window being built, swapped or destroyed on
    // the UI thread. Windows calls a low-level hook on the thread that installed
    // it and stops servicing it if that thread is busy: that is exactly how the
    // settings-close hang froze the cursor machine-wide.
    std::thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), std::ptr::null_mut(), 0);
        if hook == 0 {
            eprintln!("E_TASKBAR: mouse hook install failed");
            return;
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowsHookExW(
        id_hook: i32,
        callback: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
        module: *mut c_void,
        thread_id: u32,
    ) -> isize;
    fn CallNextHookEx(hook: isize, code: i32, wparam: usize, lparam: isize) -> isize;
}

/// Host one webview window per real taskbar. Deskband11Lib owns the native
/// child-window hosting, alignment and Explorer-restart recreation; VOV only
/// supplies the web content and its slot width.
/// False while Explorer's taskbar is already hung or missing.
///
/// Attaching a band is a cross-process operation (`SetParent` plus the host's
/// layout messages). Doing it while the taskbar thread is not answering puts a
/// second unbounded cross-process wait on our UI thread, which is exactly how a
/// stalled Explorer turned into a stalled VOV. The attach retry loop retries
/// this later; skipping one round costs a second, a deadlock costs the session.
fn explorer_taskbar_responding() -> bool {
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    if hwnd.is_null() {
        return false;
    }
    unsafe { IsHungAppWindow(hwnd) == 0 }
}

pub fn setup(app: &AppHandle, dual_screen: bool) -> Result<(), String> {
    if !crate::is_main_thread() {
        return Err("E_TASKBAR: setup must run on the event loop".to_string());
    }
    match crate::uiop::enter() {
        Some(_permit) => setup_locked(app, dual_screen),
        None => Err("E_TASKBAR: another window operation is in flight".to_string()),
    }
}

/// The body of setup. Runs on the event loop, inside a window-gate job.
pub(crate) fn setup_locked(app: &AppHandle, dual_screen: bool) -> Result<(), String> {
    // "每块显示器都显示": one hosted band per real taskbar. Off means the
    // primary taskbar only; secondary hosts that already exist are closed below.
    if !explorer_taskbar_responding() {
        return Err("E_TASKBAR: Explorer is not responding; not attaching this round".to_string());
    }
    let secondary_count = if dual_screen { secondary_taskbar_count() } else { 0 };
    let mut failures: Vec<String> = Vec::new();
    for index in 0..=secondary_count {
        let generation = NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let base_label = format!("{BASE_LABEL}{index}-{generation}");
        // The plugin numbers every window it creates (`taskbar-0-1`, then
        // `taskbar-0-2` after a recreation), so the bare base label never names
        // an existing window. Looking for it by prefix is what keeps a second
        // setup pass from hosting a second band for the same taskbar.
        let prefix = format!("{base_label}-");
        if app
            .webview_windows()
            .keys()
            .any(|label| label == &base_label || label.starts_with(&prefix))
        {
            continue;
        }
        let side = std::env::var("VOV_TASKBAR_SIDE")
            .ok()
            .or_else(read_side)
            .unwrap_or_else(|| "left".to_string());
        // A fixed 543 px band could only ever move a little when the user asked
        // for centre/right alignment: the empty part of the taskbar was outside
        // the window. Ask for the whole free stretch between the app list and the
        // notification area, so alignment has real room; the host still shrinks
        // it when the taskbar has less space or the app list grows.
        let available = available_width_logical();
        let width = if side == "right" {
            WIDTH_LOGICAL_RIGHT.min(available.max(160.0))
        } else {
            available.clamp(220.0, 1200.0)
        };
        let align = read_align().unwrap_or_else(|| "left".to_string());
        let placement = if side == "right" {
            TaskbarContentPlacement::BeforeNotificationArea
        } else {
            TaskbarContentPlacement::LeftEdge
        };
        let url = match std::env::var("VOV_TASKBAR_FORM").ok().as_deref() {
            Some(form @ ("chip" | "capsule" | "ring" | "dial")) => {
                format!("taskbar.html?form={form}&side={side}&align={align}")
            }
            _ => format!("taskbar.html?side={side}&align={align}"),
        };
        let options = TaskbarContentHostOptions {
            preferred_width: Some(width),
            preferred_height: Some(HEIGHT_LOGICAL),
            preferred_monitor_identity: Some(index),
            placement: Some(placement),
            animate_layout_changes: Some(false),
            // The host re-reads the taskbar layout on this tick. 250 ms kept a
            // transparent child WebView repainting four times a second and cost
            // ~7% of a core while nothing changed; one second is enough for a
            // band whose own geometry only moves when the taskbar does.
            layout_refresh_interval: Some(Duration::from_millis(6000)),
            allow_fixed_slot_resize: Some(true),
            track_taskbar_buttons: Some(true),
            track_notification_area: Some(true),
            ..Default::default()
        };
        let base_label_for_window = base_label.clone();
        let url_for_window = url.clone();
        let controller = TaskbarWindowController::new(app, base_label, move |app, label| {
            let builder = taskbar_window_builder(
                app,
                label,
                WebviewUrl::App(url_for_window.clone().into()),
            )
            .inner_size(width, HEIGHT_LOGICAL)
            .transparent(true)
            .focusable(false);
            builder.build()
        })
        .options(options)
        .on_event(move |window, event| {
            // Only the scale and the native handle are needed: the chip
            // rectangles arrive from the page. Dropping the outer-position and
            // outer-size getters removes two event-loop round trips per host
            // event (and two synchronous COM reads on Windows).
            if let Ok(scale) = window.scale_factor() {
                let hwnd = window.hwnd().map(|handle| handle.0 as isize).unwrap_or(0);
                set_surface(window.label(), scale, hwnd);
                unbind_ime(hwnd);
            }
            if let HostEvent::ContentBoundsChanged { width, .. } = event {
                let _ = window.eval(format!(
                    "window.__vovTaskbarWidth={width};window.dispatchEvent(new Event('vov-taskbar-bounds'));"
                ));
            }
        });
        match controller.start() {
            Ok(handle) => BAND_HANDLES.with_borrow_mut(|handles| handles.push(handle)),
            Err(error) => {
                eprintln!("E_TASKBAR: {base_label_for_window}: {error}");
                // A half-created host window would make the next attempt skip
                // this label, so destroy it and let the retry build a clean one.
                // The window is named by the plugin (`<base>-<number>`), not by
                // the base label.
                let stale_prefix = format!("{base_label_for_window}-");
                let stale = app
                    .webview_windows()
                    .into_iter()
                    .find(|(label, _)| label.starts_with(&stale_prefix))
                    .map(|(_, window)| window);
                if let Some(window) = stale {
                    let _ = window.destroy();
                }
                failures.push(format!("{base_label_for_window}: {error}"));
            }
        }
    }
    // Turning the preference off (or unplugging a display) must remove the
    // extra hosts, not leave them floating over a taskbar that no longer owns
    // them.
    for (label, window) in app.webview_windows() {
        // `taskbar-<index>-<number>`: the number is the plugin's, so only the
        // leading index belongs to the band's position in the monitor list.
        let Some(rest) = label.strip_prefix(BASE_LABEL) else {
            continue;
        };
        let Some(index) = rest.split('-').next().and_then(|value| value.parse::<i32>().ok())
        else {
            continue;
        };
        if index > secondary_count {
            let _ = window.close();
        }
    }
    crate::boot::mark_t("band-setup-turn");
    if failures.is_empty() {
        crate::boot::mark_t("band-setup-done");
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

/// Whether the hosted band set differs from what the preferences ask for.
/// apply_surfaces uses it to attach a second band when "every display" is turned
/// on, and to tear the extras down when it is turned off.
pub fn bands_mismatch(app: &AppHandle, dual_screen: bool) -> bool {
    let wanted = 1 + if dual_screen { secondary_taskbar_count() } else { 0 };
    let actual = app
        .webview_windows()
        .keys()
        .filter(|label| label.starts_with(BASE_LABEL))
        .count() as i32;
    actual != wanted
}

pub fn save_align(align: &str) {
    let path = align_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, align);
}

fn read_align() -> Option<String> {
    std::fs::read_to_string(align_path())
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| value == "left" || value == "center" || value == "right")
}

fn align_path() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("taskbar-align.txt")
}

/// The side the band is placed on ("left" or "right").
pub fn current_side() -> String {
    read_side().unwrap_or_else(|| "left".to_string())
}

/// The alignment the band currently uses.
pub fn current_align() -> String {
    read_align().unwrap_or_else(|| "left".to_string())
}

/// True while at least one taskbar band window exists.
pub fn present(app: &AppHandle) -> bool {
    app.webview_windows()
        .keys()
        .any(|label| label.starts_with(BASE_LABEL))
}

/// Close every taskbar band window. Explorer drops the host with them; the next
/// attach rebuilds it, which is what the "tray only" preference needs.
pub fn teardown(app: &AppHandle) {
    if !crate::is_main_thread() {
        // destroy() from an IPC thread only posts the teardown; taking the gate
        // there would prove nothing. Post the whole job to the loop instead.
        crate::uiop::defer_named(app, "taskbar-teardown", 0, |app| teardown_locked(app));
        return;
    }
    match crate::uiop::enter() {
        Some(_permit) => teardown_locked(app),
        None => crate::uiop::defer_named(app, "taskbar-teardown", 150, |app| teardown_locked(app)),
    }
}

/// The body of teardown. Runs on the event loop, inside a window-gate job.
pub(crate) fn teardown_locked(app: &AppHandle) {
    crate::boot::mark_t("band-teardown");
    if let Ok(mut hover) = HOVER.lock() {
        *hover = None;
    }
    // No chips means "nothing can be hovered": the reconcile pass hides any
    // label that is still up and then holds until the next band reports.
    if let Ok(mut map) = surfaces().lock() {
        map.clear();
    }
    if let Ok(mut map) = hits().lock() {
        map.clear();
    }
    // This also stops the tooltip watchdog: the label and the thread that would
    // retire it both go, so a band rebuilt over this one cannot inherit a label.
    crate::tooltip::hide(app);
    // Stop the controllers before their windows go away: a controller that is
    // still running recreates its window (Explorer restart, DPI change) and a
    // second band would then sit over the one rebuilt after this teardown.
    BAND_HANDLES.with_borrow_mut(|handles| {
        for handle in handles.drain(..) {
            handle.stop();
        }
    });
    for (label, window) in app.webview_windows() {
        if label.starts_with(BASE_LABEL) {
            let _ = window.destroy();
        }
    }
}

pub fn save_side(side: &str) {
    let path = side_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, side);
}

fn read_side() -> Option<String> {
    std::fs::read_to_string(side_path())
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| value == "left" || value == "right")
}

fn side_path() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("taskbar-side.txt")
}

fn secondary_taskbar_count() -> i32 {
    let class: Vec<u16> = "Shell_SecondaryTrayWnd\0".encode_utf16().collect();
    let mut count = 0;
    let mut after: HWND = std::ptr::null_mut();
    loop {
        let hwnd = unsafe { FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), std::ptr::null()) };
        if hwnd.is_null() {
            break;
        }
        count += 1;
        after = hwnd;
    }
    count
}

/// Metrics the band page lays itself out with. band_width is the hosted
/// window's real width in CSS px (outer size / scale factor), which is the box
/// the band's flex row lives in: taskbar.js hands it to VOVBand.fit() as the
/// width, so the size decision happens in one place in JS. available stays the
/// free stretch between the app list and the notification area.
pub fn metrics(window: &WebviewWindow) -> Result<TaskbarMetrics, String> {
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    let monitor = window
        .current_monitor()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "E_TASKBAR: no current monitor".to_string())?;
    let fallback_width = monitor.size().width as f64 / scale - 16.0;
    let (available, height) = match taskbar() {
        Some(taskbar) if taskbar.rect.overlaps(&monitor) => {
            let tray_left = child_rect(taskbar.hwnd, "TrayNotifyWnd")
                .map(|rect| rect.left)
                .unwrap_or(taskbar.rect.right - (220.0 * scale) as i32);
            let apps_right = child_rect(taskbar.hwnd, "MSTaskSwWClass")
                .or_else(|| child_rect(taskbar.hwnd, "ReBarWindow32"))
                .map(|rect| rect.right)
                .unwrap_or(taskbar.rect.left);
            let available = ((tray_left - apps_right) as f64 / scale - 12.0).max(80.0);
            (available, taskbar.rect.height() as f64 / scale)
        }
        _ => (fallback_width.max(80.0), HEIGHT_LOGICAL),
    };
    // The band paints no ground of its own (the user rule: mark + figure only,
    // no card, no border), so its ink must follow the bar in both themes. A
    // fixed skin colour without a plate would disappear on a bar of the same
    // tone, so the old follow-system-off material is gone; the flag stays false
    // so the page and any older preview keep one shape.
    let theme = theme();
    let fixed = false;
    let side = read_side().unwrap_or_else(|| "left".to_string());
    // The band is laid out in its real window, not the preferred width: the host
    // may have shrunk it because the app list or the notification area moved.
    let band_width = window
        .outer_size()
        .map(|size| size.width as f64 / scale)
        .unwrap_or(if side == "right" {
            WIDTH_LOGICAL_RIGHT
        } else {
            WIDTH_LOGICAL_LEFT
        })
        .max(80.0);
    Ok(TaskbarMetrics {
        available,
        height,
        theme,
        fixed,
        band_width,
        side,
        align: read_align().unwrap_or_else(|| "left".to_string()),
    })
}


/// The taskbar's current DPI scale (1.0 = 96 dpi), or 0 when it cannot be
/// read. The scaling watcher in `theme` compares this value across broadcasts;
/// a change means the hosted band has to be rebuilt at the new preferred width.
pub fn taskbar_dpi_scale() -> f64 {
    let Some(taskbar) = taskbar() else {
        return 0.0;
    };
    let dpi = unsafe { GetDpiForWindow(taskbar.hwnd) };
    if dpi == 0 {
        return 0.0;
    }
    f64::from(dpi) / 96.0
}

/// The empty stretch between the end of the app list and the notification area,
/// in CSS px. Centre/right alignment moves the chips inside this stretch, so the
/// band must actually own it; a fixed 543 px window only ever moved a little.
fn available_width_logical() -> f64 {
    let Some(taskbar) = taskbar() else {
        return WIDTH_LOGICAL_LEFT;
    };
    let scale = unsafe { GetDpiForWindow(taskbar.hwnd) } as f64 / 96.0;
    if !scale.is_finite() || scale <= 0.0 {
        return WIDTH_LOGICAL_LEFT;
    }
    // On Windows 11's centred taskbar the whole left stretch before the Start
    // button is empty. That is the region the user means by "left, centre it":
    // a band placed at x=0 must be as wide as that stretch, or centre alignment
    // only moves a few pixels inside a small box near Start.
    let start_left = child_rect(taskbar.hwnd, "Start").map(|rect| rect.left);
    let tray_left = child_rect(taskbar.hwnd, "TrayNotifyWnd")
        .map(|rect| rect.left)
        .unwrap_or(taskbar.rect.right - (220.0 * scale) as i32);
    let apps_right = child_rect(taskbar.hwnd, "MSTaskSwWClass")
        .or_else(|| child_rect(taskbar.hwnd, "ReBarWindow32"))
        .map(|rect| rect.right)
        .unwrap_or(taskbar.rect.left);
    let region = if let Some(start_left) = start_left {
        let logical = (start_left as f64) / scale;
        if logical > 220.0 {
            logical - 8.0
        } else {
            (tray_left - apps_right) as f64 / scale - 12.0
        }
    } else {
        (tray_left - apps_right) as f64 / scale - 12.0
    };
    region.max(120.0)
}

fn taskbar() -> Option<Taskbar> {
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    if hwnd.is_null() {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    Some(Taskbar {
        hwnd,
        rect: Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        },
    })
}

fn child_rect(parent: HWND, class: &str) -> Option<Rect> {
    let class: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe {
        FindWindowExW(
            parent,
            std::ptr::null_mut(),
            class.as_ptr(),
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    Some(Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

fn theme() -> String {
    if crate::theme::system_uses_light() {
        "light".to_string()
    } else {
        "dark".to_string()
    }
}
