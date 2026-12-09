use std::collections::BTreeMap;

use serde::Serialize;

use crate::data::{Brand, Pet, Skin, StorageKeys};
use crate::model::{
    Device, DeviceState, HistoryPoint, Lang, LocalizedText, LogEntry, Notification, PetState,
    Remaining, WidgetState, Wizard,
};
use crate::prefs::Prefs;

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
    pub name_text: String,
    pub brand_label: String,
    pub brand_abbr: String,
    pub brand_color: String,
    pub type_label: String,
    pub host_text: String,
    /// Deterministic 7- and 14-day series so RP.history(d, days) stays synchronous.
    pub history7: Vec<HistoryPoint>,
    pub history14: Vec<HistoryPoint>,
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
            name_text,
            brand_label,
            brand_abbr,
            brand_color,
            type_label,
            host_text,
            history7,
            history14,
        }
    }
}

impl Snapshot {
    pub fn lang(&self) -> Lang {
        Lang::parse(&self.lang)
    }
}
