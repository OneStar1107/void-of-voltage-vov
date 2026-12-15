//! VGN kc2 wireless mouse receiver family (0x391D, 0xFFC1:0001, numbered
//! 64-byte reports B3/B4).
//!
//! Facts from the VGN HUB `vgn-kc2` receiver table and myf provider
//! `engine/providers/vgn_kc2.py`, with the nine rows / interface numbers
//! cross-checked against X-Battery `src/backends/readonly_table.rs`.
//! Read-only getDeviceInfo query: Output report 0xB3 command 0x06 (64 bytes);
//! an Input report 0xB4 command 0x06 carries the level in byte 20 low seven
//! bits (1..=100; 0 is the asleep/unready placeholder and never shown as 0%).
//! Charging is not defined by this query and stays unknown. Reports B5/B6 and
//! every configuration, DPI or DFU command are never sent.

use super::{Error, Reading};

pub const ID: &str = "vgn-kc2";
pub const VID: u16 = 0x391D;
pub const PAGE: u16 = 0xFFC1;
pub const USAGE: u16 = 0x0001;
pub const REPORT_LEN: u16 = 64;
pub const REPORT_BYTES: usize = 64;
pub const REQUEST_ID: u8 = 0xB3;
pub const REPLY_ID: u8 = 0xB4;
pub const CMD_INFO: u8 = 0x06;
pub const LEVEL_OFFSET: usize = 20;

pub struct Row {
    pub pid: u16,
    pub interface: u8,
    pub name: &'static str,
}

/// The nine receivers listed by VGN HUB for the kc2 protocol.
pub const ROWS: &[Row] = &[
    Row { pid: 0x1A20, interface: 1, name: "VGN Dragonfly 3 Turbo" },
    Row { pid: 0x1A21, interface: 1, name: "VGN Dragonfly 3 Turbo+" },
    Row { pid: 0x1A22, interface: 1, name: "VGN Dragonfly F1 V5 Turbo" },
    Row { pid: 0x1A23, interface: 1, name: "VGN Dragonfly F1 V5 Turbo+" },
    Row { pid: 0x1A35, interface: 1, name: "VGN Dragonfly 3 MINI Turbo" },
    Row { pid: 0x1A36, interface: 1, name: "VGN Dragonfly 3 MINI Turbo+" },
    Row { pid: 0x1A3B, interface: 1, name: "VGN Dragonfly F1 V5 Air Turbo" },
    Row { pid: 0x1A3C, interface: 1, name: "VGN Dragonfly F1 V5 Air Turbo+" },
    Row { pid: 0x1A3E, interface: 2, name: "VGN Dragonfly 3 RT+" },
];

pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    if vid != VID || page != PAGE || usage != USAGE {
        return None;
    }
    ROWS.iter().find(|row| row.pid == pid)
}

/// Windows interface number from the `&mi_XX&` segment of a HID interface path.
pub fn interface_of(path: &str) -> Option<u8> {
    let lower = path.to_ascii_lowercase();
    lower.split('&').find_map(|part| {
        let token = part.split('#').next().unwrap_or(part);
        let hex = token.strip_prefix("mi_")?;
        if hex.len() != 2 {
            return None;
        }
        u8::from_str_radix(hex, 16).ok()
    })
}

/// Only the interface VGN HUB lists for this PID may be queried (1, except
/// 0x1A3E on interface 2).
pub fn interface_matches(row: &Row, path: &str) -> bool {
    interface_of(path) == Some(row.interface)
}

/// 64-byte Output Report 0xB3 getDeviceInfo request.
pub fn request() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = REQUEST_ID;
    frame[1] = CMD_INFO;
    frame
}

/// Decode a 64-byte Input Report 0xB4 command 0x06 reply. Level 0 is the
/// asleep/unready placeholder; charging stays unknown (None).
pub fn parse(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() != REPORT_BYTES {
        if reply.len() < REPORT_BYTES {
            return Err(Error::short(reply.len(), REPORT_BYTES));
        }
        return Err(Error::unexpected(format!(
            "VGN kc2 reply is {} bytes, expected 64",
            reply.len()
        )));
    }
    if reply[0] != REPLY_ID || reply[1] != CMD_INFO {
        return Err(Error::unexpected(format!(
            "not a VGN kc2 B4 06 reply ({:02X} {:02X})",
            reply[0], reply[1]
        )));
    }
    let raw = reply[LEVEL_OFFSET];
    let level = raw & 0x7F;
    if level == 0 {
        return Err(Error::no_reading(
            "VGN kc2 receiver reports 0% (asleep/unready placeholder)".to_string(),
        ));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::new(
        level,
        None,
        format!("VGN kc2 B4 06: level {level}% at byte 20 low7 (charging unknown)"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(level: u8, high: bool) -> Vec<u8> {
        let mut frame = vec![0u8; 64];
        frame[0] = REPLY_ID;
        frame[1] = CMD_INFO;
        frame[LEVEL_OFFSET] = level | if high { 0x80 } else { 0 };
        frame
    }

    #[test]
    fn request_is_b3_06_padded_to_64_bytes() {
        let frame = request();
        assert_eq!(frame.len(), 64);
        assert_eq!(&frame[..2], &[0xB3, 0x06]);
        assert!(frame[2..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn nine_receivers_are_exact_to_vid_pid_collection_and_interface() {
        assert_eq!(ROWS.len(), 9);
        let expected = [
            (0x1A20u16, 1u8, "VGN Dragonfly 3 Turbo"),
            (0x1A21, 1, "VGN Dragonfly 3 Turbo+"),
            (0x1A22, 1, "VGN Dragonfly F1 V5 Turbo"),
            (0x1A23, 1, "VGN Dragonfly F1 V5 Turbo+"),
            (0x1A35, 1, "VGN Dragonfly 3 MINI Turbo"),
            (0x1A36, 1, "VGN Dragonfly 3 MINI Turbo+"),
            (0x1A3B, 1, "VGN Dragonfly F1 V5 Air Turbo"),
            (0x1A3C, 1, "VGN Dragonfly F1 V5 Air Turbo+"),
            (0x1A3E, 2, "VGN Dragonfly 3 RT+"),
        ];
        for (pid, interface, name) in expected {
            let row = row_for(VID, pid, PAGE, USAGE).expect(name);
            assert_eq!(row.interface, interface);
            assert_eq!(row.name, name);
        }
        // Existing SKN-protocol VGN PIDs and different collections stay out.
        assert!(row_for(VID, 0x1023, PAGE, USAGE).is_none());
        assert!(row_for(VID, 0x1A20, 0xFF01, USAGE).is_none());
        assert!(row_for(VID, 0x1A20, PAGE, 0x0002).is_none());
        assert!(row_for(0x373B, 0x1A20, PAGE, USAGE).is_none());
        assert!(row_for(VID, 0x1A1A, PAGE, USAGE).is_none());
    }

    #[test]
    fn interface_guard_reads_the_windows_mi_segment() {
        let row = row_for(VID, 0x1A20, PAGE, USAGE).unwrap();
        assert!(interface_matches(row, r"\\?\hid#vid_391d&pid_1a20&mi_01&col01#8&unit&0000#{hid}"));
        assert!(!interface_matches(row, r"\\?\hid#vid_391d&pid_1a20&mi_00&col01#8&unit&0000#{hid}"));
        assert!(!interface_matches(row, r"\\?\hid#vid_391d&pid_1a20&col01#8&unit&0000#{hid}"));
        let rt = row_for(VID, 0x1A3E, PAGE, USAGE).unwrap();
        assert!(interface_matches(rt, r"\\?\hid#vid_391d&pid_1a3e&mi_02&col01#8&unit&0000#{hid}"));
        assert!(!interface_matches(rt, r"\\?\hid#vid_391d&pid_1a3e&mi_01&col01#8&unit&0000#{hid}"));
        assert_eq!(interface_of("hid#vid_391D&pid_1A20&MI_01&col01"), Some(1));
        assert_eq!(interface_of("hid#vid_391d&pid_1a20&col01"), None);
        assert_eq!(interface_of("hid#vid_391d&pid_1a20&mi_zz&col01"), None);
    }

    #[test]
    fn parse_reads_byte_20_low7_and_keeps_charge_unknown() {
        let reading = parse(&reply(69, false)).unwrap();
        assert_eq!(reading.battery, 69);
        assert_eq!(reading.charging, None, "no charge bit is defined for kc2");
        let high = parse(&reply(69, true)).unwrap();
        assert_eq!(high.battery, 69, "bit 7 never counts as level");
        assert_eq!(high.charging, None, "bit 7 is not interpreted as charging");
        assert_eq!(parse(&reply(100, false)).unwrap().battery, 100);
        assert_eq!(parse(&reply(1, false)).unwrap().battery, 1);
        assert_eq!(parse(&reply(0, true)).unwrap_err(), Error::no_reading("VGN kc2 receiver reports 0% (asleep/unready placeholder)"));
        assert!(parse(&reply(101, false)).is_err());
        assert!(parse(&reply(127, false)).is_err());
    }

    #[test]
    fn parse_rejects_wrong_id_command_length_and_echo() {
        let good = reply(50, false);
        let echo = request();
        assert!(parse(&echo).is_err(), "request echo starts B3, not B4");
        let mut wrong_id = good.clone();
        wrong_id[0] = 0xB6;
        assert!(parse(&wrong_id).is_err());
        let mut wrong_cmd = good.clone();
        wrong_cmd[1] = 0x07;
        assert!(parse(&wrong_cmd).is_err());
        for cut in 0..64 {
            assert!(parse(&good[..cut]).is_err());
        }
        let mut long = good.clone();
        long.push(0);
        assert!(parse(&long).is_err());
        let mut zero_prefix = vec![0u8];
        zero_prefix.extend_from_slice(&good);
        assert!(parse(&zero_prefix).is_err(), "numbered report, not an unnumbered payload");
    }
}