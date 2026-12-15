//! ATK HECI / HECHI mouse receivers: 373B:1196 (A9 PRO MAX 8K) and
//! 373B:1148 (HECHI 1K).
//!
//! Exact collection FFA0:0002, report id 0x0B (11), 64-byte Input and Output
//! reports. One read-only getMouseInfo request: `0B 13` plus zeros (64 bytes).
//! A valid reply starts `0B 13`; raw[20] must be wireless_connected == 1, raw[17]
//! is batteryCharge (0/1), raw[18] is batteryLevel (1..=100), raw[19] is
//! battery_full (0/1). The request echo and disconnected frames are rejected.

use super::{Error, Reading};

pub const ID: &str = "atk-hechi";
pub const VID: u16 = 0x373B;
pub const PAGE: u16 = 0xFFA0;
pub const USAGE: u16 = 0x0002;
pub const REPORT_ID: u8 = 0x0B;
pub const REPORT_LEN: u16 = 64;
pub const CMD_GET_MOUSE_INFO: u8 = 0x13;
pub const BASE_OFFSET: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { pid: 0x1196, name: "ATK A9 PRO MAX 8K" },
    Row { pid: 0x1148, name: "ATK HECHI 1K Mouse" },
];

/// Exact VID/PID/collection and 64-byte Input/Output guard.
pub fn admit(
    vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16,
) -> Option<&'static Row> {
    if vid != VID || page != PAGE || usage != USAGE {
        return None;
    }
    if input_len != REPORT_LEN || output_len != REPORT_LEN {
        return None;
    }
    ROWS.iter().find(|row| row.pid == pid)
}

pub fn request() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = REPORT_ID;
    frame[1] = CMD_GET_MOUSE_INFO;
    frame
}

pub fn parse(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < REPORT_LEN as usize {
        return Err(Error::short(reply.len(), REPORT_LEN as usize));
    }
    if reply.len() != REPORT_LEN as usize {
        return Err(Error::unexpected(format!("ATK HECHI report length {} != 64", reply.len())));
    }
    if reply[0] != REPORT_ID || reply[1] != CMD_GET_MOUSE_INFO {
        return Err(Error::unexpected(format!("not an ATK HECHI 0B 13 reply ({:02X} {:02X})", reply[0], reply[1])));
    }
    if reply == request().as_slice() {
        return Err(Error::unexpected("ATK HECHI request echoed back"));
    }
    let payload = &reply[1..];
    let charge = payload[BASE_OFFSET + 13];
    let level = payload[BASE_OFFSET + 14];
    let full = payload[BASE_OFFSET + 15];
    let wireless_connected = payload[BASE_OFFSET + 16];
    if wireless_connected != 1 {
        return Err(Error::no_reading(format!("ATK HECHI wireless_connected={wireless_connected} (mouse offline/asleep)")));
    }
    if charge > 1 {
        return Err(Error::unexpected(format!("ATK HECHI charge flag {charge} not 0/1")));
    }
    if full > 1 {
        return Err(Error::unexpected(format!("ATK HECHI battery_full {full} not 0/1")));
    }
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::new(
        level,
        Some(charge == 1),
        format!("ATK HECHI FFA0 report 0x0B getMouseInfo 0x13: level {level}% at raw[18], charging {}, full={full}, wireless_connected=1", charge == 1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(charge: u8, level: u8, full: u8, connected: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = REPORT_ID;
        r[1] = CMD_GET_MOUSE_INFO;
        r[17] = charge;
        r[18] = level;
        r[19] = full;
        r[20] = connected;
        r
    }

    #[test]
    fn request_and_rows_are_exact() {
        assert_eq!(&request()[..3], &[0x0B, 0x13, 0x00]);
        assert!(request()[3..].iter().all(|b| *b == 0));
        assert_eq!(admit(VID, 0x1196, PAGE, USAGE, 64, 64).unwrap().name, "ATK A9 PRO MAX 8K");
        assert_eq!(admit(VID, 0x1148, PAGE, USAGE, 64, 64).unwrap().name, "ATK HECHI 1K Mouse");
        assert!(admit(VID, 0x1196, 0xFF02, USAGE, 64, 64).is_none());
        assert!(admit(VID, 0x1196, PAGE, 0x0001, 64, 64).is_none());
        assert!(admit(VID, 0x1196, PAGE, USAGE, 63, 64).is_none());
        assert!(admit(VID, 0x1196, PAGE, USAGE, 64, 63).is_none());
        assert!(admit(VID, 0x12F5, PAGE, USAGE, 64, 64).is_none());
        assert!(admit(VID, 0xFFFF, PAGE, USAGE, 64, 64).is_none());
    }

    #[test]
    fn connected_reply_carries_level_charge_and_full() {
        let r = parse(&reply(0, 55, 0, 1)).unwrap();
        assert_eq!(r.battery, 55);
        assert_eq!(r.charging, Some(false));
        let r = parse(&reply(1, 100, 1, 1)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(true));
        assert!(r.note.contains("full=1"));
    }

    #[test]
    fn offline_echo_and_invalid_fields_are_rejected() {
        assert!(parse(&reply(0, 55, 0, 0)).is_err(), "wireless_connected==0 is offline");
        assert!(parse(&reply(0, 0, 0, 1)).is_err());
        assert!(parse(&reply(0, 101, 0, 1)).is_err());
        assert!(parse(&reply(2, 55, 0, 1)).is_err());
        assert!(parse(&reply(0, 55, 2, 1)).is_err());
        let mut wrong_id = reply(0, 55, 0, 1);
        wrong_id[0] = 0x0C;
        assert!(parse(&wrong_id).is_err());
        let mut wrong_cmd = reply(0, 55, 0, 1);
        wrong_cmd[1] = 0x14;
        assert!(parse(&wrong_cmd).is_err());
        assert!(parse(&request()).is_err(), "echo is rejected");
        assert!(parse(&reply(0, 55, 0, 1)[..63]).is_err());
    }
}
