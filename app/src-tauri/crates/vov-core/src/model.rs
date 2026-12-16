use serde::{Deserialize, Serialize};

/// What can honestly be said about a device's power, from the signals in
/// docs/charging-detection.md §3. Six states, no seventh "maybe".
///
/// `Unknown` is the default on purpose: a state file written before this field
/// existed must read back as "we cannot tell", never as "not charging". That is
/// the whole bug this type exists to end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerState {
    /// The device's own charge bit is set and the pack is below full.
    Charging,
    /// On power and at 100 %: it may be float-charging, and no protocol here can
    /// distinguish that from trickle maintenance.
    FullOnPower,
    /// On power, and the device itself says it is not charging.
    PoweredIdle,
    /// Was on power, is not now.
    Unplugged,
    /// The last pass could not reach the device. The last power verdict is
    /// frozen, not discarded.
    Offline,
    /// Online or not, there is no evidence that can put this device in any of
    /// the states above.
    #[default]
    Unknown,
}

impl PowerState {
    pub fn as_str(self) -> &'static str {
        match self {
            PowerState::Charging => "charging",
            PowerState::FullOnPower => "fullOnPower",
            PowerState::PoweredIdle => "poweredIdle",
            PowerState::Unplugged => "unplugged",
            PowerState::Offline => "offline",
            PowerState::Unknown => "unknown",
        }
    }

    /// The i18n key the UI renders. Six keys, matching the six honest sentences
    /// in docs/charging-detection.md §6.2. "已充满" is deliberately absent: full
    /// is observable, "finished charging" is a process we cannot see.
    pub fn power_key(self) -> &'static str {
        match self {
            PowerState::Charging => "pwCharging",
            PowerState::FullOnPower => "pwFullOnPower",
            PowerState::PoweredIdle => "pwPoweredIdle",
            PowerState::Unplugged => "pwUnplugged",
            PowerState::Offline => "pwOffline",
            PowerState::Unknown => "pwUnknown",
        }
    }

    /// True only for the one state that may draw a charging bolt.
    pub fn is_charging(self) -> bool {
        matches!(self, PowerState::Charging)
    }
}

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
    /// Legacy projection of [Device::power] kept for the UI that still reads it:
    /// true only while the power layer says `Charging`.
    #[serde(default)]
    pub charging: bool,
    /// The honest power verdict. Absent in a state file written before this field
    /// existed, and then it reads as [PowerState::Unknown] — never as "not
    /// charging".
    #[serde(default)]
    pub power: PowerState,
    /// A device that is powered only by its USB cable: it has no battery
    /// channel, so there is no percentage to report. Set by discovery from a
    /// power-only protocol (generic wired HID, XInput wired); persists so the
    /// state survives a restart until the same row switches transport.
    #[serde(default, rename = "wiredOnly", skip_serializing_if = "is_false")]
    pub wired_only: bool,
    /// When [Device::battery] was last actually measured, in ms since the Unix
    /// epoch. 0 means "never measured": a state file written before this field
    /// existed, or a row that only ever carried the wizard's estimate.
    ///
    /// The sample ring lives in memory (see [crate::samples]), so this timestamp
    /// is the only thing that survives a restart. Without it a device with no
    /// charge bit (XIBERIA T7) could never prove a charger again after the app
    /// was restarted, and the honest answer would have to stay "unknown".
    #[serde(default)]
    pub battery_at: u64,
    /// When a rise over the previous measured level was last seen, in ms since
    /// the epoch. 0 means never.
    ///
    /// A measured rise is evidence of charging, but the power machine needs two
    /// passes at least 60 s apart before it may say so
    /// ([crate::power::ENTER_SAMPLES]/[crate::power::ENTER_MS]). The very next
    /// pass compares against the level this one just wrote, so without a memory
    /// of the rise the evidence would be gone before the gate could open.
    #[serde(default)]
    pub rise_at: u64,
    #[serde(default)]
    pub asleep: bool,
    /// A recent answer is followed by silence: the link is being re-established.
    /// Ephemeral (cleared when the app restarts), because it describes *now*, not
    /// a fact worth persisting — a stale true would paint a device as waiting for
    /// a link nobody is trying to build.
    #[serde(default, skip_serializing_if = "is_false")]
    pub connecting: bool,
    #[serde(default)]
    pub pinned: bool,
    /// The order ticket of the last pin, not a timestamp: each pin takes the
    /// highest ticket in the table plus one, so two clicks in the same
    /// millisecond still keep "whoever pinned later is above the previous one"
    /// and the order survives a restart. Pinning has no cap any more (the owner
    /// asked for "unlimited" on 0.9.4.0.1.3), so the panel needs an order rather
    /// than a set; unpinning clears the ticket. 0 in an old state file means
    /// "pinned before this field existed"; ties keep table order.
    #[serde(default, rename = "pinSeq", skip_serializing_if = "is_zero")]
    pub pin_seq: u64,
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
    /// Show this device inside the desktop widget. Absent means yes, so a
    /// state file written before the field existed keeps showing everything.
    ///
    /// This is the widget's own allow-list, independent of the taskbar pin:
    /// a device can sit in the band without taking one of the widget's four
    /// slots, and the other way round.
    #[serde(default = "default_true", rename = "widgetShow")]
    pub widget_show: bool,
    /// When the row last became a charge candidate (docked or on a cable), in ms
    /// since the Unix epoch, and when its level was last really measured at that
    /// moment. Together they anchor the projected level that keeps a docked
    /// XIBERIA T7 GT from freezing at the number it had when it went down.
    ///
    /// 0 means "not on power": the anchor only exists while the device charges.
    #[serde(default, rename = "powerSince", skip_serializing_if = "is_zero")]
    pub power_since: u64,
    /// When this charge session started, and the level it started at. Kept apart
    /// from [Device::power_since] because a real reading while on power moves the
    /// anchor forward but does not start a new session; these two are what the
    /// learned curve is measured against when the device comes off power.
    #[serde(default, rename = "chargeStart", skip_serializing_if = "is_zero")]
    pub charge_start: u64,
    #[serde(default, rename = "chargeEntry", skip_serializing_if = "is_zero_i32")]
    pub charge_entry: i32,
    /// Learned multiplier on the reference charging curve (1.0 = the table in
    /// [crate::charge]). 0 in an old state file means "not learned yet".
    #[serde(default, rename = "chargeRate", skip_serializing_if = "is_zero_f64")]
    pub charge_rate: f64,
    /// How many real measurements have shaped [Device::charge_rate]. The UI does
    /// not draw it; it exists so the estimate can say how sure it is and so a
    /// single session cannot be mistaken for a learned curve.
    #[serde(default, rename = "chargeSamples", skip_serializing_if = "is_zero_u32")]
    pub charge_samples: u32,
    /// How many real drops have shaped [Device::drain] (percent per hour).
    #[serde(default, rename = "drainSamples", skip_serializing_if = "is_zero_u32")]
    pub drain_samples: u32,
    /// Standby pace in percent per hour: learned only from windows where the
    /// device was asleep (the 2.4G firmware doze) and then answered again.
    /// Kept apart from [Device::drain] because "how long will it last while I
    /// use it" and "how much does it lose overnight" are different questions.
    #[serde(default, rename = "sleepDrain", skip_serializing_if = "is_zero_f64")]
    pub sleep_drain: f64,
    #[serde(default, rename = "sleepSamples", skip_serializing_if = "is_zero_u32")]
    pub sleep_samples: u32,
    /// When the current sleep started (ms since the epoch). 0 on rows written
    /// before this field existed; the store then falls back to [Device::battery_at].
    #[serde(default, rename = "sleepSince", skip_serializing_if = "is_zero")]
    pub sleep_since: u64,
    /// Duration of the last completed sleep window (from falling asleep to the
    /// first fresh measurement after waking), in milliseconds. Recorded even
    /// when the battery reading did not change, so the UI can show the real
    /// standby duration before a drain rate is learned.
    #[serde(default, rename = "sleepLastMs", skip_serializing_if = "is_zero")]
    pub sleep_last_ms: u64,
    /// Percent lost across that last completed sleep window (0 when unchanged).
    #[serde(default, rename = "sleepLastDrop", skip_serializing_if = "is_zero_i32")]
    pub sleep_last_drop: i32,
    /// When the row last left power, in ms since the epoch. A discharge sample
    /// only counts when the earlier level was measured after this instant, so a
    /// drop that spans a charge session can never be read as runtime.
    #[serde(default, rename = "powerOffAt", skip_serializing_if = "is_zero")]
    pub power_off_at: u64,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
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
    /// The device answered recently and has now stopped answering: the link is
    /// being re-established. It is a *waiting* state, not a reading, so the UI
    /// must not keep painting the last percentage as if it were current.
    Connecting,
    /// USB-powered only: online, no battery to measure. The UI draws ∞ on the
    /// chip instead of inventing 100% / —.
    Wired,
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
            DeviceState::Connecting => "connecting",
            DeviceState::Wired => "wired",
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
            DeviceState::Connecting => "stConnecting",
            DeviceState::Wired => "stWired",
            DeviceState::Unknown => "stUnknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remaining {
    pub charging: bool,
    pub minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub day: i64,
    pub value: i32,
    /// The lowest level measured inside this bucket. Equal to [Self::value]
    /// when the source only knows one number per bucket (the in-memory ring).
    #[serde(default)]
    pub min: i32,
    /// The highest level measured inside this bucket. The sparkline draws the
    /// min..max band behind the line, which is what makes a day of real
    /// charging look like a peak instead of one flat reading.
    #[serde(default)]
    pub max: i32,
    /// How many real readings this bucket holds. 0 means an old state file or
    /// the ring fallback, where the count is not known; the UI decides whether
    /// to print it. A day with one reading is not the same evidence as a day
    /// with forty, and the chart says so.
    #[serde(default)]
    pub samples: u32,
}

/// One five-minute bucket in the short, high-resolution history. The bucket
/// start is absolute UTC milliseconds, so it stays stable across restarts and
/// across changes to the machine's UTC offset. [History48Point::last] is the
/// newest real level in the bucket and [History48Point::at] is when that
/// measurement happened; [History48Point::samples] counts real measurements,
/// never cache hits or replayed samples.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct History48Point {
    pub t: u64,
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub min: i32,
    #[serde(default)]
    pub max: i32,
    #[serde(default)]
    pub last: i32,
    #[serde(default)]
    pub samples: u32,
    #[serde(default)]
    pub power: PowerState,
}
