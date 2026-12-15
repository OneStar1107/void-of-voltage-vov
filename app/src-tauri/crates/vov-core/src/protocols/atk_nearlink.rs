//! ATK NearLink EVISION mice (373B:108C/1179 wireless, 108B/1156/11B5 wired).
//!
//! Exact collection FFB2:0001, 64-byte report id 0x05 (wireless) or 0x04
//! (wired). One Output report asks power_info 0x1A:
//! `[rid, seq, 00, 1A, 00 x60]`. The 64-byte Input reply must echo the report
//! id and sequence, carry status 0x00/0x1A, not be all-zero after the report
//! id, and not be the request echo. Byte 8 is the level (1..=100), byte 9 is
//! the charging flag (0/1). No Feature report, no pairing or config write.

use super::{Error, Reading};

pub const ID: &str = "atk-nearlink";
pub const VID: u16 = 0x373B;
pub const PAGE: u16 = 0xFFB2;
pub const USAGE: u16 = 0x0001;
pub const REPORT_LEN: u16 = 64;
pub const CMD_POWER_INFO: u8 = 0x1A;
pub const DATA_OFFSET: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub report_id: u8,
    pub name: &'static str,
    pub conn: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { pid: 0x108C, report_id: 0x05, name: "ATK X1 NearLink", conn: "rf" },
    Row { pid: 0x1179, report_id: 0x05, name: "ATK F1 NearLink", conn: "rf" },
    Row { pid: 0x108B, report_id: 0x04, name: "ATK X1 NearLink (wired)", conn: "usb" },
    Row { pid: 0x1156, report_id: 0x04, name: "ATK F1 NearLink (wired)", conn: "usb" },
    Row { pid: 0x11B5, report_id: 0x04, name: "ATK A9 Ultimate NearLink (wired)", conn: "usb" },
];

/// Exact VID/PID/collection and descriptor capacity guard: both the Input and
/// Output reports are 64 bytes. The report id comes from the exact PID row.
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

pub fn request(report_id: u8, seq: u8) -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = report_id;
    frame[1] = seq;
    frame[3] = CMD_POWER_INFO;
    frame
}

pub fn parse(reply: &[u8], report_id: u8, seq: u8) -> Result<Reading, Error> {
    if reply.len() < REPORT_LEN as usize {
        return Err(Error::short(reply.len(), REPORT_LEN as usize));
    }
    if reply.len() != REPORT_LEN as usize {
        return Err(Error::unexpected(format!("ATK NearLink report length {} != 64", reply.len())));
    }
    if reply[0] != report_id {
        return Err(Error::unexpected(format!("ATK NearLink report id {:02X} != {:02X}", reply[0], report_id)));
    }
    if reply[1] != seq || reply[2] != 0 {
        return Err(Error::unexpected("ATK NearLink sequence mismatch"));
    }
    if reply[3..].iter().all(|byte| *byte == 0) {
        return Err(Error::no_reading("ATK NearLink all-zero payload (mouse offline/asleep)".to_string()));
    }
    if reply[3] != 0x00 && reply[3] != CMD_POWER_INFO {
        return Err(Error::unexpected(format!("ATK NearLink status/command {:02X}", reply[3])));
    }
    if reply == request(report_id, seq).as_slice() {
        return Err(Error::unexpected("ATK NearLink request echoed back"));
    }
    let level = reply[1 + DATA_OFFSET];
    let charge = reply[1 + DATA_OFFSET + 1];
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if charge > 1 {
        return Err(Error::unexpected(format!("ATK NearLink charging flag {charge} not 0/1")));
    }
    Ok(Reading::new(
        level,
        Some(charge == 1),
        format!("ATK NearLink FFB2 power_info 0x1A rid {:02X} seq {:02X}: level {}% at byte 8, charging {}", report_id, seq, level, charge == 1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(rid: u8, seq: u8, level: u8, charge: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = rid;
        r[1] = seq;
        r[3] = 0x1A;
        r[8] = level;
        r[9] = charge;
        r
    }

    #[test]
    fn rows_use_exact_wireless_and_wired_report_ids() {
        for (pid, rid, conn) in [(0x108C, 5, "rf"), (0x1179, 5, "rf"), (0x108B, 4, "usb"), (0x1156, 4, "usb"), (0x11B5, 4, "usb")] {
            let row = admit(VID, pid, PAGE, USAGE, 64, 64).unwrap();
            assert_eq!(row.report_id, rid);
            assert_eq!(row.conn, conn);
        }
        assert!(admit(VID, 0x108C, PAGE, USAGE, 63, 64).is_none());
        assert!(admit(VID, 0x108C, PAGE, USAGE, 64, 65).is_none());
        assert!(admit(VID, 0x108C, 0xFF05, USAGE, 64, 64).is_none());
        assert!(admit(VID, 0x12F5, PAGE, USAGE, 64, 64).is_none(), "PHANTOM 8K never matches");
        assert!(admit(VID, 0xFFFF, PAGE, USAGE, 64, 64).is_none());
    }

    #[test]
    fn request_and_reply_offsets_match_the_evidence() {
        assert_eq!(&request(0x05, 1)[..6], &[0x05, 0x01, 0x00, 0x1A, 0x00, 0x00]);
        assert_eq!(&request(0x04, 0xFE)[..4], &[0x04, 0xFE, 0x00, 0x1A]);
        let r = parse(&reply(0x05, 1, 77, 0), 0x05, 1).unwrap();
        assert_eq!(r.battery, 77);
        assert_eq!(r.charging, Some(false));
        let r = parse(&reply(0x04, 0xFE, 100, 1), 0x04, 0xFE).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(true));
        assert!(parse(&reply(0x04, 0xFE, 100, 0), 0x05, 0xFE).is_err(), "report id must match");
        assert!(parse(&reply(0x04, 0xFD, 100, 0), 0x04, 0xFE).is_err(), "sequence must match");
    }

    #[test]
    fn echo_zero_offline_and_bad_values_are_rejected() {
        let req = request(0x05, 9);
        assert!(parse(&req, 0x05, 9).is_err(), "exact echo is not a reading");
        let mut zero = vec![0u8; 64];
        zero[0] = 0x05;
        zero[1] = 9;
        assert!(parse(&zero, 0x05, 9).is_err());
        let mut bad_status = reply(0x05, 9, 50, 0);
        bad_status[3] = 0xFF;
        assert!(parse(&bad_status, 0x05, 9).is_err());
        assert!(parse(&reply(0x05, 9, 0, 0), 0x05, 9).is_err());
        assert!(parse(&reply(0x05, 9, 101, 0), 0x05, 9).is_err());
        assert!(parse(&reply(0x05, 9, 50, 2), 0x05, 9).is_err());
        assert!(parse(&reply(0x05, 9, 50, 0)[..63], 0x05, 9).is_err());
        let mut no_status = reply(0x05, 9, 50, 0);
        no_status[3] = 0x00;
        assert!(parse(&no_status, 0x05, 9).is_ok(), "status 0x00 is accepted too");
    }
}
