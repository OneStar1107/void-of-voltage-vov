//! Live read-only battery query for the KZZI K20 2.4G receiver (258A:017D).

use std::time::{Duration, Instant};

use vov_core::protocols::kzzi_kb;
use vov_core::protocols::Reading;

use crate::hid;

fn exchange(device: &hid::Device, frame: &[u8; 20], wait_ms: u64) -> Result<Reading, String> {
    let mut last_error = "E_KZZI: no reply".to_string();
    for attempt in 0..2 {
        let sent = if attempt == 0 {
            device.write_report(frame)
        } else {
            device.set_output_report(frame)
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        let deadline = Instant::now() + Duration::from_millis(wait_ms);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let step = left.as_millis().clamp(20, 110) as u32;
            match device.read_report(kzzi_kb::REPORT_LEN, step) {
                Ok(reply) => match kzzi_kb::parse(&reply) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_KZZI: {}", error.text()),
                },
                Err(error) => {
                    last_error = error;
                    break;
                }
            }
        }
    }
    Err(last_error)
}

/// Send only the documented read-only battery frames. Identity is not needed:
/// the exact VID:PID row already names the K20 and no other 258A device is
/// admitted by this reader.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !kzzi_kb::admit(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
    ) {
        return Err("E_KZZI: collection is not the K20 2.4G receiver".to_string());
    }
    let device = hid::open(&info.path)?;
    let mut last_error = "E_KZZI: no battery reply".to_string();
    for frame in [kzzi_kb::battery_query(), kzzi_kb::alternate_query()] {
        match exchange(&device, &frame, 900) {
            Ok(reading) => return Ok(reading),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
