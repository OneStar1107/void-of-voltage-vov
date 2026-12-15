//! Live execution of the Corsair Bragi / Slipstream 65-byte GET query.
//!
//! Only the read-only GET battery property (0x0F) is ever sent. The primary
//! 65-byte frame is `00 09 02 0F ...`; if the collection refuses it or stays
//! silent, the family's documented prefixed form `00 02 09 02 0F ...` is tried.
//! No SET property, software-mode switch or charge-property query is sent.

use std::time::{Duration, Instant};

use vov_core::protocols::corsair_bragi::{self as cb, FrameStyle, Row};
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

fn wait_for_reply(
    device: &hid::Device,
    read_len: usize,
    wait: Duration,
) -> Result<Reading, String> {
    let deadline = Instant::now() + wait;
    let mut last_error = "E_CORSAIR_BRAGI: no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(last_error);
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => match cb::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = format!("E_CORSAIR_BRAGI: {}", error.text()),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
}

/// Query one exact Corsair Bragi collection. Returns a battery reading with
/// `charging: None` (property 0x10 is not proven for these PIDs).
pub fn query(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < cb::OUTPUT_LEN
        || info.input_len < 5
        || !cb::row_matches(row, info.vid, info.pid, info.usage_page, info.usage, &info.product)
    {
        return Err("E_CORSAIR_BRAGI: not a Corsair Bragi 65-byte FF42:0001 collection".to_string());
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(64);
    drain_stale(&device, read_len);
    let mut last_error = "E_CORSAIR_BRAGI: no reply".to_string();
    for style in [FrameStyle::Routed, FrameStyle::Prefixed] {
        let frame = cb::request(style);
        let sent = match device.write_report(&frame) {
            Ok(()) => Ok(()),
            Err(write_error) => match device.set_output_report(&frame) {
                Ok(()) => Ok(()),
                Err(control_error) => Err(format!("{write_error}; {control_error}")),
            },
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        match wait_for_reply(&device, read_len, Duration::from_millis(REPLY_WINDOW_MS)) {
            Ok(reading) => return Ok(reading),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
