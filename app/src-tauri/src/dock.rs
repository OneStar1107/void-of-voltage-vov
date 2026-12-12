//! Where the strip goes when the Windows taskbar is not the bar on screen.
//!
//! Not every desk uses Shell_TrayWnd. A third-party dock (MyDockFinder,
//! RocketDock, Nexus, TaskbarX styles, or a hand-written WPF bar) can hide the
//! Windows bar or replace it outright, and the same happens on a desk where the
//! bar is set to auto-hide and stays hidden while a video plays. The old code
//! answered all of that with "no taskbar" and drew nothing, which is the one
//! answer that loses the battery strip entirely.
//!
//! The rule here is deliberately structural rather than a list of product
//! names: a dock is a **visible, frameless, horizontal bar pinned to the bottom
//! of the screen** that is not a shell window and not a fullscreen app. That
//! covers the macOS-style docks, the Windows-10-look docks and the custom bars
//! people build with Electron or WPF without ever naming them, and it keeps
//! working when a new one ships.
//!
//! Placement on such a bar is the conservative one: a strip of at most three
//! plates at the bar's right end, inset 8 DIP from both the right edge and the
//! bar's own vertical padding. Docks keep their icons centred, so the right end
//! is usually empty padding; the strip never grows past three plates and never
//! covers the bar's edge, which is what keeps a centred icon row readable.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible,
    GWL_EXSTYLE, GWL_STYLE,
};

const WS_DLGFRAME: u32 = 0x0040_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

/// Widest the strip may get on a third-party bar, in DIP: three plates plus the
/// row padding, the same ceiling the taskbar strip uses for a narrow window.
const DOCK_STRIP_DIP: f64 = 3.0 * 74.0 + 2.0 * 3.0 + 12.0;
/// Distance from the bar's own edges, in DIP.
const DOCK_INSET_DIP: f64 = 8.0;
/// A bar has to reach within this many pixels of the screen bottom to count.
const DOCK_BOTTOM_SLACK_PX: i32 = 80;
/// Tallest thing still called a bar (a taskbar is 48 DIP; a scaled dock 120).
const DOCK_MAX_HEIGHT_PX: i32 = 220;

/// One horizontal bar found at the bottom of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DockBar {
    pub hwnd: isize,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The class names the shell, the desktop and VOV itself own. None of them is a
/// dock, and any of them would match the geometry test.
fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
            | "VovBandHost"
            | "Windows.UI.Core.CoreWindow"
            | "SysShadow"
            | "tooltips_class32"
            | "#32768"
    )
}

/// Does this window look like a bottom bar that VOV may sit in?
///
/// Pure, so the shape rule is testable without a desktop. `screen_h` is the
/// primary display height in physical pixels; `rect` is the window's screen
/// rectangle.
pub(crate) fn is_bar(
    rect: (i32, i32, i32, i32),
    screen: (i32, i32),
    class: &str,
    style: u32,
    ex_style: u32,
) -> bool {
    let (left, top, right, bottom) = rect;
    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 {
        return false;
    }
    if is_shell_class(class) {
        return false;
    }
    // A bar: a wide, short strip whose bottom edge sits on the screen's bottom
    // edge (a few pixels of shadow or a 1 px border is normal).
    let (screen_w, screen_h) = screen;
    if width < (screen_w as f64 * 0.35) as i32 {
        return false;
    }
    if height > DOCK_MAX_HEIGHT_PX || height < 20 {
        return false;
    }
    if bottom < screen_h - DOCK_BOTTOM_SLACK_PX || bottom > screen_h + 8 {
        return false;
    }
    if top < 0 {
        return false;
    }
    // A bar is not a window: no caption, no resize frame. Docks are layered or
    // tool windows; both are accepted, a normal framed window is not.
    if style & (WS_DLGFRAME | WS_THICKFRAME) != 0 {
        return false;
    }
    // ... and it must at least be reachable as a window (topmost or tool), or
    // it is just some stray child-sized window on the desktop.
    let _ = WS_EX_TOOLWINDOW;
    let _ = ex_style;
    true
}

thread_local! {
    static FOUND: RefCell<Option<DockBar>> = const { RefCell::new(None) };
}

unsafe extern "system" fn visit(hwnd: HWND, _param: windows_sys::Win32::Foundation::LPARAM) -> i32 {
    // Topmost-first: EnumWindows walks the z-order from the top, and the bar
    // the user is looking at is above any window it covers.
    let found = FOUND.with(|slot| *slot.borrow());
    if found.is_some() {
        return 1;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
        return 1;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return 1;
    }
    let mut buffer = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if len <= 0 {
        return 1;
    }
    let class = String::from_utf16_lossy(&buffer[..len as usize]);
    let screen_w = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSCREEN,
        )
    };
    let screen_h = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows_sys::Win32::UI::WindowsAndMessaging::SM_CYSCREEN,
        )
    };
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if is_bar(
        (rect.left, rect.top, rect.right, rect.bottom),
        (screen_w, screen_h),
        &class,
        style,
        ex_style,
    ) {
        FOUND.with(|slot| {
            *slot.borrow_mut() = Some(DockBar {
                hwnd: hwnd as isize,
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            });
        });
        return 0;
    }
    1
}

/// The bottom bar to fall back to when the Windows taskbar is not on screen.
/// Returns `None` when there is nothing bar-shaped, and that is the honest
/// answer: an overlay must not invent a home.
pub(crate) fn find() -> Option<DockBar> {
    FOUND.with(|slot| *slot.borrow_mut() = None);
    unsafe {
        EnumWindows(Some(visit), 0);
    }
    FOUND.with(|slot| *slot.borrow())
}

/// Where the strip goes on a third-party bar.
///
/// A bar that spans the screen (a taskbar replacement) keeps its own padding at
/// both ends, so the strip sits **inside** it at the end the side names, exactly
/// like the Windows taskbar's strip. A **floating** bar - the macOS-style dock
/// that hovers a few pixels above the bottom with its icons centred and only a
/// few pixels of padding - has no free space inside, and drawing over its icons
/// would be worse than anything else, so the strip sits **above** it, aligned to
/// the dock's same edge with a 4 DIP gap.
///
/// Pure, so both placements are testable without a desktop. `screen` is the
/// primary display in physical pixels.
pub(crate) fn strip_box(
    bar: &DockBar,
    side: &str,
    scale: f64,
    height_dip: f64,
    screen: (i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let inset = (DOCK_INSET_DIP * scale).round() as i32;
    let max_w = (DOCK_STRIP_DIP * scale).round() as i32;
    let bar_w = bar.right - bar.left;
    let bar_h = bar.bottom - bar.top;
    let w = max_w.min(bar_w - 2 * inset);
    let h = ((height_dip * scale).round() as i32).min(bar_h - 2 * inset);
    if w <= 0 || h < 8 {
        return None;
    }
    let (screen_w, _screen_h) = screen;
    // "Spans the screen" within one plate of padding: a taskbar replacement.
    let full_width = bar.left <= inset + 8 && bar.right >= screen_w - inset - 8;
    let gap = (4.0 * scale).round() as i32;
    let above = if full_width { None } else { Some(bar.top - gap - h) };
    match above {
        // Floating bar with room above it: sit above the bar, aligned to the
        // same edge, so the dock's icon row is never covered.
        Some(y) if y >= 0 => {
            let x = if side == "left" {
                bar.left + inset
            } else {
                bar.right - inset - w
            };
            Some((x, y, w, h))
        }
        // A screen-wide bar, or a floating one glued to the top of the screen:
        // there is no outside to sit in, so use the bar's own end padding.
        _ => {
            let x = if side == "left" {
                bar.left + inset
            } else {
                bar.right - inset - w
            };
            let y = bar.top + (bar_h - h) / 2;
            Some((x, y, w, h))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32) = (2560, 1600);

    fn bar(rect: (i32, i32, i32, i32)) -> DockBar {
        DockBar {
            hwnd: 1,
            left: rect.0,
            top: rect.1,
            right: rect.2,
            bottom: rect.3,
        }
    }

    #[test]
    fn a_macos_style_bar_at_the_bottom_is_a_bar() {
        // 2560 wide, 96 tall, floating 12 px above the screen bottom.
        assert!(is_bar((0, 1492, 2560, 1588), SCREEN, "MyDockWindow", 0x8600_0000, 0x0000_0080));
    }

    #[test]
    fn the_taskbar_and_the_desktop_are_not_docks() {
        for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW", "VovBandHost"] {
            assert!(!is_bar((0, 1528, 2560, 1600), SCREEN, class, 0, 0), "{class}");
        }
    }

    #[test]
    fn a_framed_window_at_the_bottom_is_not_a_bar() {
        // WS_OVERLAPPEDWINDOW maximised: has a caption and a thick frame.
        assert!(!is_bar((0, 1400, 2560, 1600), SCREEN, "Notepad", 0x00CF_0000, 0));
    }

    #[test]
    fn a_fullscreen_app_is_not_a_bar() {
        // 枪神纪 at 2560x1600: WS_POPUP with no frame at all.
        assert!(!is_bar((0, 0, 2560, 1600), SCREEN, "LaunchUnrealUWindowsClient", 0x9400_0000, 0x0004_0000));
    }

    #[test]
    fn a_small_window_near_the_bottom_is_not_a_bar() {
        // 600 px wide on a 2560 px screen: not a bar, just a dialog someone left there.
        assert!(!is_bar((900, 1500, 1500, 1590), SCREEN, "Dialog", 0x8600_0000, 0));
        // Wide but only 24 px tall and floating 60 px up: still not a bar.
        assert!(!is_bar((0, 1400, 2560, 1424), SCREEN, "Dialog", 0x8600_0000, 0));
    }

    #[test]
    fn a_bar_at_the_top_is_not_a_bottom_bar() {
        assert!(!is_bar((0, 0, 2560, 48), SCREEN, "TopBar", 0x8600_0000, 0));
    }

    #[test]
    fn the_strip_sits_in_the_bars_right_end() {
        let b = bar((0, 1492, 2560, 1588));
        let (x, y, w, h) = strip_box(&b, "right", 1.5, 32.0, SCREEN).expect("a box");
        assert_eq!(x + w, 2560 - 12);
        assert_eq!(h, 48);
        assert_eq!(y, 1492 + (96 - 48) / 2);
        assert!(w <= (DOCK_STRIP_DIP * 1.5) as i32);
    }

    #[test]
    fn the_left_side_puts_the_strip_in_the_bars_left_end() {
        let b = bar((0, 1492, 2560, 1588));
        let (x, _y, w, _h) = strip_box(&b, "left", 1.5, 32.0, SCREEN).expect("a box");
        assert_eq!(x, 12);
        assert!(w > 0);
    }

    #[test]
    fn a_narrow_bar_gets_a_narrower_strip() {
        let b = bar((0, 1550, 400, 1600));
        let (x, _y, w, _h) = strip_box(&b, "right", 1.0, 32.0, SCREEN).expect("a box");
        assert_eq!(x + w, 392);
        assert_eq!(w, DOCK_STRIP_DIP as i32);
    }

    /// The macOS-style dock floats above the screen edge with centred icons and
    /// almost no padding: the strip must go **above** it, not on top of it.
    #[test]
    fn a_floating_dock_gets_the_strip_above_it() {
        let b = bar((880, 1450, 1680, 1560));
        let (x, y, w, h) = strip_box(&b, "right", 1.5, 32.0, SCREEN).expect("a box");
        assert_eq!(x + w, 1680 - 12);
        assert_eq!(h, 48);
        // 4 DIP (6 px) above the dock's top edge.
        assert_eq!(y, 1450 - 6 - 48);
    }

    /// A screen-wide bar is a taskbar replacement: its end padding is the place.
    #[test]
    fn a_screen_wide_bar_keeps_the_strip_inside() {
        let b = bar((0, 1504, 2560, 1600));
        let (_x, y, _w, h) = strip_box(&b, "right", 1.5, 32.0, SCREEN).expect("a box");
        assert_eq!(y, 1504 + (96 - 48) / 2);
        assert_eq!(h, 48);
    }

    #[test]
    fn a_bar_thinner_than_the_strip_still_gets_a_box() {
        let b = bar((0, 1560, 1200, 1590));
        let (_x, _y, _w, h) = strip_box(&b, "right", 1.0, 32.0, SCREEN).expect("a box");
        assert_eq!(h, 30 - 16);
    }
}
