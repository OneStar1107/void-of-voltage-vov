//! Live execution of the Airoha RACE GET_BATTERY query.

use std::time::Duration;

use vov_core::protocols::race;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(info: &hid::DeviceInfo, behind_receiver: bool) -> Result<Reading, String> {
    if info.output_len < 62 || info.input_len < 13 {
        return Err("E_RACE: collection has no 62-byte output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let mut out = race::build_query(behind_receiver);
    let out_len = (info.output_len as usize).max(out.len());
    out.resize(out_len, 0);
    let mut last_error = "E_RACE: no reply".to_string();
    for method in 0..2 {
        let sent = if method == 0 {
            device.write_report(&out)
        } else {
            device.set_output_report(&out)
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        std::thread::sleep(Duration::from_millis(10));
        for _ in 0..4 {
            match device.read_report((info.input_len as usize).max(62), 180) {
                Ok(answer) => match race::parse(&answer) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_RACE: {}", error.text()),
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
