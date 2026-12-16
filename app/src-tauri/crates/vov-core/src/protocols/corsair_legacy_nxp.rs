//! Corsair Legacy NXP wireless mouse status (公开协议资料 `VAR_CORSAIR_LEGACY_NXP`).
//!
//! Fact sources:
//! * 公开协议资料 prototable row `VAR_CORSAIR_LEGACY_NXP` (VID 1B1C, PID 0xFFFF,
//!   usage page FFC0 / usage 0x0000, TX_OUTPUT_INTR, report id 0x0E, 64-byte
//!   reports, drain first) and `公开协议资料_proto_parse_corsair_legacy_nxp` plus
//!   its parser test in `engine/family_request.c` / `tests/test_engine.c`.
//! * The `hid_query_out_parse(..., 3, 180 ms, min 7 bytes, ...)` call site
//!   sends the 64-byte request `0E 50 ...` and retries are bounded.
//!
//! The reply is a report-0x0E frame whose payload starts with 0x50, then the
//! documented status enum at payload[4] and charge enum at payload[5]. The
//! status enum is coarse/estimated: 2 = charged (100%), 3 = high (90%),
//! 4 = medium (60%), 5 = low (30%), 6 = very low (5%), 7 = critical low (10%).
//! Status 2 is full/charging; otherwise charge 2 or 3 means charging. The value
//! is an estimate, never a measured percentage. Status 0/1/other values are
//! refused rather than guessed.
//!
//! The 公开协议资料 row uses 0xFFFF as a generic PID wildcard. To avoid probing
//! unrelated Corsair devices, admission here requires the actual USB PID to be
//! 0xFFFF, the exact FFC0:0000 collection, 64-byte output, and a non-empty
//! Corsair mouse product string that does not name another Corsair family
//! (keyboard / headset tokens). Only the read-only 0x0E 0x50 ask is sent.

use super::{Error, Reading};

pub const ID: &str = "corsair-legacy-nxp";
pub const VID: u16 = 0x1B1C;
pub const PID: u16 = 0xFFFF;
pub const PAGE: u16 = 0xFFC0;
pub const USAGE: u16 = 0x0000;
pub const OUTPUT_LEN: u16 = 64;
pub const MIN_INPUT_LEN: u16 = 7;
pub const REQUEST_LEN: usize = 64;
const CMD_READ: u8 = 0x0E;
const PROP_BATTERY: u8 = 0x50;

/// Product guard for the wildcard-PID Legacy NXP row. A real product string is
/// required (an empty string cannot identify a 0xFFFF device), must belong to
/// Corsair, and must not name another Corsair family whose exact protocols live
/// elsewhere.
pub fn product_matches(product: &str) -> bool {
    let lower = product.trim().to_ascii_lowercase();
    if lower.is_empty() || !lower.contains("corsair") {
        return false;
    }
    const OTHER_FAMILIES: &[&str] = &[
        "keyboard", "headset", "k63", "k65", "k70", "k100", "void",
        "virtuoso", "hs80", "hs70",
    ];
    !OTHER_FAMILIES.iter().any(|token| lower.contains(token))
}

/// Exact VID + actual PID 0xFFFF + FFC0:0000 + mandatory product keyword guard.
pub fn row_matches(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == VID
        && pid == PID
        && page == PAGE
        && usage == USAGE
        && product_matches(product)
}

/// 64-byte zero-padded read-only status request `0E 50 ...`.
pub fn request() -> [u8; REQUEST_LEN] {
    let mut frame = [0u8; REQUEST_LEN];
    frame[0] = CMD_READ;
    frame[1] = PROP_BATTERY;
    frame
}

/// Decode one Legacy NXP reply. Accepts the report-id-0x0E form (stripped when
/// the buffer is long enough) and the payload-only form starting with 0x50.
/// Requires the payload command byte 0x50, at least 7 payload bytes, and the
/// documented status enum at [4]; charge is read at [5].
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    let d = if buf.len() >= 8 && buf[0] == CMD_READ {
        &buf[1..]
    } else {
        buf
    };
    if d.len() < MIN_INPUT_LEN as usize {
        return Err(Error::short(d.len(), MIN_INPUT_LEN as usize));
    }
    if d[0] != PROP_BATTERY {
        return Err(Error::unexpected(format!(
            "not a Corsair Legacy NXP reply (first payload byte 0x{:02X})",
            d[0]
        )));
    }
    let status = d[4];
    let level = match status {
        2 => 100u8,
        3 => 90,
        4 => 60,
        5 => 30,
        6 => 5,
        7 => 10,
        other => {
            return Err(Error::unexpected(format!(
                "Corsair Legacy NXP unknown battery status 0x{other:02X}"
            )));
        }
    };
    let charge = d[5];
    let charging = status == 2 || charge == 2 || charge == 3;
    let charge_note = if charging { "charging" } else { "on battery" };
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "Corsair Legacy NXP 0E 50 status {} -> {}% (coarse status enum, estimated; charge {}, {})",
            status, level, charge, charge_note
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u8, charge: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        buf[..8].copy_from_slice(&[0x0E, 0x50, 0x00, 0x00, 0x00, status, charge, 0x00]);
        buf
    }

    #[test]
    fn matching_requires_vid_actual_ffff_pid_collection_and_corsair_mouse_product() {
        assert!(row_matches(VID, PID, PAGE, USAGE, "Corsair Wireless Receiver"));
        assert!(row_matches(VID, PID, PAGE, USAGE, "CORSAIR Gaming Mouse"));
        assert!(row_matches(VID, PID, PAGE, USAGE, "CORSAIR M65 RGB Wireless"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, ""));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Wireless Receiver"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Some Other Mouse"));
        assert!(!row_matches(VID, 0x1B7F, PAGE, USAGE, "Corsair Gaming Mouse"));
        assert!(!row_matches(VID, 0x0A55, PAGE, USAGE, "Corsair Gaming Mouse"));
        assert!(!row_matches(VID, PID, 0xFF42, USAGE, "Corsair Gaming Mouse"));
        assert!(!row_matches(VID, PID, PAGE, 0x0001, "Corsair Gaming Mouse"));
        assert!(!row_matches(0x1038, PID, PAGE, USAGE, "Corsair Gaming Mouse"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Corsair K65 PLUS Wireless"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Corsair Void Elite Wireless"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Corsair HS80 Wireless"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Corsair Virtuoso Max"));
        assert!(!row_matches(VID, PID, PAGE, USAGE, "Corsair K70 Keyboard"));
    }

    #[test]
    fn request_is_the_single_read_only_0e_50_status_ask() {
        let frame = request();
        assert_eq!(frame.len(), 64);
        assert_eq!(&frame[..2], &[0x0E, 0x50]);
        assert!(frame[2..].iter().all(|b| *b == 0));
        // Nothing resembling a SET/reboot/lighting command is ever in the ask.
        assert!(frame.iter().skip(2).all(|b| *b == 0));
    }

    #[test]
    fn status_enum_decodes_to_the_documented_coarse_percentages_and_charge() {
        assert_eq!(parse(&reply(2, 0)).unwrap().battery, 100);
        assert_eq!(parse(&reply(2, 0)).unwrap().charging, Some(true));
        assert_eq!(parse(&reply(3, 1)).unwrap().battery, 90);
        assert_eq!(parse(&reply(3, 1)).unwrap().charging, Some(false));
        // 公开协议资料 parser test vector: status 4 (Medium -> 60%), charge 2 -> charging.
        let r = parse(&reply(4, 2)).unwrap();
        assert_eq!(r.battery, 60);
        assert_eq!(r.charging, Some(true));
        assert!(r.note.contains("coarse") && r.note.contains("estimated"));
        assert_eq!(parse(&reply(4, 3)).unwrap().charging, Some(true));
        assert_eq!(parse(&reply(5, 0)).unwrap().battery, 30);
        assert_eq!(parse(&reply(6, 1)).unwrap().battery, 5);
        assert_eq!(parse(&reply(7, 0)).unwrap().battery, 10);
        assert_eq!(parse(&reply(7, 2)).unwrap().charging, Some(true));
        // Payload-only form without the leading report id 0x0E.
        let mut payload = vec![0u8; 8];
        payload[..6].copy_from_slice(&[0x50, 0, 0, 0, 4, 0]);
        let r = parse(&payload).unwrap();
        assert_eq!(r.battery, 60);
        assert_eq!(r.charging, Some(false));
    }

    #[test]
    fn unknown_status_short_echo_and_zero_frames_are_refused() {
        for status in [0u8, 1, 8, 9, 0x64, 0xFF] {
            assert!(parse(&reply(status, 1)).is_err(), "status {status} must be refused");
        }
        assert!(parse(&[0x0E, 0x50, 0, 0, 0, 4, 2]).is_err()); // needs >= 7 payload bytes
        assert!(parse(&[0x50, 0, 0, 0, 4]).is_err());
        assert!(parse(&[0x00; 64]).is_err());
        let echo = request();
        assert!(parse(&echo).is_err());
        let mut wrong_cmd = reply(4, 1);
        wrong_cmd[1] = 0x51;
        assert!(parse(&wrong_cmd).is_err());
        let mut wrong_first = vec![0u8; 16];
        wrong_first[0] = 0x51;
        assert!(parse(&wrong_first).is_err());
    }
}
