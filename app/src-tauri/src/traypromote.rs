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

/// Delete every NotifyIconSettings entry that belongs to VOV but is not the
/// live application icon.
///
/// Two kinds of leftovers show up on Windows' "other system tray icons" page as
/// another identical "Void Of Voltage" row: a device notifier from a build that
/// still registered one per device (uID 0x5100..=0x51FF), and an entry written
/// by a build that ran from a different path (target\\debug, an old checkout).
/// The owner cannot tell which row is the real application, so this pass keeps
/// exactly one: the running executable's non-device notifier. Nothing of another
/// program is touched.
///
/// Returns how many entries were removed.
pub fn prune_legacy_entries() -> usize {
    let Some(exe) = current_exe() else { return 0 };
    let exe_name = exe.rsplit('\\').next().unwrap_or(exe.as_str()).to_string();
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
        // Prototype leftovers: earlier demo runs registered notifiers from
        // powershell.exe with a "VOV demo <n>" tooltip. They are VOV's own
        // debris, not another program's icon, so they are removed by tooltip.
        if let Ok(tip) = sub.get_value::<String, _>("InitialTooltip") {
            if tip.to_ascii_lowercase().starts_with("vov demo") {
                stale.push(name);
                continue;
            }
        }
        let Ok(stored) = sub.get_value::<String, _>(V_EXE) else {
            continue;
        };
        let resolved = expand_path(&stored);
        let file = resolved.rsplit('\\').next().unwrap_or(resolved.as_str());
        if !file.eq_ignore_ascii_case(&exe_name) {
            // Another program, or a differently named build: not ours to touch.
            continue;
        }
        if resolved != exe {
            // Another installation, or a build that no longer exists. Only the
            // second kind is debris: deleting the settings of a live install
            // (the user's D:\Void Of Voltage\vov.exe) drops its icon out of the
            // taskbar. So the file must really be gone to count as historic.
            if std::path::Path::new(&resolved).exists() {
                continue;
            }
            stale.push(name);
            continue;
        }
        match sub.get_value::<u32, _>(V_UID) {
            Ok(uid) if (DEVICE_UID_MIN..=DEVICE_UID_MAX).contains(&uid) => stale.push(name),
            // 0x50FE is the hidden fallback notifier the balloon path used to
            // register when no device icon existed; it is not the app icon.
            Ok(uid) if (0x50F0..=0x50FF).contains(&uid) => stale.push(name),
            _ => {}
        }
    }
    let mut removed = 0usize;
    for name in &stale {
        match settings.delete_subkey(name) {
            Ok(()) => removed += 1,
            Err(err) => eprintln!("traypromote: cannot drop {name}: {err}"),
        }
    }
    if removed > 0 {
        eprintln!("traypromote: removed {removed} historical/per-device tray key(s)");
    }
    removed
}

/// Resolve the KNOWNFOLDERID placeholder Windows may write into ExecutablePath.
fn expand_path(stored: &str) -> String {
    let stored = normalize(stored);
    let Some(rest) = stored.strip_prefix('{') else {
        return stored;
    };
    let Some(close) = rest.find('}') else {
        return stored;
    };
    let guid = &rest[..close];
    let tail = &rest[close + 1..];
    match known_folder(guid) {
        Some(root) => normalize(&format!("{root}{tail}")),
        None => stored,
    }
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
