//! Live execution of the YJX-CHIP 2.4G / USB mouse battery query.
//!
//! Read-only: only the documented 0x30 battery status request is written to
//! the FF01:0010 vendor collection. A dongle whose mouse is asleep or off
//! answers with level 0 or stays silent; that is reported as an error so the
//! store keeps the last known reading and greys it, never as a 0 % value.

use std::time::Duration;

use vov_core::protocols::{yjx_mouse, Reading};

use crate::hid;

/// Query the FF01:0010 vendor collection once. Three documented query
/// encodings of the same 0x30 command are tried in order until a valid
/// AA 30 reply arrives.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !yjx_mouse::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
    ) {
        return Err("E_YJX: collection is not the A8A4/A8A5 FF01:0010 YJX mouse channel".to_string());
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(yjx_mouse::PAYLOAD_LEN);
    let mut last_error = "E_YJX: no reply".to_string();
    for variant in 0..yjx_mouse::QUERY_VARIANTS.len() {
        if variant > 0 {
            std::thread::sleep(Duration::from_millis(30));
        }
        let request = yjx_mouse::build_query(info.output_len, variant);
        let sent = device
            .write_report(&request)
            .or_else(|_| device.set_output_report(&request));
        if let Err(error) = sent {
            last_error = format!("E_YJX: {error}");
            continue;
        }
        std::thread::sleep(Duration::from_millis(12));
        for _ in 0..6 {
            match device.read_report(read_len, 110) {
                Ok(answer) => match yjx_mouse::parse_answer(&answer) {
                    Ok(reading) => return Ok(reading),
                    Err(error @ vov_core::protocols::Error::NoReading(_)) => {
                        // A well-formed AA 30 answer with level 0 proves the
                        // dongle sees the mouse as asleep/off; more queries
                        // cannot improve that, so stop and keep the old value.
                        return Err(format!("E_YJX: {}", error.text()));
                    }
                    Err(error) => last_error = format!("E_YJX: {}", error.text()),
                },
                Err(error) => {
                    last_error = format!("E_YJX: {error}");
                    break;
                }
            }
        }
    }
    Err(last_error)
}
