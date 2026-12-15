//! Live execution of the EVision keyboard power_info query.

use std::time::Duration;

use vov_core::protocols::evision_kb;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < 32 || info.input_len < 9 {
        return Err("E_EVISION: collection has no 32-byte output / 9-byte input report".to_string());
    }
    let device = hid::open(&info.path)?;
    let out_len = (info.output_len as usize).max(32);
    let mut last_error = "E_EVISION: no reply".to_string();
    for seq in 0..2u8 {
        let frame = evision_kb::build_query(seq);
        let mut out = frame.to_vec();
        out.resize(out_len, 0);
        if let Err(error) = device.write_report(&out) {
            last_error = error;
            continue;
        }
        std::thread::sleep(Duration::from_millis(8));
        for _ in 0..5 {
            match device.read_report((info.input_len as usize).max(32), 150) {
                Ok(answer) => match evision_kb::parse(&answer, seq) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_EVISION: {}", error.text()),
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
