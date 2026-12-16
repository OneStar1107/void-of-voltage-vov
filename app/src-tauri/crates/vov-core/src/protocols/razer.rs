//! Razer 90-byte feature-report battery protocol (VID 0x1532).
//!
//! Facts (BatteryHub WDBM razer.rs, OpenRazer, X-Battery, Octans FAM_RAZER90):
//! a transaction is a 90-byte payload inside the feature report:
//! [0] status [1] tx id [2..3] remaining [4] protocol [5] size [6] class
//! [7] command [8..87] args [88] xor of 2..87 [89] reserved.
//! Battery = class 0x07 / command 0x80, value args[1] (0..255 → percent
//! round(v*100/255)); charging = class 0x07 / command 0x84, args[1] == 1.
//! Report framing: feature_len 90 → payload without report id; >=91 → leading
//! report id 0 + payload. Response status 0x02 = ok, 0x01 = busy (resend),
//! 0x04 = offline, 0x03/0x05 = unsupported.

use super::{Error, Reading};

pub const ID: &str = "razer-90b";
pub const BATTERY_CLASS: u8 = 0x07;
pub const BATTERY_CMD: u8 = 0x80;
pub const CHARGE_CMD: u8 = 0x84;

/// Mouse transaction ids tried in order (BatteryHub razer.rs / OpenRazer).
pub const MOUSE_TIDS: [u8; 5] = [0x1F, 0x3F, 0xFF, 0x08, 0x9F];

/// Razer models whose battery capability lives on the primary mouse control
/// collection even though it advertises no feature reports (`FeatureReportByteLength` 0).
/// X-Battery's `battery_protocol` table: these PIDs still answer the same 91-byte
/// feature exchange on the zero-access handle (send/read the 91-byte buffer).
pub fn battery_only_pid(pid: u16) -> bool {
    matches!(
        pid,
        0x009C | 0x00B3 | 0x00B4 | 0x00B9 | 0x00BF | 0x00C5 | 0x00C8 | 0x00CD
            | 0x00D1 | 0x00D4 | 0x00D7 | 0x00DB | 0x00DF | 0x00E0 | 0x00E3
            | 0x00B8 | 0x00C0 | 0x00C1 | 0x00DE
            | 0x00E6 | 0x00F0
    )
}

/// Locally reviewed Razer mice whose HID product string is a generic receiver
/// name. OpenRazer / myfinder model tables carry both the wired and wireless
/// ids under the same product name.
pub fn model_name(pid: u16) -> Option<(&'static str, &'static str)> {
    match pid {
        0x00B6 | 0x00B7 | 0x00C2 | 0x00C3 => Some(("雷蛇 炼狱蝰蛇 V3 专业版", "Razer DeathAdder V3 Pro")),
        0x00B8 => Some(("雷蛇 毒蝰 V3 极速版", "Razer Viper V3 HyperSpeed")),
        0x00C0 | 0x00C1 => Some(("雷蛇 毒蝰 V3 专业版", "Razer Viper V3 Pro")),
        0x00DE | 0x00DF => Some(("雷蛇 毒蝰 V3 专业版 SE", "Razer Viper V3 Pro SE")),
        0x00C4 | 0x00C5 => Some(("雷蛇 炼狱蝰蛇 V3 极速版", "Razer DeathAdder V3 HyperSpeed")),
        0x00E5 | 0x00E6 => Some(("雷蛇 毒蝰 V4 专业版", "Razer Viper V4 Pro")),
        0x00E2 | 0x00E3 => Some(("雷蛇 巴塞利斯蛇 V4 专业版", "Razer Basilisk V4 Pro")),
        _ => None,
    }
}

/// PIDs whose battery transaction id differs (BatteryHub keyboard table).
pub fn keyboard_tid(pid: u16) -> Option<u8> {
    match pid {
        0x025C | 0x0271 | 0x0290 | 0x0296 | 0x02BA | 0x02C9 | 0x02D2 | 0x02D5 => Some(0x9F),
        0x0258 | 0x0292 | 0x0298 | 0x02B9 | 0x02CD | 0x02D4 | 0x02D7 => Some(0x1F),
        0x025A => Some(0x3F),
        _ => None,
    }
}

/// Build the complete report buffer for the given feature collection length.
pub fn report(feature_len: usize, tid: u8, cmd: u8, size: u8) -> Option<Vec<u8>> {
    let len = if feature_len == 90 { 90 } else if feature_len >= 91 { feature_len.min(128) } else { return None };
    let mut out = vec![0u8; len];
    let payload: &mut [u8] = if len >= 91 { &mut out[1..] } else { &mut out };
    if payload.len() < 90 { return None; }
    payload[1] = tid;
    payload[5] = size;
    payload[6] = BATTERY_CLASS;
    payload[7] = cmd;
    // args left as zero (battery & charge take no arguments)
    let crc = payload[2..88].iter().fold(0u8, |a, b| a ^ b);
    payload[88] = crc;
    Some(out)
}

/// Result of one response decode.
#[derive(Debug, PartialEq)]
pub enum Reply {
    Ok(Vec<u8>), // args: payload[8..88]
    Busy,
    Offline,
    Unsupported,
    Ignore,
}

/// Decode a get_feature answer that echoes our tx/class/command and checksum.
pub fn decode(response: &[u8], tx: u8, cmd: u8, size: u8) -> Reply {
    if response.is_empty() { return Reply::Ignore; }
    // With a report length >= 91 the buffer starts with report id 0; feature_len
    // 90 returns the payload only.
    let candidate: &[u8] = if response.len() >= 91 && response[0] == 0 { &response[1..] } else { response };
    if candidate.len() < 90 { return Reply::Ignore; }
    if candidate[1] != tx || candidate[2] != 0 || candidate[3] != 0 || candidate[4] != 0
        || candidate[5] != size || candidate[6] != BATTERY_CLASS || candidate[7] != cmd
    { return Reply::Ignore; }
    let crc = candidate[2..88].iter().fold(0u8, |a, b| a ^ b);
    if candidate[88] != crc { return Reply::Ignore; }
    match candidate[0] {
        0x02 => Reply::Ok(candidate[8..88].to_vec()),
        0x01 => Reply::Busy,
        0x04 => Reply::Offline,
        0x03 | 0x05 => Reply::Unsupported,
        _ => Reply::Ignore,
    }
}

pub fn percent_from_byte(v: u8) -> u8 {
    (((u32::from(v) * 100 + 127) / 255) as u8).min(100)
}

pub fn parse_battery(reply: &Reply) -> Result<Reading, Error> {
    match reply {
        Reply::Ok(args) if args.len() >= 2 => {
            let v = args[1];
            let pct = percent_from_byte(v);
            Ok(Reading::new(pct, None, format!("Razer 0x07/0x80: byte {v} → {pct}%")))
        }
        Reply::Offline => Err(Error::no_reading("Razer receiver reports device offline".to_string())),
        Reply::Unsupported => Err(Error::no_reading("Razer device does not support the battery command".to_string())),
        Reply::Busy => Err(Error::no_reading("Razer device is busy".to_string())),
        _ => Err(Error::no_reading("not a Razer battery answer".to_string())),
    }
}

pub fn parse_charge(reply: &Reply) -> Option<bool> {
    match reply {
        Reply::Ok(args) if args.len() >= 2 => Some(args[1] == 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(tid: u8, cmd: u8, size: u8, args: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; 90];
        p[0] = 0x02; p[1] = tid; p[5] = size; p[6] = BATTERY_CLASS; p[7] = cmd;
        if !args.is_empty() { p[8..8 + args.len()].copy_from_slice(args); }
        p[88] = p[2..88].iter().fold(0, |a, b| a ^ b);
        let mut out = vec![0u8]; out.extend_from_slice(&p); out
    }

    #[test]
    fn report_layout_and_checksum() {
        let f = report(91, 0x1F, BATTERY_CMD, 2).unwrap();
        assert_eq!(f.len(), 91);
        assert_eq!(f[0], 0);
        assert_eq!(&f[1..9], &[0, 0x1F, 0, 0, 0, 2, 7, 0x80]);
        assert_eq!(f[89], f[3..89].iter().fold(0u8, |a, b| a ^ b));
        let g = report(90, 0x1F, BATTERY_CMD, 2).unwrap();
        assert_eq!(g.len(), 90);
        assert_eq!(&g[..2], &[0, 0x1F]);
        assert_eq!(g[88], g[2..88].iter().fold(0u8, |a, b| a ^ b));
        assert!(report(89, 0x1F, 0x80, 2).is_none());
    }

    #[test]
    fn response_checks_tx_crc_and_status() {
        let r = ok(0x1F, BATTERY_CMD, 2, &[0, 200]);
        assert_eq!(decode(&r, 0x1F, BATTERY_CMD, 2), Reply::Ok({ let mut a = vec![0u8; 80]; a[1] = 200; a }));
        assert_eq!(decode(&r[1..], 0x1F, BATTERY_CMD, 2), Reply::Ok({ let mut a = vec![0u8; 80]; a[1] = 200; a }));
        assert_eq!(decode(&r, 0x3F, BATTERY_CMD, 2), Reply::Ignore);
        let mut bad = r.clone(); bad[89] ^= 1;
        assert_eq!(decode(&bad, 0x1F, BATTERY_CMD, 2), Reply::Ignore);
        let mut busy = ok(0x1F, BATTERY_CMD, 2, &[0, 1]);
        busy[1] = 0x01; busy[89] = busy[3..89].iter().fold(0u8, |a, b| a ^ b);
        assert_eq!(decode(&busy, 0x1F, BATTERY_CMD, 2), Reply::Busy);
    }

    fn frame90(tid: u8, cmd: u8, size: u8, status: u8, args: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; 90];
        p[0] = status; p[1] = tid; p[5] = size; p[6] = BATTERY_CLASS; p[7] = cmd;
        if !args.is_empty() { p[8..8 + args.len()].copy_from_slice(args); }
        p[88] = p[2..88].iter().fold(0, |a, b| a ^ b);
        p
    }

    #[test]
    fn battery_only_pids_are_the_reviewed_wireless_models() {
        for pid in [0x00B3, 0x00B4, 0x00BF, 0x00C5, 0x00D7, 0x00E3, 0x00E6, 0x00F0, 0x00B8, 0x00C0, 0x00C1, 0x00DE] {
            assert!(battery_only_pid(pid), "{pid:04X} must keep the battery-only path");
        }
        assert!(battery_only_pid(0x009C), "DeathAdder V2 X HyperSpeed receiver");
        for pid in [0x00A5, 0x00B6, 0x00B7, 0x0001] {
            assert!(!battery_only_pid(pid), "{pid:04X} is not in the battery-only table");
        }
    }

    #[test]
    fn viper_v3_pids_get_a_real_product_name() {
        assert_eq!(model_name(0x00B8).unwrap().1, "Razer Viper V3 HyperSpeed");
        assert_eq!(model_name(0x00C0).unwrap().1, "Razer Viper V3 Pro");
        assert_eq!(model_name(0x00C1).unwrap().0, "雷蛇 毒蝰 V3 专业版");
        assert!(model_name(0x0001).is_none());
    }

    #[test]
    fn statuses_and_malformed_frames_are_distinguished() {
        let good = frame90(0x1F, BATTERY_CMD, 2, 0x02, &[0, 200]);
        assert!(matches!(decode(&good, 0x1F, BATTERY_CMD, 2), Reply::Ok(_)));
        for status in [0x01, 0x04, 0x03, 0x05] {
            let frame = frame90(0x1F, BATTERY_CMD, 2, status, &[0, 200]);
            let want = match status { 0x01 => Reply::Busy, 0x04 => Reply::Offline, _ => Reply::Unsupported };
            assert_eq!(decode(&frame, 0x1F, BATTERY_CMD, 2), want);
        }
        // A foreign Synapse/RGB reply has status 0x02 but another command.
        let mut foreign = frame90(0x1F, 0x03, 4, 0x02, &[0, 0, 0, 0]);
        assert_eq!(decode(&foreign, 0x1F, BATTERY_CMD, 2), Reply::Ignore);
        foreign[7] = BATTERY_CMD;
        assert_eq!(decode(&foreign, 0x1F, BATTERY_CMD, 2), Reply::Ignore, "size must match");
        let mut remaining = good.clone(); remaining[2] = 1; remaining[88] = remaining[2..88].iter().fold(0, |a, b| a ^ b);
        assert_eq!(decode(&remaining, 0x1F, BATTERY_CMD, 2), Reply::Ignore);
        let mut protocol = good.clone(); protocol[4] = 1; protocol[88] = protocol[2..88].iter().fold(0, |a, b| a ^ b);
        assert_eq!(decode(&protocol, 0x1F, BATTERY_CMD, 2), Reply::Ignore);
        let mut truncated = good.clone(); truncated.truncate(89);
        assert_eq!(decode(&truncated, 0x1F, BATTERY_CMD, 2), Reply::Ignore);
    }

    #[test]
    fn payload_only_and_report_id_wrapped_90b_frames_decode_identically() {
        let payload = frame90(0x3F, BATTERY_CMD, 2, 0x02, &[0, 255]);
        let mut wrapped = vec![0u8]; wrapped.extend_from_slice(&payload);
        assert_eq!(decode(&payload, 0x3F, BATTERY_CMD, 2), decode(&wrapped, 0x3F, BATTERY_CMD, 2));
        match decode(&payload, 0x3F, BATTERY_CMD, 2) {
            Reply::Ok(args) => { assert_eq!(args.len(), 80); assert_eq!(args[1], 255); }
            other => panic!("expected Ok args, got {other:?}"),
        }
    }

    #[test]
    fn battery_percent_and_charge() {
        let rd = parse_battery(&Reply::Ok(vec![0, 255])).unwrap();
        assert_eq!(rd.battery, 100);
        assert_eq!(parse_battery(&Reply::Ok(vec![0, 0])).unwrap().battery, 0);
        assert_eq!(parse_battery(&Reply::Ok(vec![0, 128])).unwrap().battery, 50);
        assert_eq!(parse_charge(&Reply::Ok(vec![0, 1])), Some(true));
        assert_eq!(parse_charge(&Reply::Ok(vec![0, 0])), Some(false));
        assert_eq!(parse_charge(&Reply::Offline), None);
        assert_eq!(percent_from_byte(1), 0);
    }
}
