//! Custom pet images (M5): pick a PNG/GIF/WebP/JPEG, copy it into the app data
//! folder, and hand the widget a file it can render through the asset protocol.
//!
//! The dialog is the OS one, so there is no extra plugin and no file bytes
//! crossing the JS bridge: the picker runs on the command thread with the
//! settings window as its parent.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};
use vov_core::Snapshot;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OPENFILENAMEW};

use crate::AppState;

/// 4 MiB: a GIF at this size is already a very long animation.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const FILTER: &str = "Images\0*.png;*.gif;*.webp;*.jpg;*.jpeg\0All files\0*.*\0\0";

fn folder() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("pet")
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

/// The stored image as a data URL. A custom pet is a single picture shown in a
/// small corner; one data URL per widget session beats a second protocol and a
/// scope that has to stay in step with the app data folder.
pub fn data_url(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    let path = store.pet().image.clone();
    drop(store);
    if path.is_empty() {
        return Ok(String::new());
    }
    let bytes = std::fs::read(&path).map_err(|error| format!("E_PET: {error}"))?;
    let mime = match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "gif" => "image/gif",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "image/png",
    };
    Ok(format!("data:{mime};base64,{}", base64(&bytes)))
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 63) as usize] as char);
        out.push(TABLE[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 63) as usize] as char } else { '=' });
    }
    out
}

/// Verification hook: import whatever path the marker file names, once.
pub fn import_marker(app: &AppHandle) {
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let marker = std::path::PathBuf::from(appdata).join("VOV").join("pet-import.txt");
    let Ok(text) = std::fs::read_to_string(&marker) else { return };
    let path = text.trim();
    if path.is_empty() {
        return;
    }
    let result = import(app, std::path::Path::new(path));
    let _ = std::fs::remove_file(&marker);
    match result {
        Ok(_) => eprintln!("pet-import.txt: imported {path}"),
        Err(error) => eprintln!("pet-import.txt: {error}"),
    }
}

/// Show the file picker and import the chosen image. Returns the new snapshot so
/// the settings window updates in one round trip.
pub fn pick(app: &AppHandle, parent: isize) -> Result<Snapshot, String> {
    let mut buffer = vec![0u16; 512];
    let filter = wide(FILTER.trim_end_matches('\0'));
    let title = wide("Choose a pet image (PNG / GIF / WebP / JPEG)");
    let mut open = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: parent as HWND,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: 0x0000_0008 | 0x0000_1000, // OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut open) };
    if ok == 0 {
        return Err("E_PET: cancelled".to_string());
    }
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(0);
    let path = PathBuf::from(String::from_utf16_lossy(&buffer[..len]));
    import(app, &path)
}

fn import(app: &AppHandle, path: &Path) -> Result<Snapshot, String> {
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(extension.as_str(), "png" | "gif" | "webp" | "jpg" | "jpeg") {
        return Err("E_PET: only PNG, GIF, WebP or JPEG".to_string());
    }
    let meta = std::fs::metadata(path).map_err(|error| format!("E_PET: {error}"))?;
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "E_PET: image is {:.1} MB, the limit is 4 MB",
            meta.len() as f64 / (1024.0 * 1024.0)
        ));
    }
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|error| format!("E_PET: {error}"))?;
    let target = dir.join(format!("pet.{}", extension));
    // One image at a time: a stale file of another format must not stay behind.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if entry.path() != target {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    std::fs::copy(path, &target).map_err(|error| format!("E_PET: {error}"))?;
    let name = path
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("pet")
        .to_string();
    let state = app.state::<AppState>();
    let snapshot = {
        let mut store = state
            .store
            .lock()
            .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
        store
            .set_pet_image(&target.to_string_lossy(), &name)
            .map_err(|error| format!("E_PET: {error}"))?;
        store
            .snapshot()
            .map_err(|error| format!("E_PET: {error}"))?
    };
    let _ = app.emit_state(&snapshot);
    Ok(snapshot)
}

pub fn clear(app: &AppHandle) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    let snapshot = {
        let mut store = state
            .store
            .lock()
            .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
        store
            .clear_pet_image()
            .map_err(|error| format!("E_PET: {error}"))?;
        store
            .snapshot()
            .map_err(|error| format!("E_PET: {error}"))?
    };
    let _ = app.emit_state(&snapshot);
    Ok(snapshot)
}

trait EmitState {
    fn emit_state(&self, snapshot: &Snapshot) -> tauri::Result<()>;
}

impl EmitState for AppHandle {
    fn emit_state(&self, snapshot: &Snapshot) -> tauri::Result<()> {
        use tauri::Emitter;
        let result = self.emit("vov://state", snapshot);
        crate::band_host::refresh(self);
        result
    }
}
