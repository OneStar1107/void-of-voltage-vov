//! JIELI wireless-audio receiver battery status (TLV query and reply).
//!
//! Frame facts: the 65-byte query starts with a zero report-id byte, byte 1 is
//! the 0xFE signature, byte 2 the sequence, byte 3 the target, bytes 8..10 hold
//! the little-endian payload length, the payload starts at byte 10, and a
//! big-endian CRC16-CCITT-FALSE trailer closes the frame. The CRC covers bytes
//! 1 through 9 + payload length. The payload is a sequence of type/length/value
//! records; type 0x01 carries the battery percentage in its first value byte.
//! This layout has no charging bit, so readings use `Reading::without_charge`.

use super::{Error, Reading};

/// Protocol id used for scanner diagnostics.
pub const ID: &str = "jieli-tlv";
pub const VID: u16 = 0x3654;
pub const USAGE_PAGE: u16 = 0xFF02;
pub const USAGE: u16 = 0x0002;
/// Length of the query frame handed to the report writer.
pub const REPORT_LEN: usize = 65;
/// Smallest reply this parser accepts (header, two CRC bytes, room for data).
pub const MIN_REPLY_LEN: usize = 14;
/// Index of the first TLV byte in a reply.
pub const PAYLOAD_AT: usize = 10;

/// CRC16-CCITT-FALSE: polynomial 0x1021, init 0xFFFF, no reflection, no final XOR.
pub fn crc16_ccitt_false(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Build the read-only status query for a sequence, target and TLV type.
pub fn build_query(seq: u8, target: u8, tlv_type: u8) -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = 0x00; // report-id byte when 65-byte output reports are used
    frame[1] = 0xFE;
    frame[2] = seq;
    frame[3] = target;
    frame[5] = 0x02; // fixed command byte
    frame[8] = 0x02; // payload length = 2, little-endian
    frame[10] = tlv_type;
    frame[11] = 0x00;
    let crc = crc16_ccitt_false(&frame[1..12]);
    frame[12] = (crc >> 8) as u8;
    frame[13] = crc as u8;
    frame
}

/// Parse one status reply. The signature, sequence, frame length and CRC must
/// all agree; the first type 0x01 TLV then yields the level (0..=100). A level
/// above 100 is an error rather than a clamped value.
pub fn parse_status(reply: &[u8], expected_seq: u8) -> Result<Reading, Error> {
    if reply.len() < MIN_REPLY_LEN {
        return Err(Error::short(reply.len(), MIN_REPLY_LEN));
    }
    if reply[1] != 0xFE {
        return Err(Error::unexpected(format!(
            "JIELI signature {:02X} != FE",
            reply[1]
        )));
    }
    if reply[2] != expected_seq {
        return Err(Error::unexpected(format!(
            "JIELI sequence {:02X} != expected {:02X}",
            reply[2], expected_seq
        )));
    }
    let payload_len = reply[8] as usize | ((reply[9] as usize) << 8);
    let crc_at = PAYLOAD_AT + payload_len;
    if crc_at + 2 > reply.len() {
        return Err(Error::short(reply.len(), crc_at + 2));
    }
    let calculated = crc16_ccitt_false(&reply[1..1 + 9 + payload_len]);
    let received = u16::from_be_bytes([reply[crc_at], reply[crc_at + 1]]);
    if calculated != received {
        return Err(Error::unexpected(format!(
            "JIELI CRC16 {:04X} != frame {:04X}",
            received, calculated
        )));
    }
    let mut pos = PAYLOAD_AT;
    let end = crc_at;
    while pos + 2 <= end {
        let kind = reply[pos];
        let len = reply[pos + 1] as usize;
        pos += 2;
        if pos + len > end {
            return Err(Error::unexpected(format!(
                "JIELI TLV type {:02X} length {} runs past the payload ({})",
                kind, len, payload_len
            )));
        }
        if kind == 0x01 && len >= 1 {
            let level = reply[pos];
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            return Ok(Reading::without_charge(
                level,
                format!(
                    "JIELI TLV seq {:02X}: level {}% in type 0x01 (value length {})",
                    expected_seq, level, len
                ),
            ));
        }
        pos += len;
    }
    Err(Error::no_reading(format!(
        "JIELI seq {:02X} reply has no usable type 0x01 level TLV",
        expected_seq
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(seq: u8, payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0u8; 12 + payload.len()];
        frame[1] = 0xFE;
        frame[2] = seq;
        frame[5] = 0x02;
        let len = payload.len() as u16;
        frame[8] = len as u8;
        frame[9] = (len >> 8) as u8;
        frame[10..10 + payload.len()].copy_from_slice(payload);
        let at = 10 + payload.len();
        let crc = crc16_ccitt_false(&frame[1..at]);
        frame[at..at + 2].copy_from_slice(&crc.to_be_bytes());
        frame
    }

    #[test]
    fn crc_matches_the_ccitt_false_check_vector() {
        assert_eq!(crc16_ccitt_false(b"123456789"), 0x29B1);
        assert_eq!(crc16_ccitt_false(&[]), 0xFFFF);
    }

    #[test]
    fn query_matches_the_documented_wire_bytes() {
        let frame = build_query(1, 0x11, 0x01);
        assert_eq!(frame.len(), 65);
        assert_eq!(
            &frame[..14],
            &[0x00, 0xFE, 0x01, 0x11, 0x00, 0x02, 0x00, 0x00, 0x02, 0x00, 0x01, 0x00, 0xDC, 0x6F]
        );
        assert!(frame[14..].iter().all(|byte| *byte == 0));
        let crc = crc16_ccitt_false(&frame[1..12]);
        assert_eq!(u16::from_be_bytes([frame[12], frame[13]]), crc);
        let other = build_query(0xAB, 0x22, 0x07);
        assert_eq!((other[2], other[3], other[10]), (0xAB, 0x22, 0x07));
        assert_eq!(other[11], 0x00);
        assert_eq!(
            u16::from_be_bytes([other[12], other[13]]),
            crc16_ccitt_false(&other[1..12])
        );
    }

    #[test]
    fn a_valid_status_reply_yields_a_level_without_any_charge_bit() {
        let frame = reply(1, &[0x01, 0x01, 77]);
        let reading = parse_status(&frame, 1).unwrap();
        assert_eq!(reading.battery, 77);
        assert_eq!(reading.charging, None);
        assert!(!reading.on_power);
        assert!(reading.note.contains("JIELI TLV"));
    }

    #[test]
    fn the_level_boundaries_zero_and_hundred_are_accepted() {
        for level in [0u8, 1, 99, 100] {
            let reading = parse_status(&reply(2, &[0x01, 0x01, level]), 2).unwrap();
            assert_eq!(reading.battery, level);
            assert_eq!(reading.charging, None);
        }
    }

    #[test]
    fn unrelated_tlvs_before_the_level_are_skipped() {
        let frame = reply(3, &[0x05, 0x02, 0xAA, 0xBB, 0x01, 0x01, 42]);
        assert_eq!(parse_status(&frame, 3).unwrap().battery, 42);
        // A multi-byte type 0x01 value uses its first byte.
        let wide = reply(3, &[0x01, 0x03, 55, 0x01, 0x02]);
        assert_eq!(parse_status(&wide, 3).unwrap().battery, 55);
    }

    #[test]
    fn a_bad_crc_is_an_unexpected_frame() {
        let mut frame = reply(1, &[0x01, 0x01, 64]);
        let last = frame.len() - 1;
        frame[last] ^= 0x01;
        assert!(matches!(
            parse_status(&frame, 1),
            Err(Error::Unexpected { .. })
        ));
        // Flipping a payload byte without fixing the CRC is rejected as well.
        let mut payload = reply(1, &[0x01, 0x01, 64]);
        payload[12] = 65;
        assert!(matches!(
            parse_status(&payload, 1),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn a_wrong_sequence_or_signature_is_rejected() {
        let frame = reply(7, &[0x01, 0x01, 50]);
        assert!(matches!(
            parse_status(&frame, 8),
            Err(Error::Unexpected { .. })
        ));
        let mut bad_signature = reply(7, &[0x01, 0x01, 50]);
        bad_signature[1] = 0xFD;
        assert!(matches!(
            parse_status(&bad_signature, 7),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn a_tlv_that_runs_past_the_payload_is_rejected() {
        // payload_len = 3, but the type 0x01 record claims 5 value bytes.
        let frame = reply(1, &[0x01, 0x05, 0x40]);
        assert!(matches!(
            parse_status(&frame, 1),
            Err(Error::Unexpected { .. })
        ));
        // Payload ends between two TLVs with a short second record header.
        let frame = reply(1, &[0x02, 0x01, 0x33, 0x01]);
        assert!(matches!(
            parse_status(&frame, 1),
            Err(Error::NoReading(_))
        ));
    }

    #[test]
    fn a_declared_payload_length_past_the_frame_is_short() {
        let mut frame = reply(1, &[0x01, 0x01, 64]);
        frame[8] = 0x20; // claims 32 payload bytes that are not present
        let err = parse_status(&frame, 1).unwrap_err();
        assert!(matches!(
            err,
            Error::ShortReport { got, need } if got == frame.len() && need > got
        ));
    }

    #[test]
    fn a_level_above_hundred_is_out_of_range() {
        let frame = reply(1, &[0x01, 0x01, 101]);
        assert_eq!(parse_status(&frame, 1), Err(Error::OutOfRange(101)));
        let frame = reply(1, &[0x01, 0x01, 255]);
        assert_eq!(parse_status(&frame, 1), Err(Error::OutOfRange(255)));
    }

    #[test]
    fn a_reply_without_a_usable_level_tlv_has_no_reading() {
        let no_status = reply(1, &[0x02, 0x00]);
        assert!(matches!(
            parse_status(&no_status, 1),
            Err(Error::NoReading(_))
        ));
        // A zero-length type 0x01 record does not carry a level; a later
        // unrelated record must not be mistaken for one.
        let empty_status = reply(1, &[0x01, 0x00, 0x02, 0x01, 0x33]);
        assert!(matches!(
            parse_status(&empty_status, 1),
            Err(Error::NoReading(_))
        ));
        let empty_payload = reply(1, &[]);
        assert_eq!(empty_payload.len(), 12);
        assert!(matches!(
            parse_status(&empty_payload, 1),
            Err(Error::ShortReport { .. })
        ));
    }

    #[test]
    fn a_short_reply_is_reported_as_short() {
        assert!(matches!(
            parse_status(&[], 1),
            Err(Error::ShortReport { got: 0, need: 14 })
        ));
        let truncated = reply(1, &[0x01]);
        assert_eq!(truncated.len(), 13);
        assert!(matches!(
            parse_status(&truncated, 1),
            Err(Error::ShortReport { got: 13, need: 14 })
        ));
    }
}
