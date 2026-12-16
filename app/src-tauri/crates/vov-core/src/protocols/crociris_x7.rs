//! XIBERIA / CROCIRIS X7 series mouse reader (official Crociris Hub WebHID layout).
//!
//! Read-only: only the documented battery query is sent on the vendor collection
//! `FF0A:0001`: `AA 12` after the report-id byte on the 65-byte Windows report
//! (or directly at byte 0 on an unnumbered 64-byte collection). The answer header,
//! payload length, result code, range and link flags are all validated; an
//! unlinked/sleeping receiver or a zero/placeholder percentage never becomes 0%.
//!
//! Reply payload (64 bytes, report id stripped; Windows 65-byte reads keep a
//! leading report-id byte 0x00 which this parser accepts):
//!
//! ```text
//! 55 12 <len> 00 <charging> <percent> <full> <link/mode> ...
//!                ^4          ^5          ^6      ^7 low nibble
//! ```
//!
//! * byte 4: charging flag (1 = charging)
//! * byte 5: battery percent 1..100 (0 = asleep/unlinked placeholder)
//! * byte 6: full flag (1 = full while on power)
//! * byte 7 low nibble: 1 = 2.4G link up, 0 = USB wired (or unlinked on a receiver)
//!
//! The 2.4G receiver exposes the same protocol for X7, X7S, X7 Pro Max and X7 Ultra
//! Max; wired models use their own product ids on the same FF0A collection.

use super::{Error, Reading};

/// Stable protocol identifier stored on the device row.
pub const ID: &str = "crociris-x7";
/// XIBERIA / CROCIRIS USB vendor id.
pub const VID: u16 = 0x36F9;
/// Vendor usage page of the mouse command collection.
pub const PAGE: u16 = 0xFF0A;
/// Usage id inside [PAGE].
pub const USAGE: u16 = 0x0001;
/// Unnumbered HID payload length (64 data bytes).
pub const PAYLOAD_LEN: usize = 64;
/// Windows report length including the report-id byte 0x00.
pub const REPORT_LEN: usize = 65;
pub const HOST_PREFIX: u8 = 0xAA;
pub const DEVICE_PREFIX: u8 = 0x55;
pub const CMD_BATTERY: u8 = 0x12;

/// X7 / X7 Pro Max / X7 Ultra Max 2.4G 8K receiver.
pub const PID_X7_WIRELESS: u16 = 0xAA20;
/// X7 wired.
pub const PID_X7_WIRED: u16 = 0xAA10;
/// X7S 2.4G receiver.
pub const PID_X7S_WIRELESS: u16 = 0xAA22;
/// X7S wired.
pub const PID_X7S_WIRED: u16 = 0xAA21;
/// X7 Pro Max wired.
pub const PID_X7_PRO_MAX_WIRED: u16 = 0xAA23;
/// X7 Ultra Max wired.
pub const PID_X7_ULTRA_MAX_WIRED: u16 = 0xAA25;
/// Generic CROCIRIS wireless mouse receiver.
pub const PID_WIRELESS_GENERIC: u16 = 0xFFFF;

/// One exact mouse model / endpoint this protocol speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub conn: &'static str,
    pub model_key: &'static str,
    /// True for the 2.4G receiver product ids; false for wired product ids.
    pub wireless: bool,
}

pub const ROWS: &[Row] = &[
    Row { pid: PID_X7_WIRELESS, name_zh: "西伯利亚 X7 系列（2.4G）", name_en: "XIBERIA X7 Series (2.4G)", conn: "rf", model_key: "xiberia-x7", wireless: true },
    Row { pid: PID_X7_WIRED, name_zh: "西伯利亚 X7（有线）", name_en: "XIBERIA X7 (Wired)", conn: "usb", model_key: "xiberia-x7", wireless: false },
    Row { pid: PID_X7S_WIRELESS, name_zh: "西伯利亚 X7S（2.4G）", name_en: "XIBERIA X7S (2.4G)", conn: "rf", model_key: "xiberia-x7s", wireless: true },
    Row { pid: PID_X7S_WIRED, name_zh: "西伯利亚 X7S（有线）", name_en: "XIBERIA X7S (Wired)", conn: "usb", model_key: "xiberia-x7s", wireless: false },
    Row { pid: PID_X7_PRO_MAX_WIRED, name_zh: "西伯利亚 X7 Pro Max（有线）", name_en: "XIBERIA X7 Pro Max (Wired)", conn: "usb", model_key: "xiberia-x7", wireless: false },
    Row { pid: PID_X7_ULTRA_MAX_WIRED, name_zh: "西伯利亚 X7 Ultra Max（有线）", name_en: "XIBERIA X7 Ultra Max (Wired)", conn: "usb", model_key: "xiberia-x7", wireless: false },
    Row { pid: PID_WIRELESS_GENERIC, name_zh: "西伯利亚无线鼠标（2.4G）", name_en: "XIBERIA Wireless Mouse (2.4G)", conn: "rf", model_key: "xiberia-x7", wireless: true },
];

/// Exact row for one product id, or None for any other XIBERIA product.
pub fn row_for(pid: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid)
}

/// Strict endpoint admission: vendor id, a known X7-series product id, the FF0A
/// usage page at usage 0x0001, and enough room for the 64-byte packet on both
/// input and output. Other XIBERIA headsets share the vendor id but never pass.
pub fn eligible(vid: u16, pid: u16, usage_page: u16, usage: u16, input_len: u16, output_len: u16) -> bool {
    vid == VID
        && usage_page == PAGE
        && usage == USAGE
        && row_for(pid).is_some()
        && input_len >= PAYLOAD_LEN as u16
        && output_len >= PAYLOAD_LEN as u16
}

/// The documented read-only battery query, sized for the collection:
/// numbered 65-byte report (`00 AA 12 00 00 ...`) or unnumbered 64-byte frame.
pub fn build_query(output_len: u16) -> Vec<u8> {
    let len = (output_len as usize).max(PAYLOAD_LEN);
    let mut frame = vec![0u8; len];
    let offset = if len >= REPORT_LEN { 1 } else { 0 };
    frame[offset] = HOST_PREFIX;
    frame[offset + 1] = CMD_BATTERY;
    frame
}

/// Decode one AA 12 reply. `wireless` tells the parser whether a zero mode nibble
/// means "receiver has no 2.4G link" (asleep/off) or "USB wired" (live).
pub fn parse_answer(report: &[u8], wireless: bool) -> Result<Reading, Error> {
    // A numbered Windows read keeps report id 0 at byte 0 before 55 12.
    let d = if report.len() >= 10
        && report[0] == 0x00
        && report[1] == DEVICE_PREFIX
        && report[2] == CMD_BATTERY
    {
        &report[1..]
    } else {
        report
    };
    if d.len() < 9 {
        return Err(Error::short(d.len(), 9));
    }
    if d[0] != DEVICE_PREFIX || d[1] != CMD_BATTERY {
        return Err(Error::unexpected(format!(
            "header {:02X} {:02X}, expected 55 12",
            d[0], d[1]
        )));
    }
    let payload_len = d[2] as usize;
    if payload_len < 5 || payload_len > d.len() - 4 {
        return Err(Error::unexpected(format!(
            "XIBERIA X7 payload length {payload_len} does not fit {} bytes",
            d.len()
        )));
    }
    if d[3] != 0x00 {
        return Err(Error::unexpected(format!(
            "XIBERIA X7 command result 0x{:02X} (expected 0x00)",
            d[3]
        )));
    }
    let charging_flag = d[4] == 1;
    let level = d[5];
    let full = d[6] == 1;
    let mode = d[7] & 0x0F;
    if level > 100 {
        return Err(Error::OutOfRange(i64::from(level)));
    }
    if level == 0 {
        return Err(Error::no_reading(
            "XIBERIA X7 reports no percentage (asleep, off or unlinked; not 0%)",
        ));
    }
    if wireless && mode != 1 {
        return Err(Error::no_reading(format!(
            "XIBERIA X7 2.4G receiver is unlinked (mode nibble 0x{mode:X})",
        )));
    }
    if !wireless && mode > 1 {
        return Err(Error::no_reading(format!(
            "XIBERIA X7 reports unknown connection mode 0x{mode:X}",
        )));
    }
    let state = if full {
        "full"
    } else if charging_flag {
        "charging"
    } else {
        "discharging"
    };
    let charging = Some(full || charging_flag);
    Ok(Reading::new(
        level,
        charging,
        format!(
            "XIBERIA X7 AA 12 reply: {level}% {state} (byte 5; charging={charging_flag}, full={full}, mode=0x{:02X})",
            d[7]
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocols::parse_hex;

    fn unnumbered(prefix: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; PAYLOAD_LEN];
        buf[..prefix.len()].copy_from_slice(prefix);
        buf
    }

    fn numbered(prefix: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; REPORT_LEN];
        buf[1..1 + prefix.len()].copy_from_slice(prefix);
        buf
    }

    #[test]
    fn query_is_aa12_after_the_report_id_on_65_and_at_byte0_on_64() {
        let q65 = build_query(65);
        assert_eq!(q65.len(), 65);
        assert_eq!(&q65[..5], &[0x00, 0xAA, 0x12, 0x00, 0x00]);
        assert!(q65[5..].iter().all(|b| *b == 0));
        let q64 = build_query(64);
        assert_eq!(q64.len(), 64);
        assert_eq!(&q64[..4], &[0xAA, 0x12, 0x00, 0x00]);
        assert!(q64[4..].iter().all(|b| *b == 0));
    }

    #[test]
    fn documented_97_percent_charging_reply_parses_with_and_without_report_id() {
        // 55 12 05 00 01 61 00 01 ...: linked 2.4G, charging, 97%.
        let raw = parse_hex("55 12 05 00 01 61 00 01").expect("hex");
        for report in [unnumbered(&raw), numbered(&raw)] {
            let reading = parse_answer(&report, true).expect("charging 97%");
            assert_eq!(reading.battery, 97);
            assert_eq!(reading.charging, Some(true));
            assert!(!reading.on_power);
            assert!(reading.note.contains("charging"), "note {}", reading.note);
        }
    }

    #[test]
    fn discharging_and_full_have_distinct_charge_states() {
        let discharging = unnumbered(&parse_hex("55 12 05 00 00 55 00 01").expect("hex"));
        let r = parse_answer(&discharging, true).expect("85% discharging");
        assert_eq!((r.battery, r.charging), (85, Some(false)));
        let full = unnumbered(&parse_hex("55 12 05 00 00 64 01 01").expect("hex"));
        let r = parse_answer(&full, true).expect("100% full");
        assert_eq!((r.battery, r.charging), (100, Some(true)));
        assert!(r.note.contains("full"), "note {}", r.note);
    }

    #[test]
    fn unlinked_receiver_zero_percent_and_unknown_mode_never_become_zero_or_a_level() {
        // Unlinked 2.4G receiver: low nibble 0 with a stale 97 must not read on AA20.
        let unlinked = unnumbered(&parse_hex("55 12 05 00 00 61 00 00").expect("hex"));
        assert!(matches!(parse_answer(&unlinked, true), Err(Error::NoReading(_))));
        // Zero percent is the asleep/placeholder marker even with link flag 1.
        let zero = unnumbered(&parse_hex("55 12 05 00 00 00 00 01").expect("hex"));
        assert!(matches!(parse_answer(&zero, true), Err(Error::NoReading(_))));
        // Unknown mode nibble is refused rather than interpreted as a percentage.
        let mode3 = unnumbered(&parse_hex("55 12 05 00 00 60 00 03").expect("hex"));
        assert!(matches!(parse_answer(&mode3, true), Err(Error::NoReading(_))));
    }

    #[test]
    fn wired_endpoint_accepts_mode_zero_and_its_charge_flags() {
        let wired = unnumbered(&parse_hex("55 12 05 00 01 63 00 00").expect("hex"));
        let r = parse_answer(&wired, false).expect("wired 99% charging");
        assert_eq!((r.battery, r.charging), (99, Some(true)));
        assert!(matches!(parse_answer(&wired, true), Err(Error::NoReading(_))));
    }

    #[test]
    fn malformed_header_result_length_and_range_are_rejected() {
        let wrong_header = unnumbered(&parse_hex("54 12 05 00 00 61 00 01").expect("hex"));
        assert!(matches!(parse_answer(&wrong_header, true), Err(Error::Unexpected { .. })));
        let failed = unnumbered(&parse_hex("55 12 05 FF 00 61 00 01").expect("hex"));
        assert!(matches!(parse_answer(&failed, true), Err(Error::Unexpected { .. })));
        let over = unnumbered(&parse_hex("55 12 05 00 00 65 00 01").expect("hex"));
        assert_eq!(parse_answer(&over, true), Err(Error::OutOfRange(101)));
        let mut short = unnumbered(&parse_hex("55 12 05 00 00 61").expect("hex"));
        short.truncate(8);
        assert!(matches!(parse_answer(&short, true), Err(Error::ShortReport { .. })));
        let mut bad_len = unnumbered(&parse_hex("55 12 3F 00 00 61 00 01").expect("hex"));
        bad_len[2] = 0x3F;
        assert!(matches!(parse_answer(&bad_len, true), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn rows_cover_every_documented_x7_variant_and_reject_other_devices() {
        let pids = [0xAA20, 0xAA10, 0xAA22, 0xAA21, 0xAA23, 0xAA25, 0xFFFF];
        for pid in pids {
            let row = row_for(pid).expect("documented X7 pid");
            assert!(eligible(VID, pid, PAGE, USAGE, 65, 65), "pid {pid:04X}");
            assert!(!eligible(VID, pid, 0xFF90, USAGE, 65, 65));
            assert!(!eligible(VID, pid, PAGE, 0x0002, 65, 65));
            assert!(!eligible(VID, pid, PAGE, USAGE, 2, 65));
            assert!(!eligible(VID, pid, PAGE, USAGE, 65, 8));
            assert_eq!(row.pid, pid);
        }
        assert!(row_for(0xF009).is_none(), "T7 GT is not a mouse row");
        assert!(row_for(0xF008).is_none());
        assert!(row_for(0x0001).is_none());
        assert!(!eligible(0x0B05, 0xAA20, PAGE, USAGE, 65, 65));
        assert!(row_for(0xAA25).unwrap().name_en.contains("X7 Ultra Max"));
    }
}
