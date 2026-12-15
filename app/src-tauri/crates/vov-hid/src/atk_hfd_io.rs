//! Live execution of the ATK HFD FF60:0061 keyboard battery query (report 0, 33 bytes).

use std::time::{Duration, Instant};

use vov_core::protocols::atk_hfd;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(row: &atk_hfd::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len != atk_hfd::REPORT_LEN || info.output_len != atk_hfd::REPORT_LEN {
        return Err("E_ATK_HFD: collection lacks the 33-byte report 0 Input/Output".to_string());
    }
    let device = hid::open(&info.path)?;
    let request = atk_hfd::request();
    if let Err(error) = device.write_report(&request) {
        device
            .set_output_report(&request)
            .map_err(|fallback| format!("E_ATK_HFD: output report failed: {error}; fallback: {fallback}"))?;
    }
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(atk_hfd::REPORT_LEN as usize, step) {
            Ok(reply) => match atk_hfd::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_ATK_HFD {}: {last}", row.name))
}
