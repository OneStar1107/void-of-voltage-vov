//! Read-only battery layouts for Lenovo Legion mice and the wireless VoIP headset.
//!
//! Covered facts from local protocol reference material:
//! - VoIP headset: 61-byte feature request `24 01`; reply id `27`, subcommand
//!   `01`; reply byte 2 nonzero means offline, byte 7 is the level. No charging
//!   bit is proven.
//! - M6X S / SE / L: 32- or 33-byte output request with `10` at byte 0 or 1.
//!   A reply may carry one leading zero. The `10` payload layout requires a
//!   zero byte at offset 1, charge at 12, level at 13 and online at 14 (0/1).
//!   The `C0` payload layout has online at 1, level at 2 and charge at 3.
//!   Charge values are 0 discharging, 1 charging, 2 full; online zero means
//!   asleep. Charge above 2, level above 100 and an all-zero 0/0 pair are
//!   rejected.
//! - M6X Pro feature collection: 33-byte feature request `0C 01 20`; reply id
//!   `0C`, at least 22 bytes, byte 21 zero means asleep, level at 18 and state
//!   at 19. State 2 reports full and yields 100%.
//! - M6X Pro 8K: 64-byte output request `04 20 00 1A 06` (byte 1 is the sum of
//!   the non-zero marker bytes); reply id `04`, at least 14 bytes, byte 3 must
//!   be `1A`, byte 7 must be below `FE`, level at 8 and state at 9. State 2
//!   yields 100%; level 0 with state 0 is rejected as an empty reading.
//!
//! States 1 and 2 map to `Some(true)` in `Reading::charging`, state 0 maps to
//! `Some(false)`, and the note preserves whether the device said charging or
//! full. Other Lenovo models and write operations are intentionally not
//! implemented because the local reference does not establish them.

use super::{Error, Reading};

/// Protocol id used for scanner diagnostics.
pub const ID: &str = "lenovo-legion";
pub const VOIP_REQUEST_ID: u8 = 0x24;
pub const VOIP_REPLY_ID: u8 = 0x27;
pub const VOIP_FEATURE_LEN: usize = 61;
pub const M6X_PRO_REPLY_ID: u8 = 0x0C;
pub const M6X_PRO_FEATURE_LEN: usize = 33;
pub const M6X_PRO_8K_REPLY_ID: u8 = 0x04;
pub const M6X_PRO_8K_REPORT_LEN: usize = 64;

/// One of the four implemented read-only variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Voip,
    M6x,
    M6xPro,
    M6xPro8k,
}

/// One matching HID collection from the local device table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub kind: &'static str,
    pub name: &'static str,
    pub variant: Variant,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x17EF, pid: 0xA07D, page: 0x0000, usage: 0x0000, kind: "headset", name: "Lenovo Wireless VoIP Headset", variant: Variant::Voip },
    Row { vid: 0x17EF, pid: 0x61DE, page: 0x0001, usage: 0x0000, kind: "mouse", name: "Legion M6X S", variant: Variant::M6x },
    Row { vid: 0x17EF, pid: 0x61DD, page: 0x0001, usage: 0x0000, kind: "mouse", name: "Legion M6X S (Wired)", variant: Variant::M6x },
    Row { vid: 0x17EF, pid: 0x61DB, page: 0x0001, usage: 0x0000, kind: "mouse", name: "Legion M6X SE", variant: Variant::M6x },
    Row { vid: 0x17EF, pid: 0x61DA, page: 0x0001, usage: 0x0000, kind: "mouse", name: "Legion M6X SE (Wired)", variant: Variant::M6x },
    Row { vid: 0x17EF, pid: 0x62DE, page: 0x0001, usage: 0x0000, kind: "mouse", name: "Legion M6X L", variant: Variant::M6x },
    Row { vid: 0x17EF, pid: 0x62DD, page: 0x0001, usage: 0x0000, kind: "mouse", name: "Legion M6X L (Wired)", variant: Variant::M6x },
    Row { vid: 0x17EF, pid: 0x61B7, page: 0xFF00, usage: 0x0001, kind: "mouse", name: "Legion M6X Pro", variant: Variant::M6xPro },
    Row { vid: 0x17EF, pid: 0x61B8, page: 0xFF00, usage: 0x0001, kind: "mouse", name: "Legion M6X Pro", variant: Variant::M6xPro },
    Row { vid: 0x17EF, pid: 0x61E0, page: 0xFF1C, usage: 0x0092, kind: "mouse", name: "Legion M6X Pro 8K", variant: Variant::M6xPro8k },
];

/// Exact VID/PID/usage-page/usage match for a table row.
///
/// Callers still enforce the collection length/name rules from the protocol
/// reference: M6X needs 32/33-byte input and output collections; M6X Pro needs
/// a 33-byte feature collection (PID 61B7 is feature-only and requires the
/// `Legion M6X Pro 2.4G` product name); M6X Pro 8K needs 64-byte input and
/// output collections.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16) -> bool {
    row.vid == vid && row.pid == pid && row.page == page && row.usage == usage
}

/// Find the first table row that matches all four collection identifiers.
pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row_matches(row, vid, pid, page, usage))
}

/// Result of a VoIP headset reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoipReply {
    Offline,
    Battery(Reading),
}

/// Result of an M6X, M6X Pro feature or M6X Pro 8K reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum M6xReply {
    Asleep,
    Battery(Reading),
}

/// Build the 61-byte feature request for the wireless VoIP headset.
pub fn build_voip_request() -> [u8; VOIP_FEATURE_LEN] {
    let mut frame = [0u8; VOIP_FEATURE_LEN];
    frame[0] = VOIP_REQUEST_ID;
    frame[1] = 0x01;
    frame
}

/// Build the 32- or 33-byte output request for an M6X mouse.
pub fn build_m6x_request(report_len: usize) -> Result<Vec<u8>, Error> {
    if report_len != 32 && report_len != 33 {
        return Err(Error::unexpected(format!(
            "Lenovo M6X output report length {report_len} is neither 32 nor 33"
        )));
    }
    let mut frame = vec![0u8; report_len];
    frame[report_len - 32] = 0x10;
    Ok(frame)
}

/// Build the 33-byte feature request for the M6X Pro.
pub fn build_m6x_pro_feature_request() -> [u8; M6X_PRO_FEATURE_LEN] {
    let mut frame = [0u8; M6X_PRO_FEATURE_LEN];
    frame[0] = M6X_PRO_REPLY_ID;
    frame[1] = 0x01;
    frame[2] = 0x20;
    frame
}

/// Build the 64-byte output request for the M6X Pro 8K.
pub fn build_m6x_pro_8k_request() -> [u8; M6X_PRO_8K_REPORT_LEN] {
    let mut frame = [0u8; M6X_PRO_8K_REPORT_LEN];
    frame[0] = M6X_PRO_8K_REPLY_ID;
    frame[1] = 0x20;
    frame[3] = 0x1A;
    frame[4] = 0x06;
    frame
}

/// Parse an `0x27 0x01` VoIP reply.
pub fn parse_voip(reply: &[u8]) -> Result<VoipReply, Error> {
    if reply.len() < 8 {
        return Err(Error::short(reply.len(), 8));
    }
    if reply[0] != VOIP_REPLY_ID || reply[1] != 0x01 {
        return Err(Error::unexpected(format!(
            "Lenovo VoIP reply header {:02X} {:02X} != 27 01",
            reply[0], reply[1]
        )));
    }
    if reply[2] != 0 {
        return Ok(VoipReply::Offline);
    }
    let level = reply[7];
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(VoipReply::Battery(Reading::without_charge(
        level,
        format!("Lenovo VoIP reply: level {}% at byte 7, state byte 2 is 0", level),
    )))
}

/// Parse an M6X reply in either the `10` or `C0` payload layout.
pub fn parse_m6x(reply: &[u8]) -> Result<M6xReply, Error> {
    if reply.len() < 6 {
        return Err(Error::short(reply.len(), 6));
    }
    let shifted = reply[0] == 0x00
        && ((reply[1] == 0x10 && reply.len() >= 33) || (reply[1] == 0xC0 && reply.len() >= 7));
    let body = if shifted { &reply[1..] } else { reply };
    match body[0] {
        0x10 => {
            if body.len() < 32 {
                return Err(Error::short(reply.len(), if shifted { 33 } else { 32 }));
            }
            if body[1] != 0x00 {
                return Err(Error::unexpected(format!(
                    "Lenovo M6X 10 layout byte 1 is 0x{:02X}, expected 00",
                    body[1]
                )));
            }
            if body[14] > 1 {
                return Err(Error::unexpected(format!(
                    "Lenovo M6X 10 layout online byte 0x{:02X} is not 0 or 1",
                    body[14]
                )));
            }
            apply_m6x_status(body[14], body[13], body[12])
        }
        0xC0 => {
            if body.len() < 6 {
                return Err(Error::short(reply.len(), if shifted { 7 } else { 6 }));
            }
            apply_m6x_status(body[1], body[2], body[3])
        }
        other => Err(Error::unexpected(format!(
            "Lenovo M6X reply marker 0x{other:02X} is not 10 or C0"
        ))),
    }
}

fn apply_m6x_status(online: u8, level: u8, charge: u8) -> Result<M6xReply, Error> {
    if online == 0 {
        return Ok(M6xReply::Asleep);
    }
    if charge > 2 {
        return Err(Error::unexpected(format!(
            "Lenovo M6X charge state {charge} is not 0, 1 or 2"
        )));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if level == 0 && charge == 0 {
        return Err(Error::no_reading(
            "Lenovo M6X online reply has zero level and zero charge state".to_string(),
        ));
    }
    Ok(M6xReply::Battery(Reading::new(
        level,
        Some(charge != 0),
        format!(
            "Lenovo M6X: level {}% at byte layout offset, state {} ({})",
            level,
            charge,
            charge_label(charge)
        ),
    )))
}

fn charge_label(state: u8) -> &'static str {
    match state {
        1 => "charging",
        2 => "full",
        _ => "discharging",
    }
}

fn pro_reading(level: u8, state: u8, label: &str) -> Result<Reading, Error> {
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if state > 2 {
        return Err(Error::unexpected(format!(
            "{label} charge state {state} is not 0, 1 or 2"
        )));
    }
    let shown = if state == 2 { 100 } else { level };
    Ok(Reading::new(
        shown,
        Some(state != 0),
        format!(
            "{label}: level {}% (reported {}), state {} ({})",
            shown,
            level,
            state,
            charge_label(state)
        ),
    ))
}

/// Parse the M6X Pro feature reply (`0C`, minimum 22 bytes).
pub fn parse_m6x_pro_feature(reply: &[u8]) -> Result<M6xReply, Error> {
    if reply.len() < 22 {
        return Err(Error::short(reply.len(), 22));
    }
    if reply[0] != M6X_PRO_REPLY_ID {
        return Err(Error::unexpected(format!(
            "Lenovo M6X Pro feature report id 0x{:02X} != 0C",
            reply[0]
        )));
    }
    if reply[21] == 0 {
        return Ok(M6xReply::Asleep);
    }
    Ok(M6xReply::Battery(pro_reading(
        reply[18],
        reply[19],
        "Lenovo M6X Pro feature",
    )?))
}

/// Parse the M6X Pro 8K output reply (`04`, minimum 14 bytes).
pub fn parse_m6x_pro_8k(reply: &[u8]) -> Result<M6xReply, Error> {
    if reply.len() < 14 {
        return Err(Error::short(reply.len(), 14));
    }
    if reply[0] != M6X_PRO_8K_REPLY_ID {
        return Err(Error::unexpected(format!(
            "Lenovo M6X Pro 8K report id 0x{:02X} != 04",
            reply[0]
        )));
    }
    if reply[3] != 0x1A {
        return Err(Error::unexpected(format!(
            "Lenovo M6X Pro 8K marker byte 3 is 0x{:02X}, expected 1A",
            reply[3]
        )));
    }
    if reply[7] >= 0xFE {
        return Err(Error::no_reading(format!(
            "Lenovo M6X Pro 8K link byte 0x{:02X} is not usable",
            reply[7]
        )));
    }
    let level = reply[8];
    let state = reply[9];
    if level == 0 && state == 0 {
        return Err(Error::no_reading(
            "Lenovo M6X Pro 8K reply has zero level and zero charge state".to_string(),
        ));
    }
    Ok(M6xReply::Battery(pro_reading(
        level,
        state,
        "Lenovo M6X Pro 8K",
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m6x_direct(charge: u8, level: u8, online: u8) -> Vec<u8> {
        let mut reply = vec![0u8; 32];
        reply[0] = 0x10;
        reply[12] = charge;
        reply[13] = level;
        reply[14] = online;
        reply
    }

    fn m6x_legacy(online: u8, level: u8, charge: u8) -> Vec<u8> {
        let mut reply = vec![0u8; 6];
        reply[0] = 0xC0;
        reply[1] = online;
        reply[2] = level;
        reply[3] = charge;
        reply
    }

    fn pro_feature(awake: u8, level: u8, state: u8) -> Vec<u8> {
        let mut reply = vec![0u8; 22];
        reply[0] = M6X_PRO_REPLY_ID;
        reply[18] = level;
        reply[19] = state;
        reply[21] = awake;
        reply
    }

    fn pro_8k(link: u8, level: u8, state: u8) -> Vec<u8> {
        let mut reply = vec![0u8; 14];
        reply[0] = M6X_PRO_8K_REPLY_ID;
        reply[3] = 0x1A;
        reply[7] = link;
        reply[8] = level;
        reply[9] = state;
        reply
    }

    #[test]
    fn builders_match_the_documented_zero_padded_requests() {
        let voip = build_voip_request();
        assert_eq!(voip.len(), 61);
        assert_eq!(&voip[..2], &[0x24, 0x01]);
        assert!(voip[2..].iter().all(|byte| *byte == 0));

        let m6x32 = build_m6x_request(32).unwrap();
        assert_eq!(m6x32.len(), 32);
        assert_eq!(m6x32[0], 0x10);
        assert!(m6x32[1..].iter().all(|byte| *byte == 0));
        let m6x33 = build_m6x_request(33).unwrap();
        assert_eq!(m6x33.len(), 33);
        assert_eq!(m6x33[1], 0x10);
        assert!(m6x33[0] == 0 && m6x33[2..].iter().all(|byte| *byte == 0));
        assert!(matches!(build_m6x_request(31), Err(Error::Unexpected { .. })));
        assert!(matches!(build_m6x_request(34), Err(Error::Unexpected { .. })));

        let pro = build_m6x_pro_feature_request();
        assert_eq!(pro.len(), 33);
        assert_eq!(&pro[..3], &[0x0C, 0x01, 0x20]);
        assert!(pro[3..].iter().all(|byte| *byte == 0));

        let eight = build_m6x_pro_8k_request();
        assert_eq!(eight.len(), 64);
        assert_eq!(&eight[..5], &[0x04, 0x20, 0x00, 0x1A, 0x06]);
        assert!(eight[5..].iter().all(|byte| *byte == 0));
        assert_eq!(eight[1], eight[3].wrapping_add(eight[4]));
    }

    #[test]
    fn voip_reply_decodes_level_offline_and_bounds() {
        let mut reply = vec![0u8; 8];
        reply[0] = 0x27;
        reply[1] = 0x01;
        reply[7] = 63;
        match parse_voip(&reply).unwrap() {
            VoipReply::Battery(reading) => {
                assert_eq!(reading.battery, 63);
                assert_eq!(reading.charging, None);
                assert!(!reading.on_power);
            }
            other => panic!("expected battery reply, got {other:?}"),
        }

        reply[7] = 0;
        assert!(matches!(parse_voip(&reply), Ok(VoipReply::Battery(r)) if r.battery == 0));
        reply[7] = 100;
        assert!(matches!(parse_voip(&reply), Ok(VoipReply::Battery(r)) if r.battery == 100));
        for level in [101u8, 255] {
            reply[7] = level;
            assert_eq!(parse_voip(&reply), Err(Error::OutOfRange(level as i64)));
        }

        // Offline state wins even when the level byte is otherwise invalid.
        reply[2] = 1;
        reply[7] = 255;
        assert_eq!(parse_voip(&reply), Ok(VoipReply::Offline));
    }

    #[test]
    fn voip_reply_rejects_wrong_header_and_short_frames() {
        let mut reply = vec![0u8; 8];
        reply[0] = 0x27;
        reply[1] = 0x01;
        reply[0] = 0x26;
        assert!(matches!(parse_voip(&reply), Err(Error::Unexpected { .. })));
        reply[0] = 0x27;
        reply[1] = 0x02;
        assert!(matches!(parse_voip(&reply), Err(Error::Unexpected { .. })));
        assert_eq!(
            parse_voip(&[0x27, 0x01, 0, 0, 0, 0, 0]),
            Err(Error::ShortReport { got: 7, need: 8 })
        );
    }

    #[test]
    fn m6x_decodes_both_layouts_with_optional_leading_zero() {
        let direct = m6x_direct(1, 77, 1);
        match parse_m6x(&direct).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 77);
                assert_eq!(reading.charging, Some(true));
                assert!(reading.note.contains("charging"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }

        let mut shifted = vec![0u8];
        shifted.extend_from_slice(&m6x_direct(2, 44, 1));
        match parse_m6x(&shifted).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 44);
                assert_eq!(reading.charging, Some(true));
                assert!(reading.note.contains("full"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }

        let legacy = m6x_legacy(1, 55, 0);
        match parse_m6x(&legacy).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 55);
                assert_eq!(reading.charging, Some(false));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
        let mut legacy_shifted = vec![0u8];
        legacy_shifted.extend_from_slice(&m6x_legacy(1, 66, 2));
        match parse_m6x(&legacy_shifted).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 66);
                assert_eq!(reading.charging, Some(true));
                assert!(reading.note.contains("full"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
    }

    #[test]
    fn m6x_online_zero_is_asleep_and_bad_status_values_fail() {
        assert_eq!(parse_m6x(&m6x_direct(1, 50, 0)), Ok(M6xReply::Asleep));
        assert_eq!(parse_m6x(&m6x_legacy(0, 50, 0)), Ok(M6xReply::Asleep));
        assert!(matches!(
            parse_m6x(&m6x_direct(1, 50, 2)),
            Err(Error::Unexpected { .. })
        ));
        // The C0 online byte is only tested for zero in the reference.
        assert!(matches!(
            parse_m6x(&m6x_legacy(2, 50, 0)),
            Ok(M6xReply::Battery(reading)) if reading.battery == 50
        ));
        assert!(matches!(
            parse_m6x(&m6x_direct(3, 50, 1)),
            Err(Error::Unexpected { .. })
        ));
        assert_eq!(
            parse_m6x(&m6x_legacy(1, 101, 0)),
            Err(Error::OutOfRange(101))
        );
        assert!(matches!(
            parse_m6x(&m6x_legacy(1, 0, 0)),
            Err(Error::NoReading(_))
        ));
        assert!(matches!(
            parse_m6x(&m6x_legacy(1, 0, 1)),
            Ok(M6xReply::Battery(reading)) if reading.battery == 0
        ));
        let mut bad_zero = m6x_direct(1, 50, 1);
        bad_zero[1] = 0x01;
        assert!(matches!(parse_m6x(&bad_zero), Err(Error::Unexpected { .. })));
        let mut bad_marker = m6x_legacy(1, 50, 0);
        bad_marker[0] = 0x11;
        assert!(matches!(parse_m6x(&bad_marker), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_m6x(&[0u8; 5]), Err(Error::ShortReport { .. })));
    }

    #[test]
    fn m6x_pro_feature_decodes_states_asleep_and_boundaries() {
        match parse_m6x_pro_feature(&pro_feature(1, 60, 1)).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 60);
                assert_eq!(reading.charging, Some(true));
                assert!(reading.note.contains("charging"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
        match parse_m6x_pro_feature(&pro_feature(1, 34, 2)).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 100);
                assert_eq!(reading.charging, Some(true));
                assert!(reading.note.contains("full"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
        match parse_m6x_pro_feature(&pro_feature(1, 45, 0)).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 45);
                assert_eq!(reading.charging, Some(false));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
        // Sleep wins before the payload's level/state range checks.
        assert_eq!(parse_m6x_pro_feature(&pro_feature(0, 255, 7)), Ok(M6xReply::Asleep));
        for pct in [101u8, 255] {
            assert_eq!(
                parse_m6x_pro_feature(&pro_feature(1, pct, 0)),
                Err(Error::OutOfRange(pct as i64))
            );
        }
        assert!(matches!(
            parse_m6x_pro_feature(&pro_feature(1, 50, 3)),
            Err(Error::Unexpected { .. })
        ));
        let mut wrong_id = pro_feature(1, 50, 0);
        wrong_id[0] = 0x0D;
        assert!(matches!(
            parse_m6x_pro_feature(&wrong_id),
            Err(Error::Unexpected { .. })
        ));
        assert_eq!(
            parse_m6x_pro_feature(&[0u8; 21]),
            Err(Error::ShortReport { got: 21, need: 22 })
        );
    }

    #[test]
    fn m6x_pro_8k_decodes_state_and_checks_identity_gate() {
        match parse_m6x_pro_8k(&pro_8k(0, 73, 0)).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 73);
                assert_eq!(reading.charging, Some(false));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
        match parse_m6x_pro_8k(&pro_8k(0xFD, 10, 2)).unwrap() {
            M6xReply::Battery(reading) => {
                assert_eq!(reading.battery, 100);
                assert_eq!(reading.charging, Some(true));
                assert!(reading.note.contains("full"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
        for link in [0xFEu8, 0xFF] {
            assert!(matches!(
                parse_m6x_pro_8k(&pro_8k(link, 50, 0)),
                Err(Error::NoReading(_))
            ));
        }
        let mut wrong_id = pro_8k(0, 50, 0);
        wrong_id[0] = 0x05;
        assert!(matches!(
            parse_m6x_pro_8k(&wrong_id),
            Err(Error::Unexpected { .. })
        ));
        let mut wrong_marker = pro_8k(0, 50, 0);
        wrong_marker[3] = 0x1B;
        assert!(matches!(
            parse_m6x_pro_8k(&wrong_marker),
            Err(Error::Unexpected { .. })
        ));
        assert_eq!(
            parse_m6x_pro_8k(&[0u8; 13]),
            Err(Error::ShortReport { got: 13, need: 14 })
        );
    }

    #[test]
    fn m6x_pro_8k_rejects_empty_pairs_and_out_of_range_values() {
        assert!(matches!(
            parse_m6x_pro_8k(&pro_8k(0, 0, 0)),
            Err(Error::NoReading(_))
        ));
        // State 1 with level 0 is distinct from the all-zero empty pair.
        assert!(matches!(
            parse_m6x_pro_8k(&pro_8k(0, 0, 1)),
            Ok(M6xReply::Battery(reading)) if reading.battery == 0 && reading.charging == Some(true)
        ));
        for pct in [101u8, 255] {
            assert_eq!(
                parse_m6x_pro_8k(&pro_8k(0, pct, 0)),
                Err(Error::OutOfRange(pct as i64))
            );
        }
        assert!(matches!(
            parse_m6x_pro_8k(&pro_8k(0, 50, 3)),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn rows_cover_ten_verified_collections_and_match_exactly() {
        assert_eq!(ROWS.len(), 10);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::Voip).count(), 1);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::M6x).count(), 6);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::M6xPro).count(), 2);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::M6xPro8k).count(), 1);
        assert!(ROWS.iter().all(|row| row.vid == 0x17EF));
        assert_eq!(
            row_for(0x17EF, 0xA07D, 0x0000, 0x0000).unwrap().variant,
            Variant::Voip
        );
        assert_eq!(
            row_for(0x17EF, 0x61DE, 0x0001, 0x0000).unwrap().variant,
            Variant::M6x
        );
        assert_eq!(
            row_for(0x17EF, 0x61B7, 0xFF00, 0x0001).unwrap().variant,
            Variant::M6xPro
        );
        assert_eq!(
            row_for(0x17EF, 0x61E0, 0xFF1C, 0x0092).unwrap().variant,
            Variant::M6xPro8k
        );
        assert!(!row_matches(&ROWS[0], 0x17EF, 0xA07D, 0x0001, 0x0000));
        assert!(!row_matches(&ROWS[7], 0x17EF, 0x61B7, 0xFF00, 0x0002));
        assert!(row_for(0x17EF, 0x61E0, 0xFF00, 0x0092).is_none());
    }
}
