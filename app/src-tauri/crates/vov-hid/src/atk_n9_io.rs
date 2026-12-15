//! Live execution of the ATK N9 V2 headset Bolutek FF90:0001 query
//! (`55 65 01`, 64-byte interrupt OUT report, 1000 ms reply window).

use std::time::{Duration, Instant};

use vov_core::protocols::{atk_n9, Error, Reading};

use crate::hid;

pub fn query(row: &atk_n9::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len != atk_n9::OUTPUT_LEN
        || !(atk_n9::MIN_INPUT_LEN..=atk_n9::MAX_INPUT_LEN).contains(&info.input_len)
    {
        return Err("E_ATK_N9: collection lacks Output 64 or Input 22..=64 bytes".to_string());
    }
    if !atk_n9::descriptors_proven(&info.input_report_ids, &info.output_report_ids) {
        return Err("E_ATK_N9: report 0x55 input/output is not proven by the HID descriptor".to_string());
    }
    let input_len = info.input_len as usize;
    let device = hid::open(&info.path)?;
    // Drop stale queued frames before asking, so an old reading is not attributed to this query.
    for _ in 0..16 {
        if device.read_report(input_len, 1).is_err() {
            break;
        }
    }
    let request = atk_n9::request();
    // Per Voltide's captured dongle this collection accepts interrupt OUT only;
    // HidD_SetOutputReport fails with ERROR_INVALID_FUNCTION. Send one query, no write retries.
    device
        .write_report(&request)
        .map_err(|error| format!("E_ATK_N9 {}: query write failed: {error}", row.name))?;
    let deadline = Instant::now() + Duration::from_millis(1000);
    let mut last = "no reply".to_string();
    let mut reads = 0;
    while reads < 32 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        reads += 1;
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(input_len, step) {
            Ok(reply) => {
                if reply.len() != input_len {
                    last = format!("reply length {} != proven Input {}", reply.len(), input_len);
                    continue;
                }
                if atk_n9::no_reading_reply(&reply) {
                    return Err(format!("E_ATK_N9 {}: headset off/offline event", row.name));
                }
                match atk_n9::parse(&reply) {
                    Ok(reading) => return Ok(reading),
                    Err(Error::NoReading(detail)) => {
                        return Err(format!("E_ATK_N9 {}: {detail}", row.name));
                    }
                    Err(error) => last = error.text(),
                }
            }
            Err(error) => {
                last = error;
                break;
            }
        }
    }
    Err(format!("E_ATK_N9 {}: {last}", row.name))
}

