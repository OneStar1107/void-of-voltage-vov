use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::data::{
    validate_devices, DataBundle, StorageKeys, KEY_DEVICES, KEY_LOG, KEY_PET, KEY_PREFS, KEY_WIZARD,
};
use crate::error::VovError;
use crate::model::{
    Device, DeviceState, HistoryPoint, Lang, LocalizedText, LogEntry, Notification, PetState,
    Remaining, WidgetState, Wizard,
};
use crate::prefs::Prefs;
use crate::rules::{
    self, fmt_pct, format_hhmm, in_dnd, minutes_of_day, now_millis, remain_text, remaining,
    state_of, LOG_CAP, MAX_TASKBAR_SLOTS, NOTIFICATION_CAP, UNKNOWN_PERCENT,
};
use crate::view::{AppInfo, DeviceView, Snapshot};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct StateFile {
    #[serde(rename = "schemaVersion", default)]
    pub schema_version: u32,
    #[serde(
        rename = "rp.prefs.v3",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub prefs: Option<Value>,
    #[serde(
        rename = "rp.devices.v3",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub devices: Option<Value>,
    #[serde(
        rename = "rp.wizard.v3",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub wizard: Option<Value>,
    #[serde(rename = "rp.log.v3", default, skip_serializing_if = "Option::is_none")]
    pub log: Option<Value>,
    #[serde(rename = "rp.pet.v1", default, skip_serializing_if = "Option::is_none")]
    pub pet: Option<Value>,
    #[serde(
        rename = "rp.widget.v1",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub widget: Option<Value>,
}

pub struct StateStore {
    data: DataBundle,
    state_path: PathBuf,
    prefs: Prefs,
    devices: Vec<Device>,
    wizard: Wizard,
    log: Vec<LogEntry>,
    pet: PetState,
    widget: WidgetState,
    notifs: Vec<Notification>,
    last_read: i64,
    last_read_ms: i64,
    recovered: Option<String>,
    revisions: u64,
    utc_offset_minutes: i32,
}

impl StateStore {
    pub fn open_default() -> Result<Self, VovError> {
        Self::open_with_data(default_state_path()?, DataBundle::embedded()?)
    }

    pub fn open_with_data(state_path: PathBuf, data: DataBundle) -> Result<Self, VovError> {
        let mut store = Self {
            prefs: data.prefs_defaults.clone(),
            // A fresh install starts with no device rows. The seed list is kept
            // only as the id source for the one-time purge; every visible row
            // must come from a real scan (or the wizard).
            devices: Vec::new(),
            wizard: Wizard::default(),
            log: Vec::new(),
            pet: PetState::default(),
            widget: WidgetState::default(),
            notifs: Vec::new(),
            last_read: 0,
            last_read_ms: 0,
            recovered: None,
            revisions: 0,
            utc_offset_minutes: 0,
            state_path,
            data,
        };
        store.reload()?;
        if !store.state_path.exists() {
            store.save()?;
        }
        Ok(store)
    }

    pub fn state_path(&self) -> &Path {
        &self.state_path
    }

    pub fn data(&self) -> &DataBundle {
        &self.data
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn wizard(&self) -> &Wizard {
        &self.wizard
    }

    pub fn log(&self) -> &[LogEntry] {
        &self.log
    }

    pub fn notifs(&self) -> &[Notification] {
        &self.notifs
    }

    pub fn pet(&self) -> &PetState {
        &self.pet
    }

    pub fn widget(&self) -> &WidgetState {
        &self.widget
    }

    pub fn recovered(&self) -> Option<&str> {
        self.recovered.as_deref()
    }

    pub fn revisions(&self) -> u64 {
        self.revisions
    }

    /// The shell calls this at startup with the OS UTC offset. Tests default to 0.
    pub fn set_utc_offset_minutes(&mut self, offset: i32) {
        self.utc_offset_minutes = offset;
    }

    pub fn utc_offset_minutes(&self) -> i32 {
        self.utc_offset_minutes
    }

    fn local_minutes(&self) -> u32 {
        minutes_of_day(now_millis(), self.utc_offset_minutes)
    }

    /// Reads state.json. A corrupt, schema-invalid or non-UTF-8 file is renamed to
    /// state.corrupt-<ms>.json and the store starts from defaults; IO errors other
    /// than NotFound are returned instead of being hidden.
    ///
    /// Non-UTF-8 matters on Windows: a tool that rewrites the file with the wrong
    /// code page (PowerShell's Set-Content without -Encoding writes ANSI) turns
    /// every non-ASCII name into invalid bytes. Failing to start for that would
    /// leave the user with no way back except deleting a file they cannot read,
    /// so it is quarantined exactly like broken JSON.
    fn reload(&mut self) -> Result<(), VovError> {
        let raw = match fs::read(&self.state_path) {
            Ok(bytes) => Some(bytes),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => None,
            Err(source) => {
                return Err(VovError::StateIo {
                    path: self.state_path.clone(),
                    source,
                })
            }
        };
        let mut recovered = None;
        let raw = match raw {
            Some(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Some(text),
                Err(error) => {
                    let offset = error.utf8_error().valid_up_to();
                    self.backup_corrupt()?;
                    self.reset_in_memory();
                    recovered = Some(format!("state file was not valid UTF-8 (byte {offset})"));
                    None
                }
            },
            None => None,
        };
        if let Some(text) = raw {
            let parsed =
                serde_json::from_str::<StateFile>(&text).map_err(|source| VovError::StateParse {
                    path: self.state_path.clone(),
                    source,
                });
            match parsed.and_then(|state| self.apply_state(state)) {
                Ok(()) => {}
                Err(error) => {
                    self.backup_corrupt()?;
                    self.reset_in_memory();
                    recovered = Some(error.to_string());
                }
            }
        }
        self.recovered = recovered;
        Ok(())
    }

    fn backup_corrupt(&mut self) -> Result<(), VovError> {
        if !self.state_path.exists() {
            return Ok(());
        }
        let backup = self
            .state_path
            .with_file_name(format!("state.corrupt-{}.json", now_millis()));
        fs::rename(&self.state_path, &backup).map_err(|source| VovError::StateIo {
            path: self.state_path.clone(),
            source,
        })?;
        Ok(())
    }

    fn reset_in_memory(&mut self) {
        self.prefs = self.data.prefs_defaults.clone();
        // A reset starts from "no device read yet", not from the prototype's
        // seed list: VOV shows real hardware, and the seed rows were samples.
        self.devices = Vec::new();
        self.wizard = Wizard::default();
        self.log.clear();
        self.pet = PetState::default();
        self.widget = WidgetState::default();
        self.notifs.clear();
        self.last_read = 0;
        self.last_read_ms = 0;
    }

    fn apply_state(&mut self, state: StateFile) -> Result<(), VovError> {
        let prefs = Prefs::load(
            state.prefs.as_ref(),
            &self.data.prefs_defaults,
            &self.data.prefs_options,
        );

        // When state.json already owns a device list it is authoritative. Re-adding
        // missing seed devices here would resurrect a device the user forgot.
        let devices = match &state.devices {
            Some(value) => {
                serde_json::from_value::<Vec<Device>>(value.clone()).map_err(|error| {
                    VovError::StateInvalid {
                        path: self.state_path.clone(),
                        reason: format!("devices: {error}"),
                    }
                })?
            }
            // A state file without a device list is a fresh install: it starts
            // from "nothing read yet", not from the prototype's sample table.
            None => Vec::new(),
        };
        // An empty array is kept empty on purpose. Every row VOV shows is a row
        // it actually read; re-adding the seed list here would resurrect the
        // eleven sample devices the moment the table was purged.
        validate_devices(&devices, &self.data.brands, &self.data.types).map_err(|error| {
            VovError::StateInvalid {
                path: self.state_path.clone(),
                reason: error.to_string(),
            }
        })?;

        let wizard = match &state.wizard {
            Some(value) => {
                let base = serde_json::to_value(Wizard::default())
                    .map_err(|error| VovError::Serialize(error.to_string()))?;
                let merged = merge_typed(&base, value).ok_or_else(|| VovError::StateInvalid {
                    path: self.state_path.clone(),
                    reason: "wizard is not an object".into(),
                })?;
                let parsed: Wizard =
                    serde_json::from_value(merged).map_err(|error| VovError::StateInvalid {
                        path: self.state_path.clone(),
                        reason: format!("wizard: {error}"),
                    })?;
                sanitize_wizard(parsed)
            }
            None => Wizard::default(),
        };

        let mut log = match &state.log {
            Some(value) => {
                serde_json::from_value::<Vec<LogEntry>>(value.clone()).map_err(|error| {
                    VovError::StateInvalid {
                        path: self.state_path.clone(),
                        reason: format!("log: {error}"),
                    }
                })?
            }
            None => Vec::new(),
        };
        log.truncate(LOG_CAP);

        let pet = match &state.pet {
            Some(value) => {
                let base = serde_json::to_value(PetState::default())
                    .map_err(|error| VovError::Serialize(error.to_string()))?;
                let merged = merge_typed(&base, value).ok_or_else(|| VovError::StateInvalid {
                    path: self.state_path.clone(),
                    reason: "pet is not an object".into(),
                })?;
                serde_json::from_value(merged).map_err(|error| VovError::StateInvalid {
                    path: self.state_path.clone(),
                    reason: format!("pet: {error}"),
                })?
            }
            None => PetState::default(),
        };

        let widget = match &state.widget {
            Some(value) => {
                let base = serde_json::to_value(WidgetState::default())
                    .map_err(|error| VovError::Serialize(error.to_string()))?;
                let merged = merge_typed(&base, value).ok_or_else(|| VovError::StateInvalid {
                    path: self.state_path.clone(),
                    reason: "widget is not an object".into(),
                })?;
                serde_json::from_value(merged).map_err(|error| VovError::StateInvalid {
                    path: self.state_path.clone(),
                    reason: format!("widget: {error}"),
                })?
            }
            None => WidgetState::default(),
        };

        self.prefs = prefs;
        self.devices = devices;
        self.wizard = wizard;
        self.log = log;
        self.pet = pet;
        self.widget = widget;
        Ok(())
    }

    fn state_file(&self) -> Result<StateFile, VovError> {
        Ok(StateFile {
            schema_version: 1,
            prefs: Some(
                serde_json::to_value(&self.prefs)
                    .map_err(|error| VovError::Serialize(error.to_string()))?,
            ),
            devices: Some(
                serde_json::to_value(&self.devices)
                    .map_err(|error| VovError::Serialize(error.to_string()))?,
            ),
            wizard: Some(
                serde_json::to_value(&self.wizard)
                    .map_err(|error| VovError::Serialize(error.to_string()))?,
            ),
            log: Some(
                serde_json::to_value(&self.log)
                    .map_err(|error| VovError::Serialize(error.to_string()))?,
            ),
            pet: Some(
                serde_json::to_value(&self.pet)
                    .map_err(|error| VovError::Serialize(error.to_string()))?,
            ),
            widget: Some(
                serde_json::to_value(&self.widget)
                    .map_err(|error| VovError::Serialize(error.to_string()))?,
            ),
        })
    }

    /// Write through a temp file and keep a .bak of the previous state, so a
    /// crash cannot leave a half-written state.json behind.
    pub fn save(&mut self) -> Result<(), VovError> {
        let state = self.state_file()?;
        let json = serde_json::to_string_pretty(&state)
            .map_err(|error| VovError::Serialize(error.to_string()))?;
        if let Some(parent) = self.state_path.parent() {
            fs::create_dir_all(parent).map_err(|source| VovError::StateIo {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let temp = self.state_path.with_extension("json.tmp");
        {
            let mut file = File::create(&temp).map_err(|source| VovError::StateIo {
                path: temp.clone(),
                source,
            })?;
            file.write_all(json.as_bytes())
                .map_err(|source| VovError::StateIo {
                    path: temp.clone(),
                    source,
                })?;
            file.sync_all().map_err(|source| VovError::StateIo {
                path: temp.clone(),
                source,
            })?;
        }
        let backup = self.state_path.with_extension("json.bak");
        let had_previous = self.state_path.exists();
        if had_previous {
            let _ = fs::remove_file(&backup);
            fs::rename(&self.state_path, &backup).map_err(|source| VovError::StateIo {
                path: self.state_path.clone(),
                source,
            })?;
        }
        match fs::rename(&temp, &self.state_path) {
            Ok(()) => {
                if had_previous {
                    let _ = fs::remove_file(&backup);
                }
                self.revisions += 1;
                Ok(())
            }
            Err(source) => {
                if had_previous && backup.exists() {
                    let _ = fs::rename(&backup, &self.state_path);
                }
                Err(VovError::StateIo {
                    path: self.state_path.clone(),
                    source,
                })
            }
        }
    }

    fn changed(&mut self) -> Result<(), VovError> {
        self.save()
    }

    // ---------- queries ----------

    pub fn by_id(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|device| device.id == id)
    }

    pub fn state_of(&self, id: &str) -> Option<DeviceState> {
        self.by_id(id)
            .map(|device| state_of(device, self.prefs.threshold()))
    }

    pub fn fmt_pct(&self, id: &str) -> String {
        self.by_id(id)
            .map(fmt_pct)
            .unwrap_or_else(|| UNKNOWN_PERCENT.to_string())
    }

    pub fn remaining(&self, id: &str) -> Option<Remaining> {
        self.by_id(id).and_then(remaining)
    }

    pub fn pinned(&self) -> Vec<&Device> {
        self.devices
            .iter()
            .filter(|device| device.pinned && !device.hidden)
            .collect()
    }

    pub fn loose(&self) -> Vec<&Device> {
        self.devices
            .iter()
            .filter(|device| !device.pinned && !device.hidden)
            .collect()
    }

    pub fn visible(&self) -> Vec<&Device> {
        self.devices
            .iter()
            .filter(|device| !device.hidden)
            .collect()
    }

    pub fn history(&self, id: &str, days: usize) -> Result<Vec<HistoryPoint>, VovError> {
        let device = self
            .by_id(id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        Ok(rules::history(device, days))
    }

    pub fn t(&self, lang: Lang, key: &str, vars: &[(&str, &str)]) -> Result<String, VovError> {
        self.data.i18n.t(lang, key, vars)
    }

    pub fn history_pinned_count(&self) -> usize {
        self.pinned().len()
    }

    // ---------- mutations ----------

    pub fn set_pref(&mut self, key: &str, value: &Value) -> Result<(), VovError> {
        self.prefs.set(
            key,
            value,
            &self.data.prefs_options,
            &self.data.prefs_defaults,
        )?;
        self.changed()
    }

    pub fn reset_prefs(&mut self) -> Result<(), VovError> {
        self.prefs = self.data.prefs_defaults.clone();
        self.changed()
    }

    pub fn set_lang(&mut self, lang: &str) -> Result<(), VovError> {
        if !matches!(lang, "zh" | "en") {
            return Err(VovError::InvalidPref {
                key: "lang".into(),
                reason: "lang must be zh or en".into(),
            });
        }
        self.prefs.lang = lang.to_string();
        self.changed()
    }

    pub fn pin(&mut self, id: &str, on: bool) -> Result<(), VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        self.devices[index].pinned = on;
        if on {
            while self.pinned().len() > MAX_TASKBAR_SLOTS {
                let victim = self
                    .devices
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(position, device)| {
                        *position != index && device.pinned && !device.hidden
                    })
                    .map(|(position, _)| position);
                match victim {
                    Some(position) => self.devices[position].pinned = false,
                    None => break,
                }
            }
        }
        let name = self.devices[index].name.clone();
        self.push_named_log("pin", "devPinned", &name, on)?;
        self.changed()
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), VovError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(VovError::InvalidName);
        }
        let mut localized = LocalizedText {
            zh: trimmed.to_string(),
            en: trimmed.to_string(),
        };
        localized.truncate(32);
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        self.devices[index].name = localized;
        let renamed = self.devices[index].name.clone();
        self.push_named_log("rename", "devRename", &renamed, true)?;
        self.changed()
    }

    pub fn hide(&mut self, id: &str, on: bool) -> Result<(), VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        self.devices[index].hidden = on;
        if on {
            self.devices[index].pinned = false;
        }
        let name = self.devices[index].name.clone();
        self.push_named_log("hide", "devHide", &name, !on)?;
        self.changed()
    }

    /// Which surface a single device appears on. "chip" is the taskbar band,
    /// "tray" the per-device tray icon; both default to on.
    pub fn set_surface(&mut self, id: &str, surface: &str, on: bool) -> Result<(), VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        match surface {
            "chip" => self.devices[index].chip_show = on,
            "tray" => self.devices[index].tray_show = on,
            other => {
                return Err(VovError::InvalidData(format!(
                    "surface must be chip | tray, got {other}"
                )))
            }
        }
        self.changed()
    }

    /// Remember where the desktop widget was left. Physical virtual-desktop
    /// pixels; the shell clamps them into the work area before applying them.
    pub fn set_widget_position(&mut self, x: i32, y: i32) -> Result<(), VovError> {
        if self.widget.x == Some(x) && self.widget.y == Some(y) {
            return Ok(());
        }
        self.widget.x = Some(x);
        self.widget.y = Some(y);
        self.changed()
    }

    /// Remember a custom pet image. The path lives under %APPDATA%\VOV\pet and
    /// is rendered through the asset protocol, never inline as a data URL.
    pub fn set_pet_image(&mut self, path: &str, name: &str) -> Result<(), VovError> {
        self.pet.image = path.to_string();
        self.pet.name = name.to_string();
        self.changed()
    }

    pub fn clear_pet_image(&mut self) -> Result<(), VovError> {
        if self.pet.image.is_empty() && self.pet.name.is_empty() {
            return Ok(());
        }
        self.pet.image.clear();
        self.pet.name.clear();
        self.changed()
    }

    /// Forget the remembered position: the next place() falls back to the
    /// default corner and a restart keeps doing so.
    pub fn clear_widget_position(&mut self) -> Result<(), VovError> {
        if self.widget.x.is_none() && self.widget.y.is_none() {
            return Ok(());
        }
        self.widget.x = None;
        self.widget.y = None;
        self.changed()
    }

    /// Turn the desktop widget on or off. Off keeps the last position so the
    /// next show lands where the user left it.
    pub fn set_widget_visible(&mut self, on: bool) -> Result<(), VovError> {
        if self.widget.visible == on {
            return Ok(());
        }
        self.widget.visible = on;
        self.changed()
    }

    pub fn forget(&mut self, id: &str) -> Result<(), VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let name = self.devices[index].name.clone();
        self.devices.remove(index);
        self.push_named_log("forget", "devForget", &name, true)?;
        self.changed()
    }

    pub fn set_battery(&mut self, id: &str, battery: Option<i32>) -> Result<Option<i32>, VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let clamped = battery.map(|value| value.clamp(0, 100));
        self.devices[index].battery = clamped;
        self.devices[index].seen = 0;
        self.changed()?;
        Ok(clamped)
    }

    /// Preview/adaptation writes: battery, charging, asleep, seen, trust, provider.
    /// Never accepts arbitrary JSON and never writes to a device.
    pub fn set_device(&mut self, id: &str, patch: &Value) -> Result<(), VovError> {
        let object = patch
            .as_object()
            .ok_or_else(|| VovError::InvalidData("device patch must be an object".into()))?;
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let mut next = self.devices[index].clone();
        for (key, value) in object {
            match key.as_str() {
                "battery" => {
                    next.battery = match value {
                        Value::Null => None,
                        Value::Number(_) => {
                            let raw = value.as_i64().ok_or_else(|| {
                                VovError::InvalidData("battery must be an integer".into())
                            })?;
                            if !(0..=100).contains(&raw) {
                                return Err(VovError::InvalidData(
                                    "battery must be between 0 and 100".into(),
                                ));
                            }
                            Some(raw as i32)
                        }
                        _ => {
                            return Err(VovError::InvalidData(
                                "battery must be an integer or null".into(),
                            ))
                        }
                    };
                }
                "charging" => {
                    next.charging = value.as_bool().ok_or_else(|| {
                        VovError::InvalidData("charging must be a boolean".into())
                    })?;
                }
                "asleep" => {
                    next.asleep = value
                        .as_bool()
                        .ok_or_else(|| VovError::InvalidData("asleep must be a boolean".into()))?;
                }
                "seen" => {
                    let seen = value
                        .as_i64()
                        .ok_or_else(|| VovError::InvalidData("seen must be a number".into()))?;
                    if seen < 0 {
                        return Err(VovError::InvalidData("seen must be >= 0".into()));
                    }
                    next.seen = seen;
                }
                "trust" => {
                    let trust = value
                        .as_str()
                        .ok_or_else(|| VovError::InvalidData("trust must be a string".into()))?;
                    if !matches!(trust, "verified" | "documented" | "estimated" | "unknown") {
                        return Err(VovError::InvalidData(
                            "trust must be verified | documented | estimated | unknown".into(),
                        ));
                    }
                    next.trust = trust.to_string();
                }
                "provider" => {
                    let provider = value
                        .as_str()
                        .ok_or_else(|| VovError::InvalidData("provider must be a string".into()))?;
                    if provider.trim().is_empty() {
                        return Err(VovError::InvalidData("provider must not be empty".into()));
                    }
                    next.provider = provider.to_string();
                }
                other => {
                    return Err(VovError::InvalidData(format!(
                        "device field '{other}' cannot be set from the UI"
                    )))
                }
            }
        }
        if object.contains_key("battery") {
            next.seen = 0;
        }
        validate_devices(
            std::slice::from_ref(&next),
            &self.data.brands,
            &self.data.types,
        )
        .map_err(|error| VovError::InvalidData(error.to_string()))?;
        self.devices[index] = next;
        self.changed()
    }

    pub fn wizard_set(&mut self, patch: &Value) -> Result<(), VovError> {
        let object = patch
            .as_object()
            .ok_or_else(|| VovError::InvalidWizard("patch must be a JSON object".into()))?;
        let mut next = self.wizard.clone();
        for (key, value) in object {
            match key.as_str() {
                "deviceId" => {
                    next.device_id = match value {
                        Value::Null => None,
                        Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
                        _ => {
                            return Err(VovError::InvalidWizard(
                                "deviceId must be a non-empty string or null".into(),
                            ))
                        }
                    };
                }
                "step" => {
                    let step = value
                        .as_u64()
                        .ok_or_else(|| VovError::InvalidWizard("step must be a number".into()))?;
                    if !(1..=3).contains(&step) {
                        return Err(VovError::InvalidWizard("step must be 1-3".into()));
                    }
                    next.step = step as u8;
                }
                "path" => {
                    next.path = match value {
                        Value::Null => None,
                        Value::String(text) if is_wizard_path(text) => Some(text.clone()),
                        _ => {
                            return Err(VovError::InvalidWizard(
                                "path must be estimate | capture | ai | null".into(),
                            ))
                        }
                    };
                }
                "hours" => {
                    let hours = value
                        .as_f64()
                        .ok_or_else(|| VovError::InvalidWizard("hours must be a number".into()))?;
                    if !hours.is_finite() || !(0.0..=168.0).contains(&hours) {
                        return Err(VovError::InvalidWizard(
                            "hours must be a finite number between 0 and 168".into(),
                        ));
                    }
                    next.hours = hours;
                }
                "done" => {
                    next.done = value
                        .as_bool()
                        .ok_or_else(|| VovError::InvalidWizard("done must be a boolean".into()))?;
                }
                other => {
                    return Err(VovError::InvalidWizard(format!(
                        "unknown wizard field '{other}'"
                    )))
                }
            }
        }
        next.updated_at = now_millis();
        self.wizard = next;
        self.changed()
    }

    pub fn wizard_reset(&mut self) -> Result<(), VovError> {
        self.wizard = Wizard::default();
        self.changed()
    }

    pub fn wizard_next(&mut self) -> Result<(), VovError> {
        self.wizard.step = (self.wizard.step.saturating_add(1)).min(3);
        self.wizard.updated_at = now_millis();
        self.changed()
    }

    pub fn wizard_back(&mut self) -> Result<(), VovError> {
        self.wizard.step = self.wizard.step.saturating_sub(1).max(1);
        self.wizard.updated_at = now_millis();
        self.changed()
    }

    pub fn add_log(&mut self, kind: &str, zh: &str, en: &str) -> Result<(), VovError> {
        self.push_log(kind, zh, en);
        self.changed()
    }

    pub fn notify(
        &mut self,
        kind: &str,
        device_id: Option<&str>,
    ) -> Result<Notification, VovError> {
        if !matches!(kind, "low" | "full" | "test") {
            return Err(VovError::InvalidNotification(kind.to_string()));
        }
        let device = match device_id {
            Some(id) => Some(
                self.by_id(id)
                    .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?,
            ),
            None => None,
        };
        let lang = self.prefs.lang();
        let name = device.map(|item| item.name.clone());
        let name_zh = name.as_ref().map(|item| item.zh.as_str()).unwrap_or("");
        let name_en = name.as_ref().map(|item| item.en.as_str()).unwrap_or("");
        let battery = device
            .and_then(|item| item.battery)
            .map(|value| value.to_string())
            .unwrap_or_default();

        let (zh_key, en_key, body_key) = match kind {
            "low" => ("notifLow", "notifLow", "notifLowBody"),
            "full" => ("notifFull", "notifFull", "notifFullBody"),
            _ => ("notifTest", "notifTest", "notifTestBody"),
        };
        let title_zh = self.data.i18n.t(
            Lang::Zh,
            zh_key,
            &[("name", name_zh), ("n", battery.as_str())],
        )?;
        let title_en = self.data.i18n.t(
            Lang::En,
            en_key,
            &[("name", name_en), ("n", battery.as_str())],
        )?;
        let body_zh = self.data.i18n.t(Lang::Zh, body_key, &[])?;
        let body_en = self.data.i18n.t(Lang::En, body_key, &[])?;
        let muted = in_dnd(&self.prefs, self.local_minutes());
        let notification = Notification {
            id: format!("n{}{}", now_millis(), self.notifs.len()),
            kind: kind.to_string(),
            title: if lang == Lang::En {
                title_en.clone()
            } else {
                title_zh.clone()
            },
            body: if lang == Lang::En {
                body_en.clone()
            } else {
                body_zh.clone()
            },
            t: now_millis(),
            muted,
            dev: device_id.map(|id| id.to_string()),
        };
        self.notifs.insert(0, notification.clone());
        self.notifs.truncate(NOTIFICATION_CAP);
        self.push_log("notify", &title_zh, &title_en);
        self.changed()?;
        Ok(notification)
    }

/// Fold one protocol reading into a device row. Returns whether anything
    /// moved, so the caller can log a real change instead of a no-op.
    pub fn apply_reading(
        &mut self,
        id: &str,
        battery: Option<i32>,
        charging: bool,
        asleep: bool,
        trust: &str,
        provider: &str,
    ) -> Result<bool, VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let clamped = battery.map(|value| value.clamp(0, 100));
        let next_trust = if matches!(trust, "verified" | "documented" | "estimated" | "unknown") {
            trust.to_string()
        } else {
            return Err(VovError::InvalidData(format!("unknown trust '{trust}'")));
        };
        let current = &self.devices[index];
        if current.battery == clamped
            && current.charging == charging
            && current.asleep == asleep
            && current.trust == next_trust
            && current.provider == provider
        {
            return Ok(false);
        }
        let device = &mut self.devices[index];
        device.battery = clamped;
        device.charging = charging;
        device.asleep = asleep;
        device.trust = next_trust;
        if !provider.trim().is_empty() {
            device.provider = provider.to_string();
        }
        device.seen = 0;
        self.changed()?;
        Ok(true)
    }

    /// Update only whether a device is currently reachable, keeping the last
    /// level it reported.
    ///
    /// This is the 0xFF02/FF AA case: the pairing table proves the keyboard is
    /// paired to the receiver, the battery channel answers "no answer" because
    /// the keyboard is asleep or switched off. Overwriting the level with null
    /// would erase the last real reading the panel is allowed to grey out.
    pub fn mark_presence(&mut self, id: &str, asleep: bool) -> Result<bool, VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        if self.devices[index].asleep == asleep {
            return Ok(false);
        }
        self.devices[index].asleep = asleep;
        self.changed()?;
        Ok(true)
    }

    /// Remove every row that came from devices.seed.json.
    ///
    /// The seed list was the M1 sample table. Once real hardware is discovered
    /// those ids are exactly the rows that must go, so the migration is a delete
    /// by id instead of editing the data file or the user's state by hand.
    /// Returns whether anything was removed.
    pub fn purge_seed_devices(&mut self) -> Result<bool, VovError> {
        let seed_ids: std::collections::BTreeSet<&str> = self
            .data
            .seed
            .devices
            .iter()
            .map(|device| device.id.as_str())
            .collect();
        let before = self.devices.len();
        self.devices
            .retain(|device| !seed_ids.contains(device.id.as_str()));
        if self.devices.len() == before {
            return Ok(false);
        }
        self.changed()?;
        Ok(true)
    }

    /// Add a device the wizard adopted from a real endpoint, or replace the row
    /// that already carries its id. Validation is the same as the seed data's.
    pub fn upsert_device(&mut self, mut device: Device) -> Result<(), VovError> {
        validate_devices(
            std::slice::from_ref(&device),
            &self.data.brands,
            &self.data.types,
        )
        .map_err(|error| VovError::InvalidData(error.to_string()))?;
        device.seen = 0;
        match self
            .devices
            .iter()
            .position(|existing| existing.id == device.id)
        {
            Some(index) => self.devices[index] = device,
            None => self.devices.push(device),
        }
        self.changed()
    }

    /// Remember when the last real read finished, for the 读取 page and the log.
    pub fn record_read(&mut self, elapsed_ms: i64) -> Result<(), VovError> {
        self.last_read = now_millis();
        self.last_read_ms = elapsed_ms.max(0);
        self.changed()
    }

    /// M6 owns protocol reads. M1 returns an explicit error instead of faking a
    /// refresh or changing battery values.
    pub fn refresh(&mut self) -> Result<(), VovError> {
        Err(VovError::ReadUnavailable)
    }

    pub fn log_text(&self) -> String {
        self.log
            .iter()
            .map(|entry| {
                format!(
                    "{}  {}",
                    format_hhmm(entry.t, self.utc_offset_minutes),
                    entry.zh
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn log_text_lang(&self, lang: Lang) -> String {
        self.log
            .iter()
            .map(|entry| {
                let text = match lang {
                    Lang::Zh => &entry.zh,
                    Lang::En => &entry.en,
                };
                format!(
                    "{}  {}",
                    format_hhmm(entry.t, self.utc_offset_minutes),
                    text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn diag_text(&self) -> Result<String, VovError> {
        let lang = self.prefs.lang();
        let app = self.data.i18n.t(lang, "appName", &[])?;
        let mut lines = Vec::new();
        lines.push(format!(
            "{} v{} \u{00b7} diagnostics",
            app,
            env!("CARGO_PKG_VERSION")
        ));
        lines.push(format!(
            "devices: {} (pinned {})",
            self.visible().len(),
            self.pinned().len()
        ));
        lines.push(format!(
            "refresh: {} min; threshold: {}%",
            self.prefs.refresh_min, self.prefs.threshold
        ));
        lines.push(format!(
            "read-only: {}; telemetry: {}; serials: omitted; addresses: omitted",
            self.prefs.read_only, self.prefs.telemetry
        ));
        for device in self.visible() {
            let state = state_of(device, self.prefs.threshold());
            let battery = match device.battery {
                Some(value) => format!("{value}%"),
                None => "n/a".to_string(),
            };
            lines.push(format!(
                "- {} / {} / {} / {} / trust={} / provider={}",
                device.brand,
                device.device_type,
                battery,
                state.as_str(),
                device.trust,
                device.provider
            ));
        }
        Ok(lines.join("\n"))
    }

    pub fn export_log(&mut self) -> Result<PathBuf, VovError> {
        let directory = self
            .state_path
            .parent()
            .map(|parent| parent.join("logs"))
            .unwrap_or_else(|| PathBuf::from("logs"));
        fs::create_dir_all(&directory).map_err(|source| VovError::StateIo {
            path: directory.clone(),
            source,
        })?;
        let path = directory.join(format!("vov-log-{}.txt", now_millis()));
        let lang = self.prefs.lang();
        let app = self.data.i18n.t(lang, "appName", &[])?;
        let title = self.data.i18n.t(lang, "logTitle", &[])?;
        let header = format!(
            "{} \u{00b7} {} \u{00b7} {}\n",
            app,
            title,
            format_hhmm(now_millis(), self.utc_offset_minutes)
        );
        let text = format!("{header}{}", self.log_text());
        fs::write(&path, text).map_err(|source| VovError::StateIo {
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }

    pub fn snapshot(&self) -> Result<Snapshot, VovError> {
        let lang = self.prefs.lang();
        let mut devices = Vec::with_capacity(self.devices.len());
        for device in &self.devices {
            let state = state_of(device, self.prefs.threshold());
            let state_label = self.data.i18n.t(lang, state.state_key(), &[])?;
            let brand = self.data.brands.get(&device.brand);
            let type_label = self
                .data
                .types
                .get(&device.device_type)
                .map(|text| text.get(lang).to_string())
                .unwrap_or_else(|| device.device_type.clone());
            let host_text = if self.prefs.paired_name && !device.host.is_empty() {
                format!(
                    "{} \u{00b7} {}",
                    self.data.i18n.t(lang, "pairedHost", &[])?,
                    device.host
                )
            } else {
                String::new()
            };
            devices.push(DeviceView::new(
                device,
                state,
                state_label,
                fmt_pct(device),
                remaining(device),
                remain_text(&self.data.i18n, lang, device)?,
                device.name.get(lang).to_string(),
                brand
                    .map(|item| item.get(lang).to_string())
                    .unwrap_or_default(),
                brand.map(|item| item.abbr.clone()).unwrap_or_default(),
                brand.map(|item| item.color.clone()).unwrap_or_default(),
                type_label,
                host_text,
                rules::history(device, 7),
                rules::history(device, 14),
            ));
        }

        let app = AppInfo {
            name: self.data.i18n.t(lang, "appName", &[])?,
            short: "VOV".to_string(),
            brand_line: self.data.i18n.t(lang, "brandLine", &[])?,
            version: env!("CARGO_PKG_VERSION").to_string(),
            read_only: self.prefs.read_only,
            telemetry: self.prefs.telemetry,
            max_taskbar: MAX_TASKBAR_SLOTS,
            storage_keys: StorageKeys {
                prefs: KEY_PREFS.to_string(),
                devs: KEY_DEVICES.to_string(),
                wiz: KEY_WIZARD.to_string(),
                log: KEY_LOG.to_string(),
                pet: KEY_PET.to_string(),
            },
        };

        Ok(Snapshot {
            lang: lang.as_str().to_string(),
            i18n: self.data.i18n.active_map(lang),
            devices,
            prefs: self.prefs.clone(),
            wizard: self.wizard.clone(),
            log: self.log.clone(),
            notifs: self.notifs.clone(),
            pet: self.pet.clone(),
            widget: self.widget.clone(),
            pets: self.data.pets.clone(),
            skins: self.data.skins.clone(),
            brands: self.data.brands.clone(),
            device_types: self.data.types.clone(),
            app,
            last_read: self.last_read,
            last_read_ms: self.last_read_ms,
            recovered: self.recovered.clone(),
            revisions: self.revisions,
            in_dnd: in_dnd(&self.prefs, self.local_minutes()),
            diag_text: self.diag_text()?,
        })
    }

    fn push_named_log(
        &mut self,
        kind: &str,
        key: &str,
        name: &LocalizedText,
        enabled: bool,
    ) -> Result<(), VovError> {
        let base_zh = self.data.i18n.t(Lang::Zh, key, &[])?;
        let base_en = self.data.i18n.t(Lang::En, key, &[])?;
        let (zh, en) = if enabled {
            (
                format!("{base_zh} \u{00b7} {}", name.zh),
                format!("{base_en} \u{00b7} {}", name.en),
            )
        } else {
            let off_zh = self.data.i18n.t(Lang::Zh, "off", &[])?;
            let off_en = self.data.i18n.t(Lang::En, "off", &[])?;
            (
                format!("{base_zh} \u{00b7} {off_zh} \u{00b7} {}", name.zh),
                format!("{base_en} \u{00b7} {off_en} \u{00b7} {}", name.en),
            )
        };
        self.push_log(kind, &zh, &en);
        Ok(())
    }

    fn push_log(&mut self, kind: &str, zh: &str, en: &str) {
        self.log.insert(
            0,
            LogEntry {
                t: now_millis(),
                kind: kind.to_string(),
                zh: zh.to_string(),
                en: en.to_string(),
            },
        );
        self.log.truncate(LOG_CAP);
    }
}

pub fn default_state_path() -> Result<PathBuf, VovError> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| {
        VovError::InvalidData("APPDATA is not set; cannot resolve %APPDATA%\\VOV".into())
    })?;
    Ok(PathBuf::from(appdata).join("VOV").join("state.json"))
}

fn is_wizard_path(value: &str) -> bool {
    matches!(value, "estimate" | "capture" | "ai")
}

fn sanitize_wizard(mut wizard: Wizard) -> Wizard {
    wizard.step = wizard.step.clamp(1, 3);
    if !wizard.hours.is_finite() || wizard.hours < 0.0 || wizard.hours > 168.0 {
        wizard.hours = 6.0;
    }
    if wizard
        .path
        .as_deref()
        .map(|path| !is_wizard_path(path))
        .unwrap_or(false)
    {
        wizard.path = None;
    }
    wizard
}

fn merge_typed(base: &Value, extra: &Value) -> Option<Value> {
    let base_object = base.as_object()?;
    let extra_object = extra.as_object()?;
    let mut merged = base_object.clone();
    for (key, value) in extra_object {
        let Some(fallback) = base_object.get(key) else {
            continue;
        };
        if same_json_kind(fallback, value) {
            merged.insert(key.clone(), value.clone());
        }
    }
    Some(Value::Object(merged))
}

fn same_json_kind(expected: &Value, actual: &Value) -> bool {
    match expected {
        Value::Bool(_) => actual.is_boolean(),
        Value::String(_) => actual.is_string(),
        Value::Number(number) => {
            if number.is_f64() {
                actual.is_number()
            } else {
                actual.as_i64().is_some()
            }
        }
        Value::Null => true,
        Value::Array(_) => actual.is_array(),
        Value::Object(_) => actual.is_object(),
    }
}