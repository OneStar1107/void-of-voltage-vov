//! Read-only transport for the JIELI TLV audio receiver status query.

use std::time::Duration;

use vov_core::protocols::{jieli, Reading};
use crate::hid;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < 64 || info.input_len < 14 {
        return Err("E_JIELI: collection has no 64-byte vendor output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let frame = jieli::build_query(1, 0x11, 0x01);
    let write_len = if info.output_len >= 65 { 65 } else { 64 };
    device.write_report(&frame[..write_len])?;
    let read_len = (info.input_len as usize).max(64);
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(120));
        let Ok(reply) = device.read_report(read_len, 120) else {
            continue;
        };
        if let Ok(reading) = jieli::parse_status(&reply, 1) {
            return Ok(reading);
        }
    }
    Err("E_JIELI: no valid type-0x01 TLV reply".to_string())
}
