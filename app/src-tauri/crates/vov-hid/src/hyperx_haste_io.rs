//! Live execution of the read-only HyperX Pulsefire Haste Wireless query.
//!
//! One 65-byte unnumbered output report (00 51 ...) on FF00:0001; the reply is
//! a 65-byte report with the same report id 0x00. Only the wireless 028E dongle
//! or the 048E cable collection admitted by the core module is opened.

use std::time::{Duration, Instant};

use vov_core::protocols::hyperx_haste as haste;
use vov_core::protocols::Reading;

use crate::hid;

const TAG: &str = "E_HYPERX_HASTE1: ";
const REPLY_WINDOW_MS: u64 = 600;
const DRAIN_READS: usize = 16;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !haste::eligible(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
    ) {
        return Err(format!(
            "{TAG}collection is not the 65/65-byte FF00:0001 collection of 03F0:028E or 03F0:048E"
        ));
    }
    let device = hid::open(&info.path)?;
    let read_len = info.input_len as usize;
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
    let frame = haste::request();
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
            Ok(reply) => match haste::parse(&reply) {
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
