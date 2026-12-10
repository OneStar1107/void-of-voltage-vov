use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::VovError;
use crate::model::Lang;
use crate::rules::parse_hhmm;

/// Field names match app/data/prefs.default.json -> defaults exactly.
/// readOnly and telemetry are product locks: the state layer always forces
/// readOnly=true and telemetry=false, even if a state file says otherwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    pub lang: String,
    pub skin: String,
    pub tray_form: String,
    pub panel_accent: i64,
    pub widget_form: String,
    pub widget_size: String,
    pub widget_locked: bool,
    pub widget_click_through: bool,
    pub widget_anim: bool,
    pub widget_filter: String,
    pub ring_style: String,
    pub display_mode: String,
    /// "both" | "taskbar" | "tray": which of the two readout surfaces is shown.
    pub surfaces: String,
    /// Draw the device-type badge on the per-device tray icons.
    pub tray_glyph: bool,
    pub mini_bar: bool,
    pub pet: String,
    pub paired_name: bool,
    pub dual_screen: bool,
    pub follow_system: bool,
    pub density: String,
    pub panel_opacity: i64,
    pub refresh_min: i64,
    pub charge_boost: bool,
    pub sleep_backoff: bool,
    pub notify_enabled: bool,
    pub threshold: i64,
    pub full_alert: bool,
    /// Announce the transition into charging, once per device per charge session.
    /// Separate from full_alert on purpose: "it started charging" and
    /// "it is full" are different moments and the user may want only one.
    #[serde(default = "default_charge_alert")]
    pub charge_alert: bool,
    pub dnd_enabled: bool,
    pub dnd_from: String,
    pub dnd_to: String,
    pub game_defer: bool,
    pub autostart: bool,
    pub start_min: bool,
    pub ctrl_k: bool,
    pub reduce_motion: bool,
    pub read_only: bool,
    pub telemetry: bool,
    /// Check GitHub for a newer release once per launch. The only networked
    /// feature; the check itself is one HTTPS GET and sends nothing but a
    /// user-agent. Off means the app never talks to the network by itself.
    #[serde(default = "default_update_check")]
    pub update_check_on_launch: bool,
}

fn default_update_check() -> bool {
    true
}

/// The charge alert ships on: a device that starts charging is a state change
/// nobody can see while the panel is closed, which is the whole point of a toast.
/// The serde default also covers a state file written before the field existed.
fn default_charge_alert() -> bool {
    true
}

impl Prefs {
    pub fn lang(&self) -> Lang {
        Lang::parse(&self.lang)
    }

    pub fn threshold(&self) -> i32 {
        self.threshold as i32
    }

    pub fn from_defaults_json(defaults: &Value) -> Result<Self, VovError> {
        let prefs: Prefs = serde_json::from_value(defaults.clone()).map_err(|error| {
            VovError::InvalidData(format!("prefs.default.json defaults: {error}"))
        })?;
        Ok(prefs)
    }

    /// Merge a stored prefs object over defaults, dropping values of the wrong
    /// JSON kind, then enforce option lists and ranges.
    pub fn load(stored: Option<&Value>, defaults: &Prefs, options: &Value) -> Self {
        let mut prefs = defaults.clone();
        if let Some(stored_object) = stored.and_then(Value::as_object) {
            if let Ok(default_value) = serde_json::to_value(defaults) {
                if let Some(default_object) = default_value.as_object() {
                    let merged = merge_typed(default_object, stored_object);
                    if let Ok(parsed) = serde_json::from_value::<Prefs>(Value::Object(merged)) {
                        prefs = parsed;
                    }
                }
            }
        }
        prefs.sanitize(defaults, options);
        prefs
    }

    pub fn sanitize(&mut self, defaults: &Prefs, options: &Value) {
        let Ok(default_value) = serde_json::to_value(defaults) else {
            return;
        };
        let Ok(mut value) = serde_json::to_value(&*self) else {
            *self = defaults.clone();
            return;
        };
        let Some(object) = value.as_object_mut() else {
            *self = defaults.clone();
            return;
        };

        if let Some(option_map) = options.as_object() {
            for (key, option) in option_map {
                let Some(allowed) = option.as_array() else {
                    continue;
                };
                if allowed.is_empty() {
                    continue;
                }
                let valid = match &allowed[0] {
                    Value::String(_) => object
                        .get(key)
                        .and_then(Value::as_str)
                        .map(|current| allowed.iter().any(|item| item.as_str() == Some(current)))
                        .unwrap_or(false),
                    Value::Number(_) => object
                        .get(key)
                        .and_then(Value::as_i64)
                        .map(|current| allowed.iter().any(|item| item.as_i64() == Some(current)))
                        .unwrap_or(false),
                    _ => true,
                };
                if !valid {
                    if let Some(fallback) = default_value.get(key) {
                        object.insert(key.clone(), fallback.clone());
                    }
                }
            }
        }

        if !(60..=100).contains(
            &object
                .get("panelOpacity")
                .and_then(Value::as_i64)
                .unwrap_or(92),
        ) {
            if let Some(fallback) = default_value.get("panelOpacity") {
                object.insert("panelOpacity".to_string(), fallback.clone());
            }
        }
        for key in ["dndFrom", "dndTo"] {
            let valid = object
                .get(key)
                .and_then(Value::as_str)
                .and_then(parse_hhmm)
                .is_some();
            if !valid {
                if let Some(fallback) = default_value.get(key) {
                    object.insert(key.to_string(), fallback.clone());
                }
            }
        }

        object.insert("readOnly".to_string(), Value::Bool(true));
        object.insert("telemetry".to_string(), Value::Bool(false));

        if let Ok(parsed) = serde_json::from_value::<Prefs>(Value::Object(object.clone())) {
            *self = parsed;
        } else {
            *self = defaults.clone();
            self.read_only = true;
            self.telemetry = false;
        }
    }

    /// Strict setter used by the IPC layer. Unknown keys, wrong types, values
    /// outside the declared options, and locked fields are rejected.
    pub fn set(
        &mut self,
        key: &str,
        value: &Value,
        options: &Value,
        defaults: &Prefs,
    ) -> Result<(), VovError> {
        let default_value = serde_json::to_value(defaults)
            .map_err(|error| VovError::Serialize(error.to_string()))?;
        let Some(default_map) = default_value.as_object() else {
            return Err(VovError::InvalidPref {
                key: key.to_string(),
                reason: "defaults are not an object".into(),
            });
        };
        let mut current =
            serde_json::to_value(&*self).map_err(|error| VovError::Serialize(error.to_string()))?;
        let Some(current_map) = current.as_object_mut() else {
            return Err(VovError::InvalidPref {
                key: key.to_string(),
                reason: "prefs are not an object".into(),
            });
        };
        if !current_map.contains_key(key) {
            return Err(VovError::InvalidPref {
                key: key.to_string(),
                reason: "unknown preference".into(),
            });
        }
        if key == "readOnly" {
            if value.as_bool() != Some(true) {
                return Err(VovError::InvalidPref {
                    key: key.to_string(),
                    reason: "read-only is locked to true".into(),
                });
            }
        }
        if key == "telemetry" {
            if value.as_bool() != Some(false) {
                return Err(VovError::InvalidPref {
                    key: key.to_string(),
                    reason: "telemetry is locked to false".into(),
                });
            }
        }
        let fallback = default_map.get(key).cloned().unwrap_or(Value::Null);
        if !same_json_kind(&fallback, value) {
            return Err(VovError::InvalidPref {
                key: key.to_string(),
                reason: "wrong value type".into(),
            });
        }
        if let Some(allowed) = options.get(key).and_then(Value::as_array) {
            if !allowed.is_empty() {
                let valid = match &allowed[0] {
                    Value::String(_) => value
                        .as_str()
                        .map(|current| allowed.iter().any(|item| item.as_str() == Some(current)))
                        .unwrap_or(false),
                    Value::Number(_) => value
                        .as_i64()
                        .map(|current| allowed.iter().any(|item| item.as_i64() == Some(current)))
                        .unwrap_or(false),
                    _ => true,
                };
                if !valid {
                    return Err(VovError::InvalidPref {
                        key: key.to_string(),
                        reason: "value is not in the declared options".into(),
                    });
                }
            }
        }
        match key {
            "panelOpacity" => {
                let opacity = value.as_i64().unwrap_or(-1);
                if !(60..=100).contains(&opacity) {
                    return Err(VovError::InvalidPref {
                        key: key.to_string(),
                        reason: "panelOpacity must be 60-100".into(),
                    });
                }
            }
            "dndFrom" | "dndTo" => {
                if value.as_str().and_then(parse_hhmm).is_none() {
                    return Err(VovError::InvalidPref {
                        key: key.to_string(),
                        reason: "time must be HH:MM".into(),
                    });
                }
            }
            _ => {}
        }
        current_map.insert(key.to_string(), value.clone());
        let next: Prefs =
            serde_json::from_value(current).map_err(|error| VovError::InvalidPref {
                key: key.to_string(),
                reason: error.to_string(),
            })?;
        *self = next;
        self.read_only = true;
        self.telemetry = false;
        Ok(())
    }
}

fn merge_typed(base: &Map<String, Value>, extra: &Map<String, Value>) -> Map<String, Value> {
    let mut merged = base.clone();
    for (key, value) in extra {
        let Some(fallback) = base.get(key) else {
            continue;
        };
        if same_json_kind(fallback, value) {
            merged.insert(key.clone(), value.clone());
        }
    }
    merged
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
