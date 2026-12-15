//! Live execution of the read-only HyperX Cloud Flight voltage query.
//!
//! One 20-byte output report (21 FF 05 ...) on the strict FF53/FF90:0303
//! 20-byte collection; a valid 15- or 20-byte reply is decoded by
//! `vov_core::protocols::hyperx_flight`. No other collection of the dongle is
//! opened.

use std::time::{Duration, Instant};

use vov_core::protocols::hyperx_flight as flight;
use vov_core::protocols::Reading;

use crate::hid;

const TAG: &str = "E_HYPERX_FLIGHT: ";
const REPLY_WINDOW_MS: u64 = 1000;
const DRAIN_READS: usize = 16;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !flight::eligible(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
    ) {
        return Err(format!(
            "{TAG}collection is not the 20/20-byte FF53/FF90:0303 status collection of a known Cloud Flight PID"
        ));
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(flight::REPORT_LEN);
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
    let frame = flight::request();
    if let Err(first) = device.write_report(&frame) {
        device
            .set_output_report(&frame)
            .map_err(|second| format!("{TAG}query write failed: {first}; {second}"))?;
    }
    let deadline = Instant::now() + Duration::from_millis(REPLY_WINDOW_MS);
    let mut last_error = String::from("timeout");
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => match flight::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = error.text(),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    last_error = error;
                    break;
                }
            }
        }
    }
    Err(format!("{TAG}no valid status reply: {last_error}"))
}
