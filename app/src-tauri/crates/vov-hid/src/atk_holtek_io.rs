//! Live execution of the ATK Holtek FF10:0001 Feature 0 GET_CONFIG query.

use std::time::{Duration, Instant};

use vov_core::protocols::atk_holtek;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(row: &atk_holtek::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.feature_len != atk_holtek::FEATURE_LEN
        || info.input_len < atk_holtek::MIN_INPUT_LEN
        || info.input_len > atk_holtek::MAX_INPUT_LEN
    {
        return Err("E_ATK_HOLTEK: collection lacks the 9-byte Feature 0 or 10+ byte Input 0 report".to_string());
    }
    let device = hid::open(&info.path)?;
    // Drop stale queued frames before asking, so an old reading cannot be attributed to this query.
    for _ in 0..16 {
        if device.read_report(info.input_len as usize, 1).is_err() {
            break;
        }
    }
    device.set_feature(&atk_holtek::feature_request())
        .map_err(|error| format!("E_ATK_HOLTEK: Feature GET_CONFIG failed: {error}"))?;
    let deadline = Instant::now() + Duration::from_millis(1200);
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(info.input_len as usize, step) {
            Ok(reply) => {
                let Some(payload) = atk_holtek::payload(&reply, info.input_len) else {
                    last = format!("unexpected report length {}", reply.len());
                    continue;
                };
                match atk_holtek::parse_payload(payload) {
                    Ok(outcome) => match atk_holtek::to_reading(outcome) {
                        Ok(reading) => return Ok(reading),
                        Err(error) => return Err(format!("E_ATK_HOLTEK {}: {error}", row.name)),
                    },
                    Err(error) => last = error.text(),
                }
            }
            Err(error) => last = error,
        }
    }
    Err(format!("E_ATK_HOLTEK {}: {last}", row.name))
}
