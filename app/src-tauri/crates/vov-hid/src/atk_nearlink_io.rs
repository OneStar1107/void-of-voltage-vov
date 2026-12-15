//! Live execution of the ATK NearLink FFB2:0001 power_info 0x1A query.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use vov_core::protocols::atk_nearlink;
use vov_core::protocols::Reading;

use crate::hid;

static SEQUENCE: AtomicU8 = AtomicU8::new(0);

fn next_sequence() -> u8 {
    SEQUENCE.fetch_add(1, Ordering::Relaxed) % 0xFE + 1
}

pub fn query(row: &atk_nearlink::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len != atk_nearlink::REPORT_LEN || info.output_len != atk_nearlink::REPORT_LEN {
        return Err("E_ATK_NEARLINK: collection lacks the 64-byte Input/Output reports".to_string());
    }
    let device = hid::open(&info.path)?;
    for _ in 0..4 {
        if device.read_report(atk_nearlink::REPORT_LEN as usize, 1).is_err() {
            break;
        }
    }
    let seq = next_sequence();
    let request = atk_nearlink::request(row.report_id, seq);
    if let Err(error) = device.write_report(&request) {
        device
            .set_output_report(&request)
            .map_err(|fallback| format!("E_ATK_NEARLINK: output report failed: {error}; fallback: {fallback}"))?;
    }
    let deadline = Instant::now() + Duration::from_millis(350);
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(atk_nearlink::REPORT_LEN as usize, step) {
            Ok(reply) => match atk_nearlink::parse(&reply, row.report_id, seq) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_ATK_NEARLINK {}: {last}", row.name))
}
