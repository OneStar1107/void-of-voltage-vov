//! Logitech HID++ reader (HID++ 2.0 features + HID++ 1.0 battery registers).
//!
//! Read-only battery queries over Logitech's HID++ protocol. The driver never
//! writes anything: every report it emits is a seven-byte short query template
//! (report id 0x10), and the only registers/functions it touches are battery
//! *reads* — see the every_request_is_a_short_query test for the mechanical
//! proof. The transport may promote a 2.0 request to the long report id 0x11
//! when the endpoint exposes a long collection (see vov-hid hidpp_io).
//!
//! # Layered sources
//!
//! | feature   | real name          | what it gives                           |
//! |-----------|--------------------|-----------------------------------------|
//! | 0x1004    | unifiedBattery     | state of charge + coarse level + status |
//! | 0x1000    | batteryStatus      | legacy level + next level + status      |
//! | 0x1001    | batteryVoltage     | millivolts + charge flags               |
//! | 0x1F20    | ADC measurement    | headset millivolts + link/charging bits |
//! | 0x0104    | CentPP SoC         | headset state of charge + charging bit  |
//! | reg 0x0D  | HID++ 1.0 charge   | percentage + charge state nibble         |
//! | reg 0x07  | HID++ 1.0 status   | coarse level (format A) or percent (B)  |
//!
//! Evidence: openlogi.org 0x1004/0x1000/0x1001 pages, Solaar's documented
//! layouts, myfinder-device-battery's logitech reader and print tests,
//! Wireless-Device-Battery-Monitor's logitech driver, and the Octans hidpp.c
//! decoder. The 0x1000 `full + level 0` reading and the 0x1004 coarse fallback
//! come from Octans and are marked with their evidence level in the comments.
//!
//! # Report layout
//!
//! A short report (id 0x10) is seven bytes:
//! [report id, device index, feature index, function << 4 | software id, p0, p1, p2].
//! A long report (id 0x11) is the same header followed by sixteen parameter
//! bytes. HID++ 2.0 errors and HID++ 1.0 errors are reports whose byte 2 is
//! 0xFF (2.0) or 0x8F (1.0): [id, dev, 0xFF/0x8F, feature (or 0x81), function|sw
//! (or register), error code, ...]. They name the request they answer, so only
//! an error that echoes the pending request is handled.
//!
//! HID++ 1.0 register reads are [0x10, dev, 0x81, register, 0, 0, 0] and their
//! answers echo [.., 0x81, register, ...] with parameters from byte 4 on. The
//! older layout in this file read byte 2 as the register and byte 3 as flags;
//! that is not the HID++ 1.0 framing every reference uses and is gone.
//!
//! # Device index walk
//!
//! HID++ addresses either a directly attached device (0xFF) or one of the six
//! slots of a Unifying/Lightspeed receiver (1..=6). Each candidate is pinged
//! first; a ping error 0x01 means an old HID++ 1.0 device (registers only),
//! slot errors move straight to the next index, and 0x0B (resource error)
//! gets one wake-up retry after 80 ms. A silent slot may be a parked mouse: the
//! transport asks on_timeout for the documented 60 ms / 1200 ms wake retry.
//! Bluetooth HID++ answers on index 0x00 first and falls back to 0xFF.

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
/// Non-zero HID++ software id: 0 is the notification software id in every
/// reference implementation (Solaar 0x0B, LGSTrayEx 0x0A, OpenRGB 0x07,
/// libratbag 0x08, G HUB 0x0D); 0x0C stays distinct from all of them.
const SOFTWARE_ID: u8 = 0x0C;

/// Root feature (0x0000), function 0: "which feature index owns this id?".
const ROOT_FEATURE_INDEX: u8 = 0x00;
const ROOT_FN_GET_FEATURE_INDEX: u8 = 0x00;
const ROOT_FN_PING: u8 = 0x01;
const PING_PARAM: u8 = 0x5A;

const UNIFIED_BATTERY_FEATURE: u16 = 0x1004;
const BATTERY_STATUS_FEATURE: u16 = 0x1000;
const BATTERY_VOLTAGE_FEATURE: u16 = 0x1001;
const ADC_MEASUREMENT_FEATURE: u16 = 0x1F20;
const CENTPP_SOC_FEATURE: u16 = 0x0104;

const UNIFIED_FN_CAPABILITIES: u8 = 0x00;
const UNIFIED_FN_INFO: u8 = 0x01;
const STATUS_FN_LEVEL: u8 = 0x00;
const VOLTAGE_FN_READ: u8 = 0x00;
const ADC_FN_READ: u8 = 0x00;
const CENTPP_FN_SOC: u8 = 0x00;

/// Capability byte 1, bit 1: the device has a state-of-charge table, so the
/// first byte of get_battery_info really is a percentage.
const CAP_PERCENTAGE: u8 = 0x02;

/// HID++ 1.0 register read sub-id and the two battery registers, in read order.
const HIDPP10_READ_REGISTER: u8 = 0x81;
const HIDPP10_BATTERY_CHARGE_REGISTER: u8 = 0x0D;
const HIDPP10_BATTERY_STATUS_REGISTER: u8 = 0x07;

/// Error frame markers in byte 2 of a report.
const ERROR_2_0: u8 = 0xFF;
const ERROR_1_0: u8 = 0x8F;

/// 0x01 on a HID++ 2.0 request: the device speaks HID++ 1.0 instead.
const ERR_OLD_PROTOCOL: u8 = 0x01;
/// Resource error: the receiver/device is waking; retry once after 80 ms.
const ERR_RESOURCE: u8 = 0x0B;

/// 0xFF is a directly attached device; 1..=6 are receiver slots.
pub const DEVICE_INDICES: [u8; 7] = [0xFF, 1, 2, 3, 4, 5, 6];
/// Bluetooth HID++ answers on index 0x00 first; 0xFF is the fallback.
pub const BLUETOOTH_INDICES: [u8; 2] = [0x00, 0xFF];
/// LIGHTSPEED passthrough receivers that relay one paired device on slot 1.
pub const PASSTHROUGH_RECEIVER_INDICES: [u8; 1] = [1];
/// Wired passthrough devices answer directly on 0xFF.
pub const PASSTHROUGH_WIRED_INDICES: [u8; 1] = [0xFF];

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

/// Which battery source of the HID++ tree to try, in descending priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// 0x1004 unifiedBattery: percentage plus status.
    Unified,
    /// 0x1000 batteryStatus: legacy level.
    Status,
    /// 0x1001 batteryVoltage: millivolts only.
    Voltage,
    /// 0x1F20 ADC measurement: headset millivolts + link/charge flags.
    Adc,
    /// 0x0104 CentPP SoC: headset percentage + charging bit.
    Centpp,
    /// HID++ 1.0 register 0x0D: percentage + charge state nibble.
    LegacyCharge,
    /// HID++ 1.0 register 0x07: coarse level (format A) or direct percent (B).
    LegacyStatus,
}

const SOURCES: [Source; 7] = [
    Source::Unified,
    Source::Status,
    Source::Voltage,
    Source::Adc,
    Source::Centpp,
    Source::LegacyCharge,
    Source::LegacyStatus,
];

/// Index into SOURCES of the first HID++ 1.0 register source.
const LEGACY_START: usize = 5;

fn source_is_legacy(source: Source) -> bool {
    matches!(source, Source::LegacyCharge | Source::LegacyStatus)
}

/// What the driver has asked for and is waiting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Root ping (function 1): is there a device at this index?
    Ping,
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
    /// 0x1F20 function 0, ADC measurement.
    Adc { index: u8 },
    /// 0x0104 function 0, CentPP state of charge.
    Centpp { index: u8 },
    /// HID++ 1.0 register read (sub-id 0x81) of one battery register.
    LegacyRegister { register: u8 },
    /// Already answered with Done or Fail.
    Finished,
}

impl Phase {
    /// The (byte 2, byte 3) header an answer or error frame must echo for the
    /// request this phase emitted: feature index and function/software-id byte,
    /// or 0x81/register for a HID++ 1.0 register read.
    fn signature(self) -> Option<(u8, u8)> {
        Some(match self {
            Phase::Ping => (ROOT_FEATURE_INDEX, function_byte(ROOT_FN_PING)),
            Phase::FeatureQuery { .. } => (
                ROOT_FEATURE_INDEX,
                function_byte(ROOT_FN_GET_FEATURE_INDEX),
            ),
            Phase::UnifiedCapabilities { index } => (index, function_byte(UNIFIED_FN_CAPABILITIES)),
            Phase::UnifiedInfo { index } => (index, function_byte(UNIFIED_FN_INFO)),
            Phase::StatusLevel { index } => (index, function_byte(STATUS_FN_LEVEL)),
            Phase::Voltage { index } => (index, function_byte(VOLTAGE_FN_READ)),
            Phase::Adc { index } => (index, function_byte(ADC_FN_READ)),
            Phase::Centpp { index } => (index, function_byte(CENTPP_FN_SOC)),
            Phase::LegacyRegister { register } => (HIDPP10_READ_REGISTER, register),
            Phase::Finished => return None,
        })
    }
}

pub struct Driver {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub product: String,
    /// Device indices to walk: 0xFF + receiver slots by default, 0x00/0xFF for
    /// Bluetooth, one fixed index for a passthrough receiver or wired device.
    indices: &'static [u8],
    /// Whether the HID++ 1.0 battery registers may be read (needs a short
    /// collection; disabled for Bluetooth and HID++ 2.0-only passthrough).
    legacy: bool,
    /// Cursor into `indices`.
    slot: usize,
    /// Cursor into SOURCES.
    source: usize,
    phase: Phase,
    /// 0x0B resource-error retries left for the request that is pending.
    wake_retries: u8,
    /// Silent-ping wake retries left for the current slot (one, receiver only).
    silent_retries: u8,
    /// Back-off the transport must wait before writing the next report.
    delay_ms: u32,
    /// Read timeout override for the next report (0x0B / wake retries).
    read_timeout_ms: Option<u32>,
    /// 0x1004 capability byte 1 bit 1: the SoC byte is a real percentage.
    unified_soc: bool,
}

impl Driver {
    pub fn new(vid: u16, pid: u16, usage_page: u16, product: &str) -> Self {
        Self::with_indices(vid, pid, usage_page, product, &DEVICE_INDICES)
    }

    /// A driver that walks the given device indices instead of the default
    /// 0xFF + slot 1..=6 list (Bluetooth: 0x00 first, then 0xFF).
    pub fn with_indices(
        vid: u16,
        pid: u16,
        usage_page: u16,
        product: &str,
        indices: &'static [u8],
    ) -> Self {
        Self {
            vid,
            pid,
            usage_page,
            product: product.to_string(),
            indices,
            legacy: true,
            slot: 0,
            source: 0,
            phase: Phase::FeatureQuery {
                feature: UNIFIED_BATTERY_FEATURE,
            },
            wake_retries: 0,
            silent_retries: 0,
            delay_ms: 0,
            read_timeout_ms: None,
            unified_soc: false,
        }
    }

    /// Walk a different device-index list than the default one (Bluetooth uses
    /// 0x00 first and then 0xFF; passthrough endpoints have one fixed index).
    pub fn use_indices(mut self, indices: &'static [u8]) -> Self {
        self.indices = indices;
        self
    }

    /// HID++ 2.0-only devices (Bluetooth, PRO X3 SUPERSTRIKE passthrough) reject
    /// the HID++ 1.0 registers; do not probe them.
    pub fn without_legacy(mut self) -> Self {
        self.legacy = false;
        self
    }

    /// Milliseconds the transport should wait before writing the next report.
    /// Non-zero only after an error frame that asked for a wake-up back-off.
    pub fn take_delay_ms(&mut self) -> u32 {
        std::mem::take(&mut self.delay_ms)
    }

    /// Read timeout override for the next answer, set by the same back-offs.
    pub fn take_read_timeout_ms(&mut self) -> Option<u32> {
        self.read_timeout_ms.take()
    }

    fn is_bluetooth(&self) -> bool {
        self.indices.contains(&0x00)
    }

    /// Emit the first query: ping the first device index for this endpoint.
    pub fn start(&mut self) -> Step {
        self.slot = 0;
        self.source = 0;
        self.delay_ms = 0;
        self.read_timeout_ms = None;
        self.unified_soc = false;
        self.begin_slot()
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
        let Some(&dev) = self.indices.get(self.slot) else {
            return self.reject(Error::unexpected(
                "driver has no device index left to wait on",
            ));
        };
        if report[1] != dev {
            // Not the slot we asked: this candidate never answered, so move on
            // instead of reading somebody else's payload as a battery level.
            return self.advance_device();
        }
        if report[2] == ERROR_2_0 || report[2] == ERROR_1_0 {
            return self.on_error_frame(report);
        }
        match self.phase {
            Phase::Ping => self.on_ping(report),
            Phase::FeatureQuery { feature } => self.on_feature_index(report, dev, feature),
            Phase::UnifiedCapabilities { index } => {
                self.on_unified_capabilities(report, dev, index)
            }
            Phase::UnifiedInfo { index } => self.on_unified_info(report, index),
            Phase::StatusLevel { index } => self.on_status_level(report, index),
            Phase::Voltage { index } => self.on_voltage(report, index),
            Phase::Adc { index } => self.on_adc(report, index),
            Phase::Centpp { index } => self.on_centpp(report, index),
            Phase::LegacyRegister { register } => self.on_legacy_register(report, register),
            Phase::Finished => Step::Fail(Error::unexpected("driver already finished")),
        }
    }

    /// The transport timed out waiting for an answer to the pending request.
    ///
    /// A receiver slot that stayed silent during the ping may hold a parked
    /// 2.4G mouse that swallowed the first packet: retry the ping once after
    /// 60 ms with a 1200 ms window (Octans, measured on a PRO X SUPERLIGHT).
    /// Any other silence means this slot is not answering right now; skip its
    /// remaining sources and ping the next index instead of aborting the walk.
    pub fn on_timeout(&mut self) -> Step {
        if self.phase == Phase::Ping && self.silent_retries > 0 && !self.is_bluetooth() {
            self.silent_retries -= 1;
            self.delay_ms = 60;
            self.read_timeout_ms = Some(1200);
            return Step::Send(self.current_request());
        }
        self.advance_device()
    }

    // ---- step machine ---------------------------------------------------

    /// Set the phase and send a fresh request; every new request gets one
    /// resource-error retry.
    fn issue(&mut self, phase: Phase, report: Vec<u8>) -> Step {
        self.phase = phase;
        self.wake_retries = 1;
        Step::Send(report)
    }

    /// Emit the ping for the current device index.
    fn begin_slot(&mut self) -> Step {
        let Some(&dev) = self.indices.get(self.slot) else {
            return self.finish_no_reading();
        };
        self.source = 0;
        self.silent_retries = 1;
        self.issue(Phase::Ping, ping_query(dev))
    }

    /// Send the first query of the current (device, source) pair.
    fn begin_source(&mut self) -> Step {
        loop {
            if self.source >= SOURCES.len() {
                return self.advance_device();
            }
            let Some(&dev) = self.indices.get(self.slot) else {
                return self.finish_no_reading();
            };
            let source = SOURCES[self.source];
            if source_is_legacy(source) && !self.legacy {
                self.source += 1;
                continue;
            }
            return match source {
                Source::Unified => self.issue(
                    Phase::FeatureQuery {
                        feature: UNIFIED_BATTERY_FEATURE,
                    },
                    feature_index_query(dev, UNIFIED_BATTERY_FEATURE),
                ),
                Source::Status => self.issue(
                    Phase::FeatureQuery {
                        feature: BATTERY_STATUS_FEATURE,
                    },
                    feature_index_query(dev, BATTERY_STATUS_FEATURE),
                ),
                Source::Voltage => self.issue(
                    Phase::FeatureQuery {
                        feature: BATTERY_VOLTAGE_FEATURE,
                    },
                    feature_index_query(dev, BATTERY_VOLTAGE_FEATURE),
                ),
                Source::Adc => self.issue(
                    Phase::FeatureQuery {
                        feature: ADC_MEASUREMENT_FEATURE,
                    },
                    feature_index_query(dev, ADC_MEASUREMENT_FEATURE),
                ),
                Source::Centpp => self.issue(
                    Phase::FeatureQuery {
                        feature: CENTPP_SOC_FEATURE,
                    },
                    feature_index_query(dev, CENTPP_SOC_FEATURE),
                ),
                Source::LegacyCharge => self.issue(
                    Phase::LegacyRegister {
                        register: HIDPP10_BATTERY_CHARGE_REGISTER,
                    },
                    legacy_register_query(dev, HIDPP10_BATTERY_CHARGE_REGISTER),
                ),
                Source::LegacyStatus => self.issue(
                    Phase::LegacyRegister {
                        register: HIDPP10_BATTERY_STATUS_REGISTER,
                    },
                    legacy_register_query(dev, HIDPP10_BATTERY_STATUS_REGISTER),
                ),
            };
        }
    }

    /// This source cannot answer, or has no trustworthy value: try the next
    /// one, moving to the next device index once all sources are spent.
    fn advance_source(&mut self) -> Step {
        self.source += 1;
        self.begin_source()
    }

    /// This device index never answered (or the slot is empty): ping the next.
    fn advance_device(&mut self) -> Step {
        self.slot += 1;
        self.source = 0;
        self.begin_slot()
    }

    fn finish_no_reading(&mut self) -> Step {
        self.phase = Phase::Finished;
        Step::Fail(Error::no_reading(
            "no HID++ battery answer on any HID++ device index",
        ))
    }

    fn reject(&mut self, error: Error) -> Step {
        self.phase = Phase::Finished;
        Step::Fail(error)
    }

    /// The last request this driver emitted, rebuilt from its phase. Used to
    /// repeat the same query for the bounded 0x0B / silent-ping retries.
    fn current_request(&self) -> Vec<u8> {
        let dev = self.indices.get(self.slot).copied().unwrap_or(0xFF);
        match self.phase {
            Phase::Ping => ping_query(dev),
            Phase::FeatureQuery { feature } => feature_index_query(dev, feature),
            Phase::UnifiedCapabilities { index } => {
                feature_call(dev, index, UNIFIED_FN_CAPABILITIES)
            }
            Phase::UnifiedInfo { index } => feature_call(dev, index, UNIFIED_FN_INFO),
            Phase::StatusLevel { index } => feature_call(dev, index, STATUS_FN_LEVEL),
            Phase::Voltage { index } => feature_call(dev, index, VOLTAGE_FN_READ),
            Phase::Adc { index } => feature_call(dev, index, ADC_FN_READ),
            Phase::Centpp { index } => feature_call(dev, index, CENTPP_FN_SOC),
            Phase::LegacyRegister { register } => legacy_register_query(dev, register),
            Phase::Finished => Vec::new(),
        }
    }

    // ---- per-reply handlers ---------------------------------------------

    fn on_ping(&mut self, report: &[u8]) -> Step {
        if report[2] != ROOT_FEATURE_INDEX || report[3] != function_byte(ROOT_FN_PING) {
            return self.reject(Error::unexpected(format!(
                "HID++ ping answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        // A well-formed ping echo proves the device at this index exists. Its
        // payload is a protocol version, not a battery value.
        self.begin_source()
    }

    /// A HID++ error frame that echoed the pending request, in either form:
    /// 0x8F from a receiver's short collection or 0xFF from a 2.0 device.
    fn on_error_frame(&mut self, report: &[u8]) -> Step {
        let Some((expected_feature, expected_function)) = self.phase.signature() else {
            return self.reject(Error::unexpected(
                "error frame arrived with no pending request",
            ));
        };
        if report[3] != expected_feature || report[4] != expected_function {
            return self.reject(Error::unexpected(format!(
                "error frame answers 0x{:02X}/0x{:02X}, not the pending 0x{expected_feature:02X}/0x{expected_function:02X}",
                report[3], report[4]
            )));
        }
        let code = report[5];
        if code == ERR_OLD_PROTOCOL && self.legacy && self.source < LEGACY_START {
            // "Invalid sub id" to a 2.0 request: this is a HID++ 1.0 device.
            // Skip the rest of the feature walk and read its registers.
            self.source = LEGACY_START;
            return self.begin_source();
        }
        if code == ERR_RESOURCE && self.wake_retries > 0 {
            self.wake_retries -= 1;
            self.delay_ms = 80;
            self.read_timeout_ms = Some(800);
            return Step::Send(self.current_request());
        }
        // 0x08/0x0C: empty slot; 0x04/0x09: paired but off/out of range;
        // 0x05 on a feature: the device refused that read. Empty slots move to
        // the next index at once; other refusals just try the next source.
        let slot_gone = matches!(code, 0x04 | 0x08 | 0x09 | 0x0C);
        if self.phase == Phase::Ping || slot_gone {
            self.advance_device()
        } else {
            self.advance_source()
        }
    }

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
            UNIFIED_BATTERY_FEATURE => self.issue(
                Phase::UnifiedCapabilities { index },
                feature_call(dev, index, UNIFIED_FN_CAPABILITIES),
            ),
            BATTERY_STATUS_FEATURE => self.issue(
                Phase::StatusLevel { index },
                feature_call(dev, index, STATUS_FN_LEVEL),
            ),
            BATTERY_VOLTAGE_FEATURE => self.issue(
                Phase::Voltage { index },
                feature_call(dev, index, VOLTAGE_FN_READ),
            ),
            ADC_MEASUREMENT_FEATURE => self.issue(
                Phase::Adc { index },
                feature_call(dev, index, ADC_FN_READ),
            ),
            CENTPP_SOC_FEATURE => self.issue(
                Phase::Centpp { index },
                feature_call(dev, index, CENTPP_FN_SOC),
            ),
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
        // Without CAP_PERCENTAGE the info reply still carries the coarse level,
        // so keep going and decode the fallback in on_unified_info.
        self.unified_soc = report[5] & CAP_PERCENTAGE != 0;
        self.issue(
            Phase::UnifiedInfo { index },
            feature_call(dev, index, UNIFIED_FN_INFO),
        )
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
        // The SoC byte is only a percentage when the capability byte promised a
        // state-of-charge table; a zero there (or a missing capability) means
        // "no exact value", in which case the coarse level bitmap is used
        // instead: 1,2,4,8 -> 5,20,60,100 % (Octans / Solaar levels).
        let exact = self.unified_soc && percent > 0;
        let value = if exact {
            percent
        } else {
            match coarse_level(level) {
                Some(estimate) => estimate,
                None => return self.advance_source(),
            }
        };
        // Status 0..=4 are named by unified_status_name below (openlogi 0x1004,
        // cross-checked against Solaar's decipher_battery_unified), so this is a
        // documented charge state, not a guess.
        let charging = matches!(status, 1..=4);
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            value,
            Some(charging),
            format!(
                "HID++ 2.0 0x1004 level {value}% {}{} (coarse {})",
                unified_status_name(status),
                if exact { "" } else { ", estimated from coarse level" },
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
        if level > 100 {
            return self.reject(Error::OutOfRange(i64::from(level)));
        }
        // Status 0 is discharging; 1..=4 are charging states; 5..=7 are invalid
        // battery, thermal error and charging error.
        match status {
            0..=4 if level == 0 => {
                // Octans quirk (medium evidence, observed on Octans only):
                // while charging, firmware often reports dischargeLevel == 0.
                // status 3 (full) then means 100 %, every other status has no
                // trustworthy level and falls through to the next source.
                if status == 3 {
                    return self.finish_status(
                        100,
                        true,
                        next,
                        "full",
                        " [full with level 0 quirk: read as 100%, medium evidence]",
                    );
                }
                self.advance_source()
            }
            0 => self.finish_status(level, false, next, "discharging", ""),
            1 => self.finish_status(level, true, next, "recharging", ""),
            2 => self.finish_status(level, true, next, "almost full", ""),
            3 => self.finish_status(level, true, next, "full", ""),
            4 => self.finish_status(level, true, next, "slow recharge", ""),
            _ => self.advance_source(),
        }
    }

    fn finish_status(
        &mut self,
        level: u8,
        charging: bool,
        next: u8,
        status: &str,
        extra: &str,
    ) -> Step {
        if level > 100 {
            return self.reject(Error::OutOfRange(i64::from(level)));
        }
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            level,
            Some(charging),
            format!("HID++ 2.0 0x1000 level {level}% {status} (next {next}){extra}"),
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
        // openlogi 0x1001: bit 7 is external power, bits 0..=2 are the charge
        // state (0 charging, 1 full, 2 not charging, 3..=7 undefined).
        // Charging is only proven by external power + a defined state 0/1; an
        // undefined state such as flags=0x83 must never read as charging/full.
        let external_power = flags & 0x80 != 0;
        let charge_state = flags & 0x07;
        let charging = external_power && matches!(charge_state, 0 | 1);
        let critical = flags & 0x20 != 0;
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            percent,
            Some(charging),
            format!(
                "HID++ 2.0 0x1001 {millivolts} mV approx {percent}% (estimated from voltage{}{})",
                if matches!(charge_state, 0 | 1) && external_power {
                    if charge_state == 1 { ", full" } else { ", charging" }
                } else {
                    ""
                },
                if critical { ", critical" } else { "" }
            ),
        ))
    }

    /// 0x1F20 ADC measurement (headset battery voltage): fn 0 returns
    /// [mV high, mV low, flags]; bit 0 = headset linked, bit 1 = charging,
    /// bit 2 = full. No link bit means the headset is off/out of range.
    fn on_adc(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(ADC_FN_READ) {
            return self.reject(Error::unexpected(format!(
                "0x1F20 ADC answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        let millivolts = (u16::from(report[4]) << 8) | u16::from(report[5]);
        let flags = report[6];
        if flags & 0x01 == 0 {
            // bit 0 is the link bit: headset off or out of range.
            return self.advance_source();
        }
        if millivolts < VOLTAGE_PLAUSIBLE_MV.0 || millivolts > VOLTAGE_PLAUSIBLE_MV.1 {
            return self.advance_source();
        }
        let percent = voltage_to_percent(millivolts);
        let charging = flags & 0x02 != 0;
        let full = flags & 0x04 != 0;
        let state = if full {
            " full"
        } else if charging {
            " charging"
        } else {
            ""
        };
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            percent,
            Some(charging || full),
            format!(
                "HID++ 2.0 0x1F20 ADC {millivolts} mV approx {percent}% (estimated from voltage{state})"
            ),
        ))
    }

    /// 0x0104 CentPP SoC (Centurion headsets): fn 0 returns [percent, flags];
    /// flags bit 7 = charging; 100 % while charging means full.
    fn on_centpp(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(CENTPP_FN_SOC) {
            return self.reject(Error::unexpected(format!(
                "0x0104 CentPP SoC answered with header [2]=0x{:02X} [3]=0x{:02X}",
                report[2], report[3]
            )));
        }
        let percent = report[4];
        let flags = report[5];
        if percent == 0 {
            return self.advance_source();
        }
        if percent > 100 {
            return self.reject(Error::OutOfRange(i64::from(percent)));
        }
        let charging = flags & 0x80 != 0;
        let full = charging && percent >= 100;
        self.phase = Phase::Finished;
        Step::Done(Reading::new(
            percent,
            Some(charging),
            format!(
                "HID++ 2.0 0x0104 CentPP SoC {percent}%{}",
                if full {
                    " full"
                } else if charging {
                    " charging"
                } else {
                    ""
                }
            ),
        ))
    }

    fn on_legacy_register(&mut self, report: &[u8], register: u8) -> Step {
        // HID++ 1.0 answers echo sub-id 0x81 and the register address, then
        // carry the register parameters from byte 4 on.
        if report[2] != HIDPP10_READ_REGISTER || report[3] != register {
            return self.reject(Error::unexpected(format!(
                "HID++ 1.0 answer echoed sub-id 0x{:02X} register 0x{:02X}, expected 0x81/0x{register:02X}",
                report[2], report[3]
            )));
        }
        let reading = match register {
            HIDPP10_BATTERY_CHARGE_REGISTER => decode_charge_register(&report[4..]),
            HIDPP10_BATTERY_STATUS_REGISTER => decode_status_register(&report[4..]),
            _ => None,
        };
        match reading {
            Some(reading) => {
                self.phase = Phase::Finished;
                Step::Done(reading)
            }
            None => self.advance_source(),
        }
    }
}

/// 0x1004 coarse level bitmap -> representative percentage. The high bit wins
/// when a device sets several bits (Octans tests them in this order).
fn coarse_level(level: u8) -> Option<u8> {
    if level & 0x08 != 0 {
        Some(100)
    } else if level & 0x04 != 0 {
        Some(60)
    } else if level & 0x02 != 0 {
        Some(20)
    } else if level & 0x01 != 0 {
        Some(5)
    } else {
        None
    }
}

/// HID++ 1.0 register 0x0D: [percent, ?, charge state]. Percent 1..=100 is a
/// real reading; the state nibble is 0x50 recharging, 0x30 discharging and
/// 0x90 full ("not charging" in the power model). Any other value is unknown.
fn decode_charge_register(params: &[u8]) -> Option<Reading> {
    if params.len() < 3 {
        return None;
    }
    let percent = params[0];
    if percent == 0 || percent > 100 {
        return None;
    }
    let charging = match params[2] & 0xF0 {
        0x50 => Some(true),
        0x30 | 0x90 => Some(false),
        _ => None,
    };
    Some(Reading::new(
        percent,
        charging,
        format!(
            "HID++ 1.0 register 0x0D {percent}% (charge state 0x{:02X})",
            params[2]
        ),
    ))
}

/// HID++ 1.0 register 0x07, two layouts seen in the field:
///
/// * Format A (classic Unifying 4-level register): params[0] = 1/3/5/7 ->
///   5/20/50/90 % (estimated), params[1] charge byte: 0x21 recharging,
///   0x22 full on charger (either bit means "on charger" here).
/// * Format B (direct percentage): params[0] = 1..=100 %, params[3] bit 0
///   charging, bit 1 full. A short answer has no params[3], so the charge bit
///   is then unknown rather than guessed as discharging.
fn decode_status_register(params: &[u8]) -> Option<Reading> {
    if params.len() < 2 {
        return None;
    }
    let level = params[0];
    let charge = params[1];
    let format_a = matches!(level, 1 | 3 | 5 | 7)
        && (params.len() < 4 || (charge & 0x20) != 0 || (params[2] == 0 && params[3] == 0));
    if format_a {
        let percent = match level {
            1 => 5,
            3 => 20,
            5 => 50,
            7 => 90,
            _ => return None,
        };
        let charging = (charge & 0x21) == 0x21 || (charge & 0x22) == 0x22;
        return Some(Reading::new(
            percent,
            Some(charging),
            format!(
                "HID++ 1.0 register 0x07 level {percent}% approximated (charge byte 0x{charge:02X})"
            ),
        ));
    }
    if (1..=100).contains(&level) {
        let charging = params.get(3).map(|status| status & 0x03 != 0);
        return Some(Reading::new(
            level,
            charging,
            format!(
                "HID++ 1.0 register 0x07 {level}% direct (status {})",
                params
                    .get(3)
                    .map(|status| format!("0x{status:02X}"))
                    .unwrap_or_else(|| "unavailable".to_string())
            ),
        ));
    }
    None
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

/// Root ping: feature 0x0000, function 1, the fixed 0x5A sniff parameter.
fn ping_query(dev: u8) -> Vec<u8> {
    vec![
        REPORT_SHORT,
        dev,
        ROOT_FEATURE_INDEX,
        function_byte(ROOT_FN_PING),
        0x00,
        0x00,
        PING_PARAM,
    ]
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

/// HID++ 1.0 register read: [0x10, dev, 0x81, register, 0, 0, 0].
fn legacy_register_query(dev: u8, register: u8) -> Vec<u8> {
    vec![
        REPORT_SHORT,
        dev,
        HIDPP10_READ_REGISTER,
        register,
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

    fn bluetooth_driver() -> Driver {
        Driver::new(LOGITECH_VID, 0xB015, 0xFF43, "G915 TKL")
            .use_indices(&BLUETOOTH_INDICES)
            .without_legacy()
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

    fn ping_reply(dev: u8) -> Vec<u8> {
        reply(dev, ROOT_FEATURE_INDEX, ROOT_FN_PING, [0x04, 0x00, 0x00])
    }

    /// A HID++ 1.0 register answer: [0x10, dev, 0x81, register, p0, p1, p2].
    fn legacy_reply(dev: u8, register: u8, params: [u8; 3]) -> Vec<u8> {
        vec![
            REPORT_SHORT,
            dev,
            HIDPP10_READ_REGISTER,
            register,
            params[0],
            params[1],
            params[2],
        ]
    }

    fn legacy_long_reply(dev: u8, register: u8, params: [u8; 4]) -> Vec<u8> {
        let mut report = vec![REPORT_LONG, dev, HIDPP10_READ_REGISTER, register];
        report.extend_from_slice(&params);
        report.resize(LONG_LEN, 0x00);
        report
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

    /// HID++ 2.0 error frame: [id, dev, 0xFF, feature, fn_sw, code, ...].
    fn error_frame(dev: u8, feature_index: u8, function: u8, code: u8) -> Vec<u8> {
        vec![
            REPORT_SHORT,
            dev,
            ERROR_2_0,
            feature_index,
            function_byte(function),
            code,
            0x00,
        ]
    }

    /// Receiver error frame: [0x10, dev, 0x8F, feature/sub-id, fn/register, code].
    fn legacy_error_frame(dev: u8, feature_or_sub: u8, function_or_register: u8, code: u8) -> Vec<u8> {
        vec![
            REPORT_SHORT,
            dev,
            ERROR_1_0,
            feature_or_sub,
            function_or_register,
            code,
            0x00,
        ]
    }

    fn legacy_query_for(dev: u8, register: u8) -> Vec<u8> {
        vec![REPORT_SHORT, dev, HIDPP10_READ_REGISTER, register, 0, 0, 0]
    }

    fn ping_query_for(dev: u8) -> Vec<u8> {
        vec![REPORT_SHORT, dev, ROOT_FEATURE_INDEX, function_byte(ROOT_FN_PING), 0, 0, PING_PARAM]
    }

    /// Answer the opening ping on DEV and return the step that follows.
    fn open_slot(d: &mut Driver) -> Step {
        let ping = send(d.start());
        assert_eq!(ping, ping_query_for(DEV));
        d.feed(&ping_reply(DEV))
    }

    /// Feed ping + "feature absent" answers until the driver asks for the given
    /// feature on DEV, then hand that request back.
    fn walk_to_feature(d: &mut Driver, feature: u16) -> Vec<u8> {
        let mut step = d.start();
        loop {
            let request = send(step);
            if request[2] == ROOT_FEATURE_INDEX && request[3] == function_byte(ROOT_FN_PING) {
                step = d.feed(&ping_reply(request[1]));
                continue;
            }
            assert_eq!(
                request[2], ROOT_FEATURE_INDEX,
                "expected getFeatureIndex, got {request:02X?}"
            );
            let asked = (u16::from(request[4]) << 8) | u16::from(request[5]);
            if asked == feature {
                return request;
            }
            step = d.feed(&absent(request[1]));
        }
    }

    /// Feed ping + "feature absent" answers until the driver reads a HID++ 1.0
    /// register on DEV, then hand that first register request (0x0D) back.
    fn walk_to_legacy(d: &mut Driver) -> Vec<u8> {
        let mut step = d.start();
        loop {
            let request = send(step);
            if request[2] == HIDPP10_READ_REGISTER {
                return request;
            }
            if request[2] == ROOT_FEATURE_INDEX && request[3] == function_byte(ROOT_FN_PING) {
                step = d.feed(&ping_reply(request[1]));
            } else {
                assert_eq!(
                    request[2], ROOT_FEATURE_INDEX,
                    "expected a feature query, ping or register read, got {request:02X?}"
                );
                step = d.feed(&absent(request[1]));
            }
        }
    }

    /// Go from the opening ping of a standard device to the 0x07 register read:
    /// the 0x0D answer reports no percentage, so the walk advances.
    fn walk_to_status_register(d: &mut Driver) -> Vec<u8> {
        assert_eq!(walk_to_legacy(d), legacy_query_for(DEV, HIDPP10_BATTERY_CHARGE_REGISTER));
        let next = send(d.feed(&legacy_reply(DEV, HIDPP10_BATTERY_CHARGE_REGISTER, [0, 0, 0x00])));
        assert_eq!(next, legacy_query_for(DEV, HIDPP10_BATTERY_STATUS_REGISTER));
        next
    }

    /// Answer that means "nothing on this device index" for whatever the driver
    /// asked there: ping ok, feature absent, or a zeroed register answer.
    fn nothing_here(request: &[u8]) -> Vec<u8> {
        let dev = request[1];
        if request[2] == ROOT_FEATURE_INDEX {
            if request[3] == function_byte(ROOT_FN_PING) {
                ping_reply(dev)
            } else {
                absent(dev)
            }
        } else if request[2] == HIDPP10_READ_REGISTER {
            legacy_reply(dev, request[3], [0x00, 0x00, 0x00])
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

    // ---- HID++ 2.0: ping + feature index ---------------------------------

    /// Every device index is probed with the root ping first (feature 0x00,
    /// function 1, the fixed 0x5A parameter).
    #[test]
    fn start_pings_the_direct_device_index() {
        let mut d = driver();
        assert_eq!(
            send(d.start()),
            vec![0x10, 0xFF, 0x00, 0x1C, 0x00, 0x00, 0x5A]
        );
    }

    /// Root feature 0x0000 function 0 takes the wanted 16-bit feature id as its
    /// first parameter, big-endian; byte 3 is function<<4|swId.
    #[test]
    fn ping_answer_asks_for_the_unified_battery_feature_index() {
        let mut d = driver();
        let _ = send(d.start());
        assert_eq!(
            send(d.feed(&ping_reply(DEV))),
            vec![0x10, 0xFF, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
    }

    /// openlogi 0x1004 unifiedBattery: function 0 is get_capabilities and its
    /// request payload is three zero bytes.
    #[test]
    fn feature_index_answer_sends_the_capabilities_query() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        assert_eq!(
            send(d.feed(&found(DEV, 0x08))),
            vec![0x10, 0xFF, 0x08, 0x0C, 0x00, 0x00, 0x00]
        );
    }

    /// A feature index of 0 is the documented "this device does not have the
    /// feature" answer. It is an understood answer, so the driver asks for the
    /// next source.
    #[test]
    fn absent_feature_moves_to_the_next_source() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        assert_eq!(
            send(d.feed(&absent(DEV))),
            vec![0x10, 0xFF, 0x00, 0x0C, 0x10, 0x00, 0x00]
        );
    }

    /// HID++ 2.0 header echo: byte 2 repeats the feature index and byte 3 the
    /// function/software-id nibble of the request. A report whose byte 3 is not
    /// the echoed nibble is not an answer to our question.
    #[test]
    fn feature_index_in_the_third_byte_is_rejected() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        let error = failed(d.feed(&[0x10, DEV, 0x00, 0x08, 0x00, 0x00, 0x00]));
        match error {
            Error::Unexpected { detail } => {
                assert!(detail.contains("header"), "detail was {detail:?}");
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    // ---- HID++ 2.0: 0x1004 unified battery ------------------------------

    /// Walk to the 0x1004 info read and return the request it sends when the
    /// capability byte advertises a state-of-charge table.
    fn open_unified(d: &mut Driver, caps: [u8; 3]) -> Vec<u8> {
        let _ = send(open_slot(d));
        let _ = send(d.feed(&found(DEV, 0x08)));
        send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_CAPABILITIES, caps)))
    }

    fn unified_reading(params: [u8; 3]) -> Reading {
        let mut d = driver();
        let info_request = open_unified(&mut d, [0x0F, 0x03, 0x00]);
        assert_eq!(
            info_request,
            vec![REPORT_SHORT, DEV, 0x08, 0x1C, 0x00, 0x00, 0x00]
        );
        done(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, params)))
    }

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

    /// A zero state-of-charge byte is "no exact value", not 0 %: like a missing
    /// capability bit, it falls back to the coarse level bitmap (1 -> 5 %).
    #[test]
    fn unified_battery_zero_percent_uses_the_coarse_level() {
        let reading = unified_reading([0, 0x01, 0x00]);
        assert_eq!(reading.battery, 5);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("estimated"), "note was {reading:?}");
    }

    #[test]
    fn unified_battery_zero_percent_without_a_coarse_level_moves_on() {
        let mut d = driver();
        let _ = open_unified(&mut d, [0x0F, 0x03, 0x00]);
        assert_eq!(
            send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [0, 0x00, 0x00]))),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x00, 0x00]
        );
    }

    /// Without capability bit 1 the info reply still carries the coarse level:
    /// keep going and report the estimated level instead of skipping.
    #[test]
    fn unified_battery_without_percentage_capability_uses_the_coarse_level() {
        let mut d = driver();
        let info_request = open_unified(&mut d, [0x0F, 0x01, 0x00]);
        assert_eq!(
            info_request,
            vec![REPORT_SHORT, DEV, 0x08, 0x1C, 0x00, 0x00, 0x00]
        );
        let reading = done(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [0, 0x04, 0x00])));
        assert_eq!(reading.battery, 60);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("estimated"), "note was {reading:?}");
    }

    #[test]
    fn unified_battery_without_capability_and_without_coarse_level_moves_on() {
        let mut d = driver();
        let _ = open_unified(&mut d, [0x0F, 0x01, 0x00]);
        assert_eq!(
            send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [0, 0x00, 0x00]))),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x00, 0x00]
        );
    }

    #[test]
    fn coarse_level_bitmap_values() {
        assert_eq!(coarse_level(0x01), Some(5));
        assert_eq!(coarse_level(0x02), Some(20));
        assert_eq!(coarse_level(0x04), Some(60));
        assert_eq!(coarse_level(0x08), Some(100));
        assert_eq!(coarse_level(0x00), None);
        assert_eq!(coarse_level(0x08 | 0x04), Some(100));
    }

    #[test]
    fn unified_battery_percentage_above_hundred_is_out_of_range() {
        let mut d = driver();
        let _ = open_unified(&mut d, [0x0F, 0x03, 0x00]);
        let error = failed(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [101, 0x04, 0x00])));
        assert_eq!(error, Error::OutOfRange(101));
    }

    // ---- HID++ 2.0: 0x1000 battery status -------------------------------

    #[test]
    fn status_feature_reports_a_discharging_level() {
        let mut d = driver();
        let request = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        assert_eq!(request, vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x00, 0x00]);
        let level_request = send(d.feed(&found(DEV, 0x07)));
        assert_eq!(
            level_request,
            vec![0x10, DEV, 0x07, 0x0C, 0x00, 0x00, 0x00]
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

    /// A zero level is "no reading yet" for every status except full: it must
    /// not become 0 %, so the next source is asked instead.
    #[test]
    fn status_feature_zero_level_without_full_status_moves_on() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x07)));
        assert_eq!(
            send(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [0, 0, 0x00]))),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x01, 0x00]
        );
    }

    /// Octans quirk (medium evidence): while charging, firmware often reports
    /// dischargeLevel == 0; status 3 (full) then means 100 %, not 0 %.
    #[test]
    fn status_feature_full_with_zero_level_is_a_hundred_percent_quirk() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x07)));
        let reading = done(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [0, 0, 0x03])));
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("full"), "note was {reading:?}");
        assert!(reading.note.contains("quirk"), "note was {reading:?}");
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
                vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x01, 0x00],
                "status 0x{status:02X} should not produce a level"
            );
        }
    }

    #[test]
    fn status_feature_level_above_hundred_is_out_of_range() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_STATUS_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x07)));
        assert_eq!(
            failed(d.feed(&reply(DEV, 0x07, STATUS_FN_LEVEL, [101, 50, 0x00]))),
            Error::OutOfRange(101)
        );
    }

    // ---- HID++ 2.0: 0x1001 battery voltage ------------------------------

    /// openlogi 0x1001: the reply is [mV high, mV low, flags], big-endian
    /// millivolts, flags bit 7 = external power and bits 0..=2 the charge state.
    #[test]
    fn voltage_is_estimated_from_the_curve() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let read_request = send(d.feed(&found(DEV, 0x03)));
        assert_eq!(
            read_request,
            vec![0x10, DEV, 0x03, 0x0C, 0x00, 0x00, 0x00]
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
        // The next source is 0x1F20 ADC.
        assert_eq!(
            send(step),
            vec![0x10, DEV, 0x00, 0x0C, 0x1F, 0x20, 0x00]
        );
    }

    /// Tightened 0x1001 charge semantics: charging only with external power and
    /// state 0 (charging) or 1 (full); state 2 (not charging) and undefined
    /// states 3..=7 — flags=0x83 in particular — must never read as charging.
    #[test]
    fn voltage_charge_semantics_reject_undefined_states() {
        for (flags, expected) in [
            (0x80u8, Some(true)),
            (0x81, Some(true)),
            (0x82, Some(false)),
            (0x83, Some(false)),
            (0x00, Some(false)),
            (0x87, Some(false)),
        ] {
            let mut d = driver();
            let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
            let _ = send(d.feed(&found(DEV, 0x03)));
            let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, flags])));
            assert_eq!(reading.charging, expected, "flags 0x{flags:02X}");
        }
    }

    // ---- HID++ 2.0: 0x1F20 ADC measurement ------------------------------

    #[test]
    fn adc_feature_reports_estimated_level_and_charging() {
        let mut d = driver();
        let request = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        assert_eq!(request, vec![0x10, DEV, 0x00, 0x0C, 0x1F, 0x20, 0x00]);
        let adc_request = send(d.feed(&found(DEV, 0x0A)));
        assert_eq!(adc_request, vec![0x10, DEV, 0x0A, 0x0C, 0x00, 0x00, 0x00]);
        let reading = done(d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x03])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("0x1F20"), "note was {reading:?}");
        assert!(reading.note.contains("estimated"), "note was {reading:?}");
    }

    #[test]
    fn adc_feature_discharging_is_not_charging() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0A)));
        let reading = done(d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x01])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(false));
    }

    #[test]
    fn adc_feature_full_flag_is_charging() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0A)));
        let reading = done(d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x05])));
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("full"), "note was {reading:?}");
    }

    /// Bit 0 of the ADC flags is the link bit: clear means the headset is off or
    /// out of range, so no percentage is read from whatever millivolts it left.
    #[test]
    fn adc_feature_link_bit_clear_skips_the_reading() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0A)));
        let step = d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x02]));
        // Next source is the CentPP SoC feature 0x0104.
        assert_eq!(
            send(step),
            vec![0x10, DEV, 0x00, 0x0C, 0x01, 0x04, 0x00]
        );
    }

    #[test]
    fn adc_feature_implausible_voltage_moves_on() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0A)));
        let step = d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x4E, 0x20, 0x01]));
        assert_eq!(
            send(step),
            vec![0x10, DEV, 0x00, 0x0C, 0x01, 0x04, 0x00]
        );
    }

    // ---- HID++ 2.0: 0x0104 CentPP SoC -----------------------------------

    #[test]
    fn centpp_soc_reports_percentage_and_charging() {
        let mut d = driver();
        let request = walk_to_feature(&mut d, CENTPP_SOC_FEATURE);
        assert_eq!(request, vec![0x10, DEV, 0x00, 0x0C, 0x01, 0x04, 0x00]);
        let soc_request = send(d.feed(&found(DEV, 0x0B)));
        assert_eq!(soc_request, vec![0x10, DEV, 0x0B, 0x0C, 0x00, 0x00, 0x00]);
        let reading = done(d.feed(&reply(DEV, 0x0B, CENTPP_FN_SOC, [82, 0x80, 0x00])));
        assert_eq!(reading.battery, 82);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("0x0104"), "note was {reading:?}");
    }

    #[test]
    fn centpp_soc_full_and_discharging() {
        for (params, battery, charging) in [
            ([100u8, 0x80, 0x00], 100u8, Some(true)),
            ([55, 0x00, 0x00], 55, Some(false)),
        ] {
            let mut d = driver();
            let _ = walk_to_feature(&mut d, CENTPP_SOC_FEATURE);
            let _ = send(d.feed(&found(DEV, 0x0B)));
            let reading = done(d.feed(&reply(DEV, 0x0B, CENTPP_FN_SOC, params)));
            assert_eq!(reading.battery, battery);
            assert_eq!(reading.charging, charging);
        }
    }

    #[test]
    fn centpp_soc_zero_is_not_a_reading() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, CENTPP_SOC_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0B)));
        let step = d.feed(&reply(DEV, 0x0B, CENTPP_FN_SOC, [0, 0x80, 0x00]));
        // Next source is the HID++ 1.0 charge register 0x0D.
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_CHARGE_REGISTER)
        );
    }

    #[test]
    fn centpp_soc_above_hundred_is_out_of_range() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, CENTPP_SOC_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0B)));
        assert_eq!(
            failed(d.feed(&reply(DEV, 0x0B, CENTPP_FN_SOC, [101, 0x80, 0x00]))),
            Error::OutOfRange(101)
        );
    }

    // ---- HID++ 1.0 registers --------------------------------------------

    #[test]
    fn hidpp10_charge_register_is_read_first() {
        let mut d = driver();
        assert_eq!(
            walk_to_legacy(&mut d),
            legacy_query_for(DEV, HIDPP10_BATTERY_CHARGE_REGISTER)
        );
    }

    #[test]
    fn hidpp10_charge_register_reports_percentage_and_state() {
        for (status, expected) in [
            (0x50u8, Some(true)),
            (0x30, Some(false)),
            (0x90, Some(false)),
            (0x10, None),
        ] {
            let mut d = driver();
            let _ = walk_to_legacy(&mut d);
            let reading = done(d.feed(&legacy_reply(DEV, 0x0D, [87, 0, status])));
            assert_eq!(reading.battery, 87, "status 0x{status:02X}");
            assert_eq!(reading.charging, expected, "status 0x{status:02X}");
            assert!(reading.note.contains("0x0D"), "note was {reading:?}");
        }
    }

    #[test]
    fn hidpp10_charge_register_zero_percent_moves_to_the_status_register() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        let step = d.feed(&legacy_reply(DEV, 0x0D, [0, 0, 0x50]));
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_STATUS_REGISTER)
        );
    }

    #[test]
    fn hidpp10_charge_register_invalid_percent_moves_to_the_status_register() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        let step = d.feed(&legacy_reply(DEV, 0x0D, [101, 0, 0x50]));
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_STATUS_REGISTER)
        );
    }

    /// Format A: coarse level 1/3/5/7 -> 5/20/50/90 % (estimated).
    #[test]
    fn hidpp10_status_register_format_a_coarse_levels() {
        for (level, expected) in [(1u8, 5u8), (3, 20), (5, 50), (7, 90)] {
            let mut d = driver();
            let _ = walk_to_status_register(&mut d);
            let reading = done(d.feed(&legacy_reply(DEV, 0x07, [level, 0x00, 0x00])));
            assert_eq!(reading.battery, expected, "level {level}");
            assert_eq!(reading.charging, Some(false), "level {level}");
            assert!(reading.note.contains("0x07"), "note was {reading:?}");
            assert!(reading.note.contains("approximated"), "note was {reading:?}");
        }
    }

    /// Format A charge byte: 0x21 = recharging, 0x22 = full on charger; either
    /// means "on charger" in the reading's charge flag.
    #[test]
    fn hidpp10_status_register_format_a_charging_bytes() {
        for (charge, expected) in [
            (0x21u8, Some(true)),
            (0x22, Some(true)),
            (0x23, Some(true)),
            (0x20, Some(false)),
            (0x00, Some(false)),
        ] {
            let mut d = driver();
            let _ = walk_to_status_register(&mut d);
            let reading = done(d.feed(&legacy_reply(DEV, 0x07, [5, charge, 0x00])));
            assert_eq!(reading.battery, 50);
            assert_eq!(reading.charging, expected, "charge 0x{charge:02X}");
        }
    }

    /// Format B: direct percentage, params[3] bit 0 charging / bit 1 full.
    #[test]
    fn hidpp10_status_register_format_b_long_reply() {
        for (status, expected) in [
            (0x01u8, Some(true)),
            (0x02, Some(true)),
            (0x03, Some(true)),
            (0x00, Some(false)),
        ] {
            let mut d = driver();
            let _ = walk_to_status_register(&mut d);
            let reading = done(d.feed(&legacy_long_reply(DEV, 0x07, [42, 0, 0, status])));
            assert_eq!(reading.battery, 42);
            assert_eq!(reading.charging, expected, "status 0x{status:02X}");
            assert!(reading.note.contains("direct"), "note was {reading:?}");
        }
    }

    /// A short Format B answer has no params[3]: charge is unknown, not false.
    #[test]
    fn hidpp10_status_register_format_b_short_reply_has_unknown_charge() {
        let mut d = driver();
        let _ = walk_to_status_register(&mut d);
        let reading = done(d.feed(&legacy_reply(DEV, 0x07, [42, 0, 0])));
        assert_eq!(reading.battery, 42);
        assert_eq!(reading.charging, None);
    }

    #[test]
    fn hidpp10_status_register_zero_level_moves_to_the_next_device_index() {
        let mut d = driver();
        let _ = walk_to_status_register(&mut d);
        let step = d.feed(&legacy_reply(DEV, 0x07, [0, 0, 0]));
        // Device index 1 is pinged next.
        assert_eq!(send(step), vec![0x10, 0x01, 0x00, 0x1C, 0x00, 0x00, 0x5A]);
    }

    // ---- error frames ----------------------------------------------------

    #[test]
    fn ping_error_old_protocol_switches_to_hidpp10_registers() {
        let mut d = driver();
        let _ = send(d.start());
        let step = d.feed(&legacy_error_frame(
            DEV,
            ROOT_FEATURE_INDEX,
            function_byte(ROOT_FN_PING),
            ERR_OLD_PROTOCOL,
        ));
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_CHARGE_REGISTER)
        );
    }

    #[test]
    fn feature_query_error_old_protocol_switches_to_hidpp10_registers() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        let step = d.feed(&error_frame(DEV, ROOT_FEATURE_INDEX, ROOT_FN_GET_FEATURE_INDEX, ERR_OLD_PROTOCOL));
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_CHARGE_REGISTER)
        );
    }

    #[test]
    fn ping_error_slot_gone_moves_on() {
        for code in [0x04u8, 0x08, 0x09, 0x0C] {
            let mut d = driver();
            let _ = send(d.start());
            let step = d.feed(&error_frame(DEV, ROOT_FEATURE_INDEX, ROOT_FN_PING, code));
            assert_eq!(
                send(step),
                ping_query_for(0x01),
                "ping error code 0x{code:02X}"
            );
        }
    }

    #[test]
    fn feature_query_empty_slot_moves_on() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        let step = d.feed(&error_frame(DEV, ROOT_FEATURE_INDEX, ROOT_FN_GET_FEATURE_INDEX, 0x0C));
        assert_eq!(send(step), ping_query_for(0x01));
    }

    /// Resource error 0x0B: retry the same request once after 80 ms; a second
    /// 0x0B moves on instead of looping forever.
    #[test]
    fn resource_error_retries_once_after_eighty_milliseconds() {
        let mut d = driver();
        let ping = send(d.start());
        let again = send(d.feed(&error_frame(DEV, ROOT_FEATURE_INDEX, ROOT_FN_PING, ERR_RESOURCE)));
        assert_eq!(again, ping);
        assert_eq!(d.take_delay_ms(), 80);
        assert_eq!(d.take_read_timeout_ms(), Some(800));
        assert_eq!(d.take_delay_ms(), 0, "taking the delay clears it");
        let next = d.feed(&error_frame(DEV, ROOT_FEATURE_INDEX, ROOT_FN_PING, ERR_RESOURCE));
        assert_eq!(send(next), ping_query_for(0x01));
    }

    #[test]
    fn resource_error_on_a_feature_query_retries_the_same_request() {
        let mut d = driver();
        let query = send(open_slot(&mut d));
        let again = send(d.feed(&error_frame(
            DEV,
            ROOT_FEATURE_INDEX,
            ROOT_FN_GET_FEATURE_INDEX,
            ERR_RESOURCE,
        )));
        assert_eq!(again, query);
        assert_eq!(d.take_delay_ms(), 80);
        // The retried query is answered and the driver moves on to caps.
        assert_eq!(
            send(d.feed(&found(DEV, 0x08))),
            vec![0x10, DEV, 0x08, 0x0C, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn error_frame_for_another_request_is_rejected() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        let error = failed(d.feed(&error_frame(DEV, ROOT_FEATURE_INDEX, 0x01, 0x0C)));
        match error {
            Error::Unexpected { detail } => {
                assert!(detail.contains("error frame"), "detail was {detail:?}");
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn legacy_register_error_moves_to_the_status_register() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        let step = d.feed(&legacy_error_frame(
            DEV,
            HIDPP10_READ_REGISTER,
            HIDPP10_BATTERY_CHARGE_REGISTER,
            0x02,
        ));
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_STATUS_REGISTER)
        );
    }

    #[test]
    fn legacy_status_register_error_moves_to_the_next_slot() {
        let mut d = driver();
        let _ = walk_to_status_register(&mut d);
        let step = d.feed(&legacy_error_frame(
            DEV,
            HIDPP10_READ_REGISTER,
            HIDPP10_BATTERY_STATUS_REGISTER,
            0x02,
        ));
        assert_eq!(send(step), ping_query_for(0x01));
    }

    /// A HID++ 2.0 device without battery features answers register reads with
    /// the 2.0 error form (byte 2 = 0xFF): move on instead of failing.
    #[test]
    fn hidpp20_error_form_on_a_register_read_moves_on() {
        let mut d = driver();
        let _ = walk_to_legacy(&mut d);
        let frame = [
            REPORT_LONG,
            DEV,
            ERROR_2_0,
            HIDPP10_READ_REGISTER,
            HIDPP10_BATTERY_CHARGE_REGISTER,
            0x02,
        ];
        let mut frame = frame.to_vec();
        frame.resize(LONG_LEN, 0x00);
        let step = d.feed(&frame);
        assert_eq!(
            send(step),
            legacy_query_for(DEV, HIDPP10_BATTERY_STATUS_REGISTER)
        );
    }

    // ---- timeout / wake-up retries ---------------------------------------

    /// A silent ping on a receiver slot is the parked-mouse case: retry once
    /// after 60 ms with a 1200 ms read window.
    #[test]
    fn silent_ping_on_a_receiver_slot_retries_after_sixty_milliseconds() {
        let mut d = driver();
        let ping = send(d.start());
        let retry = d.on_timeout();
        assert_eq!(send(retry), ping);
        assert_eq!(d.take_delay_ms(), 60);
        assert_eq!(d.take_read_timeout_ms(), Some(1200));
        assert_eq!(
            send(d.feed(&ping_reply(DEV))),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
    }

    #[test]
    fn a_second_silent_timeout_moves_to_the_next_slot() {
        let mut d = driver();
        let _ = send(d.start());
        let _ = d.on_timeout();
        assert_eq!(send(d.on_timeout()), ping_query_for(0x01));
    }

    #[test]
    fn timeout_after_a_reply_moves_to_the_next_slot_without_retrying() {
        let mut d = driver();
        let _ = send(open_slot(&mut d));
        assert_eq!(send(d.on_timeout()), ping_query_for(0x01));
    }

    // ---- Bluetooth + passthrough device indices --------------------------

    #[test]
    fn bluetooth_driver_pings_index_zero_first() {
        let mut d = bluetooth_driver();
        assert_eq!(send(d.start()), ping_query_for(0x00));
        assert_eq!(
            send(d.feed(&ping_reply(0x00))),
            vec![0x10, 0x00, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
    }

    #[test]
    fn bluetooth_driver_falls_back_to_index_ff() {
        let mut d = bluetooth_driver();
        let _ = send(d.start());
        let step = d.feed(&error_frame(0x00, ROOT_FEATURE_INDEX, ROOT_FN_PING, 0x0C));
        assert_eq!(send(step), ping_query_for(0xFF));
        assert_eq!(
            send(d.feed(&ping_reply(0xFF))),
            vec![0x10, 0xFF, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
    }

    #[test]
    fn bluetooth_timeout_moves_straight_to_index_ff() {
        let mut d = bluetooth_driver();
        let _ = send(d.start());
        assert_eq!(send(d.on_timeout()), ping_query_for(0xFF));
    }

    /// Bluetooth HID++ has no HID++ 1.0 registers: after the feature walk it
    /// pings the next index instead of reading 0x0D/0x07.
    #[test]
    fn bluetooth_driver_skips_hidpp10_registers() {
        let mut d = bluetooth_driver();
        assert_eq!(send(d.start()), ping_query_for(0x00));
        let mut step = d.feed(&ping_reply(0x00));
        for _ in 0..5 {
            let request = send(step);
            assert_eq!(request[2], ROOT_FEATURE_INDEX, "request {request:02X?}");
            assert_eq!(request[3], function_byte(ROOT_FN_GET_FEATURE_INDEX), "request {request:02X?}");
            step = d.feed(&absent(0x00));
        }
        assert_eq!(send(step), ping_query_for(0xFF));
    }

    /// The PRO X3 SUPERSTRIKE passthrough receiver relays exactly one paired
    /// device on slot 1 and never answers HID++ 1.0 registers.
    #[test]
    fn passthrough_driver_only_uses_slot_one_without_legacy() {
        let mut d = Driver::new(LOGITECH_VID, 0xC54F, 0xFF43, "USB Receiver")
            .use_indices(&PASSTHROUGH_RECEIVER_INDICES)
            .without_legacy();
        let mut step = d.start();
        match &step {
            Step::Send(request) => assert_eq!(request.as_slice(), ping_query_for(1).as_slice()),
            other => panic!("expected a ping, got {other:?}"),
        }
        step = d.feed(&ping_reply(1));
        let mut registers = 0;
        for _ in 0..16 {
            match step {
                Step::Send(request) => {
                    assert_eq!(request[1], 1, "request {request:02X?}");
                    if request[2] == HIDPP10_READ_REGISTER {
                        registers += 1;
                    }
                    step = d.feed(&nothing_here(&request));
                }
                Step::Fail(error) => {
                    assert!(matches!(error, Error::NoReading(_)), "got {error:?}");
                    assert_eq!(registers, 0, "no HID++ 1.0 register may be read");
                    return;
                }
                Step::Done(reading) => panic!("unexpected reading {reading:?}"),
            }
        }
        panic!("the passthrough walk did not terminate");
    }

    // ---- device index walk ----------------------------------------------

    /// HID++ addresses 0xFF for a directly attached device and 1..=6 for receiver
    /// slots; every candidate gets a ping and every source before moving on.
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
            assert!(seen.len() < 200, "the walk is not terminating");
            seen.push(request[1]);
            step = d.feed(&nothing_here(&request));
        }
        let per_device = 1 + SOURCES.len();
        let expected: Vec<u8> = DEVICE_INDICES
            .iter()
            .flat_map(|dev| std::iter::repeat(*dev).take(per_device))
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
        assert_eq!(send(step), ping_query_for(0x01));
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

    /// Only report ids 0x10 and 0x11 are HID++ reports. A report with another
    /// id is refused instead of letting its bytes be read as a battery level.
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
        let _ = send(open_slot(&mut d));
        let answer = long_reply(
            DEV,
            ROOT_FEATURE_INDEX,
            ROOT_FN_GET_FEATURE_INDEX,
            [0x08, 0x00, 0x00],
        );
        assert_eq!(
            send(d.feed(&answer)),
            vec![0x10, DEV, 0x08, 0x0C, 0x00, 0x00, 0x00]
        );
    }

    /// Read-only proof (PRD hard rule 1): walking the whole chain emits only
    /// seven-byte report-id-0x10 query templates. Parameters are the fixed ping
    /// 0x5A sniffer, a requested battery feature id, or a register address; there
    /// is no write, no lighting, DPI, polling rate, macro or firmware report.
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
            assert!(requests.len() < 200, "the walk is not terminating");
            assert_eq!(request.len(), SHORT_LEN, "request {request:02X?}");
            assert_eq!(request[0], REPORT_SHORT, "request {request:02X?}");
            if request[2] == ROOT_FEATURE_INDEX {
                if request[3] == function_byte(ROOT_FN_PING) {
                    assert_eq!(&request[4..], &[0x00, 0x00, PING_PARAM], "request {request:02X?}");
                } else {
                    assert_eq!(request[3], function_byte(ROOT_FN_GET_FEATURE_INDEX), "root function/software id, {request:02X?}");
                    assert_eq!(request[6], 0x00, "padding, {request:02X?}");
                    let asked = (u16::from(request[4]) << 8) | u16::from(request[5]);
                    assert!(
                        [
                            UNIFIED_BATTERY_FEATURE,
                            BATTERY_STATUS_FEATURE,
                            BATTERY_VOLTAGE_FEATURE,
                            ADC_MEASUREMENT_FEATURE,
                            CENTPP_SOC_FEATURE,
                        ]
                        .contains(&asked),
                        "asked for a feature that is not a battery read: 0x{asked:04X}"
                    );
                }
            } else if request[2] == HIDPP10_READ_REGISTER {
                assert!(
                    matches!(
                        request[3],
                        HIDPP10_BATTERY_CHARGE_REGISTER | HIDPP10_BATTERY_STATUS_REGISTER
                    ),
                    "register 0x{:02X} is not a battery read",
                    request[3]
                );
                assert_eq!(&request[4..], &[0x00, 0x00, 0x00]);
            } else {
                panic!("unexpected request {request:02X?}");
            }
            requests.push(request.clone());
            step = d.feed(&nothing_here(&request));
        }
        assert_eq!(requests.len(), DEVICE_INDICES.len() * (1 + SOURCES.len()));
        assert_eq!(SOURCES[LEGACY_START], Source::LegacyCharge);
    }

    /// The driver answers exactly once. A second report cannot silently replace a
    /// reading that was already handed out.
    #[test]
    fn a_finished_driver_refuses_further_reports() {
        let mut d = driver();
        let _ = send(d.start());
        let _ = send(d.feed(&ping_reply(DEV)));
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

    /// GPW1 behind its C539 receiver: the driver talks to slot 1, skips the
    /// battery features the mouse does not implement and reads 0x1001 voltage.
    #[test]
    fn gpw1_receiver_slot_one_reads_battery_voltage() {
        let mut d = Driver::new(LOGITECH_VID, 0xC539, 0xFF00, "USB Receiver")
            .use_indices(&[1]);
        let ping = send(d.start());
        assert_eq!(ping[1], 1);
        assert_eq!(ping[3], function_byte(ROOT_FN_PING));
        let ask = send(d.feed(&ping_reply(1)));
        assert_eq!(&ask[4..6], &[0x10, 0x04]);
        let ask = send(d.feed(&absent(1)));
        assert_eq!(&ask[4..6], &[0x10, 0x00]);
        let ask = send(d.feed(&absent(1)));
        assert_eq!(&ask[4..6], &[0x10, 0x01]);
        let read = send(d.feed(&found(1, 0x03)));
        assert_eq!(read, vec![0x10, 0x01, 0x03, 0x0C, 0x00, 0x00, 0x00]);
        let reading = done(d.feed(&reply(1, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x00])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("0x1001"), "note was {reading:?}");
    }

    /// A GPW1 slot that only speaks HID++ 1.0 falls through to register 0x0D
    /// on the same slot.
    #[test]
    fn gpw1_receiver_slot_one_falls_back_to_charge_register() {
        let mut d = Driver::new(LOGITECH_VID, 0xC539, 0xFF00, "USB Receiver")
            .use_indices(&[1]);
        let _ = send(d.start());
        let mut step = d.feed(&ping_reply(1));
        for _ in 0..5 {
            let request = send(step);
            assert_eq!(request[1], 1);
            assert_eq!(request[2], ROOT_FEATURE_INDEX, "request {request:02X?}");
            step = d.feed(&absent(1));
        }
        let register = send(step);
        assert_eq!(register, legacy_query_for(1, HIDPP10_BATTERY_CHARGE_REGISTER));
        let reading = done(d.feed(&legacy_reply(1, HIDPP10_BATTERY_CHARGE_REGISTER, [0x4E, 0x00, 0x50])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(true));
    }
}
