//! Live execution of the read-only HyperX Cloud III S battery query.
//!
//! Windows splits the dongle's interface 3 into several collections. The
//! request (64-byte output report 0x0C) is offered first to collections that
//! declare output report 0x0C (vendor pages first, as the reference reader
//! does); the reply is read from every collection of the same physical dongle
//! that can carry input report 0x0C, because it need not arrive on the one
//! that accepted the write. Only report 0x06 (battery) is ever requested.
//! Octans' 0x48 charging query is not sent.

use std::time::{Duration, Instant};

use vov_core::protocols::hyperx_cloud3s as c3;
use vov_core::protocols::Reading;

use crate::hid;

const TAG: &str = "E_HYPERX_CLOUD3S: ";
const READ_WINDOW_MS: u64 = 1000;
const READ_STEP_MS: u32 = 12;
const MAX_ROUNDS: usize = 400;

fn can_write(info: &hid::DeviceInfo) -> bool {
    info.output_len as usize == c3::REPORT_LEN
        && (info.output_report_ids.is_empty() || info.output_report_ids.contains(&c3::REPORT_ID))
}

fn can_read(info: &hid::DeviceInfo) -> bool {
    info.input_len as usize >= c3::REPORT_LEN
        && (info.input_report_ids.is_empty()
            || info.input_report_ids.contains(&c3::REPORT_ID)
            || (info.usage_page == c3::PAGE && info.usage == c3::USAGE))
}

/// Query one Cloud III S dongle given all collections of that physical device.
/// The caller has already established that exactly one strictly admitted
/// 01C0:0001 64/64-byte primary collection exists in `group`.
pub fn query(group: &[&hid::DeviceInfo]) -> Result<Reading, String> {
    let mut opened: Vec<(hid::Device, &hid::DeviceInfo)> = Vec::new();
    let mut last_open_error = String::new();
    for info in group {
        if !can_write(info) && !can_read(info) {
            continue;
        }
        match hid::open(&info.path) {
            Ok(device) => opened.push((device, info)),
            Err(error) => last_open_error = error,
        }
    }
    if opened.is_empty() {
        return Err(format!(
            "{TAG}cannot open any 64-byte collection of the dongle: {last_open_error}"
        ));
    }
    let mut order: Vec<usize> = (0..opened.len()).collect();
    order.sort_by_key(|&index| {
        if opened[index].1.usage_page >= 0xFF00 {
            0usize
        } else {
            1usize
        }
    });
    let frame = c3::request();
    let mut accepted = false;
    let mut last_write_error = String::new();
    for index in order {
        let info = opened[index].1;
        if !can_write(info) {
            continue;
        }
        let sent = opened[index].0.write_report(&frame).or_else(|first| {
            opened[index]
                .0
                .set_output_report(&frame)
                .map_err(|second| format!("{first}; {second}"))
        });
        match sent {
            Ok(()) => {
                accepted = true;
                break;
            }
            Err(error) => last_write_error = error,
        }
    }
    if !accepted {
        return Err(format!(
            "{TAG}no collection accepted output report 0x0C: {last_write_error}"
        ));
    }
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    let mut last_error = String::from("timeout");
    for _ in 0..MAX_ROUNDS {
        if Instant::now() >= deadline {
            break;
        }
        for (device, info) in &opened {
            if !can_read(info) {
                continue;
            }
            let read_len = (info.input_len as usize).max(c3::REPORT_LEN);
            match device.read_report(read_len, READ_STEP_MS) {
                Ok(reply) => match c3::parse(&reply) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = error.text(),
                },
                Err(error) => {
                    if !error.contains("did not answer") {
                        last_error = error;
                    }
                }
            }
        }
    }
    Err(format!("{TAG}no valid 0x0C battery reply: {last_error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(page: u16, usage: u16, input_len: u16, output_len: u16) -> hid::DeviceInfo {
        hid::DeviceInfo {
            vid: c3::VID,
            pid: 0x02CC,
            usage_page: page,
            usage,
            input_len,
            output_len,
            ..Default::default()
        }
    }

    #[test]
    fn write_and_read_candidates_require_declared_report_id_or_documented_primary() {
        let primary = collection(c3::PAGE, c3::USAGE, 64, 64);
        assert!(can_write(&primary));
        assert!(can_read(&primary));
        let mut sibling = collection(0xFF00, 0x0001, 64, 64);
        sibling.output_report_ids = vec![0x02];
        sibling.input_report_ids = vec![0x02];
        assert!(!can_write(&sibling), "a collection that declares another report id must not be written");
        assert!(!can_read(&sibling));
        sibling.output_report_ids = vec![0x02, c3::REPORT_ID];
        sibling.input_report_ids = vec![0x02, c3::REPORT_ID];
        assert!(can_write(&sibling));
        assert!(can_read(&sibling));
        let short = collection(0xFF00, 0x0001, 8, 8);
        assert!(!can_write(&short));
        assert!(!can_read(&short));
        let mut wrong_length = collection(0xFF00, 0x0001, 64, 64);
        wrong_length.output_len = 63;
        assert!(!can_write(&wrong_length));
    }
}
