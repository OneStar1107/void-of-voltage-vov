//! Dareu Jm 17-byte control protocol (0x260D, FF02:0002, report 0x08).
//!
//! Facts from X-Battery docs/PROTOCOLS.en.md ("Dareu Jm mice", implemented from
//! the official Dareu WebHID driver 1.3.26) and Voltide's A950 AIR provider.
//! Exchange: command 03 establishes active status (reply byte 6 == 1), then
//! command 04 returns the battery frame: byte 5 == 2, percentage at byte 6,
//! charge enum at byte 7 (0 = not charging, 1 = charging, 2 = shown as charging
//! by the vendor but ambiguous between full/charging in public drivers, so kept
//! unknown here). Incoming checksum bytes are not documented and are not
//! validated. Only these two read-only queries are implemented.

use super::{Error, Reading};

pub const ID: &str = "dareu-jm";
pub const VID: u16 = 0x260D;
pub const PAGE: u16 = 0xFF02;
pub const USAGE: u16 = 0x0002;
pub const LEN: u16 = 17;

/// Known receiver PIDs whose official entries use the Jm protocol. 260D:1175
/// is shared by several models; 1185/1193 are the TM275D A950 AIR entries in
/// the official web-driver device map (电擎版 family).
pub fn name_for_pid(pid: u16) -> Option<&'static str> {
    match pid {
        0x1175 | 0x1185 | 0x1193 => Some("A950 AIR"),
        0x1117 => Some("A950 PRO Mg"),
        0x1114 | 0x1261 => Some("2.4G Mouse"),
        _ => None,
    }
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, byte| acc.wrapping_add(*byte))
}

pub fn build(command: u8) -> [u8; 17] {
    let mut p = [0u8; 17];
    p[0] = 0x08;
    p[1] = command;
    p[16] = 0x55u8.wrapping_sub(sum(&p[..16]));
    p
}

pub fn active_query() -> [u8; 17] {
    build(0x03)
}

pub fn battery_query() -> [u8; 17] {
    build(0x04)
}

/// Reply to command 03: same command echoed, status 1 at byte 6, and not the
/// request itself (a write echo is not an answer).
pub fn active_ok(reply: &[u8]) -> bool {
    let request = active_query();
    reply.len() >= 17
        && reply[0] == 0x08
        && reply[1] == 0x03
        && reply[6] == 1
        && reply != request.as_slice()
}

/// Reply to command 04: same command, length field 2 at byte 5, level 0..=100
/// at byte 6, charge enum at byte 7. Reply checksum byte is intentionally not
/// checked (not documented by the vendor or public drivers).
pub fn parse_battery(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < 17 {
        return Err(Error::short(reply.len(), 17));
    }
    let request = battery_query();
    if reply[0] != 0x08 || reply[1] != 0x04 || reply == request.as_slice() {
        return Err(Error::unexpected(format!(
            "not a Dareu Jm battery reply (signature {:02X} {:02X})",
            reply[0], reply[1]
        )));
    }
    if reply[5] != 2 {
        return Err(Error::unexpected(format!(
            "Dareu Jm battery reply length field {} != 2",
            reply[5]
        )));
    }
    if reply[6] > 100 {
        return Err(Error::OutOfRange(reply[6] as i64));
    }
    let charging = match reply[7] {
        0 => Some(false),
        1 => Some(true),
        2 => None,
        other => {
            return Err(Error::unexpected(format!(
                "Dareu Jm charge enum {other} is not 0, 1 or 2"
            )))
        }
    };
    Ok(Reading::new(
        reply[6],
        charging,
        format!(
            "Dareu Jm 17-byte 08 04 reply: level {}% at byte 6, charge enum {} at byte 7",
            reply[6], reply[7]
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery_reply(level: u8, charge: u8) -> Vec<u8> {
        let mut r = battery_query().to_vec();
        r[5] = 2;
        r[6] = level;
        r[7] = charge;
        // Incoming checksum is not validated; a random byte 16 must not reject a valid frame.
        r[16] = 0xAA;
        r
    }

    #[test]
    fn queries_carry_the_official_checksum_and_commands() {
        let a = active_query();
        assert_eq!(&a[..2], &[0x08, 0x03]);
        assert_eq!(a[16], 0x55u8.wrapping_sub(sum(&a[..16])));
        let b = battery_query();
        assert_eq!(&b[..2], &[0x08, 0x04]);
        assert_eq!(b[16], 0x55u8.wrapping_sub(sum(&b[..16])));
        assert_eq!(&b[..6], &[0x08, 0x04, 0, 0, 0, 0]);
    }

    #[test]
    fn active_reply_requires_the_echoed_command_and_status_one() {
        let mut r = active_query().to_vec();
        r[16] = 0x00;
        // Still the request bytes in the status field: must be rejected.
        assert!(!active_ok(&r));
        r[6] = 1;
        assert!(active_ok(&r));
        r[6] = 0;
        assert!(!active_ok(&r));
        r[6] = 1;
        r[0] = 0x09;
        assert!(!active_ok(&r));
    }

    #[test]
    fn battery_reply_decodes_level_and_charge_enums() {
        let r = parse_battery(&battery_reply(86, 1)).unwrap();
        assert_eq!(r.battery, 86);
        assert_eq!(r.charging, Some(true));
        let r = parse_battery(&battery_reply(50, 0)).unwrap();
        assert_eq!(r.charging, Some(false));
        let r = parse_battery(&battery_reply(100, 2)).unwrap();
        assert_eq!(r.charging, None, "enum 2 is ambiguous; never guess full vs charging");
        assert!(parse_battery(&battery_reply(101, 0)).is_err());
        assert!(parse_battery(&battery_query()).is_err(), "a pure query echo is not a reply");
        let mut bad = battery_reply(50, 0);
        bad[5] = 0;
        assert!(parse_battery(&bad).is_err());
        bad[5] = 2;
        bad[7] = 7;
        assert!(parse_battery(&bad).is_err());
    }

    #[test]
    fn the_known_pid_names_cover_the_a950_air_family() {
        for pid in [0x1174u16, 0x1175, 0x1185, 0x1193] {
            let _ = pid; // 1174 is not claimed by Jm evidence; just ensure no panic
        }
        assert_eq!(name_for_pid(0x1175), Some("A950 AIR"));
        assert_eq!(name_for_pid(0x1185), Some("A950 AIR"));
        assert_eq!(name_for_pid(0x1193), Some("A950 AIR"));
        assert_eq!(name_for_pid(0x1117), Some("A950 PRO Mg"));
        assert_eq!(name_for_pid(0xFFFF), None);
    }
}
