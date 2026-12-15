//! HyperX Cloud Alpha Wireless (03F0:098D) status protocol.
//!
//! Protocol facts only (docs/research/brands-2026-12-15-a.md and
//! protocol-expand-2026-12-15.md): FF43:0202, mi_03 col01, 31-byte reports,
//! report id 0x21, feature report length 0. Four read-only status queries are
//! used: link, battery, charging, then link again. The final link check is
//! mandatory because the dongle retains a cached battery level after the
//! headset powers off.

use super::{Error, Reading};

pub const VID: u16 = 0x03F0;
pub const PID: u16 = 0x098D;
pub const PAGE: u16 = 0xFF43;
pub const USAGE: u16 = 0x0202;
pub const REPORT_LEN: usize = 31;
pub const NAME: &str = "HyperX Cloud Alpha Wireless";

const CMD_LINK: u8 = 0x03;
const CMD_BATTERY: u8 = 0x0B;
const CMD_CHARGING: u8 = 0x0C;

/// Strict admission gate: the exact vendor collection, X-Battery's interface
/// and collection guard, and the descriptor's report capacities. A collection
/// on another interface or with another length is recognised by the scan but
/// never queried.
pub fn eligible(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
    path: &str,
) -> bool {
    vid == VID
        && pid == PID
        && page == PAGE
        && usage == USAGE
        && input_len as usize == REPORT_LEN
        && output_len as usize == REPORT_LEN
        && feature_len == 0
        && path_guard(path)
}

fn path_guard(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let mut interface_03 = false;
    let mut collection_01 = false;
    for part in lower.split('&') {
        if part == "mi_03" {
            interface_03 = true;
        } else if part == "col01" || part.starts_with("col01#") {
            collection_01 = true;
        }
    }
    interface_03 && collection_01
}

fn frame(cmd: u8) -> [u8; REPORT_LEN] {
    let mut request = [0u8; REPORT_LEN];
    request[0] = 0x21;
    request[1] = 0xBB;
    request[2] = cmd;
    request
}

pub fn link_request() -> [u8; REPORT_LEN] {
    frame(CMD_LINK)
}

pub fn battery_request() -> [u8; REPORT_LEN] {
    frame(CMD_BATTERY)
}

pub fn charging_request() -> [u8; REPORT_LEN] {
    frame(CMD_CHARGING)
}

fn prefix(buf: &[u8], cmd: u8) -> Result<(), Error> {
    if buf.len() < 4 {
        return Err(Error::short(buf.len(), 4));
    }
    if buf[0] != 0x21 || buf[1] != 0xBB {
        return Err(Error::unexpected(format!(
            "not a HyperX Cloud Alpha Wireless frame ({:02X} {:02X})",
            buf[0], buf[1]
        )));
    }
    if buf[2] != cmd {
        return Err(Error::no_reading(format!(
            "HyperX Cloud Alpha Wireless reply type 0x{:02X}, expected 0x{:02X}",
            buf[2], cmd
        )));
    }
    if buf == &frame(cmd)[..] {
        return Err(Error::no_reading(format!(
            "HyperX Cloud Alpha Wireless echoed the 0x{cmd:02X} request",
        )));
    }
    Ok(())
}

/// A link reply is 21 BB 03 VV: 1 = headset off/unlinked, 2 = connected.
pub fn parse_link(buf: &[u8]) -> Result<bool, Error> {
    prefix(buf, CMD_LINK)?;
    match buf[3] {
        1 => Ok(false),
        2 => Ok(true),
        state => Err(Error::no_reading(format!(
            "HyperX Cloud Alpha Wireless link state 0x{state:02X} is neither off (1) nor connected (2)",
        ))),
    }
}

/// Battery reply: 21 BB 0B LL, with LL in 1..=100. Zero is not a battery level.
pub fn parse_battery(buf: &[u8]) -> Result<Reading, Error> {
    prefix(buf, CMD_BATTERY)?;
    let level = buf[3];
    if level == 0 {
        return Err(Error::no_reading(
            "HyperX Cloud Alpha Wireless battery frame reports 0% (no fresh level)".to_string(),
        ));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::without_charge(
        level,
        format!(
            "HyperX Cloud Alpha Wireless battery frame: level {}% at byte 3; link verified",
            level
        ),
    ))
}

/// Charging reply: 21 BB 0C VV with VV 1 = charging, 0 = not charging.
pub fn parse_charging(buf: &[u8]) -> Result<bool, Error> {
    prefix(buf, CMD_CHARGING)?;
    match buf[3] {
        0 => Ok(false),
        1 => Ok(true),
        state => Err(Error::no_reading(format!(
            "HyperX Cloud Alpha Wireless charging state 0x{state:02X} is not 0 or 1",
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = r"\\?\hid#vid_03f0&pid_098d&mi_03&col01#7&abc&0&0000";

    #[test]
    fn requests_are_the_three_documented_31_byte_status_queries() {
        let link = link_request();
        assert_eq!(link.len(), REPORT_LEN);
        assert_eq!(&link[..3], &[0x21, 0xBB, 0x03]);
        assert!(link[3..].iter().all(|byte| *byte == 0));
        assert_eq!(&battery_request()[..3], &[0x21, 0xBB, 0x0B]);
        assert_eq!(&charging_request()[..3], &[0x21, 0xBB, 0x0C]);
        assert_eq!(battery_request().len(), REPORT_LEN);
        assert_eq!(charging_request().len(), REPORT_LEN);
    }

    #[test]
    fn admission_requires_the_exact_collection_interface_and_descriptor_lengths() {
        assert!(eligible(VID, PID, PAGE, USAGE, 31, 31, 0, PATH));
        assert!(!eligible(VID, PID, PAGE, USAGE, 31, 31, 0, &PATH.replace("mi_03", "mi_02")),
            "the sibling interface must never receive the query");
        assert!(!eligible(VID, PID, PAGE, USAGE, 31, 31, 0, &PATH.replace("col01", "col02")),
            "another collection on the same interface is not admitted");
        assert!(!eligible(VID, PID, PAGE, USAGE, 31, 31, 2, PATH),
            "a non-zero feature report capacity is a different descriptor");
        assert!(!eligible(VID, PID, PAGE, USAGE, 30, 31, 0, PATH));
        assert!(!eligible(VID, PID, PAGE, USAGE, 31, 32, 0, PATH));
        assert!(!eligible(VID, 0x0AC1, PAGE, USAGE, 31, 31, 0, PATH));
        assert!(!eligible(VID, PID, 0xFF90, USAGE, 31, 31, 0, PATH));
        assert!(!eligible(VID, PID, PAGE, 0x0001, 31, 31, 0, PATH));
    }

    #[test]
    fn link_parser_distinguishes_connected_off_and_invalid_or_echo_frames() {
        let mut buf = link_request();
        buf[3] = 2;
        assert_eq!(parse_link(&buf), Ok(true));
        buf[3] = 1;
        assert_eq!(parse_link(&buf), Ok(false));
        buf[3] = 0;
        assert!(parse_link(&buf).is_err());
        buf[3] = 3;
        assert!(parse_link(&buf).is_err());
        assert!(parse_link(&link_request()).is_err(), "an echo is not an answer");
        assert!(parse_link(&[0x21, 0xBB, 0x03]).is_err());
        buf[1] = 0xAA;
        assert!(parse_link(&buf).is_err());
    }

    #[test]
    fn battery_parser_accepts_only_1_through_100_and_rejects_stale_zero_or_echo() {
        let mut buf = battery_request();
        for level in [1u8, 27, 100] {
            buf[3] = level;
            let reading = parse_battery(&buf).expect("valid level");
            assert_eq!(reading.battery, level);
            assert_eq!(reading.charging, None);
            assert_eq!(reading.on_power, false);
        }
        buf[3] = 0;
        assert!(parse_battery(&buf).is_err(), "0% is never a reading");
        buf[3] = 101;
        assert!(parse_battery(&buf).is_err());
        assert!(parse_battery(&battery_request()).is_err());
        assert!(parse_battery(&[0x21, 0xBB, 0x0B]).is_err());
        let mut wrong = battery_request();
        wrong[2] = 0x0C;
        wrong[3] = 50;
        assert!(parse_battery(&wrong).is_err());
    }

    #[test]
    fn charging_parser_accepts_only_zero_or_one_and_rejects_echo_and_other_states() {
        let mut buf = charging_request();
        buf[4] = 0x5A;
        buf[3] = 1;
        assert_eq!(parse_charging(&buf), Ok(true));
        buf[3] = 0;
        assert_eq!(parse_charging(&buf), Ok(false));
        buf[3] = 2;
        assert!(parse_charging(&buf).is_err());
        buf[3] = 0xFF;
        assert!(parse_charging(&buf).is_err());
        assert!(parse_charging(&charging_request()).is_err());
        assert!(parse_charging(&[0x21, 0xBB, 0x0C]).is_err());
    }
}
