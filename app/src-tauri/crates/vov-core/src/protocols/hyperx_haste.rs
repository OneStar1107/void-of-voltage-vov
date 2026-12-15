//! HyperX Pulsefire Haste Wireless (03F0:028E dongle, 03F0:048E cable).
//!
//! Protocol facts (brands-2026-12-15-a.md does not cover this mouse; the facts
//! are from the WDBM hyperx_haste.rs notes citing OpenMouse's mouse-protocol
//! documentation): vendor collection FF00:0001, 65-byte reports with report id
//! 0x00 (report id is counted in the Windows report length). The read-only
//! query is `00 51` zero-padded to 65 bytes; the reply starts 00 51, carries the
//! level in byte 5 (1..=100; 0 / 0xFF = not known) and the charge state in
//! byte 6 (0 on battery, 1 charging, 2 full). Only this status query is sent.
//! The reference had not verified it on hardware when the snapshot was taken,
//! so the scan marks the protocol documented rather than verified.

use super::{Error, Reading};

pub const VID: u16 = 0x03F0;
pub const PIDS: [u16; 2] = [0x028E, 0x048E];
pub const PAGE: u16 = 0xFF00;
pub const USAGE: u16 = 0x0001;
pub const REPORT_LEN: usize = 65;
pub const NAME: &str = "HyperX Pulsefire Haste Wireless";
const CMD_BATTERY: u8 = 0x51;

pub fn pid_supported(pid: u16) -> bool {
    PIDS.contains(&pid)
}

/// `rf` for the 2.4 GHz dongle, `usb` for the same mouse on its cable.
pub fn connection(pid: u16) -> &'static str {
    if pid == 0x048E { "usb" } else { "rf" }
}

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
    frame[0] = 0x00;
    frame[1] = CMD_BATTERY;
    frame
}

/// Decode a 65-byte input report (report id 0x00 included). The request read
/// back (all zero after the command byte) and an out-of-range level are
/// refused; an unknown charge state is returned as `None`, never as false.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 7 {
        return Err(Error::short(buf.len(), 7));
    }
    if buf[0] != 0x00 || buf[1] != CMD_BATTERY {
        return Err(Error::unexpected(format!(
            "not a HyperX Pulsefire Haste Wireless reply ({:02X} {:02X})",
            buf[0], buf[1]
        )));
    }
    if buf[2..].iter().all(|byte| *byte == 0) {
        return Err(Error::no_reading(
            "HyperX Pulsefire Haste Wireless returned the request echo / an empty frame".to_string(),
        ));
    }
    let level = buf[5];
    if level == 0 || level > 100 {
        return Err(Error::no_reading(format!(
            "HyperX Pulsefire Haste Wireless level byte 0x{level:02X} is not a percentage"
        )));
    }
    let charging = match buf[6] {
        0 => Some(false),
        1 | 2 => Some(true),
        _ => None,
    };
    Ok(Reading::new(
        level,
        charging,
        format!(
            "HyperX Pulsefire Haste Wireless frame: level {level}% at byte 5, state 0x{:02X} at byte 6",
            buf[6]
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(level: u8, state: u8) -> Vec<u8> {
        let mut buf = vec![0u8; REPORT_LEN];
        buf[1] = CMD_BATTERY;
        buf[5] = level;
        buf[6] = state;
        buf
    }

    #[test]
    fn request_is_the_65_byte_unnumbered_status_query() {
        let frame = request();
        assert_eq!(frame.len(), REPORT_LEN);
        assert_eq!(&frame[..2], &[0x00, 0x51]);
        assert!(frame[2..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn admission_requires_the_wireless_or_cable_pid_and_65_byte_reports() {
        for pid in [0x028E, 0x048E] {
            assert!(eligible(0x03F0, pid, 0xFF00, 0x0001, 65, 65));
            assert!(!eligible(0x03F0, pid, 0xFF00, 0x0001, 64, 65));
            assert!(!eligible(0x03F0, pid, 0xFF00, 0x0001, 65, 64));
            assert!(!eligible(0x03F0, pid, 0xFF43, 0x0001, 65, 65));
            assert!(!eligible(0x03F0, pid, 0xFF00, 0x0002, 65, 65));
        }
        assert!(!eligible(0x03F0, 0x0D97, 0xFF00, 0x0001, 65, 65), "Haste 2 is a different protocol");
        assert!(!eligible(0x03F0, 0x028E, 0xFF00, 0x0001, 65, 16));
        assert_eq!(connection(0x028E), "rf");
        assert_eq!(connection(0x048E), "usb");
    }

    #[test]
    fn reply_decodes_level_and_charge_state_at_bytes_5_and_6() {
        let battery = parse(&reply(80, 0)).unwrap();
        assert_eq!(battery.battery, 80);
        assert_eq!(battery.charging, Some(false));
        let charging = parse(&reply(50, 1)).unwrap();
        assert_eq!(charging.battery, 50);
        assert_eq!(charging.charging, Some(true));
        let full = parse(&reply(100, 2)).unwrap();
        assert_eq!(full.charging, Some(true));
        assert!(full.note.contains("state 0x02"));
        let odd = parse(&reply(64, 7)).unwrap();
        assert_eq!(odd.charging, None, "an unknown state byte is not 'not charging'");
    }

    #[test]
    fn echo_zero_unknown_level_and_bad_prefix_are_refused() {
        assert!(parse(&request()).is_err(), "the request read back is not a level");
        assert!(parse(&reply(0, 0)).is_err());
        assert!(parse(&reply(0xFF, 1)).is_err());
        assert!(parse(&reply(101, 0)).is_err());
        assert!(parse(&[0x00, 0x51, 0, 0, 0, 50]).is_err());
        let mut wrong = reply(50, 0);
        wrong[1] = 0x50;
        assert!(parse(&wrong).is_err());
        wrong = reply(50, 0);
        wrong[0] = 0x01;
        assert!(parse(&wrong).is_err());
    }
}
