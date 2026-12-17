//! Xiaomi Gaming Mouse 2 (2717:5110 wired / 2717:5111 2.4G receiver).
//! Public protocol facts: vendor HID collection FFEF (usage 0x0001/0x0000),
//! 64-byte Feature report 0x05. Request 05 01 16 00..; reply starts
//! 05 01 16 <xx> <charge> <percent>, charge 1/3 = discharging, 2/4 = charging.
//!
//! Xiaomi Mi Mouse 4 Pro (2717:50FC 2.4G receiver): interface MI_02, vendor
//! collection FF03:0000, unnumbered 32-byte Input/Output payload. Windows
//! counts the Report-ID 0 slot, so the descriptor's InputReportByteLength and
//! OutputReportByteLength are both 33. Request payload starts `00 16`; reply
//! payload starts `00 16 02 01 <level>`. Level 0 = mouse off/asleep (no level);
//! the protocol carries no charging state.
use super::Reading;

pub const ID: &str = "xiaomi";
pub const VID: u16 = 0x2717;
pub const PID_GAMING2_WIRED: u16 = 0x5110;
pub const PID_GAMING2_RF: u16 = 0x5111;
pub const PAGE: u16 = 0xFFEF;
pub const NAME_ZH: &str = "小米电竞鼠标 2";
pub const NAME_EN: &str = "Xiaomi Gaming Mouse 2";

// Xiaomi Mi Mouse 4 Pro (2.4G receiver, interface MI_02, vendor FF03:0000).
pub const PID_MOUSE4PRO: u16 = 0x50FC;
pub const MOUSE4PRO_PAGE: u16 = 0xFF03;
pub const MOUSE4PRO_USAGE: u16 = 0x0000;
pub const MOUSE4PRO_INTERFACE: u8 = 2;
/// 32-byte unnumbered payload + the Windows Report-ID 0 slot.
pub const MOUSE4PRO_REPORT_LEN: u16 = 33;
pub const MOUSE4PRO_PAYLOAD_LEN: usize = 32;
pub const NAME_ZH_MOUSE4PRO: &str = "小米 Mi Mouse 4 Pro";
pub const NAME_EN_MOUSE4PRO: &str = "Xiaomi Mi Mouse 4 Pro";
const MOUSE4PRO_CMD_BATTERY: u8 = 0x16;

pub fn is_gaming2(pid: u16) -> bool { pid == PID_GAMING2_WIRED || pid == PID_GAMING2_RF }

/// Official web G-HUB maps 2717:5110 (wired) to payload prefix 0x00 and
/// 2717:5111 (2.4G receiver) to 0x01; the feature reply carries the same
/// prefix in byte 1 (not a constant 0x01 for both product ids).
pub fn gaming2_prefix(pid: u16) -> u8 {
    if pid == PID_GAMING2_WIRED { 0x00 } else { 0x01 }
}

pub fn feature_request(pid: u16) -> Vec<u8> {
    let mut frame = vec![0u8; 64];
    frame[0] = 0x05; frame[1] = gaming2_prefix(pid); frame[2] = 0x16;
    frame
}

pub fn parse_reply(pid: u16, reply: &[u8]) -> Option<Reading> {
    let prefix = gaming2_prefix(pid);
    if reply.len() < 6 || reply[0] != 0x05 || reply[1] != prefix || reply[2] != 0x16 { return None; }
    let status = reply[4];
    let level = reply[5];
    if level > 100 || !(1..=4).contains(&status) { return None; }
    let charging = matches!(status, 2 | 4);
    Some(Reading::new(level, Some(charging), format!("Xiaomi Feature 05 {prefix:02x} 16 level {level}% status {status}")))
}

/// Strict admission gate for the Mi Mouse 4 Pro vendor collection.
///
/// Requiring the exact 33/33-byte lengths is Windows' view of the reference
/// provider's `REPORT_LEN = 33` (32-byte unnumbered payload + Report-ID 0
/// slot, the same convention as VOV's unnumbered 65-byte collections).
/// Report IDs, when the OS supplies caps, must all be 0; an empty list means
/// the OS could not supply caps and is not evidence of a numbered report.
pub fn mouse4pro_is_candidate(
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    interface: Option<u8>,
    input_len: u16,
    output_len: u16,
    input_report_ids: &[u8],
    output_report_ids: &[u8],
) -> bool {
    vid == VID
        && pid == PID_MOUSE4PRO
        && usage_page == MOUSE4PRO_PAGE
        && usage == MOUSE4PRO_USAGE
        && interface == Some(MOUSE4PRO_INTERFACE)
        && input_len == MOUSE4PRO_REPORT_LEN
        && output_len == MOUSE4PRO_REPORT_LEN
        && input_report_ids.iter().all(|id| *id == 0)
        && output_report_ids.iter().all(|id| *id == 0)
}

/// Build the only 4 Pro frame sent: Windows Report-ID 0 slot followed by the
/// 32-byte unnumbered payload `00 16 00..` (reference `QUERY = 00 00 16` +
/// 30 zero bytes, the first zero being the Windows ID slot).
pub fn mouse4pro_query() -> [u8; MOUSE4PRO_REPORT_LEN as usize] {
    let mut frame = [0u8; MOUSE4PRO_REPORT_LEN as usize];
    // frame[0] is the report ID; payload[0] is 0x00 and payload[1] is 0x16.
    frame[2] = MOUSE4PRO_CMD_BATTERY;
    frame
}

/// Parse a Mi Mouse 4 Pro battery reply.
///
/// Accepts the 32-byte hidapi-style payload `00 16 02 01 <level> ..` or the
/// 33-byte Windows ReadFile buffer carrying a leading Report-ID 0 slot. A
/// non-zero report ID, any other length, the query echoed back, a wrong
/// prefix, and levels outside 1..=100 are refused. Level 0 means off/asleep
/// and never becomes 0%. Charging is always `None` (no charge bit exists).
pub fn parse_battery4pro(reply: &[u8]) -> Option<Reading> {
    let payload: &[u8] = if reply.len() == MOUSE4PRO_PAYLOAD_LEN {
        reply
    } else if reply.len() == MOUSE4PRO_REPORT_LEN as usize && reply[0] == 0 {
        &reply[1..]
    } else {
        return None;
    };
    if payload == &mouse4pro_query()[1..] {
        return None;
    }
    if payload[0] != 0x00
        || payload[1] != MOUSE4PRO_CMD_BATTERY
        || payload[2] != 0x02
        || payload[3] != 0x01
    {
        return None;
    }
    let level = payload[4];
    if !(1..=100).contains(&level) {
        return None;
    }
    Some(Reading::without_charge(
        level,
        format!("Xiaomi Mi Mouse 4 Pro reply: level {level}% at payload byte 4; charging unknown"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parses_discharging_and_charging() {
        let mut r = vec![0u8; 64]; r[0]=5; r[1]=1; r[2]=0x16; r[3]=3; r[4]=1; r[5]=72;
        let a = parse_reply(PID_GAMING2_RF, &r).unwrap(); assert_eq!(a.battery, 72); assert_eq!(a.charging, Some(false));
        r[4]=2; r[5]=88; let b = parse_reply(PID_GAMING2_RF, &r).unwrap(); assert_eq!(b.battery, 88); assert_eq!(b.charging, Some(true));
        // Wired 5110 uses prefix 0x00 in both request and reply.
        let wired_req = feature_request(PID_GAMING2_WIRED);
        assert_eq!(&wired_req[..3], &[0x05, 0x00, 0x16]);
        assert_eq!(&feature_request(PID_GAMING2_RF)[..3], &[0x05, 0x01, 0x16]);
        r[1] = 0; r[4] = 1; r[5] = 55;
        let w = parse_reply(PID_GAMING2_WIRED, &r).unwrap(); assert_eq!(w.battery, 55);
        assert!(parse_reply(PID_GAMING2_RF, &r).is_none(), "receiver path must reject the wired-prefix reply");
        r[1] = 1;
        assert!(parse_reply(PID_GAMING2_WIRED, &r).is_none(), "wired path must reject the receiver-prefix reply");
    }
    #[test] fn rejects_bad_frames() { let mut r=vec![0u8;64]; assert!(parse_reply(PID_GAMING2_RF, &r).is_none()); r[0]=5; r[1]=1; r[2]=0x16; r[4]=1; r[5]=101; assert!(parse_reply(PID_GAMING2_RF, &r).is_none()); }

    fn mouse4pro_payload(level: u8) -> Vec<u8> {
        let mut payload = vec![0u8; MOUSE4PRO_PAYLOAD_LEN];
        payload[0] = 0x00;
        payload[1] = MOUSE4PRO_CMD_BATTERY;
        payload[2] = 0x02;
        payload[3] = 0x01;
        payload[4] = level;
        payload
    }

    fn mouse4pro_windows_frame(level: u8) -> Vec<u8> {
        let mut frame = vec![0u8; MOUSE4PRO_REPORT_LEN as usize];
        frame[1..].copy_from_slice(&mouse4pro_payload(level));
        frame
    }

    #[test]
    fn mouse4pro_query_is_report_id_zero_and_the_00_16_payload() {
        let query = mouse4pro_query();
        assert_eq!(query.len(), 33);
        assert_eq!(&query[..3], &[0x00, 0x00, 0x16]);
        assert_eq!(&query[1..], &[0x00, 0x16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(query[3..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn mouse4pro_accepts_every_level_from_1_through_100() {
        for level in 1..=100u8 {
            for frame in [mouse4pro_payload(level), mouse4pro_windows_frame(level)] {
                let reading = parse_battery4pro(&frame).expect("valid 4 Pro frame");
                assert_eq!(reading.battery, level);
                assert_eq!(reading.charging, None, "protocol has no charge field");
                assert!(!reading.on_power);
            }
        }
    }

    #[test]
    fn mouse4pro_rejects_level_zero_and_levels_above_100() {
        for level in [0u8, 101, 255] {
            assert!(parse_battery4pro(&mouse4pro_payload(level)).is_none(), "level {level}");
            assert!(parse_battery4pro(&mouse4pro_windows_frame(level)).is_none(), "level {level} windows");
        }
    }

    #[test]
    fn mouse4pro_rejects_the_query_echo() {
        let query = mouse4pro_query();
        assert!(parse_battery4pro(&query).is_none(), "33-byte Windows echo");
        assert!(parse_battery4pro(&query[1..]).is_none(), "32-byte payload echo");
    }

    #[test]
    fn mouse4pro_rejects_wrong_prefix_or_non_zero_report_id() {
        for index in 0..4 {
            let mut payload = mouse4pro_payload(64);
            payload[index] ^= 0x01;
            assert!(parse_battery4pro(&payload).is_none(), "bad prefix byte {index}");
        }
        assert!(parse_battery4pro(&mouse4pro_payload(64)).is_some(), "control frame still valid");
        let mut wrong_id = mouse4pro_windows_frame(64);
        wrong_id[0] = 1;
        assert!(parse_battery4pro(&wrong_id).is_none(), "report ID 1 is not this report");
        assert!(parse_battery4pro(&[0u8; MOUSE4PRO_PAYLOAD_LEN]).is_none());
    }

    #[test]
    fn mouse4pro_rejects_short_and_overlong_frames() {
        assert!(parse_battery4pro(&[]).is_none());
        for len in [1usize, 4, 5, 31] {
            assert!(parse_battery4pro(&mouse4pro_payload(50)[..len]).is_none(), "short frame of {len}");
        }
        let mut overlong = mouse4pro_windows_frame(50);
        overlong.push(0);
        assert!(parse_battery4pro(&overlong).is_none(), "34 bytes is not a valid report");
        let mut overlong_payload = vec![0u8; 64];
        overlong_payload[1..33].copy_from_slice(&mouse4pro_payload(50));
        assert!(parse_battery4pro(&overlong_payload).is_none(), "64 bytes is not this report");
    }

    #[test]
    fn mouse4pro_gate_requires_exact_pid_interface_usage_and_33_byte_unnumbered_io() {
        fn gate(
            pid: u16,
            page: u16,
            usage: u16,
            interface: Option<u8>,
            input_len: u16,
            output_len: u16,
            input_ids: &[u8],
            output_ids: &[u8],
        ) -> bool {
            mouse4pro_is_candidate(
                VID, pid, page, usage, interface, input_len, output_len, input_ids, output_ids,
            )
        }
        assert!(gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[0], &[0]));
        assert!(gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[], &[]));
        assert!(!mouse4pro_is_candidate(
            0x2718, PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[0], &[0]
        ), "wrong VID");
        for pid in [PID_GAMING2_WIRED, PID_GAMING2_RF, 0x50FD, 0x0000] {
            assert!(!gate(pid, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[0], &[0]), "wrong PID {pid:04X}");
        }
        for interface in [None, Some(0), Some(1), Some(3), Some(0x02)] {
            let expected = interface == Some(2);
            assert_eq!(
                gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, interface, 33, 33, &[0], &[0]),
                expected,
                "interface {interface:?}"
            );
        }
        for (page, usage) in [(0xFFEF, 0x0000), (0xFF03, 0x0001), (0xFF03, 0x0002), (0x0000, 0x0000)] {
            assert!(!gate(PID_MOUSE4PRO, page, usage, Some(2), 33, 33, &[0], &[0]), "wrong usage {page:04X}:{usage:04X}");
        }
        for (input_len, output_len) in [(32, 33), (33, 32), (32, 32), (33, 34), (34, 33), (64, 33)] {
            assert!(!gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), input_len, output_len, &[0], &[0]), "wrong lengths {input_len}/{output_len}");
        }
        assert!(!gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[1], &[0]));
        assert!(!gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[0], &[1]));
        assert!(!gate(PID_MOUSE4PRO, MOUSE4PRO_PAGE, MOUSE4PRO_USAGE, Some(2), 33, 33, &[0, 1], &[0]));
    }
}
