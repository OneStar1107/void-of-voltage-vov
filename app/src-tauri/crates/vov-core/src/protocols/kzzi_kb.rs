//! KZZI K20 2.4G keyboard — 20-byte Bytech/MCHOSE Report 0x13 protocol.
//!
//! KZZI HUB (EV) 2.6 lists K20 under the 258A receiver family; the shared
//! 258A:017D collection is FF02:0002 with 20-byte input/output reports.
//! Facts come from the official KZZI V2.6 DeviceDriver.exe and the Octans
//! BY-20B parser: read-only battery query `13 4A 01 00 ... 5E`, reply
//! `13 4A 01 00 <len> <percent> <flags> ...`. The high nibble of flags is
//! charging and the low nibble is full. A zero level or malformed checksum is
//! never a battery reading; nothing here writes any setting.

use super::{Error, Reading};

pub const ID: &str = "kzzi-kb";
pub const VID: u16 = 0x258A;
pub const PID: u16 = 0x017D;
pub const PAGE: u16 = 0xFF02;
pub const USAGE: u16 = 0x0002;
pub const REPORT_LEN: usize = 20;
pub const REPORT_ID: u8 = 0x13;
pub const CMD_BATTERY: u8 = 0x4A;

pub fn admit(vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16) -> bool {
    vid == VID
        && pid == PID
        && page == PAGE
        && usage == USAGE
        && input_len as usize == REPORT_LEN
        && output_len as usize == REPORT_LEN
}

/// Standard BY-20B battery query: Report 0x13, command 0x4A, length/route 1,
/// and the sum of the first 19 bytes in byte 19 (0x5E for this frame).
pub fn battery_query() -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = CMD_BATTERY;
    frame[2] = 0x01;
    frame[19] = frame[..19].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    frame
}

/// The second query KZZI's driver accepts (Octans khub916 variant): the
/// checksum constant sits at byte 8 instead of byte 19.
pub fn alternate_query() -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = CMD_BATTERY;
    frame[2] = 0x01;
    frame[8] = 0x5E;
    frame
}

/// Decode a 20-byte battery reply. Accepts the report ID at byte 0 or an
/// id-stripped layout, and rejects echo frames (declared length 0, level 0).
pub fn parse(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < 19 {
        return Err(Error::short(reply.len(), REPORT_LEN));
    }
    let body = if reply[0] == REPORT_ID { &reply[1..] } else { reply };
    if body.len() < 19 {
        return Err(Error::short(reply.len(), REPORT_LEN));
    }
    if body[0] != CMD_BATTERY || body[1] != 0x01 || body[2] != 0x00 {
        return Err(Error::unexpected(format!(
            "not a KZZI K20 13/4A reply ({:02X} {:02X} {:02X})",
            body[0], body[1], body[2]
        )));
    }
    let declared = body[3] & 0x0F;
    if !(2..=14).contains(&declared) {
        return Err(Error::no_reading(format!(
            "KZZI K20 reply declares no battery payload (length {declared})"
        )));
    }
    let level = body[4];
    let flags = body[5];
    if level == 0 {
        return Err(Error::no_reading("KZZI K20 battery level is 0 (asleep / echo)".to_string()));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = (flags >> 4) & 0x0F;
    let full = flags & 0x0F;
    if charging > 1 || full > 1 {
        return Err(Error::unexpected(format!(
            "KZZI K20 battery flags {flags:02X} are not documented 0/1 nibbles"
        )));
    }
    // Full 20-byte replies carry a checksum; zero-padded synthetic replies do
    // not. A present checksum has to match the sum of the first 19 bytes.
    if reply[0] == REPORT_ID && reply[19] != 0 {
        let expected = reply[..19].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        if reply[19] != expected {
            return Err(Error::unexpected(format!(
                "KZZI K20 reply checksum mismatch: got {:02X}, expected {expected:02X}",
                reply[19]
            )));
        }
    }
    Ok(Reading::new(
        level,
        Some(charging == 1),
        format!(
            "KZZI K20 13/4A: level {level}% at byte 5, flags {flags:02X} (charge nibble {charging}, full nibble {full}) at byte 6"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(level: u8, flags: u8) -> [u8; REPORT_LEN] {
        let mut frame = [0u8; REPORT_LEN];
        frame[..4].copy_from_slice(&[0x13, 0x4A, 0x01, 0x00]);
        frame[4] = 2;
        frame[5] = level;
        frame[6] = flags;
        frame[19] = frame[..19].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        frame
    }

    #[test]
    fn queries_are_the_two_documented_read_only_frames() {
        let q = battery_query();
        assert_eq!(&q[..4], &[0x13, 0x4A, 0x01, 0x00]);
        assert_eq!(q[19], 0x5E);
        assert!(q[4..19].iter().all(|b| *b == 0));
        let a = alternate_query();
        assert_eq!(&a[..4], &[0x13, 0x4A, 0x01, 0x00]);
        assert_eq!(a[8], 0x5E);
        assert_eq!(a[19], 0);
    }

    #[test]
    fn decodes_level_and_charge_and_rejects_echo_and_bad_checksum() {
        let r = parse(&reply(68, 0x10)).unwrap();
        assert_eq!(r.battery, 68);
        assert_eq!(r.charging, Some(true));
        let r = parse(&reply(100, 0x01)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(false));
        let r = parse(&reply(55, 0x00)).unwrap();
        assert_eq!(r.battery, 55);
        assert_eq!(r.charging, Some(false));
        // Id-stripped reply still decodes from the 0x4A command byte.
        let full = reply(77, 0x10);
        assert_eq!(parse(&full[1..]).unwrap().battery, 77);
        assert!(parse(&reply(0, 0x10)).is_err(), "zero level is not 0%");
        assert!(parse(&reply(101, 0x00)).is_err());
        assert!(parse(&reply(50, 0x21)).is_err(), "undocumented flag nibble");
        let mut echo = reply(0, 0);
        echo[4] = 0;
        echo[5] = 0;
        echo[6] = 0;
        assert!(parse(&echo).is_err());
        let mut bad = reply(50, 0);
        bad[19] ^= 0xFF;
        assert!(parse(&bad).is_err(), "a present checksum must match");
        assert!(parse(&[0x13; 5]).is_err());
        assert!(parse(&[0x14; 20]).is_err());
    }

    #[test]
    fn admission_is_exact_for_kzzi_k20_receiver() {
        assert!(admit(VID, PID, PAGE, USAGE, 20, 20));
        assert!(!admit(VID, PID, 0xFF04, USAGE, 20, 20));
        assert!(!admit(VID, 0x0260, PAGE, USAGE, 20, 20));
        assert!(!admit(VID, PID, PAGE, USAGE, 20, 64));
    }
}
