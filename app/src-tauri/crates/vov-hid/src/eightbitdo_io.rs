//! Live readers for 8BitDo Ultimate 2 / Ultimate 3 controllers.
//!
//! Two paths, both read-only with respect to controller settings:
//! - D-Input (6012 / 6011 / 202F): one read-only handle, passive input reports
//!   only, at most 180 ms and 16 reports, then the handle is dropped.
//! - X-Input 2.4G dongle (310B on FF7A:0001): sends exactly one device-type
//!   query, checks that the reply names 0x6013 (Ultimate 2), and only then
//!   sends one battery query. No Feature access, no configuration, mode, LED or
//!   rumble command exists in this module.

use std::time::{Duration, Instant};

use vov_core::protocols::eightbitdo;
use vov_core::protocols::{Error, Reading};

use crate::hid;

/// D-Input passive listen window.
pub const DINPUT_READ_WINDOW_MS: u64 = 180;
/// Window for each read-only 310B query reply.
pub const CONFIG_READ_WINDOW_MS: u64 = 500;
pub const MAX_READS: usize = 16;
const CONFIG_INPUT_MAX: u16 = 64;

/// Why the shared-PID 310B path did not produce a reading. Only
/// [DongleError::BatteryFailed] means the device was proven to be Ultimate 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DongleError {
    /// The dongle answered a device-type reply naming another model.
    NotUltimate2(u16),
    /// No verified 0x6013 device-type reply was obtained; battery not queried.
    Unconfirmed(String),
    /// Identity 0x6013 was confirmed, but the battery query or reply failed.
    BatteryFailed(String),
}

impl DongleError {
    pub fn text(&self) -> String {
        match self {
            DongleError::NotUltimate2(device_type) => format!(
                "310B reports device type 0x{device_type:04X}, not Ultimate 2 (0x6013); battery query skipped"
            ),
            DongleError::Unconfirmed(detail) => {
                format!("310B device type is unconfirmed (Ultimate 2 0x6013 not proven): {detail}")
            }
            DongleError::BatteryFailed(detail) => {
                format!("Ultimate 2 0x6013 confirmed; battery read failed: {detail}")
            }
        }
    }
}

fn read_until<T>(
    device: &hid::Device,
    read_len: usize,
    window_ms: u64,
    parse: impl Fn(&[u8]) -> Result<T, Error>,
) -> Result<T, String> {
    let deadline = Instant::now() + Duration::from_millis(window_ms);
    let mut last_error = format!("no matching reply within {window_ms} ms");
    for _ in 0..MAX_READS {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let remaining_ms = (deadline - now).as_millis().clamp(1, window_ms as u128) as u32;
        let raw = match device.read_report(read_len, remaining_ms) {
            Ok(raw) => raw,
            Err(error) => {
                last_error = error;
                break;
            }
        };
        match parse(&raw) {
            Ok(value) => return Ok(value),
            Err(error) => last_error = error.text(),
        }
    }
    Err(last_error)
}

/// Passive D-Input read: zero requests and a read-only handle. Returns Err
/// when no valid battery frame arrives inside 180 ms / 16 reports.
pub fn query_dinput(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !eightbitdo::is_dinput(info.vid, info.pid, info.usage_page, info.usage) {
        return Err("E_8BITDO: collection is not a documented D-Input endpoint".to_string());
    }
    if info.input_len < eightbitdo::DINPUT_MIN_BYTES as u16 {
        return Err(format!(
            "E_8BITDO: D-Input input report length {} cannot carry byte 14",
            info.input_len
        ));
    }
    let read_len = info.input_len as usize;
    let device = hid::open_read(&info.path).map_err(|error| format!("E_8BITDO: {error}"))?;
    read_until(&device, read_len, DINPUT_READ_WINDOW_MS, eightbitdo::parse_dinput)
        .map_err(|error| format!("E_8BITDO: D-Input {error}"))
}

/// X-Input 310B dongle: device-type query first; battery query only after the
/// exact Ultimate 2 (0x6013) identity is proven.
pub fn query_dongle(info: &hid::DeviceInfo) -> Result<Reading, DongleError> {
    if !eightbitdo::is_config(info.vid, info.pid, info.usage_page, info.usage) {
        return Err(DongleError::Unconfirmed(
            "collection is not the 310B FF7A:0001 config endpoint".to_string(),
        ));
    }
    if !(eightbitdo::CONFIG_MIN_OUTPUT..=eightbitdo::CONFIG_MAX_OUTPUT).contains(&(info.output_len as usize))
        || !(eightbitdo::CONFIG_REPLY_BYTES..=CONFIG_INPUT_MAX as usize).contains(&(info.input_len as usize))
    {
        return Err(DongleError::Unconfirmed(format!(
            "310B report lengths out={} in={} are outside the documented 81/02 ranges",
            info.output_len, info.input_len
        )));
    }
    let out_len = info.output_len as usize;
    let in_len = info.input_len as usize;
    let device = hid::open(&info.path)
        .map_err(|error| DongleError::Unconfirmed(format!("cannot open 310B config collection: {error}")))?;

    let type_request = eightbitdo::make_device_type_request(out_len)
        .map_err(|error| DongleError::Unconfirmed(format!("device-type query: {}", error.text())))?;
    device
        .write_report(&type_request)
        .map_err(|error| DongleError::Unconfirmed(format!("device-type query failed: {error}")))?;
    let device_type = read_until(&device, in_len, CONFIG_READ_WINDOW_MS, eightbitdo::parse_device_type)
        .map_err(|error| DongleError::Unconfirmed(format!("device-type reply failed: {error}")))?;
    if device_type != eightbitdo::ULTIMATE2_DONGLE_TYPE {
        return Err(DongleError::NotUltimate2(device_type));
    }

    let battery_request = eightbitdo::make_battery_request(out_len)
        .map_err(|error| DongleError::BatteryFailed(format!("battery query: {}", error.text())))?;
    device
        .write_report(&battery_request)
        .map_err(|error| DongleError::BatteryFailed(format!("battery query failed: {error}")))?;
    read_until(&device, in_len, CONFIG_READ_WINDOW_MS, eightbitdo::parse_ultimate2_battery)
        .map_err(|error| DongleError::BatteryFailed(format!("battery reply failed: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORBIDDEN_METHODS: [&[&str]; 6] = [
        &["set", "feature"],
        &["set", "output", "report"],
        &["set", "output"],
        &["get", "feature"],
        &["write", "file"],
        &["hid", "write"],
    ];

    #[test]
    fn the_readers_stay_passive_or_query_only_and_bounded() {
        assert_eq!(DINPUT_READ_WINDOW_MS, 180);
        assert_eq!(CONFIG_READ_WINDOW_MS, 500);
        assert_eq!(MAX_READS, 16);
        let source = include_str!("eightbitdo_io.rs").to_ascii_lowercase();
        for parts in FORBIDDEN_METHODS {
            let needle = parts.join("_");
            assert!(!source.contains(&needle), "eightbitdo_io.rs must not call {needle}");
        }
        assert!(source.contains("open_read("), "D-Input must use the read-only handle");
        assert!(source.contains("make_device_type_request"), "device-type query builder present");
        assert!(source.contains("make_battery_request"), "battery query builder present");
        let dongle_checks_identity_before_battery = source.find("if device_type != eightbitdo::ultimate2_dongle_type")
            .expect("identity gate")
            < source.find("eightbitdo::make_battery_request(out_len)")
                .expect("battery request");
        assert!(dongle_checks_identity_before_battery, "battery query must be gated on 0x6013");
        let call = [".write", "_report("].concat();
        assert_eq!(source.matches(&call).count(), 2, "310B sends exactly the two documented query frames");
    }
}
