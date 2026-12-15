//! Sony DualSense, DualSense Edge and DualShock 4 passive battery parsing.
//!
//! Protocol facts follow Linux's hid-playstation report layout, independently
//! rechecked against the local myfinder and Octans references:
//! - DualSense (054C:0CE6) and DualSense Edge (054C:0DF2):
//!   USB input report 0x01 (64 B) carries status[0] at raw[53]; a full Bluetooth
//!   input report 0x31 (78 B) carries it at raw[54] and ends with an IEEE
//!   CRC32 (seed 0xA1) over the first 74 bytes. The low nibble is the capacity
//!   step 0..10 -> min(step * 10 + 5, 100); the high nibble is 0 discharging,
//!   1 charging, 2 full (100%, not charging). Any other state is rejected.
//! - DualShock 4 (054C:05C4 and 054C:09CC):
//!   USB input report 0x01 (64 B) carries status[0] at raw[30]; a full
//!   Bluetooth input report 0x11 (78 B, same CRC32) carries it at raw[32].
//!   Bit 4 says a cable is attached; the low nibble is the step. With a cable
//!   0..9 -> step * 10 + 5 (charging), 10 -> 100% (charging), 11 -> 100% (full,
//!   not charging). Without a cable 0..9 -> step * 10 + 5, 10 -> 100%; all
//!   other values are rejected.
//!
//! Receive-only: this protocol has no output report and no Feature report.
//! Bluetooth reports are consumed only when the controller already sends the
//! full report; this module never asks it to switch report mode.

use super::{Error, Reading};

pub const ID: &str = "sony-gamepad";
pub const VID_SONY: u16 = 0x054C;
pub const PID_DUALSENSE: u16 = 0x0CE6;
pub const PID_DUALSENSE_EDGE: u16 = 0x0DF2;
pub const PID_DUALSHOCK4: u16 = 0x05C4;
pub const PID_DUALSHOCK4_V2: u16 = 0x09CC;
pub const PAGE_GAMEPAD: u16 = 0x0001;
pub const USAGE_GAMEPAD: u16 = 0x0005;

pub const USB_REPORT_ID: u8 = 0x01;
pub const USB_REPORT_BYTES: usize = 64;
pub const DS_BT_REPORT_ID: u8 = 0x31;
pub const DS4_BT_REPORT_ID: u8 = 0x11;
pub const BT_REPORT_BYTES: usize = 78;
pub const PS_CRC32_SEED: u8 = 0xA1;
/// The passive reader opens a read-only handle for at most this long.
pub const READ_WINDOW_MS: u64 = 250;

/// Which HID transport the collection belongs to. These four product ids only
/// exist as a wired USB device or a Bluetooth HID device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Usb,
    Bluetooth,
}

impl Link {
    pub fn label(self) -> &'static str {
        match self {
            Link::Usb => "USB",
            Link::Bluetooth => "Bluetooth",
        }
    }
}

/// The three battery layouts share names and report selectors per model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    DualSense,
    DualSenseEdge,
    DualShock4,
}

impl Model {
    pub fn from_pid(pid: u16) -> Option<Self> {
        match pid {
            PID_DUALSENSE => Some(Model::DualSense),
            PID_DUALSENSE_EDGE => Some(Model::DualSenseEdge),
            PID_DUALSHOCK4 | PID_DUALSHOCK4_V2 => Some(Model::DualShock4),
            _ => None,
        }
    }

    /// Display names, kept within the 32-character schema limit.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Model::DualSense => ("索尼 DualSense 手柄", "Sony DualSense"),
            Model::DualSenseEdge => ("索尼 DualSense Edge", "Sony DualSense Edge"),
            Model::DualShock4 => ("索尼 DualShock 4", "Sony DualShock 4"),
        }
    }

    /// Short ASCII model name for diagnostics.
    pub fn label(self) -> &'static str {
        match self {
            Model::DualSense => "DualSense",
            Model::DualSenseEdge => "DualSense Edge",
            Model::DualShock4 => "DualShock 4",
        }
    }

    fn is_dualsense(self) -> bool {
        matches!(self, Model::DualSense | Model::DualSenseEdge)
    }
}

/// Admission gate: vendor/product id, top-level gamepad collection and known PID.
pub fn matches(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    vid == VID_SONY
        && Model::from_pid(pid).is_some()
        && usage_page == PAGE_GAMEPAD
        && usage == USAGE_GAMEPAD
}

/// Bluetooth HID collections on Windows carry the Bluetooth HID service GUID
/// (or a BTH* enumeration segment); wired collections are the remaining case.
/// Only called after [matches] accepted one of the four Sony controller PIDs.
pub fn link_from_path(path: &str) -> Link {
    let lower = path.to_ascii_lowercase();
    let bluetooth = lower.contains("bthenum")
        || lower.contains("bthledevice")
        || lower.contains("00001124-0000-1000-8000-00805f9b34fb")
        || lower.contains("00001812-0000-1000-8000-00805f9b34fb");
    if bluetooth {
        Link::Bluetooth
    } else {
        Link::Usb
    }
}

/// The report id and fixed report length that carry the battery status.
pub fn expected_report(model: Model, link: Link) -> (u8, usize) {
    match link {
        Link::Usb => (USB_REPORT_ID, USB_REPORT_BYTES),
        Link::Bluetooth => (
            if model.is_dualsense() {
                DS_BT_REPORT_ID
            } else {
                DS4_BT_REPORT_ID
            },
            BT_REPORT_BYTES,
        ),
    }
}

/// Whether the advertised input report length can hold the full report.
/// Windows may pad a numbered Bluetooth report up to its collection length;
/// a minimal Bluetooth notification (for example 10 bytes) cannot carry it.
pub fn can_read(model: Model, link: Link, input_len: u16) -> bool {
    let (_, report_len) = expected_report(model, link);
    match link {
        Link::Usb => input_len as usize == report_len,
        Link::Bluetooth => input_len as usize >= report_len,
    }
}

/// Standard reflected IEEE CRC32 (polynomial 0xEDB88320).
fn crc32_bytes(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn valid_bt_crc(frame: &[u8]) -> bool {
    if frame.len() != BT_REPORT_BYTES {
        return false;
    }
    let expected = u32::from_le_bytes([frame[74], frame[75], frame[76], frame[77]]);
    let mut input = Vec::with_capacity(75);
    input.push(PS_CRC32_SEED);
    input.extend_from_slice(&frame[..74]);
    crc32_bytes(&input) == expected
}

/// Parse one complete battery input report. `raw` starts with the report id,
/// exactly as ReadFile returns it. A trailing-padded Bluetooth report is
/// accepted only when every byte after the 78-byte report is zero.
pub fn parse(model: Model, link: Link, raw: &[u8]) -> Result<Reading, Error> {
    let (report_id, report_len) = expected_report(model, link);
    let status_at = match (model.is_dualsense(), link) {
        (true, Link::Usb) => 53usize,
        (true, Link::Bluetooth) => 54usize,
        (false, Link::Usb) => 30usize,
        (false, Link::Bluetooth) => 32usize,
    };
    if raw.len() < report_len {
        return Err(Error::short(raw.len(), report_len));
    }
    if link == Link::Usb && raw.len() != report_len {
        return Err(Error::unexpected(format!(
            "{} USB report is {} bytes, expected {report_len}",
            model.label(),
            raw.len()
        )));
    }
    if link == Link::Bluetooth {
        if raw.len() > report_len && raw[report_len..].iter().any(|byte| *byte != 0) {
            return Err(Error::unexpected(format!(
                "{} Bluetooth report has non-zero bytes after the {report_len}-byte report",
                model.label()
            )));
        }
        if !valid_bt_crc(&raw[..report_len]) {
            return Err(Error::unexpected(format!(
                "{} Bluetooth report failed the IEEE CRC32 check (seed 0xA1)",
                model.label()
            )));
        }
    }
    if raw[0] != report_id {
        return Err(Error::unexpected(format!(
            "{} {} report id 0x{:02X} is not 0x{report_id:02X}",
            model.label(),
            link.label(),
            raw[0]
        )));
    }

    let status = raw[status_at];
    let step = status & 0x0F;
    let state = (status >> 4) & 0x0F;
    let (percent, charging, detail) = if model.is_dualsense() {
        match state {
            0 | 1 => {
                if step > 10 {
                    return Err(Error::unexpected(format!(
                        "{} status byte 0x{status:02X} has capacity step {step} above 10",
                        model.label()
                    )));
                }
                let percent = (step as i32 * 10 + 5).min(100);
                let charging = state == 1;
                (percent, charging, format!("state {state}, step {step}"))
            }
            2 => (100, false, format!("state 2 (full), step {step}")),
            other => {
                return Err(Error::unexpected(format!(
                    "{} status byte 0x{status:02X} carries error/unknown state 0x{other:X}, not a battery level",
                    model.label()
                )));
            }
        }
    } else {
        let cable = status & 0x10 != 0;
        let (percent, charging) = if cable {
            match step {
                0..=9 => (step as i32 * 10 + 5, true),
                10 => (100, true),
                11 => (100, false),
                other => {
                    return Err(Error::unexpected(format!(
                        "{} status byte 0x{status:02X} has undocumented cable step {other}",
                        model.label()
                    )));
                }
            }
        } else {
            match step {
                0..=9 => (step as i32 * 10 + 5, false),
                10 => (100, false),
                other => {
                    return Err(Error::unexpected(format!(
                        "{} status byte 0x{status:02X} has undocumented battery step {other} without a cable",
                        model.label()
                    )));
                }
            }
        };
        (
            percent,
            charging,
            format!("cable {cable}, step {step}"),
        )
    };

    let percent = percent.clamp(0, 100) as u8;
    let note = format!(
        "Sony {} {} report 0x{report_id:02X} status=0x{status:02X} at raw[{status_at}] ({detail}) -> {}% (10% steps, charge={charging})",
        model.label(),
        link.label(),
        percent
    );
    Ok(Reading::new(percent, Some(charging), note))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ds_usb(state: u8, cap: u8) -> Vec<u8> {
        let mut frame = vec![0u8; USB_REPORT_BYTES];
        frame[0] = USB_REPORT_ID;
        frame[53] = ((state & 0x0F) << 4) | (cap & 0x0F);
        frame
    }

    fn ds4_usb(cap: u8, cable: bool) -> Vec<u8> {
        let mut frame = vec![0u8; USB_REPORT_BYTES];
        frame[0] = USB_REPORT_ID;
        frame[30] = (if cable { 0x10 } else { 0 }) | (cap & 0x0F);
        frame
    }

    fn bt_frame(report_id: u8, status_at: usize, state: u8, cap: u8, cable: bool) -> Vec<u8> {
        let mut frame = vec![0u8; 74];
        frame[0] = report_id;
        frame[status_at] = ((state & 0x0F) << 4) | (cap & 0x0F) | (if cable { 0x10 } else { 0 });
        let mut crc_input = vec![PS_CRC32_SEED];
        crc_input.extend_from_slice(&frame);
        let crc = crc32_bytes(&crc_input);
        frame.extend_from_slice(&crc.to_le_bytes());
        frame
    }

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32_bytes(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn dualsense_usb_steps_and_charge_states_decode() {
        let r = parse(Model::DualSense, Link::Usb, &ds_usb(0, 7)).unwrap();
        assert_eq!(r.battery, 75);
        assert_eq!(r.charging, Some(false));
        let r = parse(Model::DualSense, Link::Usb, &ds_usb(1, 10)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(true));
        let r = parse(Model::DualSense, Link::Usb, &ds_usb(2, 0)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(false), "full is on power but no longer charging");
        let r = parse(Model::DualSenseEdge, Link::Usb, &ds_usb(0, 0)).unwrap();
        assert_eq!(r.battery, 5, "step 0 is the documented 5% floor, never 0%");
        assert_eq!(r.charging, Some(false));
        assert!(r.note.contains("DualSense Edge"));
        assert!(r.note.contains("raw[53]"));
    }

    #[test]
    fn dualsense_rejects_error_states_bad_steps_and_wrong_lengths() {
        assert!(parse(Model::DualSense, Link::Usb, &ds_usb(0xA, 5)).is_err());
        assert!(parse(Model::DualSense, Link::Usb, &ds_usb(0xF, 5)).is_err());
        assert!(parse(Model::DualSense, Link::Usb, &ds_usb(0, 11)).is_err());
        assert!(parse(Model::DualSense, Link::Usb, &ds_usb(1, 12)).is_err());
        let mut short = ds_usb(0, 7);
        short.truncate(63);
        assert!(matches!(parse(Model::DualSense, Link::Usb, &short), Err(Error::ShortReport { .. })));
        let mut long = ds_usb(0, 7);
        long.push(0);
        assert!(parse(Model::DualSense, Link::Usb, &long).is_err());
        let mut wrong_id = ds_usb(0, 7);
        wrong_id[0] = 0x02;
        assert!(parse(Model::DualSense, Link::Usb, &wrong_id).is_err());
    }

    #[test]
    fn dualsense_bluetooth_needs_full_report_and_valid_crc() {
        // Frame with status 0x15 (state 1 = charging, step 5): CRC bytes A7 2A D0 D7.
        let mut frame = bt_frame(DS_BT_REPORT_ID, 54, 1, 5, false);
        assert_eq!(frame[54], 0x15);
        assert_eq!(&frame[74..], &[0xA7, 0x2A, 0xD0, 0xD7]);
        let r = parse(Model::DualSense, Link::Bluetooth, &frame).unwrap();
        assert_eq!(r.battery, 55);
        assert_eq!(r.charging, Some(true));
        assert!(r.note.contains("raw[54]"));
        assert!(r.note.contains("Bluetooth"));

        // Windows may zero-pad up to InputReportByteLength; dirty padding is rejected.
        let mut padded = frame.clone();
        padded.extend(std::iter::repeat(0).take(260));
        assert_eq!(parse(Model::DualSense, Link::Bluetooth, &padded).unwrap().battery, 55);
        let mut dirty = padded.clone();
        dirty[100] = 0x01;
        assert!(parse(Model::DualSense, Link::Bluetooth, &dirty).is_err());

        let mut bad_crc = frame.clone();
        bad_crc[75] ^= 0xFF;
        assert!(parse(Model::DualSense, Link::Bluetooth, &bad_crc).is_err());

        let mut wrong_id = frame.clone();
        wrong_id[0] = USB_REPORT_ID;
        assert!(parse(Model::DualSense, Link::Bluetooth, &wrong_id).is_err());

        // Minimal 10-byte Bluetooth notification (report 0x01) never carries battery.
        let minimal = [0x01u8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(matches!(
            parse(Model::DualSense, Link::Bluetooth, &minimal),
            Err(Error::ShortReport { got: 10, need: 78 })
        ));
        assert_eq!(frame.len(), 78);
        frame.truncate(77);
        assert!(parse(Model::DualSense, Link::Bluetooth, &frame).is_err());
    }

    #[test]
    fn dualshock4_usb_cable_and_capacity_states_decode() {
        let r = parse(Model::DualShock4, Link::Usb, &ds4_usb(8, false)).unwrap();
        assert_eq!((r.battery, r.charging), (85, Some(false)));
        let r = parse(Model::DualShock4, Link::Usb, &ds4_usb(0, true)).unwrap();
        assert_eq!((r.battery, r.charging), (5, Some(true)));
        let r = parse(Model::DualShock4, Link::Usb, &ds4_usb(10, true)).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(true)));
        let r = parse(Model::DualShock4, Link::Usb, &ds4_usb(11, true)).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(false)));
        let r = parse(Model::DualShock4, Link::Usb, &ds4_usb(10, false)).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(false)));
        assert!(r.note.contains("raw[30]"));
        assert!(parse(Model::DualShock4, Link::Usb, &ds4_usb(11, false)).is_err());
        assert!(parse(Model::DualShock4, Link::Usb, &ds4_usb(14, true)).is_err());
        assert!(parse(Model::DualShock4, Link::Usb, &ds4_usb(15, false)).is_err());
        assert!(parse(Model::DualShock4, Link::Usb, &ds4_usb(12, true)).is_err());
    }

    #[test]
    fn dualshock4_bluetooth_uses_report_11_and_status_at_raw_32() {
        let frame = bt_frame(DS4_BT_REPORT_ID, 32, 0, 4, false);
        assert_eq!(frame[32], 0x04);
        assert_eq!(&frame[74..], &[0xD7, 0x01, 0x74, 0x70]);
        let r = parse(Model::DualShock4, Link::Bluetooth, &frame).unwrap();
        assert_eq!((r.battery, r.charging), (45, Some(false)));
        assert!(r.note.contains("raw[32]"));
        assert!(r.note.contains("DualShock 4"));

        let cabled = bt_frame(DS4_BT_REPORT_ID, 32, 0, 4, true);
        assert_eq!(cabled[32], 0x14);
        assert_eq!(&cabled[74..], &[0xB9, 0x68, 0x42, 0x63]);
        let r = parse(Model::DualShock4, Link::Bluetooth, &cabled).unwrap();
        assert_eq!((r.battery, r.charging), (45, Some(true)));

        let mut bad = frame.clone();
        bad[77] ^= 0x01;
        assert!(parse(Model::DualShock4, Link::Bluetooth, &bad).is_err());
    }

    #[test]
    fn admission_names_and_link_detection_cover_all_four_product_ids() {
        for pid in [PID_DUALSENSE, PID_DUALSENSE_EDGE, PID_DUALSHOCK4, PID_DUALSHOCK4_V2] {
            assert!(matches(VID_SONY, pid, PAGE_GAMEPAD, USAGE_GAMEPAD));
            let (zh, en) = Model::from_pid(pid).expect("known model").names();
            assert!(zh.chars().count() <= 32, "{zh}");
            assert!(en.chars().count() <= 32, "{en}");
            assert!(can_read(Model::from_pid(pid).unwrap(), Link::Usb, 64));
            assert!(can_read(Model::from_pid(pid).unwrap(), Link::Bluetooth, 78));
            assert!(can_read(Model::from_pid(pid).unwrap(), Link::Bluetooth, 547));
            assert!(!can_read(Model::from_pid(pid).unwrap(), Link::Bluetooth, 10));
            assert!(!can_read(Model::from_pid(pid).unwrap(), Link::Usb, 63));
        }
        assert!(!matches(VID_SONY, 0x0BA0, PAGE_GAMEPAD, USAGE_GAMEPAD), "DS4 wireless adapter is out of scope");
        assert!(!matches(VID_SONY, PID_DUALSENSE, 0xFF04, 0x0001));
        assert!(!matches(0x045E, PID_DUALSENSE, PAGE_GAMEPAD, USAGE_GAMEPAD));
        let usb = r"\\?\hid#vid_054c&pid_0ce6&mi_03#7&1b2c3d4e&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let bt = r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#8&1234abcd&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(link_from_path(usb), Link::Usb);
        assert_eq!(link_from_path(bt), Link::Bluetooth);
        assert_eq!(link_from_path(r"\\?\hid#bthenum_vid&0002054c_pid&0ce6#x"), Link::Bluetooth);
        assert_eq!(link_from_path(r"\\?\hid#{00001812-0000-1000-8000-00805f9b34fb}_dev_vid&0002054c_pid&0ce6#x"), Link::Bluetooth);
        assert_eq!(expected_report(Model::DualSense, Link::Bluetooth).0, 0x31);
        assert_eq!(expected_report(Model::DualSenseEdge, Link::Bluetooth).0, 0x31);
        assert_eq!(expected_report(Model::DualShock4, Link::Bluetooth).0, 0x11);
        assert_eq!(expected_report(Model::DualShock4, Link::Usb), (0x01, 64));
    }
}
