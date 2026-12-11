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
//! Only the process-owned notifiers are touched. Entries of other programs are
//! left exactly as they were; rows of other copies of vov.exe are removed,
//! because every copy that ever ran leaves a full set behind and each one is
//! listed as another "Void Of Voltage" the owner cannot identify.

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

/// What one saved NotifyIconSettings row is, from the running executable's
/// point of view.
///
/// Windows writes one subkey per notifier the owner has seen, keyed by the
/// executable path and the uID (not by the tooltip, which is why a level that
/// moves every few minutes never grows this list). What does grow it is another
/// copy of the executable: every build that ran from its own folder - a verify
/// directory, an old checkout, target\debug - left its application icon and its
/// device icons behind, and the "other system tray icons" page then lists
/// several identical "Void Of Voltage" rows with no way to tell which one is the
/// running program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// The running executable's application icon. Never touched.
    AppIcon,
    /// A device icon of the running executable, kept until a sync says whether
    /// an icon still uses it.
    Device,
    /// The hidden fallback notifier older builds registered for toasts
    /// (0x50F0..=0x50FF). It is not the application icon.
    LegacyBalloon,
    /// A row of another copy of vov.exe: debris, removed on sight.
    ForeignBuild,
    /// Prototype leftover from the demo builds ("VOV demo <n>" tooltip).
    Prototype,
    /// Another program entirely. Never touched.
    Other,
}

/// One row read back from the registry, so the decisions can be pure functions.
struct SavedRow {
    name: String,
    path: String,
    uid: Option<u32>,
    tip: Option<String>,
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
        });
    }
    rows
}

fn in_device_window(uid: u32) -> bool {
    (DEVICE_UID_MIN..=DEVICE_UID_MAX).contains(&uid)
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Decide one row before this run has registered any icon.
fn classify_startup(exe: &str, row: &SavedRow) -> Row {
    if let Some(tip) = row.tip.as_deref() {
        if tip.trim().to_ascii_lowercase().starts_with("vov demo") {
            return Row::Prototype;
        }
    }
    if !stored_path_matches(&row.path, exe) {
        // Only another copy of this same executable is debris this owner asked
        // to have removed. A different program that happens to be installed is
        // not ours to touch, whatever it is called.
        if file_name(&expand_path(&row.path)).eq_ignore_ascii_case(file_name(exe)) {
            return Row::ForeignBuild;
        }
        return Row::Other;
    }
    match row.uid {
        Some(uid) if in_device_window(uid) => Row::Device,
        Some(uid) if (0x50F0..=0x50FF).contains(&uid) => Row::LegacyBalloon,
        _ => Row::AppIcon,
    }
}

/// Whether a sync should drop this row: the running executable's device icon
/// whose uID no live icon uses any more.
///
/// Rows of other copies are left to prune_before_start so a sync never walks the
/// whole list, and the application icon is never a candidate.
fn should_delete_at_sync(exe: &str, row: &SavedRow, live: &[u32]) -> bool {
    if !stored_path_matches(&row.path, exe) {
        return false;
    }
    match row.uid {
        Some(uid) => in_device_window(uid) && !live.contains(&uid),
        None => false,
    }
}

/// Remove the debris that shows up as several identical "Void Of Voltage" rows
/// on Windows' "other system tray icons" page.
///
/// Three kinds are removed: rows of another copy of vov.exe (every build that
/// ran from a new folder leaves a full set), the hidden fallback notifier older
/// builds registered, and the demo prototypes. The running copy's application
/// icon and its device icons are never touched, so the user's own placement
/// survives a restart and the page ends up with exactly one row per live icon.
///
/// Returns how many entries were removed.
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
        if !matches!(kind, Row::ForeignBuild | Row::Prototype | Row::LegacyBalloon) {
            continue;
        }
        match settings.delete_subkey(&row.name) {
            Ok(()) => {
                removed += 1;
                if kind == Row::ForeignBuild && !foreign.contains(&row.path) {
                    foreign.push(row.path.clone());
                }
            }
            Err(err) => eprintln!("traypromote: cannot drop {}: {err}", row.name),
        }
    }
    if removed > 0 {
        eprintln!(
            "traypromote: removed {removed} tray row(s) of other copies / legacy notifiers ({} path(s))",
            foreign.len()
        );
        for path in foreign.iter().take(8) {
            eprintln!("traypromote:   dropped {path}");
        }
    }
    removed
}

/// Drop the rows of device icons this run no longer registers.
///
/// Called after every tray sync with the uIDs that are live right now. Windows
/// keeps one row per (executable, uID) notifier even after the icon is gone, so
/// without this a device that was renamed, removed or re-hashed leaves a row
/// behind that the owner can neither explain nor use.
///
/// Returns how many entries were removed.
pub fn prune_after_sync(live: &[u32]) -> usize {
    let Some(exe) = current_exe() else { return 0 };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(settings) = hkcu.open_subkey_with_flags(SETTINGS_KEY, KEY_READ | KEY_WRITE) else {
        return 0;
    };
    let rows = read_rows(&settings);
    if rows.is_empty() {
        return 0;
    }
    let mut removed = 0usize;
    for row in &rows {
        if !should_delete_at_sync(&exe, row, live) {
            continue;
        }
        match settings.delete_subkey(&row.name) {
            Ok(()) => removed += 1,
            Err(err) => eprintln!("traypromote: cannot drop {}: {err}", row.name),
        }
    }
    if removed > 0 {
        eprintln!("traypromote: dropped {removed} orphan device tray row(s)");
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

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "e:\\void of voltage\\vov.exe";

    fn row(path: &str, uid: Option<u32>, tip: Option<&str>) -> SavedRow {
        SavedRow {
            name: "key".into(),
            path: normalize(path),
            uid,
            tip: tip.map(|value| value.to_string()),
        }
    }

    #[test]
    fn the_application_icon_is_never_removed() {
        assert_eq!(
            classify_startup(EXE, &row(EXE, Some(2), Some("Void Of Voltage · 外设电量"))),
            Row::AppIcon
        );
        // A GUID-identified notifier carries no uID and is treated as the app.
        assert_eq!(classify_startup(EXE, &row(EXE, None, None)), Row::AppIcon);
    }

    #[test]
    fn another_copy_of_the_same_executable_is_debris() {
        let other = "e:\\vov-verify\\0.9.2.3.3\\vov.exe";
        assert_eq!(classify_startup(EXE, &row(other, Some(2), None)), Row::ForeignBuild);
        // Its device icons are debris too, whatever uID they took.
        assert_eq!(
            classify_startup(EXE, &row(other, Some(0x5105), Some("ROG 战刃 3 AP · 93%"))),
            Row::ForeignBuild
        );
    }

    #[test]
    fn another_program_is_left_alone() {
        assert_eq!(classify_startup(EXE, &row("c:\\tools\\other.exe", Some(7), None)), Row::Other);
    }

    #[test]
    fn a_device_row_of_this_run_survives_the_startup_pass() {
        // This is what keeps a device icon where the owner put it: the startup
        // pass must not delete its settings row before the icon is re-added.
        assert_eq!(
            classify_startup(EXE, &row(EXE, Some(0x5107), Some("ROG 夜魔 X · 83%"))),
            Row::Device
        );
    }

    #[test]
    fn the_old_hidden_balloon_is_not_the_application_icon() {
        assert_eq!(
            classify_startup(EXE, &row(EXE, Some(0x50FE), Some("Void Of Voltage"))),
            Row::LegacyBalloon
        );
    }

    #[test]
    fn the_demo_leftovers_are_recognised_by_tooltip() {
        assert_eq!(
            classify_startup(
                EXE,
                &row(
                    "c:\\windows\\system32\\windowspowershell\\v1.0\\powershell.exe",
                    Some(1),
                    Some("VOV demo 3")
                )
            ),
            Row::Prototype
        );
    }

    #[test]
    fn a_sync_keeps_every_live_device_row() {
        let live = [0x5100u32, 0x5101, 0x5102];
        for uid in live {
            assert!(!should_delete_at_sync(EXE, &row(EXE, Some(uid), None), &live));
        }
    }

    #[test]
    fn a_sync_drops_a_device_row_no_icon_uses() {
        assert!(should_delete_at_sync(EXE, &row(EXE, Some(0x5142), None), &[0x5100]));
    }

    #[test]
    fn a_sync_never_touches_the_application_icon_or_another_copy() {
        assert!(!should_delete_at_sync(EXE, &row(EXE, Some(2), None), &[]));
        assert!(!should_delete_at_sync(
            EXE,
            &row("e:\\vov-verify\\0.9.2.3.3\\vov.exe", Some(0x5142), None),
            &[]
        ));
    }

    #[test]
    fn the_device_window_does_not_overlap_the_legacy_balloon() {
        assert!(DEVICE_UID_MIN > 0x50FF);
        assert_eq!(DEVICE_UID_MIN, 0x5100);
        assert_eq!(DEVICE_UID_MAX, 0x51FF);
    }
}
