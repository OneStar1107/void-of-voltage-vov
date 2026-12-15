//! ATK / VXE MouseInfo mice (Octans VAR_ATK_MOUSEINFO).
//!
//! Evidence: Octans `family_request.c` `octans_proto_build/parse_atk_mouseinfo*`
//! and `prototable.h` rows 373B:FFFF on FF A0:0002 / FF88:0088 and 373B:1147
//! (wired, FF A0:0002); myfinder `atk_hechi.py` documents the same 0B 13
//! getMouseInfo layout for the wired/wireless wired-compatible HECHI family.
//!
//! Read-only query: 64-byte Output report `[rid, 0x13, 0...]`; Octans tries
//! report ids 0x0B, 0x08 and 0x06. A reply (Windows buffer includes the report id)
//! starts `[rid, 0x13]`, has byte 3 == 0, and carries charge at [17], level at
//! [18], battery_full at [19], wireless_connected at [20]. Wireless rows require
//! wireless_connected == 1; the wired 1147 row has no radio link flag. Level 0 is
//! never a battery reading. No checksum, no Feature report, no configuration write.

use super::{Error, Reading};

pub const ID: &str = "atk-mouseinfo";
pub const VID: u16 = 0x373B;
pub const PAGE_FFA0: u16 = 0xFFA0;
pub const USAGE_FFA0: u16 = 0x0002;
pub const PAGE_FF88: u16 = 0xFF88;
pub const USAGE_FF88: u16 = 0x0088;
pub const REPORT_LEN: u16 = 64;
pub const MIN_REPORT_LEN: usize = 21;
pub const CMD_GET_MOUSE_INFO: u8 = 0x13;
pub const REPORT_IDS: [u8; 3] = [0x0B, 0x08, 0x06];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub name: &'static str,
    pub conn: &'static str,
    /// 373B:1147 has no radio link; it must accept link byte 0 and level > 0.
    pub wired: bool,
    /// Primary report id from the Octans row; other REPORT_IDS remain candidate
    /// ids only when the HID descriptors declare them for both directions.
    pub report_id: u8,
    pub wildcard_pid: bool,
}

pub const ROWS: &[Row] = &[
    Row {
        pid: 0xFFFF, page: PAGE_FFA0, usage: USAGE_FFA0,
        name: "ATK/VXE MouseInfo Wireless", conn: "rf", wired: false,
        report_id: 0x0B, wildcard_pid: true,
    },
    Row {
        pid: 0xFFFF, page: PAGE_FF88, usage: USAGE_FF88,
        name: "ATK/VXE MouseInfo Wireless", conn: "rf", wired: false,
        report_id: 0x08, wildcard_pid: true,
    },
    Row {
        pid: 0x1147, page: PAGE_FFA0, usage: USAGE_FFA0,
        name: "ATK A9 Pro Max (Wired)", conn: "usb", wired: true,
        report_id: 0x0B, wildcard_pid: false,
    },
];

/// Exact 64-byte Input/Output guard. The two wildcard-PID rows are admitted
/// only on their exact vendor collection pair (FFA0:0002 or FF88:0088); other
/// ATK collections and PHANTOM 8K's FF05:0001 can never reach this protocol.
pub fn admit(
    vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16,
) -> Option<&'static Row> {
    if vid != VID || input_len != REPORT_LEN || output_len != REPORT_LEN {
        return None;
    }
    if let Some(exact) = ROWS.iter().find(|row| {
        !row.wildcard_pid && row.pid == pid && row.page == page && row.usage == usage
    }) {
        return Some(exact);
    }
    ROWS.iter().find(|row| row.wildcard_pid && row.page == page && row.usage == usage)
}

/// One read-only getMouseInfo Output report for the selected report id.
pub fn request(report_id: u8) -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = report_id;
    frame[1] = CMD_GET_MOUSE_INFO;
    frame
}

/// Report ids declared by the HID descriptor for BOTH input and output, with
/// the row's primary id first, then Octans' 0x0B, 0x08, 0x06 order.
pub fn proven_report_ids(row: &Row, input_ids: &[u8], output_ids: &[u8]) -> Vec<u8> {
    let mut order = vec![row.report_id];
    for rid in REPORT_IDS {
        if !order.contains(&rid) {
            order.push(rid);
        }
    }
    order
        .into_iter()
        .filter(|rid| input_ids.contains(rid) && output_ids.contains(rid))
        .collect()
}

/// Parse a numbered Windows-style reply (byte 0 is the request report id).
pub fn parse(reply: &[u8], report_id: u8, wired: bool) -> Result<Reading, Error> {
    if !REPORT_IDS.contains(&report_id) {
        return Err(Error::unexpected(format!("ATK MouseInfo report id {report_id:02X}")));
    }
    if reply.len() < MIN_REPORT_LEN {
        return Err(Error::short(reply.len(), MIN_REPORT_LEN));
    }
    if reply == request(report_id).as_slice() {
        return Err(Error::unexpected("ATK MouseInfo request echoed back"));
    }
    if reply[0] != report_id || reply[1] != CMD_GET_MOUSE_INFO {
        return Err(Error::unexpected(format!(
            "not an ATK MouseInfo {:02X} 13 reply ({:02X} {:02X})", report_id, reply[0], reply[1]
        )));
    }
    if reply[3] != 0 {
        return Err(Error::unexpected(format!("ATK MouseInfo status byte {:02X}", reply[3])));
    }
    let charge = reply[17];
    let level = reply[18];
    let full = reply[19];
    let wireless_connected = reply[20];
    if !wired && wireless_connected != 1 {
        return Err(Error::no_reading(format!(
            "ATK MouseInfo wireless_connected={wireless_connected} (mouse offline/asleep)"
        )));
    }
    if charge > 1 {
        return Err(Error::unexpected(format!("ATK MouseInfo charge flag {charge} not 0/1")));
    }
    if full > 1 {
        return Err(Error::unexpected(format!("ATK MouseInfo battery_full {full} not 0/1")));
    }
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::new(
        level,
        Some(charge == 1),
        format!(
            "ATK MouseInfo getMouseInfo 0x13 rid {:02X}: level {level}% at raw[18], charging {}, full={full}, wireless_connected={wireless_connected}",
            report_id, charge == 1
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(report_id: u8, charge: u8, level: u8, full: u8, connected: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = report_id;
        r[1] = CMD_GET_MOUSE_INFO;
        r[17] = charge;
        r[18] = level;
        r[19] = full;
        r[20] = connected;
        r
    }

    #[test]
    fn rows_require_exact_collection_report_size_and_report_id() {
        assert_eq!(ROWS.len(), 3);
        let fa = admit(VID, 0xFFFF, PAGE_FFA0, USAGE_FFA0, 64, 64).unwrap();
        assert_eq!((fa.conn, fa.report_id, fa.wired), ("rf", 0x0B, false));
        let f8 = admit(VID, 0xFFFF, PAGE_FF88, USAGE_FF88, 64, 64).unwrap();
        assert_eq!((f8.conn, f8.report_id, f8.wired), ("rf", 0x08, false));
        let wired = admit(VID, 0x1147, PAGE_FFA0, USAGE_FFA0, 64, 64).unwrap();
        assert_eq!((wired.name, wired.conn, wired.wired), ("ATK A9 Pro Max (Wired)", "usb", true));
        assert!(admit(VID, 0xFFFF, PAGE_FFA0, 0x0001, 64, 64).is_none());
        assert!(admit(VID, 0xFFFF, PAGE_FF88, 0x0001, 64, 64).is_none());
        assert!(admit(VID, 0xFFFF, 0xFF05, 0x0001, 64, 64).is_none());
        assert!(admit(VID, 0x12F5, 0xFF05, 0x0001, 64, 64).is_none());
        assert!(admit(VID, 0xFFFF, PAGE_FFA0, USAGE_FFA0, 63, 64).is_none());
        assert!(admit(VID, 0xFFFF, PAGE_FFA0, USAGE_FFA0, 64, 63).is_none());
        assert!(admit(0x3554, 0xFFFF, PAGE_FFA0, USAGE_FFA0, 64, 64).is_none());
        assert_eq!(request(0x0B)[0], 0x0B);
        assert_eq!(request(0x0B)[1], 0x13);
        assert!(request(0x0B)[2..].iter().all(|b| *b == 0));
        let row = admit(VID, 0xFFFF, PAGE_FF88, USAGE_FF88, 64, 64).unwrap();
        assert_eq!(proven_report_ids(row, &[0x08], &[0x08]), vec![0x08]);
        assert_eq!(proven_report_ids(row, &[0x0B, 0x06], &[0x0B, 0x06]), vec![0x0B, 0x06]);
        assert!(proven_report_ids(row, &[0x08], &[]).is_empty());
    }

    #[test]
    fn connected_wireless_reply_yields_level_charge_and_full_flag() {
        let r = parse(&reply(0x0B, 0, 84, 0, 1), 0x0B, false).unwrap();
        assert_eq!((r.battery, r.charging), (84, Some(false)));
        let r = parse(&reply(0x0B, 1, 84, 0, 1), 0x0B, false).unwrap();
        assert_eq!((r.battery, r.charging), (84, Some(true)));
        let r = parse(&reply(0x08, 0, 100, 1, 1), 0x08, false).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(false)));
        assert!(r.note.contains("full=1"));
        // The wired 1147 row has no radio link; link/garbage byte 20 does not disqualify it.
        let r = parse(&reply(0x0B, 0, 73, 0, 0), 0x0B, true).unwrap();
        assert_eq!((r.battery, r.charging), (73, Some(false)));
        let r = parse(&reply(0x0B, 1, 73, 0, 200), 0x0B, true).unwrap();
        assert_eq!((r.battery, r.charging), (73, Some(true)));
    }

    #[test]
    fn offline_echo_wrong_id_and_invalid_fields_never_become_battery() {
        assert!(matches!(parse(&reply(0x0B, 0, 50, 0, 0), 0x0B, false), Err(Error::NoReading(_))));
        assert!(parse(&reply(0x0B, 0, 50, 0, 2), 0x0B, false).is_err());
        assert!(parse(&reply(0x0B, 0, 0, 0, 1), 0x0B, false).is_err());
        assert!(parse(&reply(0x0B, 0, 0, 1, 1), 0x0B, false).is_err());
        assert!(parse(&reply(0x0B, 0, 101, 0, 1), 0x0B, false).is_err());
        assert!(parse(&reply(0x0B, 2, 50, 0, 1), 0x0B, false).is_err());
        assert!(parse(&reply(0x0B, 0, 50, 2, 1), 0x0B, false).is_err());
        assert!(parse(&reply(0x08, 0, 50, 0, 1), 0x0B, false).is_err(), "report id must match request");
        let mut wrong_cmd = reply(0x0B, 0, 50, 0, 1);
        wrong_cmd[1] = 0x14;
        assert!(parse(&wrong_cmd, 0x0B, false).is_err());
        let mut wrong_status = reply(0x0B, 0, 50, 0, 1);
        wrong_status[3] = 1;
        assert!(parse(&wrong_status, 0x0B, false).is_err());
        assert!(parse(&request(0x0B), 0x0B, false).is_err(), "query echo is not a reading");
        assert!(parse(&reply(0x0B, 0, 50, 0, 1)[..20], 0x0B, false).is_err());
        assert!(parse(&reply(0x0B, 0, 50, 0, 1), 0x05, false).is_err());
    }
}

