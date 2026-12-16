//! Jabra GNP battery and identity queries over a 64-byte output report.
//!
//! Protocol facts are taken from local protocol reference material:
//! - Query envelope: `05 04 00 <seq> 46 <class> <op>`, zero padded to 64 bytes.
//! - Reply envelope: `05 00 04 <seq> <flags/length> <class> <op> <payload...>`,
//!   where the upper two bits of byte 4 are set and the low six bits hold the
//!   frame length excluding the leading report id.
//! - A reply with byte 5 equal to `FE` is a negative acknowledgement.
//! - Battery query class/op `12/02`: payload byte 0 bit 0 is the charging bit,
//!   payload byte 1 is the percentage (0..=100).
//! - Name query class/op `02/00`: payload byte 0 is a UTF-8 byte length and
//!   the name follows; trailing spaces and tabs are ignored.
//!
//! Only these two read-only operations are admitted here. No other GNP
//! command is constructed or decoded.

use super::{Error, Reading};

/// Protocol id used for scanner diagnostics.
pub const ID: &str = "jabra-gnp";
/// Output report length required by the reference flow.
pub const REPORT_LEN: usize = 64;
/// Report id byte on both queries and replies.
pub const REPORT_ID: u8 = 0x05;
/// Query flag byte: query bit plus the six-byte envelope length.
pub const QUERY_FLAG: u8 = 0x46;
pub const CLASS_BATTERY: u8 = 0x12;
pub const OP_BATTERY: u8 = 0x02;
pub const CLASS_NAME: u8 = 0x02;
pub const OP_NAME: u8 = 0x00;
/// Reply marker for a negative acknowledgement.
pub const NAK_BYTE: u8 = 0xFE;
/// Shortest reply carrying an envelope or a NAK.
pub const MIN_ENVELOPE_LEN: usize = 6;
/// Shortest non-NAK reply carrying the class/op header.
pub const MIN_DATA_LEN: usize = 7;

/// One matching collection for the verified Jabra dongles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub kind: &'static str,
    pub name: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x0B0E, pid: 0x24C7, page: 0xFF00, usage: 0x0001, kind: "headset", name: "Jabra Link 380" },
    Row { vid: 0x0B0E, pid: 0x24C8, page: 0xFF00, usage: 0x0001, kind: "headset", name: "Jabra Link 380" },
    Row { vid: 0x0B0E, pid: 0x24C9, page: 0xFF00, usage: 0x0001, kind: "headset", name: "Jabra Link 380" },
    Row { vid: 0x0B0E, pid: 0x24CA, page: 0xFF00, usage: 0x0001, kind: "headset", name: "Jabra Link 380" },
    Row { vid: 0x0B0E, pid: 0x24E9, page: 0xFF00, usage: 0x0001, kind: "headset", name: "Jabra Link 380" },
    Row { vid: 0x0B0E, pid: 0x2E57, page: 0xFF00, usage: 0x0001, kind: "headset", name: "Jabra Link 390" },
];

/// Exact VID/PID/usage-page/usage match for a table row.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16) -> bool {
    row.vid == vid && row.pid == pid && row.page == page && row.usage == usage
}

/// Find the first table row that matches all four collection identifiers.
pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row_matches(row, vid, pid, page, usage))
}

/// Build the general 64-byte query envelope for an admitted class/op pair.
pub fn build_query(seq: u8, class: u8, op: u8) -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = 0x04;
    frame[2] = 0x00;
    frame[3] = seq;
    frame[4] = QUERY_FLAG;
    frame[5] = class;
    frame[6] = op;
    frame
}

/// Build the battery status query (class 0x12, op 0x02).
pub fn battery_query(seq: u8) -> [u8; REPORT_LEN] {
    build_query(seq, CLASS_BATTERY, OP_BATTERY)
}

/// Build the optional device-name query (class 0x02, op 0x00).
pub fn name_query(seq: u8) -> [u8; REPORT_LEN] {
    build_query(seq, CLASS_NAME, OP_NAME)
}

/// A valid reply for one of the two supported queries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Battery(Reading),
    Name(String),
    Nak,
}

/// Parse a reply for the query identified by `seq`, `class` and `op`.
///
/// The envelope, sequence, class/op, blocking flag and declared frame length
/// must all agree before a payload is interpreted. Malformed replies are
/// errors rather than partial readings.
pub fn parse_reply(seq: u8, class: u8, op: u8, reply: &[u8]) -> Result<Reply, Error> {
    if reply.len() < MIN_ENVELOPE_LEN {
        return Err(Error::short(reply.len(), MIN_ENVELOPE_LEN));
    }
    if reply[0] != REPORT_ID || reply[1] != 0x00 || reply[2] != 0x04 || reply[3] != seq {
        return Err(Error::unexpected(format!(
            "Jabra GNP reply header/sequence mismatch: {:02X} {:02X} {:02X} seq {:02X}, expected seq {:02X}",
            reply[0], reply[1], reply[2], reply[3], seq
        )));
    }
    if reply[4] & 0xC0 != 0xC0 {
        return Err(Error::unexpected(format!(
            "Jabra GNP reply flags 0x{:02X} do not carry the required high bits",
            reply[4]
        )));
    }
    if reply[5] == NAK_BYTE {
        return Ok(Reply::Nak);
    }
    if reply.len() < MIN_DATA_LEN {
        return Err(Error::short(reply.len(), MIN_DATA_LEN));
    }
    if reply[5] != class || reply[6] != op {
        return Err(Error::unexpected(format!(
            "Jabra GNP reply class/op {:02X}/{:02X} does not match requested {:02X}/{:02X}",
            reply[5], reply[6], class, op
        )));
    }
    let frame_len = (reply[4] & 0x3F) as usize;
    if frame_len < 6 {
        return Err(Error::unexpected(format!(
            "Jabra GNP declared frame length {frame_len} is shorter than the six-byte header"
        )));
    }
    let end = frame_len + 1;
    if reply.len() < end {
        return Err(Error::short(reply.len(), end));
    }
    let payload = &reply[7..end];
    match (class, op) {
        (CLASS_BATTERY, OP_BATTERY) => {
            if payload.len() < 2 {
                return Err(Error::unexpected(format!(
                    "Jabra GNP battery payload has {} bytes, need at least 2",
                    payload.len()
                )));
            }
            if payload[1] > 100 {
                return Err(Error::OutOfRange(payload[1] as i64));
            }
            let charging = payload[0] & 0x01 != 0;
            Ok(Reply::Battery(Reading::new(
                payload[1],
                Some(charging),
                format!(
                    "Jabra GNP battery: level {}% at payload byte 1, status 0x{:02X} (charging bit {})",
                    payload[1], payload[0], charging as u8
                ),
            )))
        }
        (CLASS_NAME, OP_NAME) => {
            if payload.is_empty() {
                return Err(Error::unexpected("Jabra GNP name payload is empty"));
            }
            let declared = payload[0] as usize;
            if declared == 0 || declared + 1 > payload.len() {
                return Err(Error::unexpected(format!(
                    "Jabra GNP name length {declared} does not fit a {}-byte payload",
                    payload.len()
                )));
            }
            let name = std::str::from_utf8(&payload[1..=declared])
                .map_err(|_| Error::unexpected("Jabra GNP name payload is not valid UTF-8"))?;
            let trimmed = name.trim_end_matches([' ', '\t']);
            if trimmed.is_empty() {
                return Err(Error::no_reading("Jabra GNP name is empty after trimming"));
            }
            Ok(Reply::Name(trimmed.to_string()))
        }
        _ => Err(Error::unexpected(format!(
            "Jabra GNP class/op {:02X}/{:02X} is not a supported read-only query",
            class, op
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply_frame(seq: u8, class: u8, op: u8, payload: &[u8]) -> Vec<u8> {
        let frame_len = 6 + payload.len();
        let mut frame = vec![0u8; 7 + payload.len()];
        frame[0] = REPORT_ID;
        frame[1] = 0x00;
        frame[2] = 0x04;
        frame[3] = seq;
        frame[4] = 0xC0 | frame_len as u8;
        frame[5] = class;
        frame[6] = op;
        frame[7..].copy_from_slice(payload);
        frame
    }

    #[test]
    fn queries_have_the_documented_envelope_and_zero_padding() {
        let battery = battery_query(0x20);
        assert_eq!(battery.len(), REPORT_LEN);
        assert_eq!(&battery[..7], &[0x05, 0x04, 0x00, 0x20, 0x46, 0x12, 0x02]);
        assert!(battery[7..].iter().all(|byte| *byte == 0));

        let name = name_query(0xAB);
        assert_eq!(&name[..7], &[0x05, 0x04, 0x00, 0xAB, 0x46, 0x02, 0x00]);
        assert!(name[7..].iter().all(|byte| *byte == 0));

        let custom = build_query(0xFF, 0x34, 0x56);
        assert_eq!(&custom[..7], &[0x05, 0x04, 0x00, 0xFF, 0x46, 0x34, 0x56]);
    }

    #[test]
    fn battery_reply_decodes_the_charging_bit_and_percentage() {
        let charging = parse_reply(
            7,
            CLASS_BATTERY,
            OP_BATTERY,
            &reply_frame(7, CLASS_BATTERY, OP_BATTERY, &[0x03, 77]),
        )
        .unwrap();
        match charging {
            Reply::Battery(reading) => {
                assert_eq!(reading.battery, 77);
                assert_eq!(reading.charging, Some(true));
                assert!(!reading.on_power);
                assert!(reading.note.contains("status 0x03"));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }

        // Other status bits are ignored; only bit 0 is the charging flag.
        let idle = parse_reply(
            7,
            CLASS_BATTERY,
            OP_BATTERY,
            &reply_frame(7, CLASS_BATTERY, OP_BATTERY, &[0x02, 42]),
        )
        .unwrap();
        match idle {
            Reply::Battery(reading) => {
                assert_eq!(reading.battery, 42);
                assert_eq!(reading.charging, Some(false));
            }
            other => panic!("expected battery reply, got {other:?}"),
        }
    }

    #[test]
    fn battery_levels_zero_and_hundred_pass_and_more_is_out_of_range() {
        for level in [0u8, 1, 99, 100] {
            let reply = parse_reply(
                1,
                CLASS_BATTERY,
                OP_BATTERY,
                &reply_frame(1, CLASS_BATTERY, OP_BATTERY, &[0x00, level]),
            )
            .unwrap();
            match reply {
                Reply::Battery(reading) => assert_eq!(reading.battery, level),
                other => panic!("expected battery reply, got {other:?}"),
            }
        }
        for level in [101u8, 255] {
            let reply = parse_reply(
                1,
                CLASS_BATTERY,
                OP_BATTERY,
                &reply_frame(1, CLASS_BATTERY, OP_BATTERY, &[0x01, level]),
            );
            assert_eq!(reply, Err(Error::OutOfRange(level as i64)));
        }
    }

    #[test]
    fn negative_acknowledgement_needs_no_payload_and_respects_the_envelope() {
        let nak = [0x05, 0x00, 0x04, 0x20, 0xC0, 0xFE];
        assert_eq!(
            parse_reply(0x20, CLASS_BATTERY, OP_BATTERY, &nak),
            Ok(Reply::Nak)
        );
        // A NAK for another sequence is not accepted as our answer.
        assert!(matches!(
            parse_reply(0x21, CLASS_BATTERY, OP_BATTERY, &nak),
            Err(Error::Unexpected { .. })
        ));
        // Required high flag bits are checked before the NAK byte.
        let bad_flags = [0x05, 0x00, 0x04, 0x20, 0x80, 0xFE];
        assert!(matches!(
            parse_reply(0x20, CLASS_BATTERY, OP_BATTERY, &bad_flags),
            Err(Error::Unexpected { .. })
        ));
        assert!(matches!(
            parse_reply(0x20, CLASS_BATTERY, OP_BATTERY, &[0x05, 0x00, 0x04, 0x20, 0xC0]),
            Err(Error::ShortReport { got: 5, need: 6 })
        ));
    }

    #[test]
    fn name_reply_is_utf8_and_trims_only_trailing_spaces_and_tabs() {
        let mut raw = b" Link 380 \t ".to_vec();
        let mut payload = vec![raw.len() as u8];
        payload.append(&mut raw);
        let reply = parse_reply(
            9,
            CLASS_NAME,
            OP_NAME,
            &reply_frame(9, CLASS_NAME, OP_NAME, &payload),
        )
        .unwrap();
        assert_eq!(reply, Reply::Name(" Link 380".to_string()));

        let text = "Jabra 耳机".as_bytes();
        let mut payload = vec![text.len() as u8];
        payload.extend_from_slice(text);
        payload.extend_from_slice(b" \t");
        let reply = parse_reply(
            9,
            CLASS_NAME,
            OP_NAME,
            &reply_frame(9, CLASS_NAME, OP_NAME, &payload),
        )
        .unwrap();
        assert_eq!(reply, Reply::Name("Jabra 耳机".to_string()));
    }

    #[test]
    fn malformed_name_payloads_are_rejected() {
        let empty_name = parse_reply(
            9,
            CLASS_NAME,
            OP_NAME,
            &reply_frame(9, CLASS_NAME, OP_NAME, &[0x00]),
        );
        assert!(matches!(empty_name, Err(Error::Unexpected { .. })));

        let overrun = parse_reply(
            9,
            CLASS_NAME,
            OP_NAME,
            &reply_frame(9, CLASS_NAME, OP_NAME, &[0x05, b'a', b'b']),
        );
        assert!(matches!(overrun, Err(Error::Unexpected { .. })));

        let invalid_utf8 = parse_reply(
            9,
            CLASS_NAME,
            OP_NAME,
            &reply_frame(9, CLASS_NAME, OP_NAME, &[0x02, 0xF0, 0x28]),
        );
        assert!(matches!(invalid_utf8, Err(Error::Unexpected { .. })));

        let blank = parse_reply(
            9,
            CLASS_NAME,
            OP_NAME,
            &reply_frame(9, CLASS_NAME, OP_NAME, &[0x03, b' ', b'\t', b' ']),
        );
        assert!(matches!(blank, Err(Error::NoReading(_))));
    }

    #[test]
    fn mismatched_or_truncated_replies_are_rejected() {
        let valid = reply_frame(3, CLASS_BATTERY, OP_BATTERY, &[0x01, 50]);
        let mut wrong_report = valid.clone();
        wrong_report[0] = 0x06;
        assert!(matches!(
            parse_reply(3, CLASS_BATTERY, OP_BATTERY, &wrong_report),
            Err(Error::Unexpected { .. })
        ));
        let mut wrong_class = valid.clone();
        wrong_class[5] = CLASS_NAME;
        assert!(matches!(
            parse_reply(3, CLASS_BATTERY, OP_BATTERY, &wrong_class),
            Err(Error::Unexpected { .. })
        ));
        let mut wrong_op = valid.clone();
        wrong_op[6] = 0x03;
        assert!(matches!(
            parse_reply(3, CLASS_BATTERY, OP_BATTERY, &wrong_op),
            Err(Error::Unexpected { .. })
        ));
        let mut tiny_length = valid.clone();
        tiny_length[4] = 0xC0 | 5;
        assert!(matches!(
            parse_reply(3, CLASS_BATTERY, OP_BATTERY, &tiny_length),
            Err(Error::Unexpected { .. })
        ));
        let mut too_short_payload = valid.clone();
        too_short_payload[4] = 0xC0 | 6;
        assert!(matches!(
            parse_reply(3, CLASS_BATTERY, OP_BATTERY, &too_short_payload),
            Err(Error::Unexpected { .. })
        ));
        let truncated = &valid[..valid.len() - 1];
        assert!(matches!(
            parse_reply(3, CLASS_BATTERY, OP_BATTERY, truncated),
            Err(Error::ShortReport { .. })
        ));
        let unsupported = reply_frame(3, 0x12, 0x03, &[0x00, 50]);
        assert!(matches!(
            parse_reply(3, 0x12, 0x03, &unsupported),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn table_contains_only_the_six_verified_link_collections() {
        assert_eq!(ROWS.len(), 6);
        assert_eq!(ROWS.iter().filter(|row| row.name == "Jabra Link 380").count(), 5);
        assert_eq!(ROWS.iter().filter(|row| row.name == "Jabra Link 390").count(), 1);
        assert!(row_matches(&ROWS[0], 0x0B0E, 0x24C7, 0xFF00, 0x0001));
        assert!(!row_matches(&ROWS[0], 0x0B0E, 0x24C7, 0xFF00, 0x0002));
        assert!(!row_matches(&ROWS[0], 0x0B0D, 0x24C7, 0xFF00, 0x0001));
        let row = row_for(0x0B0E, 0x2E57, 0xFF00, 0x0001).unwrap();
        assert_eq!(row.name, "Jabra Link 390");
        assert_eq!(row.kind, "headset");
        assert!(row_for(0x0B0E, 0x2E57, 0xFF00, 0x0000).is_none());
    }
}
