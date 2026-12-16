//! Misiom control-interface enumeration and IOCTL battery query (Windows).
//! The official Misiom audio driver exposes `\xmosctl` under KSCATEGORY_AUDIO
//! and a vendor control interface; both are enumerated without opening them first.
use std::collections::HashMap;
use vov_core::protocols::{misiom, Reading};

pub struct Found {
    pub vid: u16,
    pub pid: u16,
    pub zh: &'static str,
    pub en: &'static str,
    pub key: String,
    pub reading: Result<Reading, String>,
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use super::*;

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;

    const AUDIO: u128 = 0x6994ad04_93ef_11d0_a3cc_00a0c9223196;
    const VENDOR_A: u128 = 0x50894fa4_9206_4a91_8728_cf6f268f271d;
    const VENDOR_B: u128 = 0x508882e4_9206_4a91_8728_cf6f268f271d;

    fn interfaces(guid_bits: u128, suffix: &str) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let guid = GUID::from_u128(guid_bits);
            let mut size: u32 = 0;
            let rc = CM_Get_Device_Interface_List_SizeW(&mut size, &guid, std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
            if rc != 0 || size <= 1 || size > 32768 { return out; }
            let mut buf = vec![0u16; size as usize + 1];
            let rc = CM_Get_Device_Interface_ListW(&guid, std::ptr::null(), buf.as_mut_ptr(), size, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
            if rc != 0 { return out; }
            let mut start = 0usize;
            while start < buf.len() {
                let mut end = start;
                while end < buf.len() && buf[end] != 0 { end += 1; }
                if end == start { break; }
                let path = String::from_utf16_lossy(&buf[start..end]);
                if path.to_ascii_lowercase().ends_with(suffix) { out.push(path); }
                start = end + 1;
            }
        }
        out
    }

    fn ids_from_path(lower: &str) -> Option<(u16, u16)> {
        let v = lower.find("vid_")?;
        let p = lower[v + 8..].find("&pid_")? + v + 8;
        let vid = u16::from_str_radix(lower.get(v + 4..v + 8)?, 16).ok()?;
        let pid = u16::from_str_radix(lower.get(p + 5..p + 9)?, 16).ok()?;
        Some((vid, pid))
    }

    fn instance_key(lower: &str) -> String {
        lower.split("\\{").next().unwrap_or(lower).to_string()
    }

    fn wide(path: &str) -> Vec<u16> {
        path.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn query_path(path: &str) -> Result<Reading, String> {
        let target = wide(path);
        let handle: HANDLE = unsafe {
            CreateFileW(target.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err("E_MISIOM: cannot open control interface".to_string());
        }
        let req = misiom::build_request();
        let mut resp = [0u8; misiom::BUFFER];
        let mut returned: u32 = 0;
        let mut result: Result<Reading, String> = Err("E_MISIOM: no valid reply".to_string());
        for attempt in 0..2 {
            resp.fill(0);
            returned = 0;
            let ok = unsafe {
                DeviceIoControl(handle, misiom::IOCTL, req.as_ptr() as *const c_void, misiom::BUFFER as u32,
                    resp.as_mut_ptr() as *mut c_void, misiom::BUFFER as u32, &mut returned, std::ptr::null_mut())
            };
            if ok == 0 {
                if attempt == 0 { std::thread::sleep(std::time::Duration::from_millis(40)); continue; }
                break;
            }
            match misiom::parse(&resp) {
                Ok(reading) => { result = Ok(reading); break; }
                Err(error) => {
                    result = Err(format!("E_MISIOM: {}", error.text()));
                    if returned >= 2 && resp[0] == 0x87 && resp[1] == 0 && attempt == 0 {
                        std::thread::sleep(std::time::Duration::from_millis(60));
                        continue;
                    }
                    break;
                }
            }
        }
        unsafe { CloseHandle(handle); }
        result
    }

    pub fn scan_windows() -> Vec<Found> {
        let mut groups: HashMap<String, ((u16, u16), Vec<String>)> = HashMap::new();
        for (guid, suffix) in [(AUDIO, "\\xmosctl"), (VENDOR_A, "\\control"), (VENDOR_B, "\\control")] {
            for path in interfaces(guid, suffix) {
                let lower = path.to_ascii_lowercase();
                let Some((vid, pid)) = ids_from_path(&lower) else { continue };
                if misiom::row_for(vid, pid).is_none() { continue; }
                let key = instance_key(&lower);
                let entry = groups.entry(key.clone()).or_insert(((vid, pid), Vec::new()));
                if !entry.1.iter().any(|p| p.eq_ignore_ascii_case(&path)) { entry.1.push(path); }
            }
        }
        let mut out = Vec::new();
        for (key, ((vid, pid), paths)) in groups {
            let Some(row) = misiom::row_for(vid, pid) else { continue };
            let mut reading = Err("E_MISIOM: control interface present but query failed".to_string());
            for path in &paths {
                match query_path(path) {
                    Ok(r) => { reading = Ok(r); break; }
                    Err(e) => reading = Err(e),
                }
            }
            out.push(Found { vid, pid, zh: row.zh, en: row.en, key: key.clone(), reading });
        }
        // Discovery must not depend on the vendor control driver being present.
        // When the O HUB / XMOS control interface is missing (not installed, old
        // firmware, or a different USB composite layout), the headset still
        // enumerates as HID with its VID:PID. Keep it visible as a recognised
        // headset with an honest dash instead of dropping it from the list.
        for info in crate::hid::list() {
            let Some(row) = misiom::row_for(info.vid, info.pid) else { continue };
            if out.iter().any(|found| found.vid == info.vid && found.pid == info.pid) {
                continue;
            }
            let key = info.key.clone();
            if out.iter().any(|found| found.key == key) {
                continue;
            }
            out.push(Found {
                vid: info.vid,
                pid: info.pid,
                zh: row.zh,
                en: row.en,
                key,
                reading: Err("E_MISIOM: control-driver interface unavailable; headset recognised with level unknown".to_string()),
            });
        }
        out
    }
}

pub fn scan() -> Vec<Found> {
    #[cfg(windows)]
    { win::scan_windows() }
    #[cfg(not(windows))]
    { Vec::new() }
}
