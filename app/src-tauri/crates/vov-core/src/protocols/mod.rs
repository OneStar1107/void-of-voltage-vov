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

pub mod asus_omni;
pub mod hid_battery;
pub mod hidpp;
pub mod xiberia;

/// A battery reading that a protocol actually produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// 0..=100. A parser that cannot prove the value returns an error instead.
    pub battery: u8,
    pub charging: bool,
    /// Short ASCII diagnostic for the log, e.g. "HID++ 2.0 0x1001 level 94".
    pub note: String,
}

impl Reading {
    pub fn new(battery: u8, charging: bool, note: impl Into<String>) -> Self {
        Self {
            battery: battery.min(100),
            charging,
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
