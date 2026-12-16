//! Live execution of the Corsair Void family (Void / Void Pro / Void Elite /
//! HS70, FFC5:0001) read-only `C9 64` status request.
//!
//! The documented request is a zero-padded output report beginning `C9 64`;
//! 公开协议资料 also tries a `00 C9 64` report-id-0 form when the plain form is
//! refused. Both are the same read-only status ask. Nothing else is sent.

use std::time::{Duration, Instant};

use vov_core::protocols::corsair_void_elite::{self as ve, Row};
use vov_core::protocols::Reading;

use crate::hid;

const REPLY_WINDOW_MS: u64 = 900;
const DRAIN_READS: usize = 8;

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

fn send_frame(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(write_error) => match device.set_output_report(frame) {
            Ok(()) => Ok(()),
            Err(control_error) => Err(format!("{write_error}; {control_error}")),
        },
    }
}

fn wait_for_reply(
    device: &hid::Device,
    read_len: usize,
    wait: Duration,
) -> Result<Reading, String> {
    let deadline = Instant::now() + wait;
    let mut last_error = "E_CORSAIR_VOID_ELITE: no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(last_error);
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => match ve::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = format!("E_CORSAIR_VOID_ELITE: {}", error.text()),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
}

fn try_query(
    device: &hid::Device,
    frame: &[u8],
    read_len: usize,
    last_error: &mut String,
) -> Option<Reading> {
    if let Err(error) = send_frame(device, frame) {
        *last_error = error;
        return None;
    }
    match wait_for_reply(device, read_len, Duration::from_millis(REPLY_WINDOW_MS)) {
        Ok(reading) => Some(reading),
        Err(error) => {
            *last_error = error;
            None
        }
    }
}

/// Query one exact FFC5:0001 Corsair Void family collection. Only `C9 64`
/// (padded, then 公开协议资料' `00 C9 64` fallback) is sent; status 0 / offline /
/// 0% / out-of-range replies fail so the caller keeps the row with battery None.
pub fn query(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < ve::MIN_OUTPUT_LEN
        || info.input_len < ve::MIN_INPUT_LEN
        || !ve::row_matches(row, info.vid, info.pid, info.usage_page, info.usage, &info.product)
    {
        return Err("E_CORSAIR_VOID_ELITE: not a Corsair Void family FFC5:0001 collection".to_string());
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(64);
    drain_stale(&device, read_len);
    let mut last_error = "E_CORSAIR_VOID_ELITE: no reply".to_string();
    let frame = ve::request(info.output_len);
    if let Some(reading) = try_query(&device, &frame, read_len, &mut last_error) {
        return Ok(reading);
    }
    if let Some(frame) = ve::prefixed_request(info.output_len) {
        if let Some(reading) = try_query(&device, &frame, read_len, &mut last_error) {
            return Ok(reading);
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> hid::DeviceInfo {
        hid::DeviceInfo {
            vid: ve::VID,
            pid: 0x0A55,
            usage_page: ve::PAGE,
            usage: ve::USAGE,
            output_len: 64,
            input_len: 64,
            product: "CORSAIR VOID ELITE Wireless".to_string(),
            ..hid::DeviceInfo::default()
        }
    }

    #[test]
    fn wrong_collection_or_product_is_refused_before_any_open() {
        let row = ve::ROWS.iter().find(|row| row.pid == 0x0A55).unwrap();
        let mut info = candidate();
        info.vid = 0x1038;
        assert!(query(row, &info).unwrap_err().contains("not a Corsair Void family"));
        let mut info = candidate();
        info.pid = 0xFFFF;
        assert!(query(row, &info).unwrap_err().contains("not a Corsair Void family"));
        let mut info = candidate();
        info.usage_page = 0xFF42;
        assert!(query(row, &info).unwrap_err().contains("not a Corsair Void family"));
        let mut info = candidate();
        info.product = "Some Other Headset".to_string();
        assert!(query(row, &info).unwrap_err().contains("not a Corsair Void family"));
        let mut info = candidate();
        info.output_len = 1;
        assert!(query(row, &info).unwrap_err().contains("not a Corsair Void family"));
        let mut info = candidate();
        info.input_len = 4;
        assert!(query(row, &info).unwrap_err().contains("not a Corsair Void family"));
    }
}
