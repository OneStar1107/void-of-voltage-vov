//! ASUS ROG standalone 65-byte keyboards (Octans `VAR_ROG_KB_1201`).
//!
//! Read-only: this module only builds the single battery query `00 12 01`
//! and decodes its answer. It carries no lighting, DPI, polling-rate, macro
//! or firmware command.
//!
//! # Evidence for ROG Claymore II (0B05:196B)
//!
//! * Octans `engine/prototable.h` (ROG Claymore II row): 0x0B05:0x196B,
//!   usage page 0xFF00, report id 0x00, 65-byte output,
//!   `VAR_ROG_KB_1201` (TX_OUTPUT_INTR). `octans_proto_build_rog_kb(0x00, ...)`
//!   writes `00 12 01` zero-padded; `octans_proto_parse_rog_kb` takes the
//!   level from byte 6 and charging from byte 9 == 1 (report id at byte 0).
//! * myfinder `engine/families/builtin/asus_rog_keyboard.json`: 196B on
//!   FF00:0001, unnumbered 65-byte input and output reports; request
//!   `00 12 01`; 64-byte reply starting `12 01`, level at [5], charging
//!   [8] == 0x01, asleep [5] in {0x00, 0xFF}.
//! * BatteryHub `src/drivers/rog_azoth.rs` row
//!   `(0x196B, 0, 1, "ROG Claymore II", "claymore2", false, 6)`: interface 1's
//!   FF00 collection, request `[0x00, 0x12, 0x01]`, reply checked at
//!   [1]=0x12 [2]=0x01, level [6], charging [9] == 1, FF AA at [1..2] asleep.
//! * BatteryHub issue #1175 (sincerelytear, 2026-12-07) is the Claymore II
//!   capture behind that row: the dongle enumerates as
//!   `USB\VID_0B05&PID_196B "ROG CLAYMORE II"` with MI_01 as the FF00 vendor
//!   collection (Input 65 / Output 65), and the answer to `00 12 01` was
//!   `00 12 01 00 00 00 2D 02 01 00 19 ...` — 0x2D = 45 %, byte 9 = 0.
//! * X-Battery `src/backends/readonly_table.rs` `AsusRogKb { pct_off: 5 }`
//!   for 196B: strips the leading 0x00 of a 65-byte reply, then checks
//!   `12 01`, level at [5], charging [8] == 1; 0x00 / 0xFF = offline.
//!
//! The same table carries the other standalone ROG keyboards already listed by
//! Octans (`VAR_ROG_KB_1201` rows for 1A85/1A83/1B3F/1CEF/1AAE/1B78/1A07 and
//! the Falchion family 193E/193C/1B04), myfinder `asus_rog_keyboard.json` (level
//! @5) / `asus_rog_falchion.json` (level @10) and BatteryHub `rog_azoth.rs`.
//! The Falchion family moves only the level byte (body [10]); the charge byte
//! stays [8]. Rows already handled through `asus_omni` (receiver 1ACE, wired
//! keyboard 1C24, wired mouse 1A70; 1C25 stays out because it is the receiver's
//! paired keyboard PID) and the unverified 19F8/1DA2 rows are not in this table.
//!
//! All offsets below are offsets into the 64-byte body, i.e. after the leading
//! unnumbered report id 0x00 is removed. [parse] accepts both the 65-byte
//! Windows reply with the report id and the 64-byte hidapi-style reply without
//! it, so the same parser covers both transports.
//!
//! The keyboard has several HID collections (MI_00 / MI_03 keyboard, MI_02
//! mouse-ish, a 0xFFC0 21-byte collection, ...). Only MI_01's FF00:0001 65/65
//! collection is the battery channel; the scan tries every qualifying collection
//! of the dongle and emits one row, never one row per collection.

use super::{Error, Reading};

pub const ID: &str = "asus-rog";

/// ASUSTeK Computer Inc.
pub const VID: u16 = 0x0B05;
/// The battery vendor collection of the standalone ROG keyboards.
pub const PAGE: u16 = 0xFF00;
pub const USAGE: u16 = 0x0001;
/// InputReportByteLength and OutputReportByteLength of the collection
/// (`REPORT_LEN` is also the length of the padded query).
pub const REPORT_LEN: u16 = 65;
pub const QUERY_LEN: usize = REPORT_LEN as usize;

/// Offsets in the reply body, with the report id already removed.
/// Keyboard layout (Claymore II, Azoth, Scope, ...): reply [5] / charge [8].
pub const KEYBOARD_LEVEL_AT: usize = 5;
/// Falchion family (193C / 193E / 1B04): level at [10], same charge byte.
pub const FALCHION_LEVEL_AT: usize = 10;
/// Charging byte (`0x01` = charging, `0x00` = not charging).
pub const CHARGE_AT: usize = 8;

/// One exact-PID row. `name_zh` / `name_en` are what the device table shows;
/// `conn` follows the evidence (all current rows are the 2.4 GHz dongle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub kind: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub conn: &'static str,
    /// Index of the percentage byte in the reply body (without report id).
    pub level_at: usize,
    /// Lower-case substring that must appear in a non-empty product string.
    pub model_key: &'static str,
}

/// Rows with an explicit, verifiable source.
///
/// The first row (ROG Claymore II, 0x196B) is the one with a real owner capture
/// (BatteryHub issue #1175). The other standalone ROG keyboards come from the
/// Octans `VAR_ROG_KB_1201` rows, myfinder's `asus_rog_keyboard.json` /
/// `asus_rog_falchion.json` and BatteryHub's `rog_azoth.rs` model table.
/// 0x1ACE, 0x1C24 and 0x1A70 stay with `asus_omni`; this table must never
/// claim them. The 0xFFFF wildcard rows and the shared 0x1AD0 receiver (a
/// keyboard answer is needed to tell it apart) are deliberately not claimed.
pub const ROWS: &[Row] = &[
    Row {
        pid: 0x196B,
        kind: "keyboard",
        name_zh: "ROG 龙骑士 2",
        name_en: "ROG Claymore II",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "claymore",
    },
    // Octans: ROG Azoth (2.4G dongle 1A85, wired 1A83). The name matches
    // bt_localized("azoth") = ("ROG 夜魔", "ROG Azoth") so the Bluetooth copy
    // folds onto the same row.
    Row {
        pid: 0x1A85,
        kind: "keyboard",
        name_zh: "ROG 夜魔",
        name_en: "ROG Azoth",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "azoth",
    },
    Row {
        pid: 0x1A83,
        kind: "keyboard",
        name_zh: "ROG 夜魔",
        name_en: "ROG Azoth",
        conn: "usb",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "azoth",
    },
    Row {
        pid: 0x1B3F,
        kind: "keyboard",
        name_zh: "ROG Azoth Extreme",
        name_en: "ROG Azoth Extreme",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "azoth",
    },
    Row {
        pid: 0x1CEF,
        kind: "keyboard",
        name_zh: "ROG Azoth Extreme SE",
        name_en: "ROG Azoth Extreme SE",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "azoth",
    },
    Row {
        pid: 0x1AAE,
        kind: "keyboard",
        name_zh: "ROG Strix Scope II 96 Wireless",
        name_en: "ROG Strix Scope II 96 Wireless",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "scope",
    },
    Row {
        pid: 0x1B78,
        kind: "keyboard",
        name_zh: "ROG Strix Scope II 96 RX Wireless",
        name_en: "ROG Strix Scope II 96 RX Wireless",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "scope",
    },
    Row {
        pid: 0x1A07,
        kind: "keyboard",
        name_zh: "ROG Strix Scope RX TKL Wireless",
        name_en: "ROG Strix Scope RX TKL Wireless",
        conn: "rf",
        level_at: KEYBOARD_LEVEL_AT,
        model_key: "scope",
    },
    // Falchion family: level at body[10] (report byte [11]), charge at [8].
    Row {
        pid: 0x193E,
        kind: "keyboard",
        name_zh: "ROG Falchion",
        name_en: "ROG Falchion",
        conn: "rf",
        level_at: FALCHION_LEVEL_AT,
        model_key: "falchion",
    },
    Row {
        pid: 0x193C,
        kind: "keyboard",
        name_zh: "ROG Falchion",
        name_en: "ROG Falchion",
        conn: "usb",
        level_at: FALCHION_LEVEL_AT,
        model_key: "falchion",
    },
    Row {
        pid: 0x1B04,
        kind: "keyboard",
        name_zh: "ROG Falchion RX Low Profile",
        name_en: "ROG Falchion RX Low Profile",
        conn: "rf",
        level_at: FALCHION_LEVEL_AT,
        model_key: "falchion",
    },
];

pub fn row_for(pid: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid)
}

/// Product-name guard: an empty string is accepted (a descriptor read can
/// fail), as are strings carrying the ASUS/ROG brand, a receiver marker, or
/// this row's model keyword. `ROG CLAYMORE II` is the product string reported
/// in BatteryHub issue #1175. A conflicting non-empty name is rejected.
fn product_matches(row: &Row, product: &str) -> bool {
    let trimmed = product.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("rog")
        || lower.contains("asus")
        || lower.contains("receiver")
        || lower.contains(row.model_key)
}

/// Exact VID:PID + collection + product guard. Report lengths are handled by
/// [collection_matches]; this mirrors the other protocol `row_matches` APIs.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == VID && pid == row.pid && page == PAGE && usage == USAGE && product_matches(row, product)
}

/// Full collection admission: the guards above plus the documented 65/65-byte
/// report lengths. A 64-byte receiver channel (the Omni keyboard channel is
/// 64 bytes, numbered) or the 21-byte 0xFFC0 collection never qualifies.
pub fn collection_matches(
    row: &Row,
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
    product: &str,
) -> bool {
    input_len >= REPORT_LEN
        && output_len >= REPORT_LEN
        && row_matches(row, vid, pid, page, usage, product)
}

/// The one battery query: `00 12 01` padded with zeros to 65 bytes. Byte 0 is
/// the unnumbered report id 0x00. This is the only frame this module emits.
pub fn query() -> [u8; QUERY_LEN] {
    let mut frame = [0u8; QUERY_LEN];
    frame[1] = 0x12;
    frame[2] = 0x01;
    frame
}

/// Decode one reply for `row`.
///
/// Accepted shapes: the 65-byte Windows report with the leading report id
/// 0x00, and the 64-byte hidapi-style report that starts directly with
/// `12 01`. The reply must then carry `12 01` at the start of the body.
///
/// 0x00 and 0xFF in the level byte and the `FF AA` error frame are "no
/// reading" (asleep / switched off / device has no level), never 0 %. A value
/// above 100 is out of range. Charging is `Some(true)` only for the
/// documented byte 0x01, `Some(false)` for 0x00 and `None` for any other
/// value (unknown, not a guess).
pub fn parse(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    if (buf.len() >= 3 && buf[0] == 0x00 && buf[1] == 0xFF && buf[2] == 0xAA)
        || (buf.len() >= 2 && buf[0] == 0xFF && buf[1] == 0xAA)
    {
        return Err(Error::no_reading(format!(
            "{}: FF AA reported (asleep or off)",
            row.name_en
        )));
    }
    let (body, skipped) = if buf.first() == Some(&0x00) {
        (&buf[1..], 1usize)
    } else {
        (buf, 0usize)
    };
    let need = row.level_at.max(CHARGE_AT) + 1;
    if body.len() < need {
        return Err(Error::short(buf.len(), need + skipped));
    }
    if body[0] != 0x12 || body[1] != 0x01 {
        return Err(Error::unexpected(format!(
            "{}: not a 12 01 battery reply (starts {:02X} {:02X})",
            row.name_en,
            body[0],
            body[1]
        )));
    }
    let raw = body[row.level_at];
    if raw == 0x00 || raw == 0xFF {
        return Err(Error::no_reading(format!(
            "{}: byte {} is 0x{:02X} (no level / asleep), not 0%",
            row.name_en, row.level_at, raw
        )));
    }
    if raw > 100 {
        return Err(Error::OutOfRange(raw as i64));
    }
    let charging = match body[CHARGE_AT] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Ok(Reading::new(
        raw,
        charging,
        format!(
            "{}: {}% at body byte {}, charge byte 0x{:02X}",
            row.name_en, raw, row.level_at, body[CHARGE_AT]
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocols::parse_hex;

    /// The exact prefix from BatteryHub issue #1175 (Claymore II owner):
    /// 65 bytes, report id 0x00, 45 %, byte 9 = 0x00 not charging.
    const CLAYMORE_ISSUE_1175: &str =
        "00 12 01 00 00 00 2D 02 01 00 19 2D A9 0E 00 00";

    fn issue_frame() -> Vec<u8> {
        let mut frame = parse_hex(CLAYMORE_ISSUE_1175).expect("hex fixture");
        frame.resize(QUERY_LEN, 0);
        frame
    }

    fn claymore() -> &'static Row {
        row_for(0x196B).expect("Claymore II row")
    }

    #[test]
    fn the_claymore_ii_row_is_the_exact_octans_and_issue_pid() {
        let row = claymore();
        assert_eq!(row.pid, 0x196B);
        assert_eq!(row.kind, "keyboard");
        assert_eq!(row.name_en, "ROG Claymore II");
        assert_eq!(row.conn, "rf");
        assert_eq!(row.level_at, KEYBOARD_LEVEL_AT);
        assert_eq!(row.level_at, 5);
        assert_eq!(ROWS.len(), 11, "Claymore II + 10 other standalone ROG keyboards");
    }

    #[test]
    fn the_other_standalone_rog_rows_have_unique_exact_pids_and_both_level_layouts() {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for row in ROWS {
            assert!(seen.insert(row.pid), "duplicate PID {:04X}", row.pid);
            assert_eq!(row.kind, "keyboard");
            assert!(matches!(row.conn, "rf" | "usb"));
            assert!(matches!(row.level_at, KEYBOARD_LEVEL_AT | FALCHION_LEVEL_AT));
            // The collection this driver speaks is FF00:0001 65/65 for every row.
            assert!(collection_matches(
                row,
                0x0B05,
                row.pid,
                0xFF00,
                0x0001,
                65,
                65,
                ""
            ));
            // asus_omni's wired/receiver set must never be claimed here.
            assert!(!matches!(row.pid, 0x1ACE | 0x1C24 | 0x1C25 | 0x1A70));
        }
        assert_eq!(row_for(0x1A85).unwrap().name_en, "ROG Azoth");
        assert_eq!(row_for(0x1A85).unwrap().conn, "rf");
        assert_eq!(row_for(0x1A83).unwrap().conn, "usb");
        assert_eq!(row_for(0x1B78).unwrap().name_en, "ROG Strix Scope II 96 RX Wireless");
        assert_eq!(row_for(0x1A07).unwrap().level_at, KEYBOARD_LEVEL_AT);
        for pid in [0x193E, 0x193C, 0x1B04] {
            assert_eq!(row_for(pid).unwrap().level_at, FALCHION_LEVEL_AT, "{pid:04X}");
        }
        // The 0xFFFF wildcard rows and the shared 0x1AD0 receiver stay unclaimed.
        assert!(row_for(0xFFFF).is_none());
        assert!(row_for(0x1AD0).is_none());
        assert!(row_for(0x1ACE).is_none());
    }

    #[test]
    fn the_collection_guard_is_ff00_0001_65_65_and_a_compatible_product_name() {
        let row = claymore();
        // The real enumeration from issue #1175: MI_01, FF00:0001, 65/65.
        assert!(collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II"));
        assert!(collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, ""));
        // Other collections of the same keyboard (MI_00 keyboard, MI_02,
        // 0xFFC0 21-byte, a 64-byte vendor channel) must not be queried.
        assert!(!collection_matches(row, 0x0B05, 0x196B, 0x0001, 0x0006, 8, 1, "ROG CLAYMORE II"));
        assert!(!collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0001, 64, 64, "ROG CLAYMORE II"));
        assert!(!collection_matches(row, 0x0B05, 0x196B, 0xFFC0, 0x0001, 21, 0, "ROG CLAYMORE II"));
        // Wrong vendor / PID / usage / page.
        assert!(!collection_matches(row, 0x0B05, 0x1ACE, 0xFF00, 0x0001, 65, 65, "ROG OMNI RECEIVER"));
        assert!(!collection_matches(row, 0x0B05, 0x1A85, 0xFF00, 0x0001, 65, 65, "ROG AZOTH"));
        assert!(!collection_matches(row, 0x1B1C, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II"));
        assert!(!collection_matches(row, 0x0B05, 0x196B, 0xFF01, 0x0001, 65, 65, "ROG CLAYMORE II"));
        assert!(!collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0002, 65, 65, "ROG CLAYMORE II"));
        // Product-name guard: conflicting non-empty names are refused.
        assert!(collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ASUS ROG CLAYMORE II Gaming Keyboard"));
        assert!(collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "USB Receiver"));
        assert!(!collection_matches(row, 0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "Logitech G502"));
    }

    #[test]
    fn this_driver_does_not_claim_the_omni_receiver_or_its_wired_keyboards() {
        let row = claymore();
        for (pid, product) in [
            (0x1ACE, "ROG OMNI RECEIVER"),
            (0x1C24, "ROG Azoth X"),
            (0x1A70, "ASUS ROG GLADIUS III AimPoint"),
        ] {
            assert!(!row_matches(row, 0x0B05, pid, 0xFF00, 0x0001, product));
        }
        // And the other direction: asus_omni's matcher must not grab the
        // Claymore II, which would send its numbered report id and misread it.
        use crate::protocols::asus_omni;
        assert!(!asus_omni::matches(0x0B05, 0x196B, "ROG CLAYMORE II", 0xFF00));
        assert!(asus_omni::matches(0x0B05, 0x1ACE, "ROG OMNI RECEIVER", 0xFF00));
    }

    #[test]
    fn the_single_query_is_00_12_01_zero_padded_to_65_bytes() {
        let frame = query();
        assert_eq!(frame.len(), 65);
        assert_eq!(&frame[..3], &[0x00, 0x12, 0x01]);
        assert!(frame[3..].iter().all(|byte| *byte == 0));
        // The query is the only command this module can build.
        assert_eq!(frame[0], 0x00, "unnumbered report id");
    }

    #[test]
    fn issue_1175_reply_decodes_to_45_percent_not_charging() {
        let frame = issue_frame();
        assert_eq!(frame.len(), 65);
        let reading = parse(claymore(), &frame).expect("valid Claymore II reply");
        assert_eq!(reading.battery, 45);
        assert_eq!(reading.charging, Some(false));
        assert_eq!(reading.on_power, false);
        assert!(reading.note.contains("ROG Claymore II"));
        assert!(reading.note.is_ascii());

        // The same answer as hidapi returns it on Windows: report id 0 removed.
        let stripped = &frame[1..];
        assert_eq!(stripped.len(), 64);
        assert_eq!(&stripped[..2], &[0x12, 0x01]);
        let without_id = parse(claymore(), stripped).expect("64-byte reply without report id");
        assert_eq!(without_id.battery, 45);
        assert_eq!(without_id.charging, Some(false));
    }

    #[test]
    fn charging_byte_9_is_true_only_for_1_and_unknown_otherwise() {
        let row = claymore();
        for (byte, expected) in [(0x00u8, Some(false)), (0x01, Some(true)), (0x02, None), (0xFF, None)] {
            let mut frame = issue_frame();
            frame[9] = byte; // body[8]
            let reading = parse(row, &frame).expect("still a valid percentage");
            assert_eq!(reading.charging, expected, "charge byte 0x{byte:02X}");
        }
    }

    #[test]
    fn zero_ff_and_ff_aa_are_no_reading_never_zero_percent() {
        let row = claymore();
        for level in [0x00u8, 0xFF] {
            let mut frame = issue_frame();
            frame[6] = level; // body[5]
            assert!(
                matches!(parse(row, &frame), Err(Error::NoReading(_))),
                "level 0x{level:02X} must not become 0%"
            );
        }
        // FF AA error frame with the report id prefix and without it.
        let mut prefixed = vec![0u8; 65];
        prefixed[0] = 0x00;
        prefixed[1] = 0xFF;
        prefixed[2] = 0xAA;
        assert!(matches!(parse(row, &prefixed), Err(Error::NoReading(_))));
        let mut unprefixed = vec![0u8; 64];
        unprefixed[0] = 0xFF;
        unprefixed[1] = 0xAA;
        assert!(matches!(parse(row, &unprefixed), Err(Error::NoReading(_))));
    }

    #[test]
    fn wrong_signature_out_of_range_and_short_reports_are_refused() {
        let row = claymore();
        let mut wrong_opcode = issue_frame();
        wrong_opcode[2] = 0x07; // mouse battery command, not this keyboard's
        assert!(matches!(parse(row, &wrong_opcode), Err(Error::Unexpected { .. })));

        let mut too_high = issue_frame();
        too_high[6] = 101;
        assert_eq!(parse(row, &too_high), Err(Error::OutOfRange(101)));

        let frame = issue_frame();
        for len in 0..9 {
            let short_with_id = parse(row, &frame[..1 + len]);
            assert!(matches!(short_with_id, Err(Error::ShortReport { .. })), "body len {len}");
            let short_without_id = parse(row, &frame[1..1 + len]);
            assert!(matches!(short_without_id, Err(Error::ShortReport { .. })), "stripped body len {len}");
        }
        // Full 64-byte body is accepted, a bare 9-byte body is the minimum.
        assert!(parse(row, &frame[1..1 + 9]).is_ok());
    }

    #[test]
    fn the_falchion_offset_is_supported_by_the_same_parser_without_changing_the_keyboard_row() {
        let mut row = *claymore();
        row.level_at = FALCHION_LEVEL_AT;
        let mut frame = vec![0u8; 65];
        frame[0] = 0x00;
        frame[1] = 0x12;
        frame[2] = 0x01;
        frame[6] = 7; // 0..10 gauge at [5], not the percentage
        frame[9] = 0;
        frame[11] = 73; // body[10] = actual percentage
        let reading = parse(&row, &frame).expect("Falchion layout");
        assert_eq!(reading.battery, 73);
        assert_eq!(reading.charging, Some(false));
        assert_eq!(claymore().level_at, 5, "the Claymore row still reads [5]");
    }
}
