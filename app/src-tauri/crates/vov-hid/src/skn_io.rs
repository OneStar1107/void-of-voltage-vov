//! Live read of the SKN Ultra-Link 8K family (B3 06 query, 600 ms window).

use std::time::{Duration, Instant};

use vov_core::protocols::skn;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(row: &skn::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    let out_len = info.output_len as usize;
    if out_len < 64 {
        return Err("E_SKN: collection has no 64-byte output report".to_string());
    }
    let device = hid::open(&info.path)?;
    // HID writes must equal OutputReportByteLength; only the documented 64-byte
    // request is filled, every padding byte stays zero.
    let mut frame = vec![0u8; out_len];
    frame[..64].copy_from_slice(&skn::request());
    let read_len = (info.input_len as usize).max(21);
    let mut last_error = format!("E_SKN: {} did not answer", row.name);
    for method in 0..2 {
        let sent = if method == 0 { device.write_report(&frame) } else { device.set_output_report(&frame) };
        if let Err(error) = sent { last_error = error; continue; }
        let deadline = Instant::now() + Duration::from_millis(650);
        while Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            let step = left.as_millis().clamp(20, 120) as u32;
            match device.read_report(read_len, step) {
                Ok(reply) => match skn::parse(&reply) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_SKN: {}", error.text()),
                },
                Err(error) => last_error = error,
            }
        }
    }
    Err(last_error)
}
