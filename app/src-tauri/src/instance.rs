//! One copy of VOV at a time.
//!
//! Two copies would mean two families of taskbar chips, two tray icon sets and
//! two timers fighting over the same HID handles: the second copy always looks
//! broken (icons that do not answer, a band that does not move). A named mutex is
//! the cheapest correct guard, and the handle is deliberately kept for the whole
//! process lifetime so the name stays held.

#![cfg(windows)]

use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{SetLastError, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

static HELD: OnceLock<isize> = OnceLock::new();

/// `ERROR_ALREADY_EXISTS`: someone else created the name first.
const ERROR_ALREADY_EXISTS: i32 = 183;

/// True when another VOV already holds the name. Never panics; a mutex that
/// cannot be created is reported as "not running" so the app still starts.
pub fn already_running() -> bool {
    let name: Vec<u16> = "Local\\VoidOfVoltage-single-instance\0"
        .encode_utf16()
        .collect();
    // GetLastError is only meaningful when the call itself failed with
    // ERROR_ALREADY_EXISTS; without clearing it first, a stale 183 from any
    // earlier Win32 call reads as "another VOV is running" and this copy exits
    // before it registers its tray icon.
    unsafe { SetLastError(0) };
    let handle: HANDLE = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    if handle as isize == 0 {
        return false;
    }
    let last = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let _ = HELD.set(handle as isize);
    last == ERROR_ALREADY_EXISTS
}
