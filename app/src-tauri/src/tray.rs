//! The application tray icon: left click toggles the panel, right click opens the
//! VOV-rendered menu that `menu.rs` owns.
//!
//! The menu used to be a native Windows menu, which meant no skin could ever
//! touch it. It is now a real window (see `menu.rs`) that reads its check marks
//! from real state every time it opens, so nothing here has to be rebuilt when
//! the state moves - only the icon itself is repainted.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;
use vov_core::Snapshot;

pub const TRAY_ID: &str = "vov-tray";

static FILTER_PINNED: AtomicBool = AtomicBool::new(false);

pub fn filter_pinned() -> bool {
    FILTER_PINNED.load(Ordering::SeqCst)
}

pub fn setup(app: &AppHandle, _snapshot: &Snapshot) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon_for())
        // The native menu is gone on purpose: two menus (Windows' own and ours)
        // must never be able to pop up from the same gesture.
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = event
            else {
                return;
            };
            match button {
                MouseButton::Left => crate::panel::toggle(tray.app_handle()),
                MouseButton::Right => crate::menu::popup(tray.app_handle()),
                _ => {}
            }
        })
        // A named tooltip is what makes the icon findable in the overflow list
        // and in Windows' "other system tray icons" page: without one the row
        // is blank and the owner cannot tell it is VOV.
        .tooltip("Void Of Voltage · 外设电量")
        .build(app)?;
    Ok(())
}

/// Repaint the icon after a state change.
///
/// The menu is no longer rebuilt here: it is a page that reads the real state
/// (`menu::vov_menu_state`) each time it opens, so a snapshot that moved while it
/// was closed is picked up on the next right click instead of being pushed into a
/// native menu that no longer exists.
pub fn refresh(app: &AppHandle, _snapshot: &Snapshot) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let _ = tray.set_icon(Some(icon_for()));
}

/// The tray icon is the VOV mark at 24 px, the size Windows asks for on a
/// 150% taskbar; the ink follows the taskbar theme.
fn icon_for() -> Image<'static> {
    Image::new_owned(crate::app_logo::rgba(crate::traydev::taskbar_is_light()), 24, 24)
}
