//! Logitech Centurion headsets (G PRO X 2 LIGHTSPEED 046D:0AF7, G522
//! LIGHTSPEED 046D:0B18, PRO X 3 LIGHTSPEED 046D:0B45) on their vendor
//! collection FFA0:0001.
//!
//! These headsets do not use HID++ on FF43. The receiver keeps a Centurion
//! bridge feature (0x0003); the headset's own battery function 0x0104 is read
//! by addressing the bridge with a 64-byte vendor report:
//!   0AF7: [0x51, len, flags, payload...]            (1-byte prefix)
//!   0B18 / 0B45: [0x50, 0x23, len, flags, payload...] (2-byte prefix)
//! Bridge payload: [bridge_index, 0x10|swid, length_hi, length_lo,
//!                 0x00, sub_index, fn<<4|swid, params...]
//! Replies carry the host's swid on the acknowledgement and swid 0 on the
//! headset's own answer. Only read-only feature lookups and 0x0104 fn 0 are
//! ever sent. Protocol facts cross-checked against Solaar, HeadsetControl and
//! myfinder's Centurion reader; independent implementation, no code copied.
//! No hardware was available while writing this, so every path here is
//! unit-tested only and marked documented (not verified).

use std::time::{Duration, Instant};

use vov_core::protocols::Reading;

use crate::hid;

pub const ID: &str = "logitech-centurion";
pub const UNREAD_ID: &str = "logitech-centurion-unread";
pub const VID: u16 = 0x046D;
pub const PAGE: u16 = 0xFFA0;
pub const USAGE: u16 = 0x0001;
const FRAME: usize = 64;
const SOFTWARE_ID: u8 = 0x01;
const BRIDGE_SEND: u8 = 0x10;
const F_FEATURE_SET: u16 = 0x0001;
const F_FEATURE_BRIDGE: u16 = 0x0003;
const F_BATTERY: u16 = 0x0104;
const TIMEOUT_MS: u32 = 400;

/// Product name for one of the three Centurion headsets.
pub fn model(pid: u16) -> Option<&'static str> {
    match pid {
        0x0AF7 => Some("Logitech G PRO X 2 LIGHTSPEED"),
        0x0B18 => Some("Logitech G522 LIGHTSPEED"),
        0x0B45 => Some("Logitech PRO X 3 LIGHTSPEED"),
        _ => None,
    }
}

fn prefix(pid: u16) -> &'static [u8] {
    if pid == 0x0AF7 {
        &[0x51]
    } else {
        &[0x50, 0x23]
    }
}

/// Admission gate. A device is only asked when the PID is one of the three
/// documented headsets, the collection is FFA0:0001 with 64-byte reports in
/// both directions, and PRO X 3 is on its documented interface 3.
pub fn accepts(info: &hid::DeviceInfo, pid: u16) -> bool {
    if info.vid != VID || info.pid != pid || model(pid).is_none() {
        return false;
    }
    if info.usage_page != PAGE || info.usage != USAGE {
        return false;
    }
    if info.input_len != FRAME as u16 || info.output_len != FRAME as u16 {
        return false;
    }
    if pid == 0x0B45 && hid::interface_number(&info.path) != Some(3) {
        return false;
    }
    true
}

/// One 64-byte Centurion frame: prefix, length byte (payload + flags), flags,
/// payload, zero padding.
fn frame(prefix: &[u8], payload: &[u8]) -> [u8; FRAME] {
    let mut out = [0u8; FRAME];
    let header = prefix.len();
    out[..header].copy_from_slice(prefix);
    out[header] = (payload.len() + 1).min(0xFF) as u8;
    out[header + 1] = 0x00;
    let room = FRAME - header - 2;
    let take = payload.len().min(room);
    out[header + 2..header + 2 + take].copy_from_slice(&payload[..take]);
    out
}

pub fn direct_frame(prefix: &[u8], feature_index: u8, function: u8, params: &[u8]) -> [u8; FRAME] {
    let fn_sw = (function & 0xF0) | SOFTWARE_ID;
    let mut payload = vec![feature_index, fn_sw];
    payload.extend_from_slice(params);
    frame(prefix, &payload)
}

pub fn bridge_frame(
    prefix: &[u8],
    bridge_index: u8,
    sub_index: u8,
    function: u8,
    params: &[u8],
) -> [u8; FRAME] {
    let fn_sw = (function & 0xF0) | SOFTWARE_ID;
    let sub_len = 3 + params.len();
    let mut payload = vec![
        bridge_index,
        BRIDGE_SEND | SOFTWARE_ID,
        ((sub_len >> 8) & 0x0F) as u8,
        (sub_len & 0xFF) as u8,
        0x00,
        sub_index,
        fn_sw,
    ];
    payload.extend_from_slice(params);
    frame(prefix, &payload)
}

/// Payload slice of a reply frame for this prefix (`len` counts payload + flags).
fn payload_of<'a>(response: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    let header = prefix.len();
    if response.len() < header + 3 || &response[..header] != prefix {
        return None;
    }
    let n = response[header] as usize;
    if n <= 1 || n + header + 1 > response.len() {
        return None;
    }
    Some(&response[header + 2..header + 1 + n])
}

/// Decode the 0x0104 state-of-charge answer: [percent, 0, charge_state].
/// PRO X 3 only accepts states 0/1/2; any other state keeps the percentage and
/// leaves charging unknown. The other two headsets treat 1/2/3 as charging.
pub fn parse_battery(pid: u16, data: &[u8]) -> Option<(u8, Option<bool>)> {
    let level = *data.first()?;
    if level > 100 {
        return None;
    }
    if pid == 0x0B45 {
        return Some(match data.get(2) {
            Some(state @ 0..=2) => (level, Some(*state == 1 || *state == 2)),
            _ => (level, None),
        });
    }
    Some((level, Some(data.len() >= 3 && matches!(data[2], 1..=3))))
}

fn wait_payload(dev: &hid::Device, prefix: &[u8], deadline: Instant) -> Result<Option<Vec<u8>>, String> {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Ok(None);
        }
        let slice = (deadline - now).as_millis().clamp(1, 50) as u32;
        let Ok(report) = dev.read_report(FRAME, slice) else {
            continue;
        };
        if let Some(payload) = payload_of(&report, prefix) {
            return Ok(Some(payload.to_vec()));
        }
    }
}

fn direct(
    dev: &hid::Device,
    prefix: &[u8],
    feature_index: u8,
    function: u8,
    params: &[u8],
    timeout_ms: u32,
) -> Result<Vec<u8>, String> {
    let fn_sw = (function & 0xF0) | SOFTWARE_ID;
    dev.write_report(&direct_frame(prefix, feature_index, function, params))?;
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    loop {
        let Some(payload) = wait_payload(dev, prefix, deadline)? else {
            return Err(format!("no reply from receiver feature 0x{feature_index:02X}"));
        };
        if payload.len() < 2 {
            continue;
        }
        if payload[0] == 0xFF
            && payload.len() >= 3
            && payload[1] == feature_index
            && payload[2] == fn_sw
        {
            return Err(format!(
                "receiver feature 0x{feature_index:02X} error 0x{:02X}",
                payload.get(3).copied().unwrap_or(0)
            ));
        }
        if payload[0] == feature_index && payload[1] == fn_sw {
            return Ok(payload[2..].to_vec());
        }
    }
}

fn bridge_call(
    dev: &hid::Device,
    prefix: &[u8],
    bridge_index: u8,
    sub_index: u8,
    function: u8,
    params: &[u8],
    timeout_ms: u32,
) -> Result<Vec<u8>, String> {
    let fn_sw = (function & 0xF0) | SOFTWARE_ID;
    dev.write_report(&bridge_frame(prefix, bridge_index, sub_index, function, params))?;
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    let mut acked = false;
    loop {
        let Some(payload) = wait_payload(dev, prefix, deadline)? else {
            return Err(if acked {
                "receiver acknowledged the bridge request, the headset did not answer".to_string()
            } else {
                "no acknowledgement from the receiver for the bridge request".to_string()
            });
        };
        if payload.len() < 2 || payload[0] != bridge_index {
            continue;
        }
        // Unsolicited bridge link event: [bridge, 0x00, 0x00, connected].
        if payload.len() >= 4 && payload[1] == 0x00 && payload[2] == 0x00 {
            if payload[3] == 0 {
                return Err("bridge reported the headset disconnected".to_string());
            }
            continue;
        }
        if (payload[1] >> 4) != (BRIDGE_SEND >> 4) {
            continue;
        }
        if (payload[1] & 0x0F) == SOFTWARE_ID {
            acked = true;
            continue;
        }
        if (payload[1] & 0x0F) != 0 || payload.len() < 7 || payload[4] != 0x00 {
            continue;
        }
        if payload[5] == 0xFF && payload[6] == sub_index {
            return Err(format!("the headset rejected feature 0x{sub_index:02X}"));
        }
        if payload[5] == sub_index && payload[6] == fn_sw {
            return Ok(payload[7..].to_vec());
        }
    }
}

fn discover_battery_index(dev: &hid::Device, prefix: &[u8]) -> Result<(u8, u8), String> {
    let set_ids = F_FEATURE_SET.to_be_bytes();
    let set = direct(dev, prefix, 0x00, 0x00, &set_ids, TIMEOUT_MS)?;
    let set_index = *set.first().ok_or("empty FeatureSet answer")?;
    if set_index == 0 {
        return Err("receiver has no FeatureSet".to_string());
    }
    let count = *direct(dev, prefix, set_index, 0x00, &[], TIMEOUT_MS)?
        .first()
        .ok_or("empty FeatureSet count")?;
    let mut bridge_index = None;
    for n in 0..count {
        let desc = direct(dev, prefix, set_index, 0x10, &[n], TIMEOUT_MS)?;
        if desc.len() >= 3 && u16::from_be_bytes([desc[1], desc[2]]) == F_FEATURE_BRIDGE {
            bridge_index = Some(n);
            break;
        }
    }
    let bridge_index = bridge_index.ok_or("receiver has no Centurion bridge feature 0x0003")?;
    let battery_ids = F_BATTERY.to_be_bytes();
    let battery = bridge_call(dev, prefix, bridge_index, 0x00, 0x00, &battery_ids, TIMEOUT_MS)?;
    let index = *battery.first().ok_or("empty headset FeatureSet answer")?;
    if index == 0 {
        return Err("headset has no battery feature 0x0104".to_string());
    }
    Ok((bridge_index, index))
}

/// Read the battery over the Centurion bridge. Read-only: feature lookups and
/// the 0x0104 state-of-charge function only.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let pid = info.pid;
    let model_name = model(pid).ok_or("not a Logitech Centurion headset")?;
    if !accepts(info, pid) {
        return Err("Centurion collection gate rejected this interface".to_string());
    }
    let prefix = prefix(pid);
    let device = hid::open(&info.path)?;
    let (bridge_index, battery_index) = discover_battery_index(&device, prefix)?;
    let data = bridge_call(&device, prefix, bridge_index, battery_index, 0x00, &[], TIMEOUT_MS)?;
    let (battery, charging) = parse_battery(pid, &data)
        .ok_or_else(|| format!("invalid 0x0104 battery answer ({} bytes)", data.len()))?;
    Ok(Reading::new(
        battery,
        charging,
        format!(
            "Logitech Centurion {model_name}: 0x0104@{battery_index:#04X} via bridge {bridge_index}, {battery}%"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16, path: &str) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: path.to_string(),
            key: hid::device_key(path),
            vid: VID,
            pid,
            product: String::new(),
            usage_page: page,
            usage,
            input_len,
            output_len,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    const P_PATH: &str = "\\\\?\\hid#vid_046d&pid_0af7&mi_03&col01#7&aaa&0&0000#{guid}";

    #[test]
    fn direct_frame_matches_the_documented_51_layout() {
        let f = direct_frame(&[0x51], 0x00, 0x00, &[0x00, 0x01]);
        assert_eq!(&f[..8], &[0x51, 0x05, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00]);
        assert_eq!(f.len(), 64);
        assert!(f[8..].iter().all(|b| *b == 0));
    }

    #[test]
    fn bridge_frame_matches_the_documented_8_byte_layout() {
        assert_eq!(
            &bridge_frame(&[0x51], 3, 4, 0x00, &[])[..10],
            &[0x51, 0x08, 0x00, 0x03, 0x11, 0x00, 0x03, 0x00, 0x04, 0x01]
        );
        let c50 = bridge_frame(&[0x50, 0x23], 3, 4, 0x00, &[]);
        assert_eq!(&c50[..11], &[0x50, 0x23, 0x08, 0x00, 0x03, 0x11, 0x00, 0x03, 0x00, 0x04, 0x01]);
    }

    #[test]
    fn payload_of_accepts_only_matching_frames() {
        let f = direct_frame(&[0x51], 0x00, 0x00, &[0x00, 0x01]);
        let p = payload_of(&f, &[0x51]).expect("direct frame payload");
        assert_eq!(&p[..2], &[0x00, 0x01]);
        assert!(payload_of(&f, &[0x50, 0x23]).is_none());
        let mut short = f.to_vec();
        short.truncate(3);
        assert!(payload_of(&short, &[0x51]).is_none());
        let mut bad_len = f.to_vec();
        bad_len[1] = 63;
        assert!(payload_of(&bad_len, &[0x51]).is_none());
    }

    #[test]
    fn parse_battery_keeps_unknown_charge_for_pro_x3_and_rejects_over_100() {
        assert_eq!(parse_battery(0x0AF7, &[80, 0, 0]), Some((80, Some(false))));
        assert_eq!(parse_battery(0x0AF7, &[80, 0, 2]), Some((80, Some(true))));
        assert_eq!(parse_battery(0x0B18, &[55, 0, 1]), Some((55, Some(true))));
        assert_eq!(parse_battery(0x0B45, &[90, 0, 0]), Some((90, Some(false))));
        assert_eq!(parse_battery(0x0B45, &[90, 0, 1]), Some((90, Some(true))));
        assert_eq!(parse_battery(0x0B45, &[90, 0, 2]), Some((90, Some(true))));
        assert_eq!(parse_battery(0x0B45, &[90, 0, 4]), Some((90, None)));
        assert_eq!(parse_battery(0x0AF7, &[101, 0, 0]), None);
        assert_eq!(parse_battery(0x0AF7, &[]), None);
    }

    #[test]
    fn accepts_only_the_exact_collection_shape() {
        let ok = info(0x0AF7, PAGE, USAGE, 64, 64, P_PATH);
        assert!(accepts(&ok, 0x0AF7));
        assert!(!accepts(&ok, 0x0B18));
        let mut wrong = ok.clone();
        wrong.usage_page = 0xFF00;
        assert!(!accepts(&wrong, 0x0AF7));
        let mut wrong = ok.clone();
        wrong.output_len = 20;
        assert!(!accepts(&wrong, 0x0AF7));
        let pro = info(0x0B45, PAGE, USAGE, 64, 64, "\\\\?\\hid#vid_046d&pid_0b45&mi_02&col01#7&bbb&0&0000#{guid}");
        assert!(!accepts(&pro, 0x0B45));
        let pro3 = info(0x0B45, PAGE, USAGE, 64, 64, "\\\\?\\hid#vid_046d&pid_0b45&mi_03&col01#7&bbb&0&0000#{guid}");
        assert!(accepts(&pro3, 0x0B45));
        let g522 = info(0x0B18, PAGE, USAGE, 64, 64, "\\\\?\\hid#vid_046d&pid_0b18&mi_03&col01#7&ccc&0&0000#{guid}");
        assert!(accepts(&g522, 0x0B18));
    }
}