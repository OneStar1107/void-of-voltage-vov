//! Live execution of the ASUS ROG direct 65-byte keyboard query.
//!
//! Only the read-only battery query `00 12 01` (report id 0, zero-padded to
//! 65 bytes) is ever written. No lighting, DPI, polling-rate, macro or
//! firmware command is sent and no feature report is touched.
//!
//! Evidence: Octans `VAR_ROG_KB_1201` / `octans_proto_build_rog_kb`;
//! myfinder `asus_rog_keyboard.json`; BatteryHub `src/drivers/rog_azoth.rs`
//! row 0x196B and issue #1175 (the owner's real 65-byte reply).

use std::time::{Duration, Instant};

use vov_core::protocols::asus_rog::{self as rog, Row};
use vov_core::protocols::Reading;

use crate::hid;

/// BatteryHub uses a 500 ms reply window for the standalone ROG keyboards;
/// the keyboard answers in a few milliseconds when it is awake.
const REPLY_TIMEOUT_MS: u64 = 500;
/// Upper bound on reply reads inside one window (myfinder `maxReads: 8`).
const MAX_READS: usize = 8;
/// Stale input reports are discarded before the query, bounded.
const DRAIN_READS: usize = 8;

fn is_asleep(reply: &[u8]) -> bool {
    (reply.len() >= 3 && reply[0] == 0x00 && reply[1] == 0xFF && reply[2] == 0xAA)
        || (reply.len() >= 2 && reply[0] == 0xFF && reply[1] == 0xAA)
}

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

fn wait_for_reply(
    device: &hid::Device,
    read_len: usize,
    wait: Duration,
    row: &Row,
) -> Result<Reading, String> {
    let deadline = Instant::now() + wait;
    let mut last_error = "E_ASUS_ROG: no reply to 00 12 01".to_string();
    for _ in 0..MAX_READS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => {
                if is_asleep(&reply) {
                    // FF AA is a definitive "asleep / off": stop immediately
                    // instead of waiting out the rest of the window.
                    return Err(format!("E_ASUS_ROG: {}", row.name_en) + " FF AA (asleep or off)");
                }
                match rog::parse(row, &reply) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_ASUS_ROG: {}", error.text()),
                }
            }
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
    Err(last_error)
}

/// Query one exact ASUS ROG standalone 65-byte keyboard collection.
///
/// The collection must be the documented FF00:0001 65/65-byte vendor channel
/// (0B05:196B for the Claymore II); anything else is refused before the device
/// is opened. `charging` comes from byte 9 of the reply (`Some(false)` when
/// it is 0, `Some(true)` when it is 1, `None` otherwise).
pub fn query(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len < rog::REPORT_LEN
        || info.output_len < rog::REPORT_LEN
        || !rog::row_matches(
            row,
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            &info.product,
        )
    {
        return Err(
            "E_ASUS_ROG: not an ASUS ROG 65-byte FF00:0001 keyboard collection".to_string(),
        );
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(rog::REPORT_LEN as usize);
    drain_stale(&device, read_len);
    let frame = rog::query();
    let sent = match device.write_report(&frame) {
        Ok(()) => Ok(()),
        Err(write_error) => match device.set_output_report(&frame) {
            Ok(()) => Ok(()),
            Err(control_error) => Err(format!("{write_error}; {control_error}")),
        },
    };
    sent?;
    wait_for_reply(
        &device,
        read_len,
        Duration::from_millis(REPLY_TIMEOUT_MS),
        row,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(pid: u16, page: u16, usage: u16, input: u16, output: u16, product: &str) -> hid::DeviceInfo {
        hid::DeviceInfo {
            vid: 0x0B05,
            pid,
            usage_page: page,
            usage,
            input_len: input,
            output_len: output,
            product: product.to_string(),
            path: r"\\?\hid#vid_0b05&pid_196b&mi_01&col01#test".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn query_refuses_foreign_or_64_byte_collections_before_opening_them() {
        let row = rog::row_for(0x196B).expect("Claymore II row");
        let omni = info(0x1ACE, 0xFF00, 0x0001, 64, 64, "ROG OMNI RECEIVER");
        assert!(query(row, &omni).unwrap_err().starts_with("E_ASUS_ROG"));
        let wrong_page = info(0x196B, 0xFFC0, 0x0001, 65, 65, "ROG CLAYMORE II");
        assert!(query(row, &wrong_page).unwrap_err().starts_with("E_ASUS_ROG"));
        let wrong_name = info(0x196B, 0xFF00, 0x0001, 65, 65, "Some Other Keyboard");
        assert!(query(row, &wrong_name).unwrap_err().starts_with("E_ASUS_ROG"));
    }

    #[test]
    fn the_asleep_frame_is_ff_aa_with_or_without_the_report_id() {
        let mut prefixed = vec![0u8; 65];
        prefixed[1] = 0xFF;
        prefixed[2] = 0xAA;
        assert!(is_asleep(&prefixed));
        let mut bare = vec![0u8; 64];
        bare[0] = 0xFF;
        bare[1] = 0xAA;
        assert!(is_asleep(&bare));
        assert!(!is_asleep(&rog::query()));
        assert!(!is_asleep(&[]));
    }
}
