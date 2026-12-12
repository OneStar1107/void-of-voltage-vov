//! Is something genuinely fullscreen right now?
//!
//! Until 0.9.4.1.0.5 the band only knew about the *auto-hidden* taskbar: that
//! bar slides off the screen, its rect leaves the monitor, and the strip went
//! with it. A borderless fullscreen window (fullscreen video, a game in
//! borderless mode, a slideshow) leaves the taskbar exactly where it is, so the
//! strip kept painting over the content.
//!
//! The rule is the one Chromium has shipped on Windows for a decade
//! (`ui/base/fullscreen_win.cc`), reduced to the two signals that do not need a
//! shell hook or a window subclass:
//!
//! 1. **the shell says so.** `SHQueryUserNotificationState` returns
//!    `QUNS_RUNNING_D3D_FULL_SCREEN` for a game in exclusive/D3D fullscreen and
//!    `QUNS_PRESENTATION_MODE` for a slideshow. Both mean "do not interrupt",
//!    and both are the platform's own definition of fullscreen.
//! 2. **or the foreground window covers its whole monitor with no frame.** It
//!    has no caption (`WS_DLGFRAME`), no resize border (`WS_THICKFRAME`), no
//!    windowed edge (`WS_EX_WINDOWEDGE`) and is not a tool window
//!    (`WS_EX_TOOLWINDOW`). Its rect equals the monitor rect exactly.
//!
//! Both are needed. (1) misses borderless-windowed games and fullscreen video,
//! which never enter D3D exclusive mode; (2) misses exclusive-mode D3D, which
//! has no ordinary window rect at all. The shell's own windows (the desktop,
//! the taskbar) and VOV's own windows are excluded: they cover the screen by
//! design and must never hide the strip.
//!
//! The probe is cached for a quarter of a second because the band re-places
//! itself every 500 ms and `SHQueryUserNotificationState` is a cross-process
//! shell call; a hidden strip that comes back one frame late is invisible, a
//! shell call every 16 ms of the click burst is not.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL,
};
use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, TranslateMessage, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, GWL_EXSTYLE,
    GA_ROOT, GWL_STYLE, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

/// `QUNS_RUNNING_D3D_FULL_SCREEN`: a fullscreen D3D application owns the screen.
pub(crate) const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 2;
/// `QUNS_PRESENTATION_MODE`: the presenter view of a slideshow.
pub(crate) const QUNS_PRESENTATION_MODE: i32 = 3;

const WS_DLGFRAME: u32 = 0x0040_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

/// How long a probe result stays fresh, in milliseconds.
const CACHE_MS: u64 = 250;

static CHECKED_AT: AtomicU64 = AtomicU64::new(0);
static WATCH_APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();
static LAST_POST: AtomicU64 = AtomicU64::new(0);
/// Last moment a probe said "fullscreen". Used to keep the strip hidden for a
/// moment after the screen starts settling back, instead of flashing it up
/// between two of the game's own mode-change frames.
static LAST_FULLSCREEN_MS: AtomicU64 = AtomicU64::new(0);
/// When the current cover was first seen. A cover shorter than
/// `COVER_MIN_MS` is a window passing through full size (a game restoring
/// itself), not fullscreen, and must not arm the settle window.
static COVER_SINCE: AtomicU64 = AtomicU64::new(0);
const COVER_MIN_MS: u64 = 120;
static ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_STATE: AtomicU64 = AtomicU64::new(u32::MAX as u64);

/// The shell's own fullscreen states.
pub(crate) fn shell_state_is_fullscreen(state: i32) -> bool {
    state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE
}

/// True when `rect` is exactly `monitor` and the styles carry no frame.
///
/// Pure so it can be tested at 100 % and 150 % without a desktop: every number
/// here is a physical pixel.
pub(crate) fn window_is_fullscreen(
    rect: (i32, i32, i32, i32),
    monitor: (i32, i32, i32, i32),
    style: u32,
    ex_style: u32,
) -> bool {
    if rect.2 <= rect.0 || rect.3 <= rect.1 {
        return false;
    }
    if rect != monitor {
        return false;
    }
    style & (WS_DLGFRAME | WS_THICKFRAME) == 0
        && ex_style & (WS_EX_WINDOWEDGE | WS_EX_TOOLWINDOW) == 0
}

/// True when a frameless window covers at least 90 % of its monitor.
///
/// Stricter than "is it exactly the monitor" and looser at the same time: a
/// game that switches to fullscreen animates its window from 900x600 through
/// 2000x1200 to 2560x1600, and only the last frame equals the monitor. Waiting
/// for equality leaves the strip on screen for the whole animation, which is
/// exactly the second the owner reported. A frameless window that already
/// covers 90 % of both axes has the bar covered, so the strip must be gone.
pub(crate) fn window_hides_bar(
    rect: (i32, i32, i32, i32),
    monitor: (i32, i32, i32, i32),
    style: u32,
    ex_style: u32,
) -> bool {
    // "No title bar" is the only test that means anything here: a window with
    // a caption always carries WS_DLGFRAME. The extended-style checks used to be
    // part of this and they were the reason a real fullscreen video
    // (2560x1599, style 0x170B0000) was *not* recognised until the shell
    // happened to report it 873 ms later - measured on the owner's machine.
    let _ = ex_style;
    let frameless = style & WS_DLGFRAME == 0;
    frameless && covers_most(rect, monitor)
}

/// Either signal is enough - with one guard the real machine forced on us.
///
/// `SHQueryUserNotificationState` reports `QUNS_RUNNING_D3D_FULL_SCREEN` for
/// **any** borderless topmost window that spans the screen width and touches the
/// bottom edge, a 96 px dock included (measured on the owner's desk: a
/// synthetic bottom bar in front reported state 2). Hiding there would delete
/// the strip on exactly the desks that run such a bar, so the shell's claim only
/// counts while the foreground window is actually large: 90 % of its monitor in
/// both axes, or no readable foreground window at all. The window-rect signal
/// needs no such guard - it is the geometry itself.
pub(crate) fn hides_the_band(
    shell_says_fullscreen: bool,
    window_is_fullscreen: bool,
    foreground_is_large: Option<bool>,
) -> bool {
    // A readable foreground window is the authority: if it is not actually
    // covering the bar, the shell's claim is noise. Measured on the owner's
    // machine, a **windowed** game at 2386x1528 (93 % x 95 %) with a normal
    // caption still made SHQueryUserNotificationState report a fullscreen app,
    // and trusting that hid the strip for half a second every time the game got
    // focus. With no readable foreground at all the shell is all we have.
    match foreground_is_large {
        Some(_) => window_is_fullscreen,
        None => window_is_fullscreen || shell_says_fullscreen,
    }
}

/// True when `rect` covers at least 90 % of `monitor` on both axes.
///
/// Pure. A dock bar is full width but a fraction of the height; a game is both.
pub(crate) fn covers_most(rect: (i32, i32, i32, i32), monitor: (i32, i32, i32, i32)) -> bool {
    let w = rect.2 - rect.0;
    let h = rect.3 - rect.1;
    let mw = monitor.2 - monitor.0;
    let mh = monitor.3 - monitor.1;
    if w <= 0 || h <= 0 || mw <= 0 || mh <= 0 {
        return false;
    }
    w as f64 >= mw as f64 * 0.9 && h as f64 >= mh as f64 * 0.9
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// True when the strip must stand down because something is truly fullscreen.
pub(crate) fn active() -> bool {
    let now = now_ms();
    let checked = CHECKED_AT.load(Ordering::Relaxed);
    if checked != 0 && now.saturating_sub(checked) < CACHE_MS {
        return ACTIVE.load(Ordering::Relaxed);
    }
    let value = probe();
    if value {
        let since = COVER_SINCE.load(Ordering::Relaxed);
        if since == 0 {
            COVER_SINCE.store(now, Ordering::Relaxed);
        } else if now.saturating_sub(since) >= COVER_MIN_MS {
            LAST_FULLSCREEN_MS.store(now, Ordering::Relaxed);
        }
    } else {
        COVER_SINCE.store(0, Ordering::Relaxed);
    }
    ACTIVE.store(value, Ordering::Relaxed);
    CHECKED_AT.store(now, Ordering::Relaxed);
    value
}

/// The last shell state read, for the evidence line (i32::MAX until sampled).
pub(crate) fn last_shell_state() -> Option<i32> {
    match LAST_STATE.load(Ordering::Relaxed) {
        value if value > i32::MAX as u64 => None,
        value => Some(value as i32),
    }
}

/// True when the last "fullscreen" verdict is younger than `ms`.
///
/// The strip hides the instant something covers the screen, but it does not
/// come back the instant the cover goes away: a game's mode change (or a video
/// player closing) reveals the taskbar for a few frames, and a strip that
/// reappeared there would be the "flicker" the owner keeps seeing. Waiting for
/// the screen to stay clear for a moment costs 250 ms of absence and removes
/// the flash.
pub(crate) fn recently_fullscreen(ms: u64) -> bool {
    let last = LAST_FULLSCREEN_MS.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < ms
}

/// Forget the cached verdict. Called by the event watcher the moment the
/// foreground window or its geometry changes, so the next band_box asks the
/// shell again instead of trusting a value up to 250 ms old.
pub(crate) fn invalidate() {
    CHECKED_AT.store(0, Ordering::Relaxed);
}

/// Watch the two events that change the answer, instead of polling for them.
///
/// The band re-places itself every 500 ms, so a mode switch used to be noticed
/// up to 750 ms late (500 ms tick + 250 ms probe cache): the strip stayed on top
/// of a fullscreen video for about a second, and came back about a second after
/// the video ended. That is the flicker the owner reported.
///
/// `SetWinEventHook` delivers, out of context, on this thread's message queue:
///
/// * `EVENT_SYSTEM_FOREGROUND` - another window took the front;
/// * `EVENT_SYSTEM_MINIMIZESTART/END` - the game was minimised or restored;
/// * `EVENT_OBJECT_LOCATIONCHANGE` - filtered to the foreground window, which
///   is what a game's own "windowed -> fullscreen" switch changes (the window
///   stays in front, only its rectangle and styles move).
///
/// The hook only invalidates the cache and posts one relayout, so a transition
/// is decided in the next few milliseconds. If the hook cannot be installed the
/// 500 ms watchdog still covers it, just slower.
pub(crate) fn start_watch(app: &tauri::AppHandle) {
    if WATCH_APP.set(app.clone()).is_err() {
        return;
    }
    std::thread::spawn(move || unsafe {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let foreground = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MINIMIZEEND,
            std::ptr::null_mut(),
            Some(on_event),
            0,
            0,
            flags,
        );
        // Window events (0x8000 range) are not inside the session-event range
        // above, so a resize needs its own hook.
        let window = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            std::ptr::null_mut(),
            Some(on_event),
            0,
            0,
            flags,
        );
        if foreground.is_null() && window.is_null() {
            return;
        }
        // Out-of-context events arrive through this thread's message queue.
        let mut message = std::mem::zeroed::<MSG>();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
}

/// The hook callback: decide whether the band's answer may have changed, then
/// post one relayout. Runs on the hook thread; the throttle keeps a dragging
/// window from posting hundreds of relayouts per second.
unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let relevant = match event {
        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => true,
        // A window being moved is only interesting while it is the one in front:
        // that is the game resizing itself from windowed to fullscreen.
        EVENT_OBJECT_LOCATIONCHANGE => {
            // WinForms and many engines report the resize on a child window, so
            // comparing the raw hwnd misses the very change we need. The root
            // ancestor is the window that actually covers the screen.
            let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
            root == unsafe { GetForegroundWindow() }
        }
        _ => false,
    };
    if !relevant || hwnd.is_null() {
        return;
    }
    invalidate();
    // Hide before deciding: the overlay sits above every normal window (owned by
    // the topmost taskbar), so a single late frame is chips drawn on top of a
    // fullscreen video. Hiding costs nothing; it comes back ~10 ms later if the
    // bar is actually clear.
    crate::band_host::hide_all_now();
    post_relayout_soon();
}

/// One relayout, at most one per 40 ms.
fn post_relayout_soon() {
    // Re-decide in one frame rather than after the 40 ms throttle: the strip has
    // just been hidden, and showing it again fast is what keeps normal window
    // switching from looking like a blink.
    schedule_trailing(12);
}

fn post_relayout() {
    // Before start_watch there is nothing to relayout.
    let Some(app) = WATCH_APP.get() else {
        return;
    };
    let now = now_ms();
    let last = LAST_POST.load(Ordering::Relaxed);
    let wait = 40u64.saturating_sub(now.saturating_sub(last));
    if wait > 0 {
        // Trailing edge, not a dropped event: a burst of transitions must end
        // with the *last* state on screen. Dropping the tail is what left the
        // strip stale after rapid fullscreen toggles.
        schedule_trailing(wait);
        return;
    }
    LAST_POST.store(now, Ordering::Relaxed);
    {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || crate::band_host::relayout(&handle));
    }
}

/// One pending trailing relayout at most, so a burst cannot spawn a thread per
/// event.
fn schedule_trailing(after_ms: u64) {
    static PENDING: AtomicBool = AtomicBool::new(false);
    if PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(after_ms.max(1)));
        PENDING.store(false, Ordering::SeqCst);
        LAST_POST.store(now_ms(), Ordering::Relaxed);
        if let Some(app) = WATCH_APP.get() {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || crate::band_host::relayout(&handle));
        }
    });
}

fn probe() -> bool {
    let shell_fullscreen = shell_says_fullscreen();
    let fg = foreground_info();
    let fg_class = {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            String::new()
        } else {
            class_of(hwnd)
        }
    };
    let window_full = fg
        .map(|info| {
            !is_shell_class(&fg_class)
                && (window_is_fullscreen(info.rect, info.monitor, info.style, info.ex_style)
                    || window_hides_bar(info.rect, info.monitor, info.style, info.ex_style))
        })
        .unwrap_or(false);
    let readable = fg.and_then(|info| {
        if info.monitor.2 > info.monitor.0 {
            Some(covers_most(info.rect, info.monitor))
        } else {
            None
        }
    });
    // The shell may only speak when there is no foreground window at all. A
    // foreground window whose monitor cannot be read (Explorer's internal
    // ForegroundStaging window, seen on every Alt-Tab) is not evidence of a
    // fullscreen app: measured, that fallback hid the strip for 30-90 ms on
    // every single window switch.
    hides_the_band(shell_fullscreen && fg.is_none(), window_full, readable)
}

/// Signal 1 on its own, for the evidence line and for the tests that pin which
/// signal fired on a real machine.
pub(crate) fn shell_says_fullscreen() -> bool {
    shell_state().map(shell_state_is_fullscreen).unwrap_or(false)
}

/// Every input the decision used, as one line for band.log. Computed on demand:
/// it is written once per hide, never per frame.
pub(crate) fn details_text() -> String {
    let shell = shell_state();
    let shell_full = shell.map(shell_state_is_fullscreen).unwrap_or(false);
    let fg = unsafe { GetForegroundWindow() };
    let class = if fg.is_null() { String::from("-") } else { class_of(fg) };
    let info = foreground_info();
    let window_full = info
        .map(|info| {
            !is_shell_class(&class)
                && (window_is_fullscreen(info.rect, info.monitor, info.style, info.ex_style)
                    || window_hides_bar(info.rect, info.monitor, info.style, info.ex_style))
        })
        .unwrap_or(false);
    let large = info
        .map(|info| covers_most(info.rect, info.monitor))
        .map(|value| if value { "1" } else { "0" })
        .unwrap_or("-");
    format!(
        "quns={:?} shell={} window={} large={large} fg={class}",
        shell,
        u8::from(shell_full),
        u8::from(window_full)
    )
}

fn shell_state() -> Option<i32> {
    let mut state: i32 = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    LAST_STATE.store(state as u32 as u64, Ordering::Relaxed);
    if hr >= 0 {
        Some(state)
    } else {
        None
    }
}

/// Class names the desktop and the taskbar use. They cover the monitor by
/// design, so they must never count as a fullscreen application.
fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "VovBandHost"
            // Explorer's own full-screen overlays: the Alt-Tab switcher, the
            // task view, the tray overflow and the start surface are separate
            // XAML islands that cover 90% of the monitor for a few frames. They
            // must never count as a fullscreen application - measured, the
            // Alt-Tab switcher was making the strip blink on every window switch.
            | "XamlExplorerHostIslandWindow"
            | "TaskListThumbnailWnd"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
    )
}

fn class_of(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..len as usize])
}

/// Everything the decision needs about the window in front.
#[derive(Clone, Copy)]
struct Foreground {
    rect: (i32, i32, i32, i32),
    monitor: (i32, i32, i32, i32),
    style: u32,
    ex_style: u32,
}

fn foreground_info() -> Option<Foreground> {
    let wnd = unsafe { GetForegroundWindow() };
    if wnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(wnd, &mut pid) };
    if pid == std::process::id() {
        return None;
    }
    if is_shell_class(&class_of(wnd)) {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(wnd, &mut rect) } == 0 {
        return None;
    }
    let monitor = unsafe { MonitorFromWindow(wnd, MONITOR_DEFAULTTONULL) };
    if monitor.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        dwFlags: 0,
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    Some(Foreground {
        rect: (rect.left, rect.top, rect.right, rect.bottom),
        monitor: (
            info.rcMonitor.left,
            info.rcMonitor.top,
            info.rcMonitor.right,
            info.rcMonitor.bottom,
        ),
        style: unsafe { GetWindowLongW(wnd, GWL_STYLE) } as u32,
        ex_style: unsafe { GetWindowLongW(wnd, GWL_EXSTYLE) } as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2560x1600 monitor at the origin, and a window that covers it.
    const MONITOR: (i32, i32, i32, i32) = (0, 0, 2560, 1600);

    #[test]
    fn the_shell_states_that_mean_fullscreen() {
        assert!(shell_state_is_fullscreen(QUNS_RUNNING_D3D_FULL_SCREEN));
        assert!(shell_state_is_fullscreen(QUNS_PRESENTATION_MODE));
        // 0 = not present, 4 = busy (screen sharing), 5 = accepts
        // notifications, 6 = quiet time, 7 = app. None of those is fullscreen.
        for quiet in [0, 1, 4, 5, 6, 7] {
            assert!(!shell_state_is_fullscreen(quiet), "state {quiet}");
        }
    }

    #[test]
    fn a_borderless_window_the_size_of_the_monitor_is_fullscreen() {
        // WS_POPUP | WS_VISIBLE only: no caption, no thick frame.
        assert!(window_is_fullscreen(MONITOR, MONITOR, 0x8000_0000, 0));
    }

    #[test]
    fn a_maximised_window_with_a_caption_is_not() {
        // WS_OVERLAPPEDWINDOW: caption + thick frame; the taskbar is still
        // visible above it, so the strip must stay.
        assert!(!window_is_fullscreen(MONITOR, MONITOR, 0x00CF_0000, 0));
        assert!(!window_is_fullscreen(MONITOR, MONITOR, 0x0000_0000, WS_EX_WINDOWEDGE));
        assert!(!window_is_fullscreen(MONITOR, MONITOR, 0x0000_0000, WS_EX_TOOLWINDOW));
    }

    #[test]
    fn a_window_smaller_than_the_monitor_is_not_fullscreen() {
        // One pixel short on any edge is the ordinary "almost maximised" case
        // that leaves a sliver of desktop visible.
        assert!(!window_is_fullscreen((0, 0, 2559, 1600), MONITOR, 0, 0));
        assert!(!window_is_fullscreen((0, 0, 2560, 1599), MONITOR, 0, 0));
        assert!(!window_is_fullscreen((0, 1, 2560, 1600), MONITOR, 0, 0));
        assert!(!window_is_fullscreen((-1, 0, 2560, 1600), MONITOR, 0, 0));
    }

    #[test]
    fn a_second_monitor_window_is_not_fullscreen_for_this_monitor() {
        let other = (2560, 0, 5120, 1440);
        assert!(!window_is_fullscreen(other, MONITOR, 0, 0));
        assert!(window_is_fullscreen(other, other, 0, 0));
    }

    #[test]
    fn an_empty_rect_is_never_fullscreen() {
        assert!(!window_is_fullscreen((0, 0, 0, 0), (0, 0, 0, 0), 0, 0));
    }

    #[test]
    fn either_signal_is_enough() {
        assert!(hides_the_band(true, false, None));
        assert!(hides_the_band(false, true, Some(false)));
        assert!(hides_the_band(true, true, Some(true)));
        assert!(!hides_the_band(false, false, Some(true)));
    }

    /// The owner's desk grew a bottom bar during the 0.9.4.1.0.6 test round: a
    /// full-width, 96 px, borderless topmost window. The shell called that
    /// `QUNS_RUNNING_D3D_FULL_SCREEN` (state 2) and the strip vanished on a desk
    /// that was not fullscreen at all.
    #[test]
    fn a_full_width_bar_in_front_does_not_count_as_fullscreen() {
        let bar = (0, 1504, 2560, 1600);
        assert!(!covers_most(bar, MONITOR));
        // The shell still says fullscreen, the window is not, and it is small:
        // the strip must stay.
        assert!(!hides_the_band(true, false, Some(covers_most(bar, MONITOR))));
    }

    /// The owner's windowed game: 2386x1528 with a normal caption. The shell
    /// calls it fullscreen; it does not cover the bar, so the strip stays.
    #[test]
    fn a_large_windowed_game_does_not_count_as_fullscreen() {
        let shop = (0, 0, 2386, 1528);
        assert!(!window_hides_bar(shop, MONITOR, 0x14CA_0000, 0x0004_0100));
        assert!(covers_most(shop, MONITOR));
        // Shell says fullscreen, the window is readable and not a cover.
        assert!(!hides_the_band(true, false, Some(true)));
        // With no readable foreground the shell is all we have.
        assert!(hides_the_band(true, false, None));
    }

    #[test]
    fn a_game_one_pixel_off_the_monitor_still_hides() {
        let game = (0, 0, 2559, 1600);
        // The exact-rect rule misses it ...
        assert!(!window_is_fullscreen(game, MONITOR, 0, 0));
        // ... the loose rule catches it (frameless and covering).
        assert!(window_hides_bar(game, MONITOR, 0, 0));
        assert!(hides_the_band(false, true, Some(true)));
    }

    /// The game animates 900x600 -> 2560x1600. Waiting for the exact monitor
    /// rect leaves the strip up for the whole animation; 90 % coverage catches
    /// it while the bar is already hidden behind the window.
    /// A real browser fullscreen video: 2560x1599 at 0,0, style 0x170B0000
    /// (no caption, maximise box present). One pixel short of the monitor and
    /// with a non-empty extended style - it must still count as covering.
    #[test]
    fn a_real_fullscreen_video_one_pixel_short_still_hides() {
        let video = (0, 0, 2560, 1599);
        assert!(!window_is_fullscreen(video, MONITOR, 0x170B_0000, 0x0000_0100));
        assert!(window_hides_bar(video, MONITOR, 0x170B_0000, 0x0000_0100));
        assert!(hides_the_band(false, true, Some(true)));
    }

    #[test]
    fn a_growing_frameless_window_hides_the_bar_before_it_is_exact() {
        let mid = (0, 0, 2400, 1500);
        assert!(!window_is_fullscreen(mid, MONITOR, 0, 0));
        assert!(covers_most(mid, MONITOR));
        assert!(window_hides_bar(mid, MONITOR, 0, 0));
        // A framed window of the same size is just a big window.
        assert!(!window_hides_bar(mid, MONITOR, 0x00CF_0000, 0));
        // And a small frameless window is not a cover.
        assert!(!window_hides_bar((300, 300, 900, 700), MONITOR, 0, 0));
    }

    #[test]
    fn covers_most_needs_both_axes() {
        assert!(covers_most((0, 0, 2560, 1600), MONITOR));
        assert!(covers_most((-128, -72, 2688, 1672), MONITOR));
        assert!(!covers_most((0, 0, 2560, 1400), MONITOR));
        assert!(!covers_most((0, 0, 2000, 1600), MONITOR));
        assert!(!covers_most((0, 0, 0, 0), MONITOR));
    }

    #[test]
    fn the_desktop_and_the_taskbar_are_not_fullscreen_windows() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "VovBandHost",
        ] {
            assert!(is_shell_class(class), "{class}");
        }
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
        assert!(!is_shell_class(""));
    }
}