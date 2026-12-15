//! HECATE (Edifier gaming) headset family battery/charge protocol.
//!
//! Fact sources (protocol facts only, independent implementation):
//! * Octans `engine/prototable.h` rows + `engine/family_request.c`
//!   `octans_proto_build_hecate_headset` / `parse_hecate_headset` /
//!   `parse_hecate_g5_max` / `parse_hecate_tws` and their engine tests;
//! * MyFinder `engine/providers/hecate_g5max.py`, `edifier_audio.py`,
//!   `engine/families/builtin/xiberia*.json` for the same wire layout.
//!
//! Wire facts: the exact 35BB PID row answers on usage page 0xFF02, usage
//! 0x0002 with a 64-byte report. Wireless receivers use report id 0xD0 and
//! wired cables report id 0xE0. The only query emitted is the read-only
//! status+battery request `[report id, 35 BB 01 00]` zero-padded to 64 bytes.
//! The `ED 01` LED-channel wake packet from Octans is never sent here (MyFinder
//! documents audio crackle when it is repeated, and VOV is read-only anyway).
//!
//! Reply layouts:
//! * standard: `[rid, 35, BB, plen>=3, cmd, ...]`; cmd 0 has `linked` at 5,
//!   percentage at 6 and (when plen>=4) charge code at 7 (0 discharging,
//!   1 charging, 2 full); cmd 1 has percentage at 5 and charge code at 6.
//!   A wireless reply with link != 1 is the headset-off/dock state, not a level.
//! * HECATE G5 MAX (35BB:A00B) native 1.2.0 status reply (Octans #62) packs a
//!   two-bit connection mask at byte 5 and the charge bit in bit 7 of the
//!   battery byte (level at 6 if bit0 is set, else 7). Both the documented
//!   standard shape and the native packed shape are accepted for A00B.
//! * TWS (GX03 ULTRA / GX05 Master): connection mask at 5 (bit0 left, bit1
//!   right), each connected bud at 6/7 with percentage in bits 0..6 and
//!   charging in bit 7. The reported level is the lower connected bud; any
//!   bud charging sets the charge flag.

use super::{Error, Reading};

pub const ID: &str = "hecate-headset";
pub const VID: u16 = 0x35BB;
pub const PAGE: u16 = 0xFF02;
pub const USAGE: u16 = 0x0002;
pub const REPORT_LEN: usize = 64;
pub const REPORT_WIRELESS: u8 = 0xD0;
pub const REPORT_WIRED: u8 = 0xE0;
/// Bytes 1..5 of the only request this module emits (byte 0 is the report id).
pub const QUERY: [u8; 4] = [0x35, 0xBB, 0x01, 0x00];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// Documented status+battery shape, used by wired cables and most dongles.
    Standard,
    /// 35BB:A00B also reports the native packed connection-mask layout.
    G5Max,
    /// GX03 / GX05 earbuds (two bud bytes, lower connected level).
    Tws,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    /// `rf` for the 0xD0 dongle endpoint, `usb` for the 0xE0 cable endpoint.
    pub conn: &'static str,
    pub report_id: u8,
    pub variant: Variant,
}

/// Exact VID:PID rows from Octans `VAR_INDEP_HECATE_HEADSET` /
/// `VAR_INDEP_HECATE_TWS`. Wired and wireless PIDs of one model share the same
/// display name so `merge_transports` can fold them into one logical device.
pub const ROWS: &[Row] = &[
    Row { pid: 0xA00B, name: "HECATE G5 MAX", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::G5Max },
    Row { pid: 0xA211, name: "HECATE G5 MAX", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA23F, name: "HECATE G5 MAX V2", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA23E, name: "HECATE G5 MAX V2", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA228, name: "HECATE G5 MAX Dock", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA229, name: "HECATE G5 MAX Dock", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA22D, name: "HECATE G4 MAX Dock", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA22C, name: "HECATE G4 MAX Dock", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA226, name: "HECATE G3 MAX", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA225, name: "HECATE G3 MAX", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA22B, name: "HECATE G3 MAX Dock", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA22A, name: "HECATE G3 MAX Dock", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA220, name: "HECATE G3", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA21F, name: "HECATE G3", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA239, name: "HECATE G2 MAX", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA238, name: "HECATE G2 MAX", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA233, name: "HECATE V5 MAX Dock", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA232, name: "HECATE V5 MAX Dock", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    Row { pid: 0xA235, name: "HECATE V3 MAX Dock", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Standard },
    Row { pid: 0xA234, name: "HECATE V3 MAX Dock", conn: "usb", report_id: REPORT_WIRED, variant: Variant::Standard },
    // TWS earbuds: same request/report ids; two bud bytes in the reply.
    Row { pid: 0xA217, name: "HECATE GX03 ULTRA", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Tws },
    Row { pid: 0xA221, name: "HECATE GX05 Master", conn: "rf", report_id: REPORT_WIRELESS, variant: Variant::Tws },
];

/// Exact row lookup. No wildcard PID and no other HECATE product line.
pub fn row_for_pid(pid: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid)
}

/// A collection is only opened when its runtime report descriptor declares the
/// row's report id in both directions (the G5 MAX receiver also exposes a
/// 0x02 collection with the same usage page, usage and 64-byte sizes).
pub fn report_ids_match(row: &Row, input_ids: &[u8], output_ids: &[u8]) -> bool {
    input_ids.contains(&row.report_id) && output_ids.contains(&row.report_id)
}

/// The single read-only status+battery query, zero-padded to 64 bytes.
pub fn build_query(row: &Row) -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = row.report_id;
    frame[1..5].copy_from_slice(&QUERY);
    frame
}

fn parse_standard(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 7 {
        return Err(Error::short(buf.len(), 7));
    }
    if buf[0] != row.report_id || buf[1] != 0x35 || buf[2] != 0xBB {
        return Err(Error::unexpected(format!(
            "not a HECATE status reply (rid {:02X} {:02X} {:02X})",
            buf[0], buf[1], buf[2]
        )));
    }
    let payload_len = buf[3] as usize;
    let command = buf[4];
    if payload_len < 3 {
        return Err(Error::unexpected(format!(
            "HECATE payload length {payload_len} is below the documented 3"
        )));
    }
    if command == 0x00 {
        if row.report_id == REPORT_WIRELESS && buf[5] != 0x01 {
            return Err(Error::no_reading(format!(
                "HECATE wireless reports headset off (link 0x{:02X})", buf[5]
            )));
        }
        let level = buf[6];
        if level == 0 || level > 100 {
            return Err(Error::OutOfRange(i64::from(level)));
        }
        let (charging, state) = if payload_len >= 4 && buf.len() >= 8 {
            match buf[7] {
                0 => (Some(false), "discharging"),
                1 => (Some(true), "charging"),
                2 => (Some(true), "full"),
                _ => (None, "charge unknown"),
            }
        } else {
            (None, "charge unknown")
        };
        return Ok(Reading::new(
            level,
            charging,
            format!("HECATE status: {level}% {state} (cmd 0, payload {payload_len})"),
        ));
    }
    if command == 0x01 {
        let level = buf[5];
        if level == 0 || level > 100 {
            return Err(Error::OutOfRange(i64::from(level)));
        }
        let (charging, state) = match buf[6] {
            0 => (Some(false), "discharging"),
            1 => (Some(true), "charging"),
            2 => (Some(true), "full"),
            _ => (None, "charge unknown"),
        };
        return Ok(Reading::new(
            level,
            charging,
            format!("HECATE battery-only status: {level}% {state}"),
        ));
    }
    Err(Error::unexpected(format!(
        "HECATE command 0x{command:02X} is not a status/battery reply"
    )))
}

/// 35BB:A00B: native HECATE 1.2.0 reply (connection mask + packed charge bit)
/// with the documented standard shape accepted as well.
fn parse_g5_max(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 7 {
        return Err(Error::short(buf.len(), 7));
    }
    if buf[0] != row.report_id || buf[1] != 0x35 || buf[2] != 0xBB {
        return Err(Error::unexpected(format!(
            "not a HECATE G5 MAX reply (rid {:02X} {:02X} {:02X})",
            buf[0], buf[1], buf[2]
        )));
    }
    let payload_len = buf[3];
    if payload_len < 2 || buf[4] != 0x00 {
        return Err(Error::unexpected("not a HECATE G5 MAX status reply"));
    }
    let link = buf[5];
    let connected = link & 0x03;
    if connected == 0 {
        return Err(Error::no_reading("HECATE G5 MAX reports headset off (link bits 0)"));
    }
    if connected & 0x01 != 0 {
        let raw = buf[6];
        if raw & 0x80 != 0 {
            let level = raw & 0x7F;
            if level == 0 || level > 100 {
                return Err(Error::OutOfRange(i64::from(level)));
            }
            return Ok(Reading::new(
                level,
                Some(true),
                format!("HECATE G5 MAX packed status: {level}% charging"),
            ));
        }
        let level = raw;
        if level == 0 || level > 100 {
            return Err(Error::OutOfRange(i64::from(level)));
        }
        // Link byte 0x01 is the documented layout (charge code at byte 7).
        // Other non-zero link masks are the native packed layout where bit 7
        // of the battery byte is the only charge bit, so a clear bit means
        // discharging.
        let (charging, state) = if link == 0x01 && payload_len >= 3 && buf.len() >= 8 {
            match buf[7] {
                0 => (Some(false), "discharging"),
                1 => (Some(true), "charging"),
                2 => (Some(true), "full"),
                _ => (None, "charge unknown"),
            }
        } else {
            // Native packed semantics (including link == 1 with no charge byte):
            // bit 7 clear means discharging.
            (Some(false), "discharging")
        };
        return Ok(Reading::new(
            level,
            charging,
            format!("HECATE G5 MAX status: {level}% {state} (link 0x{link:02X})"),
        ));
    }
    // Native layout with only bit 1 set: the level lives at byte 7.
    let raw = *buf.get(7).ok_or(Error::short(buf.len(), 8))?;
    let level = raw & 0x7F;
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(i64::from(level)));
    }
    let charging = raw & 0x80 != 0;
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "HECATE G5 MAX packed status: {level}% {}",
            if charging { "charging" } else { "discharging" }
        ),
    ))
}

fn parse_tws(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 8 {
        return Err(Error::short(buf.len(), 8));
    }
    if buf[0] != row.report_id || buf[1] != 0x35 || buf[2] != 0xBB {
        return Err(Error::unexpected("not a HECATE TWS reply"));
    }
    if buf[3] < 3 || (buf[4] != 0x00 && buf[4] != 0x01) {
        return Err(Error::unexpected("not a HECATE TWS battery answer"));
    }
    let mask = buf[5];
    let left_on = mask & 0x01 != 0;
    let right_on = mask & 0x02 != 0;
    if !left_on && !right_on {
        return Err(Error::no_reading("HECATE TWS reports both buds offline"));
    }
    let mut level: Option<u8> = None;
    let mut charging = false;
    for (index, connected) in [(6usize, left_on), (7usize, right_on)] {
        if !connected {
            continue;
        }
        let raw = buf[index];
        let percent = raw & 0x7F;
        if percent == 0 || percent > 100 {
            continue;
        }
        level = Some(level.map_or(percent, |current| current.min(percent)));
        charging |= raw & 0x80 != 0;
    }
    let Some(level) = level else {
        return Err(Error::no_reading("HECATE TWS connected bud carries no valid level"));
    };
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "HECATE TWS status: {level}% {} (mask 0x{mask:02X})",
            if charging { "charging" } else { "discharging" }
        ),
    ))
}

/// Parse one report read from a collection that proved `row.report_id`.
pub fn parse(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    match row.variant {
        Variant::Standard => parse_standard(row, buf),
        Variant::G5Max => parse_g5_max(row, buf),
        Variant::Tws => parse_tws(row, buf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u16) -> &'static Row {
        row_for_pid(pid).expect("documented HECATE row")
    }

    #[test]
    fn rows_cover_the_twenty_documented_headset_pids_and_merge_names() {
        let headset: Vec<u16> = ROWS.iter().filter(|r| r.variant != Variant::Tws).map(|r| r.pid).collect();
        for pid in [
            0xA00B, 0xA211, 0xA23F, 0xA23E, 0xA228, 0xA229, 0xA22D, 0xA22C, 0xA226, 0xA225,
            0xA22B, 0xA22A, 0xA220, 0xA21F, 0xA239, 0xA238, 0xA233, 0xA232, 0xA235, 0xA234,
        ] {
            assert!(headset.contains(&pid), "missing {pid:04X}");
        }
        assert_eq!(headset.len(), 20);
        // Each wireless PID and its wired sibling share a display name and kind
        // so scan::merge_transports folds them into one row.
        for wireless in ROWS.iter().filter(|r| r.report_id == REPORT_WIRELESS && r.variant != Variant::Tws) {
            assert_eq!(wireless.conn, "rf");
            assert_eq!(ROWS.iter().filter(|r| r.name == wireless.name).count(), 2);
            assert!(ROWS.iter().any(|r| r.name == wireless.name && r.report_id == REPORT_WIRED && r.conn == "usb"));
        }
        assert!(ROWS.iter().all(|r| r.name.chars().count() <= 32));
        // G2 wireless 35BB:A209 has no official battery channel: never enrolled.
        assert!(row_for_pid(0xA209).is_none());
        assert!(row_for_pid(0xFFFF).is_none());
        assert!(row_for_pid(0xD00B).is_none(), "HECATE mouse row must not enter this table");
    }

    #[test]
    fn rows_use_the_expected_report_ids_and_queries_are_read_only_status() {
        for r in ROWS {
            let query = build_query(r);
            assert_eq!(query.len(), 64);
            assert_eq!(query[0], r.report_id);
            assert_eq!(&query[1..5], &[0x35, 0xBB, 0x01, 0x00]);
            assert!(query[5..].iter().all(|b| *b == 0));
            assert!(matches!(r.report_id, REPORT_WIRELESS | REPORT_WIRED));
            assert_ne!(query[0], 0xED, "never build the LED wake packet");
        }
        assert_eq!(row(0xA211).report_id, REPORT_WIRED);
        assert_eq!(row(0xA21F).report_id, REPORT_WIRED);
        assert_eq!(row(0xA00B).report_id, REPORT_WIRELESS);
    }

    #[test]
    fn report_id_proof_requires_both_directions() {
        let g5 = row(0xA00B);
        assert!(report_ids_match(g5, &[0xD0], &[0xD0]));
        assert!(!report_ids_match(g5, &[0x02], &[0x02]));
        assert!(!report_ids_match(g5, &[0xD0], &[0x02]));
        assert!(!report_ids_match(g5, &[0x02], &[0xD0]));
        assert!(!report_ids_match(g5, &[], &[0xD0]));
        assert!(report_ids_match(row(0xA211), &[0x02, 0xE0], &[0xE0]));
    }

    fn standard_reply(rid: u8, level: u8, charge: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        buf[..8].copy_from_slice(&[rid, 0x35, 0xBB, 0x04, 0x00, 0x01, level, charge]);
        buf
    }

    #[test]
    fn standard_status_reply_decodes_level_link_and_charge() {
        let r = parse(row(0xA226), &standard_reply(0xD0, 100, 0)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(false));
        assert!(r.note.contains("discharging"));
        let r = parse(row(0xA226), &standard_reply(0xD0, 78, 1)).unwrap();
        assert_eq!((r.battery, r.charging), (78, Some(true)));
        let r = parse(row(0xA226), &standard_reply(0xD0, 100, 2)).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(true)));
        // Unknown charge byte keeps the level, charge stays unknown (not false).
        let r = parse(row(0xA226), &standard_reply(0xD0, 64, 0xFF)).unwrap();
        assert_eq!((r.battery, r.charging), (64, None));
        // Wired E0: 78% charging. E0 is not gated by the wireless link byte.
        let mut wired = standard_reply(0xE0, 78, 1);
        wired[5] = 0;
        let r = parse(row(0xA225), &wired).unwrap();
        assert_eq!((r.battery, r.charging), (78, Some(true)));
        // Short charge-less reply: level is valid, charge unknown.
        let mut no_charge = standard_reply(0xD0, 65, 0);
        no_charge.truncate(7);
        no_charge[3] = 3;
        let r = parse(row(0xA226), &no_charge).unwrap();
        assert_eq!((r.battery, r.charging), (65, None));
    }

    #[test]
    fn standard_reply_rejects_asleep_out_of_range_wrong_header_and_echo() {
        // Wireless link byte 0 means headset off/docked: never a stale level.
        let mut off = standard_reply(0xD0, 100, 1);
        off[5] = 0;
        assert!(parse(row(0xA23F), &off).is_err());
        let mut off2 = standard_reply(0xD0, 100, 0);
        off2[5] = 4;
        assert!(parse(row(0xA23F), &off2).is_err());
        // Out-of-range levels, zero and malformed commands are refused.
        assert!(parse(row(0xA23F), &standard_reply(0xD0, 105, 0)).is_err());
        assert!(parse(row(0xA23F), &standard_reply(0xD0, 0, 0)).is_err());
        let mut bad_cmd = standard_reply(0xD0, 65, 0);
        bad_cmd[4] = 0x15;
        assert!(parse(row(0xA23F), &bad_cmd).is_err());
        let mut bad_len = standard_reply(0xD0, 65, 0);
        bad_len[3] = 2;
        assert!(parse(row(0xA23F), &bad_len).is_err());
        // Another report id (LED 0xED or the sibling 0x02/0xE0) is rejected.
        assert!(parse(row(0xA23F), &standard_reply(0xED, 80, 0)).is_err());
        assert!(parse(row(0xA23F), &standard_reply(0x02, 80, 0)).is_err());
        assert!(parse(row(0xA211), &standard_reply(0xD0, 80, 0)).is_err());
        // The request echoed back is not a reading.
        let mut echo = vec![0u8; 64];
        echo[..5].copy_from_slice(&[0xD0, 0x35, 0xBB, 0x01, 0x00]);
        assert!(parse(row(0xA23F), &echo).is_err());
        assert!(parse(row(0xA23F), &[0xD0, 0x35]).is_err());
    }

    #[test]
    fn standard_cmd1_battery_only_reply_is_supported() {
        let buf = [0xD0u8, 0x35, 0xBB, 0x03, 0x01, 65, 0x00];
        let r = parse(row(0xA226), &buf).unwrap();
        assert_eq!((r.battery, r.charging), (65, Some(false)));
        let buf = [0xD0u8, 0x35, 0xBB, 0x03, 0x01, 90, 0x01];
        let r = parse(row(0xA226), &buf).unwrap();
        assert_eq!((r.battery, r.charging), (90, Some(true)));
        let mut bad = buf;
        bad[5] = 101;
        assert!(parse(row(0xA226), &bad).is_err());
    }

    #[test]
    fn g5_max_native_packed_replies_and_documented_shape_both_decode() {
        let r = row(0xA00B);
        // Octans #62 native capture: link mask 5 -> battery byte 6 = 0x80|73.
        let mut buf = vec![0u8; 64];
        buf[..8].copy_from_slice(&[0xD0, 0x35, 0xBB, 0x08, 0x00, 0x05, 0x80 | 73, 0]);
        let got = parse(r, &buf).unwrap();
        assert_eq!((got.battery, got.charging), (73, Some(true)));
        // Bit 1 only: level moves to byte 7; bit 7 is its charging bit.
        buf[5] = 2;
        buf[7] = 45;
        let got = parse(r, &buf).unwrap();
        assert_eq!((got.battery, got.charging), (45, Some(false)));
        buf[7] = 0xFF;
        assert!(parse(r, &buf).is_err());
        // Link bits zero = headset off; never returns a level.
        buf[5] = 4;
        assert!(parse(r, &buf).is_err());
        // Wrong report id (0x02 collection) is not accepted for A00B.
        buf[0] = 0x02;
        buf[5] = 1;
        buf[6] = 78;
        assert!(parse(r, &buf).is_err());
        // Octans 7-byte frames: discharging and packed charging.
        let dis = [0xD0u8, 0x35, 0xBB, 0x02, 0x00, 0x01, 93];
        let got = parse(r, &dis).unwrap();
        assert_eq!((got.battery, got.charging), (93, Some(false)));
        let chg = [0xD0u8, 0x35, 0xBB, 0x02, 0x00, 0x01, 0x80 | 93];
        let got = parse(r, &chg).unwrap();
        assert_eq!((got.battery, got.charging), (93, Some(true)));
        // Documented standard-shaped frame (MyFinder official-app facts).
        let got = parse(r, &standard_reply(0xD0, 78, 1)).unwrap();
        assert_eq!((got.battery, got.charging), (78, Some(true)));
        // Non-A00B rows keep the strict standard parser: link=5 is offline.
        assert!(parse(row(0xA226), &buf).is_err());
    }

    #[test]
    fn tws_rows_use_report_d0_and_the_lower_connected_bud() {
        // Octans test frames: mask 03 both buds, 80% and 65% -> 65 discharging.
        let both = [0xD0u8, 0x35, 0xBB, 0x08, 0x00, 0x03, 80, 65, 90];
        let got = parse(row(0xA217), &both).unwrap();
        assert_eq!((got.battery, got.charging), (65, Some(false)));
        let chg = [0xD0u8, 0x35, 0xBB, 0x08, 0x01, 0x03, 0x80 | 90, 70, 50];
        let got = parse(row(0xA217), &chg).unwrap();
        assert_eq!((got.battery, got.charging), (70, Some(true)));
        let single = [0xD0u8, 0x35, 0xBB, 0x08, 0x00, 0x01, 55, 0xFF, 80];
        let got = parse(row(0xA221), &single).unwrap();
        assert_eq!((got.battery, got.charging), (55, Some(false)));
        let off = [0xD0u8, 0x35, 0xBB, 0x08, 0x00, 0x00, 0xFF, 0xFF, 80];
        assert!(parse(row(0xA217), &off).is_err());
        let mut bad = both;
        bad[0] = 0x02;
        assert!(parse(row(0xA217), &bad).is_err());
        assert!(parse(row(0xA217), &both[..7]).is_err());
    }
}
