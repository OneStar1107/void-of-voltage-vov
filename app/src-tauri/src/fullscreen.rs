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
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    GWL_EXSTYLE, GWL_STYLE,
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

/// Either signal is enough, exactly like Chromium's `IsFullScreenMode()`.
pub(crate) fn hides_the_band(shell_says_fullscreen: bool, window_is_fullscreen: bool) -> bool {
    shell_says_fullscreen || window_is_fullscreen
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

fn probe() -> bool {
    let shell = shell_state();
    let shell_fullscreen = shell.map(shell_state_is_fullscreen).unwrap_or(false);
    hides_the_band(shell_fullscreen, foreground_fullscreen())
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

fn foreground_fullscreen() -> bool {
    let wnd = unsafe { GetForegroundWindow() };
    if wnd.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(wnd, &mut pid) };
    if pid == std::process::id() {
        return false;
    }
    if is_shell_class(&class_of(wnd)) {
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
    let style = unsafe { GetWindowLongW(wnd, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongW(wnd, GWL_EXSTYLE) } as u32;
    window_is_fullscreen(
        (rect.left, rect.top, rect.right, rect.bottom),
        (
            info.rcMonitor.left,
            info.rcMonitor.top,
            info.rcMonitor.right,
            info.rcMonitor.bottom,
        ),
        style,
        ex_style,
    )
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
        assert!(hides_the_band(true, false));
        assert!(hides_the_band(false, true));
        assert!(hides_the_band(true, true));
        assert!(!hides_the_band(false, false));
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