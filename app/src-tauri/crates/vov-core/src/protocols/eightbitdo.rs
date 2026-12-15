//! 8BitDo Ultimate 2 / Ultimate 3 battery protocols.
//!
//! Facts follow the SDL hidapi 8BitDo D-Input powerstate block and the
//! documented read-only 8BitDo Ultimate Software V2 queries (rechecked against
//! the local myfinder and Octans references):
//! - D-Input collections (0001:0005 / 0001:0004) on 2DC8:6012 (Ultimate 2
//!   Wireless), 2DC8:6011 (Ultimate 2 Bluetooth) and 2DC8:202F (Ultimate 3):
//!   passive input reports 0x01 / 0x03 / 0x04 with at least 15 bytes. Byte 14
//!   bits 0..6 are 1..100%; bit 7 means charging only while below 100%.
//!   Zero requests.
//! - X-Input 2.4G dongle 2DC8:310B on FF7A:0001 (shared PID across models):
//!   read-only device-type query 81 04 00 01 padded to the output report,
//!   reply 02 04 .. .. (byte 4 != 0x21) 01 with bytes 22..23 little-endian =
//!   0x6013 (Ultimate 2 on 2.4G). Only after that exact proof is the battery
//!   query 81 04 21 01 00 00 06 padded and sent; reply 02 04 .. .. 21 01
//!   carries byte 18 bits 0..6 = 1..100%, bit 7 = charging while below 100%.
//!   Nothing here changes the controller mode, LEDs, rumble or configuration.

use super::{Error, Reading};

pub const ID: &str = "eightbitdo";
pub const VID: u16 = 0x2DC8;
pub const PID_ULTIMATE2_WIRELESS: u16 = 0x6012;
pub const PID_ULTIMATE2_BT: u16 = 0x6011;
pub const PID_ULTIMATE3: u16 = 0x202F;
pub const PID_ULTIMATE2_XINPUT: u16 = 0x310B;
pub const ULTIMATE2_DONGLE_TYPE: u16 = 0x6013;
pub const GAMEPAD_PAGE: u16 = 0x0001;
pub const GAMEPAD_USAGE: u16 = 0x0005;
pub const JOYSTICK_USAGE: u16 = 0x0004;
pub const CONFIG_PAGE: u16 = 0xFF7A;
pub const CONFIG_USAGE: u16 = 0x0001;
pub const CONFIG_OUT_ID: u8 = 0x81;
pub const CONFIG_IN_ID: u8 = 0x02;
pub const DINPUT_MIN_BYTES: usize = 15;
pub const CONFIG_MIN_OUTPUT: usize = 8;
pub const CONFIG_MAX_OUTPUT: usize = 64;
pub const CONFIG_REPLY_BYTES: usize = 24;
pub const CONFIG_BATTERY_BYTES: usize = 19;

/// D-Input models, exact product ids with a documented layout.
pub fn dinput_model(pid: u16) -> Option<(&'static str, &'static str)> {
    match pid {
        PID_ULTIMATE2_WIRELESS => Some(("八位堂 Ultimate 2 无线", "8BitDo Ultimate 2 Wireless")),
        PID_ULTIMATE2_BT => Some(("八位堂 Ultimate 2 蓝牙", "8BitDo Ultimate 2 BT")),
        PID_ULTIMATE3 => Some(("八位堂 Ultimate 3", "8BitDo Ultimate 3")),
        _ => None,
    }
}

/// The 310B X-Input dongle's product id is shared; this name is used only
/// after the device-type reply proved 0x6013.
pub fn dongle_names() -> (&'static str, &'static str) {
    ("八位堂 Ultimate 2 2.4G", "8BitDo Ultimate 2 2.4G")
}

pub fn is_dinput(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    vid == VID
        && dinput_model(pid).is_some()
        && usage_page == GAMEPAD_PAGE
        && (usage == GAMEPAD_USAGE || usage == JOYSTICK_USAGE)
}

pub fn is_config(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    vid == VID && pid == PID_ULTIMATE2_XINPUT && usage_page == CONFIG_PAGE && usage == CONFIG_USAGE
}

pub fn matches(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    is_dinput(vid, pid, usage_page, usage) || is_config(vid, pid, usage_page, usage)
}

/// Bluetooth HID collections on Windows carry the Bluetooth HID service GUID
/// (or a BTH* enumeration segment); other D-Input collections are presented
/// through the USB HID stack. Used only for the display connection label.
pub fn is_bluetooth_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("bthenum")
        || lower.contains("bthledevice")
        || lower.contains("00001124-0000-1000-8000-00805f9b34fb")
        || lower.contains("00001812-0000-1000-8000-00805f9b34fb")
}

/// Parse one queued D-Input gamepad report. Byte 14 carries the level; no
/// request is ever necessary for this path.
pub fn parse_dinput(raw: &[u8]) -> Result<Reading, Error> {
    if raw.len() < DINPUT_MIN_BYTES {
        return Err(Error::short(raw.len(), DINPUT_MIN_BYTES));
    }
    if !matches!(raw[0], 0x01 | 0x03 | 0x04) {
        return Err(Error::unexpected(format!(
            "8BitDo D-Input report id 0x{:02X} is not 0x01/0x03/0x04",
            raw[0]
        )));
    }
    let pointer = raw[14];
    let level = pointer & 0x7F;
    if !(1..=100).contains(&level) {
        return Err(Error::no_reading(format!(
            "8BitDo D-Input byte[14]=0x{pointer:02X} carries no 1..100% level (never 0%)"
        )));
    }
    let charging = level < 100 && pointer & 0x80 != 0;
    let note = format!(
        "8BitDo D-Input report 0x{:02X} byte[14]=0x{pointer:02X} -> {}% (charge={charging})",
        raw[0], level
    );
    Ok(Reading::new(level, Some(charging), note))
}

/// Read-only device-type query for the 310B dongle (report 0x81).
pub fn make_device_type_request(output_len: usize) -> Result<Vec<u8>, Error> {
    if !(CONFIG_MIN_OUTPUT..=CONFIG_MAX_OUTPUT).contains(&output_len) {
        return Err(Error::OutOfRange(output_len as i64));
    }
    let mut frame = vec![0u8; output_len];
    frame[..4].copy_from_slice(&[0x81, 0x04, 0x00, 0x01]);
    Ok(frame)
}

/// Read-only battery query for the 310B dongle (report 0x81). Only sent after
/// [parse_device_type] proved [ULTIMATE2_DONGLE_TYPE].
pub fn make_battery_request(output_len: usize) -> Result<Vec<u8>, Error> {
    if !(CONFIG_MIN_OUTPUT..=CONFIG_MAX_OUTPUT).contains(&output_len) {
        return Err(Error::OutOfRange(output_len as i64));
    }
    let mut frame = vec![0u8; output_len];
    frame[..7].copy_from_slice(&[0x81, 0x04, 0x21, 0x01, 0x00, 0x00, 0x06]);
    Ok(frame)
}

/// Decode the 310B device-type reply (02 04 .. .. != 21 01, bytes 22..23 LE).
/// The caller must compare the returned value with [ULTIMATE2_DONGLE_TYPE]
/// before sending the battery query.
pub fn parse_device_type(raw: &[u8]) -> Result<u16, Error> {
    if raw.len() < CONFIG_REPLY_BYTES {
        return Err(Error::short(raw.len(), CONFIG_REPLY_BYTES));
    }
    if raw[0] != CONFIG_IN_ID || raw[1] != 0x04 || raw[4] == 0x21 || raw[5] != 0x01 {
        return Err(Error::unexpected(format!(
            "8BitDo device-type reply header {:02X} {:02X} .. {:02X} {:02X} does not match 02 04 .. .. (not 21) 01",
            raw[0], raw[1], raw[4], raw[5]
        )));
    }
    Ok(u16::from_le_bytes([raw[22], raw[23]]))
}

/// Decode the 310B battery reply (02 04 .. .. 21 01, byte 18 = level + charge bit).
pub fn parse_ultimate2_battery(raw: &[u8]) -> Result<Reading, Error> {
    if raw.len() < CONFIG_BATTERY_BYTES {
        return Err(Error::short(raw.len(), CONFIG_BATTERY_BYTES));
    }
    if raw[0] != CONFIG_IN_ID || raw[1] != 0x04 || raw[4] != 0x21 || raw[5] != 0x01 {
        return Err(Error::unexpected(format!(
            "8BitDo battery reply header {:02X} {:02X} .. {:02X} {:02X} does not match 02 04 .. .. 21 01",
            raw[0], raw[1], raw[4], raw[5]
        )));
    }
    let pointer = raw[18];
    let level = pointer & 0x7F;
    if !(1..=100).contains(&level) {
        return Err(Error::no_reading(format!(
            "8BitDo Ultimate 2 reply byte[18]=0x{pointer:02X} carries no 1..100% level (never 0%)"
        )));
    }
    let charging = level < 100 && pointer & 0x80 != 0;
    let note = format!(
        "8BitDo Ultimate 2 310B reply 02 04 21 01 byte[18]=0x{pointer:02X} -> {level}% (charge={charging})"
    );
    Ok(Reading::new(level, Some(charging), note))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dinput(report_id: u8, pointer: u8, extra: usize) -> Vec<u8> {
        let mut frame = vec![0u8; extra + 15];
        frame[0] = report_id;
        frame[14] = pointer;
        frame
    }

    fn type_reply(device_type: u16) -> Vec<u8> {
        let mut frame = vec![0u8; 32];
        frame[..6].copy_from_slice(&[0x02, 0x04, 0x00, 0x00, 0x00, 0x01]);
        frame[22..24].copy_from_slice(&device_type.to_le_bytes());
        frame
    }

    fn battery_reply(pointer: u8) -> Vec<u8> {
        let mut frame = vec![0u8; 32];
        frame[..6].copy_from_slice(&[0x02, 0x04, 0x00, 0x00, 0x21, 0x01]);
        frame[18] = pointer;
        frame
    }

    #[test]
    fn dinput_passive_reports_decode_level_and_charge() {
        let r = parse_dinput(&dinput(0x01, 0x80 | 62, 19)).unwrap();
        assert_eq!((r.battery, r.charging), (62, Some(true)));
        let r = parse_dinput(&dinput(0x03, 0x80 | 100, 19)).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(false)), "100% is full, not charging");
        let r = parse_dinput(&dinput(0x04, 0x01, 0)).unwrap();
        assert_eq!((r.battery, r.charging), (1, Some(false)));
        assert!(r.note.contains("report 0x04"));
        let r = parse_dinput(&dinput(0x01, 0x32, 3)).unwrap();
        assert_eq!((r.battery, r.charging), (50, Some(false)));
    }

    #[test]
    fn dinput_rejects_short_unknown_or_zero_level_frames() {
        assert!(matches!(parse_dinput(&[0x01; 14]), Err(Error::ShortReport { got: 14, need: 15 })));
        assert!(parse_dinput(&dinput(0x02, 0x32, 0)).is_err());
        assert!(parse_dinput(&dinput(0x05, 0x32, 0)).is_err());
        assert!(parse_dinput(&dinput(0x01, 0x00, 0)).is_err(), "zero is absence, never 0%");
        assert!(parse_dinput(&dinput(0x01, 0x80, 0)).is_err());
        assert!(parse_dinput(&dinput(0x01, 0x7F, 0)).is_err(), "raw 127 is outside 1..100");
        assert!(parse_dinput(&dinput(0x01, 0x80 | 101, 0)).is_err());
    }

    #[test]
    fn config_queries_are_exactly_the_two_documented_read_only_requests() {
        let type_req = make_device_type_request(32).unwrap();
        assert_eq!(&type_req[..4], &[0x81, 0x04, 0x00, 0x01]);
        assert!(type_req[4..].iter().all(|byte| *byte == 0));
        assert_eq!(type_req.len(), 32);
        let battery_req = make_battery_request(64).unwrap();
        assert_eq!(&battery_req[..7], &[0x81, 0x04, 0x21, 0x01, 0x00, 0x00, 0x06]);
        assert!(battery_req[7..].iter().all(|byte| *byte == 0));
        assert_eq!(battery_req.len(), 64);
        for bad in [0usize, 7, 65, 128] {
            assert!(make_device_type_request(bad).is_err());
            assert!(make_battery_request(bad).is_err());
        }
        assert_eq!(make_device_type_request(8).unwrap().len(), 8);
        assert_eq!(make_battery_request(8).unwrap().len(), 8);
    }

    #[test]
    fn device_type_reply_only_names_ultimate2_at_0x6013_and_rejects_bad_headers() {
        assert_eq!(parse_device_type(&type_reply(0x6013)).unwrap(), 0x6013);
        assert_eq!(parse_device_type(&type_reply(0x6009)).unwrap(), 0x6009);
        assert!(parse_device_type(&type_reply(0x6013)[..23]).is_err());
        let mut battery_header = type_reply(0x6013);
        battery_header[4] = 0x21;
        assert!(parse_device_type(&battery_header).is_err());
        let mut wrong_tail = type_reply(0x6013);
        wrong_tail[5] = 0x02;
        assert!(parse_device_type(&wrong_tail).is_err());
        let mut wrong_first = type_reply(0x6013);
        wrong_first[0] = 0x01;
        assert!(parse_device_type(&wrong_first).is_err());
    }

    #[test]
    fn ultimate2_battery_reply_decodes_and_rejects_zero_or_wrong_header() {
        let r = parse_ultimate2_battery(&battery_reply(0x80 | 84)).unwrap();
        assert_eq!((r.battery, r.charging), (84, Some(true)));
        let r = parse_ultimate2_battery(&battery_reply(0x80 | 100)).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(false)));
        let r = parse_ultimate2_battery(&battery_reply(0x2A)).unwrap();
        assert_eq!((r.battery, r.charging), (42, Some(false)));
        assert!(parse_ultimate2_battery(&battery_reply(0)).is_err());
        assert!(parse_ultimate2_battery(&battery_reply(0x80 | 101)).is_err());
        assert!(parse_ultimate2_battery(&battery_reply(5)[..18]).is_err());
        let mut wrong = battery_reply(50);
        wrong[4] = 0x00;
        assert!(parse_ultimate2_battery(&wrong).is_err());
    }

    #[test]
    fn admission_names_and_transport_detection_cover_ultimate_models() {
        for pid in [PID_ULTIMATE2_WIRELESS, PID_ULTIMATE2_BT, PID_ULTIMATE3] {
            assert!(is_dinput(VID, pid, GAMEPAD_PAGE, GAMEPAD_USAGE));
            assert!(is_dinput(VID, pid, GAMEPAD_PAGE, JOYSTICK_USAGE));
            assert!(matches(VID, pid, GAMEPAD_PAGE, GAMEPAD_USAGE));
            let (zh, en) = dinput_model(pid).unwrap();
            assert!(zh.chars().count() <= 32, "{zh}");
            assert!(en.chars().count() <= 32, "{en}");
            assert!(!is_dinput(VID, pid, CONFIG_PAGE, CONFIG_USAGE));
            assert!(!is_dinput(0x057E, pid, GAMEPAD_PAGE, GAMEPAD_USAGE));
        }
        assert!(is_config(VID, PID_ULTIMATE2_XINPUT, CONFIG_PAGE, CONFIG_USAGE));
        assert!(matches(VID, PID_ULTIMATE2_XINPUT, CONFIG_PAGE, CONFIG_USAGE));
        assert!(!is_dinput(VID, PID_ULTIMATE2_XINPUT, GAMEPAD_PAGE, GAMEPAD_USAGE));
        assert!(!is_config(VID, PID_ULTIMATE2_XINPUT, GAMEPAD_PAGE, GAMEPAD_USAGE));
        assert!(!is_config(VID, PID_ULTIMATE2_WIRELESS, CONFIG_PAGE, CONFIG_USAGE));
        let (zh, en) = dongle_names();
        assert!(zh.chars().count() <= 32 && en.chars().count() <= 32);
        assert_eq!(ULTIMATE2_DONGLE_TYPE, 0x6013);
        assert!(!is_bluetooth_path("hid#vid_2dc8&pid_6012&mi_03#abc"));
        assert!(is_bluetooth_path("hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&00022dc8_pid&6011#abc"));
        assert!(is_bluetooth_path("hid#bthenum_vid&00022dc8_pid&6011#abc"));
        assert!(is_bluetooth_path("hid#{00001812-0000-1000-8000-00805f9b34fb}_dev_vid&00022dc8_pid&202f#abc"));
    }
}
