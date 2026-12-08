use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::VovError;
use crate::model::{Lang, LocalizedText};

#[derive(Clone, Debug)]
pub struct I18n {
    entries: BTreeMap<String, LocalizedText>,
    declared_key_count: usize,
    overrides: BTreeMap<String, LocalizedText>,
}

impl I18n {
    /// i18n.json shape: { keyCount, zh: {key:text}, en: {key:text}, full: {key:{zh,en}} }.
    /// Fails closed when any key is missing a language or the counts disagree.
    pub fn from_json(raw: &str) -> Result<Self, VovError> {
        let root: Value = serde_json::from_str(raw)
            .map_err(|error| VovError::I18n(format!("parse i18n.json: {error}")))?;
        let declared_key_count = root
            .get("keyCount")
            .and_then(Value::as_u64)
            .ok_or_else(|| VovError::I18n("i18n.json is missing numeric keyCount".into()))?
            as usize;
        let zh = root
            .get("zh")
            .and_then(Value::as_object)
            .ok_or_else(|| VovError::I18n("i18n.json is missing zh map".into()))?;
        let en = root
            .get("en")
            .and_then(Value::as_object)
            .ok_or_else(|| VovError::I18n("i18n.json is missing en map".into()))?;
        let full = root
            .get("full")
            .and_then(Value::as_object)
            .ok_or_else(|| VovError::I18n("i18n.json is missing full map".into()))?;

        if declared_key_count != zh.len() || declared_key_count != en.len() {
            return Err(VovError::I18n(format!(
                "keyCount={declared_key_count} but zh={} en={}",
                zh.len(),
                en.len()
            )));
        }
        if full.len() != declared_key_count {
            return Err(VovError::I18n(format!(
                "keyCount={declared_key_count} but full={}",
                full.len()
            )));
        }

        let mut entries = BTreeMap::new();
        for (key, zh_value) in zh {
            let zh_text = non_empty(zh_value)
                .ok_or_else(|| VovError::I18n(format!("key \"{key}\" has no Chinese text")))?;
            let en_text = en
                .get(key)
                .and_then(non_empty)
                .ok_or_else(|| VovError::I18n(format!("key \"{key}\" has no English text")))?;
            let full_entry = full
                .get(key)
                .ok_or_else(|| VovError::I18n(format!("key \"{key}\" missing from full map")))?;
            if non_empty(full_entry.get("zh").unwrap_or(&Value::Null)) != Some(zh_text) {
                return Err(VovError::I18n(format!(
                    "key \"{key}\" disagrees between zh and full"
                )));
            }
            if non_empty(full_entry.get("en").unwrap_or(&Value::Null)) != Some(en_text) {
                return Err(VovError::I18n(format!(
                    "key \"{key}\" disagrees between en and full"
                )));
            }
            entries.insert(
                key.clone(),
                LocalizedText {
                    zh: zh_text.to_string(),
                    en: en_text.to_string(),
                },
            );
        }
        for key in en.keys() {
            if !entries.contains_key(key) {
                return Err(VovError::I18n(format!(
                    "key \"{key}\" exists in en but not zh"
                )));
            }
        }
        if entries.len() != declared_key_count {
            return Err(VovError::I18n(format!(
                "keyCount={declared_key_count} but parsed={}",
                entries.len()
            )));
        }

        Ok(Self {
            entries,
            declared_key_count,
            overrides: BTreeMap::new(),
        })
    }

    /// brand.json i18nOverrides replaces appName and brandLine (and any future key).
    pub fn apply_overrides(
        &mut self,
        overrides: &serde_json::Map<String, Value>,
    ) -> Result<(), VovError> {
        for (key, value) in overrides {
            if key.starts_with('_') {
                continue;
            }
            let object = value.as_object().ok_or_else(|| {
                VovError::I18n(format!("brand i18nOverrides.{key} must be an object"))
            })?;
            let zh = object
                .get("zh")
                .and_then(Value::as_str)
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| VovError::I18n(format!("brand i18nOverrides.{key}.zh is empty")))?;
            let en = object
                .get("en")
                .and_then(Value::as_str)
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| VovError::I18n(format!("brand i18nOverrides.{key}.en is empty")))?;
            if !self.entries.contains_key(key) {
                return Err(VovError::I18n(format!(
                    "brand i18nOverrides.{key} is not an i18n key"
                )));
            }
            self.overrides.insert(
                key.clone(),
                LocalizedText {
                    zh: zh.to_string(),
                    en: en.to_string(),
                },
            );
        }
        Ok(())
    }

    pub fn key_count(&self) -> usize {
        self.declared_key_count
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    pub fn has_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn get(&self, lang: Lang, key: &str) -> Result<&str, VovError> {
        if let Some(text) = self.overrides.get(key) {
            return Ok(text.get(lang));
        }
        self.entries
            .get(key)
            .map(|text| text.get(lang))
            .ok_or_else(|| VovError::I18n(format!("missing key \"{key}\"")))
    }

    pub fn t(&self, lang: Lang, key: &str, vars: &[(&str, &str)]) -> Result<String, VovError> {
        let mut text = self.get(lang, key)?.to_string();
        for (name, value) in vars {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        Ok(text)
    }

    /// Active-language map handed to the RP facade so RP.t(key) stays synchronous.
    /// Missing keys still fail: the facade throws when the map has no entry.
    pub fn active_map(&self, lang: Lang) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (key, value) in &self.entries {
            let text = self
                .overrides
                .get(key)
                .map(|entry| entry.get(lang))
                .unwrap_or_else(|| value.get(lang));
            out.insert(key.clone(), text.to_string());
        }
        out
    }
}

fn non_empty(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.trim().is_empty())
}
