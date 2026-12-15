//! Live read-only execution for ASUS ROG headsets.
//!
//! * GearLink (Delta II / Pelta / Cetra SpeedNova): exactly two output-report
//!   queries, `CC 12 07` then (only after a battery answer) `CC 12 08`, each
//!   zero-padded to the documented 64 bytes. Pending 64-byte input reports that
//!   do not carry the expected echo (e.g. the `CC 12 09` level push or
//!   `CC 12 0E` wake/sleep event) are skipped inside a bounded wait.
//! * Strix Go 2.4 (18D6 / 18D7): the single documented feature status request
//!   `FF 08 00 FD 04 12 F1 03 52 01` + zeros, read back from feature report
//!   0xFF. It is a SET_FEATURE only as the carrier for that status read; no
//!   other feature report and no command outside `asus_rog_audio` is sent.
//!
//! No lighting, EQ, microphone, sidetone, pairing, reset or firmware report
//! exists in this module. Every wait is bounded and an unanswered charging
//! query leaves `charging: None`, never false.

use std::time::{Duration, Instant};

use vov_core::protocols::asus_rog_audio as audio;
use vov_core::protocols::{Error, Reading};

use crate::hid;

/// Battery reply window. BatteryHub waits up to 1200 ms after a reconnect;
/// 900 ms keeps a sleeping headset from stalling a scan while covering that.
const BATTERY_WINDOW_MS: u64 = 900;
/// Charging is an optional second query; its window is shorter.
const CHARGING_WINDOW_MS: u64 = 500;
/// Upper bound on input reads inside one wait window.
const MAX_READS: usize = 12;
/// Stale reports discarded before a GearLink query, bounded.
const DRAIN_READS: usize = 8;
/// Strix Go feature-read attempts: the dongle sometimes still hands back its
/// stale copy while another process asks at the same time (BatteryHub).
const STRIX_TRIES: usize = 4;
/// Wait between SET_FEATURE and GET_FEATURE for the Strix Go (BatteryHub 30 ms).
const STRIX_WAIT_MS: u64 = 30;

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

fn send(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(write_error) => device.set_output_report(frame).map_err(|control_error| {
            format!("E_ASUS_ROG_AUDIO: {write_error}; {control_error}")
        }),
    }
}

/// Wait for one input report that `parse` accepts. A well-formed reply that
/// says "no reading" (FF AA, 0 %, 0xFE, stale copy) ends the wait immediately;
/// other reports are skipped until the window closes or MAX_READS is reached.
fn wait_reply<T>(
    mut read: impl FnMut(u32) -> Result<Vec<u8>, String>,
    mut now: impl FnMut() -> Instant,
    wait: Duration,
    mut parse: impl FnMut(&[u8]) -> Result<T, Error>,
) -> Result<T, String> {
    let deadline = now() + wait;
    let mut last_error = "E_ASUS_ROG_AUDIO: no reply".to_string();
    for _ in 0..MAX_READS {
        let left = deadline.saturating_duration_since(now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match read(step) {
            Ok(reply) => match parse(&reply) {
                Ok(value) => return Ok(value),
                Err(error @ Error::NoReading(_)) => {
                    return Err(format!("E_ASUS_ROG_AUDIO: {}", error.text()))
                }
                Err(error) => last_error = format!("E_ASUS_ROG_AUDIO: {}", error.text()),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
    Err(last_error)
}

fn gearlink(device: &hid::Device) -> Result<Reading, String> {
    drain_stale(device, audio::REPORT_LEN);
    send(device, &audio::queries()[0])?;
    let mut reading = wait_reply(
        |timeout| device.read_report(audio::REPORT_LEN, timeout),
        Instant::now,
        Duration::from_millis(BATTERY_WINDOW_MS),
        audio::parse_battery,
    )?;
    // Charging is optional: a timeout, an FF AA or an invalid charge byte all
    // leave `charging: None` instead of claiming "not charging".
    if send(device, &audio::queries()[1]).is_ok() {
        if let Ok(charging) = wait_reply(
            |timeout| device.read_report(audio::REPORT_LEN, timeout),
            Instant::now,
            Duration::from_millis(CHARGING_WINDOW_MS),
            audio::parse_charging,
        ) {
            reading.charging = Some(charging);
        }
    }
    Ok(reading)
}

fn avnera(device: &hid::Device, info: &hid::DeviceInfo, row: &audio::Row) -> Result<Reading, String> {
    let flen = info.feature_len as usize;
    let frame = audio::feature_request(flen)
        .map_err(|error| format!("E_ASUS_ROG_AUDIO: {}", error.text()))?;
    let mut stale = false;
    let mut last_error = "no FF 1B .. FE status answer".to_string();
    for _ in 0..STRIX_TRIES {
        device
            .set_feature(&frame)
            .map_err(|error| format!("E_ASUS_ROG_AUDIO: {error}"))?;
        std::thread::sleep(Duration::from_millis(STRIX_WAIT_MS));
        let reply = match device.get_feature(flen) {
            Ok(reply) => reply,
            Err(error) => {
                last_error = error;
                continue;
            }
        };
        match audio::decode_avnera(&reply) {
            Some(audio::AvneraReply::Fresh(_)) => {
                return audio::parse_avnera(row, &reply)
                    .map_err(|error| format!("E_ASUS_ROG_AUDIO: {}", error.text()));
            }
            Some(audio::AvneraReply::Stale) => stale = true,
            None => {}
        }
    }
    if stale {
        Err(format!(
            "E_ASUS_ROG_AUDIO: {} dongle returned only the stale copy (LN < 0x12): headset asleep or off",
            row.name_en
        ))
    } else {
        Err(format!("E_ASUS_ROG_AUDIO: {} {last_error}", row.name_en))
    }
}

/// Query one exact ASUS ROG headset collection. Refuses any collection that
/// does not pass [audio::collection_matches] before opening a handle.
pub fn query(row: &audio::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !audio::collection_matches(
        row,
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
        info.input_len,
        info.output_len,
        info.feature_len,
    ) {
        return Err(
            "E_ASUS_ROG_AUDIO: not a documented ASUS ROG headset FF00:0001 collection".to_string(),
        );
    }
    let device = hid::open(&info.path)?;
    match row.variant {
        audio::Variant::GearLink => gearlink(&device),
        audio::Variant::Avnera => avnera(&device, info, row),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(pid: u16, iface: u8, page: u16, in_len: u16, out_len: u16, feature_len: u16) -> hid::DeviceInfo {
        hid::DeviceInfo {
            vid: 0x0B05,
            pid,
            usage_page: page,
            usage: 0x0001,
            input_len: in_len,
            output_len: out_len,
            feature_len,
            product: "ROG headset".to_string(),
            path: format!(r"\\?\hid#vid_0b05&pid_{pid:04x}&mi_{iface:02x}&col03#test"),
            ..Default::default()
        }
    }

    fn frame(prefix: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 64];
        out[..prefix.len()].copy_from_slice(prefix);
        out
    }

    #[test]
    fn query_refuses_undocumented_collections_before_opening_anything() {
        for pid in [0x1AFAu16, 0x1D41, 0x1B84, 0x1B82, 0x1AD3] {
            let row = audio::row_for(pid).unwrap();
            let good = info(pid, 3, 0xFF00, 64, 64, 0);
            assert!(audio::collection_matches(row, good.vid, good.pid, good.usage_page, good.usage, Some(3), 64, 64, 0));
            // Wrong interface / lengths / page / pid must all fail before open.
            let bad = info(pid, 2, 0xFF00, 64, 64, 0);
            assert!(query(row, &bad).unwrap_err().starts_with("E_ASUS_ROG_AUDIO"));
            let bad = info(pid, 3, 0xFF00, 65, 65, 0);
            assert!(query(row, &bad).unwrap_err().starts_with("E_ASUS_ROG_AUDIO"));
            let bad = info(pid, 3, 0xFF01, 64, 64, 0);
            assert!(query(row, &bad).unwrap_err().starts_with("E_ASUS_ROG_AUDIO"));
            let bad = info(0x1ACE, 3, 0xFF00, 64, 64, 0);
            assert!(query(row, &bad).unwrap_err().starts_with("E_ASUS_ROG_AUDIO"));
        }
        for pid in [0x18D6u16, 0x18D7] {
            let row = audio::row_for(pid).unwrap();
            let good = info(pid, 3, 0xFF00, 0, 0, 64);
            assert!(audio::collection_matches(row, good.vid, good.pid, good.usage_page, good.usage, Some(3), 0, 0, 64));
            let mut bad_list = vec![
                info(pid, 3, 0xFF00, 0, 0, 63),
                info(pid, 3, 0xFF00, 0, 0, 66),
                info(pid, 3, 0xFF01, 0, 0, 64),
                info(0x1B84, 3, 0xFF00, 0, 0, 64),
            ];
            if pid == 0x18D6 {
                // Only the dongle's interface 3 is documented; 18D7 is not
                // interface-constrained by its sources (checked separately).
                bad_list.push(info(pid, 2, 0xFF00, 0, 0, 64));
            }
            for bad in bad_list {
                assert!(query(row, &bad).unwrap_err().starts_with("E_ASUS_ROG_AUDIO"));
            }
        }
    }

    #[test]
    fn wait_skips_events_and_returns_the_first_matching_reply() {
        let event = frame(&[0xCC, 0x12, 0x09, 0x00, 0x00, 0x32]);
        let wake = frame(&[0xCC, 0x12, 0x0E, 0x00, 0x00]);
        let answer = frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 10, 0x40, 15, 1]);
        let frames = [event, wake, answer];
        let mut reads = 0usize;
        let reading = wait_reply(
            |_timeout| {
                let reply = frames[reads].clone();
                reads += 1;
                Ok(reply)
            },
            Instant::now,
            Duration::from_millis(500),
            audio::parse_battery,
        )
        .expect("battery answer after skipped events");
        assert_eq!(reads, 3);
        assert_eq!(reading.battery, 0x40);
    }

    #[test]
    fn wait_stops_immediately_on_ff_aa_or_stale_and_keeps_timeouts_bounded() {
        // FF AA is a definitive "asleep / off": only one read.
        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Ok(frame(&[0xCC, 0xFF, 0xAA]))
            },
            Instant::now,
            Duration::from_millis(500),
            audio::parse_battery,
        )
        .unwrap_err();
        assert!(error.contains("FF AA"));
        assert_eq!(reads, 1, "asleep must not wait out the whole window");

        // A 0 %/0xFE echo is also a known no-reading answer: stop at once.
        for bad_byte in [0u8, 0xFE] {
            let mut reads = 0usize;
            let error = wait_reply(
                |_timeout| {
                    reads += 1;
                    Ok(frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 10, bad_byte]))
                },
                Instant::now,
                Duration::from_millis(500),
                audio::parse_battery,
            )
            .unwrap_err();
            assert_eq!(reads, 1, "clear sentinel must stop waiting");
            assert!(error.contains("E_ASUS_ROG_AUDIO"));
        }

        // Foreign frames only: bounded by MAX_READS, never an infinite wait.
        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Ok(frame(&[0xCC, 0x12, 0x09]))
            },
            Instant::now,
            Duration::from_millis(500),
            audio::parse_battery,
        )
        .unwrap_err();
        assert!(error.contains("E_ASUS_ROG_AUDIO"));
        assert!(reads <= MAX_READS && reads > 0);

        // Silence / timeouts: also bounded by MAX_READS.
        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Err("E_HID: the device did not answer".to_string())
            },
            Instant::now,
            Duration::from_millis(500),
            audio::parse_battery,
        )
        .unwrap_err();
        assert!(error.contains("E_ASUS_ROG_AUDIO"));
        assert!(reads <= MAX_READS);
    }

    #[test]
    fn a_non_timeout_read_error_surfaces_immediately() {
        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Err("E_HID: read failed (os 5)".to_string())
            },
            Instant::now,
            Duration::from_millis(500),
            audio::parse_battery,
        )
        .unwrap_err();
        assert_eq!(error, "E_HID: read failed (os 5)");
        assert_eq!(reads, 1);
    }

    #[test]
    fn a_stale_strix_reply_is_a_no_reading_and_charging_query_failure_is_unknown_not_false() {
        // Strix Go stale copy: LN 01 < 0x12.
        let stale = frame(&[
            0xFF, 0x01, 0x00, 0xFE, 0x12, 0x04, 0x1F, 0x14, 0x01, 0x03, 0x05, 0x7F, 0x0E, 0x40,
        ]);
        assert_eq!(audio::decode_avnera(&stale), Some(audio::AvneraReply::Stale));
        let row = audio::row_for(0x18D6).unwrap();
        assert!(matches!(audio::parse(row, &stale), Err(Error::NoReading(_))));
        // A charging reply with an out-of-spec charge byte is not a hidden "false".
        let bad_charge = frame(&[0xCC, 0x12, 0x08, 0x00, 0x00, 0x02]);
        assert!(audio::parse_charging(&bad_charge).is_err());
        // Battery parse alone never invents a charge state.
        let battery = audio::parse_battery(&frame(&[0xCC, 0x12, 0x07, 0, 0, 10, 64])).unwrap();
        assert_eq!(battery.charging, None);
    }
}
