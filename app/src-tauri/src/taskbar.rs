use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Mutex, OnceLock};

use tauri::AppHandle;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, FindWindowW, GetMessageW, GetWindowRect, IsHungAppWindow,
    TranslateMessage, MSG,
};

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

static CLICK_APP: OnceLock<AppHandle> = OnceLock::new();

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
/// Messages leave the hook: a button press/release, or a coalesced pointer
/// move. The worker blocks on this channel when nothing happens instead of
/// waking 62 times a second just to see an empty queue.
#[derive(Clone, Copy)]
enum HookMsg {
    Button { released: bool, x: i32, y: i32 },
    Move,
}
static CLICK_TX: OnceLock<Sender<HookMsg>> = OnceLock::new();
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
                    let _ = tx.send(HookMsg::Button { released: false, x: info.x, y: info.y });
                }
            }
            WM_LBUTTONUP => {
                if GRIP_DOWN.swap(false, Ordering::SeqCst) {
                    crate::widget::grip_released();
                    return 1;
                }
                if let Some(tx) = CLICK_TX.get() {
                    let _ = tx.send(HookMsg::Button { released: true, x: info.x, y: info.y });
                }
            }
            WM_MOUSEMOVE => {
                INPUT_MS.store(vov_core::rules::now_millis(), Ordering::SeqCst);
                MOVE_PACKED.store(pack(info.x, info.y), Ordering::Relaxed);
                // Only the first move since the worker last looked sends a
                // wake-up: a 1000 Hz mouse produces at most one queued message
                // per handled pass, never a growing queue.
                if !MOVE_DIRTY.swap(true, Ordering::AcqRel) {
                    if let Some(tx) = CLICK_TX.get() {
                        let _ = tx.send(HookMsg::Move);
                    }
                }
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(0, code, wparam, lparam) }
}

/// The chip under a screen point: id, hover label and state.
///
/// The rectangles are the native frame's own hits; the band host owns the
/// client-to-screen conversion (Windows' ScreenToClient on the band HWND), so
/// this file only has to keep the hook off the event loop.
fn hit_at(x: i32, y: i32) -> Option<(String, String, String, i32, i32)> {
    crate::band_host::hit_at(x, y)
}

/// The chip under the pointer right now, or `None` when the pointer is over
/// empty taskbar or Windows cannot report it. The tooltip reconcile pass polls
/// this to prove that a visible label still names the chip the pointer rests on.
pub(crate) fn cursor_hover_id() -> Option<String> {
    hover_target().map(|(id, _, _, _, _)| id)
}

/// Everything the hover label needs about the chip under the pointer: id, the
/// words, the state class, and the anchor the label should sit above.
///
/// The reconcile pass uses this instead of waiting for a crossing, so a pointer
/// that was already resting on a chip when VOV started still gets a label.
pub(crate) fn hover_target() -> Option<(String, String, String, i32, i32)> {
    crate::band_host::hover_target()
}

/// True while at least one band has chips the pointer can land on. The
/// reconcile pass does nothing at all when this is false, so a torn-down band
/// (tray-only mode, side switch, Explorer restart) costs it one lock per tick.
pub(crate) fn has_surface() -> bool {
    crate::band_host::has_surface()
}

/// How many bands have chips, and how many band windows exist. The hover debug
/// line prints both, and a torn-down band is (0, 0).
pub(crate) fn hit_counts() -> (usize, usize) {
    crate::band_host::hit_counts()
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
fn spawn_hook_worker(rx: Receiver<HookMsg>) {
    let spawned = std::thread::Builder::new()
        .name("vov-hook-worker".into())
        .spawn(move || loop {
            // Blocked until the hook actually has something to say. Idle cost:
            // one sleeping thread, zero wake-ups.
            match rx.recv() {
                Ok(HookMsg::Button { released, x, y }) => {
                    // A taskbar click can raise Shell_TrayWnd during its animation;
                    // keep the band on top for the next 800 ms instead of letting the
                    // watchdog show a blink. Both press and release count.
                    crate::band_host::start_raise_burst();
                    if released {
                        on_global_click(x, y);
                    }
                }
                Ok(HookMsg::Move) => {
                    // Coalesce a burst: one hit test per ~12 ms is faster than
                    // the pointer can change the hover target, and a 1000 Hz
                    // mouse no longer costs 1000 hit tests per second.
                    std::thread::sleep(std::time::Duration::from_millis(12));
                }
                Err(_) => return,
            }
            // Coalesce anything that queued up while the last batch ran.
            loop {
                match rx.try_recv() {
                    Ok(HookMsg::Button { released, x, y }) => {
                        crate::band_host::start_raise_burst();
                        if released {
                            on_global_click(x, y);
                        }
                    }
                    Ok(HookMsg::Move) => {}
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if MOVE_DIRTY.swap(false, Ordering::AcqRel) {
                let (x, y) = unpack(MOVE_PACKED.load(Ordering::Relaxed));
                on_global_move(x, y);
            }
        });
    if let Err(error) = spawned {
        eprintln!("E_TASKBAR: hook worker failed to start: {error}");
    }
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

/// True when Windows' own taskbar alignment is center (the default) rather
/// than left. Read from the same value the Settings app writes; a missing value
/// means the Windows 11 default, center.
pub fn windows_taskbar_centered() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced")
        .ok()
        .and_then(|key| key.get_value::<u32, _>("TaskbarAl").ok())
        .map(|value| value != 0)
        .unwrap_or(true)
}

pub fn setup(app: &AppHandle, target: &str) -> Result<(), String> {
    if !crate::is_main_thread() {
        return Err("E_TASKBAR: setup must run on the event loop".to_string());
    }
    match crate::uiop::enter() {
        Some(_permit) => setup_locked(app, target),
        None => Err("E_TASKBAR: another window operation is in flight".to_string()),
    }
}

/// The body of setup. Runs on the event loop, inside a window-gate job.
pub(crate) fn setup_locked(app: &AppHandle, target: &str) -> Result<(), String> {
    // A right-side band is right-aligned by definition. Migrating the file here
    // fixes a state written by an older build (side=right, align=left) before
    // the first frame is drawn.
    normalize_align();
    if !explorer_taskbar_responding() {
        return Err("E_TASKBAR: Explorer is not responding; not attaching this round".to_string());
    }
    // The display target picks the real taskbar window(s) that host the strip:
    // primary only, the first secondary monitor, or every taskbar.
    let wanted = wanted_band_indices(target);
    let mut failures: Vec<String> = Vec::new();
    for &index in &wanted {
        if crate::band_host::has_band(index) {
            continue;
        }
        if let Err(error) = crate::band_host::create_locked(app, index) {
            eprintln!("E_TASKBAR: band {index}: {error}");
            failures.push(format!("band {index}: {error}"));
        }
    }
    // Turning the preference off (or unplugging a display) must remove the
    // extra bands, not leave them painting over a taskbar that no longer owns
    // them.
    crate::band_host::retain_indices(&wanted);
    crate::band_host::start_watch(app);
    // React to foreground / window-geometry changes instead of waiting for the
    // 500 ms watchdog: a mode switch must move the strip in one frame.
    crate::fullscreen::start_watch(app);
    crate::boot::mark_t("band-setup-turn");
    if failures.is_empty() {
        crate::boot::mark_t("band-setup-done");
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

/// Whether the native band set differs from what the preferences ask for.
/// apply_surfaces uses it to attach a second band when "every display" is turned
/// on, and to tear the extras down when it is turned off.
pub fn bands_mismatch(_app: &AppHandle, target: &str) -> bool {
    let mut current = crate::band_host::indices();
    let mut wanted = wanted_band_indices(target);
    current.sort_unstable();
    wanted.sort_unstable();
    current != wanted
}

/// Taskbar band hosts wanted for a display target. Index 0 is the primary
/// taskbar; index N is the Nth secondary taskbar (left-to-right order on
/// current Windows builds). "secondary" falls back to primary when no
/// secondary taskbar exists, so the strip never disappears on a single screen.
pub(crate) fn wanted_band_indices(target: &str) -> Vec<i32> {
    crate::displays::band_indices_for_target(target)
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
///
/// The right-hand strip has exactly one correct reading: chips flush with the
/// tray. Centre or left would start the row next to the app buttons, which is
/// the visual overlap the owner reported in image 4. The menu no longer offers
/// the other two there, and this clamp keeps an older saved value from
/// resurrecting them.
pub fn current_align() -> String {
    effective_align(&current_side(), read_align().as_deref())
}

/// The alignment the band and the menu must agree on. Pure, so the rule can be
/// tested without a state file: a right strip is always right-aligned, a left
/// strip keeps the saved choice and falls back to right (next to Start).
fn effective_align(side: &str, saved: Option<&str>) -> String {
    if side == "right" {
        "right".to_string()
    } else {
        saved.unwrap_or("right").to_string()
    }
}

/// Rewrite an alignment that the current side does not allow. Called once at
/// startup and after a side switch, so the menu's pressed state, the band and
/// the saved file never disagree.
pub fn normalize_align() {
    let saved = read_align();
    let effective = effective_align(&current_side(), saved.as_deref());
    if saved.as_deref() != Some(effective.as_str()) {
        save_align(&effective);
    }
}

/// True while at least one taskbar band window exists.
pub fn present(_app: &AppHandle) -> bool {
    crate::band_host::present()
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
    // This also stops the tooltip watchdog: the label and the thread that would
    // retire it both go, so a band rebuilt over this one cannot inherit a label.
    crate::tooltip::hide(app);
    // Closing the host detaches the window from the taskbar before the window
    // itself is destroyed, so a band rebuilt over this one cannot be recreated
    // by a host that is still alive.
    crate::band_host::teardown_locked(app);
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

/// Metrics the settings previews lay themselves out with.
///
/// band_width is the width the native band actually owns, in DIPs, read from the
/// band host - the same box the frame was rendered in, so a preview cannot
/// promise a slot the taskbar does not draw. available stays the free stretch
/// between the app list and the notification area, height the taskbar height.
pub fn metrics() -> Result<TaskbarMetrics, String> {
    let scale = taskbar_dpi_scale();
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let theme = theme();
    let side = read_side().unwrap_or_else(|| "left".to_string());
    let fallback_width = taskbar()
        .map(|taskbar| {
            let width = (taskbar.rect.right - taskbar.rect.left) as f64 / scale;
            (width - 16.0).max(80.0)
        })
        .unwrap_or(if side == "right" {
            crate::band_host::WIDTH_RIGHT_DIP
        } else {
            crate::band_host::WIDTH_LEFT_DIP
        });
    let (available, height) = match taskbar() {
        Some(taskbar) => {
            let tray_left = child_rect(taskbar.hwnd, "TrayNotifyWnd")
                .map(|rect| rect.left)
                .unwrap_or(taskbar.rect.right - (220.0 * scale) as i32);
            let apps_right = child_rect(taskbar.hwnd, "MSTaskSwWClass")
                .or_else(|| child_rect(taskbar.hwnd, "ReBarWindow32"))
                .map(|rect| rect.right)
                .unwrap_or(taskbar.rect.left);
            let available = ((tray_left - apps_right) as f64 / scale).max(80.0);
            (available, taskbar.rect.height() as f64 / scale)
        }
        _ => (fallback_width, crate::band_host::HEIGHT_DIP),
    };
    // The band paints no ground of its own (the user rule: mark + figure only,
    // no card, no border), so its ink must follow the bar in both themes. A
    // fixed skin colour without a plate would disappear on a bar of the same
    // tone, so the old follow-system-off material is gone; the flag stays false
    // so older previews keep one shape.
    let fixed = false;
    // The band lays itself out in its real window, not the preferred width: the
    // host may have shrunk it because the app list or the notification area
    // moved. Before the first band exists, fall back to the requested width.
    let band_width = crate::band_host::width_dip()
        .unwrap_or_else(|| crate::band_host::desired_width_dip(&side))
        .max(80.0);
    Ok(TaskbarMetrics {
        available,
        height,
        theme,
        fixed,
        band_width,
        side,
        align: current_align(),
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
/// in DIPs. Centre/right alignment moves the chips inside this stretch, so the
/// band must actually own it; a fixed 543 px window only ever moved a little.
pub(crate) fn available_width_logical() -> f64 {
    let Some(taskbar) = taskbar() else {
        return crate::band_host::WIDTH_LEFT_DIP;
    };
    let scale = unsafe { GetDpiForWindow(taskbar.hwnd) } as f64 / 96.0;
    if !scale.is_finite() || scale <= 0.0 {
        return crate::band_host::WIDTH_LEFT_DIP;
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
    // The chips now sit flush on the edge that faces Start (left strip) or the
    // tray (right strip), so the free width is the distance between the two
    // real controls, without the old inner 8 / 12 DIP reservation.
    let region = if let Some(start_left) = start_left {
        let logical = (start_left as f64) / scale;
        if logical > 220.0 {
            logical
        } else {
            (tray_left - apps_right) as f64 / scale
        }
    } else {
        (tray_left - apps_right) as f64 / scale
    };
    region.max(crate::band_host::MIN_STRIP_DIP)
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