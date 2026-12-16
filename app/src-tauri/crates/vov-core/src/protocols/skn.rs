//! SKN Ultra-Link 8K family (also 京造 JZ M5 / VGN Dragonfly 3 Turbo series): 0xFFC1:0001 mice.
//!
//! Facts from X-Battery readonly_table.rs (SknUltraLink8k): request B3 06 ... (64B);
//! replies: B4 06 .. byte20 = level (low 7 bits) + charging (bit 7), or
//! B6 E2 . byte3=online(1) byte4=charging(1) byte5=level 1..100, byte3=0 offline.
//! The family shares a 2.4G receiver / wired mouse protocol. Other brands on
//! the same receiver family are included with exact VID:PID rows.

use super::{Error, Reading};

pub const ID: &str = "skn-ultralink";

pub struct Row { pub vid: u16, pub pid: u16, pub page: u16, pub usage: u16, pub name: &'static str, pub kind: &'static str, pub readable: bool }

pub const ROWS: &[Row] = &[
    // Keychron Wireless Keyboard (Launcher class d): Ultra-Link 8K / Nape Pro /
    // JamesDonkey receivers and wired boards share the 64-byte FFC1:0001
    // B3 06 -> B4 06 exchange. D028/D031 are the documented receivers; the
    // 0xFFFF row keeps newer 8K keyboards (Z5 Ultra series) on the same query
    // when their exact receiver PID is not listed yet.
    Row { vid: 0x3434, pid: 0xD028, page: 0xFFC1, usage: 0x0001, name: "Keychron Ultra-Link 8K 键盘", kind: "keyboard", readable: true },
    Row { vid: 0x3434, pid: 0xD031, page: 0xFFC1, usage: 0x0001, name: "Keychron / JamesDonkey 无线键盘", kind: "keyboard", readable: true },
    Row { vid: 0x3434, pid: 0xD026, page: 0xFFC1, usage: 0x0001, name: "Keychron Nape Pro", kind: "keyboard", readable: true },
    Row { vid: 0x3434, pid: 0xFFFF, page: 0xFFC1, usage: 0x0001, name: "Keychron 无线键盘", kind: "keyboard", readable: true },
    Row { vid: 0x362D, pid: 0xD028, page: 0xFFC1, usage: 0x0001, name: "SKN 青龙 4.0 Ultra", kind: "keyboard", readable: true },
    Row { vid: 0x362D, pid: 0xD107, page: 0xFFC1, usage: 0x0001, name: "京造 JZ M5", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1023, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1024, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1025, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1026, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x103C, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 MINI Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x103D, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 MINI Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1042, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Air Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1043, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Air Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1045, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 RT+", kind: "mouse", readable: true },
    // Wired / direct-mode PIDs of the same VGN mice (X-Battery readonly_table.rs
    // 0xFFC1:0001, MI_01/02 64B; same B3 06 query and B4 06 / B6 E2 replies).
    Row { vid: 0x391D, pid: 0x1A20, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A21, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A22, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A23, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A35, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 MINI Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A36, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 MINI Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A3B, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Air Turbo", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A3C, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly F1 V5 Air Turbo+", kind: "mouse", readable: true },
    Row { vid: 0x391D, pid: 0x1A3E, page: 0xFFC1, usage: 0x0001, name: "VGN Dragonfly 3 RT+", kind: "mouse", readable: true },
    // Known SKN keyboard identities whose 2.4G battery channel is not verified yet:
    // recognise them as keyboards (—) instead of calling them absent.
    Row { vid: 0x362D, pid: 0xD101, page: 0xFF60, usage: 0x0061, name: "SKN 青龙 4.0（Wireless Link）", kind: "keyboard", readable: false },
    Row { vid: 0x362D, pid: 0x1313, page: 0xFF60, usage: 0x0061, name: "SKN 青龙 4.0", kind: "keyboard", readable: false },
    Row { vid: 0x362D, pid: 0x1329, page: 0xFF60, usage: 0x0061, name: "SKN 青龙 JT Ultra 8K", kind: "keyboard", readable: false },
    Row { vid: 0x362D, pid: 0x132B, page: 0xFF60, usage: 0x0061, name: "SKN 青龙（有线）", kind: "keyboard", readable: false },
];

pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter()
        .find(|r| r.vid == vid && r.pid == pid && r.page == page && r.usage == usage)
        .or_else(|| ROWS.iter().find(|r| r.vid == vid && r.pid == 0xFFFF && r.page == page && r.usage == usage))
}

pub fn request() -> [u8; 64] {
    let mut r = [0u8; 64];
    r[0] = 0xB3;
    r[1] = 0x06;
    r
}

pub fn parse(reply: &[u8]) -> Result<Reading, Error> {
    // Accept both the raw reply and one carrying report id 0 in front.
    let cands: [&[u8]; 2] = [reply, if reply.first() == Some(&0) && reply.len() > 1 { &reply[1..] } else { reply }];
    for frame in cands {
        if frame.len() >= 21 && frame[0] == 0xB4 && frame[1] == 0x06 {
            let raw = frame[20];
            let pct = raw & 0x7F;
            if pct == 0 {
                return Err(Error::no_reading("SKN Ultra-Link 8K receiver reports offline (level 0)".to_string()));
            }
            if pct > 100 { return Err(Error::OutOfRange(pct as i64)); }
            let charging = Some(raw & 0x80 != 0);
            return Ok(Reading::new(pct, charging, format!("SKN Ultra-Link B4 06: level {}% at byte20 low7, charge bit 0x80={}", pct, charging == Some(true))));
        }
        if frame.len() >= 6 && frame[0] == 0xB6 && frame[1] == 0xE2 {
            if frame[3] == 0 {
                return Err(Error::no_reading("SKN Ultra-Link 8K receiver reports offline (B6 E2 status 0)".to_string()));
            }
            if frame[3] == 1 && (1..=100).contains(&frame[5]) {
                let charging = Some(frame[4] == 0x01);
                return Ok(Reading::new(frame[5], charging, format!("SKN Ultra-Link B6 E2: level {}% at byte5, charging={}", frame[5], charging == Some(true))));
            }
        }
    }
    Err(Error::unexpected(format!("not a SKN Ultra-Link 8K reply ({:02X} {:02X})", reply.first().copied().unwrap_or(0), reply.get(1).copied().unwrap_or(0))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_is_b3_06() {
        let r = request();
        assert_eq!(&r[..2], &[0xB3, 0x06]);
        assert!(r[2..].iter().all(|b| *b == 0));
    }

    #[test]
    fn parses_both_documented_reply_families() {
        let mut b4 = [0u8; 64]; b4[0] = 0xB4; b4[1] = 0x06; b4[20] = 0x80 | 64;
        let r = parse(&b4).unwrap();
        assert_eq!(r.battery, 64);
        assert_eq!(r.charging, Some(true));
        let mut wrapped = vec![0u8]; wrapped.extend_from_slice(&b4);
        assert_eq!(parse(&wrapped).unwrap().battery, 64);
        let mut b6 = [0u8; 64]; b6[0] = 0xB6; b6[1] = 0xE2; b6[3] = 1; b6[4] = 0; b6[5] = 43;
        let r = parse(&b6).unwrap();
        assert_eq!(r.battery, 43);
        assert_eq!(r.charging, Some(false));
        b6[3] = 0;
        assert!(parse(&b6).is_err());
        b6[3] = 1; b6[5] = 0;
        assert!(parse(&b6).is_err());
    }

    #[test]
    fn rows_are_exact_to_the_receiver_family() {
        assert_eq!(ROWS.len(), 28);
        assert_eq!(row_for(0x3434, 0xD028, 0xFFC1, 0x0001).unwrap().kind, "keyboard");
        assert_eq!(row_for(0x3434, 0xD0FF, 0xFFC1, 0x0001).unwrap().name, "Keychron 无线键盘");
        assert!(row_for(0x3434, 0xD0FF, 0xFF60, 0x0061).is_none());
        assert_eq!(row_for(0x362D, 0xD028, 0xFFC1, 0x0001).unwrap().name, "SKN 青龙 4.0 Ultra");
        assert_eq!(row_for(0x362D, 0xD028, 0xFFC1, 0x0001).unwrap().kind, "keyboard");
        assert!(!row_for(0x362D, 0xD101, 0xFF60, 0x0061).unwrap().readable);
        assert!(row_for(0x362D, 0xD028, 0xFF60, 0x0061).is_none());
        assert!(row_for(0x362D, 0xD107, 0xFFC1, 0x0001).is_some());
    }

    #[test]
    fn vgn_wired_mode_pids_share_the_ultralink_mouse_reader() {
        for pid in [0x1A20, 0x1A21, 0x1A22, 0x1A23, 0x1A35, 0x1A36, 0x1A3B, 0x1A3C, 0x1A3E] {
            let row = row_for(0x391D, pid, 0xFFC1, 0x0001).unwrap_or_else(|| panic!("missing 391D:{pid:04X}"));
            assert!(row.readable, "391D:{pid:04X} must be readable");
            assert_eq!(row.kind, "mouse");
        }
        assert!(row_for(0x391D, 0x1A20, 0xFF60, 0x0061).is_none());
        let mut seen = std::collections::HashSet::new();
        for row in ROWS {
            assert!(seen.insert((row.vid, row.pid, row.page, row.usage)), "duplicate SKN row {:04X}:{:04X}", row.vid, row.pid);
        }
    }

    #[test]
    fn malformed_and_offline_frames_are_rejected() {
        let mut b4 = [0u8; 64]; b4[0] = 0xB4; b4[1] = 0x06; b4[20] = 0x87;
        let charging_low = parse(&b4).unwrap();
        assert_eq!(charging_low.battery, 7);
        assert_eq!(charging_low.charging, Some(true));
        b4[20] = 0x80;
        assert!(parse(&b4).is_err(), "level 0 is offline, not 0%");
        b4[20] = 0x80 | 101;
        assert!(parse(&b4).is_err(), "level above 100 is out of range");
        b4[20] = 0x3C;
        assert!(parse(&b4[..20]).is_err(), "B4 06 needs byte 20");
        b4[1] = 0x07;
        assert!(parse(&b4).is_err(), "B4 07 is a different command");
        let mut b6 = [0u8; 64]; b6[0] = 0xB6; b6[1] = 0xE2; b6[3] = 2; b6[5] = 50;
        assert!(parse(&b6).is_err(), "B6 E2 status must be exactly 1 for a level");
        b6[3] = 1; b6[5] = 101;
        assert!(parse(&b6).is_err(), "B6 E2 level above 100 is invalid");
        b6[5] = 50; b6[4] = 1;
        let mut wrapped = vec![0u8]; wrapped.extend_from_slice(&b6);
        let reading = parse(&wrapped).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(true));
    }
}
