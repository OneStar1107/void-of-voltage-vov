//! GameSir (盖世小鸡) controller battery protocols.
//!
//! Read-only status queries, re-implemented from public facts in
//! myfinder-device-battery engine/providers/gamesir.py and VigilWatt GameSirCodec:
//! * 3537:1098 / 10BD on FF7A:0001: 65-byte unnumbered report 00 01 01 ...;
//!   reply byte 18 = 1..100% or 0xFF (charging, level unknown).
//! * 3537:100E / 103E / 1050 on FFA0:0001: output report 0x07 32B [07 03 0A 01];
//!   input report 0x06 64B with level at byte 13 (0xFF = charging, 0 = unknown).
//! * Cyclone 2 / G7 Pro family on FFF0:0040: output report 0x0F 64B [0F cmd];
//!   input report 0x12 64B, charging = byte35 bit0, level = byte36 (1..100).

use super::{Error, Reading};

pub const ID: &str = "gamesir";
pub const VID: u16 = 0x3537;

pub fn known_pid(pid: u16) -> bool {
    let (a, b) = status_pad_models();
    a.iter().any(|(p, _, _)| *p == pid)
        || b.iter().any(|(p, _, _)| *p == pid)
        || REPORT12.iter().any(|(p, _, _, _)| *p == pid)
}

pub fn status_pad_models() -> (&'static [(u16, &'static str, &'static str)], &'static [(u16, &'static str, &'static str)]) {
    (
        &[(0x1098, "盖世小鸡 Nova 2", "GameSir Nova 2"), (0x10BD, "盖世小鸡 启明星2 / Nova 2 Lite", "GameSir Nova 2 Lite / Nova Vision"), (0x100F, "盖世小鸡 启明星2 / Nova 2 Lite（有线）", "GameSir Nova 2 Lite (USB)"), (0x1040, "盖世小鸡 Nova", "GameSir Nova")],
        &[(0x100E, "盖世小鸡 NovaPro", "GameSir NovaPro"), (0x103E, "盖世小鸡 超新星", "GameSir Super Nova"), (0x1050, "盖世小鸡 魔蛛 Pro", "GameSir Tarantula Pro")],
    )
}

/// (pid, zh, en, report12 command)
pub const REPORT12: &[(u16, &str, &str, u8)] = &[
    (0x0575, "盖世小鸡 风行者 2", "GameSir Cyclone 2", 0x03),
    (0x100B, "盖世小鸡 风行者 2", "GameSir Cyclone 2", 0x03),
    (0x1035, "盖世小鸡 G7 Pro 8K", "GameSir G7 Pro 8K", 0xF2),
    (0x10C5, "盖世小鸡 G7 Pro 8K", "GameSir G7 Pro 8K", 0xF2),
    (0x10C6, "盖世小鸡 G7 Pro 8K", "GameSir G7 Pro 8K", 0xF2),
    (0x10B7, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10B9, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10C7, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10C8, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10C9, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10CA, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10CB, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10CC, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10CD, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10CE, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10FD, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
    (0x10FE, "盖世小鸡 G7 Pro", "GameSir G7 Pro", 0x0B),
];

pub fn status_pad_request() -> [u8; 65] {
    let mut r = [0u8; 65];
    r[0] = 0x00; r[1] = 0x01; r[2] = 0x01;
    r
}

pub fn parse_status_pad(raw: &[u8]) -> Result<Reading, Error> {
    if raw.len() < 19 { return Err(Error::short(raw.len(), 19)); }
    let buf = if raw.len() >= 20 && raw[0] == 0x00 && raw[1] == 0x01 { &raw[1..] } else { raw };
    if buf.len() < 19 || buf[0] != 0x01 || !buf[2..7].iter().any(|b| *b != 0) {
        return Err(Error::unexpected("not a GameSir FF7A status reply"));
    }
    let val = buf[18];
    if val == 0xFF {
        return Ok(Reading::on_power("GameSir FF7A status: charging, percentage not reported"));
    }
    if (1..=100).contains(&val) {
        return Ok(Reading::new(val, Some(false), format!("GameSir FF7A status byte18 -> {val}%")));
    }
    Err(Error::no_reading(format!("GameSir FF7A status byte18=0x{val:02X} carries no level")))
}

pub fn sapjoy_request() -> [u8; 32] {
    let mut r = [0u8; 32];
    r[..4].copy_from_slice(&[0x07, 0x03, 0x0A, 0x01]);
    r
}

pub fn parse_sapjoy(raw: &[u8]) -> Result<Reading, Error> {
    if raw.len() < 15 { return Err(Error::short(raw.len(), 15)); }
    if raw[0] != 0x06 || raw[2] != 0x0A || raw[3] != 0x01 {
        return Err(Error::unexpected("not a GameSir FFA0 0x06 reply"));
    }
    let val = raw[13];
    if val == 0xFF {
        return Ok(Reading::on_power("GameSir FFA0 status: charging, percentage not reported"));
    }
    if val == 0 { return Err(Error::no_reading("GameSir FFA0 status byte13=0 carries no level")); }
    if val > 100 { return Err(Error::OutOfRange(val as i64)); }
    Ok(Reading::new(val, Some(false), format!("GameSir FFA0 status byte13 -> {val}%")))
}

pub fn report12_request(cmd: u8) -> [u8; 64] {
    let mut r = [0u8; 64];
    r[0] = 0x0F; r[1] = cmd;
    r
}

pub fn parse_report12(raw: &[u8]) -> Result<Reading, Error> {
    if raw.len() < 64 { return Err(Error::short(raw.len(), 64)); }
    if raw[0] != 0x12 || raw[36] > 100 || !raw[1..].iter().any(|b| *b != 0) {
        return Err(Error::unexpected("not a GameSir FFF0 input report 0x12"));
    }
    let charging = raw[35] & 1 != 0;
    let level = raw[36];
    if level == 0 && !charging {
        return Err(Error::no_reading("GameSir FFF0 reports 0% while discharging (offline placeholder)"));
    }
    Ok(Reading::new(level, Some(charging), format!("GameSir FFF0 report 0x12: {level}%, charging={charging}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_pad_parses_with_and_without_report_id() {
        let mut body = vec![0u8; 65]; body[0] = 0; body[1] = 1; body[2] = 1; body[3] = 1; body[1 + 18] = 42;
        assert_eq!(parse_status_pad(&body).unwrap().battery, 42);
        let mut raw = vec![0u8; 64]; raw[0] = 1; raw[5] = 1; raw[18] = 88;
        assert_eq!(parse_status_pad(&raw).unwrap().battery, 88);
        raw[18] = 0xFF; assert!(parse_status_pad(&raw).unwrap().on_power);
    }

    #[test]
    fn sapjoy_and_report12_parse_documented_offsets() {
        let mut s = vec![0u8; 64]; s[0] = 6; s[2] = 0x0A; s[3] = 0x01; s[13] = 73;
        assert_eq!(parse_sapjoy(&s).unwrap().battery, 73);
        let mut r = vec![0u8; 64]; r[0] = 0x12; r[35] = 1; r[36] = 64;
        let read = parse_report12(&r).unwrap();
        assert_eq!((read.battery, read.charging), (64, Some(true)));
        r[36] = 0; r[35] = 0; assert!(parse_report12(&r).is_err());
    }
}
