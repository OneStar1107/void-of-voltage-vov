//! YJX-CHIP platform mouse battery reader (aigo 游龙 GM80 / GM80 Plus and
//! sibling mice on the shared A8A4 / A8A5 : 2255 / 2256 platform).
//!
//! Read-only: the only report ever sent is the documented battery status
//! request `55 30 ...` on the vendor collection FF01:0010 (a 64-byte
//! unnumbered report, which reaches Windows as a 65-byte buffer with a
//! leading Report-ID 0 slot).
//!
//! Query payload variants documented for this platform:
//! * `55 30 A5 0B 2E 01 01 01` — confirmed on YJX hardware (MCHOSE G7 / aigo
//!   GM80 family; myfinder issue #8), also in PeriHub's YJX notes.
//! * `55 30 A5 31 2E 01 01 01` — aigo GM80 Plus `build_packet(0x30, 0xA5,
//!   0x2E, 1, 1, 1)`; the byte at payload[3] is the low-byte sum of the
//!   sub-header (0x2E + 1 + 1 + 1 = 0x31).
//! * `55 30 01 0B 2E 01 01 01` — darkFlash DFM80 web driver layout (the
//!   mainland sibling of aigo 游龙 GM80).
//!
//! Reply (after the Report-ID 0 slot), confirmed on YJX hardware:
//! `AA 30 A5 0B 0A 01 01 01 2E 00 00 00` -> 0x2E = 46 % at byte 8 and
//! 0 = not charging at byte 9. On the cable the same reply carries 01 at
//! byte 9 while charging. A level of 0 is the asleep/off placeholder on the
//! dongle and is rejected, never shown as 0 %.
//!
//! The aigo GM80 Plus open-source control centre notes that some firmware
//! revisions answered the 0x30 read with a stale/static level. This reader
//! therefore reports `trust = documented` (protocol evidence, not verified
//! on aigo hardware here) and never invents a percentage from a silent or
//! zero reply.

use super::{Error, Reading};

/// Stable protocol identifier stored on the device row.
pub const ID: &str = "yjx-mouse";
/// YJX-CHIP wired vendor id (also used by aigo 游龙 GM80 / GM80 Plus on USB-C).
pub const VID_WIRED: u16 = 0xA8A4;
/// YJX-CHIP 2.4G receiver vendor id.
pub const VID_WIRELESS: u16 = 0xA8A5;
/// Vendor usage page of the mouse command collection (MI_02).
pub const PAGE: u16 = 0xFF01;
/// Usage id inside [PAGE].
pub const USAGE: u16 = 0x0010;
/// Unnumbered HID payload length (64 data bytes).
pub const PAYLOAD_LEN: usize = 64;
/// Windows report length including the Report-ID 0 slot.
pub const REPORT_LEN: usize = 65;
/// Product ids documented on this platform (aigo GM80 Plus uses 2255/2256).
pub const PIDS: &[u16] = &[0x2255, 0x2256];
/// Reply header: host/dongle.
pub const AWAY_PREFIX: u8 = 0xAA;
/// Reply command byte.
pub const CMD_BATTERY: u8 = 0x30;

/// Documented read-only battery query payloads (without the Report-ID slot).
pub const QUERY_VARIANTS: [[u8; 8]; 3] = [
    [0x55, 0x30, 0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01],
    [0x55, 0x30, 0xA5, 0x31, 0x2E, 0x01, 0x01, 0x01],
    [0x55, 0x30, 0x01, 0x0B, 0x2E, 0x01, 0x01, 0x01],
];

/// Strict endpoint admission: documented YJX vendor/product pair, FF01:0010,
/// and a 64-byte (or 65-byte Windows) input/output report.
pub fn is_candidate(vid: u16, pid: u16, usage_page: u16, usage: u16, input_len: u16, output_len: u16) -> bool {
    (vid == VID_WIRED || vid == VID_WIRELESS)
        && PIDS.contains(&pid)
        && usage_page == PAGE
        && usage == USAGE
        && input_len as usize >= PAYLOAD_LEN
        && output_len as usize >= PAYLOAD_LEN
}

/// True when the endpoint is the 2.4G receiver (A8A5); false for USB-C (A8A4).
pub fn is_wireless(vid: u16) -> bool {
    vid == VID_WIRELESS
}

/// Display names for a resolved endpoint. Explicit product strings from other
/// brands on the same YJX chip (MCHOSE, EWEADN, darkFlash ...) are kept; the
/// aigo 游龙 GM80 / GM80 Plus family and generic YJX receivers get the aigo name.
pub fn names_for(product: &str, wireless: bool) -> (String, String) {
    let p = product.trim();
    let lower = p.to_ascii_lowercase();
    let other_brand = ["mchose", "eweadn", "darkflash", "mambasnake", "k-snake", "ksnake", "noir", "rajin", "claws"]
        .iter()
        .any(|needle| lower.contains(needle));
    if !p.is_empty() && other_brand {
        return (p.to_string(), p.to_string());
    }
    if wireless {
        ("爱国者 游龙 GM80 系列（2.4G）".to_string(), "aigo GM80 Series (2.4G)".to_string())
    } else {
        ("爱国者 游龙 GM80 系列（有线）".to_string(), "aigo GM80 Series (USB)".to_string())
    }
}

/// The documented read-only battery query, sized for the collection: a 65-byte
/// Windows report with the Report-ID 0 slot, or an unnumbered 64-byte frame.
pub fn build_query(output_len: u16, variant: usize) -> Vec<u8> {
    let len = (output_len as usize).max(PAYLOAD_LEN);
    let mut frame = vec![0u8; len];
    let offset = if len >= REPORT_LEN { 1 } else { 0 };
    frame[offset..offset + 8].copy_from_slice(&QUERY_VARIANTS[variant.min(QUERY_VARIANTS.len() - 1)]);
    frame
}

/// Decode one AA 30 battery reply (accepts the 65-byte Windows buffer with its
/// leading Report-ID 0 slot, or the bare 64-byte payload).
pub fn parse_answer(report: &[u8]) -> Result<Reading, Error> {
    let d = if report.len() >= 11 && report[0] == 0x00 && report[1] == AWAY_PREFIX && report[2] == CMD_BATTERY {
        &report[1..]
    } else {
        report
    };
    if d.len() < 10 {
        return Err(Error::short(d.len(), 10));
    }
    if d[0] != AWAY_PREFIX || d[1] != CMD_BATTERY {
        return Err(Error::unexpected(format!(
            "header {:02X} {:02X}, expected AA 30",
            d[0], d[1]
        )));
    }
    let level = d[8];
    let flag = d[9];
    if level == 0 {
        return Err(Error::NoReading(
            "YJX 30 reply reports level 0 (mouse asleep/off on the dongle)".to_string(),
        ));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = match flag {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Ok(Reading::new(
        level,
        charging,
        format!("YJX 30 reply: level {}% at payload byte 8, charge flag {} at byte 9", level, flag),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(bytes: &[u8], windows: bool) -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        buf[..bytes.len()].copy_from_slice(bytes);
        if windows {
            let mut full = vec![0u8; 65];
            full[1..].copy_from_slice(&buf);
            full
        } else {
            buf
        }
    }

    #[test]
    fn the_canonical_query_starts_with_55_30_and_zero_report_id() {
        let frame = build_query(65, 0);
        assert_eq!(frame.len(), 65);
        assert_eq!(frame[0], 0x00);
        assert_eq!(&frame[1..9], &[0x55, 0x30, 0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01]);
        let bare = build_query(64, 0);
        assert_eq!(bare.len(), 64);
        assert_eq!(&bare[..8], &[0x55, 0x30, 0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01]);
    }

    #[test]
    fn the_gm80_plus_and_dfm80_variants_keep_the_same_command_byte() {
        let plus = build_query(65, 1);
        assert_eq!(&plus[1..9], &[0x55, 0x30, 0xA5, 0x31, 0x2E, 0x01, 0x01, 0x01]);
        let dfm = build_query(65, 2);
        assert_eq!(&dfm[1..9], &[0x55, 0x30, 0x01, 0x0B, 0x2E, 0x01, 0x01, 0x01]);
    }

    #[test]
    fn a_real_yjx_reply_decodes_level_and_charge_flag() {
        // Confirmed on YJX hardware (myfinder issue #8): 0x2E = 46 %, not charging.
        let raw = [0xAA, 0x30, 0xA5, 0x0B, 0x0A, 0x01, 0x01, 0x01, 0x2E, 0x00, 0x00, 0x00];
        for windows in [false, true] {
            let r = parse_answer(&reply(&raw, windows)).unwrap();
            assert_eq!(r.battery, 46);
            assert_eq!(r.charging, Some(false));
        }
        // On the cable the same reply carries 01 at byte 9 while charging.
        let charging = [0xAA, 0x30, 0xA5, 0x3C, 0x0A, 0x01, 0x01, 0x01, 0x2E, 0x01, 0x00, 0x00];
        let r = parse_answer(&reply(&charging, true)).unwrap();
        assert_eq!(r.battery, 46);
        assert_eq!(r.charging, Some(true));
    }

    #[test]
    fn zero_level_is_asleep_not_zero_percent() {
        let raw = [0xAA, 0x30, 0xA5, 0x0B, 0x0A, 0x01, 0x01, 0x01, 0x00, 0x00];
        assert!(matches!(parse_answer(&reply(&raw, false)), Err(Error::NoReading(_))));
    }

    #[test]
    fn bad_header_short_and_over_100_are_rejected() {
        assert!(parse_answer(&[0xAA, 0x30, 0x00]).is_err());
        let mut raw = [0xAA, 0x30, 0xA5, 0x0B, 0x0A, 0x01, 0x01, 0x01, 0x2E, 0x00, 0x00, 0x00];
        raw[0] = 0x55;
        assert!(parse_answer(&reply(&raw, false)).is_err());
        let mut high = [0xAA, 0x30, 0xA5, 0x0B, 0x0A, 0x01, 0x01, 0x01, 0x64, 0x00];
        high[8] = 101;
        assert!(matches!(parse_answer(&reply(&high, false)), Err(Error::OutOfRange(_))));
    }

    #[test]
    fn admission_requires_the_documented_yjx_pair_page_and_lengths() {
        assert!(is_candidate(VID_WIRELESS, 0x2255, PAGE, USAGE, 65, 65));
        assert!(is_candidate(VID_WIRED, 0x2256, PAGE, USAGE, 64, 64));
        assert!(!is_candidate(VID_WIRELESS, 0x2106, PAGE, USAGE, 65, 65));
        assert!(!is_candidate(VID_WIRELESS, 0x2255, 0xFF02, USAGE, 65, 65));
        assert!(!is_candidate(VID_WIRELESS, 0x2255, PAGE, 0x0001, 65, 65));
        assert!(!is_candidate(VID_WIRELESS, 0x2255, PAGE, USAGE, 63, 65));
        assert!(!is_candidate(VID_WIRELESS, 0x2255, PAGE, USAGE, 65, 63));
    }

    #[test]
    fn names_keep_other_brands_and_label_aigo_or_generic_endpoints() {
        assert_eq!(names_for("MCHOSE G7", true).0, "MCHOSE G7");
        assert_eq!(names_for("Aigo GM80 Plus", true).0, "爱国者 游龙 GM80 系列（2.4G）");
        assert_eq!(names_for("YJX-CHIP USB Receiver", true).1, "aigo GM80 Series (2.4G)");
        assert_eq!(names_for("", false).0, "爱国者 游龙 GM80 系列（有线）");
    }
}
