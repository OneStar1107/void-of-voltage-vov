//! ASUS ROG mice read through their direct vendor collection: the unnumbered
//! 65-byte `00 12 07` query (wired Harpe Ace Mini / Keris II Ace) and the
//! numbered `03 12 07` 64-byte query of the SpeedNova 8K receiver (Harpe II
//! Ace) and the OMNI-style interface of the Gladius IV Ace.
//!
//! Read-only: this module builds one battery query per row and nothing else.
//! It does not overlap `asus_omni` (1ACE / 1C24 / 1A70), `asus_rog` (the
//! 00 12 01 65-byte keyboards) or any DPI / lighting command.
//!
//! # Evidence
//!
//! * Harpe Ace Mini 0B05:1B63 (wired) — Octans `prototable.h` row
//!   `VAR_ROG_DIRECT_1207`: FF00 (`usage` wildcard there), interface 0,
//!   report 0x00, 65-byte output, query `00 12 07`. X-Battery marks it
//!   USB-verified in `docs/ROG_MODELS.md`; its ASUS command channel is
//!   FF01:0001 (`USAGE_PAGE_MOUSE_CTRL`), usage 1, unnumbered/1 report id.
//!   Octans' parser for the unnumbered frame reads percent at reply[5],
//!   charging at reply[10] != 0 and cell mV little-endian at [8..9].
//! * Keris II Ace 0B05:1B16 (wired) — myfinder issue #2487 / G-Helper
//!   `KerisIIAce.cs`: MI_00, FF01:0001, report 0x00, 65/65 bytes, query
//!   `00 12 07`; this is the same G-Helper wired mouse parser as myfinder's
//!   `asus.py` (percent at body[4] after the echo, charging body[9] != 0).
//! * Harpe II Ace over the SpeedNova 8K receiver 0B05:1AD0 — Octans
//!   `VAR_ROG_HARPE2` (FF01:0001, interface 2, report 0x03, 64 bytes),
//!   X-Battery `backends/issue_devices.rs` `RogSpeedNova` (FF01:0001, MI_02
//!   Col03, 64/64, report 0x03, payload[4] = percent, payload[9] = charge)
//!   and myfinder's `asus_omni.py` (1AD0, interface 2, FF01:0001, 64/64,
//!   report 0x03, reply[5] 1..100, reply[10] > 0 charging). The Octans
//!   parser test has the frame `03 12 07 00 00 35 ... 0E FD 00` = 53 %,
//!   3837 mV.
//! * Gladius IV Ace 0B05:1DBF — myfinder #2825 live descriptor: MI_03 Col03,
//!   FF01:0001, report 0x03, 64/64, same `03 12 07` protocol; interface 3,
//!   never interface 2.
//!
//! myfinder's `asus.py` marks the older standalone models (0..4 step gauges
//! such as Chakram / Keris / Pugio II) and the paired PIDs that live inside
//! a receiver; those are intentionally not claimed here because their layout
//! or wired endpoint is not independently proven. No 0xFFFF wildcard exists.

use super::{Error, Reading};

pub const ID: &str = "asus-rog-mouse";

/// ASUSTeK Computer Inc.
pub const VID: u16 = 0x0B05;
/// The vendor collection of all four rows.
pub const PAGE: u16 = 0xFF01;
pub const USAGE: u16 = 0x0001;

/// Report id 0: unnumbered 65-byte query/reply (wired mice).
pub const REPORT_UNNUMBERED: u8 = 0x00;
/// Report id 3: numbered 64-byte query/reply (SpeedNova / Gladius IV OMNI).
pub const REPORT_NUMBERED: u8 = 0x03;
pub const OPCODE_QUERY: u8 = 0x12;
pub const SUB_BATTERY: u8 = 0x07;

/// Lengths include the report id.
pub const LEN_UNNUMBERED: usize = 65;
pub const LEN_NUMBERED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Report id 0, 65/65-byte collection: send `00 12 07` + 62 zeros.
    /// Parse accepts 65 bytes with the leading 0x00 or the hidapi-style
    /// 64-byte body that starts directly with `12 07`.
    Unnumbered65,
    /// Report id 0x03, 64/64-byte collection: send `03 12 07` + 61 zeros.
    Numbered64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    /// `usb` for the wired rows, `rf` for the receiver rows.
    pub conn: &'static str,
    pub layout: Layout,
    /// Exact interface number of the vendor collection (`mi_XX`).
    pub interface: u8,
}

pub const ROWS: &[Row] = &[
    Row {
        pid: 0x1B63,
        name_zh: "ROG 龙鳞 Ace Mini",
        name_en: "ROG Harpe Ace Mini",
        conn: "usb",
        layout: Layout::Unnumbered65,
        interface: 0,
    },
    Row {
        pid: 0x1B16,
        name_zh: "ROG 月刃 2 Ace",
        name_en: "ROG Keris II Ace",
        conn: "usb",
        layout: Layout::Unnumbered65,
        interface: 0,
    },
    Row {
        pid: 0x1AD0,
        name_zh: "ROG 龙鳞 2 Ace",
        name_en: "ROG Harpe II Ace",
        conn: "rf",
        layout: Layout::Numbered64,
        interface: 2,
    },
    Row {
        pid: 0x1DBF,
        name_zh: "ROG 战刃 4 Ace",
        name_en: "ROG Gladius IV Ace",
        conn: "rf",
        layout: Layout::Numbered64,
        interface: 3,
    },
    Row {
        pid: 0x1A94,
        name_zh: "ROG 龙鳞 Ace",
        name_en: "ROG Harpe Ace Aim Lab Edition",
        conn: "rf",
        layout: Layout::Unnumbered65,
        interface: 0,
    },
    Row {
        pid: 0x1A92,
        name_zh: "ROG 龙鳞 Ace",
        name_en: "ROG Harpe Ace Aim Lab Edition",
        conn: "usb",
        layout: Layout::Unnumbered65,
        interface: 0,
    },
];

pub fn row_for(pid: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid)
}

/// Exact VID:PID + vendor collection + interface + report lengths.
///
/// Unnumbered rows require the 65/65-byte interface-0 collection; receiver
/// rows require the 64/64-byte collection on their exact interface (MI_02
/// for 1AD0, MI_03 for 1DBF). Other collections of the same mouse/receiver
/// never qualify.
#[allow(clippy::too_many_arguments)]
pub fn collection_matches(
    row: &Row,
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    interface: Option<u8>,
    input_len: u16,
    output_len: u16,
) -> bool {
    if vid != VID
        || pid != row.pid
        || page != PAGE
        || usage != USAGE
        || interface != Some(row.interface)
    {
        return false;
    }
    match row.layout {
        Layout::Unnumbered65 => {
            input_len as usize == LEN_UNNUMBERED && output_len as usize == LEN_UNNUMBERED
        }
        Layout::Numbered64 => {
            input_len as usize == LEN_NUMBERED && output_len as usize == LEN_NUMBERED
        }
    }
}

/// The one battery query for this row, zero-padded to the collection length.
pub fn query(row: &Row) -> Vec<u8> {
    match row.layout {
        Layout::Unnumbered65 => {
            let mut frame = [0u8; LEN_UNNUMBERED];
            frame[0] = REPORT_UNNUMBERED;
            frame[1] = OPCODE_QUERY;
            frame[2] = SUB_BATTERY;
            frame.to_vec()
        }
        Layout::Numbered64 => {
            let mut frame = [0u8; LEN_NUMBERED];
            frame[0] = REPORT_NUMBERED;
            frame[1] = OPCODE_QUERY;
            frame[2] = SUB_BATTERY;
            frame.to_vec()
        }
    }
}

/// Cell voltage is informational (the percentage is already the measured
/// byte). Octans validates little-endian first and falls back to big-endian;
/// only a value inside the documented cell range is mentioned in the note.
fn plausible_mv(low: u8, high: u8) -> Option<u16> {
    let le = u16::from_le_bytes([low, high]);
    if (2500..=5000).contains(&le) {
        return Some(le);
    }
    let be = u16::from_be_bytes([low, high]);
    (2500..=5000).contains(&be).then_some(be)
}

fn check_percent(raw: u8) -> Result<u8, Error> {
    if raw == 0 {
        return Err(Error::no_reading(
            "ASUS ROG mouse level byte is 0x00 (standby / asleep), not 0%",
        ));
    }
    if raw > 100 {
        return Err(Error::OutOfRange(raw as i64));
    }
    Ok(raw)
}

fn parse_unnumbered(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    let body: &[u8] = match buf.len() {
        LEN_UNNUMBERED => {
            if buf[0] != REPORT_UNNUMBERED {
                return Err(Error::unexpected(format!(
                    "{}: 65-byte report starts 0x{:02X}, expected unnumbered report id 0x00",
                    row.name_en, buf[0]
                )));
            }
            &buf[1..]
        }
        LEN_NUMBERED => {
            if buf.iter().all(|b| *b == 0) {
                return Err(Error::no_reading(format!(
                    "{}: all-zero reply (asleep or standby), not 0%",
                    row.name_en
                )));
            }
            if buf[0] != OPCODE_QUERY {
                return Err(Error::unexpected(format!(
                    "{}: 64-byte reply starts 0x{:02X}, expected 12 07 without report id",
                    row.name_en, buf[0]
                )));
            }
            buf
        }
        got if got < LEN_NUMBERED => return Err(Error::short(got, LEN_NUMBERED)),
        got => {
            return Err(Error::unexpected(format!(
                "{}: reply is {got} bytes, expected 65 with an unnumbered report id (or 64 without)",
                row.name_en
            )))
        }
    };
    if body[0] == 0xFF && body[1] == 0xAA {
        return Err(Error::no_reading(format!(
            "{}: FF AA reported (asleep or disabled), not 0%",
            row.name_en
        )));
    }
    if body.iter().all(|b| *b == 0) {
        return Err(Error::no_reading(format!(
            "{}: all-zero reply (asleep or standby), not 0%",
            row.name_en
        )));
    }
    if body[0] != OPCODE_QUERY || body[1] != SUB_BATTERY {
        return Err(Error::unexpected(format!(
            "{}: not a 12 07 battery reply (starts {:02X} {:02X})",
            row.name_en, body[0], body[1]
        )));
    }
    if body[4] == 0xFF && body[5] == 0xAA {
        return Err(Error::no_reading(format!(
            "{}: FF AA inside the 12 07 reply (asleep or disabled)",
            row.name_en
        )));
    }
    let raw = check_percent(body[4])?;
    // myfinder's G-Helper wired-mouse parser: charge byte 9 (after the echo
    // start) non-zero means charging. Non-zero is true, zero is false.
    let charging = body[9] != 0;
    let mut note = format!(
        "{}: {}% at body byte 4 (12 07), charge byte 0x{:02X}",
        row.name_en, raw, body[9]
    );
    if let Some(mv) = plausible_mv(body[7], body[8]) {
        note.push_str(&format!(", {mv} mV"));
    }
    Ok(Reading::new(raw, Some(charging), note))
}

fn parse_numbered(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < LEN_NUMBERED {
        return Err(Error::short(buf.len(), LEN_NUMBERED));
    }
    if buf.len() != LEN_NUMBERED {
        return Err(Error::unexpected(format!(
            "{}: reply is {} bytes, the numbered protocol is exactly 64 bytes",
            row.name_en,
            buf.len()
        )));
    }
    if buf[0] != REPORT_NUMBERED {
        return Err(Error::unexpected(format!(
            "{}: report id 0x{:02X}, this channel is 0x03",
            row.name_en, buf[0]
        )));
    }
    if buf[1] == 0xFF && buf[2] == 0xAA {
        return Err(Error::no_reading(format!(
            "{}: 03 FF AA reported (asleep or disabled), not 0%",
            row.name_en
        )));
    }
    if buf[1..].iter().all(|b| *b == 0) {
        return Err(Error::no_reading(format!(
            "{}: empty reply (asleep or standby), not 0%",
            row.name_en
        )));
    }
    if buf[1] != OPCODE_QUERY || buf[2] != SUB_BATTERY {
        return Err(Error::unexpected(format!(
            "{}: not a 03 12 07 battery reply (starts {:02X} {:02X} {:02X})",
            row.name_en, buf[0], buf[1], buf[2]
        )));
    }
    if buf[5] == 0xFF && buf[6] == 0xAA {
        return Err(Error::no_reading(format!(
            "{}: FF AA inside the 03 12 07 reply (asleep or disabled)",
            row.name_en
        )));
    }
    let raw = check_percent(buf[5])?;
    // X-Battery RogSpeedNova: payload[9] != 0 -> charging (reply[10]);
    // Octans VAR_ROG_HARPE2 and myfinder use the same byte.
    let charging = buf[10] != 0;
    let mut note = format!(
        "{}: {}% at reply byte 5 (03 12 07), charge byte 0x{:02X}",
        row.name_en, raw, buf[10]
    );
    if let Some(mv) = plausible_mv(buf[8], buf[9]) {
        note.push_str(&format!(", {mv} mV"));
    }
    Ok(Reading::new(raw, Some(charging), note))
}

/// Decode a battery reply for `row`. 0 % (with or without charging), FF AA,
/// all-zero frames, wrong report ids/echoes/lengths and values above 100 are
/// errors; `Ok` always means a real 1..=100 percentage.
pub fn parse(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    match row.layout {
        Layout::Unnumbered65 => parse_unnumbered(row, buf),
        Layout::Numbered64 => parse_numbered(row, buf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(total: usize, prefix: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; total];
        out[..prefix.len()].copy_from_slice(prefix);
        out
    }

    fn harpe_mini() -> &'static Row {
        row_for(0x1B63).expect("Harpe Ace Mini row")
    }

    fn harpe2() -> &'static Row {
        row_for(0x1AD0).expect("Harpe II Ace row")
    }

    #[test]
    fn rows_are_unique_exact_pids_with_explicit_layouts_and_interfaces() {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for row in ROWS {
            assert!(seen.insert(row.pid), "duplicate PID {:04X}", row.pid);
            let (len, page) = match row.layout {
                Layout::Unnumbered65 => (65u16, 0xFF01u16),
                Layout::Numbered64 => (64, 0xFF01),
            };
            assert!(collection_matches(row, VID, row.pid, page, USAGE, Some(row.interface), len, len));
            // asus-omni (1ACE / 1C24 / 1A70), the 65/65 ROG keyboards and
            // anything on another page are never claimed.
            assert!(!matches!(row.pid, 0x1ACE | 0x1C24 | 0x1C25 | 0x1A70 | 0x1A72 | 0x196B | 0x1A85 | 0x1A83));
            assert!(row.conn == "usb" || row.conn == "rf");
        }
        assert_eq!(ROWS.len(), 6);
        assert_eq!(row_for(0xFFFF), None);
        assert_eq!(row_for(0x1B63).unwrap().interface, 0);
        assert_eq!(row_for(0x1B16).unwrap().interface, 0);
        assert_eq!(row_for(0x1AD0).unwrap().interface, 2);
        assert_eq!(row_for(0x1DBF).unwrap().interface, 3);
        assert_eq!(row_for(0x1AD0).unwrap().layout, Layout::Numbered64);
        assert_eq!(row_for(0x1DBF).unwrap().layout, Layout::Numbered64);
        assert_eq!(row_for(0x1A94).unwrap().layout, Layout::Unnumbered65);
        assert_eq!(row_for(0x1A92).unwrap().interface, 0);
    }

    #[test]
    fn collection_guard_needs_exact_interface_lengths_usage_and_page() {
        let mini = harpe_mini();
        assert!(collection_matches(mini, VID, 0x1B63, 0xFF01, 1, Some(0), 65, 65));
        // 64-byte (Omni-shaped) reports or a wrong interface are not 1B63's contract.
        assert!(!collection_matches(mini, VID, 0x1B63, 0xFF01, 1, Some(0), 64, 64));
        assert!(!collection_matches(mini, VID, 0x1B63, 0xFF00, 1, Some(0), 65, 65));
        assert!(!collection_matches(mini, VID, 0x1B63, 0xFF01, 1, Some(2), 65, 65));
        assert!(!collection_matches(mini, VID, 0x1B63, 0xFF01, 1, None, 65, 65));
        assert!(!collection_matches(mini, VID, 0x1B63, 0xFF01, 2, Some(0), 65, 65));
        assert!(!collection_matches(mini, 0x1B1C, 0x1B63, 0xFF01, 1, Some(0), 65, 65));
        // Keris II Ace has its own PID and cannot borrow the Mini's.
        let keris = row_for(0x1B16).unwrap();
        assert!(collection_matches(keris, VID, 0x1B16, 0xFF01, 1, Some(0), 65, 65));
        assert!(!collection_matches(keris, VID, 0x1B63, 0xFF01, 1, Some(0), 65, 65));
        // Harpe II Ace receiver: only MI_02, FF01:0001, 64/64.
        assert!(collection_matches(harpe2(), VID, 0x1AD0, 0xFF01, 1, Some(2), 64, 64));
        assert!(!collection_matches(harpe2(), VID, 0x1AD0, 0xFF01, 1, Some(3), 64, 64));
        assert!(!collection_matches(harpe2(), VID, 0x1AD0, 0xFF01, 1, Some(2), 65, 65));
        assert!(!collection_matches(harpe2(), VID, 0x1AD0, 0xFF00, 1, Some(2), 64, 64));
        assert!(!collection_matches(harpe2(), VID, 0x1ACE, 0xFF01, 1, Some(2), 64, 64));
        // Gladius IV Ace: only MI_03; never interface 2, never 1ACE.
        let gladius = row_for(0x1DBF).unwrap();
        assert!(collection_matches(gladius, VID, 0x1DBF, 0xFF01, 1, Some(3), 64, 64));
        assert!(!collection_matches(gladius, VID, 0x1DBF, 0xFF01, 1, Some(2), 64, 64));
        assert!(!collection_matches(gladius, VID, 0x1ACE, 0xFF01, 1, Some(2), 64, 64));
    }

    #[test]
    fn each_row_builds_exactly_one_read_only_battery_query() {
        let mini = harpe_mini();
        let frame = query(mini);
        assert_eq!(frame.len(), 65);
        assert_eq!(&frame[..3], &[0x00, 0x12, 0x07]);
        assert!(frame[3..].iter().all(|b| *b == 0));
        let harpe = query(harpe2());
        assert_eq!(harpe.len(), 64);
        assert_eq!(&harpe[..3], &[0x03, 0x12, 0x07]);
        assert!(harpe[3..].iter().all(|b| *b == 0));
        let gladius = query(row_for(0x1DBF).unwrap());
        assert_eq!(gladius, harpe, "same 03 12 07 query on another interface");
        let keris = query(row_for(0x1B16).unwrap());
        assert_eq!(keris, frame, "same unnumbered query on the other wired row");
    }

    #[test]
    fn unnumbered_replies_accept_with_or_without_report_id_and_read_body_offsets() {
        let row = harpe_mini();
        // 65-byte Windows reply with unnumbered report id 0: 62 % not charging.
        let with_id = fill(65, &[0x00, 0x12, 0x07, 0x00, 0x00, 62, 2, 20, 0x3F, 0x10, 0x00]);
        let reading = parse(row, &with_id).expect("valid 00 12 07 reply");
        assert_eq!(reading.battery, 62);
        assert_eq!(reading.charging, Some(false));
        assert_eq!(reading.on_power, false);
        assert!(reading.note.contains("ROG Harpe Ace Mini"));
        assert!(reading.note.contains("4159 mV"));
        // hidapi-style 64 bytes starting directly with 12 07.
        let bare = &with_id[1..];
        let reading = parse(row, bare).expect("valid 12 07 reply without report id");
        assert_eq!(reading.battery, 62);
        assert_eq!(reading.charging, Some(false));
        // Charge byte 10 non-zero -> true; charging 0% is still never shown as 0%.
        let mut charging = with_id.clone();
        charging[10] = 0x01;
        assert_eq!(parse(row, &charging).unwrap().charging, Some(true));
        let mut keris = fill(65, &[0x00, 0x12, 0x07, 0, 0, 88, 0, 0, 0, 0, 1]);
        assert_eq!(parse(row_for(0x1B16).unwrap(), &keris).unwrap().battery, 88);
        keris[0] = 0x03;
        assert!(matches!(parse(row, &keris), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn numbered_speednova_replies_read_reply_byte_5_and_charge_byte_10() {
        let row = harpe2();
        // Octans' test shape: 03 12 07 ... 0x35=53, 0x0E 0xFD = 3837 mV, byte10=0.
        let report = fill(64, &[0x03, 0x12, 0x07, 0, 0, 53, 0, 0, 0x0E, 0xFD, 0x00]);
        let reading = parse(row, &report).expect("valid 03 12 07 reply");
        assert_eq!(reading.battery, 53);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("ROG Harpe II Ace"));
        assert!(reading.note.contains("3837 mV"));
        let mut on_charge = report.clone();
        on_charge[10] = 1;
        assert_eq!(parse(row, &on_charge).unwrap().charging, Some(true));
        // Gladius IV Ace uses the same layouts; the guard lives in scan/IO.
        let mut gladius = report.clone();
        gladius[5] = 76;
        let reading = parse(row_for(0x1DBF).unwrap(), &gladius).expect("same parser");
        assert_eq!(reading.battery, 76);
        // Wrong report id (00-prefixed) is refused by the numbered layout.
        let wrong_id = fill(64, &[0x00, 0x12, 0x07, 0, 0, 53]);
        assert!(matches!(parse(row, &wrong_id), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn zero_and_out_of_range_and_ff_aa_are_never_a_reading() {
        let row = harpe2();
        for raw in [0u8, 0xFF, 101, 0xFE] {
            let mut report = fill(64, &[0x03, 0x12, 0x07, 0, 0, raw, 0, 0, 0, 0, 1]);
            let got = parse(row, &report);
            match raw {
                0 => assert!(matches!(got, Err(Error::NoReading(_))), "0% with charging must still be no reading"),
                0xFF | 101 | 0xFE => assert!(matches!(got, Err(Error::OutOfRange(_))), "0x{raw:02X}"),
                _ => unreachable!(),
            }
            report[10] = 0;
            assert!(parse(row, &report).is_err());
        }
        // FF AA with and without a report-id prefix, plus an echoed FF AA.
        for prefix in [
            vec![0x03u8, 0xFF, 0xAA],
            vec![0x03, 0x12, 0x07, 0, 0, 0xFF, 0xAA],
            vec![0x03, 0x12, 0x07, 0, 0, 0, 0, 0, 0, 0, 0],
        ] {
            let report = fill(64, &prefix);
            assert!(matches!(parse(row, &report), Err(Error::NoReading(_))), "{prefix:02X?}");
        }
        // Unnumbered FF AA forms.
        for prefix in [
            vec![0x00u8, 0xFF, 0xAA],
            vec![0x00, 0x12, 0x07, 0, 0, 0xFF, 0xAA],
            vec![0x00, 0x00, 0x00, 0x00, 0x00],
        ] {
            let report = fill(65, &prefix);
            assert!(matches!(parse(harpe_mini(), &report), Err(Error::NoReading(_))), "{prefix:02X?}");
        }
    }

    #[test]
    fn wrong_signature_echo_and_lengths_are_rejected() {
        let row = harpe2();
        let good = fill(64, &[0x03, 0x12, 0x07, 0, 0, 53]);
        // Keyboard command 12 01 and another mouse sub-command are not 12 07.
        let mut wrong = good.clone();
        wrong[2] = 0x01;
        assert!(matches!(parse(row, &wrong), Err(Error::Unexpected { .. })));
        let mut wrong = good.clone();
        wrong[2] = 0x00;
        assert!(matches!(parse(row, &wrong), Err(Error::Unexpected { .. })));
        for len in [0usize, 1, 2, 5, 63] {
            assert!(matches!(parse(row, &good[..len]), Err(Error::ShortReport { .. })), "short {len}");
        }
        let mut long = good.clone();
        long.push(0);
        assert!(matches!(parse(row, &long), Err(Error::Unexpected { .. })));
        // Unnumbered: <64 short, exactly 64 must start 12 07, >65 refused, 65 must start 00.
        let mini_good = fill(65, &[0x00, 0x12, 0x07, 0, 0, 53]);
        for len in [0usize, 10, 63] {
            assert!(matches!(parse(harpe_mini(), &mini_good[..len]), Err(Error::ShortReport { .. })));
        }
        let mut six_four = mini_good[..64].to_vec();
        six_four[0] = 0x00;
        assert!(matches!(parse(harpe_mini(), &six_four), Err(Error::Unexpected { .. })));
        let mut six_six = mini_good.clone();
        six_six.push(0);
        assert!(matches!(parse(harpe_mini(), &six_six), Err(Error::Unexpected { .. })));
        let mut wrong_id = mini_good.clone();
        wrong_id[0] = 0x01;
        assert!(matches!(parse(harpe_mini(), &wrong_id), Err(Error::Unexpected { .. })));
        let mut other_sub = fill(64, &[0x12, 0x08, 0x00, 0, 0, 53]);
        assert!(matches!(parse(harpe_mini(), &other_sub[..64]), Err(Error::Unexpected { .. })));
        other_sub[1] = 0x07;
        // A bare 64-byte frame starting 12 07 is valid for the unnumbered layout.
        assert_eq!(parse(harpe_mini(), &fill(64, &[0x12, 0x07, 0, 0, 53])).unwrap().battery, 53);
    }
}
