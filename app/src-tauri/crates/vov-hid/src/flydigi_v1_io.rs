//! Live execution of the Flydigi V1 controller query.

use std::time::{Duration, Instant};

use vov_core::protocols::flydigi_v1;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < 12 || info.output_len > 64 || info.input_len < 16 {
        return Err("E_FLYDIGI: collection is not a V1 0xEC endpoint".to_string());
    }
    let device = hid::open(&info.path)?;
    let mut req = flydigi_v1::build_query().to_vec();
    req.resize(info.output_len as usize, 0);
    let mut last_error = "E_FLYDIGI: no reply".to_string();
    for _attempt in 0..3 {
        if let Err(error) = device.write_report(&req) {
            last_error = error;
            continue;
        }
        let deadline = Instant::now() + Duration::from_millis(260);
        let mut reads = 0;
        while reads < 64 && Instant::now() < deadline {
            reads += 1;
            match device.read_report((info.input_len as usize).max(32), 35) {
                Ok(answer) => match flydigi_v1::parse(&answer) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_FLYDIGI: {}", error.text()),
                },
                Err(_) => break,
            }
        }
    }
    Err(last_error)
}
