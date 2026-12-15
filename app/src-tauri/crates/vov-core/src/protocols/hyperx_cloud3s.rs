//! HyperX Cloud III S Wireless (03F0:02CC / 03F0:06BE) battery query.
//!
//! Protocol facts (brands-2026-12-15-a.md, myfinder hyperx_cloud3s.py and the
//! HyperHeadset captures it cites): usage page 0x01C0, usage 0x0001, 64-byte
//! input and output reports, report id 0x0C. The read-only battery query is
//! `0C 02 03 01 00 06` zero-padded to 64 bytes; byte 3 = 01 asks for a value
//! (00 would be a write and is never sent). The reply starts with 0x0C, carries
//! the command in byte 5 and the percentage in byte 6 (0xFF / >100 = no value,
//! e.g. headset off); bytes 7..8 are millivolts big endian. Charging is only
//! pushed (`0D 02 03 00 0A VV`) and is not queried here, so a battery reading
//! leaves the charge state unknown. Octans' additional 0x48 charging query is
//! unverified elsewhere and is deliberately not implemented.

use super::{Error, Reading};

pub const VID: u16 = 0x03F0;
pub const PIDS: [u16; 2] = [0x02CC, 0x06BE];
pub const PAGE: u16 = 0x01C0;
pub const USAGE: u16 = 0x0001;
pub const REPORT_LEN: usize = 64;
pub const REPORT_ID: u8 = 0x0C;
pub const CMD_BATTERY: u8 = 0x06;
pub const NAME: &str = "HyperX Cloud III S Wireless";
const NOTIFICATION_ID: u8 = 0x0D;

pub fn pid_supported(pid: u16) -> bool {
    PIDS.contains(&pid)
}

/// Strict primary collection admission: exact PID, 01C0:0001, both reports 64
/// bytes. Other collections of the same dongle are only used by the IO layer
/// as read/write candidates once this collection has proven the device.
pub fn eligible(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
) -> bool {
    vid == VID
        && pid_supported(pid)
        && page == PAGE
        && usage == USAGE
        && input_len as usize == REPORT_LEN
        && output_len as usize == REPORT_LEN
}

pub fn request() -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = 0x02;
    frame[2] = 0x03;
    frame[3] = 0x01;
    frame[4] = 0x00;
    frame[5] = CMD_BATTERY;
    frame
}

/// Decode one 0x0C battery reply. A command byte other than 0x06, a value
/// above 100 (0xFF = no value / headset off), the echoed request or an all-zero
/// frame is refused instead of being shown as a percentage.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 7 {
        return Err(Error::short(buf.len(), 7));
    }
    if buf[0] != REPORT_ID {
        return Err(Error::unexpected(format!(
            "not a HyperX Cloud III S reply (report 0x{:02X})",
            buf[0]
        )));
    }
    if buf[5] != CMD_BATTERY {
        return Err(Error::unexpected(format!(
            "HyperX Cloud III S reply carries command 0x{:02X}, expected 0x06",
            buf[5]
        )));
    }
    if buf.iter().all(|byte| *byte == 0) {
        return Err(Error::no_reading(
            "HyperX Cloud III S returned an empty frame".to_string(),
        ));
    }
    if buf[..7] == request()[..7] {
        return Err(Error::no_reading(
            "HyperX Cloud III S echoed the battery request (level byte 0)".to_string(),
        ));
    }
    let level = buf[6];
    if level > 100 {
        return Err(Error::no_reading(format!(
            "HyperX Cloud III S reports 0x{level:02X} (> 100 = headset off / no value)"
        )));
    }
    let millivolts = if buf.len() >= 9 {
        Some((u16::from(buf[7]) << 8) | u16::from(buf[8]))
    } else {
        None
    };
    let mv_note = match millivolts {
        Some(mv) => format!(", {mv} mV BE"),
        None => String::new(),
    };
    Ok(Reading::without_charge(
        level,
        format!(
            "HyperX Cloud III S battery frame: level {level}% at byte 6{mv_note}; charging is push-only and was not queried"
        ),
    ))
}

/// Push events that arrive on report 0x0D. They are parsed here because the
/// documented charging source is the push; the single-query path does not use
/// them and never sends a charging request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    Level(u8),
    Charging(bool),
    Power(bool),
}

pub fn parse_push(buf: &[u8]) -> Option<Push> {
    if buf.len() < 6 || buf[0] != NOTIFICATION_ID {
        return None;
    }
    if buf[1] != 0x02 || buf[2] != 0x03 || buf[3] != 0x00 {
        return None;
    }
    match (buf[4], buf[5]) {
        (0x01, level) if level <= 100 => Some(Push::Level(level)),
        (0x0A, 0) => Some(Push::Charging(false)),
        (0x0A, 1) => Some(Push::Charging(true)),
        (0x0C, 0) => Some(Push::Power(false)),
        (0x0C, 1) => Some(Push::Power(true)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(level: u8, mv: u16) -> Vec<u8> {
        let mut buf = vec![0u8; REPORT_LEN];
        buf[0] = 0x0C;
        buf[1] = 0x02;
        buf[2] = 0x03;
        buf[3] = 0x01;
        buf[4] = 0x00;
        buf[5] = 0x06;
        buf[6] = level;
        buf[7] = (mv >> 8) as u8;
        buf[8] = mv as u8;
        buf
    }

    #[test]
    fn request_is_the_documented_64_byte_read_only_battery_query() {
        let frame = request();
        assert_eq!(frame.len(), REPORT_LEN);
        assert_eq!(&frame[..6], &[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06]);
        assert_eq!(frame[3], 0x01, "byte 3 = 01 asks for a value");
        assert!(frame[6..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn admission_requires_pid_usage_and_64_byte_reports() {
        assert!(eligible(0x03F0, 0x02CC, 0x01C0, 0x0001, 64, 64));
        assert!(eligible(0x03F0, 0x06BE, 0x01C0, 0x0001, 64, 64));
        assert!(!eligible(0x03F0, 0x02CC, 0x0000, 0x0000, 64, 64), "wildcard pages must not be admitted");
        assert!(!eligible(0x03F0, 0x02CC, 0xFF00, 0x0001, 64, 64));
        assert!(!eligible(0x03F0, 0x02CC, 0x01C0, 0x0001, 63, 64));
        assert!(!eligible(0x03F0, 0x02CC, 0x01C0, 0x0001, 64, 63));
        assert!(!eligible(0x03F0, 0x0AC1, 0x01C0, 0x0001, 64, 64));
        assert!(!eligible(0x0951, 0x02CC, 0x01C0, 0x0001, 64, 64));
    }

    #[test]
    fn battery_reply_decodes_level_byte_6_and_voltage_byte_7_8() {
        let reading = parse(&reply(89, 4021)).expect("the hardware-verified 02CC level");
        assert_eq!(reading.battery, 89);
        assert_eq!(reading.charging, None);
        assert!(!reading.on_power);
        assert!(reading.note.contains("4021 mV"));
        assert!(reading.note.contains("level 89%"));
        assert!(reading.note.contains("not queried"));
        let full = parse(&reply(100, 0)).unwrap();
        assert_eq!(full.battery, 100);
        // A 7-byte frame still has the level; the optional millivolts are skipped.
        assert_eq!(parse(&reply(42, 0)[..7]).unwrap().battery, 42);
    }

    #[test]
    fn off_no_value_echo_and_wrong_frames_are_refused() {
        for level in [0x65u8, 0xFF] {
            assert!(parse(&reply(level, 4000)).is_err(), "{level} is not a percentage");
        }
        assert!(parse(&request()).is_err(), "the echoed request is not a reply");
        assert!(parse(&[0u8; 64]).is_err());
        let mut wrong = reply(50, 3900);
        wrong[5] = 0x48;
        assert!(parse(&wrong).is_err(), "a charging frame is not a battery frame");
        wrong = reply(50, 3900);
        wrong[0] = 0x0D;
        assert!(parse(&wrong).is_err());
        assert!(parse(&reply(50, 3900)[..6]).is_err());
        let mut pushed = vec![0u8; 64];
        pushed[0] = 0x0D;
        pushed[4] = 0x01;
        pushed[5] = 77;
        assert!(parse(&pushed).is_err(), "a push is not the answer to 0x06");
    }

    #[test]
    fn push_events_cover_level_charging_and_power_only_when_documented() {
        let mut buf = vec![0u8; 8];
        buf[..4].copy_from_slice(&[0x0D, 0x02, 0x03, 0x00]);
        buf[4] = 0x01; buf[5] = 76;
        assert_eq!(parse_push(&buf), Some(Push::Level(76)));
        buf[5] = 101;
        assert_eq!(parse_push(&buf), None);
        buf[4] = 0x0A; buf[5] = 1;
        assert_eq!(parse_push(&buf), Some(Push::Charging(true)));
        buf[5] = 0;
        assert_eq!(parse_push(&buf), Some(Push::Charging(false)));
        buf[5] = 2;
        assert_eq!(parse_push(&buf), None);
        buf[4] = 0x0C; buf[5] = 1;
        assert_eq!(parse_push(&buf), Some(Push::Power(true)));
        buf[5] = 0;
        assert_eq!(parse_push(&buf), Some(Push::Power(false)));
        buf[0] = 0x0C;
        assert_eq!(parse_push(&buf), None);
    }
}
