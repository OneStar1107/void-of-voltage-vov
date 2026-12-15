//! Logitech HID++ reader.
//!
//! Read-only battery queries over Logitech's HID++ protocol. The driver never
//! writes anything: every report it emits is a seven-byte short query
//! (report id 0x10), and the only registers/functions it touches are battery
//! *reads* — see the every_request_is_a_short_query test for the mechanical
//! proof.
//!
//! # Layered sources
//!
//! The task brief calls 0x1001 the unified-battery feature and 0x1000 the
//! voltage feature. The public spec and every open implementation have those
//! two the other way round, and 0x1004 is the unified battery. This file uses
//! the documented ids and records the checks that back the mapping:
//!
//! | feature   | real name          | what it gives                           |
//! |-----------|--------------------|-----------------------------------------|
//! | 0x1004    | unifiedBattery     | state of charge + coarse level + status |
//! | 0x1000    | batteryStatus      | legacy level + next level + status      |
//! | 0x1001    | batteryVoltage     | millivolts + charge flags               |
//! | reg 0x07  | HID++ 1.0 battery  | a "steps" fraction                      |
//!
//! Evidence:
//! - https://openlogi.org/hidpp/features/x1004-unified-battery — fn 0 reports
//!   the supported coarse levels plus a capability byte whose bit 1 says "there
//!   is a state-of-charge table"; fn 1 returns [percentage, level, status, ...].
//! - https://openlogi.org/hidpp/features/x1000-battery-status — fn 0 returns
//!   [dischargeLevel, nextLevel, status] with status 0..=7.
//! - https://openlogi.org/hidpp/features/x1001-battery-voltage — fn 0 returns
//!   [mV high, mV low, flags]; flags bit 7 = external power, bit 6 unused,
//!   bit 5 critical, bit 4 slow charge, bit 3 fast charge, bits 0..=2 the
//!   charge state when external power is present.
//! - Solaar (lib/logitech_receiver/hidpp20.py, GPL — layout only, nothing
//!   copied): decipher_battery_unified unpacks "!BBBB" from the response
//!   parameters, decipher_battery_status unpacks "!BBB", and
//!   decipher_battery_voltage unpacks ">HB".
//! - https://github.com/torvalds/linux/blob/master/drivers/hid/hid-logitech-hidpp.c
//!   HIDPP_REG_BATTERY_STATUS 0x07 is the HID++ 1.0 fallback; see the
//!   divergence note on parse_legacy_register.
//!
//! # Report layout
//!
//! A short report (id 0x10) is seven bytes:
//! [report id, device index, feature index, function << 4 | software id, p0, p1, p2].
//! A long report (id 0x11) is the same header followed by sixteen parameter
//! bytes. The header echoes back on the answer, so the payload always starts at
//! byte 4 — that is why a getFeatureIndex answer carries its feature index at
//! byte 4 and not at byte 3, where the function/software-id nibble lives.
//!
//! # Device index walk
//!
//! HID++ addresses either a directly attached device (0xFF) or one of the six
//! slots of a Unifying/Lightspeed receiver (1..=6). The driver asks each
//! candidate in turn and only fails once every candidate has been tried.

use super::{Error, Reading, Step};

pub const ID: &str = "hidpp";

/// Logitech's USB vendor id. HID++ only exists under this vendor.
const LOGITECH_VID: u16 = 0x046D;

const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;
const SHORT_LEN: usize = 7;
const LONG_LEN: usize = 20;

/// Software id this driver uses. HID++ multiplexes several callers over one
/// feature through the low nibble of byte 3; a single reader can always use 0.
const SOFTWARE_ID: u8 = 0x00;

/// Root feature (0x0000), function 0: "which feature index owns this id?".
const ROOT_FEATURE_INDEX: u8 = 0x00;
const ROOT_FN_GET_FEATURE_INDEX: u8 = 0x00;

const UNIFIED_BATTERY_FEATURE: u16 = 0x1004;
const BATTERY_STATUS_FEATURE: u16 = 0x1000;
const BATTERY_VOLTAGE_FEATURE: u16 = 0x1001;

const UNIFIED_FN_CAPABILITIES: u8 = 0x00;
const UNIFIED_FN_INFO: u8 = 0x01;
const STATUS_FN_LEVEL: u8 = 0x00;
const VOLTAGE_FN_READ: u8 = 0x00;

/// Capability byte 1, bit 1: the device has a state-of-charge table, so the
/// first byte of get_battery_info really is a percentage.
const CAP_PERCENTAGE: u8 = 0x02;

/// HID++ 1.0 battery status register.
const HIDPP10_BATTERY_REGISTER: u8 = 0x07;

/// 0xFF is a directly attached device; 1..=6 are receiver slots.
const DEVICE_INDICES: [u8; 7] = [0xFF, 1, 2, 3, 4, 5, 6];

/// A single-cell Li-Po pack sits inside this window. A reading outside it is a
/// different chemistry or a multi-cell pack, and clamping such a value onto the
/// single-cell curve would invent a percentage, so it is skipped instead.
const VOLTAGE_PLAUSIBLE_MV: (u16, u16) = (3000, 4500);

/// Millivolt to state-of-charge curve for one Li-Po cell, thirteen points.
///
/// The endpoints (3500 mV = 0 %, 4186 mV = 100 %) and the point count are what
/// https://openlogi.org/hidpp/features/x1001-battery-voltage documents ("a
/// 13-point single-cell Li-Po curve, clamped to 0 % at 3,500 mV and 100 % at
/// 4,186 mV"). The intermediate points are the physical curve Solaar ships in
/// hidpp20.py; they are measurements, not Logitech vendor data. Anything
/// derived from this table is an estimate, and the reading's note says so.
const VOLTAGE_CURVE: [(u16, u8); 13] = [
    (4186, 100),
    (4067, 90),
    (3989, 80),
    (3922, 70),
    (3859, 60),
    (3811, 50),
    (3778, 40),
    (3751, 30),
    (3717, 20),
    (3671, 10),
    (3646, 5),
    (3579, 2),
    (3500, 0),
];

/// True when this device looks like a Logitech HID++ endpoint.
///
/// The signature only exposes the vendor id, so that is what decides it. A
/// Logitech device that turns out not to speak HID++ is not a false positive
/// the driver can hide: it fails with a "no HID++ battery answer" error and the
/// caller can fall back to the standard battery reader.
pub fn matches(vid: u16, _pid: u16, _product: &str, _usage_page: u16) -> bool {
    vid == LOGITECH_VID
}

/// Which battery source of the HID++ 2.0 tree to try, in descending priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// 0x1004 unifiedBattery: percentage plus status.
    Unified,
    /// 0x1000 batteryStatus: legacy level.
    Status,
    /// 0x1001 batteryVoltage: millivolts only.
    Voltage,
    /// HID++ 1.0 register 0x07.
    Legacy,
}

const SOURCES: [Source; 4] = [
    Source::Unified,
    Source::Status,
    Source::Voltage,
    Source::Legacy,
];

/// What the driver has asked for and is waiting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// getFeatureIndex for the given feature on the current device index.
    FeatureQuery { feature: u16 },
    /// 0x1004 function 0, capabilities.
    UnifiedCapabilities { index: u8 },
    /// 0x1004 function 1, battery info.
    UnifiedInfo { index: u8 },
    /// 0x1000 function 0, legacy level.
    StatusLevel { index: u8 },
    /// 0x1001 function 0, voltage.
    Voltage { index: u8 },
    /// HID++ 1.0 register read.
    LegacyRegister,
    /// Already answered with Done or Fail.
    Finished,
}

pub struct Driver {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub product: String,
    /// Cursor into DEVICE_INDICES.
    slot: usize,
    /// Cursor into SOURCES.
    source: usize,
    phase: Phase,
}

impl Driver {
    pub fn new(vid: u16, pid: u16, usage_page: u16, product: &str) -> Self {
        Self {
            vid,
            pid,
            usage_page,
            product: product.to_string(),
            slot: 0,
            source: 0,
            phase: Phase::FeatureQuery {
                feature: UNIFIED_BATTERY_FEATURE,
            },
        }
    }

    /// Emit the first query: ask device 0xFF for the unified battery feature
    /// index.
    pub fn start(&mut self) -> Step {
        self.slot = 0;
        self.source = 0;
        self.begin_source()
    }

    /// Hand back one report the device answered with.
    pub fn feed(&mut self, report: &[u8]) -> Step {
        if self.phase == Phase::Finished {
            return Step::Fail(Error::unexpected(
                "report arrived after the driver already produced a reading",
            ));
        }
        if let Err(error) = check_report(report) {
            self.phase = Phase::Finished;
            return Step::Fail(error);
        }
        let dev = match DEVICE_INDICES.get(self.slot) {
            Some(&dev) => dev,
            None => {
                return self.reject(Error::unexpected(
                    "driver has no device index left to wait on",
                ))
            }
        };
        if report[1] != dev {
            // Not the slot we asked: this candidate never answered, so move on
            // instead of reading somebody else's payload as a battery level.
            return self.advance_device();
        }
        match self.phase {
            Phase::FeatureQuery { feature } => self.on_feature_index(report, dev, feature),
            Phase::UnifiedCapabilities { index } => self.on_unified_capabilities(report, dev, index),
            Phase::UnifiedInfo { index } => self.on_unified_info(report, index),
            Phase::StatusLevel { index } => self.on_status_level(report, index),
            Phase::Voltage { index } => self.on_voltage(report, index),
            Phase::LegacyRegister => self.on_legacy_register(report),
            Phase::Finished => Step::Fail(Error::unexpected("driver already finished")),
        }
    }

    // ---- step machine ---------------------------------------------------

    /// Send the first query of the current (device, source) pair.
    fn begin_source(&mut self) -> Step {
        if self.slot >= DEVICE_INDICES.len() {
            self.phase = Phase::Finished;
            return Step::Fail(Error::no_reading(
                "no HID++ battery answer on 0xFF or receiver slots 1..=6",
            ));
        }
        let dev = DEVICE_INDICES[self.slot];
        match SOURCES[self.source] {
            Source::Unified => {
                self.phase = Phase::FeatureQuery {
                    feature: UNIFIED_BATTERY_FEATURE,
                };
                Step::Send(feature_index_query(dev, UNIFIED_BATTERY_FEATURE))
            }
            Source::Status => {
                self.phase = Phase::FeatureQuery {
                    feature: BATTERY_STATUS_FEATURE,
                };
                Step::Send(feature_index_query(dev, BATTERY_STATUS_FEATURE))
            }
            Source::Voltage => {
                self.phase = Phase::FeatureQuery {
                    feature: BATTERY_VOLTAGE_FEATURE,
                };
                Step::Send(feature_index_query(dev, BATTERY_VOLTAGE_FEATURE))
            }
            Source::Legacy => {
                self.phase = Phase::LegacyRegister;
                Step::Send(legacy_register_query(dev))
            }
        }
    }

    /// This source cannot answer, or has no trustworthy value: try the next one,
    /// moving to the next device index once all four are spent.
    fn advance_source(&mut self) -> Step {
        self.source += 1;
        if self.source >= SOURCES.len() {
            self.source = 0;
            self.slot += 1;
        }
        self.begin_source()
    }

    /// This device index never answered: skip its remaining sources.
    fn advance_device(&mut self) -> Step {
        self.slot += 1;
        self.source = 0;
        self.begin_source()
    }

    fn reject(&mut self, error: Error) -> Step {
        self.phase = Phase::Finished;
        Step::Fail(error)
    }

    // ---- per-reply handlers ---------------------------------------------

    fn on_feature_index(&mut self, report: &[u8], dev: u8, feature: u16) -> Step {
        // A getFeatureIndex answer echoes the root feature index and the
        // function/software-id nibble in the header before the payload.
        if report[2] != ROOT_FEATURE_INDEX || report[3] != function_byte(ROOT_FN_GET_FEATURE_INDEX)
        {
            return self.reject(Error::unexpected(format!(
                "0x{feature:04X} feature query answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        let index = report[4];
        if index == 0 {
            // Understood answer: this device does not advertise that feature.
            return self.advance_source();
        }
        match feature {
            UNIFIED_BATTERY_FEATURE => {
                self.phase = Phase::UnifiedCapabilities { index };
                Step::Send(feature_call(dev, index, UNIFIED_FN_CAPABILITIES))
            }
            BATTERY_STATUS_FEATURE => {
                self.phase = Phase::StatusLevel { index };
                Step::Send(feature_call(dev, index, STATUS_FN_LEVEL))
            }
            BATTERY_VOLTAGE_FEATURE => {
                self.phase = Phase::Voltage { index };
                Step::Send(feature_call(dev, index, VOLTAGE_FN_READ))
            }
            other => self.reject(Error::unexpected(format!(
                "0x{other:04X} is not a battery feature this driver asks for"
            ))),
        }
    }

    fn on_unified_capabilities(&mut self, report: &[u8], dev: u8, index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(UNIFIED_FN_CAPABILITIES) {
            return self.reject(Error::unexpected(format!(
                "0x1004 capabilities answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        // report[4] is the coarse-level bitfield, report[5] the capability flags.
        if report[5] & CAP_PERCENTAGE == 0 {
            // No state-of-charge table: the first byte of the info reply would
            // be a placeholder zero, not "0 %", so it is not reported.
            return self.advance_source();
        }
        self.phase = Phase::UnifiedInfo { index };
        Step::Send(feature_call(dev, index, UNIFIED_FN_INFO))
    }

    fn on_unified_info(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(UNIFIED_FN_INFO) {
            return self.reject(Error::unexpected(format!(
                "0x1004 info answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        let percent = report[4];
        let level = report[5];
        let status = report[6];
        if percent > 100 {
            return self.reject(Error::OutOfRange(i64::from(percent)));
        }
        // Status 0..=4 are named by unified_status_name below (openlogi 0x1004,
        // cross-checked against Solaar's decipher_battery_unified), so this is a
        // documented charge state, not a guess.
        let charging = matches!(status, 1..=4);
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            percent,
            Some(charging),
            format!(
                "HID++ 2.0 0x1004 level {percent}% {} (coarse {})",
                unified_status_name(status),
                unified_level_name(level)
            ),
        ))
    }

    fn on_status_level(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(STATUS_FN_LEVEL) {
            return self.reject(Error::unexpected(format!(
                "0x1000 level answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        let level = report[4];
        let next = report[5];
        let status = report[6];
        // Status 0 is discharging; 1..=4 are charging states; 5..=7 are invalid
        // battery, thermal error and charging error.
        match status {
            0..=4 if level == 0 => {
                // Zero means "no reading yet" in this legacy layout, so it is
                // not 0 % (Solaar maps 0 to None, openlogi to "unknown").
                self.advance_source()
            }
            0 => self.finish_status(level, false, next, "discharging"),
            1 => self.finish_status(level, true, next, "recharging"),
            2 => self.finish_status(level, true, next, "almost full"),
            3 => self.finish_status(level, true, next, "full"),
            4 => self.finish_status(level, true, next, "slow recharge"),
            _ => self.advance_source(),
        }
    }

    fn finish_status(&mut self, level: u8, charging: bool, next: u8, status: &str) -> Step {
        if level > 100 {
            return self.reject(Error::OutOfRange(i64::from(level)));
        }
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            level,
            Some(charging),
            format!("HID++ 2.0 0x1000 level {level}% {status} (next {next})"),
        ))
    }

    fn on_voltage(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(VOLTAGE_FN_READ) {
            return self.reject(Error::unexpected(format!(
                "0x1001 voltage answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        let millivolts = (u16::from(report[4]) << 8) | u16::from(report[5]);
        let flags = report[6];
        if millivolts < VOLTAGE_PLAUSIBLE_MV.0 || millivolts > VOLTAGE_PLAUSIBLE_MV.1 {
            // Not a single-cell Li-Po reading. Do not fold it into the curve.
            return self.advance_source();
        }
        let percent = voltage_to_percent(millivolts);
        // openlogi 0x1001 and Solaar's decipher_battery_voltage both put
        // "external power" on flag bit 7, so this bit is documented rather than
        // guessed. It proves the device is on power, which is what the note
        // already says: this reading is estimated from voltage, not from a
        // fuel gauge.
        // Only external power + charge-state 0/1 proves charging; an
        // undefined state such as flags=0x83 must never be read as charging.
        let charging = (flags & 0x80) != 0 && matches!(flags & 0x07, 0 | 1);
        let critical = flags & 0x20 != 0;
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            percent,
            Some(charging),
            format!(
                "HID++ 2.0 0x1001 {millivolts} mV approx {percent}% (estimated from voltage{})",
                if critical { ", critical" } else { "" }
            ),
        ))
    }

    fn on_legacy_register(&mut self, report: &[u8]) -> Step {
        match parse_legacy_register(report) {
            Ok(LegacyRegister::NoLevels) => self.advance_source(),
            Ok(LegacyRegister::Reading {
                remaining,
                total,
                flags,
            }) => {
                let percent = round_percent(remaining, total);
                self.phase = Phase::Finished;
                // No charge bit here: the flags byte of this layout comes from
                // the task brief, and the kernel reads the same answer as a
                // coarse level plus a status byte at a different offset (see the
                // divergence note on parse_legacy_register). Two incompatible
                // readings of one byte cannot both be a proven charge bit, so the
                // answer is "the device did not tell us": `None`, and the note
                // keeps the raw flags so a capture can still be compared.
                let _ = flags;
                Step::Done(Reading::without_charge(
                    percent,
                    format!("HID++ 1.0 register 0x07 {remaining}/{total} steps (charge bit unverified)"),
                ))
            }
            Err(error) => self.reject(error),
        }
    }
}

/// What a HID++ 1.0 battery register answer turned out to be.
enum LegacyRegister {
    /// The device answered but reports no level steps at all.
    NoLevels,
    Reading {
        remaining: u8,
        total: u8,
        flags: u8,
    },
}

/// Decode the HID++ 1.0 battery-status answer.
///
/// Layout used here (from the task brief, which frames it as the HID++ 1.0
/// battery register): [0x10, dev, 0x07, flags, remaining, total, 0x00] with
/// flags bit 7 = charging, and the percentage computed from the step fraction.
///
/// Divergence, deliberately kept visible: the Linux kernel reads the same
/// register differently — hidpp10_query_battery_status takes
/// response.rap.params[0] as a coarse 0..=7 level code and params[1] as a
/// status byte (0x00 discharging, 0x21 standard charging, 0x22 complete,
/// 0x23 error, 0x24 fast, 0x25 slow, 0x26 topping), which yields no fraction at
/// all. Both readings cannot be right, and with no Logitech hardware available
/// here neither can be checked. The step-fraction layout is implemented because
/// it is the one that produces a percentage, and it is guarded so a
/// kernel-shaped answer cannot become a plausible-looking number: total of 0
/// (every kernel discharging answer) is refused instead of divided.
fn parse_legacy_register(report: &[u8]) -> Result<LegacyRegister, Error> {
    if report.len() < SHORT_LEN {
        return Err(Error::short(report.len(), SHORT_LEN));
    }
    if report[2] != HIDPP10_BATTERY_REGISTER {
        return Err(Error::unexpected(format!(
            "HID++ 1.0 answer echoed register 0x{:02X}, not 0x07",
            report[2]
        )));
    }
    let flags = report[3];
    let remaining = report[4];
    let total = report[5];
    if total == 0 {
        return Ok(LegacyRegister::NoLevels);
    }
    if remaining > total {
        return Err(Error::OutOfRange(i64::from(remaining)));
    }
    Ok(LegacyRegister::Reading {
        remaining,
        total,
        flags,
    })
}

/// round(remaining / total * 100) without floating point.
fn round_percent(remaining: u8, total: u8) -> u8 {
    let scaled = u32::from(remaining) * 100 + u32::from(total) / 2;
    let percent = scaled / u32::from(total);
    percent.min(100) as u8
}

/// Interpolate VOLTAGE_CURVE; values outside it clamp to 0 or 100.
fn voltage_to_percent(millivolts: u16) -> u8 {
    let (top_mv, top_pct) = VOLTAGE_CURVE[0];
    if millivolts >= top_mv {
        return top_pct;
    }
    let (bottom_mv, bottom_pct) = VOLTAGE_CURVE[VOLTAGE_CURVE.len() - 1];
    if millivolts <= bottom_mv {
        return bottom_pct;
    }
    for pair in VOLTAGE_CURVE.windows(2) {
        let (high_mv, high_pct) = pair[0];
        let (low_mv, low_pct) = pair[1];
        if millivolts <= high_mv && millivolts >= low_mv {
            let span_mv = i32::from(high_mv - low_mv);
            let span_pct = i32::from(high_pct) - i32::from(low_pct);
            let offset = i32::from(millivolts - low_mv);
            // Round half up; every term is non-negative here.
            let delta = (span_pct * offset + span_mv / 2) / span_mv;
            return (i32::from(low_pct) + delta) as u8;
        }
    }
    bottom_pct
}

/// Names for the 0x1004 status byte (0..=7), per the unifiedBattery page.
fn unified_status_name(status: u8) -> &'static str {
    match status {
        0 => "discharging",
        1 => "charging",
        2 => "charging nearly full",
        3 => "full",
        4 => "charging slowly",
        5 => "invalid battery",
        6 => "thermal error",
        7 => "charging error",
        _ => "unknown status",
    }
}

/// Names for the 0x1004 coarse level byte (1, 2, 4, 8).
fn unified_level_name(level: u8) -> &'static str {
    match level {
        1 => "critical",
        2 => "low",
        4 => "good",
        8 => "full",
        _ => "unknown level",
    }
}

// ---- report builders ----------------------------------------------------

fn function_byte(function: u8) -> u8 {
    (function << 4) | SOFTWARE_ID
}

/// getFeatureIndex: root feature 0x0000, function 0, one big-endian u16.
fn feature_index_query(dev: u8, feature: u16) -> Vec<u8> {
    vec![
        REPORT_SHORT,
        dev,
        ROOT_FEATURE_INDEX,
        function_byte(ROOT_FN_GET_FEATURE_INDEX),
        (feature >> 8) as u8,
        (feature & 0xFF) as u8,
        0x00,
    ]
}

/// A parameterless feature call: seven bytes, three zero params.
fn feature_call(dev: u8, feature_index: u8, function: u8) -> Vec<u8> {
    vec![
        REPORT_SHORT,
        dev,
        feature_index,
        function_byte(function),
        0x00,
        0x00,
        0x00,
    ]
}

/// HID++ 1.0 register read: [0x10, dev, register, 0x00, 0x00, 0x00, 0x00].
fn legacy_register_query(dev: u8) -> Vec<u8> {
    vec![
        REPORT_SHORT,
        dev,
        HIDPP10_BATTERY_REGISTER,
        0x00,
        0x00,
        0x00,
        0x00,
    ]
}

/// Accept only a report this driver understands, with the length its own report
/// id promises. Nothing is guessed from a truncated or foreign report.
fn check_report(report: &[u8]) -> Result<(), Error> {
    match report.first() {
        None => Err(Error::short(0, SHORT_LEN)),
        Some(&REPORT_SHORT) => {
            if report.len() >= SHORT_LEN {
                Ok(())
            } else {
                Err(Error::short(report.len(), SHORT_LEN))
            }
        }
        Some(&REPORT_LONG) => {
            if report.len() >= LONG_LEN {
                Ok(())
            } else {
                Err(Error::short(report.len(), LONG_LEN))
            }
        }
        Some(&other) => Err(Error::unexpected(format!(
            "report id 0x{other:02X} is not a HID++ report"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Directly attached device; every fixture below answers on it unless a test
    /// says otherwise.
    const DEV: u8 = 0xFF;

    /// A plausible Unifying receiver: Logitech vendor id, HID++ vendor usage page.
    fn driver() -> Driver {
        Driver::new(LOGITECH_VID, 0xC52B, 0xFF00, "Logitech USB Receiver")
    }

    fn send(step: Step) -> Vec<u8> {
        match step {
            Step::Send(bytes) => bytes,
            other => panic!("expected Send, got {other:?}"),
        }
    }

    fn done(step: Step) -> Reading {
        match step {
            Step::Done(reading) => reading,
            other => panic!("expected Done, got {other:?}"),
        }
    }

    fn failed(step: Step) -> Error {
        match step {
            Step::Fail(error) => error,
            other => panic!("expected Fail, got {other:?}"),
        }
    }

    /// A short HID++ report: header (report id, device index, feature index,
    /// function << 4 | software id) followed by three parameter bytes.
    fn reply(dev: u8, feature_index: u8, function: u8, params: [u8; 3]) -> Vec<u8> {
        vec![
            REPORT_SHORT,
            dev,
            feature_index,
            function_byte(function),
            params[0],
            params[1],
            params[2],
        ]
    }

    /// The same answer carried in a 20-byte long report (report id 0x11).
    fn long_reply(dev: u8, feature_index: u8, function: u8, params: [u8; 3]) -> Vec<u8> {
        let mut report = vec![REPORT_LONG, dev, feature_index, function_byte(function)];
        report.extend_from_slice(&params);
        report.resize(LONG_LEN, 0x00);
        report
    }

    /// A HID++ 1.0 register answer. Unlike the 2.0 header there is no
    /// function/software-id nibble here: byte 2 echoes the register address and
    /// the three data bytes start at byte 3, per the task brief's layout
    /// (flags, remaining steps, total steps).
    fn legacy_reply(dev: u8, params: [u8; 3]) -> Vec<u8> {
        vec![
            REPORT_SHORT,
            dev,
            HIDPP10_BATTERY_REGISTER,
            params[0],
            params[1],
            params[2],
            0x00,
        ]
    }

    /// getFeatureIndex answer for "this device does not have that feature".
    fn absent(dev: u8) -> Vec<u8> {
        reply(
            dev,
            ROOT_FEATURE_INDEX,
            ROOT_FN_GET_FEATURE_INDEX,
            [0x00, 0x00, 0x00],
        )
    }

    /// getFeatureIndex answer carrying a real feature index.
    fn found(dev: u8, index: u8) -> Vec<u8> {
        reply(
            dev,
            ROOT_FEATURE_INDEX,
            ROOT_FN_GET_FEATURE_INDEX,
            [index, 0x00, 0x00],
        )
    }

    /// Feed "feature absent" answers until the driver asks for the given feature
    /// on DEV, then hand that request back.
    fn walk_to_feature(d: &mut Driver, feature: u16) -> Vec<u8> {
        let mut step = d.start();
        loop {
            let request = send(step);
            if request[2] != ROOT_FEATURE_INDEX {
                panic!("expected a getFeatureIndex request, got {request:02X?}");
            }
            let asked = (u16::from(request[4]) << 8) | u16::from(request[5]);
            if asked == feature {
                return request;
            }
            step = d.feed(&absent(request[1]));
        }
    }

    /// Feed "feature absent" answers until the HID++ 1.0 register read.
    fn walk_to_legacy(d: &mut Driver) -> Vec<u8> {
        let mut step = d.start();
        loop {
            let request = send(step);
            if request[2] == HIDPP10_BATTERY_REGISTER {
                return request;
            }
            assert_eq!(
                request[2], ROOT_FEATURE_INDEX,
                "expected a feature query or the register read, got {request:02X?}"
            );
            step = d.feed(&absent(request[1]));
        }
    }

    fn legacy_query_for(dev: u8) -> Vec<u8> {
        vec![
            REPORT_SHORT,
            dev,
            HIDPP10_BATTERY_REGISTER,
            0x00,
            0x00,
            0x00,
            0x00,
        ]
    }

    /// Reply that means "nothing on this device index" for whatever the driver
    /// asked there.
    fn nothing_here(request: &[u8]) -> Vec<u8> {
        let dev = request[1];
        if request[2] == ROOT_FEATURE_INDEX {
            absent(dev)
        } else if request[2] == HIDPP10_BATTERY_REGISTER {
            legacy_reply(dev, [0x00, 0x00, 0x00])
        } else {
            panic!("unexpected request {request:02X?}");
        }
    }

    // ---- matching -------------------------------------------------------

    /// Logitech's HID++ vendor id is 0x046D. The other vendors listed here are
    /// the peripherals actually present on this machine.
    #[test]
    fn matches_only_logitech_devices() {
        assert!(matches(0x046D, 0xC52B, "USB Receiver", 0xFF00));
        assert!(matches(0x046D, 0x0000, "", 0x0000));
        assert!(!matches(0x0B05, 0x1ACE, "ROG Omni", 0xFF00));
        assert!(!matches(0x045E, 0x0B13, "Xbox Wireless Controller", 0x0001));
    }

    // ---- HID++ 2.0: feature index ---------------------------------------

    /// Root feature 0x0000 function 0 takes the wanted 16-bit feature id as its
    /// first parameter, big-endian; Solaar builds the same report with
    /// device.request(0x0000, struct.pack("!H", feature)), and byte 3 is
    /// function<<4|swId, so a software id of 0 makes it 0x00.
    #[test]
    fn start_asks_for_the_unified_battery_feature_index() {
        let mut d = driver();
        assert_eq!(
            send(d.start()),
            vec![0x10, 0xFF, 0x00, 0x00, 0x10, 0x04, 0x00]
        );
    }

    /// openlogi 0x1004 unifiedBattery: function 0 is get_capabilities and its
    /// request payload is three zero bytes, i.e. the report
    /// [0x10, dev, featureIndex, 0x00, 0x00, 0x00, 0x00].
    #[test]
    fn feature_index_answer_sends_the_capabilities_query() {
        let mut d = driver();
        let _ = send(d.start());
        assert_eq!(
            send(d.feed(&found(DEV, 0x08))),
            vec![0x10, 0xFF, 0x08, 0x00, 0x00, 0x00, 0x00]
        );
    }

    /// A feature index of 0 is the documented "this device does not have the
    /// feature" answer (Solaar's FeaturesArray treats reply[0] == 0 as absent).
    /// It is an understood answer, so the driver asks for the next source.
    #[test]
    fn absent_feature_moves_to_the_next_source() {
        let mut d = driver();
        let _ = send(d.start());
        assert_eq!(
            send(d.feed(&absent(DEV))),
            vec![0x10, 0xFF, 0x00, 0x00, 0x10, 0x00, 0x00]
        );
    }

    /// HID++ 2.0 header echo: byte 2 repeats the feature index of the request
    /// (0x00 for root) and byte 3 repeats function<<4|swId. A report whose byte 3
    /// is not the echoed function nibble is not an answer to our question, so its
    /// byte 4 must not be read as a feature index.
    #[test]
    fn feature_index_in_the_third_byte_is_rejected() {
        let mut d = driver();
        let _ = send(d.start());
        let error = failed(d.feed(&[0x10, DEV, 0x00, 0x08, 0x00, 0x00, 0x00]));
        match error {
            Error::Unexpected { detail } => {
                assert!(detail.contains("header"), "detail was {detail:?}");
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    // ---- HID++ 2.0: 0x1004 unified battery ------------------------------

    /// Walk to the 0x1004 info read and return the reading it produces when the
    /// capability byte advertises a state-of-charge table.
    fn unified_reading(params: [u8; 3]) -> Reading {
        let mut d = driver();
        let _ = send(d.start());
        let _ = send(d.feed(&found(DEV, 0x08)));
        let caps = reply(DEV, 0x08, UNIFIED_FN_CAPABILITIES, [0x0F, 0x03, 0x00]);
        let info_request = send(d.feed(&caps));
        // The capability byte asked for the info call, which is function 1.
        assert_eq!(
            info_request,
            vec![REPORT_SHORT, DEV, 0x08, 0x10, 0x00, 0x00, 0x00]
        );
        done(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, params)))
    }

    /// openlogi 0x1004: the capability reply is [levels, flags] with flags bit 1
    /// set when a state-of-charge table exists, and get_battery_info is function
    /// 1 with payload [percentage, level, status]. Solaar calls it with
    /// feature_request(UNIFIED_BATTERY, 0x10), i.e. function byte 0x10.
    #[test]
    fn unified_battery_reports_percentage_and_charging() {
        let reading = unified_reading([94, 0x04, 0x01]);
        assert_eq!(reading.battery, 94);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("0x1004"), "note was {reading:?}");
        assert!(reading.note.contains("charging"), "note was {reading:?}");
        assert!(reading.note.contains("good"), "note was {reading:?}");
    }

    #[test]
    fn unified_battery_discharging_is_not_charging() {
        let reading = unified_reading([77, 0x04, 0x00]);
        assert_eq!(reading.battery, 77);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("discharging"));
    }

    #[test]
    fn unified_battery_full_is_charging() {
        let reading = unified_reading([100, 0x08, 0x03]);
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("full"));
    }

    /// A zero here is a genuine state-of-charge reading, because the capability
    /// byte promised a table. The app owns the "never render a fabricated 0 %"
    /// rule; this layer only refuses values it cannot stand behind.
    #[test]
    fn unified_battery_zero_percent_is_a_reading() {
        let reading = unified_reading([0, 0x01, 0x00]);
        assert_eq!(reading.battery, 0);
        assert_eq!(reading.charging, Some(false));
    }

    /// openlogi 0x1004: the raw state of charge only counts as a percentage when
    /// capability byte 1 bit 1 is set. Without that bit the first info byte is a
    /// placeholder, so the driver moves on instead of reporting it as a level.
    #[test]
    fn unified_battery_without_percentage_capability_is_skipped() {
        let mut d = driver();
        let _ = send(d.start());
        let _ = send(d.feed(&found(DEV, 0x08)));
        let caps = reply(DEV, 0x08, UNIFIED_FN_CAPABILITIES, [0x0F, 0x01, 0x00]);
        // Next source is 0x1000 batteryStatus: a getFeatureIndex request for it.
        assert_eq!(
            send(d.feed(&caps)),
            vec![0x10, DEV, 0x00, 0x00, 0x10, 0x00, 0x00]
        );
    }

    #[test]
    fn unified_battery_percentage_above_hundred_is_out_of_range() {
        let mut d = driver();
        let _ = send(d.start());
        let _ = send(d.feed(&found(DEV, 0x08)));
        let caps = reply(DEV, 0x08, UNIFIED_FN_CAPABILITIES, [0x0F, 0x03, 0x00]);
        let _ = send(d.feed(&caps));
        let error = failed(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [101, 0x04, 0x00])));
        assert_eq!(error, Error::OutOfRange(101));
    }

    // ---- HID++ 2.0: 0x1000 battery status -------------------------------

    /// openlogi 0x1000: get_battery_level_status (function 0) returns
    /// [dischargeLevel, nextLevel, status] and Solaar unpacks exactly that with
    /// "!BBB". Status 0 means discharging.
    #[test]
    fn status_feature_reports_a_discharging_level() {
        let mut d = driver();
        let request = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        assert_eq!(request, vec![0x10, DEV, 0x00, 0x00, 0x10, 0x00, 0x00]);
        let level_request = send(d.feed(&found(DEV, 0x07)));
        assert_eq!(
            level_request,
            vec![0x10, DEV, 0x07, 0x00, 0x00, 0x00, 0x00]
        );
        let reading = done(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [62, 50, 0x00])));
        assert_eq!(reading.battery, 62);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("0x1000"));
        assert!(reading.note.contains("next 50"));
    }

    #[test]
    fn status_feature_full_is_charging() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x07)));
        let reading = done(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [100, 100, 0x03])));
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("full"));
    }

    /// A zero level in this legacy layout means "no reading yet": Solaar turns it
    /// into None and openlogi into an unknown level for every non-discharging
    /// status. Reporting it as 0 % would break the project rule that a missing
    /// reading must never look like an empty battery.
    #[test]
    fn status_feature_zero_level_is_not_zero_percent() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x07)));
        // Next source is the 0x1001 voltage feature index query.
        assert_eq!(
            send(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [0, 0, 0x00]))),
            vec![0x10, DEV, 0x00, 0x00, 0x10, 0x01, 0x00]
        );
    }

    /// openlogi 0x1000 status values 5..=7 are invalid battery, thermal error and
    /// other charging error; none of them carries a trustworthy level.
    #[test]
    fn status_feature_charge_errors_are_skipped() {
        for status in [0x05u8, 0x06, 0x07] {
            let mut d = driver();
            let _ = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
            let _ = send(d.feed(&found(DEV, 0x07)));
            assert_eq!(
                send(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [80, 50, status]))),
                vec![0x10, DEV, 0x00, 0x00, 0x10, 0x01, 0x00],
                "status 0x{status:02X} should not produce a level"
            );
        }
    }

    // ---- HID++ 2.0: 0x1001 battery voltage ------------------------------

    /// openlogi 0x1001: the reply is [mV high, mV low, flags], big-endian
    /// millivolts, flags bit 7 = external power and bit 5 = critical; Solaar
    /// decodes it with struct.unpack(">HB", report[:3]). 0x0F8A = 3978 mV, which
    /// sits between the 3989 mV (80 %) and 3922 mV (70 %) points of the curve.
    #[test]
    fn voltage_is_estimated_from_the_curve() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let read_request = send(d.feed(&found(DEV, 0x03)));
        assert_eq!(
            read_request,
            vec![0x10, DEV, 0x03, 0x00, 0x00, 0x00, 0x00]
        );
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x80])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(true));
        assert!(
            reading.note.contains("estimated"),
            "a voltage derived percentage must say it is an estimate, note was {reading:?}"
        );
        assert!(reading.note.contains("3978 mV"));
    }

    /// The curve endpoints openlogi documents (3500 mV = 0 %, 4186 mV = 100 %)
    /// plus linear interpolation between the thirteen points.
    #[test]
    fn voltage_curve_endpoints_and_interpolation() {
        assert_eq!(voltage_to_percent(4186), 100);
        assert_eq!(voltage_to_percent(5000), 100);
        assert_eq!(voltage_to_percent(3500), 0);
        assert_eq!(voltage_to_percent(3000), 0);
        assert_eq!(voltage_to_percent(3811), 50);
        assert_eq!(voltage_to_percent(3646), 5);
        assert_eq!(voltage_to_percent(3579), 2);
        // 3978 mV is 56 of 67 mV above the 3922 mV point: 70 + 8.36 -> 78.
        assert_eq!(voltage_to_percent(3978), 78);
        // Between 3989 (80 %) and 4067 (90 %): 20 of 78 mV above 3989, so
        // 80 + 2.56 rounds to 83.
        assert_eq!(voltage_to_percent(4009), 83);
    }

    /// The curve is for one Li-Po cell (3500..4186 mV). A 20 V reading is a
    /// different pack, and folding it onto this curve would invent "100 %".
    #[test]
    fn voltage_outside_single_cell_range_is_skipped() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        // 0x4E20 = 20000 mV.
        let step = d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x4E, 0x20, 0x00]));
        assert_eq!(send(step), legacy_query_for(DEV));
    }

    // ---- HID++ 1.0 ------------------------------------------------------

    /// Task brief, HID++ 1.0 battery register: request
    /// [0x10, dev, 0x07, 0x00, 0x00, 0x00, 0x00] and reply
    /// [.., flags, remaining, total, ..], with the percentage computed as
    /// round(remaining / total * 100).
    ///
    /// The flags byte is *not* turned into a charge bit: the kernel reads the same
    /// answer as a coarse level plus a status byte at different offsets, so no bit
    /// here is proven to mean "charging". The reading keeps the level and says the
    /// charge bit is unverified.
    #[test]
    fn hidpp10_reports_a_step_fraction() {
        let mut d = driver();
        assert_eq!(walk_to_legacy(&mut d), legacy_query_for(DEV));
        let reading = done(d.feed(&legacy_reply(DEV, [0x80, 60, 100])));
        assert_eq!(reading.battery, 60);
        assert_eq!(reading.charging, None, "the 1.0 flags byte has no proven bit");
        assert!(reading.note.contains("60/100"), "note was {reading:?}");
        assert!(
            reading.note.contains("charge bit unverified"),
            "note was {reading:?}"
        );
    }

    #[test]
    fn hidpp10_rounds_the_fraction() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        // 1 of 3 steps -> 33 %.
        let reading = done(d.feed(&legacy_reply(DEV, [0x00, 1, 3])));
        assert_eq!(reading.battery, 33);
        assert_eq!(reading.charging, None);
    }

    /// Task brief: a total of 0 means the device reports no level steps. That is
    /// an understood but useless answer, so the driver moves to the next device
    /// index instead of dividing by zero or calling it empty.
    #[test]
    fn hidpp10_zero_total_moves_to_the_next_device_index() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        let step = d.feed(&legacy_reply(DEV, [0x00, 0x00, 0x00]));
        // Device index 1 now gets the unified battery feature query.
        assert_eq!(send(step), vec![0x10, 0x01, 0x00, 0x00, 0x10, 0x04, 0x00]);
    }

    #[test]
    fn hidpp10_remaining_above_total_is_out_of_range() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        let error = failed(d.feed(&legacy_reply(DEV, [0x00, 90, 50])));
        assert_eq!(error, Error::OutOfRange(90));
    }

    #[test]
    fn percentage_rounding_edges() {
        assert_eq!(round_percent(100, 100), 100);
        assert_eq!(round_percent(0, 100), 0);
        assert_eq!(round_percent(1, 200), 1);
        assert_eq!(round_percent(2, 5), 40);
        assert_eq!(round_percent(1, 4), 25);
        assert_eq!(round_percent(3, 8), 38);
    }

    // ---- device index walk ----------------------------------------------

    /// HID++ addresses 0xFF for a directly attached device and 1..=6 for receiver
    /// slots; the driver tries each and every one before failing.
    #[test]
    fn the_driver_tries_every_device_index_and_only_then_fails() {
        let mut d = driver();
        let mut step = d.start();
        let mut seen = Vec::new();
        loop {
            let request = match step {
                Step::Send(bytes) => bytes,
                Step::Fail(error) => {
                    assert!(
                        matches!(error, Error::NoReading(_)),
                        "expected NoReading once every index is spent, got {error:?}"
                    );
                    break;
                }
                Step::Done(reading) => panic!("unexpected reading {reading:?}"),
            };
            assert!(seen.len() < 64, "the walk is not terminating");
            seen.push(request[1]);
            step = d.feed(&nothing_here(&request));
        }
        let expected: Vec<u8> = DEVICE_INDICES
            .iter()
            .flat_map(|dev| std::iter::repeat(*dev).take(SOURCES.len()))
            .collect();
        assert_eq!(seen, expected);
    }

    /// The answer header carries the device index it came from, so a report
    /// addressed to another slot is not an answer for the one being asked.
    #[test]
    fn a_reply_for_another_device_index_moves_on() {
        let mut d = driver();
        let _ = send(d.start());
        let step = d.feed(&found(0x02, 0x08));
        assert_eq!(send(step), vec![0x10, 0x01, 0x00, 0x00, 0x10, 0x04, 0x00]);
    }

    // ---- report hygiene -------------------------------------------------

    /// A short report is seven bytes and a long report is twenty; anything
    /// shorter than its own report id promises is truncated and is refused.
    #[test]
    fn truncated_reports_are_rejected() {
        let mut d = driver();
        let _ = send(d.start());
        assert_eq!(
            failed(d.feed(&[0x10, DEV, 0x00])),
            Error::ShortReport { got: 3, need: 7 }
        );

        let mut d = driver();
        let _ = send(d.start());
        let mut short_long = long_reply(DEV, 0x00, 0x00, [0x08, 0x00, 0x00]);
        short_long.truncate(10);
        assert_eq!(
            failed(d.feed(&short_long)),
            Error::ShortReport { got: 10, need: 20 }
        );
    }

    /// Only report ids 0x10 and 0x11 are HID++ reports. HID++ 2.0 error replies
    /// arrive as a 0xFF report, so this check is also what keeps an error code
    /// from being read as a battery level.
    #[test]
    fn foreign_report_ids_are_rejected() {
        let mut d = driver();
        let _ = send(d.start());
        let error = failed(d.feed(&[0x12, DEV, 0x00, 0x00, 0x00, 0x00, 0x00]));
        match error {
            Error::Unexpected { detail } => {
                assert!(detail.contains("0x12"), "detail was {detail:?}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }

        let mut d = driver();
        let _ = send(d.start());
        let error = failed(d.feed(&[0xFF, DEV, ROOT_FEATURE_INDEX, 0x00, 0x08, 0x00, 0x00]));
        assert!(matches!(error, Error::Unexpected { .. }), "got {error:?}");
    }

    /// A long report is a legal answer to a short request: same header, sixteen
    /// parameter bytes. It is accepted rather than refused.
    #[test]
    fn long_reports_are_accepted() {
        let mut d = driver();
        let _ = send(d.start());
        let answer = long_reply(
            DEV,
            ROOT_FEATURE_INDEX,
            ROOT_FN_GET_FEATURE_INDEX,
            [0x08, 0x00, 0x00],
        );
        assert_eq!(
            send(d.feed(&answer)),
            vec![0x10, DEV, 0x08, 0x00, 0x00, 0x00, 0x00]
        );
    }

    /// Read-only proof (PRD hard rule 1): walking the whole chain emits only
    /// seven-byte report-id-0x10 queries, and every parameter byte is either the
    /// requested feature id or zero. There is no write, no lighting, DPI, polling
    /// rate, macro or firmware report anywhere in the sequence.
    #[test]
    fn every_request_is_a_short_query() {
        let mut d = driver();
        let mut step = d.start();
        let mut requests = Vec::new();
        loop {
            let request = match step {
                Step::Send(bytes) => bytes,
                Step::Fail(_) => break,
                Step::Done(reading) => panic!("unexpected reading {reading:?}"),
            };
            assert!(requests.len() < 64, "the walk is not terminating");
            assert_eq!(request.len(), SHORT_LEN, "request {request:02X?}");
            assert_eq!(request[0], REPORT_SHORT, "request {request:02X?}");
            if request[2] == ROOT_FEATURE_INDEX {
                assert_eq!(request[3], 0x00, "root function/software id, {request:02X?}");
                assert_eq!(request[6], 0x00, "padding, {request:02X?}");
                let asked = (u16::from(request[4]) << 8) | u16::from(request[5]);
                assert!(
                    [
                        UNIFIED_BATTERY_FEATURE,
                        BATTERY_STATUS_FEATURE,
                        BATTERY_VOLTAGE_FEATURE
                    ]
                    .contains(&asked),
                    "asked for a feature that is not a battery read: 0x{asked:04X}"
                );
            } else if request[2] == HIDPP10_BATTERY_REGISTER {
                assert_eq!(&request[3..], &[0x00, 0x00, 0x00, 0x00]);
            } else {
                panic!("unexpected request {request:02X?}");
            }
            requests.push(request.clone());
            step = d.feed(&nothing_here(&request));
        }
        assert_eq!(requests.len(), DEVICE_INDICES.len() * SOURCES.len());
    }

    /// The driver answers exactly once. A second report cannot silently replace a
    /// reading that was already handed out.
    #[test]
    fn a_finished_driver_refuses_further_reports() {
        let mut d = driver();
        let _ = send(d.start());
        let _ = send(d.feed(&found(DEV, 0x08)));
        let _ = send(d.feed(&reply(
            DEV,
            0x08,
            UNIFIED_FN_CAPABILITIES,
            [0x0F, 0x03, 0x00],
        )));
        let _ = done(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [50, 0x04, 0x00])));
        let error = failed(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [10, 0x01, 0x00])));
        assert!(matches!(error, Error::Unexpected { .. }), "got {error:?}");
    }
}
