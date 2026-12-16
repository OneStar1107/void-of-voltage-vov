//! Live execution of the XIBERIA / CROCIRIS X7 series AA 12 battery query.

use std::time::Duration;

use vov_core::protocols::{crociris_x7, Reading};

use crate::hid;

/// Read the battery once from the exact FF0A:0001 vendor collection.
///
/// The collection is opened read/write only because the query has to be written;
/// the only bytes ever sent are the documented `AA 12` read-only request. The
/// receiver may push other input frames between the query and its reply, so up
/// to six reports are inspected per attempt and the query is retried once.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let Some(row) = crociris_x7::row_for(info.pid) else {
        return Err("E_CROCIRIS: not a documented X7-series product id".to_string());
    };
    if !crociris_x7::eligible(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
    ) {
        return Err("E_CROCIRIS: collection is not the FF0A:0001 64-byte command channel".to_string());
    }
    let device = hid::open(&info.path)?;
    let request = crociris_x7::build_query(info.output_len);
    let read_len = (info.input_len as usize).max(crociris_x7::PAYLOAD_LEN);
    let mut last_error = "E_CROCIRIS: no reply".to_string();
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(30));
        }
        let sent = device
            .write_report(&request)
            .or_else(|_| device.set_output_report(&request));
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        std::thread::sleep(Duration::from_millis(12));
        for _ in 0..6 {
            match device.read_report(read_len, 220) {
                Ok(answer) => match crociris_x7::parse_answer(&answer, row.wireless) {
                    Ok(reading) => return Ok(reading),
                    Err(error @ vov_core::protocols::Error::NoReading(_)) => {
                        // A well-formed reply saying the receiver is unlinked or the
                        // percentage is 0 is an offline answer, not a timeout; one
                        // retry is allowed, then report it rather than inventing 0%.
                        last_error = format!("E_CROCIRIS: {}", error.text());
                        break;
                    }
                    Err(error) => last_error = format!("E_CROCIRIS: {}", error.text()),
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
