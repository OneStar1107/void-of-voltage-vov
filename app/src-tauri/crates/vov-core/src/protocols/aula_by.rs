//! AULA BY 20-byte keyboard protocol (Report 0x13) on the shared 3554:FA09
//! receiver, FF02/FF04:0002.
//!
//! Facts from local research snapshots (protocol facts only, independent
//! implementation):
//! * X-Battery `src/backends/keyboard20.rs` (AULA wire): identity request
//!   `13 05 01 00 00 00 00 00 19` (checksum at byte 8), battery request
//!   `13 4A 01 00` (no trailing checksum). Identity replies carry a six-byte
//!   model code at bytes 5..11: F75 = `03 00 00 00 00 CD`, F87 PRO =
//!   `03 00 00 00 03 E3`. After the battery reply the identity is read again
//!   and must be unchanged.
//! * myfinder `engine/by_keyboard.py`, Octans VAR_KB_MCHOSE_BY: the shared
//!   BY framing `13 4A 01` + zeros + byte 19 = 0x5E and identity checksum at
//!   byte 19 = 0x19. Both are also tried, because both appear on 3554:FA09.
//! * Reply: 20 bytes `13 4A 01 00 <len> <percent> <flags> ...`. Percent is
//!   byte 5 (1..=100; 0 is asleep / no reading, never 0%). Flags byte 6:
//!   high nibble 1 = charging, low nibble 1 = full; other nibble values are
//!   unknown and rejected. The trailer checksum is checked when non-zero.
//!
//! Only the two identified AULA model codes are admitted. The same receiver
//! is shared with other brands (MCHOSE, LEOBOG, KZZI, ...); without an AULA
//! model identity no AULA name or reading is claimed.

use super::{Error, Reading};

pub const ID: &str = "aula-by";
pub const MODEL_F75: &str = "AULA F75";
pub const MODEL_F87_PRO: &str = "AULA F87 PRO";

/// Shared 3554:FA09 receiver admission: both generic receiver names documented
/// by myfinder/X-Battery, FF02/FF04 usage 0x0002. Report sizes are checked
/// separately (`REPORT_LEN` exactly 20 on both directions).
pub fn admit(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == 0x3554
        && pid == 0xFA09
        && matches!(page, 0xFF02 | 0xFF04)
        && usage == 0x0002
        && matches!(product, "2.4G Wireless Receiver" | "MCHOSE 2.4G Wireless")
}

pub const REPORT_LEN: u16 = 20;

/// AULA Hub wire identity: `13 05 01` + zeros, checksum 0x19 at byte 8.
pub fn aula_identity_query() -> [u8; 20] {
    let mut frame = [0u8; 20];
    frame[..3].copy_from_slice(&[0x13, 0x05, 0x01]);
    frame[8] = frame[..8].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    frame
}

/// AULA Hub wire battery query: `13 4A 01` + zeros (no trailing checksum).
pub fn aula_battery_query() -> [u8; 20] {
    let mut frame = [0u8; 20];
    frame[..3].copy_from_slice(&[0x13, 0x4A, 0x01]);
    frame
}

/// Shared BY / M HUB identity: `13 05 01` + zeros + checksum 0x19 at byte 19.
pub fn standard_identity_query() -> [u8; 20] {
    let mut frame = [0u8; 20];
    frame[..3].copy_from_slice(&[0x13, 0x05, 0x01]);
    frame[19] = 0x19;
    frame
}

/// Shared BY / M HUB battery query: `13 4A 01` + zeros + checksum 0x5E at byte 19.
pub fn standard_battery_query() -> [u8; 20] {
    let mut frame = [0u8; 20];
    frame[..3].copy_from_slice(&[0x13, 0x4A, 0x01]);
    frame[19] = 0x5E;
    frame
}

fn is_reply(frame: &[u8], command: u8) -> bool {
    frame.len() == 20 && frame[..4] == [0x13, command, 0x01, 0x00]
}

/// Recognise the two AULA model codes in a `13 05 01 00 ...` identity reply.
pub fn parse_identity(reply: &[u8]) -> Option<&'static str> {
    if !is_reply(reply, 0x05) {
        return None;
    }
    match &reply[5..11] {
        [3, 0, 0, 0, 0, 0xCD] => Some(MODEL_F75),
        [3, 0, 0, 0, 3, 0xE3] => Some(MODEL_F87_PRO),
        _ => None,
    }
}

/// Parse a `13 4A 01 00` 20-byte battery reply.
pub fn parse_battery(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() != 20 {
        return Err(Error::short(reply.len(), 20));
    }
    if !is_reply(reply, 0x4A) {
        return Err(Error::unexpected(format!(
            "not a BY Report 0x13 battery reply ({:02X} {:02X} {:02X} {:02X})",
            reply[0], reply[1], reply[2], reply[3]
        )));
    }
    if reply[19] != 0 {
        let sum = reply[..19].iter().fold(0u8, |acc, byte| acc.wrapping_add(*byte));
        if reply[19] != sum {
            return Err(Error::unexpected(format!(
                "BY battery reply checksum mismatch: got {:02X}, expected {sum:02X}",
                reply[19]
            )));
        }
    }
    let level = reply[5];
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if level == 0 {
        return Err(Error::no_reading("BY Report 0x13 level is 0 (asleep / echo)"));
    }
    let flags = reply[6];
    let charging = flags >> 4;
    let full = flags & 0x0F;
    if charging > 1 || full > 1 {
        return Err(Error::unexpected(format!(
            "BY battery flags {flags:02X} are not documented 0/1 nibbles"
        )));
    }
    let note = format!(
        "AULA BY 20-byte Report 0x13: level {level}% at byte 5, flags {flags:02X} (charge nibble {charging}, full nibble {full}) at byte 6"
    );
    Ok(Reading::new(level, Some(charging == 1), note))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(percent: u8, flags: u8) -> [u8; 20] {
        let mut frame = [0u8; 20];
        frame[..4].copy_from_slice(&[0x13, 0x4A, 0x01, 0x00]);
        frame[4] = 2;
        frame[5] = percent;
        frame[6] = flags;
        frame
    }

    fn identity(code: [u8; 6]) -> [u8; 20] {
        let mut frame = [0u8; 20];
        frame[..4].copy_from_slice(&[0x13, 0x05, 0x01, 0x00]);
        frame[4] = 6;
        frame[5..11].copy_from_slice(&code);
        frame
    }

    #[test]
    fn the_four_queries_are_the_documented_read_only_frames() {
        let a = aula_identity_query();
        assert_eq!(&a[..9], &[0x13, 0x05, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x19]);
        assert!(a[9..].iter().all(|b| *b == 0));
        let b = aula_battery_query();
        assert_eq!(&b[..4], &[0x13, 0x4A, 0x01, 0x00]);
        assert!(b[4..].iter().all(|b| *b == 0));
        let c = standard_identity_query();
        assert_eq!(&c[..3], &[0x13, 0x05, 0x01]);
        assert_eq!(c[19], 0x19);
        assert!(c[3..19].iter().all(|b| *b == 0));
        let d = standard_battery_query();
        assert_eq!(&d[..3], &[0x13, 0x4A, 0x01]);
        assert_eq!(d[19], 0x5E);
        assert_eq!(d[19], d[..19].iter().fold(0u8, |acc, byte| acc.wrapping_add(*byte)));
        assert_ne!(a, c, "AULA wire and M HUB identity checksum positions differ");
        assert_ne!(b, d, "AULA wire battery request has no trailing checksum");
    }

    #[test]
    fn only_the_two_published_aula_model_codes_are_identified() {
        assert_eq!(parse_identity(&identity([3, 0, 0, 0, 0, 0xCD])), Some(MODEL_F75));
        assert_eq!(parse_identity(&identity([3, 0, 0, 0, 3, 0xE3])), Some(MODEL_F87_PRO));
        // MCHOSE G87 code from the shared table must not be named AULA.
        assert_eq!(parse_identity(&identity([3, 0, 0, 0, 2, 0x1C])), None);
        assert_eq!(parse_identity(&identity([3, 0, 0, 0, 0, 0x8F])), None);
        assert_eq!(parse_identity(&aula_identity_query()), None, "echo is not identity");
        assert_eq!(parse_identity(&reply(72, 0)), None);
        let mut short = identity([3, 0, 0, 0, 0, 0xCD]);
        short[19] = 0;
        assert_eq!(parse_identity(&short[..19]), None);
    }

    #[test]
    fn battery_replies_decode_the_two_nibbles_and_reject_unknown_flags() {
        let charging = parse_battery(&reply(68, 0x10)).unwrap();
        assert_eq!(charging.battery, 68);
        assert_eq!(charging.charging, Some(true));
        assert!(charging.note.contains("flags 10"));
        let full_idle = parse_battery(&reply(100, 0x01)).unwrap();
        assert_eq!(full_idle.battery, 100);
        assert_eq!(full_idle.charging, Some(false), "full flag alone is not charging");
        let both = parse_battery(&reply(55, 0x11)).unwrap();
        assert_eq!(both.charging, Some(true));
        let idle = parse_battery(&reply(42, 0x00)).unwrap();
        assert_eq!(idle.charging, Some(false));
        for flags in [0x02, 0x12, 0x20, 0x21, 0xFF] {
            assert!(matches!(parse_battery(&reply(55, flags)), Err(Error::Unexpected { .. })), "flags {flags:02X}");
        }
        assert!(matches!(parse_battery(&reply(0, 0)), Err(Error::NoReading(_))));
        assert!(matches!(parse_battery(&reply(101, 0)), Err(Error::OutOfRange(101))));
        assert!(parse_battery(&aula_battery_query()).is_err());
        assert!(parse_battery(&standard_battery_query()).is_err(), "request echo is not a reading");
        assert!(parse_battery(&identity([3, 0, 0, 0, 0, 0xCD])).is_err());
        assert!(parse_battery(&reply(55, 0)[..19]).is_err());
    }

    #[test]
    fn a_non_zero_trailer_must_match_the_checksum() {
        let mut frame = reply(68, 0x10);
        frame[19] = frame[..19].iter().fold(0u8, |acc, byte| acc.wrapping_add(*byte));
        assert!(parse_battery(&frame).is_ok());
        frame[19] = frame[19].wrapping_add(1);
        assert!(parse_battery(&frame).is_err());
        let mut zero = reply(68, 0x10);
        zero[19] = 0;
        assert!(parse_battery(&zero).is_ok(), "X-Battery AULA wire replies carry no trailer checksum");
    }

    #[test]
    fn admission_is_only_the_shared_fa09_receiver_collection() {
        assert!(admit(0x3554, 0xFA09, 0xFF02, 0x0002, "2.4G Wireless Receiver"));
        assert!(admit(0x3554, 0xFA09, 0xFF04, 0x0002, "MCHOSE 2.4G Wireless"));
        assert!(!admit(0x3554, 0xFA09, 0xFF02, 0x0002, ""));
        assert!(!admit(0x3554, 0xFA09, 0xFF02, 0x0002, "AULA F75"));
        assert!(!admit(0x3554, 0xFA09, 0xFF01, 0x0002, "2.4G Wireless Receiver"));
        assert!(!admit(0x3554, 0xFA09, 0xFF02, 0x0001, "2.4G Wireless Receiver"));
        assert!(!admit(0x3554, 0xFA07, 0xFF02, 0x0002, "2.4G Wireless Receiver"));
        assert!(!admit(0x41E4, 0x2001, 0xFF04, 0x0002, "MCHOSE 2.4G Wireless"), "41E4:2001 AULA identity is not evidenced; MCHOSE BY is another family");
        assert_eq!(REPORT_LEN, 20);
    }
}
