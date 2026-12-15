//! MCHOSE A7 family: legacy V2 inverted Feature 0x11 mice and A7 V3 Report 0x4D.
//!
//! Facts from myfinder `engine/providers/mchose.py` (A7 V2 Ultra 3837:100b,
//! 5253 family, V3 3837:1018/1014 codec), myfinder tests with real
//! `11 F9 ...` hardware bytes, X-Battery `src/backends/mchose_mouse.rs` and
//! `mchose_modern.rs`, and Octans prototable MCHOSE M7/L7/A7 rows. No vendor
//! code is copied; only the documented read-only request layouts are implemented.
//!
//! Legacy V2: collection FF01:0001; report 0x11, 20 inverted payload bytes
//! (`11 F9` + 19x FF, plus zero buffer padding) via Feature Set/Get. Replies are
//! inverted from byte 2; bytes 2..13 carry vid, model, firmware[4], flags,
//! level, charge. Flags low 3 bits are the link mode (1 wireless, 0 wired),
//! bit 0x08 is the wireless link-up bit; level must be 1..=100, charge 0/1
//! gives Some(false/true), anything else is unknown. Buffer length may be 21 or
//! 65 depending on firmware (both are tried, 21 first unless caps say 65).
//! Only the short report 0x11 is ever used; report 0x12 and its configuration
//! commands are never sent.
//!
//! A7 V3: 3837:1018 or 3837:1014, product string in the A7 V3 allowlist,
//! FF01:0001, input/output 64-byte Report 0x4D only. Request is
//! `4D 01 01 00 00 09 00 00 08` padded to 64 bytes. Reply must echo 4D 01,
//! flags 0/1, command 0900 and a >=14-byte payload starting 37 38; flags 1
//! carries an XOR over reply[2..end] at reply[end]. data[10] 1/2 is linked,
//! 0 is offline; level=data[12], charging data[11] 0/1 (other unknown).

use super::{Error, Reading};

pub const ID_V3: &str = "mchose-a7-v3";
pub const ID_V2: &str = "mchose-v2-mouse";
pub const VID: u16 = 0x3837;
pub const VID_5253: u16 = 0x5253;
pub const PAGE: u16 = 0xFF01;
pub const USAGE: u16 = 0x0001;

// ---- V3 (Report 0x4D) ----
pub const V3_VID: u16 = 0x3837;
pub const V3_PIDS: &[u16] = &[0x1018, 0x1014];
pub const V3_REPORT_ID: u8 = 0x4D;
pub const V3_REPORT_LEN: usize = 64;
pub const V3_CMD_POWER: u16 = 0x0900;
pub const V3_MIN_DATA: usize = 14;
/// Exact A7 V3 family product strings (not any other model sharing 1018/1014).
pub const V3_PRODUCTS: &[&str] = &[
    "MCHOSE A7 V3",
    "MCHOSE A7 V3 Pro",
    "MCHOSE A7 V3 Pro+",
    "MCHOSE A7 V3 Ultra",
    "MCHOSE A7 V3 Ultra+",
    "MCHOSE A7 V3-X",
    "MCHOSE A7 V3 Magnetic",
];

pub fn v3_product(product: &str) -> Option<&'static str> {
    let trimmed = product.trim();
    V3_PRODUCTS.iter().find(|name| **name == trimmed).copied()
}

/// Exact VID/PID/collection and allowlisted A7 V3 product string.
pub fn v3_identifies(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == V3_VID && V3_PIDS.contains(&pid) && page == PAGE && usage == USAGE && v3_product(product).is_some()
}

/// Descriptor gate: 64-byte input/output capacities and sole Report 0x4D in both
/// directions. The Windows-reconstructed A7 V3 Ultra+ (1014) also exposes
/// report ID 0x4D with these caps; no other collection is opened.
#[allow(clippy::too_many_arguments)]
pub fn v3_is_candidate(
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
    v3_identifies(vid, pid, page, usage, product)
        && input_len as usize == V3_REPORT_LEN
        && output_len as usize == V3_REPORT_LEN
        && input_report_ids == [V3_REPORT_ID]
        && output_report_ids == [V3_REPORT_ID]
}

pub fn v3_request() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[..9].copy_from_slice(&[V3_REPORT_ID, 1, 1, 0, 0, 9, 0, 0, 8]);
    frame
}

/// Decode one full 64-byte A7 V3 input report (report ID included).
pub fn parse_v3(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() != V3_REPORT_LEN {
        if reply.len() < V3_REPORT_LEN {
            return Err(Error::short(reply.len(), V3_REPORT_LEN));
        }
        return Err(Error::unexpected(format!(
            "MCHOSE A7 V3 report is {} bytes, expected 64",
            reply.len()
        )));
    }
    if reply[..2] != [V3_REPORT_ID, 1] {
        return Err(Error::unexpected(format!(
            "not a MCHOSE A7 V3 4D 01 report ({:02X} {:02X})",
            reply[0], reply[1]
        )));
    }
    let flags = reply[2];
    if flags > 1 {
        return Err(Error::unexpected(format!("MCHOSE A7 V3 flags {flags} are not 0/1")));
    }
    if reply[4..8] != [0, 9, 0, 0] {
        return Err(Error::unexpected(format!(
            "MCHOSE A7 V3 reply is not command 0900 ({:02X?})",
            &reply[4..8]
        )));
    }
    let size = reply[3] as usize;
    let end = 8 + size;
    if size < V3_MIN_DATA || reply.len() < end + usize::from(flags == 1) {
        return Err(Error::short(reply.len(), end + usize::from(flags == 1)));
    }
    if flags == 1 {
        let checksum = reply[2..end].iter().fold(0u8, |acc, byte| acc ^ *byte);
        if reply[end] != checksum {
            return Err(Error::unexpected(format!(
                "MCHOSE A7 V3 XOR checksum {:02X} != {checksum:02X}",
                reply[end]
            )));
        }
    }
    let data = &reply[8..end];
    if u16::from_le_bytes([data[0], data[1]]) != V3_VID {
        return Err(Error::unexpected("MCHOSE A7 V3 payload vendor id is not 3837"));
    }
    match data[10] {
        0 => return Err(Error::no_reading("MCHOSE A7 V3 reports link-down/offline")),
        1 | 2 => {}
        other => {
            return Err(Error::unexpected(format!(
                "MCHOSE A7 V3 link state {other} is not 0, 1 or 2"
            )))
        }
    }
    let level = data[12];
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if level == 0 {
        return Err(Error::no_reading("MCHOSE A7 V3 reports 0% (placeholder/sleep)"));
    }
    let charging = match data[11] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let link = data[10];
    Ok(Reading::new(
        level,
        charging,
        format!(
            "MCHOSE A7 V3 Report 0x4D: level {level}% at payload[12], charge raw {} at payload[11], link state {link}",
            data[11]
        ),
    ))
}

// ---- Legacy V2 inverted Feature 0x11 ----
pub const V2_REPORT_ID: u8 = 0x11;
pub const V2_CMD_STATUS: u8 = 0x06;
pub const V2_SHORT_LEN: usize = 21;
pub const V2_LONG_LEN: usize = 65;
pub const V2_ATTEMPTS: usize = 4;

/// Exact VID/PID + collection + product guard for the A7/M7/L7 V2 family.
/// Model strings are from myfinder hardware reports (A7 V2 Ultra/Ultra+/Pro),
/// X-Battery's A7 Pro shared-1021 guard, and Octans' M7/L7/A7 rows.
pub fn v2_identifies(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    if page != PAGE || usage != USAGE {
        return false;
    }
    let p = product.trim();
    if !p.starts_with("MCHOSE ") {
        return false;
    }
    match (vid, pid) {
        (VID, 0x100B) => p.starts_with("MCHOSE A7"),
        (VID, 0x1020) => p.starts_with("MCHOSE "),
        (VID, 0x4015) => p.starts_with("MCHOSE L7"),
        (VID, 0x4018 | 0x4019 | 0x4021 | 0x4023) => p.starts_with("MCHOSE A7 V2"),
        (VID, 0x4022) => p.starts_with("MCHOSE "),
        (VID_5253, 0x1020) => p.starts_with("MCHOSE "),
        (VID_5253, 0x1021) => p == "MCHOSE A7 Pro",
        (VID_5253, 0x1011) => p.starts_with("MCHOSE A7"),
        (VID_5253, 0x0031) => p.starts_with("MCHOSE M7"),
        (VID_5253, 0x100B) => p.starts_with("MCHOSE "),
        _ => false,
    }
}

/// True for the 2.4G receiver PIDs (mode bit 1, link bit 0x08 required);
/// wired mouse PIDs use mode bit 0 and must echo their own VID:PID.
pub fn v2_wireless(vid: u16, pid: u16) -> bool {
    matches!(
        (vid, pid),
        (VID, 0x100B | 0x1020) | (VID_5253, 0x1020 | 0x1021 | 0x100B)
    )
}

pub fn v2_conn(vid: u16, pid: u16) -> &'static str {
    if v2_wireless(vid, pid) { "rf" } else { "usb" }
}

/// Hardware segment of a Windows HID path, lowercased: everything between the
/// first and second `#` (`vid_5253&pid_1021&mi_02&col02`).
pub fn path_hardware(path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    let mut parts = lower.split('#');
    if parts.next()? != r"\\?\hid" {
        return None;
    }
    let hardware = parts.next()?;
    if hardware.is_empty() {
        return None;
    }
    Some(hardware.to_string())
}

/// Feature-capacity gate: feature buffer must be 21 or 65 bytes. 5253:1021 is
/// shared, so only exact `MCHOSE A7 Pro` on `vid_5253&pid_1021&mi_02&col02`
/// with 65-byte input/output may be opened (X-Battery mchose_mouse.rs).
#[allow(clippy::too_many_arguments)]
pub fn v2_is_candidate(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    product: &str,
    feature_len: u16,
    input_len: u16,
    output_len: u16,
    path: &str,
) -> bool {
    if !v2_identifies(vid, pid, page, usage, product) {
        return false;
    }
    if feature_len as usize != V2_SHORT_LEN && feature_len as usize != V2_LONG_LEN {
        return false;
    }
    if (vid, pid) == (VID_5253, 0x1021) {
        return product.trim() == "MCHOSE A7 Pro"
            && input_len == V2_LONG_LEN as u16
            && output_len == V2_LONG_LEN as u16
            && path_hardware(path).as_deref() == Some("vid_5253&pid_1021&mi_02&col02");
    }
    true
}

/// Try the collection's declared feature length first, then the other valid
/// Windows buffer length (firmware needs 21 or 65 bytes for Report 0x11).
pub fn v2_buffer_order(feature_len: u16) -> [usize; 2] {
    if feature_len as usize == V2_LONG_LEN {
        [V2_LONG_LEN, V2_SHORT_LEN]
    } else {
        [V2_SHORT_LEN, V2_LONG_LEN]
    }
}

/// Report 0x11 status request: `11 F9` + 19x FF, zero padded to 21 or 65 bytes.
/// Never report 0x12, never a write command.
pub fn v2_request(buffer_len: usize) -> Result<Vec<u8>, Error> {
    if buffer_len != V2_SHORT_LEN && buffer_len != V2_LONG_LEN {
        return Err(Error::unexpected(format!(
            "MCHOSE V2 feature buffer length {buffer_len} is not 21 or 65"
        )));
    }
    let mut frame = vec![0u8; buffer_len];
    frame[0] = V2_REPORT_ID;
    frame[1] = V2_CMD_STATUS ^ 0xFF;
    frame[2..V2_SHORT_LEN].fill(0xFF);
    Ok(frame)
}

fn v2_inverted_11(reply: &[u8]) -> Result<[u8; 11], Error> {
    if reply.len() != V2_SHORT_LEN && reply.len() != V2_LONG_LEN {
        return Err(Error::unexpected(format!(
            "MCHOSE V2 reply length {} is not 21 or 65",
            reply.len()
        )));
    }
    if reply[0] != V2_REPORT_ID || reply[1] != (V2_CMD_STATUS ^ 0xFF) {
        return Err(Error::unexpected(format!(
            "not a MCHOSE V2 11 F9 reply ({:02X} {:02X})",
            reply[0], reply[1]
        )));
    }
    let mut payload = [0u8; 11];
    for (slot, byte) in payload.iter_mut().zip(&reply[2..13]) {
        *slot = !*byte;
    }
    Ok(payload)
}

/// Decode the inverted 0x11/0x06 status reply against the opened collection.
/// Wireless replies carry the mouse model in payload[2..4] and require mode
/// low bits = 1 + link bit 0x08; wired replies must echo the interface VID:PID
/// with mode low bits = 0. Receiver PIDs are never accepted as a model id.
pub fn parse_v2(reply: &[u8], interface_vid: u16, interface_pid: u16) -> Result<Reading, Error> {
    let payload = v2_inverted_11(reply)?;
    let reply_vid = u16::from_le_bytes([payload[0], payload[1]]);
    let reply_model = u16::from_le_bytes([payload[2], payload[3]]);
    if reply_vid != VID && reply_vid != VID_5253 {
        return Err(Error::unexpected("MCHOSE V2 reply vendor id is not 3837 or 5253"));
    }
    if matches!(reply_model, 0 | 0xFFFF | 0x100A | 0x100B | 0x1020 | 0x1021) {
        return Err(Error::unexpected(format!(
            "MCHOSE V2 reply model 0x{reply_model:04X} is not a mouse model"
        )));
    }
    let wireless = v2_wireless(interface_vid, interface_pid);
    if !wireless && (reply_vid != interface_vid || reply_model != interface_pid) {
        return Err(Error::unexpected(format!(
            "MCHOSE V2 wired reply {reply_vid:04X}:{reply_model:04X} does not match opened {interface_vid:04X}:{interface_pid:04X}"
        )));
    }
    let flags = payload[8];
    let mode = flags & 0x07;
    if mode != u8::from(wireless) {
        return Err(Error::unexpected(format!(
            "MCHOSE V2 link mode {mode} does not match this {} connection",
            if wireless { "wireless" } else { "wired" }
        )));
    }
    if wireless && flags & 0x08 == 0 {
        return Err(Error::no_reading("MCHOSE V2 wireless link bit 0x08 is clear (mouse asleep/offline)"));
    }
    let level = payload[9];
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    if level == 0 {
        return Err(Error::no_reading("MCHOSE V2 reports 0% (asleep/placeholder)"));
    }
    let charging = match payload[10] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Ok(Reading::new(
        level,
        charging,
        format!(
            "MCHOSE V2 Feature 0x11 reply: level {level}% at payload[9], charge raw {} at payload[10], model 0x{reply_model:04X}, flags 0x{flags:02X}",
            payload[10]
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v3_reply(level: u8, charge: u8, link: u8, flags: u8, checksum_ok: bool) -> Vec<u8> {
        let mut frame = vec![0u8; 64];
        frame[..8].copy_from_slice(&[0x4D, 1, flags, 14, 0, 9, 0, 0]);
        let data = &mut frame[8..22];
        data[0..2].copy_from_slice(&0x3837u16.to_le_bytes());
        data[10] = link;
        data[11] = charge;
        data[12] = level;
        if flags == 1 {
            let mut xor = 0u8;
            for byte in &frame[2..22] {
                xor ^= *byte;
            }
            frame[22] = if checksum_ok { xor } else { xor ^ 1 };
        }
        frame
    }

    fn v2_reply(vid: u16, model: u16, flags: u8, level: u8, charge: u8, len: usize) -> Vec<u8> {
        let mut payload = [0u8; 20];
        payload[0..2].copy_from_slice(&vid.to_le_bytes());
        payload[2..4].copy_from_slice(&model.to_le_bytes());
        payload[4..8].copy_from_slice(&[0x02, 0x05, 0x07, 0x00]);
        payload[8] = flags;
        payload[9] = level;
        payload[10] = charge;
        payload[11] = level;
        payload[12] = charge;
        let mut frame = vec![0x11, 0xF9];
        frame.extend(payload.iter().map(|b| !*b));
        frame.resize(len, 0);
        frame
    }

    #[test]
    fn v3_request_is_exact_and_read_only() {
        let request = v3_request();
        assert_eq!(request.len(), 64);
        assert_eq!(&request[..9], &[0x4D, 1, 1, 0, 0, 9, 0, 0, 8]);
        assert!(request[9..].iter().all(|b| *b == 0));
    }

    #[test]
    fn v3_reply_decodes_checksummed_and_unchecksummed_power() {
        for level in [1u8, 41, 100] {
            for charge in [0u8, 1, 2] {
                let reading = parse_v3(&v3_reply(level, charge, 1, 1, true)).unwrap();
                assert_eq!(reading.battery, level);
                assert_eq!(reading.charging, match charge { 0 => Some(false), 1 => Some(true), _ => None });
            }
        }
        assert_eq!(parse_v3(&v3_reply(77, 0, 2, 0, true)).unwrap().battery, 77);
        assert!(parse_v3(&v3_reply(77, 0, 1, 1, false)).is_err(), "bad XOR");
        assert!(matches!(parse_v3(&v3_reply(0, 0, 1, 1, true)), Err(Error::NoReading(_))));
        assert!(matches!(parse_v3(&v3_reply(77, 0, 0, 1, true)), Err(Error::NoReading(_))), "link-down");
        assert!(matches!(parse_v3(&v3_reply(101, 0, 1, 1, true)), Err(Error::OutOfRange(_))));
        let mut wrong_flags = v3_reply(77, 0, 1, 1, true);
        wrong_flags[2] = 2;
        assert!(parse_v3(&wrong_flags).is_err());
        let mut wrong_cmd = v3_reply(77, 0, 1, 1, true);
        wrong_cmd[5] = 8;
        assert!(parse_v3(&wrong_cmd).is_err());
        let mut wrong_vid = v3_reply(77, 0, 1, 1, true);
        wrong_vid[8] = 0x53;
        assert!(parse_v3(&wrong_vid).is_err());
        assert!(parse_v3(&v3_reply(77, 0, 1, 1, true)[..63]).is_err());
        let mut long = v3_reply(77, 0, 1, 1, true);
        long.push(0);
        assert!(parse_v3(&long).is_err());
        let mut wrong_id = v3_reply(77, 0, 1, 1, true);
        wrong_id[0] = 0;
        assert!(parse_v3(&wrong_id).is_err());
        assert!(parse_v3(&v3_request()).is_err(), "request echo is not a reply");
    }

    #[test]
    fn v3_identity_and_candidate_require_a7_product_and_sole_4d_report() {
        for product in V3_PRODUCTS {
            assert!(v3_identifies(0x3837, 0x1018, 0xFF01, 1, product));
            assert!(v3_identifies(0x3837, 0x1014, 0xFF01, 1, product));
            assert!(v3_is_candidate(0x3837, 0x1018, 0xFF01, 1, product, 64, 64, &[0x4D], &[0x4D]));
        }
        for product in [
            "MCHOSE A5 V3 Ultra+(3955)",
            "MCHOSE K5 Ultra",
            "MCHOSE V7 Pro",
            "mchose a7 v3 pro",
            "MCHOSE K99 V3 2.4G",
            "",
        ] {
            assert!(!v3_identifies(0x3837, 0x1018, 0xFF01, 1, product), "{product:?}");
        }
        assert!(!v3_identifies(0x3837, 0x1015, 0xFF01, 1, "MCHOSE A7 V3 Pro"));
        assert!(!v3_identifies(0x5253, 0x1018, 0xFF01, 1, "MCHOSE A7 V3 Pro"));
        assert!(!v3_identifies(0x3837, 0x1018, 0xFF0B, 1, "MCHOSE A7 V3 Pro"));
        assert!(!v3_identifies(0x3837, 0x1018, 0xFF01, 2, "MCHOSE A7 V3 Pro"));
        let p = "MCHOSE A7 V3 Pro";
        assert!(!v3_is_candidate(0x3837, 0x1018, 0xFF01, 1, p, 64, 64, &[0x00], &[0x4D]));
        assert!(!v3_is_candidate(0x3837, 0x1018, 0xFF01, 1, p, 64, 64, &[0x4D, 0], &[0x4D]));
        assert!(!v3_is_candidate(0x3837, 0x1018, 0xFF01, 1, p, 64, 64, &[0x4D], &[0x4D, 0]));
        assert!(!v3_is_candidate(0x3837, 0x1018, 0xFF01, 1, p, 65, 64, &[0x4D], &[0x4D]));
        assert!(!v3_is_candidate(0x3837, 0x1018, 0xFF01, 1, p, 64, 65, &[0x4D], &[0x4D]));
    }

    #[test]
    fn v2_request_is_short_report_11_with_inverted_06_and_zero_padding() {
        let short = v2_request(21).unwrap();
        assert_eq!(short.len(), 21);
        assert_eq!(&short[..2], &[0x11, 0xF9]);
        assert!(short[2..21].iter().all(|b| *b == 0xFF));
        let long = v2_request(65).unwrap();
        assert_eq!(long.len(), 65);
        assert_eq!(&long[..21], &short[..]);
        assert!(long[21..].iter().all(|b| *b == 0));
        assert!(v2_request(20).is_err());
        assert!(v2_request(64).is_err());
        assert_eq!(v2_buffer_order(21), [21, 65]);
        assert_eq!(v2_buffer_order(65), [65, 21]);
    }

    #[test]
    fn v2_parse_matches_real_a7_v2_capture_and_checks_link_mode() {
        // Real-capture-shaped reply from myfinder test_mchose: 41%, not charging.
        let capture = [0x11u8, 0xF9, 0xC8, 0xC7, 0xDE, 0xBF, 0xFD, 0xFA, 0xF8, 0xFF, 0xF6, 0xD6, 0xFF];
        let mut reply = capture.to_vec();
        reply.resize(21, 0);
        let reading = parse_v2(&reply, 0x3837, 0x100B).unwrap();
        assert_eq!(reading.battery, 41);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("0x4021"));
        let mut long = reply.clone();
        long.resize(65, 0);
        assert_eq!(parse_v2(&long, 0x3837, 0x100B).unwrap().battery, 41);
        let charged = v2_reply(0x3837, 0x4021, 0x09, 80, 1, 21);
        assert_eq!(parse_v2(&charged, 0x3837, 0x100B).unwrap().charging, Some(true));
        let full = v2_reply(0x3837, 0x4021, 0x09, 80, 2, 21);
        assert_eq!(parse_v2(&full, 0x3837, 0x100B).unwrap().charging, None);
        let offline = v2_reply(0x3837, 0x4021, 0x01, 80, 0, 21);
        assert!(matches!(parse_v2(&offline, 0x3837, 0x100B), Err(Error::NoReading(_))));
        let wrong_mode = v2_reply(0x3837, 0x4021, 0x00, 80, 0, 21);
        assert!(parse_v2(&wrong_mode, 0x3837, 0x100B).is_err());
        // Wired 4019 must echo its own VID/PID and mode 0.
        let wired = v2_reply(0x3837, 0x4019, 0x00, 83, 0, 65);
        assert_eq!(parse_v2(&wired, 0x3837, 0x4019).unwrap().battery, 83);
        assert!(parse_v2(&wired, 0x3837, 0x4018).is_err(), "wired reply pid mismatch");
        assert!(parse_v2(&wired, 0x3837, 0x100B).is_err(), "mode 0 is not wireless");
        assert!(parse_v2(&v2_request(21).unwrap(), 0x3837, 0x100B).is_err(), "request echo");
        let zero = v2_reply(0x3837, 0x4021, 0x09, 0, 0, 21);
        assert!(matches!(parse_v2(&zero, 0x3837, 0x100B), Err(Error::NoReading(_))));
        let over = v2_reply(0x3837, 0x4021, 0x09, 101, 0, 21);
        assert!(matches!(parse_v2(&over, 0x3837, 0x100B), Err(Error::OutOfRange(_))));
        let bad_vid = v2_reply(0x1234, 0x4021, 0x09, 80, 0, 21);
        assert!(parse_v2(&bad_vid, 0x3837, 0x100B).is_err());
        let receiver_model = v2_reply(0x3837, 0x1020, 0x09, 80, 0, 21);
        assert!(parse_v2(&receiver_model, 0x3837, 0x100B).is_err());
    }

    #[test]
    fn v2_identity_product_pid_and_a7_pro_shared_collection_guards() {
        let path_pro = r"\\?\hid#vid_5253&pid_1021&mi_02&col02#8&unit&0000";
        assert!(v2_identifies(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 V2 Ultra"));
        assert!(v2_identifies(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 V2 Ultra+"));
        assert!(v2_identifies(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 Ultra"));
        assert!(v2_identifies(0x3837, 0x4019, 0xFF01, 1, "MCHOSE A7 V2 Ultra"));
        assert!(v2_identifies(0x5253, 0x1020, 0xFF01, 1, "MCHOSE A7 Pro"));
        assert!(v2_identifies(0x5253, 0x1021, 0xFF01, 1, "MCHOSE A7 Pro"));
        assert!(!v2_identifies(0x5253, 0x1021, 0xFF01, 1, "MCHOSE M7"));
        assert!(!v2_identifies(0x3837, 0x100B, 0xFF01, 1, "MCHOSE G7"));
        assert!(!v2_identifies(0x3837, 0x100B, 0xFF01, 1, "Other A7"));
        assert!(!v2_identifies(0x3837, 0x100B, 0xFF0B, 1, "MCHOSE A7 V2 Ultra"));
        assert!(!v2_identifies(0x3837, 0x100B, 0xFF01, 2, "MCHOSE A7 V2 Ultra"));
        assert!(!v2_identifies(0x3837, 0x1018, 0xFF01, 1, "MCHOSE A7 V3 Pro"));
        assert!(v2_identifies(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 V2 Ultra"));
        assert!(!v2_identifies(0x3837, 0x1015, 0xFF01, 1, "MCHOSE G98 V3"));
        assert!(v2_is_candidate(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 V2 Ultra+", 21, 0, 0, "x"));
        assert!(v2_is_candidate(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 V2 Ultra+", 65, 0, 0, "x"));
        assert!(!v2_is_candidate(0x3837, 0x100B, 0xFF01, 1, "MCHOSE A7 V2 Ultra+", 64, 0, 0, "x"));
        assert!(v2_is_candidate(0x5253, 0x1021, 0xFF01, 1, "MCHOSE A7 Pro", 65, 65, 65, path_pro));
        assert!(!v2_is_candidate(0x5253, 0x1021, 0xFF01, 1, "MCHOSE A7 Pro", 65, 64, 65, path_pro));
        assert!(!v2_is_candidate(0x5253, 0x1021, 0xFF01, 1, "MCHOSE A7 Pro", 65, 65, 65, r"\\?\hid#vid_5253&pid_1021&mi_02&col03#a"));
        assert!(path_hardware(path_pro).as_deref() == Some("vid_5253&pid_1021&mi_02&col02"));
        assert!(!v2_wireless(0x3837, 0x4019));
        assert!(v2_wireless(0x3837, 0x100B));
        assert_eq!(v2_conn(0x3837, 0x4019), "usb");
        assert_eq!(v2_conn(0x5253, 0x1020), "rf");
    }
}