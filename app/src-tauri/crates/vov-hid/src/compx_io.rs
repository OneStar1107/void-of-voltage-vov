//! Live execution of the CompX 17-byte protocol.

use std::time::Duration;

use vov_core::protocols::compx;
use vov_core::protocols::Reading;

use crate::hid;

/// Send the 17-byte 08 04 query (padded to the collection's output report
/// length) and read the device's 17-byte answer. Read-only: the query is a
/// documented status request, nothing else is written.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len < 17 || info.output_len < 17 {
        return Err("E_COMPX: collection has no 17-byte input/output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let query = compx::build_query();
    let out_len = (info.output_len as usize).max(query.len());
    let mut frame = query.to_vec();
    frame.resize(out_len, 0);
    let mut last_error = "E_COMPX: no reply".to_string();
    // WriteFile (interrupt OUT) first, then the control-transfer form; some
    // firmwares accept only one of the two. Each attempt sends the SAME query.
    for method in 0..2 {
        let sent = if method == 0 {
            device.write_report(&frame)
        } else {
            device.set_output_report(&frame)
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        std::thread::sleep(Duration::from_millis(8));
        for _ in 0..4 {
            match device.read_report((info.input_len as usize).max(17), 140) {
                Ok(answer) => match compx::parse(&answer) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_COMPX: {}", error.text()),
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
