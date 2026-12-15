//! Live display topology for the monitor picker and taskbar placement.
//!
//! The settings page used to show three static targets. This module reads the
//! monitors Windows actually reports (position, size, primary flag, device name
//! and which ones host an Explorer taskbar) so the settings page can draw the
//! real arrangement and let the owner click a numbered display.

use serde::Serialize;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, DISPLAY_DEVICEW,
    HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};

#[derive(Clone, Debug, Serialize)]
pub struct DisplayInfo {
    pub id: String,
    pub number: i32,
    pub label: String,
    /// Human-readable monitor name when Windows exposes one (e.g. "DELL U2720Q").
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// DPI scale (1.0 = 100%, 1.5 = 150%).
    pub scale: f64,
    pub logical_width: i32,
    pub logical_height: i32,
    pub primary: bool,
    pub has_taskbar: bool,
}

#[derive(Clone, Debug)]
struct RawMonitor {
    hmon: HMONITOR,
    id: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    name: String,
    scale: f64,
    primary: bool,
}

fn utf16_field(units: &[u16]) -> String {
    let len = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..len]).trim().to_string()
}

fn friendly_name(device: &str, fallback: &str) -> String {
    let wide: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
    let mut dd = DISPLAY_DEVICEW::default();
    dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
    if unsafe { EnumDisplayDevicesW(wide.as_ptr(), 0, &mut dd, 0) } != 0 {
        let name = utf16_field(&dd.DeviceString);
        if !name.is_empty() && !name.eq_ignore_ascii_case("generic pnp monitor") {
            return name;
        }
    }
    fallback.to_string()
}

unsafe extern "system" fn enum_monitor(
    hmon: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let list = unsafe { &mut *(data as *mut Vec<RawMonitor>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe {
        GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO)
    } == 0
    {
        return 1;
    }
    let len = info
        .szDevice
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(info.szDevice.len());
    let device = String::from_utf16_lossy(&info.szDevice[..len]);
    let mon = &info.monitorInfo.rcMonitor;
    let width = mon.right - mon.left;
    let height = mon.bottom - mon.top;
    let mut dx = 96u32;
    let mut dy = 96u32;
    let scale = if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) } >= 0
        && dx >= 48
    {
        dx as f64 / 96.0
    } else {
        1.0
    };
    list.push(RawMonitor {
        hmon,
        id: format!("mon:{device}"),
        name: friendly_name(&device, &format!("显示器 {}", list.len() + 1)),
        x: mon.left,
        y: mon.top,
        width,
        height,
        scale,
        primary: (info.monitorInfo.dwFlags & 1) != 0,
    });
    1
}

fn raw_monitors() -> Vec<RawMonitor> {
    let mut list: Vec<RawMonitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_monitor),
            &mut list as *mut Vec<RawMonitor> as LPARAM,
        );
    }
    list.sort_by(|a, b| {
        b.primary
            .cmp(&a.primary)
            .then(a.x.cmp(&b.x))
            .then(a.y.cmp(&b.y))
    });
    list
}

/// Taskbar windows in the same order the band host uses: primary first, then
/// secondary taskbars left-to-right.
fn taskbar_hwnds() -> Vec<HWND> {
    let primary_class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let secondary_class: Vec<u16> = "Shell_SecondaryTrayWnd\0".encode_utf16().collect();
    let mut out: Vec<HWND> = Vec::new();
    let primary = unsafe { FindWindowW(primary_class.as_ptr(), std::ptr::null()) };
    if !primary.is_null() {
        out.push(primary);
    }
    let mut secondaries: Vec<(i32, HWND)> = Vec::new();
    let mut after: HWND = std::ptr::null_mut();
    loop {
        let hwnd = unsafe {
            FindWindowExW(
                std::ptr::null_mut(),
                after,
                secondary_class.as_ptr(),
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            break;
        }
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let _ = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) };
        secondaries.push((rect.left, hwnd));
        after = hwnd;
    }
    secondaries.sort_by_key(|(left, _)| *left);
    out.extend(secondaries.into_iter().map(|(_, hwnd)| hwnd));
    out
}

fn taskbar_monitor(hwnd: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

/// All connected displays, primary first, then left-to-right / top-to-bottom.
pub fn list() -> Vec<DisplayInfo> {
    let raws = raw_monitors();
    let taskbars = taskbar_hwnds();
    raws.iter()
        .enumerate()
        .map(|(index, raw)| {
            let number = index as i32 + 1;
            let has_taskbar = taskbars.iter().any(|hwnd| taskbar_monitor(*hwnd) == raw.hmon);
            let logical_width = (raw.width as f64 / raw.scale).round() as i32;
            let logical_height = (raw.height as f64 / raw.scale).round() as i32;
            DisplayInfo {
                id: raw.id.clone(),
                number,
                label: raw.name.clone(),
                name: raw.name.clone(),
                x: raw.x,
                y: raw.y,
                width: raw.width,
                height: raw.height,
                scale: raw.scale,
                logical_width,
                logical_height,
                primary: raw.primary,
                has_taskbar,
            }
        })
        .collect()
}

/// Resolve a stored target ("primary"/"secondary"/"all"/monitor id) to one live
/// monitor id. Legacy "primary" and "secondary" keep old saved states working.
pub fn resolve_monitor_id(target: &str) -> Option<String> {
    let monitors = list();
    if target == "all" {
        return None;
    }
    if target == "primary" {
        return monitors
            .iter()
            .find(|m| m.primary)
            .or_else(|| monitors.first())
            .map(|m| m.id.clone());
    }
    if target == "secondary" {
        return monitors
            .iter()
            .find(|m| !m.primary)
            .or_else(|| monitors.first())
            .map(|m| m.id.clone());
    }
    monitors
        .iter()
        .find(|m| m.id == target)
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
        .map(|m| m.id.clone())
}

/// Taskbar band indexes wanted for a display target. "all" means every real
/// taskbar. A specific monitor maps to the taskbar on that monitor; if the
/// monitor has no Explorer taskbar, the primary taskbar is used so the strip
/// never vanishes.
pub fn band_indices_for_target(target: &str) -> Vec<i32> {
    let raws = raw_monitors();
    let taskbars = taskbar_hwnds();
    if taskbars.is_empty() {
        return vec![0];
    }
    if target == "all" {
        return (0..taskbars.len() as i32).collect();
    }
    let wanted_id = resolve_monitor_id(target);
    let Some(raw) = raws.iter().find(|raw| Some(&raw.id) == wanted_id.as_ref()) else {
        return vec![0];
    };
    if let Some(index) = taskbars
        .iter()
        .position(|hwnd| taskbar_monitor(*hwnd) == raw.hmon)
    {
        vec![index as i32]
    } else {
        vec![0]
    }
}

#[tauri::command]
pub fn vov_display_layout() -> Vec<DisplayInfo> {
    list()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_ids_are_stable_strings_and_unique() {
        let list = list();
        let mut ids: Vec<&String> = list.iter().map(|m| &m.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), list.len(), "monitor ids must be unique");
        for m in &list {
            assert!(m.id.starts_with("mon:"));
            assert!(m.width > 0 && m.height > 0);
            assert!(m.number >= 1);
        }
    }
}
