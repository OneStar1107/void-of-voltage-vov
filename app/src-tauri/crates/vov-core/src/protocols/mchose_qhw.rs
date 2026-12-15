//! MCHOSE QHW keyboard family (G98 V3 / K87 V3 / G87 V3 on 3837:1015).
//!
//! Facts from the local myfinder provider `engine/providers/mchose_qhw_keyboard.py`
//! and `engine/mchose_keyboard_hid.py`, cross-checked against X-Battery
//! `src/backends/mchose_qhw.rs`. Only the exact product names below are admitted
//! on VID 3837 PID 1015, collection FF80:0001, with exactly one input and one
//! output report ID equal to 0x4D. Input/output capacities come from the live
//! descriptor and may be as small as 11/9 bytes (Windows caps include the
//! report-ID slot); requests are padded to the actual output length.
//!
//! The single read-only query is eight payload bytes behind report ID 0x4D:
//! `01 03 00 04 09 00 <seq> <0x0E ^ seq>`. A reply must echo
//! `01 03 02 04 09 00 <seq>` then carry charge in {0,1,2} and level 0..=100.
//! Charge 1 means charging; 0 and 2 are not charging (2 is full). The response
//! checkCode algorithm is not established by the evidence, so it is never
//! guessed or validated. No other command exists here.

use super::{Error, Reading};

pub const ID: &str = "mchose-qhw";
pub const VID: u16 = 0x3837;
pub const PID: u16 = 0x1015;
pub const PAGE: u16 = 0xFF80;
pub const USAGE: u16 = 0x0001;
pub const REPORT_ID: u8 = 0x4D;
/// Windows caps include the report-ID byte.
pub const MIN_INPUT: u16 = 11;
pub const MIN_OUTPUT: u16 = 9;
pub const MAX_REPORT: u16 = 4096;
pub const PAYLOAD_LEN: usize = 8;
pub const MIN_REPLY_PAYLOAD: usize = 10;

/// Exact product strings and their display names. Unknown names on this shared
/// PID stay untouched.
pub const PRODUCTS: &[(&str, &str)] = &[
    ("MCHOSE G98 V3 2.4G", "MCHOSE G98 V3"),
    ("MCHOSE K87 V3 2.4G", "MCHOSE K87 V3"),
    ("MCHOSE G87 V3 2.4G", "MCHOSE G87 V3"),
];

pub fn model_for(product: &str) -> Option<&'static str> {
    PRODUCTS
        .iter()
        .find(|(exact, _)| *exact == product)
        .map(|(_, name)| *name)
}

/// Identity plus collection gate, independent of descriptor capacities.
pub fn identifies(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == VID && pid == PID && page == PAGE && usage == USAGE && model_for(product).is_some()
}

/// Exact identity, collection, single report ID 0x4D in both directions and
/// live descriptor capacities inside the documented bounds.
#[allow(clippy::too_many_arguments)]
pub fn is_candidate(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    product: &str,
    input_len: u16,
    output_len: u16,
    input_report_ids: &[u8],
    output_report_ids: &[u8],
) -> bool {
    identifies(vid, pid, page, usage, product)
        && (MIN_INPUT..=MAX_REPORT).contains(&input_len)
        && (MIN_OUTPUT..=MAX_REPORT).contains(&output_len)
        && input_report_ids == [REPORT_ID]
        && output_report_ids == [REPORT_ID]
}

/// One QHW battery request padded to the collection's actual output length.
pub fn request(sequence: u8, output_len: u16) -> Result<Vec<u8>, Error> {
    if !(MIN_OUTPUT..=MAX_REPORT).contains(&output_len) {
        return Err(Error::unexpected(format!(
            "QHW output length {output_len} is outside {MIN_OUTPUT}..={MAX_REPORT}"
        )));
    }
    let mut frame = vec![0u8; output_len as usize];
    frame[0] = REPORT_ID;
    frame[1..9].copy_from_slice(&[0x01, 0x03, 0x00, 0x04, 0x09, 0x00, sequence, 0x0E ^ sequence]);
    Ok(frame)
}

/// Decode one full input report (report ID 0x4D included). Trailing padding and
/// the unconfirmed response checkCode are ignored; level 0 is never shown.
pub fn parse_reply(reply: &[u8], sequence: u8) -> Result<Reading, Error> {
    if reply.len() < MIN_INPUT as usize {
        return Err(Error::short(reply.len(), MIN_INPUT as usize));
    }
    if reply[0] != REPORT_ID {
        return Err(Error::unexpected(format!(
            "QHW input report id {:02X} is not 4D",
            reply[0]
        )));
    }
    let payload = &reply[1..];
    if payload.len() < MIN_REPLY_PAYLOAD {
        return Err(Error::short(payload.len(), MIN_REPLY_PAYLOAD));
    }
    let expected = [0x01, 0x03, 0x02, 0x04, 0x09, 0x00, sequence];
    if payload[..7] != expected {
        return Err(Error::unexpected(format!(
            "QHW reply header/sequence mismatch: {:02X?} (asked sequence {sequence})",
            &payload[..7]
        )));
    }
    let charge = payload[7];
    let level = payload[8];
    if charge > 2 {
        return Err(Error::unexpected(format!(
            "QHW charge state {charge} is not 0, 1 or 2"
        )));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if level == 0 {
        return Err(Error::no_reading("QHW reports 0% (asleep/unready placeholder)"));
    }
    let state = match charge {
        1 => "charging",
        2 => "full, not actively charging",
        _ => "not charging",
    };
    Ok(Reading::new(
        level,
        Some(charge == 1),
        format!(
            "MCHOSE QHW reply: level {level}% at payload byte 8, charge state {charge} ({state}); response checksum unconfirmed and not checked"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(level: u8, charge: u8, sequence: u8, len: usize) -> Vec<u8> {
        let mut frame = vec![REPORT_ID, 1, 3, 2, 4, 9, 0, sequence, charge, level, 0xA9];
        frame.resize(len.max(11), 0);
        frame
    }

    #[test]
    fn request_is_the_exact_read_only_qhw_frame_padded_to_output_length() {
        let frame = request(0, 16).unwrap();
        assert_eq!(frame.len(), 16);
        assert_eq!(&frame[..9], &[0x4D, 1, 3, 0, 4, 9, 0, 0, 0x0E]);
        assert!(frame[9..].iter().all(|b| *b == 0));
        let tail = request(255, 9).unwrap();
        assert_eq!(tail.len(), 9);
        assert_eq!(&tail[..], &[0x4D, 1, 3, 0, 4, 9, 0, 255, 0x0E ^ 255]);
        assert!(request(0, 8).is_err());
        assert!(request(0, 4097).is_err());
    }

    #[test]
    fn reply_decodes_level_and_charge_states() {
        for level in [1u8, 73, 100] {
            for charge in [0u8, 1, 2] {
                let reading = parse_reply(&raw(level, charge, 0, 32), 0).unwrap();
                assert_eq!(reading.battery, level);
                assert_eq!(reading.charging, Some(charge == 1));
                assert!(reading.note.contains("unconfirmed"));
            }
        }
        assert_eq!(parse_reply(&raw(88, 0, 255, 11), 255).unwrap().battery, 88);
        // The response checkCode is deliberately not validated (0xA9 is arbitrary).
        let mut arbitrary = raw(50, 0, 4, 20);
        arbitrary[10] = 0x00;
        assert_eq!(parse_reply(&arbitrary, 4).unwrap().battery, 50);
        let empty = raw(0, 1, 0, 32);
        assert!(matches!(parse_reply(&empty, 0), Err(Error::NoReading(_))));
    }

    #[test]
    fn reply_rejects_bad_length_report_id_header_sequence_and_ranges() {
        assert!(parse_reply(&raw(73, 0, 0, 32)[..10], 0).is_err());
        let mut wrong_id = raw(73, 0, 0, 32);
        wrong_id[0] = 0x00;
        assert!(parse_reply(&wrong_id, 0).is_err());
        for index in 1..8 {
            let mut bad = raw(73, 0, 7, 32);
            bad[index] ^= 1;
            assert!(parse_reply(&bad, 7).is_err(), "header index {index}");
        }
        assert!(parse_reply(&raw(73, 0, 1, 32), 0).is_err(), "sequence echo");
        assert!(parse_reply(&raw(73, 3, 0, 32), 0).is_err(), "charge state 3");
        assert!(parse_reply(&raw(101, 0, 0, 32), 0).is_err());
        assert!(parse_reply(&raw(255, 0, 0, 32), 0).is_err());
        // The request itself or a reply shifted by one slot is not a reading.
        assert!(parse_reply(&request(0, 32).unwrap(), 0).is_err());
        assert!(parse_reply(&raw(73, 0, 0, 32)[1..], 0).is_err());
    }

    #[test]
    fn candidate_gate_requires_exact_identity_ids_and_capacities() {
        for (product, name) in PRODUCTS {
            assert_eq!(model_for(product), Some(*name));
            assert!(is_candidate(VID, PID, PAGE, USAGE, product, 32, 16, &[0x4D], &[0x4D]));
            assert!(is_candidate(VID, PID, PAGE, USAGE, product, 11, 9, &[0x4D], &[0x4D]));
            assert!(is_candidate(VID, PID, PAGE, USAGE, product, 65, 65, &[0x4D], &[0x4D]));
        }
        for product in [
            "MCHOSE G98 V3 2.4G ",
            "mchose g98 v3 2.4g",
            "MCHOSE K99 V3 2.4G",
            "MCHOSE G87 V2 2.4G",
            "",
        ] {
            assert!(!identifies(VID, PID, PAGE, USAGE, product), "{product:?}");
        }
        let good = "MCHOSE G98 V3 2.4G";
        assert!(!is_candidate(0x5253, PID, PAGE, USAGE, good, 32, 16, &[0x4D], &[0x4D]));
        assert!(!is_candidate(VID, 0x1017, PAGE, USAGE, good, 32, 16, &[0x4D], &[0x4D]));
        assert!(!is_candidate(VID, PID, 0xFF31, USAGE, good, 32, 16, &[0x4D], &[0x4D]));
        assert!(!is_candidate(VID, PID, PAGE, 0x0002, good, 32, 16, &[0x4D], &[0x4D]));
        for (i, o) in [(10u16, 16u16), (4097, 16), (32, 8), (32, 4097)] {
            assert!(!is_candidate(VID, PID, PAGE, USAGE, good, i, o, &[0x4D], &[0x4D]));
        }
        for (ins, outs) in [
            (&[][..], &[0x4D][..]),
            (&[0x4D][..], &[][..]),
            (&[0][..], &[0x4D][..]),
            (&[0x4D][..], &[0x00][..]),
            (&[0, 0x4D][..], &[0x4D][..]),
            (&[0x4D][..], &[0x4D, 0x4D][..]),
        ] {
            assert!(!is_candidate(VID, PID, PAGE, USAGE, good, 32, 16, ins, outs));
        }
    }
}