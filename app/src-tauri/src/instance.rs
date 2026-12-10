//! One copy of VOV at a time.
//!
//! Two copies would mean two families of taskbar chips, two tray icon sets and
//! two timers fighting over the same HID handles: the second copy always looks
//! broken (icons that do not answer, a band that does not move). A named mutex is
//! the cheapest correct guard, and the handle is deliberately kept for the whole
//! process lifetime so the name stays held.

#![cfg(windows)]

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, SetLastError, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

static HELD: OnceLock<isize> = OnceLock::new();

/// `ERROR_ALREADY_EXISTS`: someone else created the name first.
const ERROR_ALREADY_EXISTS: i32 = 183;

fn mutex_name() -> Vec<u16> {
    "Local\\VoidOfVoltage-single-instance\0"
        .encode_utf16()
        .collect()
}

/// Tries to take the single-instance name once.
///
/// A fresh handle is kept for the process lifetime only when this call created
/// the name. When another copy owns it the handle is closed again: keeping it
/// open would keep the name alive, and a restarted copy could then never take
/// over (the old process exits, the leaked handle does not).
fn try_take() -> Result<isize, isize> {
    let name = mutex_name();
    unsafe { SetLastError(0) };
    let handle: HANDLE = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    if handle as isize == 0 {
        // No mutex at all (out of handles / no window station): start anyway,
        // the guard is a comfort, not a requirement.
        return Ok(0);
    }
    let last = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    if last == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) };
        return Err(handle as isize);
    }
    Ok(handle as isize)
}

/// True when another VOV already holds the name. Never panics; a mutex that
/// cannot be created is reported as "not running" so the app still starts.
pub fn already_running() -> bool {
    match try_take() {
        Ok(handle) => {
            if handle != 0 {
                let _ = HELD.set(handle);
            }
            false
        }
        Err(_) => true,
    }
}

/// Waits for the previous copy to release the name, then takes it.
///
/// A restart (the taskbar side switch, or leaving the elevated context) starts
/// the replacement while the old process is still tearing down. Without this
/// wait the replacement sees the name taken and exits, leaving no VOV at all -
/// which is exactly what a restart used to look like from the outside: the app
/// simply disappeared. The timeout keeps a genuinely running copy from being
/// waited on forever.
pub fn wait_until_available(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        match try_take() {
            Ok(handle) => {
                if handle != 0 {
                    let _ = HELD.set(handle);
                }
                return true;
            }
            Err(_) => {
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}
