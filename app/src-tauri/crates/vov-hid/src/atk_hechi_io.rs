//! Live execution of the ATK HECI/ HECHI FFA0:0002 report 0x0B mouse query.

use std::time::{Duration, Instant};

use vov_core::protocols::atk_hechi;
use vov_core::protocols::{Error, Reading};

use crate::hid;

pub fn query(row: &atk_hechi::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len != atk_hechi::REPORT_LEN || info.output_len != atk_hechi::REPORT_LEN {
        return Err("E_ATK_HECHI: collection lacks the 64-byte report 0x0B Input/Output".to_string());
    }
    let device = hid::open(&info.path)?;
    let request = atk_hechi::request();
    if let Err(error) = device.write_report(&request) {
        device
            .set_output_report(&request)
            .map_err(|fallback| format!("E_ATK_HECHI: output report failed: {error}; fallback: {fallback}"))?;
    }
    let deadline = Instant::now() + Duration::from_millis(1000);
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(atk_hechi::REPORT_LEN as usize, step) {
            Ok(reply) => match atk_hechi::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(Error::NoReading(_)) => return Err(format!("E_ATK_HECHI {}: mouse offline/asleep", row.name)),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_ATK_HECHI {}: {last}", row.name))
}
