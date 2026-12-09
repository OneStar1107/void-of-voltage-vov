use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("en") {
            Lang::En
        } else {
            Lang::Zh
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizedText {
    pub zh: String,
    pub en: String,
}

impl LocalizedText {
    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Zh => &self.zh,
            Lang::En => &self.en,
        }
    }

    pub fn truncate(&mut self, max_chars: usize) {
        self.zh = truncate_chars(&self.zh, max_chars);
        self.en = truncate_chars(&self.en, max_chars);
    }

    pub fn char_len(&self) -> usize {
        self.zh.chars().count().max(self.en.chars().count())
    }
}

pub fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

/// Mirrors app/data/devices.seed.json -> devices[]. Field names are the contract:
/// id, name, brand, type, conn, bt, battery, charging, asleep, pinned, trust,
/// drain, provider, vidpid, seen[, hidden, host].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: LocalizedText,
    pub brand: String,
    #[serde(rename = "type")]
    pub device_type: String,
    pub conn: String,
    pub bt: String,
    #[serde(default)]
    pub battery: Option<i32>,
    #[serde(default)]
    pub charging: bool,
    #[serde(default)]
    pub asleep: bool,
    #[serde(default)]
    pub pinned: bool,
    pub trust: String,
    #[serde(default)]
    pub drain: f64,
    pub provider: String,
    pub vidpid: String,
    #[serde(default)]
    pub seen: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,
    /// Show this device in the taskbar chips. Absent means yes, so state files
    /// written before this preference existed keep showing everything.
    #[serde(default = "default_true", rename = "chipShow")]
    pub chip_show: bool,
    /// Show a tray icon for this device. Absent means yes.
    #[serde(default = "default_true", rename = "trayShow")]
    pub tray_show: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn default_true() -> bool {
    true
}

/// Wizard progress. Field names stay deviceId / step / path / hours / done / updatedAt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wizard {
    pub device_id: Option<String>,
    pub step: u8,
    pub path: Option<String>,
    pub hours: f64,
    pub done: bool,
    pub updated_at: i64,
}

impl Default for Wizard {
    fn default() -> Self {
        Self {
            device_id: None,
            step: 1,
            path: None,
            hours: 6.0,
            done: false,
            updated_at: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    pub t: i64,
    pub kind: String,
    pub zh: String,
    pub en: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PetState {
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub name: String,
}

/// Where the desktop widget sits and whether it is on screen. This is state, not
/// a preference: prefs.default.json owns the form, size and switches, while the
/// position has no sensible default and is written back after every drag.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WidgetState {
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    /// Off by default: a floating window is opted into, not pushed at the user.
    #[serde(default)]
    pub visible: bool,
}

impl Default for WidgetState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            visible: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub t: i64,
    pub muted: bool,
    pub dev: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceState {
    Ok,
    Low,
    Charging,
    Full,
    Asleep,
    Unknown,
}

impl DeviceState {
    /// Order is the PRD 7.1 contract: unknown -> asleep -> charging -> full -> low -> ok.
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceState::Ok => "ok",
            DeviceState::Low => "low",
            DeviceState::Charging => "charging",
            DeviceState::Full => "full",
            DeviceState::Asleep => "asleep",
            DeviceState::Unknown => "unknown",
        }
    }

    pub fn state_key(self) -> &'static str {
        match self {
            DeviceState::Ok => "stOk",
            DeviceState::Low => "stLow",
            DeviceState::Charging => "stCharging",
            DeviceState::Full => "stFull",
            DeviceState::Asleep => "stAsleep",
            DeviceState::Unknown => "stUnknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remaining {
    pub charging: bool,
    pub minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub day: i64,
    pub value: i32,
}
