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
//! Evidence: 公开协议资料.org 0x1004/0x1000/0x1001 pages, 公开协议资料's documented
//! layouts, 公开协议资料's logitech reader and print tests,
//! 公开协议资料's logitech driver, and the 公开协议资料 hidpp.c
//! decoder. The 0x1000 `full + level 0` reading and the 0x1004 coarse fallback
//! come from 公开协议资料 and are marked with their evidence level in the comments.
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
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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
/// reference implementation (公开协议资料 0x0B, 公开协议资料 0x0A, 公开协议资料 0x07,
/// 公开协议资料 0x08, 公开协议资料 0x0D); 0x0C stays distinct from all of them.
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
/// 0x0003 deviceInformation: function 0 returns the model ids used to look
/// up a device-specific local discharge curve.
const DEVICE_INFO_FEATURE: u16 = 0x0003;
const DEVICE_INFO_FN_READ: u8 = 0x00;

/// 0x0005 deviceName: the paired device reports its own name and kind even when
/// the USB receiver that relays it is only named "USB Receiver" in Windows.
const DEVICE_NAME_FEATURE: u16 = 0x0005;
const DEVICE_NAME_FN_LENGTH: u8 = 0x00;
const DEVICE_NAME_FN_CHUNK: u8 = 0x01;
const DEVICE_NAME_FN_KIND: u8 = 0x02;
const DEVICE_NAME_MAX: usize = 64;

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
/// 公开协议资料 documents ("a
/// 13-point single-cell Li-Po curve, clamped to 0 % at 3,500 mV and 100 % at
/// 4,186 mV"). The intermediate points are the physical curve 公开协议资料 ships in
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

/// A local XML curve file larger than this is ignored so a malformed or
/// unrelated file cannot stall a battery read.
const CURVE_XML_MAX_BYTES: u64 = 8 * 1024 * 1024;
const CURVE_DIR_MAX_DEPTH: u8 = 4;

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
    /// Optional root query for 0x0003 deviceInformation (model ids).
    IdentityFeature,
    /// 0x0003 function 0: read model ids for local curve selection.
    IdentityInfo { index: u8 },
    /// Optional root query for 0x0005 deviceName after a reading succeeded.
    NameFeature,
    /// 0x0005 function 0: total name length in bytes.
    NameLength { index: u8 },
    /// 0x0005 function 1: name chunk starting at `offset`.
    NameChunk { index: u8, offset: u8 },
    /// 0x0005 function 2: device kind code.
    NameKind { index: u8 },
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
            Phase::IdentityFeature => (
                ROOT_FEATURE_INDEX,
                function_byte(ROOT_FN_GET_FEATURE_INDEX),
            ),
            Phase::IdentityInfo { index } => (index, function_byte(DEVICE_INFO_FN_READ)),
            Phase::NameFeature => (
                ROOT_FEATURE_INDEX,
                function_byte(ROOT_FN_GET_FEATURE_INDEX),
            ),
            Phase::NameLength { index } => (index, function_byte(DEVICE_NAME_FN_LENGTH)),
            Phase::NameChunk { index, .. } => (index, function_byte(DEVICE_NAME_FN_CHUNK)),
            Phase::NameKind { index } => (index, function_byte(DEVICE_NAME_FN_KIND)),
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
    /// Explicit local XML file or directory; never guessed or discovered.
    curve_source: Option<PathBuf>,
    /// Local curves loaded lazily from `curve_source`; None means not loaded.
    curves: Option<CurveBook>,
    /// Model ids reported by the device at the current slot (0x0003).
    model_ids: Vec<u16>,
    /// Whether the optional 0x0003 lookup already ran for the current slot.
    identity_checked: bool,
    /// Whether to ask 0x0005 for the paired device's own name/kind after a reading.
    want_name: bool,
    /// Whether the optional 0x0005 lookup already ran for the current reading.
    name_checked: bool,
    /// Device index whose name is being read.
    name_dev: u8,
    /// Feature index of 0x0005 on `name_dev`.
    name_index: u8,
    /// Total name length reported by function 0.
    name_total: usize,
    /// Name bytes collected so far.
    name_buf: Vec<u8>,
    /// Reading kept aside while the optional name lookup runs.
    pending: Option<Reading>,
    /// The paired device's own name, when 0x0005 answered.
    friendly_name: Option<String>,
    /// The paired device's own kind ("mouse" / "keyboard"), when 0x0005 fn2 answered.
    friendly_kind: Option<&'static str>,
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
            curve_source: None,
            curves: None,
            model_ids: Vec::new(),
            identity_checked: false,
            want_name: false,
            name_checked: false,
            name_dev: 0xFF,
            name_index: 0,
            name_total: 0,
            name_buf: Vec::new(),
            pending: None,
            friendly_name: None,
            friendly_kind: None,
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

    /// Read an explicit local XML file or directory of vendor discharge
    /// curves. Only this path is read (no network, no writes, no scanning
    /// unless it is a directory); a missing or malformed source falls back to
    /// the generic curve.
    pub fn with_local_curve_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.curve_source = Some(path.into());
        self.curves = None;
        self
    }

    /// Also ask feature 0x0005 for the name and kind of the device that answered
    /// (a receiver slot reports its paired mouse here instead of the dongle name).
    /// The lookup is enrichment only: any refusal, timeout or malformed answer
    /// returns the battery reading unchanged.
    pub fn with_device_name(mut self) -> Self {
        self.want_name = true;
        self
    }

    /// The name reported by the paired device through 0x0005, when it answered.
    pub fn device_name(&self) -> Option<&str> {
        self.friendly_name.as_deref()
    }

    /// "mouse" or "keyboard" when 0x0005 function 2 named the device kind.
    pub fn device_kind(&self) -> Option<&'static str> {
        self.friendly_kind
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

    fn current_device_index(&self) -> u8 {
        self.indices.get(self.slot).copied().unwrap_or(0xFF)
    }

    fn direct_pid(&self) -> Option<u16> {
        matches!(self.current_device_index(), 0xFF | 0x00).then_some(self.pid)
    }

    fn curve_source_available(&self) -> bool {
        self.curve_source.as_ref().is_some_and(|path| path.exists())
    }

    fn ensure_curves_loaded(&mut self) {
        if self.curves.is_none() {
            let book = match &self.curve_source {
                Some(path) if path.exists() => CurveBook::load(path),
                _ => CurveBook::default(),
            };
            self.curves = Some(book);
        }
    }

    /// Pick the local curve by model ids first, then by the direct endpoint
    /// PID; otherwise fall back to the universal single-cell curve.
    fn estimate_voltage(&self, millivolts: u16) -> (u8, Option<u16>) {
        if let Some(curves) = &self.curves {
            if let Some((pid, curve)) = curves.find(&self.model_ids, self.direct_pid()) {
                return (curve.percent(millivolts), Some(pid));
            }
        }
        (voltage_to_percent(millivolts), None)
    }

    /// Emit the first query: ping the first device index for this endpoint.
    pub fn start(&mut self) -> Step {
        self.slot = 0;
        self.source = 0;
        self.delay_ms = 0;
        self.read_timeout_ms = None;
        self.unified_soc = false;
        self.model_ids.clear();
        self.identity_checked = false;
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
            if self.pending.is_some() {
                return self.finish_name();
            }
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
            Phase::IdentityFeature => self.on_identity_feature_index(report, dev),
            Phase::IdentityInfo { index } => self.on_identity_info(report, index),
            Phase::NameFeature => self.on_name_feature(report),
            Phase::NameLength { index } => self.on_name_length(report, index),
            Phase::NameChunk { index, offset } => self.on_name_chunk(report, index, offset),
            Phase::NameKind { index } => self.on_name_kind(report, index),
            Phase::Finished => Step::Fail(Error::unexpected("driver already finished")),
        }
    }

    /// The transport timed out waiting for an answer to the pending request.
    ///
    /// A receiver slot that stayed silent during the ping may hold a parked
    /// 2.4G mouse that swallowed the first packet: retry the ping once after
    /// 60 ms with a 1200 ms window (公开协议资料, measured on a PRO X SUPERLIGHT).
    /// Any other silence means this slot is not answering right now; skip its
    /// remaining sources and ping the next index instead of aborting the walk.
    pub fn on_timeout(&mut self) -> Step {
        if self.pending.is_some() {
            // The battery reading is already in hand; a silent name lookup
            // must not throw it away or keep walking other slots.
            return self.finish_name();
        }
        if self.phase == Phase::Ping && self.silent_retries > 0 && !self.is_bluetooth() {
            self.silent_retries -= 1;
            self.delay_ms = 60;
            self.read_timeout_ms = Some(1200);
            return Step::Send(self.current_request());
        }
        if matches!(self.phase, Phase::IdentityFeature | Phase::IdentityInfo { .. }) {
            // The optional identity lookup must never block a battery read.
            self.identity_checked = true;
            return self.begin_source();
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

    /// Hand a successful reading back to the caller. With name enrichment on,
    /// 0x0005 is looked up once on the device index that just answered; any
    /// refusal or malformed answer falls back to the reading unchanged.
    fn emit(&mut self, reading: Reading) -> Step {
        if self.want_name && !self.name_checked {
            self.name_checked = true;
            self.name_dev = self.current_device_index();
            self.name_buf.clear();
            self.name_total = 0;
            self.pending = Some(reading);
            let dev = self.name_dev;
            return self.issue(
                Phase::NameFeature,
                feature_index_query(dev, DEVICE_NAME_FEATURE),
            );
        }
        self.phase = Phase::Finished;
        Step::Done(reading)
    }

    /// Emit the ping for the current device index.
    fn begin_slot(&mut self) -> Step {
        let Some(&dev) = self.indices.get(self.slot) else {
            return self.finish_no_reading();
        };
        self.source = 0;
        self.silent_retries = 1;
        self.model_ids.clear();
        self.identity_checked = false;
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
            Phase::IdentityFeature => feature_index_query(dev, DEVICE_INFO_FEATURE),
            Phase::IdentityInfo { index } => feature_call(dev, index, DEVICE_INFO_FN_READ),
            Phase::NameFeature => feature_index_query(dev, DEVICE_NAME_FEATURE),
            Phase::NameLength { index } => feature_call(dev, index, DEVICE_NAME_FN_LENGTH),
            Phase::NameChunk { index, offset } => {
                let mut query = feature_call(dev, index, DEVICE_NAME_FN_CHUNK);
                query[4] = offset;
                query
            }
            Phase::NameKind { index } => feature_call(dev, index, DEVICE_NAME_FN_KIND),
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
        if self.curve_source_available() && !self.identity_checked {
            let dev = self.current_device_index();
            return self.issue(
                Phase::IdentityFeature,
                feature_index_query(dev, DEVICE_INFO_FEATURE),
            );
        }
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
        if self.pending.is_some() {
            // Enrichment failures never cost the reading already in hand.
            return self.finish_name();
        }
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
        if matches!(self.phase, Phase::IdentityFeature | Phase::IdentityInfo { .. }) {
            // Optional identity enrichment is unavailable: keep reading battery sources.
            self.identity_checked = true;
            return self.begin_source();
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

    /// 0x0003 feature lookup: an absent/refused/index-0 answer simply skips
    /// identity enrichment and starts the normal battery-source walk.
    fn on_identity_feature_index(&mut self, report: &[u8], dev: u8) -> Step {
        if report[2] != ROOT_FEATURE_INDEX || report[3] != function_byte(ROOT_FN_GET_FEATURE_INDEX) {
            return self.finish_identity();
        }
        let index = report[4];
        if index == 0 {
            return self.finish_identity();
        }
        self.issue(
            Phase::IdentityInfo { index },
            feature_call(dev, index, DEVICE_INFO_FN_READ),
        )
    }

    /// 0x0003 function 0 long reply: byte 6 of the parameter block is the
    /// model-id bitmap (bits 1,2,4,8); each set bit contributes one big-endian
    /// u16 model id from parameter byte 7 on. A short or malformed reply is
    /// ignored rather than aborting the battery read.
    fn on_identity_info(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] == index
            && report[3] == function_byte(DEVICE_INFO_FN_READ)
            && report.len() >= LONG_LEN
        {
            let flags = report[10];
            let mut offset = 11usize;
            let mut count = 0usize;
            let mut ids = [0u16; 4];
            for flag in [0x01u8, 0x02, 0x04, 0x08] {
                if flags & flag == 0 {
                    continue;
                }
                if count >= ids.len() || offset + 1 >= report.len() {
                    break;
                }
                let id = u16::from_be_bytes([report[offset], report[offset + 1]]);
                offset += 2;
                if id != 0 {
                    ids[count] = id;
                    count += 1;
                }
            }
            self.model_ids.extend_from_slice(&ids[..count]);
        }
        self.finish_identity()
    }

    fn finish_identity(&mut self) -> Step {
        self.identity_checked = true;
        self.begin_source()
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
        // instead: 1,2,4,8 -> 5,20,60,100 % (公开协议资料 / 公开协议资料 levels).
        let exact = self.unified_soc && percent > 0;
        let value = if exact {
            percent
        } else {
            match coarse_level(level) {
                Some(estimate) => estimate,
                None => return self.advance_source(),
            }
        };
        // Status 0..=4 are named by unified_status_name below (公开协议资料 0x1004,
        // cross-checked against 公开协议资料's decipher_battery_unified), so this is a
        // documented charge state, not a guess.
        let charging = matches!(status, 1..=4);
        self.emit(Reading::new(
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
                // 公开协议资料 quirk (medium evidence, observed on 公开协议资料 only):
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
        self.emit(Reading::new(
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
        // 公开协议资料 0x1001: bit 7 is external power, bits 0..=2 are the charge
        // state (0 charging, 1 full, 2 not charging, 3..=7 undefined).
        // Charging is only proven by external power + a defined state 0/1; an
        // undefined state such as flags=0x83 must never read as charging/full.
        let external_power = flags & 0x80 != 0;
        let charge_state = flags & 0x07;
        let charging = external_power && matches!(charge_state, 0 | 1);
        let critical = flags & 0x20 != 0;
        if external_power && charge_state == 1 {
            return self.emit(Reading::new(
                100,
                Some(true),
                format!("HID++ 2.0 0x1001 {millivolts} mV full (100% from full state; voltage not used)"),
            ));
        }
        if charging {
            // External power raises cell voltage; a voltage-derived percentage
            // would overstate remaining capacity. Skip this source and let any
            // remaining source answer with a real value instead.
            return self.advance_source();
        }
        self.ensure_curves_loaded();
        let (percent, curve_pid) = self.estimate_voltage(millivolts);
        let basis = curve_basis_note(curve_pid);
        self.emit(Reading::new(
            percent,
            Some(false),
            format!(
                "HID++ 2.0 0x1001 {millivolts} mV approx {percent}% ({basis}{})",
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
        let charging = flags & 0x02 != 0;
        let full = flags & 0x04 != 0;
        if full {
            return self.emit(Reading::new(
                100,
                Some(true),
                format!("HID++ 2.0 0x1F20 ADC {millivolts} mV full (100% from full flag; voltage not used)"),
            ));
        }
        if charging {
            // Same rule as 0x1001: a charging cell voltage is not a capacity.
            return self.advance_source();
        }
        self.ensure_curves_loaded();
        let (percent, curve_pid) = self.estimate_voltage(millivolts);
        let basis = curve_basis_note(curve_pid);
        self.emit(Reading::new(
            percent,
            Some(false),
            format!(
                "HID++ 2.0 0x1F20 ADC {millivolts} mV approx {percent}% ({basis})"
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
        self.emit(Reading::new(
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
                self.emit(reading)
            }
            None => self.advance_source(),
        }
    }

    fn finish_name(&mut self) -> Step {
        if !self.name_buf.is_empty() {
            let text = String::from_utf8_lossy(&self.name_buf);
            let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c.is_control());
            if !trimmed.is_empty() && !trimmed.chars().any(char::is_control) {
                self.friendly_name = Some(trimmed.to_string());
            }
        }
        self.phase = Phase::Finished;
        match self.pending.take() {
            Some(reading) => Step::Done(reading),
            None => Step::Fail(Error::unexpected("deviceName lookup had no pending reading")),
        }
    }

    /// 0x0005 getFeatureIndex: absent/refused simply ends the optional lookup.
    fn on_name_feature(&mut self, report: &[u8]) -> Step {
        if report[2] != ROOT_FEATURE_INDEX
            || report[3] != function_byte(ROOT_FN_GET_FEATURE_INDEX)
        {
            return self.finish_name();
        }
        let index = report[4];
        if index == 0 {
            return self.finish_name();
        }
        self.name_index = index;
        let dev = self.name_dev;
        self.issue(
            Phase::NameLength { index },
            feature_call(dev, index, DEVICE_NAME_FN_LENGTH),
        )
    }

    /// 0x0005 function 0 returns the total name length in bytes.
    fn on_name_length(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] != index || report[3] != function_byte(DEVICE_NAME_FN_LENGTH) {
            return self.finish_name();
        }
        let total = usize::from(report[4]);
        if total == 0 {
            return self.finish_name();
        }
        self.name_total = total.min(DEVICE_NAME_MAX);
        let dev = self.name_dev;
        let mut query = feature_call(dev, index, DEVICE_NAME_FN_CHUNK);
        query[4] = 0;
        self.issue(Phase::NameChunk { index, offset: 0 }, query)
    }

    /// 0x0005 function 1 streams the name in chunks starting at the offset in
    /// parameter byte 0; each long report carries up to 16 bytes.
    fn on_name_chunk(&mut self, report: &[u8], index: u8, offset: u8) -> Step {
        if report[2] != index || report[3] != function_byte(DEVICE_NAME_FN_CHUNK) {
            return self.finish_name();
        }
        let available = report.len().saturating_sub(4);
        let want = self.name_total.saturating_sub(self.name_buf.len());
        let take = want.min(available);
        if take == 0 {
            return self.finish_name();
        }
        self.name_buf.extend_from_slice(&report[4..4 + take]);
        if self.name_buf.len() >= self.name_total {
            let dev = self.name_dev;
            return self.issue(
                Phase::NameKind { index },
                feature_call(dev, index, DEVICE_NAME_FN_KIND),
            );
        }
        let next = self.name_buf.len().min(usize::from(u8::MAX)) as u8;
        if next <= offset {
            return self.finish_name();
        }
        let dev = self.name_dev;
        let mut query = feature_call(dev, index, DEVICE_NAME_FN_CHUNK);
        query[4] = next;
        self.issue(Phase::NameChunk { index, offset: next }, query)
    }

    /// 0x0005 function 2 names the device family: 0/2 keyboard, 3..=5 mouse.
    fn on_name_kind(&mut self, report: &[u8], index: u8) -> Step {
        if report[2] == index && report[3] == function_byte(DEVICE_NAME_FN_KIND) {
            self.friendly_kind = match report[4] {
                0 | 2 => Some("keyboard"),
                3..=5 => Some("mouse"),
                _ => None,
            };
        }
        self.finish_name()
    }
}

/// 0x1004 coarse level bitmap -> representative percentage. The high bit wins
/// when a device sets several bits (公开协议资料 tests them in this order).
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

fn curve_basis_note(curve_pid: Option<u16>) -> String {
    match curve_pid {
        Some(pid) => format!("estimated from local discharge curve 0x{pid:04X}"),
        None => "estimated from voltage".to_string(),
    }
}

// ---- optional local discharge-curve XML --------------------------------

/// One locally supplied discharge curve. Points are (millivolts, percent),
/// ordered by voltage descending; percentages never rise as voltage falls.
#[derive(Clone, Debug, PartialEq)]
struct DischargeCurve {
    points: Vec<(u16, f32)>,
}

impl DischargeCurve {
    /// Linear interpolation between table points; clamp to the curve ends.
    fn percent(&self, millivolts: u16) -> u8 {
        let Some(&(top_mv, _)) = self.points.first() else {
            return 0;
        };
        if millivolts >= top_mv {
            return 100;
        }
        let Some(&(bottom_mv, _)) = self.points.last() else {
            return 0;
        };
        if millivolts <= bottom_mv {
            return 0;
        }
        for pair in self.points.windows(2) {
            let (hi_mv, hi_pct) = pair[0];
            let (lo_mv, lo_pct) = pair[1];
            if millivolts <= hi_mv && millivolts >= lo_mv {
                let span = i32::from(hi_mv - lo_mv);
                if span <= 0 {
                    return lo_pct.round().clamp(0.0, 100.0) as u8;
                }
                let offset = i32::from(millivolts - lo_mv);
                let value = lo_pct + (hi_pct - lo_pct) * offset as f32 / span as f32;
                return value.round().clamp(0.0, 100.0) as u8;
            }
        }
        0
    }
}

/// Discharge curves keyed by the product/model id in a local XML powermodel.
#[derive(Clone, Debug, Default)]
struct CurveBook {
    by_pid: HashMap<u16, DischargeCurve>,
}

impl CurveBook {
    /// Load an explicit file, or battery-named XML files under an explicit
    /// directory. Missing, unreadable and malformed sources yield an empty
    /// book so callers fall back to the generic curve. Nothing is written.
    fn load(path: &Path) -> Self {
        let mut book = Self::default();
        if !path.exists() {
            return book;
        }
        let mut files = Vec::new();
        if path.is_file() {
            files.push(path.to_path_buf());
        } else if path.is_dir() {
            collect_curve_files(path, 0, &mut files);
        }
        files.sort();
        for file in files {
            let Ok(metadata) = fs::metadata(&file) else {
                continue;
            };
            if !metadata.is_file() || metadata.len() > CURVE_XML_MAX_BYTES {
                continue;
            }
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            for (pid, curve) in parse_power_models(&text) {
                book.by_pid.entry(pid).or_insert(curve);
            }
        }
        book
    }

    /// Model ids win over the direct endpoint PID; both only match explicit
    /// local curves.
    fn find(&self, model_ids: &[u16], direct_pid: Option<u16>) -> Option<(u16, &DischargeCurve)> {
        for &id in model_ids {
            if let Some(curve) = self.by_pid.get(&id) {
                return Some((id, curve));
            }
        }
        let pid = direct_pid?;
        self.by_pid.get(&pid).map(|curve| (pid, curve))
    }
}

fn collect_curve_files(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth > CURVE_DIR_MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < CURVE_DIR_MAX_DEPTH {
                collect_curve_files(&path, depth + 1, out);
            }
        } else if kind.is_file() {
            let is_xml = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"));
            let is_battery = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.to_ascii_lowercase().contains("battery"));
            if is_xml && is_battery {
                out.push(path);
            }
        }
    }
}

/// Find an opening tag whose name is not just a prefix of a longer tag.
fn find_open_tag(text: &str, tag: &str) -> Option<usize> {
    let mut offset = 0usize;
    while let Some(relative) = text[offset..].find(tag) {
        let start = offset + relative;
        let after = start + tag.len();
        if text[after..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || c == '>' || c == '/')
        {
            return Some(start);
        }
        offset = after;
    }
    None
}

fn xml_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut search = tag;
    while let Some(pos) = search.find(name) {
        let boundary_before = pos == 0
            || search[..pos]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        let after = &search[pos + name.len()..];
        if boundary_before {
            if let Some(rest) = after.trim_start().strip_prefix('=') {
                let value = rest.trim_start();
                let quote = value.chars().next()?;
                if quote == '"' || quote == '\'' {
                    let inner = &value[quote.len_utf8()..];
                    if let Some(end) = inner.find(quote) {
                        return Some(&inner[..end]);
                    }
                }
            }
        }
        search = after;
    }
    None
}

fn parse_pid_attribute(tag: &str) -> Option<u16> {
    let raw = xml_attribute(tag, "pid")?.trim();
    let (digits, radix) = match raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None => (raw, 10),
    };
    u16::from_str_radix(digits, radix).ok()
}

/// Parse every `<powermodel pid="..."> ... <discharge><![CDATA[...]]>` block.
fn parse_power_models(text: &str) -> Vec<(u16, DischargeCurve)> {
    let mut models = Vec::new();
    let mut offset = 0usize;
    while let Some(relative) = find_open_tag(&text[offset..], "<powermodel") {
        let start = offset + relative;
        let Some(tag_end_rel) = text[start..].find('>') else {
            break;
        };
        let tag_end = start + tag_end_rel;
        let open_tag = &text[start..=tag_end];
        let body_start = tag_end + 1;
        let rest = &text[body_start..];
        let (block_end, next_offset) = match rest.find("</powermodel>") {
            Some(close) => {
                let end = body_start + close;
                (end, end + "</powermodel>".len())
            }
            None => {
                let next = rest
                    .find("<powermodel")
                    .map(|position| body_start + position)
                    .unwrap_or(text.len());
                (next, next)
            }
        };
        let block = &text[body_start..block_end];
        if let Some(pid) = parse_pid_attribute(open_tag) {
            if let Some(curve) = parse_discharge_curve(block) {
                models.push((pid, curve));
            }
        }
        offset = next_offset;
    }
    models
}

fn parse_discharge_curve(block: &str) -> Option<DischargeCurve> {
    let start = find_open_tag(block, "<discharge")?;
    let tag_end = start + block[start..].find('>')?;
    let body_start = tag_end + 1;
    let rest = &block[body_start..];
    let close = rest.find("</discharge>")?;
    let mut body = rest[..close].trim();
    if let Some(inner) = body.strip_prefix("<![CDATA[") {
        body = inner.split("]]>").next()?;
    }
    parse_discharge_rows(body)
}

fn parse_discharge_rows(body: &str) -> Option<DischargeCurve> {
    let mut samples: Vec<(u16, f32)> = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut columns = line.split(',');
        let Some(_time) = columns.next() else { continue };
        let Some(volts) = columns.next() else { continue };
        let Some(used) = columns.next() else { continue };
        let (Ok(volts), Ok(used)) = (
            volts.trim().parse::<f32>(),
            used.trim().parse::<f32>(),
        ) else {
            continue;
        };
        if !volts.is_finite() || !used.is_finite() || volts <= 0.0 || used < 0.0 {
            continue;
        }
        let millivolts = volts * 1000.0;
        if !(1.0..=f32::from(u16::MAX)).contains(&millivolts) {
            continue;
        }
        samples.push((millivolts.round() as u16, used));
    }
    if samples.len() < 2 {
        return None;
    }
    let total = samples
        .iter()
        .map(|(_, used)| *used)
        .fold(0.0f32, f32::max);
    if !(total > 0.0) {
        return None;
    }
    let mut points: Vec<(u16, f32)> = samples
        .iter()
        .map(|(millivolts, used)| {
            let percent = (100.0 * (1.0 - used / total)).clamp(0.0, 100.0);
            (*millivolts, percent)
        })
        .collect();
    points.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
    points.dedup_by(|a, b| a.0 == b.0);
    if points.len() < 2 {
        return None;
    }
    let mut previous = f32::INFINITY;
    for point in &mut points {
        if point.1 > previous {
            point.1 = previous;
        }
        previous = point.1;
    }
    Some(DischargeCurve { points })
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

    /// 公开协议资料 0x1004 unifiedBattery: function 0 is get_capabilities and its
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

    /// A receiver slot answers its own name and family through feature 0x0005
    /// after the battery read, without changing the reading. This is what turns
    /// a row called "USB Receiver" into the paired mouse (G502, G304, ...).
    #[test]
    fn device_name_and_kind_follow_a_successful_reading() {
        let mut d = driver().with_device_name();
        let _ = send(open_slot(&mut d));
        let _ = send(d.feed(&found(DEV, 0x08)));
        let _ = send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_CAPABILITIES, [0x0F, 0x03, 0x00])));
        let name_feature = send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [80, 0x04, 0x00])));
        assert_eq!(
            name_feature,
            feature_index_query(DEV, DEVICE_NAME_FEATURE),
            "the reading must be followed by a 0x0005 feature query"
        );
        let length_request = send(d.feed(&found(DEV, 0x09)));
        assert_eq!(length_request, feature_call(DEV, 0x09, DEVICE_NAME_FN_LENGTH));
        let chunk_request = send(d.feed(&reply(DEV, 0x09, DEVICE_NAME_FN_LENGTH, [11, 0, 0])));
        let mut expected = feature_call(DEV, 0x09, DEVICE_NAME_FN_CHUNK);
        expected[4] = 0;
        assert_eq!(chunk_request, expected);
        let mut chunk = vec![REPORT_LONG, DEV, 0x09, function_byte(DEVICE_NAME_FN_CHUNK)];
        chunk.extend_from_slice(b"G502 X PLUS");
        chunk.resize(LONG_LEN, 0);
        let kind_request = send(d.feed(&chunk));
        assert_eq!(kind_request, feature_call(DEV, 0x09, DEVICE_NAME_FN_KIND));
        let reading = done(d.feed(&reply(DEV, 0x09, DEVICE_NAME_FN_KIND, [3, 0, 0])));
        assert_eq!(reading.battery, 80);
        assert_eq!(d.device_name(), Some("G502 X PLUS"));
        assert_eq!(d.device_kind(), Some("mouse"));
    }

    /// A device without 0x0005 (or a refused lookup) still hands back its
    /// battery reading; the USB product string remains the fallback name.
    #[test]
    fn missing_device_name_feature_keeps_the_battery_reading() {
        let mut d = driver().with_device_name();
        let _ = send(open_slot(&mut d));
        let _ = send(d.feed(&found(DEV, 0x08)));
        let _ = send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_CAPABILITIES, [0x0F, 0x03, 0x00])));
        let name_feature = send(d.feed(&reply(DEV, 0x08, UNIFIED_FN_INFO, [77, 0x04, 0x00])));
        assert_eq!(name_feature, feature_index_query(DEV, DEVICE_NAME_FEATURE));
        let reading = done(d.feed(&absent(DEV)));
        assert_eq!(reading.battery, 77);
        assert_eq!(d.device_name(), None);
        assert_eq!(d.device_kind(), None);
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

    /// 公开协议资料 quirk (medium evidence): while charging, firmware often reports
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

    /// 公开协议资料 0x1000 status values 5..=7 are invalid battery, thermal error and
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

    /// 公开协议资料 0x1001: the reply is [mV high, mV low, flags], big-endian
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
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x82])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(false));
        assert!(
            reading.note.contains("estimated"),
            "a voltage derived percentage must say it is an estimate, note was {reading:?}"
        );
        assert!(reading.note.contains("3978 mV"));
    }

    /// The curve endpoints 公开协议资料 documents (3500 mV = 0 %, 4186 mV = 100 %)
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
    fn adc_feature_charging_skips_voltage_estimate() {
        let mut d = driver();
        let request = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        assert_eq!(request, vec![0x10, DEV, 0x00, 0x0C, 0x1F, 0x20, 0x00]);
        let adc_request = send(d.feed(&found(DEV, 0x0A)));
        assert_eq!(adc_request, vec![0x10, DEV, 0x0A, 0x0C, 0x00, 0x00, 0x00]);
        let next = send(d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x03])));
        assert_eq!(next, vec![0x10, DEV, 0x00, 0x0C, 0x01, 0x04, 0x00]);
    }

    #[test]
    fn adc_feature_discharging_is_not_charging() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0A)));
        let reading = done(d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x01])));
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("0x1F20"), "note was {reading:?}");
        assert!(reading.note.contains("estimated"), "note was {reading:?}");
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

    // ---- optional local discharge curves and charging suppression --------

    const LOCAL_CURVE_XML: &str = concat!(
        "<curves>\n",
        "<powermodel pid=\"0xC094\"><discharge><![CDATA[\n",
        "time,volts,used_energy\n",
        "0,4.2,0\n60,4.0,10\n120,3.8,40\n180,3.6,80\n240,3.4,100\n",
        "]]></discharge></powermodel>\n",
        "<powermodel pid=\"0xC0AB\"><discharge><![CDATA[\n",
        "0,4.2,0\n1,4.0,25\n2,3.8,50\n3,3.6,75\n4,3.4,100\n",
        "]]></discharge></powermodel>\n",
        "</curves>\n"
    );

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("vov-hidpp-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp curve dir");
            Self(path)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create temp parent");
            }
            fs::write(&path, text).expect("write curve fixture");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A long 0x0003 function 0 answer carrying the model-id bitmap and ids.
    fn identity_info_reply(dev: u8, index: u8, flags: u8, ids: &[u16]) -> Vec<u8> {
        let mut report = vec![REPORT_LONG, dev, index, function_byte(DEVICE_INFO_FN_READ)];
        report.resize(LONG_LEN, 0x00);
        report[10] = flags;
        let mut offset = 11usize;
        for id in ids {
            if offset + 1 >= LONG_LEN {
                break;
            }
            report[offset] = (id >> 8) as u8;
            report[offset + 1] = (id & 0xFF) as u8;
            offset += 2;
        }
        report
    }

    /// Answer absent feature queries from an already-issued step until the
    /// wanted battery feature is asked for.
    fn walk_from_feature_query(d: &mut Driver, mut step: Step, feature: u16) -> Vec<u8> {
        loop {
            let request = send(step);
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

    #[test]
    fn discharge_curve_interpolates_and_clamps() {
        let models = parse_power_models(LOCAL_CURVE_XML);
        assert_eq!(models.len(), 2);
        let curve = &models
            .iter()
            .find(|(pid, _)| *pid == 0xC094)
            .expect("0xC094 curve")
            .1;
        assert_eq!(curve.percent(4300), 100);
        assert_eq!(curve.percent(4200), 100);
        assert_eq!(curve.percent(4100), 95);
        assert_eq!(curve.percent(3978), 87);
        assert_eq!(curve.percent(3900), 75);
        assert_eq!(curve.percent(3600), 20);
        assert_eq!(curve.percent(3500), 10);
        assert_eq!(curve.percent(3400), 0);
        assert_eq!(curve.percent(3000), 0);
    }

    #[test]
    fn malformed_curve_tables_are_ignored() {
        assert!(parse_power_models("<powermodel pid=\"0xC094\"></powermodel>").is_empty());
        assert!(parse_power_models(
            "<powermodel pid=\"0xC094\"><discharge><![CDATA[0,4.2,0]]></discharge></powermodel>"
        )
        .is_empty());
        assert!(parse_power_models(
            "<powermodel pid=\"0xC094\"><discharge><![CDATA[0,4.2,0\n1,4.0,0]]></discharge></powermodel>"
        )
        .is_empty());
        assert!(parse_power_models(
            "<powermodel pid=\"0xC094\"><discharge><![CDATA[0,4.2,bad\n1,4.0,2]]></discharge></powermodel>"
        )
        .is_empty());
        let decimal = parse_power_models(
            "<powermodel pid=\"49300\"><discharge><![CDATA[\n# debug\n0,4.2,0\n1,4.0,100\n]]></discharge></powermodel>",
        );
        assert_eq!(decimal.len(), 1);
        assert_eq!(decimal[0].0, 0xC094);
    }

    #[test]
    fn curve_book_reads_only_battery_xml_from_directory() {
        let dir = TempDir::new("dir-scan");
        dir.write("mouse_battery.xml", LOCAL_CURVE_XML);
        dir.write(
            "decoy.xml",
            "<curves><powermodel pid=\"0x1111\"><discharge><![CDATA[0,4.2,0\n1,4.0,100]]></discharge></powermodel></curves>",
        );
        dir.write(
            "depot/1/headset_battery.XML",
            "<curves><powermodel pid=\"0x2222\"><discharge><![CDATA[0,4.2,0\n1,4.0,100]]></discharge></powermodel></curves>",
        );
        let book = CurveBook::load(&dir.0);
        assert!(book.find(&[0xC0AB], None).is_some());
        assert!(book.find(&[0xC094], None).is_some());
        assert!(book.find(&[0x1111], None).is_none());
        assert!(book.find(&[0x2222], None).is_some());
        assert!(CurveBook::load(&dir.0.join("missing")).by_pid.is_empty());
        let direct = CurveBook::load(&dir.0.join("decoy.xml"));
        assert!(direct.find(&[0x1111], None).is_some());
    }

    #[test]
    fn direct_pid_selects_local_curve() {
        let dir = TempDir::new("direct");
        let path = dir.write("mouse_battery.xml", LOCAL_CURVE_XML);
        let mut d = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&path);
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x00])));
        assert_eq!(reading.battery, 87);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("local discharge curve 0xC094"), "note was {reading:?}");
        assert!(reading.note.contains("3978 mV"), "note was {reading:?}");
    }

    #[test]
    fn model_id_curve_wins_over_direct_pid() {
        let dir = TempDir::new("model-id");
        let path = dir.write("mouse_battery.xml", LOCAL_CURVE_XML);
        let mut d = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&path);
        let _ = send(d.start());
        let ask = send(d.feed(&ping_reply(DEV)));
        assert_eq!(ask, vec![0x10, DEV, 0x00, 0x0C, 0x00, 0x03, 0x00]);
        let info = send(d.feed(&found(DEV, 0x05)));
        assert_eq!(info, vec![0x10, DEV, 0x05, 0x0C, 0x00, 0x00, 0x00]);
        let step = d.feed(&identity_info_reply(DEV, 0x05, 0x01, &[0xC0AB]));
        let _ = walk_from_feature_query(&mut d, step, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x00])));
        assert_eq!(reading.battery, 72);
        assert!(reading.note.contains("local discharge curve 0xC0AB"), "note was {reading:?}");
    }

    #[test]
    fn receiver_device_model_id_selects_curve() {
        let dir = TempDir::new("receiver");
        let path = dir.write("mouse_battery.xml", LOCAL_CURVE_XML);
        let mut d = Driver::new(LOGITECH_VID, 0xC539, 0xFF00, "USB Receiver")
            .use_indices(&[1])
            .with_local_curve_path(&path);
        let ping = send(d.start());
        assert_eq!(ping[1], 1);
        let ask = send(d.feed(&ping_reply(1)));
        assert_eq!(ask, vec![0x10, 1, 0x00, 0x0C, 0x00, 0x03, 0x00]);
        let info = send(d.feed(&found(1, 0x06)));
        assert_eq!(info, vec![0x10, 1, 0x06, 0x0C, 0x00, 0x00, 0x00]);
        let step = d.feed(&identity_info_reply(1, 0x06, 0x06, &[0x1234, 0xC0AB]));
        let _ = walk_from_feature_query(&mut d, step, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(1, 0x03)));
        let reading = done(d.feed(&reply(1, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x00])));
        assert_eq!(reading.battery, 72);
        assert!(reading.note.contains("local discharge curve 0xC0AB"), "note was {reading:?}");
    }

    #[test]
    fn missing_curve_path_falls_back_without_identity_query() {
        let dir = TempDir::new("missing");
        let missing = dir.0.join("not-there");
        let mut probe = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&missing);
        let _ = send(probe.start());
        assert_eq!(
            send(probe.feed(&ping_reply(DEV))),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
        let mut d = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&missing);
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x00])));
        assert_eq!(reading.battery, 78);
        assert!(reading.note.contains("estimated from voltage"));
        assert!(!reading.note.contains("local discharge curve"));
    }

    #[test]
    fn malformed_curve_xml_falls_back_to_generic() {
        let dir = TempDir::new("malformed");
        let path = dir.write(
            "broken_battery.xml",
            "<powermodel pid=\"0xC094\"><discharge><![CDATA[broken]]></discharge></powermodel>",
        );
        let mut d = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&path);
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x00])));
        assert_eq!(reading.battery, 78);
        assert!(reading.note.contains("estimated from voltage"));
    }

    #[test]
    fn identity_lookup_failures_do_not_block_battery_read() {
        let dir = TempDir::new("identity-fail");
        let path = dir.write("mouse_battery.xml", LOCAL_CURVE_XML);
        let mut errored = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&path);
        let _ = send(errored.start());
        assert_eq!(
            send(errored.feed(&ping_reply(DEV))),
            vec![0x10, DEV, 0x00, 0x0C, 0x00, 0x03, 0x00]
        );
        assert_eq!(
            send(errored.feed(&error_frame(
                DEV,
                ROOT_FEATURE_INDEX,
                ROOT_FN_GET_FEATURE_INDEX,
                0x05
            ))),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
        let mut timed_out = Driver::new(LOGITECH_VID, 0xC094, 0xFF00, "Wireless Mouse")
            .with_local_curve_path(&path);
        let _ = send(timed_out.start());
        let _ = send(timed_out.feed(&ping_reply(DEV)));
        assert_eq!(
            send(timed_out.on_timeout()),
            vec![0x10, DEV, 0x00, 0x0C, 0x10, 0x04, 0x00]
        );
    }

    #[test]
    fn voltage_charging_skips_voltage_estimate() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        let next = send(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x80])));
        assert_eq!(next, vec![0x10, DEV, 0x00, 0x0C, 0x1F, 0x20, 0x00]);
    }

    #[test]
    fn voltage_full_state_reports_full_without_voltage_estimate() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, BATTERY_VOLTAGE_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x03)));
        let reading = done(d.feed(&reply(DEV, 0x03, VOLTAGE_FN_READ, [0x0F, 0x8A, 0x81])));
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("full"), "note was {reading:?}");
        assert!(!reading.note.contains("estimated"), "note was {reading:?}");
        assert!(!reading.note.contains("approx"), "note was {reading:?}");
    }

    #[test]
    fn adc_full_flag_reports_full_without_voltage_estimate() {
        let mut d = driver();
        let _ = walk_to_feature(&mut d, ADC_MEASUREMENT_FEATURE);
        let _ = send(d.feed(&found(DEV, 0x0A)));
        let reading = done(d.feed(&reply(DEV, 0x0A, ADC_FN_READ, [0x0F, 0x8A, 0x05])));
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("full"), "note was {reading:?}");
        assert!(!reading.note.contains("approx"), "note was {reading:?}");
    }
}
