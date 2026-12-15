//! Rapoo (VID 0x24AE) passive input families — zero-write listeners.
//!
//! Facts: myfinder `engine/providers/rapoo.py` + `rapoo_vt9.py` (verification
//! grade C, not hardware-verified here), X-Battery `rapoo.rs` / `rapoo_vt3pro.rs`
//! and `docs/research/myf-compat.json`. Three families push battery reports; no
//! request is ever sent:
//!
//! * nRF54L VT mice (69 wireless PIDs, FF00:0002 Input 0x07, >= 9 bytes):
//!   byte 8 = level, byte 7 = state (1 not charging, 2/3 charging, any other
//!   value leaves charging unknown). VT3S (1411) pushes about every 3 s.
//! * VT9 passive family: 1200/1205/1211/1214/1244/1601/1851/185A/4405 on
//!   FF00:0002 and 1221 (VT9 PRO Dual 8K) on FF00:000E. Input 0xBB, >= 7 bytes,
//!   byte 1 == 0xB0, byte 5 in 1/2, byte 6 = level. No source we trust proves a
//!   charging bit for this frame, so charging stays unknown.
//! * V700DIY-98 Long Battery Edition keyboard (1924 receiver rf / 4824 cable
//!   usb, FF00:0002 or FF00:000E): Input 0xBD sub 0x01 (state 1/2, level byte
//!   8) or fallback Input 0x07 (state 1..3, level byte 8).
//!
//! A zero level is treated as "no measurement" (VOV never shows 0%); the
//! reference readers accept 0 as a percentage. Names are the reference names;
//! the keyboard's full Long Battery Edition suffix exceeds the 32-character
//! device schema, so it is shortened to V700DIY-98.

use super::{Error, Reading};

pub const ID: &str = "rapoo";
pub const VID: u16 = 0x24AE;
pub const PAGE: u16 = 0xFF00;
pub const USAGE: u16 = 0x0002;
pub const KEYBOARD_USAGE: u16 = 0x000E;
pub const INPUT_ID: u8 = 0x07;
pub const VT9_INPUT_ID: u8 = 0xBB;
pub const KEYBOARD_INPUT_ID: u8 = 0xBD;
pub const MIN_LEN: usize = 9;
pub const VT9_MIN_LEN: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// VT nRF54L mice: FF00:0002 Input 0x07.
    Nrf54L,
    /// VT9 passive mice: FF00:0002 (1221: FF00:000E) Input 0xBB.
    Vt9,
    /// V700DIY-98 keyboard: FF00:0002 / FF00:000E, Input 0xBD 01 or 0x07.
    V700Diy,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub name: &'static str,
    pub family: Family,
    pub kind: &'static str,
    pub conn: &'static str,
}

const fn nrf54l(pid: u16, name: &'static str) -> Row {
    Row { vid: VID, pid, page: PAGE, usage: USAGE, name, family: Family::Nrf54L, kind: "mouse", conn: "rf" }
}

const fn vt9(pid: u16, usage: u16, name: &'static str) -> Row {
    Row { vid: VID, pid, page: PAGE, usage, name, family: Family::Vt9, kind: "mouse", conn: "rf" }
}

const fn keyboard(pid: u16, usage: u16, conn: &'static str) -> Row {
    Row { vid: VID, pid, page: PAGE, usage, name: "Rapoo V700DIY-98", family: Family::V700Diy, kind: "keyboard", conn }
}

/// Exact VID:PID + collection rows. There is no wildcard PID here: the Octans
/// 24AE:FFFF row is deliberately not matched. The two keyboard collections
/// are both listed; the IO layer tries them in order until one reports.
pub const ROWS: &[Row] = &[
    nrf54l(0x1410, "Rapoo VT0"),
    nrf54l(0x1411, "Rapoo VT3S"),
    nrf54l(0x1412, "Rapoo VT3"),
    nrf54l(0x1413, "Rapoo VT7"),
    nrf54l(0x1414, "Rapoo VT9"),
    nrf54l(0x1415, "Rapoo VT1"),
    nrf54l(0x1416, "Rapoo VT7 MAX"),
    nrf54l(0x1417, "Rapoo VT3 MAX"),
    nrf54l(0x1418, "Rapoo VT9 MAX"),
    nrf54l(0x1420, "Rapoo VT0 MAX"),
    nrf54l(0x1421, "Rapoo VT3S MAX"),
    nrf54l(0x1422, "Rapoo VT2"),
    nrf54l(0x1423, "Rapoo VT2 MAX"),
    nrf54l(0x1444, "Rapoo VT1 MAX"),
    nrf54l(0x144A, "Rapoo VT0 MAX MASTER"),
    nrf54l(0x144B, "Rapoo VT3S MAX MASTER"),
    nrf54l(0x1451, "Rapoo VT6"),
    nrf54l(0x1452, "Rapoo VT6 MAX"),
    nrf54l(0x1453, "Rapoo VT9S V2"),
    nrf54l(0x1459, "Rapoo VT7S V2"),
    nrf54l(0x145B, "Rapoo VT4 V2"),
    nrf54l(0x145D, "Rapoo VT2S V2"),
    nrf54l(0x1460, "Rapoo VT7 V2"),
    nrf54l(0x1462, "Rapoo VT3 V2"),
    nrf54l(0x1464, "Rapoo VT3S V2"),
    nrf54l(0x1466, "Rapoo VT9 V2"),
    nrf54l(0x1468, "Rapoo VT2 V2"),
    nrf54l(0x146A, "Rapoo VT1S V2"),
    nrf54l(0x146C, "Rapoo VT8 V2"),
    nrf54l(0x146D, "Rapoo VT3 MAX MASTER V2"),
    nrf54l(0x146E, "Rapoo VT3S MAX MASTER V2"),
    nrf54l(0x1470, "Rapoo VT7 MAX MASTER V2"),
    nrf54l(0x1471, "Rapoo VT7S MAX MASTER V2"),
    nrf54l(0x1473, "Rapoo VT9 MAX MASTER V2"),
    nrf54l(0x1474, "Rapoo VT9S MAX MASTER V2"),
    nrf54l(0x1475, "Rapoo VT2 MAX MASTER V2"),
    nrf54l(0x1476, "Rapoo VT2S MAX MASTER V2"),
    nrf54l(0x1477, "Rapoo VT4 MAX MASTER V2"),
    nrf54l(0x1478, "Rapoo VT8 MAX MASTER V2"),
    nrf54l(0x14A1, "Rapoo VT0 Air MAX"),
    nrf54l(0x14A2, "Rapoo VT3S Air Max"),
    nrf54l(0x14A4, "Rapoo VT2K MAX"),
    nrf54l(0x14A5, "Rapoo VT3 PRO V2"),
    nrf54l(0x14A6, "Rapoo VT3S PRO V2"),
    nrf54l(0x14A7, "Rapoo VT7 PRO V2"),
    nrf54l(0x14A8, "Rapoo VT7S PRO V2"),
    nrf54l(0x14A9, "Rapoo VT9 PRO V2"),
    nrf54l(0x14AA, "Rapoo VT9S PRO V2"),
    nrf54l(0x1B01, "Rapoo VT9S MAX V2"),
    nrf54l(0x1B02, "Rapoo VT7S MAX V2"),
    nrf54l(0x1B03, "Rapoo VT4 MAX V2"),
    nrf54l(0x1B04, "Rapoo VT2S MAX V2"),
    nrf54l(0x1B05, "Rapoo VT7 MAX V2"),
    nrf54l(0x1B06, "Rapoo VT3 MAX V2"),
    nrf54l(0x1B07, "Rapoo VT3S MAX V2"),
    nrf54l(0x1B08, "Rapoo VT9 MAX V2"),
    nrf54l(0x1B09, "Rapoo VT2 MAX V2"),
    nrf54l(0x1B0A, "Rapoo VT1S MAX V2"),
    nrf54l(0x1B0B, "Rapoo VT8 MAX V2"),
    nrf54l(0x1B0C, "Rapoo VT3 Air MAX V2"),
    nrf54l(0x1B0D, "Rapoo VT3S Air MAX V2"),
    nrf54l(0x1B0E, "Rapoo VT7 Air MAX V2"),
    nrf54l(0x1B0F, "Rapoo VT7S Air MAX V2"),
    nrf54l(0x1B10, "Rapoo VT9 Air MAX V2"),
    nrf54l(0x1B11, "Rapoo VT9S Air MAX V2"),
    nrf54l(0x1B12, "Rapoo VT2 Air MAX V2"),
    nrf54l(0x1B13, "Rapoo VT2S Air MAX V2"),
    nrf54l(0x1B14, "Rapoo VT4 Air MAX V2"),
    nrf54l(0x1B15, "Rapoo VT8 Air MAX V2"),
    // VT9 passive family (FF00:0002 Input 0xBB) and the 1221 passive fallback.
    vt9(0x1200, USAGE, "Rapoo VT9 Air"),
    vt9(0x1205, USAGE, "Rapoo VT9 PRO"),
    vt9(0x1211, USAGE, "Rapoo VT9 PRO"),
    vt9(0x1214, USAGE, "Rapoo Wireless Mouse"),
    vt9(0x1221, KEYBOARD_USAGE, "Rapoo VT9 PRO Dual 8K"),
    vt9(0x1244, USAGE, "Rapoo Wireless Mouse"),
    vt9(0x1601, USAGE, "Rapoo VT9 PRO"),
    vt9(0x1851, USAGE, "Rapoo VT9S"),
    vt9(0x185A, USAGE, "Rapoo VT9 PRO"),
    vt9(0x4405, USAGE, "Rapoo VT9 PRO"),
    // V700DIY-98 Long Battery Edition: 1924 2.4G receiver, 4824 USB cable.
    keyboard(0x1924, USAGE, "rf"),
    keyboard(0x1924, KEYBOARD_USAGE, "rf"),
    keyboard(0x4824, USAGE, "usb"),
    keyboard(0x4824, KEYBOARD_USAGE, "usb"),
];

/// Exact row lookup by VID:PID + collection. No wildcard usage.
pub fn row_for(pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid && row.page == page && row.usage == usage)
}

/// Whether a 24AE PID belongs to one of the passive rows (used by scan to
/// group the device's collections before picking the one to open).
pub fn pid_known(pid: u16) -> bool {
    ROWS.iter().any(|row| row.pid == pid)
}

/// Decode one pushed nRF54L Input 0x07 report. `state` 0 and unknown states
/// keep the level and answer charging unknown; 1 is "not charging", 2/3 is
/// "charging" (A HUB semantics, same as the reference Python reader).
pub fn parse_nrf54l(frame: &[u8]) -> Result<Reading, Error> {
    if frame.len() < MIN_LEN {
        return Err(Error::short(frame.len(), MIN_LEN));
    }
    if frame[0] != INPUT_ID {
        return Err(Error::unexpected(format!("not a Rapoo 07 frame ({:02X})", frame[0])));
    }
    let state = frame[7];
    let level = frame[8];
    if level == 0 {
        return Err(Error::no_reading("Rapoo 07 frame carries no level (0)".to_string()));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = match state {
        1 => Some(false),
        2 | 3 => Some(true),
        _ => None,
    };
    Ok(Reading::new(
        level,
        charging,
        format!("Rapoo nRF54L passive Input 07: level {level}% at byte 8, state {:02X} at byte 7 (zero writes)", state),
    ))
}

/// Decode one pushed VT9 Input 0xBB frame. Charging is unknown: the sources
/// disagree on whether byte 5 proves it, so no charge bit is claimed.
pub fn parse_vt9(frame: &[u8]) -> Result<Reading, Error> {
    if frame.len() < VT9_MIN_LEN {
        return Err(Error::short(frame.len(), VT9_MIN_LEN));
    }
    if frame[0] != VT9_INPUT_ID || frame[1] != 0xB0 {
        return Err(Error::unexpected(format!("not a Rapoo BB B0 frame ({:02X} {:02X})", frame[0], frame[1])));
    }
    if frame[5] != 1 && frame[5] != 2 {
        return Err(Error::no_reading(format!("Rapoo BB frame state {:02X} is not 1/2", frame[5])));
    }
    let level = frame[6];
    if level == 0 {
        return Err(Error::no_reading("Rapoo BB frame carries no level (0)".to_string()));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::new(
        level,
        None,
        format!("Rapoo VT9 passive Input BB: level {level}% at byte 6, state {:02X} at byte 5 (charging unknown, zero writes)", frame[5]),
    ))
}

/// Decode one pushed V700DIY-98 keyboard report: 0xBD sub 0x01 (state 1/2),
/// or the fallback 0x07 frame (state 1..3).
pub fn parse_keyboard(frame: &[u8]) -> Result<Reading, Error> {
    if frame.len() < MIN_LEN {
        return Err(Error::short(frame.len(), MIN_LEN));
    }
    match frame[0] {
        0xBD => {
            if frame[1] != 0x01 {
                return Err(Error::unexpected(format!("Rapoo BD subcommand {:02X} is not 01", frame[1])));
            }
            let state = frame[7];
            let level = frame[8];
            if state != 1 && state != 2 {
                return Err(Error::no_reading(format!("Rapoo BD keyboard state {:02X} is not 1/2", state)));
            }
            if level == 0 {
                return Err(Error::no_reading("Rapoo BD keyboard frame carries no level (0)".to_string()));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            Ok(Reading::new(
                level,
                Some(state == 2),
                format!("Rapoo V700DIY passive Input BD 01: level {level}% at byte 8, state {state} at byte 7 (zero writes)"),
            ))
        }
        0x07 => {
            let state = frame[7];
            let level = frame[8];
            if !(1..=3).contains(&state) {
                return Err(Error::no_reading(format!("Rapoo keyboard 07 state {:02X} is not 1..3", state)));
            }
            if level == 0 {
                return Err(Error::no_reading("Rapoo keyboard 07 frame carries no level (0)".to_string()));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            Ok(Reading::new(
                level,
                Some(state == 2 || state == 3),
                format!("Rapoo V700DIY passive Input 07: level {level}% at byte 8, state {state} at byte 7 (zero writes)"),
            ))
        }
        other => Err(Error::unexpected(format!("not a Rapoo V700DIY BD/07 frame ({other:02X})"))),
    }
}

/// Decode a raw pushed frame for one family. `family` comes from the exact
/// VID:PID:collection row the IO layer selected.
pub fn parse(family: Family, frame: &[u8]) -> Result<Reading, Error> {
    match family {
        Family::Nrf54L => parse_nrf54l(frame),
        Family::Vt9 => parse_vt9(frame),
        Family::V700Diy => parse_keyboard(frame),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame07(level: u8, state: u8) -> Vec<u8> {
        let mut frame = vec![0u8; 19];
        frame[0] = 0x07;
        frame[7] = state;
        frame[8] = level;
        frame
    }

    #[test]
    fn the_tables_are_exact_and_disjoint() {
        let nrf: Vec<&Row> = ROWS.iter().filter(|row| row.family == Family::Nrf54L).collect();
        let vt9: Vec<&Row> = ROWS.iter().filter(|row| row.family == Family::Vt9).collect();
        let kb: Vec<&Row> = ROWS.iter().filter(|row| row.family == Family::V700Diy).collect();
        assert_eq!(nrf.len(), 69);
        assert_eq!(vt9.len(), 10);
        assert_eq!(kb.len(), 4);
        for (index, row) in ROWS.iter().enumerate() {
            assert_eq!(row.vid, VID);
            assert_eq!(row.page, PAGE);
            assert!(row.kind == "mouse" || row.kind == "keyboard");
            assert!(row.name.chars().count() <= 32, "{} too long", row.name);
            assert!(!ROWS[..index].iter().any(|other| {
                other.pid == row.pid && other.page == row.page && other.usage == row.usage
            }));
        }
        for nrf_row in &nrf {
            assert!(vt9.iter().all(|row| row.pid != nrf_row.pid), "PID overlap at {:04X}", nrf_row.pid);
        }
        assert!(row_for(0x1411, 0xFF00, 0x0002).is_some());
        assert_eq!(row_for(0x1411, 0xFF00, 0x0002).unwrap().family, Family::Nrf54L);
        assert_eq!(row_for(0x1460, 0xFF00, 0x0002).unwrap().name, "Rapoo VT7 V2");
        assert_eq!(row_for(0x1453, 0xFF00, 0x0002).unwrap().name, "Rapoo VT9S V2");
        assert_eq!(row_for(0x185A, 0xFF00, 0x0002).unwrap().name, "Rapoo VT9 PRO");
        assert_eq!(row_for(0x1221, 0xFF00, 0x000E).unwrap().family, Family::Vt9);
        assert!(row_for(0x1221, 0xFF00, 0x0002).is_none(), "1221 passive fallback is FF00:000E");
        assert_eq!(row_for(0x1924, 0xFF00, 0x0002).unwrap().kind, "keyboard");
        assert_eq!(row_for(0x1924, 0xFF00, 0x0002).unwrap().conn, "rf");
        assert_eq!(row_for(0x4824, 0xFF00, 0x000E).unwrap().conn, "usb");
        assert!(row_for(0xFFFF, 0xFF00, 0x0002).is_none(), "no wildcard PID");
        assert!(row_for(0x1411, 0xFF00, 0x000E).is_none());
        assert!(row_for(0x1411, 0xFF01, 0x0002).is_none());
        assert!(!pid_known(0x1849), "unverified VT9 PID stays excluded");
        assert!(pid_known(0x1411));
    }

    #[test]
    fn real_vt3s_captures_decode_the_level_and_state() {
        // 07 10 01 40 06 40 06 01 44 -> 1600 DPI capture (myf #120), level 68%.
        let reading = parse_nrf54l(&[0x07, 0x10, 0x01, 0x40, 0x06, 0x40, 0x06, 0x01, 0x44]).unwrap();
        assert_eq!(reading.battery, 68);
        assert_eq!(reading.charging, Some(false));
        // VT3S V2 at 10% (X-Battery #647 capture).
        let v2 = [0x07, 0x20, 0x02, 0xB0, 0x04, 0xB0, 0x04, 0x01, 0x0A, 0x00, 0x03, 0x82, 0x00, 0x64, 0x46, 0x01, 0x02, 0x03, 0xB5];
        let reading = parse_nrf54l(&v2).unwrap();
        assert_eq!(reading.battery, 10);
        assert_eq!(reading.charging, Some(false));
    }

    #[test]
    fn nrf54l_state_two_or_three_is_charging_and_zero_is_unknown() {
        assert_eq!(parse_nrf54l(&frame07(95, 2)).unwrap().charging, Some(true));
        assert_eq!(parse_nrf54l(&frame07(95, 3)).unwrap().charging, Some(true));
        assert_eq!(parse_nrf54l(&frame07(95, 9)).unwrap().charging, None);
        // VT3 Max capture at 76% carries state 0: the level is real, charging
        // is not established (myf keeps it; X-Battery rejects the state).
        let vt3_max = [0x07, 0x20, 0x00, 0x20, 0x03, 0x20, 0x03, 0x00, 0x4C, 0x00, 0x03, 0x01, 0x01, 0x17, 0x46, 0x00, 0x00, 0x01, 0xB8];
        let reading = parse_nrf54l(&vt3_max).unwrap();
        assert_eq!(reading.battery, 76);
        assert_eq!(reading.charging, None);
    }

    #[test]
    fn nrf54l_rejects_wrong_frames_and_out_of_range_levels() {
        assert!(matches!(parse_nrf54l(&[0x07, 0x00]), Err(Error::ShortReport { got: 2, need: 9 })));
        assert!(matches!(parse_nrf54l(&[0x08; 19]), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_nrf54l(&frame07(0, 1)), Err(Error::NoReading(_))));
        assert!(matches!(parse_nrf54l(&frame07(101, 1)), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_nrf54l(&frame07(0xFE, 1)), Err(Error::OutOfRange(254))));
        let mut all_zero = vec![0u8; 19];
        assert!(parse_nrf54l(&all_zero).is_err());
        all_zero[0] = 0x07;
        assert!(parse_nrf54l(&all_zero).is_err(), "all-zero payload is never 0%");
    }

    #[test]
    fn vt9_bb_frames_decode_and_leave_charging_unknown() {
        let reading = parse_vt9(&[0xBB, 0xB0, 0x42, 0x40, 0x06, 0x01, 0x15]).unwrap();
        assert_eq!(reading.battery, 21);
        assert_eq!(reading.charging, None);
        let charging_looking = parse_vt9(&[0xBB, 0xB0, 0x01, 0x40, 0x06, 0x02, 0x5F]).unwrap();
        assert_eq!(charging_looking.battery, 95);
        assert_eq!(charging_looking.charging, None, "byte 5 state is not claimed as a charge bit");
        assert!(matches!(parse_vt9(&[0xBB, 0xB0, 0x01]), Err(Error::ShortReport { got: 3, need: 7 })));
        assert!(matches!(parse_vt9(&[0xBA, 0xB0, 0x01, 0x40, 0x06, 0x01, 0x15]), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_vt9(&[0xBB, 0xB1, 0x01, 0x40, 0x06, 0x01, 0x15]), Err(Error::Unexpected { .. })));
        assert!(parse_vt9(&[0xBB, 0xB0, 0x01, 0x40, 0x06, 0x00, 0x15]).is_err());
        assert!(parse_vt9(&[0xBB, 0xB0, 0x01, 0x40, 0x06, 0x01, 0x00]).is_err());
        assert!(matches!(parse_vt9(&[0xBB, 0xB0, 0x01, 0x40, 0x06, 0x01, 0x65]), Err(Error::OutOfRange(101))));
    }

    #[test]
    fn keyboard_bd_capture_decodes_and_fallback_07_works() {
        // HaloBattery capture `bd 01 00 07 00 46 00 01 54 ad cf 7d` at 84%.
        let bd = [0xBD, 0x01, 0x00, 0x07, 0x00, 0x46, 0x00, 0x01, 0x54, 0xAD, 0xCF, 0x7D];
        let reading = parse_keyboard(&bd).unwrap();
        assert_eq!(reading.battery, 84);
        assert_eq!(reading.charging, Some(false));
        let mut charging = bd;
        charging[7] = 2;
        assert_eq!(parse_keyboard(&charging).unwrap().charging, Some(true));
        charging[7] = 3;
        assert!(parse_keyboard(&charging).is_err());
        charging[7] = 1;
        charging[1] = 2;
        assert!(parse_keyboard(&charging).is_err());
        let fallback = frame07(42, 3);
        assert_eq!(parse_keyboard(&fallback).unwrap().battery, 42);
        assert_eq!(parse_keyboard(&fallback).unwrap().charging, Some(true));
        assert_eq!(parse_keyboard(&frame07(42, 1)).unwrap().charging, Some(false));
        assert!(parse_keyboard(&frame07(42, 0)).is_err());
        assert!(parse_keyboard(&frame07(0, 1)).is_err());
        assert!(parse_keyboard(&frame07(101, 1)).is_err());
        assert!(parse_keyboard(&[0x07, 0x00]).is_err());
        assert!(parse_keyboard(&[0xAA; 12]).is_err());
    }

    #[test]
    fn dispatches_by_family() {
        assert_eq!(parse(Family::Nrf54L, &frame07(50, 1)).unwrap().battery, 50);
        assert_eq!(parse(Family::Vt9, &[0xBB, 0xB0, 0x01, 0x40, 0x06, 0x01, 0x15]).unwrap().battery, 21);
        assert_eq!(parse(Family::V700Diy, &frame07(50, 1)).unwrap().battery, 50);
    }
}
