//! "开机自启": the only place VOV touches the registry outside its own state
//! file. HKCU\...\Run holds one value pointing at this executable.
//!
//! Debug builds never reconcile on their own: a developer running
//! target\debug\vov.exe must not end up in the Run key, and the dev binary would
//! be gone after the next rebuild. The user can still flip it from the menu or
//! the settings page, which is how this path gets tested.

use std::path::Path;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Void Of Voltage";

fn run_key(access: u32) -> std::io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, access)
}

/// Is there a Run value, and does it point at a real file? A stale value from a
/// moved install must read as "off" so the menu never claims something it does
/// not have.
pub fn read() -> bool {
    let Ok(key) = run_key(KEY_READ) else {
        return false;
    };
    let Ok(raw) = key.get_value::<String, _>(VALUE_NAME) else {
        return false;
    };
    // The value is '"<exe>" --autostart'; take the quoted program, not the switch.
    let trimmed = raw.trim();
    let path = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        trimmed.split_whitespace().next().unwrap_or("")
    };
    if path.is_empty() {
        return false;
    }
    Path::new(path).exists()
}

/// Write or remove the Run value. Returns the state that is actually in place.
pub fn apply(on: bool) -> Result<bool, String> {
    let key = run_key(KEY_READ | KEY_WRITE)
        .map_err(|error| format!("E_AUTOSTART: cannot open the Run key: {error}"))?;
    if on {
        let exe = std::env::current_exe()
            .map_err(|error| format!("E_AUTOSTART: no executable path: {error}"))?;
        // --autostart lets the app tell a Windows launch from a double click: a
        // boot launch must never pop a window.
        let value = format!("\"{}\" --autostart", exe.display());
        key.set_value(VALUE_NAME, &value)
            .map_err(|error| format!("E_AUTOSTART: cannot write the Run value: {error}"))?;
    } else if key.get_value::<String, _>(VALUE_NAME).is_ok() {
        key.delete_value(VALUE_NAME)
            .map_err(|error| format!("E_AUTOSTART: cannot remove the Run value: {error}"))?;
    }
    Ok(read())
}

/// Called once at startup. Release builds make the persisted preference true;
/// debug builds only report, so a dev run never edits the Run key.
pub fn reconcile(pref: bool) -> bool {
    if cfg!(debug_assertions) {
        return read();
    }
    match apply(pref) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("{error}");
            read()
        }
    }
}
