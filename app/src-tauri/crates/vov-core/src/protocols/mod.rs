//! Protocol parsers for the real readers (HID++, ASUS Omni, XIBERIA T7, standard battery).
//!
//! Nothing in this module touches the OS. A driver is handed the bytes a device
//! answered with and returns the next byte-level step, so every layout stays
//! unit-testable without hardware and without a Tauri build.
//!
//! Read-only contract (PRD hard rule 1): a driver may only emit *query* reports.
//! No driver in this tree may write a setting, DPI, lighting, polling rate or
//! firmware byte, and every parser must reject a response it does not recognise
//! instead of guessing.

pub mod adapter;
pub mod atk_hechi;
pub mod atk_hfd;
pub mod atk_holtek;
pub mod atk_mouseinfo;
pub mod atk_nearlink;
pub mod atk_x1_ultimate;
pub mod atk_n9;
pub mod atk_v2;
pub mod aula_by;
pub mod aula_hfd;
pub mod ajazz;
pub mod apple_ble;
pub mod asus_ble;
pub mod asus_rog;
pub mod asus_rog_audio;
pub mod asus_rog_mouse;
pub mod compx;
pub mod corsair_bragi;
pub mod corsair_headset;
pub mod corsair_legacy_nxp;
pub mod corsair_void_elite;
pub mod crociris_x7;
pub mod dareu_jm;
pub mod eightbitdo;
pub mod evision_kb;
pub mod evo_keyboard;
pub mod flydigi_v1;
pub mod gamesir;
pub mod hecate_audio;
pub mod mchose_audio;
pub mod mchose_a7;
pub mod mchose_glw;
pub mod mchose_glw_ext;
pub mod mchose_qhw;
pub mod misiom;
pub mod pmo_keyboard;
pub mod race;
pub mod rapoo;
pub mod razer;
pub mod razer_audio;
pub mod shanwan;
pub mod skn;
pub mod sony_gamepad;
pub mod sinowealth;
pub mod sony_inzone;
pub mod vgn_kc2;
pub mod vgn_dragonfly3;
pub mod steelseries;
pub mod asus_omni;
pub mod hid_battery;
pub mod hidpp;
pub mod hyperx;
pub mod hyperx_alpha_wireless;
pub mod hyperx_cloud3s;
pub mod lenovo;
pub mod jbl;
pub mod jabra;
pub mod hyperx_flight;
pub mod hyperx_flight2;
pub mod jieli;
pub mod hyperx_haste;
pub mod kzzi_kb;
pub mod rose;
pub mod xiberia;
pub mod yjx_mouse;

/// A battery reading that a protocol actually produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// 0..=100. A parser that cannot prove the value returns an error instead.
    pub battery: u8,
    /// The device's own charge bit, or `None` when the protocol has no such field.
    ///
    /// This is `Option` on purpose. "The device says it is not charging" and
    /// "the device cannot tell us" are different facts, and a `bool` made them
    /// the same value — which is how every XIBERIA and Bluetooth device ended up
    /// recorded as "not charging" instead of "unknown". Only a protocol whose
    /// documented layout carries a charge bit may answer `Some`; every parser
    /// without one answers `None` and the power layer decides what may be said.
    pub charging: Option<bool>,
    /// Short ASCII diagnostic for the log, e.g. "HID++ 2.0 0x1001 level 94".
    pub note: String,
    /// The answer proves the device is on external power but carries no level.
    ///
    /// A charging dock or a USB cable can take a 2.4G headset off its radio:
    /// the receiver still answers, the link flag is clear and the level byte is
    /// zero. That is not "asleep" - the hardware is sitting on power - but it is
    /// also not a percentage, so [battery](Self::battery) must be ignored. The
    /// scan turns this into "online, charge bit true, no new level" instead of
    /// inventing a 0%.
    pub on_power: bool,
}

impl Reading {
    /// `charging` is `Some` only where the layout proves a charge bit exists.
    pub fn new(battery: u8, charging: Option<bool>, note: impl Into<String>) -> Self {
        Self {
            battery: battery.min(100),
            charging,
            on_power: false,
            note: note.into(),
        }
    }

    /// A reading from a protocol that carries a level and nothing about power.
    pub fn without_charge(battery: u8, note: impl Into<String>) -> Self {
        Self::new(battery, None, note)
    }

    /// A docked/cabled answer: the device is on external power, no level exists.
    pub fn on_power(note: impl Into<String>) -> Self {
        Self {
            battery: 0,
            charging: Some(true),
            on_power: true,
            note: note.into(),
        }
    }
}

/// What the transport should do after a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Write this report to the device. Byte 0 is the report id.
    Send(Vec<u8>),
    /// The driver is finished; the reading is complete.
    Done(Reading),
    /// The driver cannot continue.
    Fail(Error),
}

/// A protocol error. Every variant carries enough context for the log and for
/// the wizard's "parse failed, here is why / here is an example" copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The stub was not replaced yet.
    NotImplemented,
    /// The answer was shorter than the layout the driver needs.
    ShortReport { got: usize, need: usize },
    /// The answer is well-formed but not the report this driver asked for.
    Unexpected { detail: String },
    /// The device answered, but nothing in it is a battery level.
    NoReading(String),
    /// A value fell outside the range the layout allows.
    OutOfRange(i64),
}

impl Error {
    pub fn short(got: usize, need: usize) -> Self {
        Error::ShortReport { got, need }
    }

    pub fn unexpected(detail: impl Into<String>) -> Self {
        Error::Unexpected {
            detail: detail.into(),
        }
    }

    pub fn no_reading(detail: impl Into<String>) -> Self {
        Error::NoReading(detail.into())
    }

    /// One line, ASCII, safe to put in the state log.
    pub fn text(&self) -> String {
        match self {
            Error::NotImplemented => "protocol not implemented".to_string(),
            Error::ShortReport { got, need } => format!("report too short: {got} of {need} bytes"),
            Error::Unexpected { detail } => format!("unexpected report: {detail}"),
            Error::NoReading(detail) => format!("no battery level: {detail}"),
            Error::OutOfRange(value) => format!("value {value} out of range"),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.text())
    }
}

impl std::error::Error for Error {}

/// Hex helper shared by the drivers and by the wizard's capture parser, so a
/// pasted report and an on-wire report are decoded by exactly one routine.
pub fn parse_hex(text: &str) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    let mut high: Option<u8> = None;
    let mut seen_0x = false;
    for raw in text.chars() {
        if raw.is_whitespace() || raw == ',' || raw == ';' {
            continue;
        }
        if raw == 'x' || raw == 'X' {
            // "0x" prefix: only valid straight after a '0'.
            if high.is_some() || !seen_0x {
                return Err(Error::unexpected("stray 'x' in hex input"));
            }
            seen_0x = false;
            continue;
        }
        let digit = match raw.to_digit(16) {
            Some(value) => value as u8,
            None => {
                return Err(Error::no_reading(format!(
                    "character '{raw}' is not hex"
                )))
            }
        };
        if raw == '0' && high.is_none() {
            seen_0x = true;
        } else {
            seen_0x = false;
        }
        match high {
            None => high = Some(digit),
            Some(first) => {
                bytes.push((first << 4) | digit);
                high = None;
            }
        }
    }
    if high.is_some() {
        return Err(Error::no_reading("odd number of hex digits"));
    }
    if bytes.is_empty() {
        return Err(Error::no_reading("no hex bytes"));
    }
    Ok(bytes)
}

pub mod xiaomi;
pub mod xiaomi_kbd;
