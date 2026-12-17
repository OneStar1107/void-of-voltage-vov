//! Xiaomi MK84 keyboard (G-HUB route K001; EVision controller 320F:00AA / 00AB).
//!
//! Protocol facts read from Xiaomi's official web G-HUB bundle (2026-12-17):
//! vendor collection FF1C:0092, Report ID 4 on input and output, payload 63
//! bytes for product 00AA and 31 bytes for 00AB. Battery query payload is
//! `00 00 16` + zeros + checksum in the last byte, where
//! `checksum = (-(4 + sum(payload[..len-1]))) & 0xFF` (= 0xE6 for this frame).
//! Reply payload: byte 2 == 0x16, byte 4 = chargeState (2 charging, 0/1 not),
//! byte 5 = batteryLevel. Read-only: the only frame ever sent is the query.
//! No hardware verification was possible for this iteration.
use super::Reading;

pub const ID: &str = "xiaomi-mk84";
pub const VID: u16 = 0x320F;
pub const PID_MK84_A: u16 = 0x00AA;
pub const PID_MK84_B: u16 = 0x00AB;
pub const PAGE: u16 = 0xFF1C;
pub const USAGE: u16 = 0x0092;
pub const REPORT_ID: u8 = 4;
pub const NAME_ZH: &str = "小米 MK84";
pub const NAME_EN: &str = "Xiaomi MK84";
const CMD_BATTERY: u8 = 0x16;

pub fn is_mk84(vid: u16, pid: u16) -> bool {
    vid == VID && (pid == PID_MK84_A || pid == PID_MK84_B)
}

/// Output/input payload length declared by the official driver per product id.
pub fn payload_len(pid: u16) -> Option<usize> {
    match pid { PID_MK84_A => Some(63), PID_MK84_B => Some(31), _ => None }
}

/// Windows report length: payload plus the Report-ID 4 slot.
pub fn report_len(pid: u16) -> u16 { payload_len(pid).map(|n| (n + 1) as u16).unwrap_or(0) }

/// Admission gate for the MK84 vendor collection. `input_report_ids` /
/// `output_report_ids` are checked only when Windows supplied caps (an empty
/// list is not evidence of a numbered report); the exact output length and
/// FF1C:0092 + 320F:00AA/00AB are mandatory.
pub fn is_candidate(
    vid: u16, pid: u16, usage_page: u16, usage: u16,
    input_len: u16, output_len: u16,
    input_report_ids: &[u8], output_report_ids: &[u8],
) -> bool {
    let Some(payload) = payload_len(pid) else { return false; };
    if vid != VID || usage_page != PAGE || usage != USAGE { return false; }
    let need = (payload + 1) as u16;
    if output_len != need || input_len < need { return false; }
    if !input_report_ids.is_empty() && !input_report_ids.contains(&REPORT_ID) { return false; }
    if !output_report_ids.is_empty() && !output_report_ids.contains(&REPORT_ID) { return false; }
    true
}

/// Official `calculateChecksum`: starts at 4, adds every payload byte except
/// the checksum slot itself, then returns the two's complement.
pub fn checksum(payload: &[u8]) -> u8 {
    let mut n: u8 = 4;
    for &byte in &payload[..payload.len().saturating_sub(1)] {
        n = n.wrapping_add(byte);
    }
    (!n).wrapping_add(1)
}

/// Build the only frame ever sent for MK84: Report-ID 4 followed by the
/// `00 00 16` battery query padded to the per-pid payload length with the
/// checksum in the last byte.
pub fn build_query(pid: u16) -> Option<Vec<u8>> {
    let payload = payload_len(pid)?;
    let mut frame = vec![0u8; payload + 1];
    frame[0] = REPORT_ID;
    frame[1] = 0x00;
    frame[2] = 0x00;
    frame[3] = CMD_BATTERY;
    let c = checksum(&frame[1..]);
    frame[payload] = c;
    Some(frame)
}

/// Parse a Windows ReadFile buffer of the MK84 battery reply: Report ID 4 at
/// byte 0, then the WebHID payload (command 0x16 at data[2], chargeState at
/// data[4], batteryLevel at data[5]). Level must be 1..=100; state 2 means
/// charging, 0/1 discharging, anything else is rejected as an unknown frame.
pub fn parse_reply(pid: u16, reply: &[u8]) -> Option<Reading> {
    let payload = payload_len(pid)?;
    if reply.len() != payload + 1 { return None; }
    if reply[0] != REPORT_ID { return None; }
    if reply[3] != CMD_BATTERY { return None; }
    let state = reply[5];
    let level = reply[6];
    if !(1..=100).contains(&level) { return None; }
    let charging = match state { 0 | 1 => Some(false), 2 => Some(true), _ => return None };
    Some(Reading::new(level, charging, format!("Xiaomi MK84 reply: level {level}% state {state}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(pid: u16, state: u8, level: u8) -> Vec<u8> {
        let mut r = vec![0u8; report_len(pid) as usize];
        r[0] = REPORT_ID; r[3] = CMD_BATTERY; r[4] = 0x00; r[5] = state; r[6] = level;
        r
    }

    #[test] fn query_frames_match_official_driver() {
        let a = build_query(PID_MK84_A).unwrap();
        assert_eq!(a.len(), 64);
        assert_eq!(&a[..4], &[4, 0, 0, 0x16]);
        assert_eq!(a[63], 0xE6);
        assert!(a[4..63].iter().all(|b| *b == 0));
        let b = build_query(PID_MK84_B).unwrap();
        assert_eq!(b.len(), 32);
        assert_eq!(&b[..4], &[4, 0, 0, 0x16]);
        assert_eq!(b[31], 0xE6);
        assert!(b[4..31].iter().all(|x| *x == 0));
        assert!(build_query(0x1234).is_none());
    }

    #[test] fn checksum_is_two_complement_of_four_plus_sum() {
        assert_eq!(checksum(&[0, 0, 0x16, 0]), 0xE6);
        let n: u8 = 4u8.wrapping_add(1).wrapping_add(2).wrapping_add(3);
        assert_eq!(checksum(&[1, 2, 3, 0]), (!n).wrapping_add(1));
    }

    #[test] fn parses_charging_and_discharging_for_both_pids() {
        for pid in [PID_MK84_A, PID_MK84_B] {
            let r = parse_reply(pid, &reply(pid, 2, 88)).unwrap();
            assert_eq!(r.battery, 88); assert_eq!(r.charging, Some(true));
            for state in [0u8, 1] {
                let r = parse_reply(pid, &reply(pid, state, 1)).unwrap();
                assert_eq!(r.battery, 1); assert_eq!(r.charging, Some(false));
                let r = parse_reply(pid, &reply(pid, state, 100)).unwrap();
                assert_eq!(r.battery, 100);
            }
        }
    }

    #[test] fn rejects_level_zero_out_of_range_and_odd_state() {
        for level in [0u8, 101, 255] { assert!(parse_reply(PID_MK84_A, &reply(PID_MK84_A, 0, level)).is_none()); }
        for state in [3u8, 4, 255] { assert!(parse_reply(PID_MK84_A, &reply(PID_MK84_A, state, 50)).is_none()); }
    }

    #[test] fn rejects_wrong_report_id_length_and_command() {
        let mut r = reply(PID_MK84_A, 0, 50); r[0] = 0x03; assert!(parse_reply(PID_MK84_A, &r).is_none());
        let mut r = reply(PID_MK84_A, 0, 50); r[3] = 0x15; assert!(parse_reply(PID_MK84_A, &r).is_none());
        assert!(parse_reply(PID_MK84_A, &reply(PID_MK84_A, 0, 50)[..20]).is_none());
        assert!(parse_reply(PID_MK84_A, &[]).is_none());
        assert!(parse_reply(PID_MK84_B, &reply(PID_MK84_A, 0, 50)).is_none());
    }

    #[test] fn candidate_gate_is_exact() {
        let ok = |vid: u16, pid: u16, page: u16, usage: u16, il: u16, ol: u16, ir: &[u8], or: &[u8]| {
            is_candidate(vid, pid, page, usage, il, ol, ir, or)
        };
        assert!(ok(VID, PID_MK84_A, PAGE, USAGE, 64, 64, &[4], &[4]));
        assert!(ok(VID, PID_MK84_B, PAGE, USAGE, 32, 32, &[], &[]));
        assert!(!ok(VID, PID_MK84_A, PAGE, USAGE, 64, 64, &[1], &[4]));
        assert!(!ok(VID, PID_MK84_A, PAGE, USAGE, 64, 64, &[4], &[1]));
        assert!(!ok(0x2717, PID_MK84_A, PAGE, USAGE, 64, 64, &[4], &[4]));
        assert!(!ok(VID, 0x1234, PAGE, USAGE, 64, 64, &[4], &[4]));
        assert!(!ok(VID, PID_MK84_A, PAGE, USAGE, 64, 63, &[4], &[4]));
        assert!(!ok(VID, PID_MK84_A, PAGE, USAGE, 63, 64, &[4], &[4]));
        assert!(!ok(VID, PID_MK84_B, PAGE, USAGE, 64, 64, &[4], &[4]));
        assert!(!ok(VID, PID_MK84_A, 0xFF1C, 0x0091, 64, 64, &[4], &[4]));
    }
}