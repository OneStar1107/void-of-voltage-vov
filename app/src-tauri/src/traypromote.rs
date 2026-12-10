//! Keep the app's own tray icon on the Windows 11 taskbar and push the
//! per-device icons into the hidden-icons overflow.
//!
//! Windows 11 stores taskbar placement per notifier under
//! HKCU\Control Panel\NotifyIconSettings: one subkey per notifier whose name is
//! an opaque hash, plus the values ExecutablePath (REG_SZ), UID (REG_DWORD,
//! absent for GUID-identified notifiers), InitialTooltip, IconSnapshot,
//! Publisher, IconGuid and IsPromoted (REG_DWORD).
//!
//! IsPromoted semantics, measured on this machine (Windows 11, 134 subkeys):
//! IsPromoted = 1 keeps the icon visible on the taskbar, IsPromoted = 0 or a
//! missing value collapses it under the caret. Flipping the value on a live
//! icon moves it immediately: Explorer re-reads the setting without a restart
//! and without deleting and re-adding the Shell_NotifyIcon entry.
//!
//! Only the process-owned notifiers are touched. Entries of other executables
//! (and of other builds of this one) are left exactly as they were.

#![cfg(windows)]

use std::path::PathBuf;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const SETTINGS_KEY: &str = "Control Panel\\NotifyIconSettings";
const V_EXE: &str = "ExecutablePath";
const V_UID: &str = "UID";
const V_PROMOTED: &str = "IsPromoted";

/// Device icons take uIDs from 0x5100 upwards; anything else this executable
/// registered is the app's own icon.
const DEVICE_UID_MIN: u32 = 0x5100;
const DEVICE_UID_MAX: u32 = 0x51FF;

/// Marker of the one-time device-icon demotion. Its presence means the user (or
/// an earlier run) already owns that placement, so this build stops touching it.
const HIDDEN_MARKER: &str = "tray-device-hidden-v1";

/// Keep the app's own icon visible on the taskbar.
///
/// Device icons are deliberately not touched here: they are handled once, by
/// [hide_device_icons_once], after which their placement belongs to the user.
///
/// Safe to call with the icons already registered: the change is picked up
/// live. Nothing here panics; a missing key, a locked key or an unreadable
/// entry is reported on stderr and skipped.
pub fn promote_app_icon() {
    let exe = match current_exe() {
        Some(exe) => exe,
        None => return,
    };

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let settings = match hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ) {
        Ok(key) => key,
        Err(err) => {
            eprintln!("traypromote: cannot open HKCU\\{SETTINGS_KEY}: {err}");
            return;
        }
    };

    let mut ours: Vec<(String, u32)> = Vec::new();
    for entry in settings.enum_keys() {
        let name = match entry {
            Ok(name) => name,
            Err(err) => {
                eprintln!("traypromote: cannot enumerate a subkey name: {err}");
                continue;
            }
        };
        let sub = match settings.open_subkey_with_flags(&name, KEY_READ | KEY_WRITE) {
            Ok(key) => key,
            Err(err) => {
                eprintln!("traypromote: cannot open subkey {name}: {err}");
                continue;
            }
        };
        let stored: String = match sub.get_value(V_EXE) {
            Ok(value) => value,
            Err(err) => {
                eprintln!("traypromote: subkey {name} has no usable {V_EXE}: {err}");
                continue;
            }
        };
        if !stored_path_matches(&stored, &exe) {
            continue;
        }
        // GUID-identified notifiers carry no UID and cannot be positioned by
        // this function, so they are skipped rather than guessed at.
        let stored_uid: u32 = match sub.get_value(V_UID) {
            Ok(value) => value,
            Err(_) => continue,
        };
        ours.push((name, stored_uid));
    }

    if ours.is_empty() {
        eprintln!("traypromote: no NotifyIconSettings entry for {exe} yet");
        return;
    }
    let apps: Vec<u32> = ours
        .iter()
        .map(|(_, stored_uid)| *stored_uid)
        .filter(|stored_uid| !(DEVICE_UID_MIN..=DEVICE_UID_MAX).contains(stored_uid))
        .collect();
    if apps.is_empty() {
        // No app icon registered yet: demoting everything would leave the
        // process with nothing on the taskbar, so this is a no-op.
        eprintln!("traypromote: no application notifier yet; leaving placement untouched");
        return;
    }

    let mut written = 0usize;
    for (name, stored_uid) in &ours {
        // Device icons are left exactly as the user set them in Windows.
        if !apps.contains(stored_uid) {
            continue;
        }
        let want: u32 = 1;
        let sub = match settings.open_subkey_with_flags(name, KEY_READ | KEY_WRITE) {
            Ok(key) => key,
            Err(err) => {
                eprintln!("traypromote: cannot reopen subkey {name}: {err}");
                continue;
            }
        };
        let current: u32 = sub.get_value(V_PROMOTED).unwrap_or(0);
        if current == want {
            continue;
        }
        if let Err(err) = sub.set_value(V_PROMOTED, &want) {
            eprintln!("traypromote: cannot set {V_PROMOTED} on subkey {name}: {err}");
            continue;
        }
        written += 1;
    }

    if written > 0 {
        eprintln!(
            "traypromote: {} application icon(s) promoted; {} device icon(s) left alone",
            apps.len(),
            ours.len().saturating_sub(apps.len())
        );
    }
}

/// Send the per-device icons to the overflow area, exactly once.
///
/// VOV registers one notifier per device itself, so on the first run of this
/// build they would all land on the taskbar. The app only wants its own icon
/// there, so this pass writes IsPromoted = 0 for uIDs 0x5100..=0x51FF of this
/// executable and then writes a marker. Once the marker exists the setting
/// belongs to the user: an icon switched on in Settings > Personalization >
/// Taskbar > Other system tray icons stays on, because nothing here runs again.
///
/// The app icon's promoted = 1 logic is not touched, and no entry of another
/// executable is opened. Called after [promote_app_icon], from the same delayed
/// tray thread, so the device notifiers already exist.
///
/// Errors are reported on stderr and never panic. When no device icon is
/// registered yet the marker is left unwritten, so a later launch still gets the
/// one-time demotion instead of silently skipping it.
pub fn hide_device_icons_once() {
    let marker = match marker_path() {
        Some(path) => path,
        None => {
            eprintln!("traypromote: LOCALAPPDATA is missing; device icons left as they are");
            return;
        }
    };
    if marker.exists() {
        return;
    }
    let Some(exe) = current_exe() else {
        return;
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let settings = match hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ) {
        Ok(key) => key,
        Err(err) => {
            eprintln!("traypromote: cannot open HKCU\\{SETTINGS_KEY}: {err}");
            return;
        }
    };

    let mut device_icons = 0usize;
    let mut written = 0usize;
    for entry in settings.enum_keys() {
        let name = match entry {
            Ok(name) => name,
            Err(err) => {
                eprintln!("traypromote: cannot enumerate a subkey name: {err}");
                continue;
            }
        };
        let sub = match settings.open_subkey_with_flags(&name, KEY_READ | KEY_WRITE) {
            Ok(key) => key,
            Err(err) => {
                eprintln!("traypromote: cannot open subkey {name}: {err}");
                continue;
            }
        };
        let stored: String = match sub.get_value(V_EXE) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !stored_path_matches(&stored, &exe) {
            continue;
        }
        let stored_uid: u32 = match sub.get_value(V_UID) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !(DEVICE_UID_MIN..=DEVICE_UID_MAX).contains(&stored_uid) {
            continue;
        }
        device_icons += 1;
        let current: u32 = sub.get_value(V_PROMOTED).unwrap_or(0);
        if current == 0 {
            continue;
        }
        if let Err(err) = sub.set_value(V_PROMOTED, &0u32) {
            eprintln!("traypromote: cannot clear {V_PROMOTED} on subkey {name}: {err}");
            continue;
        }
        written += 1;
    }

    if device_icons == 0 {
        eprintln!("traypromote: no device icon registered yet; retrying on a later launch");
        return;
    }
    if let Some(parent) = marker.parent() {
        if let Err(err) = std::fs::create_dir_all(parent) {
            eprintln!("traypromote: cannot create {}: {err}", parent.display());
            return;
        }
    }
    match std::fs::write(&marker, b"1") {
        Ok(()) => eprintln!(
            "traypromote: {written} of {device_icons} device icon(s) moved to the overflow area (one-time)"
        ),
        Err(err) => eprintln!(
            "traypromote: cannot write the marker {}: {err}",
            marker.display()
        ),
    }
}

/// Delete the NotifyIconSettings entries that belong to this executable's
/// device icons but to no device that still exists.
///
/// Windows keeps one subkey per (executable, UID) for every notifier it has ever
/// shown, even after NIM_DELETE. Because 0.6.0 derived the UID from the device's
/// position in the list, a reorder left the old keys behind: the Windows
/// "other system tray icons" page then lists several "Void Of Voltage" rows for
/// the same mouse. Only keys that (a) point at this executable, (b) sit in the
/// device UID range and (c) are not in `live` are removed, so the app icon and
/// every other program's settings are untouched.
///
/// Returns how many entries were removed.
pub fn prune_stale_device_icons(live: &[u32]) -> usize {
    let Some(exe) = current_exe() else { return 0 };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(settings) = hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ | KEY_WRITE) else {
        return 0;
    };
    let mut stale: Vec<String> = Vec::new();
    for entry in settings.enum_keys() {
        let Ok(name) = entry else { continue };
        let Ok(sub) = settings.open_subkey_with_flags(&name, KEY_READ) else {
            continue;
        };
        let Ok(stored) = sub.get_value::<String, _>(V_EXE) else {
            continue;
        };
        if !stored_path_matches(&stored, &exe) {
            continue;
        }
        let Ok(uid) = sub.get_value::<u32, _>(V_UID) else {
            continue;
        };
        if !(DEVICE_UID_MIN..=DEVICE_UID_MAX).contains(&uid) {
            continue;
        }
        if live.contains(&uid) {
            continue;
        }
        stale.push(name);
    }
    let mut removed = 0usize;
    for name in &stale {
        match settings.delete_subkey(name) {
            Ok(()) => removed += 1,
            Err(err) => eprintln!("traypromote: cannot drop stale {name}: {err}"),
        }
    }
    if removed > 0 {
        eprintln!("traypromote: removed {removed} stale device icon setting(s)");
    }
    removed
}

/// %LOCALAPPDATA%\VOV\tray-device-hidden-v1
fn marker_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("VOV").join(HIDDEN_MARKER))
}

/// The running executable, normalized for path comparison.
fn current_exe() -> Option<String> {
    match std::env::current_exe() {
        Ok(path) => Some(normalize(&path.to_string_lossy())),
        Err(err) => {
            eprintln!("traypromote: cannot resolve the executable path: {err}");
            None
        }
    }
}

/// True when the stored executable path denotes the running executable.
///
/// Windows writes well-known roots as a KNOWNFOLDERID placeholder, for example
/// {6D809377-6AF0-444B-8957-A3773F02200E}\Vendor\App\app.exe for a Program
/// Files install, so placeholders are expanded before comparing. An unknown
/// placeholder falls back to a strict path-tail comparison.
fn stored_path_matches(stored: &str, normalized_exe: &str) -> bool {
    let stored = normalize(stored);
    if stored == normalized_exe {
        return true;
    }
    let Some(rest) = stored.strip_prefix('{') else {
        return false;
    };
    let Some(close) = rest.find('}') else {
        return false;
    };
    let guid = &rest[..close];
    let tail = &rest[close + 1..];
    if !tail.starts_with('\\') || tail.len() <= 1 {
        return false;
    }
    match known_folder(guid) {
        Some(root) => normalize(&format!("{root}{tail}")) == normalized_exe,
        None => {
            normalized_exe.ends_with(tail) && tail.len() < normalized_exe.len()
        }
    }
}

/// Expand the KNOWNFOLDERID placeholders seen in NotifyIconSettings.
fn known_folder(guid: &str) -> Option<String> {
    let var = |name: &str| std::env::var_os(name).map(|value| value.to_string_lossy().into_owned());
    match guid.to_ascii_uppercase().as_str() {
        // FOLDERID_ProgramFilesX64
        "6D809377-6AF0-444B-8957-A3773F02200E" => var("ProgramFiles"),
        // FOLDERID_ProgramFilesX86
        "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E" => var("ProgramFiles(x86)"),
        // FOLDERID_Windows
        "F38BF404-1D43-42F2-9305-67DE0B28FC23" => var("SystemRoot"),
        // FOLDERID_System
        "1AC14E77-02E7-4E5D-B744-2EB1AE5198B7" => {
            var("SystemRoot").map(|root| format!("{root}\\System32"))
        }
        _ => None,
    }
}

/// Lowercase and unify separators so path comparisons ignore case and slashes.
fn normalize(path: &str) -> String {
    path.trim()
        .trim_end_matches(['\0', ' '])
        .replace('/', "\\")
        .to_ascii_lowercase()
}
