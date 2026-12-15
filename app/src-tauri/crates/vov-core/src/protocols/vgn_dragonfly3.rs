//! VGN Dragonfly 3 SE / Pro receivers (391D:1A01 / 1A03, FF01:0010).
//!
//! Facts from the local myfinder provider `engine/providers/vgn_dragonfly3.py`
//! and X-Battery `src/backends/vgn_dragonfly3.rs`. Only the unnumbered 65-byte
//! input/output collection with a single report ID 0 in both directions is
//! admitted. The only query sent is `00 55 30` padded to 65 bytes. Replies are
//! correlated by command byte 0x30 at payload byte 1; the protocol defines no
//! response marker at payload byte 0 and no charge flag. A payload byte 9 that
//! is non-zero (wired state) yields no reading. Level 0 is never shown as 0%.

use super::{Error, Reading};

pub const ID: &str = "vgn-dragonfly3";
pub const VID: u16 = 0x391D;
pub const PAGE: u16 = 0xFF01;
pub const USAGE: u16 = 0x0010;
pub const REPORT_BYTES: u16 = 65;
pub const PAYLOAD_BYTES: usize = 64;
pub const CMD_BATTERY: u8 = 0x30;

pub const ROWS: &[(u16, &str)] = &[
    (0x1A01, "VGN Dragonfly3 SE"),
    (0x1A03, "VGN Dragonfly3 Pro"),
];

pub fn name_for(pid: u16) -> Option<&'static str> {
    ROWS.iter().find(|(row_pid, _)| *row_pid == pid).map(|(_, name)| *name)
}

pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static str> {
    if vid != VID || page != PAGE || usage != USAGE {
        return None;
    }
    name_for(pid)
}

/// Exact collection, capacities and sole unnumbered report ID in both directions.
pub fn is_candidate(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
    input_report_ids: &[u8],
    output_report_ids: &[u8],
) -> bool {
    row_for(vid, pid, page, usage).is_some()
        && input_len == REPORT_BYTES
        && output_len == REPORT_BYTES
        && input_report_ids == [0]
        && output_report_ids == [0]
}

/// The single documented read-only battery query, 65-byte report ID 0 slot
/// followed by `55 30` and zero padding. This matches the on-wire payload;
/// Windows unnumbered reports carry the leading zero ID slot.
pub fn request() -> [u8; 65] {
    let mut frame = [0u8; 65];
    frame[1] = 0x55;
    frame[2] = CMD_BATTERY;
    frame
}

/// Decode one reply. Accepts the 64-byte unnumbered payload or Windows' 65-byte
/// buffer with a leading zero report-ID slot. Command 0x30 at payload byte 1,
/// level at payload byte 8 (1..=100), payload byte 9 must be zero (wireless).
pub fn parse(reply: &[u8]) -> Result<Reading, Error> {
    let payload: &[u8] = match reply.len() {
        64 => reply,
        65 if reply[0] == 0 => &reply[1..],
        65 => {
            return Err(Error::unexpected(format!(
                "VGN Dragonfly3 report id {:02X} is not the unnumbered report",
                reply[0]
            )))
        }
        n if n < 64 => return Err(Error::short(n, 64)),
        n => {
            return Err(Error::unexpected(format!(
                "VGN Dragonfly3 reply length {n} is not a 64-byte payload"
            )))
        }
    };
    if payload[1] != CMD_BATTERY {
        return Err(Error::unexpected(format!(
            "not a VGN Dragonfly3 0x30 reply (command byte {:02X})",
            payload[1]
        )));
    }
    if payload == &request()[1..] {
        return Err(Error::unexpected("VGN Dragonfly3 request echo is not a reply"));
    }
    let raw = payload[8];
    if payload[9] != 0 {
        return Err(Error::no_reading(format!(
            "VGN Dragonfly3 state byte 0x{:02X} is not the documented wireless 0",
            payload[9]
        )));
    }
    if raw == 0 {
        return Err(Error::no_reading("VGN Dragonfly3 reports 0% (asleep/placeholder)"));
    }
    if raw > 100 {
        return Err(Error::OutOfRange(raw as i64));
    }
    Ok(Reading::without_charge(
        raw,
        format!("VGN Dragonfly3 55 30 reply: level {raw}% at payload byte 8; payload byte 9=0; charging not defined by HUB"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(level: u8, state: u8) -> Vec<u8> {
        let mut frame = vec![0u8; 64];
        frame[1] = 0x30;
        frame[8] = level;
        frame[9] = state;
        frame
    }

    #[test]
    fn request_is_only_55_30_and_zero_padding() {
        let frame = request();
        assert_eq!(frame.len(), 65);
        assert_eq!(&frame[..3], &[0, 0x55, 0x30]);
        assert!(frame[3..].iter().all(|b| *b == 0));
    }

    #[test]
    fn reply_decodes_payload_with_or_without_zero_report_id_slot() {
        for level in [1u8, 73, 100] {
            let reading = parse(&payload(level, 0)).unwrap();
            assert_eq!(reading.battery, level);
            assert_eq!(reading.charging, None);
            let mut raw = vec![0u8];
            raw.extend_from_slice(&payload(level, 0));
            assert_eq!(parse(&raw).unwrap().battery, level);
        }
        // Payload byte 0 is not a response marker and is not constrained.
        let mut marker = payload(55, 0);
        marker[0] = 0xAA;
        assert_eq!(parse(&marker).unwrap().battery, 55);
    }

    #[test]
    fn reply_rejects_bad_length_id_command_level_or_wired_state() {
        assert!(parse(&payload(73, 0)[..63]).is_err());
        assert!(parse(&[payload(73, 0).clone(), vec![0]].concat()).is_err());
        let mut wrong_id = vec![1u8];
        wrong_id.extend_from_slice(&payload(73, 0));
        assert!(parse(&wrong_id).is_err());
        let mut wrong_cmd = payload(73, 0);
        wrong_cmd[1] = 0xFA;
        assert!(parse(&wrong_cmd).is_err());
        assert!(parse(&payload(0, 0)).is_err());
        assert!(parse(&payload(101, 0)).is_err());
        assert!(parse(&payload(255, 0)).is_err());
        assert!(matches!(parse(&payload(73, 1)), Err(Error::NoReading(_))));
        assert!(parse(&request()[1..]).is_err(), "request echo");
    }

    #[test]
    fn rows_and_candidate_gate_are_exact() {
        assert_eq!(row_for(VID, 0x1A01, PAGE, USAGE), Some("VGN Dragonfly3 SE"));
        assert_eq!(row_for(VID, 0x1A03, PAGE, USAGE), Some("VGN Dragonfly3 Pro"));
        for pid in [0x1A20u16, 0x1A00, 0x1001, 0x1A04] {
            assert!(row_for(VID, pid, PAGE, USAGE).is_none());
        }
        assert!(row_for(0x3554, 0x1A01, PAGE, USAGE).is_none());
        assert!(row_for(VID, 0x1A01, 0xFF05, USAGE).is_none());
        assert!(row_for(VID, 0x1A01, PAGE, 0x0002).is_none());
        assert!(is_candidate(VID, 0x1A03, PAGE, USAGE, 65, 65, &[0], &[0]));
        for (i, o) in [(64u16, 65u16), (66, 65), (65, 64), (65, 66)] {
            assert!(!is_candidate(VID, 0x1A01, PAGE, USAGE, i, o, &[0], &[0]));
        }
        for (ins, outs) in [
            (&[][..], &[0][..]),
            (&[0][..], &[][..]),
            (&[1][..], &[0][..]),
            (&[0][..], &[1][..]),
            (&[0, 1][..], &[0][..]),
        ] {
            assert!(!is_candidate(VID, 0x1A01, PAGE, USAGE, 65, 65, ins, outs));
        }
    }
}