//! Read-only Xiaomi Gaming Mouse 2 Feature query.
//! Read-only Xiaomi Mi Mouse 4 Pro unnumbered interrupt query.
use std::time::{Duration, Instant};
use vov_core::protocols::{xiaomi, xiaomi_kbd, Reading};
use crate::hid;
pub fn query_gaming2(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.feature_len < 64 { return Err("E_XIAOMI: collection has no 64-byte Feature report".to_string()); }
    let device = hid::open(&info.path)?;
    device.set_feature(&xiaomi::feature_request(info.pid)).map_err(|e| format!("E_XIAOMI: {e}"))?;
    std::thread::sleep(Duration::from_millis(120));
    let len = (info.feature_len as usize).max(64);
    let reply = device.get_feature(len).map_err(|e| format!("E_XIAOMI: {e}"))?;
    xiaomi::parse_reply(info.pid, &reply).ok_or_else(|| "E_XIAOMI: unexpected Feature 05 reply".to_string())
}

const MOUSE4PRO_WINDOW_MS: u64 = 1_000;
const MOUSE4PRO_MAX_READS: usize = 32;

/// Read-only Xiaomi Mi Mouse 4 Pro battery query (2717:50FC, MI_02, FF03:0000).
///
/// The 32-byte unnumbered report reaches Windows as a 33-byte buffer: byte 0
/// is the Report-ID 0 slot, so `input_len` and `output_len` are both 33 and
/// `write_report` must receive 33 bytes with the leading 0 (`hid::write_report`
/// and `hid::read_report` keep that slot on Win32). `parse_battery4pro` accepts
/// the 33-byte Windows buffer or the bare 32-byte payload. Level 0 means the
/// mouse is off/asleep and yields an error, never a 0% reading.
pub fn query_mouse4pro(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !xiaomi::mouse4pro_is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
        info.input_len,
        info.output_len,
        &info.input_report_ids,
        &info.output_report_ids,
    ) {
        return Err("E_XIAOMI: collection is not a Mi Mouse 4 Pro MI_02 FF03:0000 33-byte unnumbered input/output report".to_string());
    }
    let device = hid::open(&info.path)?;
    device
        .write_report(&xiaomi::mouse4pro_query())
        .map_err(|e| format!("E_XIAOMI: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(MOUSE4PRO_WINDOW_MS);
    let mut last = "no reply".to_string();
    for _ in 0..MOUSE4PRO_MAX_READS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(xiaomi::MOUSE4PRO_REPORT_LEN as usize, step) {
            Ok(reply) => match xiaomi::parse_battery4pro(&reply) {
                Some(reading) => return Ok(reading),
                None => {
                    last = "unexpected Mi Mouse 4 Pro reply (echo/off/level out of range)".to_string();
                }
            },
            Err(error) => last = error,
        }
    }
    Err(format!(
        "E_XIAOMI: no valid Mi Mouse 4 Pro battery reply within {MOUSE4PRO_WINDOW_MS} ms: {last}"
    ))
}

const MK84_WINDOW_MS: u64 = 800;
const MK84_MAX_READS: usize = 16;

/// Read-only Xiaomi MK84 battery query (320F:00AA/00AB, FF1C:0092, Report 4).
///
/// Sends only the documented `00 00 16` query padded to 63/31 bytes (plus the
/// Report-ID 4 slot) and waits for a reply carrying the same report id, the
/// 0x16 command at payload byte 2, chargeState at payload byte 4 and level at
/// payload byte 5. Level 0 is not a reading (never shown as 0%).
pub fn query_mk84(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !xiaomi_kbd::is_candidate(
        info.vid, info.pid, info.usage_page, info.usage,
        info.input_len, info.output_len,
        &info.input_report_ids, &info.output_report_ids,
    ) {
        return Err("E_XIAOMI: collection is not a Xiaomi MK84 FF1C:0092 Report-4 collection".to_string());
    }
    let frame = xiaomi_kbd::build_query(info.pid)
        .ok_or_else(|| "E_XIAOMI: unknown MK84 product id".to_string())?;
    let device = hid::open(&info.path)?;
    device.write_report(&frame).map_err(|e| format!("E_XIAOMI: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(MK84_WINDOW_MS);
    let need = xiaomi_kbd::report_len(info.pid) as usize;
    let mut last = "no reply".to_string();
    for _ in 0..MK84_MAX_READS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { break; }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report((info.input_len as usize).max(need), step) {
            Ok(reply) => match xiaomi_kbd::parse_reply(info.pid, &reply) {
                Some(reading) => return Ok(reading),
                None => last = "unexpected Xiaomi MK84 reply".to_string(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_XIAOMI: no valid Xiaomi MK84 battery reply within {MK84_WINDOW_MS} ms: {last}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info4pro(path: &str, pid: u16, page: u16, usage: u16, input: u16, output: u16) -> DeviceInfo {
        DeviceInfo {
            path: path.to_string(),
            key: "group-a".to_string(),
            vid: xiaomi::VID,
            pid,
            product: "Xiaomi Mi Mouse 4 Pro".to_string(),
            usage_page: page,
            usage,
            input_len: input,
            output_len: output,
            feature_len: 0,
            input_report_ids: vec![0],
            output_report_ids: vec![0],
        }
    }

    #[test]
    fn mouse4pro_guard_refuses_wrong_collection_before_opening() {
        let path = "hid#vid_2717&pid_50fc&mi_02&0000";
        assert_eq!(hid::interface_number(path), Some(2));
        let bad = [
            info4pro("hid#vid_2717&pid_50fd&mi_02&0000", 0x50FD, xiaomi::MOUSE4PRO_PAGE, 0, 33, 33),
            info4pro("hid#vid_2717&pid_50fc&mi_03&0000", xiaomi::PID_MOUSE4PRO, xiaomi::MOUSE4PRO_PAGE, 0, 33, 33),
            info4pro("hid#vid_2717&pid_50fc&col01#0000", xiaomi::PID_MOUSE4PRO, xiaomi::MOUSE4PRO_PAGE, 0, 33, 33),
            info4pro(path, xiaomi::PID_MOUSE4PRO, xiaomi::MOUSE4PRO_PAGE, 1, 33, 33),
            info4pro(path, xiaomi::PID_MOUSE4PRO, 0xFFEF, 0, 33, 33),
            info4pro(path, xiaomi::PID_MOUSE4PRO, xiaomi::MOUSE4PRO_PAGE, 0, 32, 33),
            info4pro(path, xiaomi::PID_MOUSE4PRO, xiaomi::MOUSE4PRO_PAGE, 0, 33, 32),
        ];
        for (index, info) in bad.iter().enumerate() {
            let error = query_mouse4pro(info).unwrap_err();
            assert!(error.starts_with("E_XIAOMI:"), "case {index}: {error}");
            assert!(!error.contains("E_HID"), "case {index} opened before the guard: {error}");
        }
    }
}
