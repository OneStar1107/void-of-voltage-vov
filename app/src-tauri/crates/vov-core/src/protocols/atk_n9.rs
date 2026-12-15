//! ATK N9 V2 PRO / Ultimate / ULTRA 2.4G dongles and wired versions.
//!
//! Facts: myfinder `engine/providers/atk_headset.py` and
//! `engine/upstream-protocols.md` (ATK HUB 3.2.31, Bolutek model; #1127, #1250,
//! #1814), Voltide `ATKN9V2UltimateProvider.cs` (captured Ultimate dongle), and
//! Wireless-Device-Battery-Monitor `atk_n9v2.rs` / `atk.rs`.
//!
//! Exact VID 0x373B; PIDs: 1261/1262 (N9 V2 Ultimate), 12D3/12D4 (PRO),
//! 12D5/12D6 (ULTRA); odd PIDs are wired USB, even PIDs are 2.4G dongles.
//! Collection FF90:0001, report id 0x55, Output 64 bytes, Input 22..=64 bytes
//! (actual reply must match the proven input length). Request is one 64-byte
//! frame `55 65 01 00...` sent on the interrupt OUT pipe. Reply `55 65 LL SS`:
//! SS = 02 discharging (1..=100%), 03 charging (1..=100%), 04 full (normalised
//! to 100% and charging=false), 1A headset gone/offline. `55 0A 01...` is also
//! a headset-off event, never a reading. 0% is never reported. No Feature
//! report, no init, EQ, lighting, pairing, reset or firmware command.

use super::{Error, Reading};

pub const ID: &str = "atk-n9";
pub const VID: u16 = 0x373B;
pub const PAGE: u16 = 0xFF90;
pub const USAGE: u16 = 0x0001;
pub const REPORT_ID: u8 = 0x55;
pub const CMD_GET_BATTERY: u8 = 0x65;
pub const TARGET_HEADSET: u8 = 0x01;
pub const OUTPUT_LEN: u16 = 64;
pub const MIN_INPUT_LEN: u16 = 22;
pub const MAX_INPUT_LEN: u16 = 64;
pub const MAX_REPORT_LEN: usize = 64;
pub const MIN_REPORT_LEN: usize = 22;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    pub conn: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { pid: 0x1261, name: "ATK N9 V2 Ultimate", conn: "usb" },
    Row { pid: 0x1262, name: "ATK N9 V2 Ultimate", conn: "rf" },
    Row { pid: 0x12D3, name: "ATK N9 V2 PRO", conn: "usb" },
    Row { pid: 0x12D4, name: "ATK N9 V2 PRO", conn: "rf" },
    Row { pid: 0x12D5, name: "ATK N9 V2 ULTRA", conn: "usb" },
    Row { pid: 0x12D6, name: "ATK N9 V2 ULTRA", conn: "rf" },
];

/// Exact PID, collection and report-size guard: Output is 64 bytes and Input
/// is 22..=64 bytes including the report id. PHANTOM 8K uses FF05:0001 and
/// FF82:0001 is the firmware collection, so neither is ever admitted here.
pub fn admit(
    vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16,
) -> Option<&'static Row> {
    if vid != VID || page != PAGE || usage != USAGE || output_len != OUTPUT_LEN {
        return None;
    }
    if !(MIN_INPUT_LEN..=MAX_INPUT_LEN).contains(&input_len) {
        return None;
    }
    ROWS.iter().find(|row| row.pid == pid)
}

/// Descriptor proof for report id 0x55: input declares only 0x55; output either
/// declares 0x55 with data caps or is the C-Media/Bolutek constant-only Output
/// 0x55 64-byte report (no output value caps, hence an empty id list).
pub fn descriptors_proven(input_ids: &[u8], output_ids: &[u8]) -> bool {
    input_ids == [REPORT_ID] && (output_ids.is_empty() || output_ids == [REPORT_ID])
}

/// The only query: report 0x55, command 0x65, target headset 0x01, zero-padded.
pub fn request() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = REPORT_ID;
    frame[1] = CMD_GET_BATTERY;
    frame[2] = TARGET_HEADSET;
    frame
}

/// Whether a frame explicitly says the headset is off/disconnected. Length
/// bounds match the documented Input 22..=64 window.
pub fn no_reading_reply(reply: &[u8]) -> bool {
    (MIN_REPORT_LEN..=MAX_REPORT_LEN).contains(&reply.len())
        && reply[0] == REPORT_ID
        && ((reply[1] == CMD_GET_BATTERY && reply[3] == 0x1A)
            || reply.get(1..3) == Some(&[0x0A, 0x01]))
}

/// Decode a Bolutek reply. State 0x04 is the firmware's full state: Voltide
/// normalises it to 100% and not charging; the raw level byte is ignored there.
pub fn parse(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < MIN_REPORT_LEN {
        return Err(Error::short(reply.len(), MIN_REPORT_LEN));
    }
    if reply.len() > MAX_REPORT_LEN {
        return Err(Error::unexpected(format!("ATK N9 reply length {} != 22..=64", reply.len())));
    }
    if reply == request().as_slice() {
        return Err(Error::unexpected("ATK N9 request echoed back"));
    }
    if reply[0] != REPORT_ID || reply[1] != CMD_GET_BATTERY {
        return Err(Error::unexpected(format!(
            "not an ATK N9 55 65 reply ({:02X} {:02X})", reply[0], reply[1]
        )));
    }
    let raw_level = reply[2];
    match reply[3] {
        0x02 | 0x03 => {
            if raw_level == 0 || raw_level > 100 {
                return Err(Error::OutOfRange(raw_level as i64));
            }
            let charging = reply[3] == 0x03;
            Ok(Reading::new(
                raw_level,
                Some(charging),
                format!(
                    "ATK N9 FF90 55 65 reply: level {raw_level}% at byte 2, charging={charging} (state {:02X})",
                    reply[3]
                ),
            ))
        }
        0x04 => Ok(Reading::new(
            100,
            Some(false),
            format!(
                "ATK N9 FF90 55 65 reply: state 04 (full) normalised to 100%, not charging (raw level byte {raw_level} ignored)"
            ),
        )),
        0x1A => Err(Error::no_reading("ATK N9 headset gone/offline (state 0x1A)".to_string())),
        state => Err(Error::unexpected(format!("ATK N9 charging state {state:02X} not 02/03/04/1A"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(level: u8, state: u8, len: usize) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[0] = REPORT_ID;
        r[1] = CMD_GET_BATTERY;
        r[2] = level;
        r[3] = state;
        r
    }

    #[test]
    fn six_exact_pids_and_collection_are_the_only_admitted_rows() {
        assert_eq!(ROWS.len(), 6);
        for (pid, name, conn) in [
            (0x1261, "ATK N9 V2 Ultimate", "usb"), (0x1262, "ATK N9 V2 Ultimate", "rf"),
            (0x12D3, "ATK N9 V2 PRO", "usb"), (0x12D4, "ATK N9 V2 PRO", "rf"),
            (0x12D5, "ATK N9 V2 ULTRA", "usb"), (0x12D6, "ATK N9 V2 ULTRA", "rf"),
        ] {
            for input_len in [22, 32, 64] {
                let row = admit(VID, pid, PAGE, USAGE, input_len, 64).unwrap();
                assert_eq!((row.name, row.conn), (name, conn));
            }
            assert!(admit(VID, pid, PAGE, USAGE, 21, 64).is_none());
            assert!(admit(VID, pid, PAGE, USAGE, 65, 64).is_none());
            assert!(admit(VID, pid, PAGE, USAGE, 64, 63).is_none());
            assert!(admit(VID, pid, PAGE, USAGE, 64, 65).is_none());
            assert!(admit(VID, pid, 0xFF82, USAGE, 64, 64).is_none());
            assert!(admit(VID, pid, PAGE, 0x0002, 64, 64).is_none());
            assert!(admit(VID, pid, 0xFF05, USAGE, 64, 64).is_none());
            assert!(admit(0x291D, pid, PAGE, USAGE, 64, 64).is_none());
        }
        assert!(admit(VID, 0x1204, PAGE, USAGE, 64, 64).is_none(), "initial N9 Ultra serial model is excluded");
        assert!(admit(VID, 0x1258, PAGE, USAGE, 64, 64).is_none());
        assert!(admit(VID, 0xFFFF, PAGE, USAGE, 64, 64).is_none(), "no wildcard PID");
        assert!(admit(VID, 0x12F5, 0xFF05, 0x0001, 64, 64).is_none());
    }

    #[test]
    fn request_and_descriptor_report_id_proof() {
        let q = request();
        assert_eq!(&q[..3], &[0x55, 0x65, 0x01]);
        assert_eq!(q.len(), 64);
        assert!(q[3..].iter().all(|b| *b == 0));
        assert!(descriptors_proven(&[0x55], &[0x55]));
        assert!(descriptors_proven(&[0x55], &[]), "constant-only output 0x55 is allowed");
        assert!(!descriptors_proven(&[], &[0x55]));
        assert!(!descriptors_proven(&[], &[]));
        assert!(!descriptors_proven(&[0x55, 0x65], &[0x55]));
        assert!(!descriptors_proven(&[0x65], &[0x55]));
        assert!(!descriptors_proven(&[0x55], &[0x55, 0x65]));
    }

    #[test]
    fn discharge_charge_and_full_follow_the_documented_bytes() {
        let r = parse(&reply(73, 0x02, 64)).unwrap();
        assert_eq!((r.battery, r.charging), (73, Some(false)));
        let r = parse(&reply(40, 0x03, 64)).unwrap();
        assert_eq!((r.battery, r.charging), (40, Some(true)));
        for raw_level in [0, 73, 100] {
            let r = parse(&reply(raw_level, 0x04, 64)).unwrap();
            assert_eq!((r.battery, r.charging), (100, Some(false)));
            assert!(r.note.contains("full"));
        }
        assert_eq!(parse(&reply(100, 0x02, 22)).unwrap().battery, 100);
        assert_eq!(parse(&reply(1, 0x03, 32)).unwrap().battery, 1);
    }

    #[test]
    fn offline_echo_short_long_and_invalid_states_never_become_battery() {
        for state in [0x00, 0x01, 0x05, 0x1A, 0xFF] {
            assert!(parse(&reply(50, state, 64)).is_err(), "state {state:02X}");
        }
        assert!(matches!(parse(&reply(50, 0x1A, 64)), Err(Error::NoReading(_))));
        assert!(parse(&reply(0, 0x02, 64)).is_err());
        assert!(parse(&reply(0, 0x03, 64)).is_err());
        assert!(parse(&reply(101, 0x02, 64)).is_err());
        assert!(parse(&reply(255, 0x03, 64)).is_err());
        assert!(parse(&reply(50, 0x02, 21)).is_err());
        assert!(parse(&reply(50, 0x02, 65)).is_err());
        assert!(parse(&reply(0, 0x04, 64)[..21]).is_err());
        assert!(parse(&request()).is_err(), "query echo");
        let mut wrong = reply(50, 0x02, 64);
        wrong[0] = 0x41;
        assert!(parse(&wrong).is_err());
        wrong = reply(50, 0x02, 64);
        wrong[1] = 0x64;
        assert!(parse(&wrong).is_err());
    }

    #[test]
    fn explicit_off_events_are_recognised_without_becoming_readings() {
        let gone = reply(0, 0x1A, 64);
        assert!(no_reading_reply(&gone));
        assert!(matches!(parse(&gone), Err(Error::NoReading(_))));
        let mut off = vec![0u8; 64];
        off[0] = 0x55; off[1] = 0x0A; off[2] = 0x01;
        assert!(no_reading_reply(&off));
        assert!(parse(&off).is_err());
        let mut reconnect = off.clone();
        reconnect[2] = 0;
        assert!(!no_reading_reply(&reconnect), "reconnect event is ignored, not a reading");
        assert!(parse(&reconnect).is_err());
        assert!(!no_reading_reply(&reply(50, 0x02, 64)));
        assert!(!no_reading_reply(&reply(50, 0x02, 21)));
        assert!(!no_reading_reply(&reply(50, 0x02, 65)));
    }
}
