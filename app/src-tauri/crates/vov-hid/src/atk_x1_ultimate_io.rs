//! Live ATK X1 Ultimate 17-byte report 0x08/0x04 battery query.
use std::time::{Duration, Instant};
use vov_core::protocols::{atk_x1_ultimate as x1, Reading};
use crate::hid;

pub fn query(row: &x1::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len != x1::REPORT_LEN || info.output_len != x1::REPORT_LEN {
        return Err("E_ATK_X1: collection lacks the 17-byte reports".to_string());
    }
    let device = hid::open(&info.path)?;
    for _ in 0..16 {
        if device.read_report(x1::REPORT_LEN as usize, 1).is_err() { break; }
    }
    let req = x1::request();
    device.write_report(&req).or_else(|_| device.set_output_report(&req))
        .map_err(|e| format!("E_ATK_X1: write failed: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(450);
    let mut last = "no reply".to_string();
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(x1::REPORT_LEN as usize, step) {
            Ok(raw) => match x1::parse(&raw) {
                Ok(reading) => return Ok(Reading::new(reading.battery, reading.charging,
                    format!("{} 17-byte report 08/04: {}", row.name, reading.note))),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_ATK_X1 {}: {last}", row.name))
}
