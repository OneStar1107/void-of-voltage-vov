//! Keep VOV's one application tray icon on the Windows 11 taskbar.
//!
//! Windows stores taskbar placement per notifier under
//! HKCU\Control Panel\NotifyIconSettings. VOV registers a single notifier with
//! a fixed GUID (traydev::APP_TRAY_GUID_STRING); its row carries ExecutablePath,
//! IconGuid and IsPromoted. This module removes stale rows left by old builds
//! or per-device icons, then sets IsPromoted = 1 on the one live GUID row.
//! Only rows belonging to a vov.exe copy are touched.

#![cfg(windows)]

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const SETTINGS_KEY: &str = "Control Panel\\NotifyIconSettings";
const V_EXE: &str = "ExecutablePath";
const V_UID: &str = "UID";
const V_GUID: &str = "IconGuid";
const V_PROMOTED: &str = "IsPromoted";

const DEVICE_UID_MIN: u32 = 0x5100;
const DEVICE_UID_MAX: u32 = 0x51FF;

fn guid_key(value: &str) -> String {
    value.trim().trim_matches(['{', '}']).to_ascii_uppercase()
}

fn is_our_guid(guid: Option<&str>) -> bool {
    guid.map(guid_key) == Some(guid_key(crate::traydev::APP_TRAY_GUID_STRING))
}

/// Keep the single VOV application icon visible on the taskbar.
pub fn promote_app_icon() {
    let Some(exe) = current_exe() else { return };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let settings = match hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ | KEY_WRITE) {
        Ok(key) => key,
        Err(err) => {
            eprintln!("traypromote: cannot open HKCU\\{SETTINGS_KEY}: {err}");
            return;
        }
    };
    let mut app_rows: Vec<String> = Vec::new();
    for row in read_rows(&settings) {
        if stored_path_matches(&row.path, &exe) && is_our_guid(row.guid.as_deref()) {
            app_rows.push(row.name);
        }
    }
    if app_rows.is_empty() {
        eprintln!("traypromote: no GUID NotifyIconSettings entry for {exe} yet");
        return;
    }
    let mut written = 0usize;
    for name in &app_rows {
        let Ok(sub) = settings.open_subkey_with_flags(name, KEY_READ | KEY_WRITE) else {
            eprintln!("traypromote: cannot reopen subkey {name}");
            continue;
        };
        let current: u32 = sub.get_value(V_PROMOTED).unwrap_or(0);
        if current == 1 {
            continue;
        }
        match sub.set_value(V_PROMOTED, &1u32) {
            Ok(()) => written += 1,
            Err(err) => eprintln!("traypromote: cannot set {V_PROMOTED} on subkey {name}: {err}"),
        }
    }
    if written > 0 {
        eprintln!("traypromote: {written} application icon row(s) promoted");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// Our live GUID-identified application icon. Never touched.
    AppIcon,
    /// A row left by an old VOV build or old per-device notifier. Removed.
    StaleCurrent,
    /// A row of another copy of vov.exe. Removed.
    ForeignBuild,
    /// Prototype leftover from the demo builds ("VOV demo <n>" tooltip).
    Prototype,
    /// Another program entirely. Never touched.
    Other,
}

struct SavedRow {
    name: String,
    path: String,
    uid: Option<u32>,
    tip: Option<String>,
    guid: Option<String>,
}

fn read_rows(settings: &RegKey) -> Vec<SavedRow> {
    let mut rows = Vec::new();
    for entry in settings.enum_keys() {
        let Ok(name) = entry else {
            eprintln!("traypromote: cannot enumerate a subkey name");
            continue;
        };
        let Ok(sub) = settings.open_subkey_with_flags(&name, KEY_READ) else {
            eprintln!("traypromote: cannot open subkey {name}");
            continue;
        };
        let Ok(stored) = sub.get_value::<String, _>(V_EXE) else {
            continue;
        };
        rows.push(SavedRow {
            name,
            path: normalize(&stored),
            uid: sub.get_value::<u32, _>(V_UID).ok(),
            tip: sub.get_value::<String, _>("InitialTooltip").ok(),
            guid: sub.get_value::<String, _>(V_GUID).ok(),
        });
    }
    rows
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Decide what one saved NotifyIconSettings row is before our icon registers.
fn classify_startup(exe: &str, row: &SavedRow) -> Row {
    if let Some(tip) = row.tip.as_deref() {
        if tip.trim().to_ascii_lowercase().starts_with("vov demo") {
            return Row::Prototype;
        }
    }
    if !stored_path_matches(&row.path, exe) {
        // Only another copy of this same executable is debris. Different
        // programs that happen to live in the same folder are never touched.
        if file_name(&expand_path(&row.path)).eq_ignore_ascii_case(file_name(exe)) {
            return Row::ForeignBuild;
        }
        return Row::Other;
    }
    if is_our_guid(row.guid.as_deref()) {
        Row::AppIcon
    } else {
        Row::StaleCurrent
    }
}

/// Remove stale rows before the new GUID notifier starts. Returns how many.
pub fn prune_before_start() -> usize {
    let Some(exe) = current_exe() else { return 0 };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(settings) = hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ | KEY_WRITE) else {
        return 0;
    };
    let mut removed = 0usize;
    let mut foreign: Vec<String> = Vec::new();
    for row in read_rows(&settings) {
        let kind = classify_startup(&exe, &row);
        if !matches!(kind, Row::ForeignBuild | Row::Prototype | Row::StaleCurrent) {
            continue;
        }
        match settings.delete_subkey(&row.name) {
            Ok(()) => {
                removed += 1;
                if matches!(kind, Row::ForeignBuild | Row::StaleCurrent) && !foreign.contains(&row.path) {
                    foreign.push(row.path.clone());
                }
            }
            Err(err) => eprintln!("traypromote: cannot drop {}: {err}", row.name),
        }
    }
    if removed > 0 {
        eprintln!(
            "traypromote: removed {removed} stale tray row(s) ({} path(s))",
            foreign.len()
        );
        for path in foreign.iter().take(8) {
            eprintln!("traypromote:   dropped {path}");
        }
    }
    removed
}

/// After a tray sync, drop any current-exe row that is not our GUID icon.
pub fn prune_after_sync(_live: &[u32]) -> usize {
    let Some(exe) = current_exe() else { return 0 };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(settings) = hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ | KEY_WRITE) else {
        return 0;
    };
    let mut removed = 0usize;
    for row in read_rows(&settings) {
        if !stored_path_matches(&row.path, &exe) || is_our_guid(row.guid.as_deref()) {
            continue;
        }
        match settings.delete_subkey(&row.name) {
            Ok(()) => removed += 1,
            Err(err) => eprintln!("traypromote: cannot drop {}: {err}", row.name),
        }
    }
    if removed > 0 {
        eprintln!("traypromote: dropped {removed} stale current-build tray row(s)");
    }
    removed
}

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

fn current_exe() -> Option<String> {
    match std::env::current_exe() {
        Ok(path) => Some(normalize(&path.to_string_lossy())),
        Err(err) => {
            eprintln!("traypromote: cannot resolve the executable path: {err}");
            None
        }
    }
}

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
        None => normalized_exe.ends_with(tail) && tail.len() < normalized_exe.len(),
    }
}

fn known_folder(guid: &str) -> Option<String> {
    let var = |name: &str| std::env::var_os(name).map(|value| value.to_string_lossy().into_owned());
    match guid.to_ascii_uppercase().as_str() {
        "6D809377-6AF0-444B-8957-A3773F02200E" => var("ProgramFiles"),
        "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E" => var("ProgramFiles(x86)"),
        "F38BF404-1D43-42F2-9305-67DE0B28FC23" => var("SystemRoot"),
        "1AC14E77-02E7-4E5D-B744-2EB1AE5198B7" => {
            var("SystemRoot").map(|root| format!("{root}\\System32"))
        }
        _ => None,
    }
}

fn normalize(path: &str) -> String {
    path.trim()
        .trim_end_matches(['\0', ' '])
        .replace('/', "\\")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "e:\\void of voltage\\vov.exe";

    fn row(path: &str, uid: Option<u32>, tip: Option<&str>, guid: Option<&str>) -> SavedRow {
        SavedRow {
            name: "key".into(),
            path: normalize(path),
            uid,
            tip: tip.map(|value| value.to_string()),
            guid: guid.map(|value| value.to_string()),
        }
    }

    #[test]
    fn the_live_guid_row_is_the_only_application_icon_kept() {
        assert_eq!(
            classify_startup(EXE, &row(EXE, None, Some("Void Of Voltage · 外设电量"), Some(crate::traydev::APP_TRAY_GUID_STRING))),
            Row::AppIcon
        );
        // Old UID-based / Tauri / device rows of this exe are stale.
        assert_eq!(classify_startup(EXE, &row(EXE, Some(2), Some("Void Of Voltage"), None)), Row::StaleCurrent);
        assert_eq!(classify_startup(EXE, &row(EXE, Some(0x5107), Some("ROG 夜魔 X · 83%"), None)), Row::StaleCurrent);
        assert_eq!(classify_startup(EXE, &row(EXE, Some(2), None, Some("{11111111-1111-1111-1111-111111111111}"))), Row::StaleCurrent);
    }

    #[test]
    fn another_copy_or_program_is_classified_correctly() {
        let other = "e:\\vov-verify\\0.9.2.3.3\\vov.exe";
        assert_eq!(classify_startup(EXE, &row(other, Some(2), None, None)), Row::ForeignBuild);
        assert_eq!(classify_startup(EXE, &row("c:\\tools\\other.exe", Some(7), None, None)), Row::Other);
    }

    #[test]
    fn prototypes_are_removed() {
        assert_eq!(
            classify_startup(
                EXE,
                &row("c:\\windows\\system32\\windowspowershell\\v1.0\\powershell.exe", Some(1), Some("VOV demo 3"), None)
            ),
            Row::Prototype
        );
    }

    #[test]
    fn guid_matching_is_case_and_brace_insensitive() {
        let g = crate::traydev::APP_TRAY_GUID_STRING;
        assert!(is_our_guid(Some(g)));
        assert!(is_our_guid(Some(&g.trim_matches(['{', '}']).to_lowercase())));
        assert!(!is_our_guid(None));
        assert!(!is_our_guid(Some("not-a-guid")));
        assert!(guid_key("{9c3e1a52-7b64-4d0e-9a41-7c0f3f5b2d11}").starts_with("9C3E"));
    }
}
