//! Live execution of the Corsair Legacy NXP wireless mouse status request.
//!
//! Only the single read-only 64-byte `0E 50 ...` ask is sent. 公开协议资料 bounds
//! the query to three tries of 180 ms; here each try waits up to 350 ms for
//! Windows HID latency. No write property, reset, lighting, polling or
//! firmware command is ever issued.

use std::time::{Duration, Instant};

use vov_core::protocols::corsair_legacy_nxp as nxp;
use vov_core::protocols::Reading;

use crate::hid;

const ATTEMPTS: usize = 3;
const REPLY_WINDOW_MS: u64 = 350;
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

fn wait_for_reply(device: &hid::Device, read_len: usize) -> Result<Reading, String> {
    let deadline = Instant::now() + Duration::from_millis(REPLY_WINDOW_MS);
    let mut last_error = "E_CORSAIR_LEGACY_NXP: no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(last_error);
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => match nxp::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = format!("E_CORSAIR_LEGACY_NXP: {}", error.text()),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
}

/// Query one guarded Legacy NXP collection (actual PID 0xFFFF, FFC0:0000,
/// 64-byte output, non-empty Corsair mouse product string). Bounded 3 tries.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < nxp::OUTPUT_LEN
        || info.input_len < nxp::MIN_INPUT_LEN
        || !nxp::row_matches(info.vid, info.pid, info.usage_page, info.usage, &info.product)
    {
        return Err("E_CORSAIR_LEGACY_NXP: not a guarded Corsair Legacy NXP FFC0:0000 collection".to_string());
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(64);
    drain_stale(&device, read_len);
    let frame = nxp::request();
    let mut last_error = "E_CORSAIR_LEGACY_NXP: no reply".to_string();
    for _ in 0..ATTEMPTS {
        if let Err(error) = send_frame(&device, &frame) {
            last_error = error;
            continue;
        }
        match wait_for_reply(&device, read_len) {
            Ok(reading) => return Ok(reading),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> hid::DeviceInfo {
        hid::DeviceInfo {
            vid: nxp::VID,
            pid: nxp::PID,
            usage_page: nxp::PAGE,
            usage: nxp::USAGE,
            output_len: 64,
            input_len: 64,
            product: "Corsair Gaming Mouse".to_string(),
            ..hid::DeviceInfo::default()
        }
    }

    #[test]
    fn wildcard_pid_without_the_corsair_product_guard_is_refused_before_open() {
        let mut info = candidate();
        info.product = String::new();
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
        let mut info = candidate();
        info.product = "Wireless Receiver".to_string();
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
        let mut info = candidate();
        info.product = "Corsair Void Elite Wireless".to_string();
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
        let mut info = candidate();
        info.pid = 0x1B7F;
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
        let mut info = candidate();
        info.usage_page = 0xFF42;
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
        let mut info = candidate();
        info.output_len = 63;
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
        let mut info = candidate();
        info.input_len = 6;
        assert!(query(&info).unwrap_err().contains("not a guarded Corsair Legacy NXP"));
    }
}
