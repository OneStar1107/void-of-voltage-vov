//! The application tray icon.
//!
//! VOV owns one GUID-identified native notifier on the tray host thread
//! (traydev.rs). It is the only VOV row in Windows' "Other system tray icons"
//! list; per-device notifiers are deliberately not registered any more.
//! Left click toggles the panel, right click opens the VOV-rendered menu.

use tauri::AppHandle;
use vov_core::Snapshot;

pub fn setup(app: &AppHandle, _snapshot: &Snapshot) -> tauri::Result<()> {
    crate::traydev::start(app);
    Ok(())
}

/// Repaint the application icon after the taskbar theme changed. The GUID
/// identity stays the same, so Windows updates it in place.
pub fn refresh(app: &AppHandle, _snapshot: &Snapshot) {
    let _ = app;
    crate::traydev::refresh_app_icon();
}
