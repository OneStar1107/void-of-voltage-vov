//! Per-device input activity from Windows Raw Input.
//!
//! Registers mouse (usage page 0x01 / usage 0x02) and keyboard (0x01 / 0x06)
//! with `RIDEV_INPUTSINK | RIDEV_DEVNOTIFY` on the existing hidden top-level
//! window. Only the RAW Input *header* (device handle + type) is read; no
//! coordinates, key codes or HID payloads are inspected or stored. The device
//! handle is resolved to VID/PID/type once per event through `RIDI_DEVICEINFO`
//! (HID) or the device interface name (legacy mouse/keyboard).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, RAWINPUTDEVICE,
    RAWINPUTHEADER, RIDI_DEVICEINFO, RIDI_DEVICENAME, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RID_HEADER,
    RID_DEVICE_INFO, RIM_TYPEHID, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};

pub const WM_INPUT: u32 = 0x00FF;

type Key = (u16, u16, &'static str);
static LAST_NUDGE: AtomicU64 = AtomicU64::new(0);
static RECENT: OnceLock<Mutex<HashMap<Key, u64>>> = OnceLock::new();
/// The last RAW device handle and the identity it resolved to. A mouse that
/// moves at 1000 Hz delivers every packet with the same handle; caching the
/// identity here keeps the hot path to one atomic read instead of a
/// GetRawInputDeviceInfoW call plus a hash-map lock per packet.
static IDENT_HANDLE: AtomicU64 = AtomicU64::new(0);
static IDENT_PACKED: AtomicU64 = AtomicU64::new(0);
static IDENT_CACHE: OnceLock<Mutex<HashMap<usize, (u16, u16, &'static str)>>> = OnceLock::new();
/// Same-device events inside this window share one map write. Lookups care
/// about a 5 s "recently used" window, so 40 ms resolution loses nothing.
const RECORD_EVERY_MS: u64 = 40;
/// One nudge per 250 ms is plenty for the wake watcher; 100 ms was ten
/// snapshot rebuilds a second while the pointer was moving.
const NUDGE_EVERY_MS: u64 = 250;
static LAST_RECORD_KEY: AtomicU64 = AtomicU64::new(0);
static LAST_RECORD_AT: AtomicU64 = AtomicU64::new(0);

fn kind_index(kind: &str) -> u64 {
    match kind {
        "mouse" => 0,
        "keyboard" => 1,
        _ => 2,
    }
}

fn kind_from_index(value: u64) -> &'static str {
    match value {
        0 => "mouse",
        1 => "keyboard",
        _ => "hid",
    }
}

fn pack_ident(vid: u16, pid: u16, kind: &str) -> u64 {
    ((vid as u64) << 48) | ((pid as u64) << 16) | kind_index(kind)
}

fn unpack_ident(value: u64) -> (u16, u16, &'static str) {
    (
        ((value >> 48) & 0xFFFF) as u16,
        ((value >> 16) & 0xFFFF) as u16,
        kind_from_index(value & 0xFFFF),
    )
}

fn pack_key(vid: u16, pid: u16, kind: &str) -> u64 {
    (((vid as u64) << 32) | ((pid as u64) << 8) | kind_index(kind)) + 1
}

fn ident_cache() -> &'static Mutex<HashMap<usize, (u16, u16, &'static str)>> {
    IDENT_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn identify_cached(device: HANDLE, raw_type: u32) -> (u16, u16, &'static str) {
    let handle = device as usize;
    if handle == 0 {
        return identify(device, raw_type);
    }
    let handle64 = handle as u64;
    if IDENT_HANDLE.load(Ordering::Relaxed) == handle64 {
        return unpack_ident(IDENT_PACKED.load(Ordering::Relaxed));
    }
    if let Ok(map) = ident_cache().lock() {
        if let Some(&id) = map.get(&handle) {
            IDENT_PACKED.store(pack_ident(id.0, id.1, id.2), Ordering::Relaxed);
            IDENT_HANDLE.store(handle64, Ordering::Relaxed);
            return id;
        }
    }
    let id = identify(device, raw_type);
    if let Ok(mut map) = ident_cache().lock() {
        if map.len() > 64 {
            map.clear();
        }
        map.insert(handle, id);
    }
    IDENT_PACKED.store(pack_ident(id.0, id.1, id.2), Ordering::Relaxed);
    IDENT_HANDLE.store(handle64, Ordering::Relaxed);
    id
}

fn table() -> &'static Mutex<HashMap<Key, u64>> {
    RECENT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u64 {
    vov_core::rules::now_millis().max(0) as u64
}

/// Register the hidden target window for mouse + keyboard raw input. Returns
/// false on failure; callers log it and the global mouse-hook fallback remains.
pub fn register(hwnd: HWND) -> bool {
    let devices = [
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
            hwndTarget: hwnd,
        },
    ];
    let ok = unsafe {
        RegisterRawInputDevices(
            devices.as_ptr(),
            devices.len() as u32,
            std::mem::size_of::<RAWINPUTDEVICE>() as u32,
        ) != 0
    };
    ok
}

fn wide_string(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let mut units = Vec::new();
    unsafe {
        let mut index = 0isize;
        loop {
            let unit = *pointer.offset(index);
            if unit == 0 || index > 512 {
                break;
            }
            units.push(unit);
            index += 1;
        }
    }
    String::from_utf16_lossy(&units)
}

/// Parse `VID_xxxx` / `PID_xxxx` (or the Bluetooth HID `VID&xxxxxxxx` form)
/// from a device interface path.
fn parse_vidpid(path: &str) -> (u16, u16) {
    let upper = path.to_ascii_uppercase();
    let parse = |marker: &str| -> Option<u16> {
        let at = upper.find(marker)?;
        let rest = &upper[at + marker.len()..];
        let digits: String = rest
            .trim_start_matches(['_', '&'])
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .collect();
        if digits.is_empty() {
            return None;
        }
        let tail = if digits.len() >= 8 { &digits[digits.len() - 4..] } else { &digits[..] };
        u16::from_str_radix(tail, 16).ok()
    };
    (parse("VID").unwrap_or(0), parse("PID").unwrap_or(0))
}

/// Resolve one RAW Input device handle to (vid, pid, kind). Reads only the
/// device identity, never input payloads.
fn identify(device: HANDLE, raw_type: u32) -> (u16, u16, &'static str) {
    // HID devices expose VID/PID directly through RIDI_DEVICEINFO.
    if !device.is_null() {
        let mut info: RID_DEVICE_INFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
        let mut size = info.cbSize;
        let got = unsafe {
            GetRawInputDeviceInfoW(
                device,
                RIDI_DEVICEINFO,
                &mut info as *mut _ as *mut core::ffi::c_void,
                &mut size,
            )
        };
        if got != u32::MAX && info.dwType == RIM_TYPEHID {
            let hid = unsafe { info.Anonymous.hid };
            let kind = match (hid.usUsagePage, hid.usUsage) {
                (0x01, 0x02) | (0x0C, 0x01) => "mouse",
                (0x01, 0x06) | (0x01, 0x07) => "keyboard",
                _ => "hid",
            };
            if hid.dwVendorId != 0 || hid.dwProductId != 0 {
                return (
                    hid.dwVendorId as u16,
                    hid.dwProductId as u16,
                    kind,
                );
            }
        }
        // Legacy mouse/keyboard types: resolve VID/PID from the interface name.
        let mut size_units: u32 = 0;
        let need = unsafe {
            GetRawInputDeviceInfoW(
                device,
                RIDI_DEVICENAME,
                std::ptr::null_mut(),
                &mut size_units,
            )
        };
        let chars = if need != u32::MAX && need > 0 { need } else { size_units };
        if chars > 0 && chars < 4096 {
            let mut buffer = vec![0u16; chars as usize + 1];
            let mut size_bytes = (buffer.len() * 2) as u32;
            let got = unsafe {
                GetRawInputDeviceInfoW(
                    device,
                    RIDI_DEVICENAME,
                    buffer.as_mut_ptr() as *mut core::ffi::c_void,
                    &mut size_bytes,
                )
            };
            if got != u32::MAX {
                let path = wide_string(buffer.as_ptr());
                let (vid, pid) = parse_vidpid(&path);
                if vid != 0 || pid != 0 {
                    let kind = match raw_type {
                        RIM_TYPEMOUSE => "mouse",
                        RIM_TYPEKEYBOARD => "keyboard",
                        _ => "hid",
                    };
                    return (vid, pid, kind);
                }
            }
        }
    }
    let kind = match raw_type {
        RIM_TYPEMOUSE => "mouse",
        RIM_TYPEKEYBOARD => "keyboard",
        _ => "hid",
    };
    (0, 0, kind)
}

/// Handle WM_INPUT: read only the header and record the source device's clock.
pub fn on_wm_input(lparam: LPARAM) {
    if lparam == 0 {
        return;
    }
    let raw = lparam as *mut core::ffi::c_void;
    let mut header: RAWINPUTHEADER = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    let got = unsafe {
        GetRawInputData(
            raw,
            RID_HEADER,
            &mut header as *mut _ as *mut core::ffi::c_void,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if got == u32::MAX {
        return;
    }
    let (vid, pid, kind) = identify_cached(header.hDevice, header.dwType);
    let at = now_ms();
    // Coalesce a burst from one device into one map write; a switch to another
    // device always writes immediately so per-device activity stays accurate.
    let key = pack_key(vid, pid, kind);
    let previous_key = LAST_RECORD_KEY.load(Ordering::Relaxed);
    let previous_at = LAST_RECORD_AT.load(Ordering::Relaxed);
    if key != previous_key || at.saturating_sub(previous_at) >= RECORD_EVERY_MS {
        LAST_RECORD_KEY.store(key, Ordering::Relaxed);
        LAST_RECORD_AT.store(at, Ordering::Relaxed);
        record(vid, pid, kind, at);
    }
    // Nudge the watcher out of its idle wait immediately (throttled so a stream
    // of mouse moves cannot flood the condvar). No coordinates/keys are stored.
    let last = LAST_NUDGE.load(Ordering::Relaxed);
    if at.saturating_sub(last) >= NUDGE_EVERY_MS {
        LAST_NUDGE.store(at, Ordering::Relaxed);
        crate::probe::notify_activity();
    }
}

fn record(vid: u16, pid: u16, kind: &'static str, at_ms: u64) {
    let Ok(mut map) = table().lock() else { return };
    if map.len() > 256 {
        let cutoff = at_ms.saturating_sub(300_000);
        map.retain(|_, at| *at >= cutoff);
    }
    map.insert((0, 0, kind), at_ms);
    if vid != 0 || pid != 0 {
        map.insert((vid, pid, kind), at_ms);
    }
}

fn parse_row_vidpid(vidpid: &str) -> Option<(u16, u16)> {
    let (vid, pid) = vidpid.split_once(':')?;
    Some((u16::from_str_radix(vid.trim(), 16).ok()?, u16::from_str_radix(pid.trim(), 16).ok()?))
}

/// Pure lookup used by the watcher and tests. Returns the most recent activity
/// timestamp for this device within `window_ms`, if any.
fn lookup(
    map: &HashMap<Key, u64>,
    vidpid: &str,
    conn: &str,
    device_type: &str,
    now_ms: u64,
    window_ms: u64,
) -> Option<u64> {
    let type_matches = |kind: &str| kind == device_type || kind == "hid";
    fn consider(best: &mut Option<u64>, at: u64, now_ms: u64, window_ms: u64) {
        if now_ms.saturating_sub(at) <= window_ms {
            *best = Some(best.map(|old| old.max(at)).unwrap_or(at));
        }
    }
    let mut best: Option<u64> = None;
    if let Some((vid, pid)) = parse_row_vidpid(vidpid) {
        for ((v, p, kind), at) in map {
            if *v == vid && *p == pid && type_matches(kind) {
                consider(&mut best, *at, now_ms, window_ms);
            }
        }
        // A merged Bluetooth row may still carry its receiver's VID/PID; for
        // Bluetooth rows the same vendor id + same declared type is the match.
        if conn == "bt" {
            for ((v, _, kind), at) in map {
                if *v == vid && *kind == device_type {
                    consider(&mut best, *at, now_ms, window_ms);
                }
            }
        }
    }
    if best.is_none() {
        // Fallback when the raw device identity could not be parsed: only the
        // same declared type may match (never e.g. a mouse waking a keyboard).
        for ((v, p, kind), at) in map {
            if *v == 0 && *p == 0 && *kind == device_type {
                consider(&mut best, *at, now_ms, window_ms);
            }
        }
    }
    best
}

/// Most recent Raw Input activity timestamp for a stored device row.
pub fn last_activity_ms(vidpid: &str, conn: &str, device_type: &str, window_ms: u64) -> Option<u64> {
    let now = now_ms();
    let map = table().lock().ok()?;
    lookup(&map, vidpid, conn, device_type, now, window_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usb_and_bluetooth_vidpid_forms() {
        assert_eq!(parse_vidpid(r"\\?\HID#VID_0B05&PID_1C27&MI_00#x"), (0x0B05, 0x1C27));
        assert_eq!(parse_vidpid(r"\\?\HID#{00001124}_VID&00020b05_PID&1a74#x"), (0x0B05, 0x1A74));
        assert_eq!(parse_vidpid("no ids here"), (0, 0));
    }

    #[test]
    fn exact_vidpid_matches_and_bluetooth_same_vendor_type_matches() {
        let mut map = HashMap::new();
        map.insert((0x0B05, 0x1A74, "mouse"), 10_000u64);
        map.insert((0x0B05, 0x1C27, "keyboard"), 10_000u64);
        map.insert((0, 0, "mouse"), 10_000u64);
        map.insert((0, 0, "keyboard"), 10_000u64);
        // exact BT device
        assert_eq!(lookup(&map, "0B05:1A74", "bt", "mouse", 12_000, 5_000), Some(10_000));
        // Bluetooth row merged with receiver VID/PID: same vendor + type works
        assert_eq!(lookup(&map, "0B05:1ACE", "bt", "mouse", 12_000, 5_000), Some(10_000));
        // keyboard activity never matches a mouse row
        assert_eq!(lookup(&map, "0B05:1ACE", "bt", "headset", 12_000, 5_000), None);
        // stale activity outside the window is ignored
        assert_eq!(lookup(&map, "0B05:1A74", "bt", "mouse", 20_000, 5_000), None);
    }
}
