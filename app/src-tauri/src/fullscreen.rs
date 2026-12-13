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
use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL,
};
use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetClassNameW, GetForegroundWindow, GetMessageW, GetShellWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, TranslateMessage,
    EVENT_OBJECT_LOCATIONCHANGE,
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
    // One coalescer for the life of the process. 0.9.4.1.0.8 spawned a thread
    // per event instead; a burst of clicks then created and tore down tens of
    // threads a second, and a failed spawn panics - which aborts, because this
    // runs on an `extern "system"` callback.
    std::thread::spawn(relayout_daemon);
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

/// Every event this hook treats as "the scene changed".
///
/// Pure, so the rule that typing and clicking must not blink the strip is pinned
/// by a test instead of by a comment.
pub(crate) fn is_scene_event(event: u32, object: i32) -> bool {
    match event {
        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => true,
        // `OBJID_WINDOW` (0) is the window box itself. The text caret reports
        // `OBJID_CARET` (-8) on that same front window, which is why every
        // keystroke used to hide and re-place the strip.
        EVENT_OBJECT_LOCATIONCHANGE => object == OBJID_WINDOW,
        _ => false,
    }
}

/// The smallest movement of the front window's own box worth a relayout, in
/// physical pixels. The strip is 48 px tall at 150 %; nothing below a fifth of
/// that can uncover or cover it.
const SCENE_MIN_DELTA_PX: i32 = 8;

/// `OBJID_WINDOW`: the event is about the window, not about an object in it.
const OBJID_WINDOW: i32 = 0;

/// One relayout is never asked for sooner than this.
const RELAYOUT_MIN_GAP_MS: u64 = 12;

/// While a strip is off screen it is re-checked this often, so it comes back
/// within a couple of frames of the cover leaving instead of waiting for the
/// six-second watchdog.
const RELAYOUT_RETRY_MS: u64 = 80;

/// How many retries a hide may cost before the watchdog takes over. A real
/// fullscreen video stays down for minutes, and a tray utility must not spin.
const RELAYOUT_RETRIES: u32 = 15;

/// Did a window box move by at least `min` on any edge?
pub(crate) fn rect_moved_enough(before: [i32; 4], after: [i32; 4], min: i32) -> bool {
    (0..4).any(|edge| (after[edge] - before[edge]).abs() >= min)
}

/// The last box seen for the front window, so a stream of `LOCATIONCHANGE`
/// records can be reduced to the few that are real scene changes.
static SCENE_RECT: Mutex<Option<(isize, [i32; 4])>> = Mutex::new(None);

/// True when `hwnd`'s own rectangle moved enough to be a scene change.
///
/// A movement below the threshold does not refresh the cache, so a slow drift
/// still adds up instead of being lost.
fn scene_rect_changed(hwnd: HWND) -> bool {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return false;
    }
    let now = [rect.left, rect.top, rect.right, rect.bottom];
    let mut last = match SCENE_RECT.lock() {
        Ok(last) => last,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some((seen, before)) = *last {
        // A different window is a change by definition: its box cannot be
        // compared with the previous one.
        if seen == hwnd as isize && !rect_moved_enough(before, now, SCENE_MIN_DELTA_PX) {
            return false;
        }
    }
    *last = Some((hwnd as isize, now));
    true
}

/// True when this window could be covering the strip right now.
///
/// Cheap on purpose: no shell query (`SHQueryUserNotificationState` is a
/// cross-process call waiting on Explorer's UI thread), only the window's own
/// rectangle and styles - the same geometry test `probe` uses. The shell's claim
/// is only needed when there is no readable foreground window at all, and a
/// window event always names one.
fn covers_the_bar(wnd: HWND) -> bool {
    if wnd.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(wnd, &mut pid) };
    if pid == std::process::id() || is_shell_class(&class_of(wnd)) || belongs_to_shell(wnd) {
        return false;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(wnd, &mut rect) } == 0 {
        return false;
    }
    let monitor = unsafe { MonitorFromWindow(wnd, MONITOR_DEFAULTTONULL) };
    if monitor.is_null() {
        return false;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        dwFlags: 0,
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return false;
    }
    let monitor = (
        info.rcMonitor.left,
        info.rcMonitor.top,
        info.rcMonitor.right,
        info.rcMonitor.bottom,
    );
    let rect = (rect.left, rect.top, rect.right, rect.bottom);
    let style = unsafe { GetWindowLongW(wnd, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongW(wnd, GWL_EXSTYLE) } as u32;
    window_is_fullscreen(rect, monitor, style, ex_style)
        || window_hides_bar(rect, monitor, style, ex_style)
}

/// The hook callback. Runs on the hook thread; it never creates a thread of its
/// own, and it only touches a window when the front window really could cover
/// the bar.
unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() || !is_scene_event(event, object) {
        return;
    }
    // A window that is minimising is leaving the screen. Asking what it covers
    // would hide the strip on its way out and show it again a frame later.
    let leaving = event == EVENT_SYSTEM_MINIMIZESTART;
    let front = if event == EVENT_OBJECT_LOCATIONCHANGE {
        // The event names *a* window, not the front one: the root ancestor is
        // the window that can actually cover the screen, and it has to be the
        // one in front.
        let root = GetAncestor(hwnd, GA_ROOT);
        if root.is_null() || root != GetForegroundWindow() || !scene_rect_changed(root) {
            return;
        }
        root
    } else {
        hwnd
    };
    invalidate();
    // Hide before deciding, but only when this window really could be covering
    // the bar. 0.8 hid unconditionally and re-placed 12 ms later: at 60 Hz that
    // is a one-to-two frame hole, which the owner saw as a blink on every click,
    // every keystroke and every window switch.
    if !leaving && covers_the_bar(front) {
        crate::band_host::hide_all_now();
    }
    post_relayout_soon();
}

/// One relayout, at most one per `RELAYOUT_MIN_GAP_MS`.
fn post_relayout_soon() {
    note_relayout(RELAYOUT_MIN_GAP_MS);
}

/// When the next relayout is due. `0` means nothing is pending and the daemon is
/// parked on the condition variable: an idle tray utility must not wake up.
static RELAYOUT_AT: Mutex<u64> = Mutex::new(0);
static RELAYOUT_WAKE: Condvar = Condvar::new();

/// Ask for one relayout no later than `after_ms` from now.
///
/// Earliest wins: a burst of events must not push the answer further out. A
/// deadline set while a pass is running survives it, so the last state still
/// ends up on screen.
fn note_relayout(after_ms: u64) {
    let at = now_ms().saturating_add(after_ms.max(1));
    let mut deadline = match RELAYOUT_AT.lock() {
        Ok(deadline) => deadline,
        Err(poisoned) => poisoned.into_inner(),
    };
    if *deadline == 0 || at < *deadline {
        *deadline = at;
        RELAYOUT_WAKE.notify_one();
    }
}

/// The only place that ever runs a relayout from a timer.
fn relayout_daemon() {
    let mut retries: u32 = 0;
    loop {
        {
            let mut deadline = match RELAYOUT_AT.lock() {
                Ok(deadline) => deadline,
                Err(poisoned) => poisoned.into_inner(),
            };
            loop {
                if *deadline == 0 {
                    deadline = match RELAYOUT_WAKE.wait(deadline) {
                        Ok(deadline) => deadline,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    continue;
                }
                let now = now_ms();
                if now >= *deadline {
                    *deadline = 0;
                    break;
                }
                let wait = Duration::from_millis(*deadline - now);
                deadline = match RELAYOUT_WAKE.wait_timeout(deadline, wait) {
                    Ok((deadline, _)) => deadline,
                    Err(poisoned) => poisoned.into_inner().0,
                };
            }
        }
        LAST_POST.store(now_ms(), Ordering::Relaxed);
        if let Some(app) = WATCH_APP.get() {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || crate::band_host::relayout(&handle));
        }
        // The strip is down: keep looking at the scene a few times a second so a
        // fullscreen video closing is followed by the strip in ~80 ms, not by the
        // six-second watchdog. The budget stops a long video from spinning.
        if crate::band_host::any_hidden() {
            retries += 1;
            if retries <= RELAYOUT_RETRIES {
                note_relayout(RELAYOUT_RETRY_MS);
            }
        } else {
            retries = 0;
        }
    }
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
        note_relayout(wait);
        return;
    }
    LAST_POST.store(now, Ordering::Relaxed);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || crate::band_host::relayout(&handle));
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
    // The Windows 11 26H2 switcher also appears as
    // `XamlExplorerHostIslandWindow_WASDK`; matching the exact name missed it,
    // and a missed switcher hides the strip on every Alt-Tab.
    if class.starts_with("XamlExplorerHostIslandWindow") {
        return true;
    }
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

/// True when `hwnd` belongs to the Windows shell process itself.
///
/// Every Explorer surface - the taskbar, the desktop, the Alt-Tab switcher, Task
/// View, the start surface, the notification centre, the tray flyouts - lives in
/// explorer.exe, and several of them are frameless windows that cover the whole
/// monitor for a few frames. None of them is "another application taking the
/// screen", and a class-name list can never keep up: 0.9.4.1.0.8 missed the
/// `_WASDK` switcher and the strip blinked on every Alt-Tab. The process
/// boundary cannot be outrun - a real fullscreen video or game is never
/// explorer.exe.
fn belongs_to_shell(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let shell = unsafe { GetShellWindow() };
    if shell.is_null() {
        return false;
    }
    let mut owner = 0u32;
    let mut shell_pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
    // Read fresh every time: Explorer restarts hand the desktop to a new process.
    unsafe { GetWindowThreadProcessId(shell, &mut shell_pid) };
    owner != 0 && owner == shell_pid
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
    if is_shell_class(&class_of(wnd)) || belongs_to_shell(wnd) {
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

    /// The Alt-Tab switcher ships in two flavours on Windows 11 26H2 and only
    /// the exact name was on the list, so the `_WASDK` one counted as "another
    /// application covering the screen" and blinked the strip on every switch.
    #[test]
    fn every_flavour_of_the_switcher_is_shell_furniture() {
        assert!(is_shell_class("XamlExplorerHostIslandWindow"));
        assert!(is_shell_class("XamlExplorerHostIslandWindow_WASDK"));
        assert!(is_shell_class("XamlExplorerHostIslandWindowForegroundStaging"));
        // A real application is not shell furniture, whatever it is called.
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
        assert!(!is_shell_class("ApplicationFrameWindow"));
        assert!(!is_shell_class("Notepad"));
    }

    /// 0.9.4.1.0.8 hid and re-placed the strip on every window event it saw, so
    /// the owner got a blink for every character typed and every click. The text
    /// caret reports `EVENT_OBJECT_LOCATIONCHANGE` on the *front window* with
    /// `OBJID_CARET`, which the old "is the root the foreground window" filter
    /// could not tell apart from a game going fullscreen.
    #[test]
    fn the_text_caret_and_child_objects_are_not_scene_changes() {
        // OBJID_WINDOW: the window box itself. This is the only object id that
        // can mean "the window resized"; a game's fullscreen switch fires it.
        assert!(is_scene_event(EVENT_OBJECT_LOCATIONCHANGE, 0));
        // OBJID_CARET (-8): the text cursor, one per keystroke.
        assert!(!is_scene_event(EVENT_OBJECT_LOCATIONCHANGE, -8));
        // OBJID_CLIENT (-4): a child control scrolling or unfolding.
        assert!(!is_scene_event(EVENT_OBJECT_LOCATIONCHANGE, -4));
        // OBJID_SYSMENU (-1), OBJID_MENU (-3): menus opening and closing.
        assert!(!is_scene_event(EVENT_OBJECT_LOCATIONCHANGE, -1));
        assert!(!is_scene_event(EVENT_OBJECT_LOCATIONCHANGE, -3));
        // The three session events are whole-scene changes on their own.
        assert!(is_scene_event(EVENT_SYSTEM_FOREGROUND, 0));
        assert!(is_scene_event(EVENT_SYSTEM_MINIMIZESTART, 0));
        assert!(is_scene_event(EVENT_SYSTEM_MINIMIZEEND, 0));
        // Everything else in the object range is noise for this decision
        // (EVENT_OBJECT_SHOW 0x8002, EVENT_OBJECT_NAMECHANGE 0x800C).
        assert!(!is_scene_event(0x8002, 0));
        assert!(!is_scene_event(0x800C, 0));
    }

    /// A window animating open, snapping into a layout or gaining focus moves by
    /// a pixel or two and cannot uncover the bar. Only a move big enough to
    /// change what is behind the strip may cost a relayout.
    #[test]
    fn a_couple_of_pixels_of_window_movement_is_not_a_scene_change() {
        let base = [100, 100, 900, 700];
        assert!(!rect_moved_enough(base, base, SCENE_MIN_DELTA_PX));
        assert!(!rect_moved_enough(base, [101, 100, 900, 700], SCENE_MIN_DELTA_PX));
        assert!(!rect_moved_enough(base, [100, 103, 903, 700], SCENE_MIN_DELTA_PX));
        assert!(!rect_moved_enough(base, [100, 100, 907, 707], SCENE_MIN_DELTA_PX));
        // Exactly the threshold, either direction, on any edge, is enough.
        assert!(rect_moved_enough(base, [108, 100, 900, 700], SCENE_MIN_DELTA_PX));
        assert!(rect_moved_enough(base, [92, 100, 900, 700], SCENE_MIN_DELTA_PX));
        assert!(rect_moved_enough(base, [100, 100, 900, 692], SCENE_MIN_DELTA_PX));
        assert!(rect_moved_enough(base, [0, 0, 2560, 1600], SCENE_MIN_DELTA_PX));
    }
}