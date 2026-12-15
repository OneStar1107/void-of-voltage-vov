//! HyperX Cloud Flight 2 (03F0:0AC1) passive push state machine — zero requests.
//!
//! Target collection: FF90:FF00, 64-byte input reports. The dongle pushes
//! state updates and a ~70 Hz 45 02 heartbeat; there is no query frame.
//! Protocol facts from protocol-expand-2026-12-15.md, brands-2026-12-15-a.md,
//! BatteryHub hyperx_flight2.rs and myfinder hyperx_flight2.py.

use super::Reading;

pub const VID: u16 = 0x03F0;
pub const PID: u16 = 0x0AC1;
pub const PAGE: u16 = 0xFF90;
pub const USAGE: u16 = 0xFF00;
pub const REPORT_LEN: usize = 64;
pub const NAME: &str = "HyperX Cloud Flight 2";

/// What one pushed frame changed in the passive state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Ignored,
    Heartbeat,
    /// FB 13 00 LL or 51 02 LL supplied a fresh battery level.
    Level,
    /// FB 09 00/01 supplied cable-unplugged/plugged.
    Charging(bool),
    /// FB 0A 00/01 supplied headset off/on.
    Power(bool),
}

/// Exact passive collection admission: no request is possible without the
/// vendor page/usage and a complete 64-byte input report.
pub fn eligible(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
) -> bool {
    vid == VID && pid == PID && page == PAGE && usage == USAGE && input_len as usize >= REPORT_LEN
}

/// State reconstructed only from pushed input reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    level: Option<u8>,
    charging: Option<bool>,
    off: bool,
}

impl State {
    /// Fold one input report. Invalid/truncated frames and the high-rate
    /// heartbeat leave the state untouched. BB 13's byte 4 is a charge stage,
    /// not a charging flag, and is deliberately ignored.
    pub fn apply(&mut self, buf: &[u8]) -> Change {
        if buf.len() >= 2 && buf[0] == 0x45 && buf[1] == 0x02 {
            return Change::Heartbeat;
        }
        if buf.len() >= 4 && buf[0] == 0xFB && buf[1] == 0x13 && buf[2] == 0x00 {
            let level = buf[3];
            if level <= 100 {
                self.level = Some(level);
                self.off = false;
                return Change::Level;
            }
            return Change::Ignored;
        }
        if buf.len() >= 3 && buf[0] == 0x51 && buf[1] == 0x02 {
            let level = buf[2];
            if level <= 100 {
                self.level = Some(level);
                self.off = false;
                return Change::Level;
            }
            return Change::Ignored;
        }
        if buf.len() >= 3 && buf[0] == 0xFB && buf[1] == 0x09 && (buf[2] == 0 || buf[2] == 1) {
            let charging = buf[2] == 1;
            self.charging = Some(charging);
            return Change::Charging(charging);
        }
        if buf.len() >= 3 && buf[0] == 0xFB && buf[1] == 0x0A && (buf[2] == 0 || buf[2] == 1) {
            if buf[2] == 0 {
                self.off = true;
                self.level = None;
                self.charging = None;
                return Change::Power(false);
            }
            self.off = false;
            return Change::Power(true);
        }
        Change::Ignored
    }

    /// Only a live, powered-on state with an actually pushed level produces a
    /// Reading. An off event clears the cached level so no old percentage is
    /// resurrected when the headset later powers on before its next level frame.
    pub fn reading(&self) -> Option<Reading> {
        if self.off {
            return None;
        }
        let level = self.level?;
        Some(Reading::new(
            level,
            self.charging,
            format!(
                "HyperX Cloud Flight 2 pushed state: level {}% (FB 13 00 / 51 02), charge {:?}",
                level, self.charging
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admission_requires_the_exact_vendor_collection_and_64_byte_input() {
        assert!(eligible(VID, PID, PAGE, USAGE, 64));
        assert!(eligible(VID, PID, PAGE, USAGE, 65));
        assert!(!eligible(VID, PID, PAGE, USAGE, 63));
        assert!(!eligible(VID, PID, PAGE, 0x0001, 64));
        assert!(!eligible(VID, PID, 0xFF43, USAGE, 64));
        assert!(!eligible(VID, 0x098D, PAGE, USAGE, 64));
    }

    #[test]
    fn fb13_and_51_02_supply_the_level_and_heartbeats_are_ignored() {
        let mut state = State::default();
        assert_eq!(state.reading(), None);
        let mut beat = vec![0u8; 64];
        beat[0] = 0x45;
        beat[1] = 0x02;
        assert_eq!(state.apply(&beat), Change::Heartbeat);
        assert_eq!(state.reading(), None, "a heartbeat is not a battery frame");

        let mut frame = vec![0u8; 64];
        frame[0] = 0xFB;
        frame[1] = 0x13;
        frame[2] = 0x00;
        frame[3] = 64;
        frame[4] = 0xAA; // charge stage, not a charging flag
        assert_eq!(state.apply(&frame), Change::Level);
        let reading = state.reading().expect("level from FB 13");
        assert_eq!(reading.battery, 64);
        assert_eq!(reading.charging, None);

        let connect = vec![0x51, 0x02, 37, 0, 0];
        assert_eq!(state.apply(&connect), Change::Level);
        assert_eq!(state.reading().unwrap().battery, 37);
        assert_eq!(state.reading().unwrap().charging, None);
    }

    #[test]
    fn charging_and_power_events_fold_into_the_same_reading() {
        let mut state = State::default();
        let mut level = vec![0u8; 64];
        level[0] = 0xFB;
        level[1] = 0x13;
        level[3] = 58;
        state.apply(&level);
        assert_eq!(state.apply(&[0xFB, 0x09, 0x01]), Change::Charging(true));
        let reading = state.reading().unwrap();
        assert_eq!(reading.battery, 58);
        assert_eq!(reading.charging, Some(true));
        assert_eq!(state.apply(&[0xFB, 0x09, 0x00]), Change::Charging(false));
        assert_eq!(state.reading().unwrap().charging, Some(false));
        assert_eq!(state.apply(&[0xFB, 0x09, 0x02]), Change::Ignored);
        assert_eq!(state.reading().unwrap().charging, Some(false));

        assert_eq!(state.apply(&[0xFB, 0x0A, 0x00]), Change::Power(false));
        assert_eq!(state.reading(), None, "off must not republish a cached percentage");
        assert_eq!(state.apply(&[0xFB, 0x0A, 0x01]), Change::Power(true));
        assert_eq!(state.reading(), None, "power-on without a level frame is still unknown");
        state.apply(&level);
        assert_eq!(state.reading().unwrap().battery, 58);
    }

    #[test]
    fn invalid_truncated_and_stray_frames_never_invent_a_level() {
        let mut state = State::default();
        for frame in [
            &[0xFB, 0x13, 0x00][..],
            &[0xFB, 0x13, 0x01, 50][..],
            &[0xFB, 0x13, 0x00, 101][..],
            &[0x51, 0x02][..],
            &[0x51, 0x02, 101][..],
            &[0xFB, 0x0A, 0x02][..],
            &[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06][..],
        ] {
            assert_eq!(state.apply(frame), Change::Ignored, "frame {frame:02X?}");
            assert_eq!(state.reading(), None);
        }
    }
}
