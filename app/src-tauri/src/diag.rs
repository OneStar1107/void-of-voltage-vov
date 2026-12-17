//! Read-only diagnostic orchestration for the Tauri shell.
//!
//! The pure report generator lives in `vov_core::diag`; this module owns the
//! in-process guided sessions, the live HID interface count and the desktop
//! save helper. No command here writes to a device or starts a scan.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use vov_core::diag::{
    render_report, validate_ref_pct, DiagDevice, DiagEvent, DiagHints, DiagMeta, DiagMode,
    DiagSession, DiagStage, RenderedDiag,
};

use crate::AppState;

const SAVE_PREFIX: &str = "VOV-Diagnostics-";
const SAVE_MAX_CHARS: usize = 160;
const SESSION_NOT_FOUND: &str = "E_DIAG_SESSION: unknown or finished session";

struct ActiveSession {
    started: Instant,
    hints: Option<DiagHints>,
    devices: Vec<DiagDevice>,
    interfaces: usize,
    events: Vec<DiagEvent>,
    meta: DiagMeta,
}

fn sessions() -> &'static Mutex<HashMap<String, ActiveSession>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, ActiveSession>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u64::MAX as u128) as u64
}

fn visible_devices(devices: &[DiagDevice]) -> usize {
    devices.iter().filter(|device| !device.hidden).count()
}

#[cfg(windows)]
fn windows_build() -> Option<String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let build = key
        .get_value::<String, _>("CurrentBuildNumber")
        .ok()
        .or_else(|| key.get_value::<String, _>("CurrentBuild").ok())?;
    if build.trim().is_empty() {
        None
    } else {
        Some(build)
    }
}

#[cfg(not(windows))]
fn windows_build() -> Option<String> {
    None
}

pub(crate) fn current_meta() -> DiagMeta {
    let mut meta = DiagMeta::current();
    meta.windows = windows_build().unwrap_or_else(|| "unknown".to_string());
    meta
}

pub(crate) fn current_store_snapshot(state: &AppState) -> Result<vov_core::Snapshot, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    store
        .snapshot()
        .map_err(|error| format!("E_SNAPSHOT: {error}"))
}

pub(crate) fn devices_from_snapshot(snapshot: &vov_core::Snapshot) -> Vec<DiagDevice> {
    snapshot
        .devices
        .iter()
        .map(|view| {
            let device = &view.device;
            let name = if !view.name_text.is_empty() {
                view.name_text.clone()
            } else if !device.name.zh.is_empty() {
                device.name.zh.clone()
            } else {
                device.name.en.clone()
            };
            let power = if !view.state.is_empty() {
                view.state.clone()
            } else if !view.state_key.is_empty() {
                view.state_key.clone()
            } else {
                "unknown".to_string()
            };
            DiagDevice {
                id: device.id.clone(),
                name,
                vidpid: device.vidpid.clone(),
                kind: device.device_type.clone(),
                conn: device.conn.clone(),
                provider: device.provider.clone(),
                battery: device.battery,
                power,
                hidden: device.hidden,
            }
        })
        .collect()
}

pub(crate) fn render_snapshot(
    devices: &[DiagDevice],
    interfaces: usize,
    hints: Option<&DiagHints>,
    ms: u64,
) -> RenderedDiag {
    render_report(
        DiagMode::Snapshot,
        devices,
        interfaces,
        hints,
        &[],
        ms,
        &current_meta(),
    )
}

fn to_session(session_id: String, rendered: RenderedDiag) -> DiagSession {
    DiagSession {
        session_id,
        report: rendered.text,
        bytes: rendered.bytes,
        interfaces: rendered.interfaces,
        devices: rendered.devices,
        truncated: rendered.truncated,
    }
}

fn render_session(session_id: &str, session: &ActiveSession, ms: u64) -> DiagSession {
    let rendered = render_report(
        DiagMode::Guided,
        &session.devices,
        session.interfaces,
        session.hints.as_ref(),
        &session.events,
        ms,
        &session.meta,
    );
    to_session(session_id.to_string(), rendered)
}

pub fn snapshot(state: &AppState, hints: Option<DiagHints>) -> Result<DiagSession, String> {
    let store_snapshot = current_store_snapshot(state)?;
    let devices = devices_from_snapshot(&store_snapshot);
    // HID enumeration is metadata-only; no collection is opened, no report is
    // sent and no active query is issued.
    let interfaces = vov_hid::hid::list().len();
    let rendered = render_snapshot(&devices, interfaces, hints.as_ref(), 0);
    Ok(to_session(String::new(), rendered))
}

pub fn begin(state: &AppState, hints: Option<DiagHints>) -> Result<DiagSession, String> {
    let store_snapshot = current_store_snapshot(state)?;
    let devices = devices_from_snapshot(&store_snapshot);
    let interfaces = vov_hid::hid::list().len();
    let now = unix_ms();
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    let session_id = format!("{now}-{seq}");
    let started = Instant::now();
    let events = vec![DiagEvent {
        stage: DiagStage::Baseline,
        skipped: false,
        devices: visible_devices(&devices),
        ms: 0,
        ref_pct: None,
    }];
    let session = ActiveSession {
        started,
        hints,
        devices,
        interfaces,
        events,
        meta: current_meta(),
    };
    let elapsed = elapsed_ms(session.started);
    let out = render_session(&session_id, &session, elapsed);
    let mut guard = sessions()
        .lock()
        .map_err(|_| "E_DIAG_LOCK: session lock poisoned".to_string())?;
    guard.insert(session_id, session);
    Ok(out)
}

pub fn stage(
    state: &AppState,
    session_id: &str,
    stage_name: &str,
    skipped: bool,
    ref_pct: Option<u8>,
) -> Result<DiagSession, String> {
    let stage = DiagStage::parse(stage_name)
        .ok_or_else(|| format!("E_DIAG_STAGE: unknown stage '{stage_name}'"))?;
    validate_ref_pct(ref_pct)?;
    let store_snapshot = current_store_snapshot(state)?;
    let devices = devices_from_snapshot(&store_snapshot);
    let mut guard = sessions()
        .lock()
        .map_err(|_| "E_DIAG_LOCK: session lock poisoned".to_string())?;
    let session = guard
        .get_mut(session_id)
        .ok_or_else(|| SESSION_NOT_FOUND.to_string())?;
    session.devices = devices;
    let elapsed = elapsed_ms(session.started);
    let count = visible_devices(&session.devices);
    // A reference percentage annotates the baseline reading instead of adding a
    // second identical [stage] baseline line to the report.
    if let Some(pct) = ref_pct {
        if let Some(last) = session.events.last_mut() {
            if last.stage == DiagStage::Baseline {
                last.ref_pct = Some(pct);
                return Ok(render_session(session_id, session, elapsed));
            }
        }
    }
    session.events.push(DiagEvent {
        stage,
        skipped,
        devices: count,
        ms: elapsed,
        ref_pct,
    });
    Ok(render_session(session_id, session, elapsed))
}

pub fn finish(state: &AppState, session_id: &str) -> Result<DiagSession, String> {
    let store_snapshot = current_store_snapshot(state)?;
    let devices = devices_from_snapshot(&store_snapshot);
    let mut guard = sessions()
        .lock()
        .map_err(|_| "E_DIAG_LOCK: session lock poisoned".to_string())?;
    let mut session = guard
        .remove(session_id)
        .ok_or_else(|| SESSION_NOT_FOUND.to_string())?;
    session.devices = devices;
    let elapsed = elapsed_ms(session.started);
    let count = visible_devices(&session.devices);
    session.events.push(DiagEvent {
        stage: DiagStage::Finish,
        skipped: false,
        devices: count,
        ms: elapsed,
        ref_pct: None,
    });
    Ok(render_session(session_id, &session, elapsed))
}

pub fn cancel(session_id: &str) -> Result<(), String> {
    let mut guard = sessions()
        .lock()
        .map_err(|_| "E_DIAG_LOCK: session lock poisoned".to_string())?;
    // Idempotent: cancelling an already-finished or unknown session is a
    // no-op, which keeps the UI close path safe to call twice.
    guard.remove(session_id);
    Ok(())
}

fn cap_filename(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        return name.to_string();
    }
    let Some(stem) = name.strip_suffix(".txt") else {
        return name.chars().take(max_chars).collect();
    };
    let budget = max_chars.saturating_sub(4);
    let mut kept: String = stem.chars().take(budget).collect();
    while kept.ends_with('.') || kept.ends_with(' ') {
        kept.pop();
    }
    format!("{kept}.txt")
}

pub fn normalize_save_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("E_DIAG_SAVE: file name is empty".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        return Err("E_DIAG_SAVE: file name must be a basename without path separators or ..".to_string());
    }
    if trimmed.ends_with('.') {
        return Err("E_DIAG_SAVE: file name must not end with a dot".to_string());
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err("E_DIAG_SAVE: file name contains characters not allowed by Windows".to_string());
    }
    let mut name = trimmed.to_string();
    if name.to_ascii_lowercase().ends_with(".txt") {
        let keep = name.len() - 4;
        name.truncate(keep);
        name.push_str(".txt");
    } else {
        name.push_str(".txt");
    }
    if !name.starts_with(SAVE_PREFIX) {
        name = format!("{SAVE_PREFIX}{name}");
    }
    let name = cap_filename(&name, SAVE_MAX_CHARS);
    if name.contains("..") || name.ends_with('.') || name.ends_with(' ') {
        return Err("E_DIAG_SAVE: invalid normalized file name".to_string());
    }
    Ok(name)
}

fn choose_save_dir(user_profile: Option<&Path>, state_dir: &Path) -> PathBuf {
    if let Some(profile) = user_profile {
        let desktop = profile.join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
    }
    state_dir.to_path_buf()
}

fn state_directory(state: &AppState) -> Result<PathBuf, String> {
    let from_store = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.state_path().parent().map(Path::to_path_buf));
    if let Some(directory) = from_store {
        return Ok(directory);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return Ok(PathBuf::from(appdata).join("VOV"));
        }
    }
    Err("E_DIAG_SAVE: cannot resolve the state directory".to_string())
}

fn write_unique_file(directory: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let stem = name
        .strip_suffix(".txt")
        .ok_or_else(|| "E_DIAG_SAVE: file name must end with .txt".to_string())?;
    for index in 0..1000u32 {
        let candidate = if index == 0 {
            name.to_string()
        } else {
            format!("{stem}-{index}.txt")
        };
        let path = directory.join(&candidate);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|_| file.sync_all());
                if let Err(error) = written {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(format!("E_DIAG_SAVE: cannot write {}: {error}", path.display()));
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!("E_DIAG_SAVE: cannot create {}: {error}", path.display()));
            }
        }
    }
    Err("E_DIAG_SAVE: too many files with the same name".to_string())
}

pub fn save(state: &AppState, text: &str, file_name: &str) -> Result<String, String> {
    let name = normalize_save_name(file_name)?;
    let state_dir = state_directory(state)?;
    let user_profile = std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let directory = choose_save_dir(user_profile.as_deref(), &state_dir);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("E_DIAG_SAVE: cannot create {}: {error}", directory.display()))?;
    let path = write_unique_file(&directory, &name, text.as_bytes())?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let directory = std::env::temp_dir().join(format!(
            "vov-diag-test-{tag}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn save_names_are_basenames_with_txt_and_prefix() {
        assert_eq!(normalize_save_name("report").unwrap(), "VOV-Diagnostics-report.txt");
        assert_eq!(normalize_save_name("report.TXT").unwrap(), "VOV-Diagnostics-report.txt");
        assert_eq!(
            normalize_save_name("VOV-Diagnostics-demo.txt").unwrap(),
            "VOV-Diagnostics-demo.txt"
        );
        assert_eq!(normalize_save_name("  report.txt  ").unwrap(), "VOV-Diagnostics-report.txt");
        for bad in ["", "   ", "../x.txt", "a/b.txt", "a\\b.txt", "a..b.txt", "bad:name.txt", "x.txt."] {
            assert!(normalize_save_name(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn save_adds_numeric_suffix_without_overwriting() {
        let directory = temp_dir("unique");
        let first = write_unique_file(&directory, "VOV-Diagnostics-report.txt", b"one").unwrap();
        let second = write_unique_file(&directory, "VOV-Diagnostics-report.txt", b"two").unwrap();
        let third = write_unique_file(&directory, "VOV-Diagnostics-report.txt", b"three").unwrap();
        assert_eq!(first.file_name().unwrap(), "VOV-Diagnostics-report.txt");
        assert_eq!(second.file_name().unwrap(), "VOV-Diagnostics-report-1.txt");
        assert_eq!(third.file_name().unwrap(), "VOV-Diagnostics-report-2.txt");
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
        assert_eq!(fs::read(&third).unwrap(), b"three");
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn save_directory_falls_back_when_desktop_is_missing() {
        let root = temp_dir("dirs");
        let state_dir = root.join("state");
        fs::create_dir_all(&state_dir).unwrap();
        assert_eq!(choose_save_dir(Some(&root), &state_dir), state_dir);
        let desktop = root.join("Desktop");
        fs::create_dir_all(&desktop).unwrap();
        assert_eq!(choose_save_dir(Some(&root), &state_dir), desktop);
        assert_eq!(choose_save_dir(None, &state_dir), state_dir);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ref_pct_over_100_is_rejected_before_a_session_is_touched() {
        assert!(validate_ref_pct(Some(101)).is_err());
        assert!(validate_ref_pct(Some(100)).is_ok());
        assert!(validate_ref_pct(Some(0)).is_ok());
        assert!(validate_ref_pct(None).is_ok());
    }

    #[test]
    fn current_meta_has_a_non_empty_windows_token() {
        let meta = current_meta();
        assert!(!meta.version.is_empty());
        assert!(!meta.windows.is_empty());
        assert!(matches!(meta.arch.as_str(), "x64" | "x86" | "arm64" | "unknown"));
    }
}
