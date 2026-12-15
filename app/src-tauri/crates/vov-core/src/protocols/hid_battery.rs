//! Standard battery reader: the Bluetooth SIG Battery Service value Windows
//! stores for a paired device, plus the HID "Battery Strength" usage for wired
//! devices that expose one.
//!
//! Owned by the standard-battery work stream: replace the stub bodies, keep the
//! public shape (ID / matches / Driver::new / start / feed) so the probe and the
//! app keep compiling. See PRD §14 M6.
//!
//! # Where the number comes from
//!
//! There are two independent sources, and neither of them is a report we ask for:
//!
//! 1. **Windows device property.** For every device paired over Bluetooth (BLE or
//!    classic), Windows caches the SIG Battery Service level and exposes it as
//!    `DEVPKEY_Bluetooth_Battery` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` PID 2).
//!    The transport reads that property itself and hands the integer to
//!    [`from_windows_property`]. This is the path that works for a device that is
//!    asleep, because the value is *cached* — that is exactly why the `is_connected`
//!    flag changes the note instead of suppressing the reading.
//! 2. **HID Generic Device Controls.** A wired device may declare usage page
//!    `0x0006` usage `0x0020` (Battery Strength) as an input field. The transport
//!    resolves the field's bit offset/size/logical maximum from the report
//!    descriptor and hands the raw report to [`from_strength_bits`].
//!
//! # Read-only contract (PRD hard rule 1)
//!
//! Neither source is polled: the SIG value is a cached property and the HID value
//! is a pushed input report. There is no standard *query* report for either, and a
//! guessed report id could be a write, so [`Driver::start`] and [`Driver::feed`]
//! **never** return [`Step::Send`]. When the driver cannot produce a reading it
//! fails with a message that names the path the transport should take instead.

use super::{Error, Reading, Step};

pub const ID: &str = "hid-battery";

/// HID usage page "Generic Device Controls" (HID Usage Tables 1.4, §4).
pub const USAGE_PAGE_GENERIC_DEVICE_CONTROLS: u16 = 0x0006;

/// HID usage "Battery Strength" inside [`USAGE_PAGE_GENERIC_DEVICE_CONTROLS`].
pub const USAGE_BATTERY_STRENGTH: u16 = 0x0020;

/// The property identifier of `DEVPKEY_Bluetooth_Battery` PID 2 (the level).
pub const WINDOWS_BATTERY_PID: u32 = 2;

/// Highest level a reading may carry, per PRD (0..=100).
const MAX_LEVEL: i64 = 100;

/// Readings taken from the Windows property.
///
/// `level` is the raw PID 2 value as Windows stores it. This function is the only
/// place that decides whether that integer is a battery level at all:
///
/// * `0xFF`, `0xFFFF` and `0xFFFF_FFFF` are the SIG/Windows "unknown" sentinels.
///   They become [`Error::NoReading`]; they must never turn into 0% or 100%.
/// * A negative value is impossible for a level and becomes [`Error::OutOfRange`].
/// * Anything above 100 that is not one of the sentinels also becomes
///   [`Error::OutOfRange`], for the same reason.
/// * `0` and `100` are legal readings and are returned as such.
///
/// `is_connected` never suppresses a reading. A cached value from a device that is
/// currently away is still the last real level Windows saw, so it is returned with
/// `cached, device not connected` appended to the note; the panel needs that to
/// label the number honestly instead of showing `—`.
///
/// Standard battery service carries no charge state at all: Windows projects
/// `0x2A19` (Battery Level) and publishes nothing for `0x2BED` (Battery Level
/// Status, the one that would carry a power state), so `charging` is `None` and
/// the note says `charging unknown`.
pub fn from_windows_property(level: i64, is_connected: bool) -> Result<Reading, Error> {
    match level {
        0xFF | 0xFFFF | 0xFFFF_FFFF => {
            return Err(Error::no_reading(format!(
                "Windows battery property value {level} is the unknown sentinel"
            )))
        }
        _ => {}
    }
    if level < 0 {
        return Err(Error::OutOfRange(level));
    }
    if level > MAX_LEVEL {
        return Err(Error::OutOfRange(level));
    }
    let note = if is_connected {
        format!("Windows Bluetooth battery property {level}% (charging unknown)")
    } else {
        format!(
            "Windows Bluetooth battery property {level}% (charging unknown; cached, device not connected)"
        )
    };
    Ok(Reading::new(level as u8, None, note))
}

/// Reads the HID Generic Device Controls "Battery Strength" field out of a report.
///
/// `bit_offset` and `bit_size` come from the report descriptor (they are what
/// `HidP_GetValueCaps` reports); `logical_max` is the field's logical maximum.
///
/// `bit_offset` counts from the first byte of `report`, so the caller decides
/// whether that slice still starts with a report id. `HidP_GetValueCaps` offsets
/// are relative to the report *payload*, so pass payload bytes with the report id
/// already stripped.
///
/// Bits are packed LSB-first (HID little-endian bit order): bit 0 of the field is
/// bit `bit_offset % 8` of byte `bit_offset / 8`, and the field's most significant
/// bit lands at `bit_offset + bit_size - 1`. Unaligned fields that straddle bytes
/// are therefore handled.
///
/// The raw value is normalised to 0..=100 with rounding against `logical_max`. A
/// value above `logical_max` is not a level: the all-ones value of the field (the
/// usual "not supported / unknown" pattern) becomes [`Error::NoReading`] and
/// anything else becomes [`Error::OutOfRange`]. `logical_max <= 0` means the
/// descriptor is unusable and fails rather than dividing by zero.
pub fn from_strength_bits(
    report: &[u8],
    bit_offset: usize,
    bit_size: usize,
    logical_max: i64,
) -> Result<Reading, Error> {
    if bit_size == 0 || bit_size > 32 {
        return Err(Error::unexpected(format!(
            "battery strength field width {bit_size} is not 1..=32 bits"
        )));
    }
    if logical_max <= 0 {
        return Err(Error::unexpected(format!(
            "battery strength logical maximum {logical_max} is not positive"
        )));
    }
    let need_bits = match bit_offset.checked_add(bit_size) {
        Some(bits) => bits,
        None => return Err(Error::unexpected("battery strength bit range overflows")),
    };
    let need_bytes = need_bits / 8 + usize::from(need_bits % 8 != 0);
    if report.len() < need_bytes {
        return Err(Error::short(report.len(), need_bytes));
    }

    let mut value: u64 = 0;
    for bit in 0..bit_size {
        let index = bit_offset + bit;
        let set = (report[index / 8] >> (index % 8)) & 1;
        value |= u64::from(set) << bit;
    }

    from_strength_value(value, bit_size as u16, logical_max)
}

/// Normalise one Battery Strength value already extracted by the transport
/// (`HidP_GetUsageValue`, or the bit reader above). The value is compared with
/// the descriptor's logical maximum and scaled to 0..=100; the all-ones
/// sentinel and anything above the maximum are errors, never a fabricated 0%.
pub fn from_strength_value(value: u64, bit_size: u16, logical_max: i64) -> Result<Reading, Error> {
    if bit_size == 0 || bit_size > 32 {
        return Err(Error::unexpected(format!(
            "battery strength field width {bit_size} is not 1..=32 bits"
        )));
    }
    if logical_max <= 0 {
        return Err(Error::unexpected(format!(
            "battery strength logical maximum {logical_max} is not positive"
        )));
    }
    let all_ones = (1u64 << bit_size) - 1;
    let ceiling = logical_max as u64;
    if value == all_ones && value > ceiling {
        return Err(Error::no_reading(format!(
            "battery strength {value} is the all-ones sentinel of a {bit_size}-bit field"
        )));
    }
    if value > ceiling {
        return Err(Error::OutOfRange(value as i64));
    }
    // value <= ceiling, so this rounds into 0..=100 and never past the ends.
    let level = (value * 100 + ceiling / 2) / ceiling;
    let note = format!(
        "HID Generic Device Controls 0x0006/0x0020 strength {value}/{logical_max} -> {level}% (charging unknown)"
    );
    Ok(Reading::new(level as u8, None, note))
}

/// The descriptor-derived shape of the Battery Strength field, if the transport
/// resolved one. Kept private: the transport sets it through
/// [`Driver::with_strength_layout`].
#[derive(Clone, Copy)]
struct StrengthLayout {
    bit_offset: usize,
    bit_size: usize,
    logical_max: i64,
}

pub struct Driver {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub product: String,
    strength: Option<StrengthLayout>,
}

impl Driver {
    pub fn new(vid: u16, pid: u16, usage_page: u16, product: &str) -> Self {
        Self {
            vid,
            pid,
            usage_page,
            product: product.to_string(),
            strength: None,
        }
    }

    /// Supplies the Battery Strength field layout the transport resolved from the
    /// report descriptor, which is what makes [`Driver::feed`] able to parse a
    /// pushed report. Without it, [`Driver::feed`] fails instead of guessing an
    /// offset — a guessed offset can silently read the wrong field.
    pub fn with_strength_layout(mut self, bit_offset: usize, bit_size: usize, logical_max: i64) -> Self {
        self.strength = Some(StrengthLayout {
            bit_offset,
            bit_size,
            logical_max,
        });
        self
    }

    /// Starts the standard battery path.
    ///
    /// Nothing is ever written to the device: the SIG level is a cached Windows
    /// property and Battery Strength is an input field, so there is no query report
    /// to send and sending a guess would break the read-only rule. The returned
    /// [`Error::NoReading`] names the path to use instead, and the transport is
    /// expected to stay subscribed to input reports (when a layout was supplied) or
    /// to read the property through [`from_windows_property`].
    pub fn start(&mut self) -> Step {
        let detail = if self.strength.is_some() {
            "standard battery is pushed, not polled: nothing to send, wait for an input report"
        } else if self.usage_page == USAGE_PAGE_GENERIC_DEVICE_CONTROLS {
            "battery strength layout not resolved: supply the descriptor bit offset/size and logical maximum, or read the Windows battery property"
        } else {
            "device exposes no HID generic device controls (0x0006): read the Windows battery property"
        };
        Step::Fail(Error::no_reading(detail))
    }

    /// Parses one report handed up by the transport.
    ///
    /// With a layout from [`Driver::with_strength_layout`] this is a pure parse of
    /// the Battery Strength field and every failure mode of
    /// [`from_strength_bits`] is passed through. Without one it refuses, because
    /// the driver has no bit offset to trust.
    pub fn feed(&mut self, report: &[u8]) -> Step {
        match self.strength {
            Some(layout) => {
                match from_strength_bits(report, layout.bit_offset, layout.bit_size, layout.logical_max)
                {
                    Ok(reading) => Step::Done(reading),
                    Err(error) => Step::Fail(error),
                }
            }
            None => Step::Fail(Error::no_reading(format!(
                "no Battery Strength layout for vid={:04X} pid={:04X} usage page {:04X}",
                self.vid, self.pid, self.usage_page
            ))),
        }
    }
}

/// True for every device, because this is the chain's last resort.
///
/// Anything that matched HID++ or ASUS Omni never reaches here. What is left is
/// every device whose level only exists as a Windows battery property or as a HID
/// Battery Strength field — including the ones that expose neither, which is fine:
/// the two readers above return [`Error::NoReading`] and the panel shows `—`
/// instead of a fabricated 0%.
pub fn matches(_vid: u16, _pid: u16, _product: &str, _usage_page: u16) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level_of(reading: &Reading) -> u8 {
        reading.battery
    }

    // ---- from_windows_property: legal values -------------------------------

    #[test]
    fn property_accepts_a_normal_level() {
        let reading = from_windows_property(94, true).expect("94 is a legal level");
        assert_eq!(level_of(&reading), 94);
        assert_eq!(reading.charging, None, "standard battery has no charge state");
        assert!(reading.note.contains("charging unknown"));
        assert!(!reading.note.contains("cached"));
    }

    #[test]
    fn property_accepts_zero_and_hundred() {
        assert_eq!(level_of(&from_windows_property(0, true).unwrap()), 0);
        assert_eq!(level_of(&from_windows_property(100, true).unwrap()), 100);
    }

    #[test]
    fn property_marks_a_cached_reading_from_a_disconnected_device() {
        let reading = from_windows_property(94, false).expect("a cached level is still a reading");
        assert_eq!(level_of(&reading), 94);
        assert_eq!(reading.charging, None);
        assert!(
            reading.note.contains("cached, device not connected"),
            "note was {:?}",
            reading.note
        );
        assert!(reading.note.contains("charging unknown"));
    }

    // ---- from_windows_property: sentinels and out of range ------------------

    #[test]
    fn property_rejects_the_byte_sentinel() {
        assert_eq!(
            from_windows_property(0xFF, true),
            Err(Error::NoReading(
                "Windows battery property value 255 is the unknown sentinel".to_string()
            ))
        );
    }

    #[test]
    fn property_rejects_the_word_sentinel() {
        match from_windows_property(0xFFFF, true) {
            Err(Error::NoReading(detail)) => assert!(detail.contains("65535"), "detail {detail}"),
            other => panic!("0xFFFF must not become a level, got {other:?}"),
        }
    }

    #[test]
    fn property_rejects_the_32_bit_sentinel() {
        assert!(matches!(
            from_windows_property(0xFFFF_FFFF, true),
            Err(Error::NoReading(_))
        ));
    }

    #[test]
    fn property_rejects_a_negative_level() {
        assert_eq!(from_windows_property(-1, true), Err(Error::OutOfRange(-1)));
        assert_eq!(from_windows_property(-40, true), Err(Error::OutOfRange(-40)));
    }

    #[test]
    fn property_rejects_a_level_above_hundred() {
        assert_eq!(from_windows_property(101, true), Err(Error::OutOfRange(101)));
        assert_eq!(
            from_windows_property(i64::MAX, true),
            Err(Error::OutOfRange(i64::MAX))
        );
    }

    #[test]
    fn property_never_reports_charging() {
        for level in [0i64, 1, 50, 99, 100] {
            assert_eq!(from_windows_property(level, true).unwrap().charging, None);
            assert_eq!(from_windows_property(level, false).unwrap().charging, None);
        }
    }

    // ---- from_strength_bits: legal values ----------------------------------

    #[test]
    fn strength_accepts_an_eight_bit_field() {
        let reading = from_strength_bits(&[94], 0, 8, 100).expect("94/100 is legal");
        assert_eq!(level_of(&reading), 94);
        assert_eq!(reading.charging, None);
        assert!(reading.note.contains("charging unknown"));
        assert!(reading.note.contains("0x0006/0x0020"));
    }

    #[test]
    fn strength_accepts_zero_and_full() {
        assert_eq!(level_of(&from_strength_bits(&[0], 0, 8, 100).unwrap()), 0);
        assert_eq!(level_of(&from_strength_bits(&[100], 0, 8, 100).unwrap()), 100);
    }

    #[test]
    fn strength_rounding_rounds_to_nearest() {
        // 1 of 255 is far below half a percent, 128 of 255 is just over half.
        assert_eq!(level_of(&from_strength_bits(&[1], 0, 8, 255).unwrap()), 0);
        assert_eq!(level_of(&from_strength_bits(&[128], 0, 8, 255).unwrap()), 50);
        assert_eq!(level_of(&from_strength_bits(&[255], 0, 8, 255).unwrap()), 100);
    }

    #[test]
    fn strength_is_little_endian_across_two_bytes() {
        // 0x02 0x01 is LSB-first 0x0102 = 258. A big-endian reader would see 513,
        // which is above the logical maximum and would fail instead.
        let reading = from_strength_bits(&[0x02, 0x01], 0, 16, 258).expect("258 of 258");
        assert_eq!(level_of(&reading), 100);
        assert_eq!(
            from_strength_bits(&[0x02, 0x01], 0, 16, 257),
            Err(Error::OutOfRange(258))
        );
    }

    // ---- from_strength_bits: unaligned fields ------------------------------

    #[test]
    fn strength_reads_a_five_bit_field_at_offset_three() {
        // Bits 0..2 are 0b101, bits 3..7 are 0b10110 = 22, so the field at
        // bit_offset 3 / bit_size 5 must read 22 and ignore the low three bits.
        let report = [0b1011_0101u8];
        let reading = from_strength_bits(&report, 3, 5, 31).expect("22 of 31");
        // 22 * 100 + 15 = 2215, / 31 = 71.
        assert_eq!(level_of(&reading), 71);
        assert!(reading.note.contains("22/31"), "note {:?}", reading.note);

        // The whole byte is 181, which is above that field's logical maximum, so a
        // driver that ignored the offset would fail here instead of reading 71.
        assert_eq!(
            from_strength_bits(&report, 0, 8, 31),
            Err(Error::OutOfRange(181))
        );
    }

    #[test]
    fn strength_reads_a_field_that_straddles_bytes() {
        // 1000 at bit_offset 4 over 16 bits needs three bytes: 4 + 16 = 20 bits.
        let mut report = [0u8; 3];
        for bit in 0..16usize {
            if (1000u64 >> bit) & 1 == 1 {
                let index = 4 + bit;
                report[index / 8] |= 1 << (index % 8);
            }
        }
        let reading = from_strength_bits(&report, 4, 16, 1000).expect("1000 of 1000");
        assert_eq!(level_of(&reading), 100);
        // Same bits, asked for one byte too few.
        assert_eq!(
            from_strength_bits(&report[..2], 4, 16, 1000),
            Err(Error::short(2, 3))
        );
    }

    // ---- from_strength_bits: sentinel, bad descriptor, short reports -------

    #[test]
    fn strength_rejects_the_all_ones_sentinel() {
        match from_strength_bits(&[0xFF], 0, 8, 100) {
            Err(Error::NoReading(detail)) => assert!(detail.contains("sentinel"), "detail {detail}"),
            other => panic!("0xFF must not become 100%, got {other:?}"),
        }
    }

    #[test]
    fn strength_rejects_a_zero_logical_maximum() {
        match from_strength_bits(&[50], 0, 8, 0) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("logical maximum"), "detail {detail}")
            }
            other => panic!("logical_max 0 must fail instead of dividing by zero, got {other:?}"),
        }
        assert!(matches!(
            from_strength_bits(&[50], 0, 8, -5),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn strength_rejects_a_zero_width_field() {
        assert!(matches!(
            from_strength_bits(&[0xFF, 0xFF], 0, 0, 100),
            Err(Error::Unexpected { .. })
        ));
        assert!(matches!(
            from_strength_bits(&[0xFF; 8], 0, 33, 100),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn strength_reports_a_short_report() {
        assert_eq!(
            from_strength_bits(&[0u8], 8, 8, 100),
            Err(Error::short(1, 2))
        );
        assert_eq!(
            from_strength_bits(&[0u8; 2], 4, 16, 1000),
            Err(Error::short(2, 3))
        );
    }

    #[test]
    fn strength_reports_an_empty_report() {
        assert_eq!(from_strength_bits(&[], 0, 8, 100), Err(Error::short(0, 1)));
        assert_eq!(from_strength_bits(&[], 0, 1, 1), Err(Error::short(0, 1)));
    }

    #[test]
    fn strength_does_not_overflow_on_an_absurd_offset() {
        assert!(matches!(
            from_strength_bits(&[0u8; 4], usize::MAX - 2, 8, 100),
            Err(Error::Unexpected { .. })
        ));
    }

    // ---- Driver surface ----------------------------------------------------

    #[test]
    fn matches_is_the_chain_fallback() {
        assert!(matches(0x0B05, 0x1ACE, "ROG OMNI RECEIVER", 0xFFC0));
        assert!(matches(0, 0, "", 0));
        assert!(matches(0x045E, 0x0B13, "Xbox Wireless Controller", 0x0001));
    }

    #[test]
    fn start_never_writes_to_the_device() {
        for usage_page in [0x0001u16, 0x0006, 0xFFC0] {
            let mut driver = Driver::new(0x0B05, 0x1ACE, usage_page, "ROG OMNI RECEIVER");
            match driver.start() {
                Step::Fail(Error::NoReading(detail)) => {
                    assert!(!detail.is_empty(), "the transport needs to know why");
                }
                other => panic!("start must not send or invent a reading, got {other:?}"),
            }
        }
        let mut with_layout = Driver::new(0x0B05, 0x1ACE, 0x0006, "ROG OMNI RECEIVER")
            .with_strength_layout(0, 8, 100);
        assert!(matches!(
            with_layout.start(),
            Step::Fail(Error::NoReading(_))
        ));
    }

    #[test]
    fn feed_refuses_without_a_descriptor_layout() {
        let mut driver = Driver::new(0x0B05, 0x1ACE, 0x0006, "ROG OMNI RECEIVER");
        match driver.feed(&[94]) {
            Step::Fail(Error::NoReading(detail)) => {
                assert!(detail.contains("0B05"), "detail {detail}");
                assert!(detail.contains("1ACE"), "detail {detail}");
            }
            other => panic!("feed must not guess a bit offset, got {other:?}"),
        }
    }

    #[test]
    fn feed_parses_with_a_descriptor_layout() {
        let mut driver = Driver::new(0x0B05, 0x1ACE, 0x0006, "ROG OMNI RECEIVER")
            .with_strength_layout(0, 8, 100);
        match driver.feed(&[94]) {
            Step::Done(reading) => {
                assert_eq!(level_of(&reading), 94);
                assert_eq!(reading.charging, None);
            }
            other => panic!("94 of 100 must parse, got {other:?}"),
        }
        // The parse is a pure function of the report, so feeding twice agrees.
        match driver.feed(&[94]) {
            Step::Done(reading) => assert_eq!(level_of(&reading), 94),
            other => panic!("second feed must agree, got {other:?}"),
        }
        // And a broken report still fails rather than reporting a number.
        assert!(matches!(driver.feed(&[]), Step::Fail(Error::ShortReport { .. })));
        assert!(matches!(
            driver.feed(&[0xFF]),
            Step::Fail(Error::NoReading(_))
        ));
    }

    #[test]
    fn driver_keeps_the_public_shape() {
        let driver = Driver::new(0x045E, 0x0B13, 0x0001, "Xbox Wireless Controller");
        assert_eq!(driver.vid, 0x045E);
        assert_eq!(driver.pid, 0x0B13);
        assert_eq!(driver.usage_page, 0x0001);
        assert_eq!(driver.product, "Xbox Wireless Controller");
        assert_eq!(ID, "hid-battery");
        assert_eq!(USAGE_PAGE_GENERIC_DEVICE_CONTROLS, 0x0006);
        assert_eq!(USAGE_BATTERY_STRENGTH, 0x0020);
        assert_eq!(WINDOWS_BATTERY_PID, 2);
    }
}
