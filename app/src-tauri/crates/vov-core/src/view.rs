use std::collections::BTreeMap;

use serde::Serialize;

use crate::data::{Brand, Pet, Skin, StorageKeys};
use crate::model::{
    Device, DeviceState, HistoryPoint, Lang, LocalizedText, LogEntry, Notification, PetState,
    PowerState, Remaining, WidgetState, Wizard,
};
use crate::prefs::Prefs;
use crate::standard::StandardView;

/// A device plus every derived value the UI is allowed to render. The UI never
/// recomputes state, percent text, remaining time, labels or host text.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    #[serde(flatten)]
    pub device: Device,
    pub state: String,
    pub state_key: String,
    pub state_label: String,
    pub pct: String,
    pub remaining: Option<Remaining>,
    pub remain_text: String,
    /// True when `pct` (and the flattened `battery`) is the projected level of
    /// a charging device that stopped reporting, not a measurement. The UI must
    /// mark it ("≈", "约", 估算) instead of presenting it as a reading.
    pub est: bool,
    /// Minutes to full that go with the projection; None when `pct` is measured.
    pub est_minutes: Option<i64>,
    pub name_text: String,
    pub brand_label: String,
    pub brand_abbr: String,
    pub brand_color: String,
    pub type_label: String,
    pub host_text: String,
    /// The power verdict and its sentence, for the UI batch that will render it.
    ///
    /// `state`/`stateKey` above keep their old meaning on purpose: the shipped
    /// panels read them and they are switched in a later batch, together with
    /// the copy that explains what the sentence is based on.
    pub power: String,
    pub power_key: String,
    pub power_label: String,
    /// The standard-taxonomy translation: the primary code, its label, and the
    /// full breakdown (connection + power + runtime). The UI never rebuilds it.
    pub standard: StandardView,
    /// Measured 7- and 14-point series so RP.history(d, days) stays synchronous.
    /// Empty until the device has really been read twice; the UI shows its
    /// "not enough data" state instead of a curve nobody measured.
    pub history7: Vec<HistoryPoint>,
    pub history14: Vec<HistoryPoint>,
    /// Total time this device was asleep today (local calendar day), including
    /// a sleep that is still in progress. The stats card reads this directly.
    pub today_standby_ms: u64,
    /// How many daily records this device has. The stats page draws its curve
    /// only from the second day on, so this is the number its empty state needs
    /// to show how far along the collection is instead of a bare "not yet".
    pub history_days: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub short: String,
    pub brand_line: String,
    pub version: String,
    pub read_only: bool,
    pub telemetry: bool,
    pub max_taskbar: usize,
    pub storage_keys: StorageKeys,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub lang: String,
    pub i18n: BTreeMap<String, String>,
    pub devices: Vec<DeviceView>,
    pub prefs: Prefs,
    pub wizard: Wizard,
    pub log: Vec<LogEntry>,
    pub notifs: Vec<Notification>,
    pub pet: PetState,
    pub widget: WidgetState,
    pub pets: Vec<Pet>,
    pub skins: Vec<Skin>,
    pub brands: BTreeMap<String, Brand>,
    pub device_types: BTreeMap<String, LocalizedText>,
    pub app: AppInfo,
    pub last_read: i64,
    pub last_read_ms: i64,
    pub recovered: Option<String>,
    pub revisions: u64,
    pub in_dnd: bool,
    pub diag_text: String,
}

impl DeviceView {
    pub fn new(
        device: &Device,
        state: DeviceState,
        state_label: String,
        pct: String,
        remaining: Option<Remaining>,
        remain_text: String,
        name_text: String,
        brand_label: String,
        brand_abbr: String,
        brand_color: String,
        type_label: String,
        host_text: String,
        history7: Vec<HistoryPoint>,
        history14: Vec<HistoryPoint>,
    ) -> Self {
        Self {
            device: device.clone(),
            state: state.as_str().to_string(),
            state_key: state.state_key().to_string(),
            state_label,
            pct,
            remaining,
            remain_text,
            est: false,
            est_minutes: None,
            name_text,
            brand_label,
            brand_abbr,
            brand_color,
            type_label,
            host_text,
            // Derived from the row so a caller that forgets [Self::with_power]
            // still renders an honest key; only the localized sentence needs the
            // store, which owns i18n.
            power: device.power.as_str().to_string(),
            power_key: device.power.power_key().to_string(),
            power_label: String::new(),
            standard: StandardView::default(),
            history7,
            history14,
            history_days: 0,
            today_standby_ms: 0,
        }
    }

    /// Attach the resolved power sentence, which is the one part of the verdict
    /// the domain layer can build but the constructor cannot.
    pub fn with_power(mut self, power: PowerState, key: &str, label: String) -> Self {
        self.power = power.as_str().to_string();
        self.power_key = key.to_string();
        self.power_label = label;
        self
    }
}

impl Snapshot {
    pub fn lang(&self) -> Lang {
        Lang::parse(&self.lang)
    }
}
