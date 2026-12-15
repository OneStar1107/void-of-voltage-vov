//! ATK / VXE 0xFF05 V2 (64-byte) mice — e.g. ATK A9 PLUS 2.0 / 3.0.
//!
//! Facts from docs and open implementations (X-Battery atk_nano.rs, BatteryHub
//! atk.rs, HaloBattery atk_bitmouse.py, mouse-battery): VID 0x373B, collection
//! 0xFF05:0001, 64-byte output report 0x08 with the 0x72 V2 marker.
//!
//! Frame: [08][sum bytes2..63][72][02][00][target][cmd][01][data...]
//! target: 1 = mouse behind the receiver (0x1216 / 0x11DC wireless), 0 = direct /
//! wired. Commands: 0x07 battery (payload [level, mvLo, mvHi?], level 1..100),
//! 0x0F charging (1 or 0x3B = charging), 0x4A identify ([.., cid, mid, ..]),
//! 0x81 dongle online (payload[0] != 0).
//!
//! Reply after the report id: [72][status][?][00][cmd][len][payload...]; status
//! 0 is the only success accepted (0xFF is the error reply). Targets and PIDs
//! that open sources disagree about (wired 0x1264 vs Nearlink 0x1263) are tried
//! with both targets by the IO layer; classification stays exact.

use super::{Error, Reading};

pub const ID: &str = "atk-nano";

pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub name: &'static str,
    pub conn: &'static str,
    /// Preferred target. 1 = mouse behind the dongle, 0 = direct/wired.
    pub target: u8,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x373B, pid: 0x1216, page: 0xFF05, usage: 0x0001, name: "ATK / VXE 鼠标", conn: "rf", target: 1 },
    Row { vid: 0x373B, pid: 0x11DC, page: 0xFF05, usage: 0x0001, name: "ATK 8K NANO 鼠标", conn: "rf", target: 1 },
    Row { vid: 0x373B, pid: 0x1263, page: 0xFF05, usage: 0x0001, name: "ATK A9 PLUS 2.0 NK", conn: "rf", target: 1 },
    Row { vid: 0x373B, pid: 0x12DC, page: 0xFF05, usage: 0x0001, name: "VXE R1 SE+", conn: "rf", target: 1 },
    Row { vid: 0x373B, pid: 0x133F, page: 0xFF05, usage: 0x0001, name: "VXE R1 SE+ 1K", conn: "rf", target: 1 },
    Row { vid: 0x373B, pid: 0x1264, page: 0xFF05, usage: 0x0001, name: "ATK / VXE 鼠标", conn: "usb", target: 0 },
    Row { vid: 0x373B, pid: 0x124C, page: 0xFF05, usage: 0x0001, name: "VXE R1 NK", conn: "usb", target: 0 },
    Row { vid: 0x373B, pid: 0x1222, page: 0xFF05, usage: 0x0001, name: "ATK A9 SE NK", conn: "rf", target: 1 },
    Row { vid: 0x373B, pid: 0x130F, page: 0xFF05, usage: 0x0001, name: "ATK A9 SE NK", conn: "rf", target: 1 },
];

pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter().find(|r| r.vid == vid && r.pid == pid && r.page == page && r.usage == usage)
}

pub const CMD_BATTERY: u8 = 0x07;
pub const CMD_CHARGE: u8 = 0x0F;
pub const CMD_IDENTIFY: u8 = 0x4A;
pub const CMD_ONLINE: u8 = 0x81;

pub fn frame(target: u8, cmd: u8, data: &[u8]) -> [u8; 64] {
    let mut r = [0u8; 64];
    r[0] = 0x08;
    r[2] = 0x72;
    r[3] = 0x02;
    r[4] = 0x00;
    r[5] = target;
    r[6] = cmd;
    r[7] = 0x01;
    let n = data.len().min(56);
    r[8..8 + n].copy_from_slice(&data[..n]);
    r[1] = r[2..].iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    r
}

/// Decode a V2 reply, returning its payload. Accepts the report with or without
/// a leading 0x08 report id (Windows HID reads may include it).
pub fn payload<'a>(reply: &'a [u8], cmd: u8) -> Option<&'a [u8]> {
    let body = if reply.first() == Some(&0x08) { &reply[1..] } else { reply };
    if body.len() < 7 || body[0] != 0x72 || body[1] != 0 || body[3] != 0 || body[4] != cmd {
        return None;
    }
    let len = body[5] as usize;
    if len == 0 || 6 + len > body.len() {
        return None;
    }
    Some(&body[6..6 + len])
}

pub fn parse_battery(reply: &[u8]) -> Result<Reading, Error> {
    let p = payload(reply, CMD_BATTERY).ok_or_else(|| Error::no_reading("not an ATK V2 0x07 battery reply".to_string()))?;
    if p.len() == 2 {
        return Err(Error::short(p.len(), 1));
    }
    if p.is_empty() || p[0] == 0 || p[0] > 100 {
        return Err(Error::OutOfRange(p.first().copied().unwrap_or(0) as i64));
    }
    let mv = if p.len() >= 3 {
        let v = u16::from_le_bytes([p[1], p[2]]);
        (1000..=6000).contains(&v).then_some(v)
    } else { None };
    Ok(Reading::new(p[0], None, match mv {
        Some(mv) => format!("ATK V2 0x07: level {}% at payload[0], {} mV LE", p[0], mv),
        None => format!("ATK V2 0x07: level {}% at payload[0]", p[0]),
    }))
}

pub fn parse_charge(reply: &[u8]) -> Option<bool> {
    let p = payload(reply, CMD_CHARGE)?;
    Some(p[0] == 1 || p[0] == 0x3B)
}

pub fn parse_online(reply: &[u8]) -> Option<bool> {
    let p = payload(reply, CMD_ONLINE)?;
    Some(p[0] != 0)
}

pub fn parse_identity(reply: &[u8]) -> Option<[u8; 2]> {
    let p = payload(reply, CMD_IDENTIFY)?;
    if p.len() < 3 { return None; }
    let id = [p[1], p[2]];
    (id != [0, 0] && id != [0xFF, 0xFF]).then_some(id)
}

pub fn identity_name(id: Option<[u8; 2]>) -> Option<&'static str> {
    match id? {
        [2, 34] => Some("ATK A9 Plus 3.0"),
        [2, 1] | [2, 14] | [2, 27] => Some("ATK Dragonfly A9 Pro Max 2.0"),
        [2, 8] => Some("VXE R1 NK"),
        [2, 19] => Some("VXE Dragonfly R2"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_reply(cmd: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x08, 0x72, 0x00, 0x05, 0x00, cmd, payload.len() as u8];
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn battery_frame_matches_the_documented_wireless_bytes() {
        let f = frame(1, CMD_BATTERY, &[]);
        assert_eq!(&f[..8], &[0x08, 0x7D, 0x72, 0x02, 0x00, 0x01, 0x07, 0x01]);
        assert!(f[8..].iter().all(|b| *b == 0));
        assert_eq!(frame(1, CMD_CHARGE, &[])[1], 0x85);
        assert_eq!(frame(0, CMD_CHARGE, &[])[1], 0x84);
        assert_eq!(frame(1, CMD_BATTERY, &[])[1], frame(1, CMD_BATTERY, &[])[2..].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    }

    #[test]
    fn battery_parse_reads_level_voltage_and_rejects_errors() {
        let mut r = ok_reply(CMD_BATTERY, &[63, 0x0A, 0x0D]); // 3338 mV
        let rd = parse_battery(&r).unwrap();
        assert_eq!(rd.battery, 63);
        assert!(rd.note.contains("3338 mV"));
        r = ok_reply(CMD_BATTERY, &[63]);
        assert_eq!(parse_battery(&r).unwrap().battery, 63);
        assert!(parse_battery(&ok_reply(CMD_BATTERY, &[0])).is_err());
        assert!(parse_battery(&ok_reply(CMD_BATTERY, &[101])).is_err());
        assert!(parse_battery(&ok_reply(CMD_BATTERY, &[63, 1])).is_err());
        let mut err = ok_reply(CMD_BATTERY, &[63]);
        err[2] = 0xFF;
        assert!(parse_battery(&err).is_err(), "error status 0xFF is never a reading");
        assert_eq!(parse_battery(&r).is_ok(), true);
    }

    #[test]
    fn replies_work_with_or_without_the_report_id() {
        let with = ok_reply(CMD_CHARGE, &[1]);
        let without = &with[1..];
        assert_eq!(parse_charge(&with), Some(true));
        assert_eq!(parse_charge(without), Some(true));
        assert_eq!(parse_charge(&ok_reply(CMD_CHARGE, &[0x3B])), Some(true));
        assert_eq!(parse_charge(&ok_reply(CMD_CHARGE, &[0])), Some(false));
        assert_eq!(parse_online(&ok_reply(CMD_ONLINE, &[1])), Some(true));
        assert_eq!(parse_online(&ok_reply(CMD_ONLINE, &[0])), Some(false));
        let id = ok_reply(CMD_IDENTIFY, &[0, 2, 34, 0]);
        assert_eq!(parse_identity(&id), Some([2, 34]));
        assert_eq!(identity_name(Some([2, 34])), Some("ATK A9 Plus 3.0"));
    }

    #[test]
    fn rows_cover_a9_plus_families_without_overreaching() {
        assert_eq!(ROWS.len(), 9);
        assert_eq!(row_for(0x373B, 0x1216, 0xFF05, 0x0001).unwrap().target, 1);
        assert_eq!(row_for(0x373B, 0x1263, 0xFF05, 0x0001).unwrap().name, "ATK A9 PLUS 2.0 NK");
        assert_eq!(row_for(0x373B, 0x1222, 0xFF05, 0x0001).unwrap().name, "ATK A9 SE NK");
        assert_eq!(row_for(0x373B, 0x130F, 0xFF05, 0x0001).unwrap().name, "ATK A9 SE NK");
        assert!(row_for(0x373B, 0x1216, 0xFF02, 0x0002).is_none());
        assert!(row_for(0x3554, 0x1216, 0xFF05, 0x0001).is_none());
    }
}
