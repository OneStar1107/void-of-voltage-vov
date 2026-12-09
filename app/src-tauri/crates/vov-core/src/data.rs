use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::VovError;
use crate::i18n::I18n;
use crate::model::{Device, LocalizedText};
use crate::prefs::Prefs;

pub const KEY_PREFS: &str = "rp.prefs.v3";
pub const KEY_DEVICES: &str = "rp.devices.v3";
pub const KEY_WIZARD: &str = "rp.wizard.v3";
pub const KEY_LOG: &str = "rp.log.v3";
pub const KEY_PET: &str = "rp.pet.v1";
/// Desktop widget geometry (state, not a preference; not part of the meta
/// storageKeys contract because it postdates meta.json).
pub const KEY_WIDGET: &str = "rp.widget.v1";

const BRANDS_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/brands.json"
));
const SEED_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/devices.seed.json"
));
const PREFS_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/prefs.default.json"
));
const I18N_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/i18n.json"
));
const TYPES_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/device-types.json"
));
const PETS_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/pets.json"
));
const SKINS_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/skins.json"
));
const META_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/meta.json"
));
const BRAND_RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/brand.json"
));

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brand {
    pub zh: String,
    pub en: String,
    pub abbr: String,
    pub color: String,
}

impl Brand {
    pub fn label(&self, lang: crate::model::Lang) -> &str {
        self.get(lang)
    }

    pub(crate) fn get(&self, lang: crate::model::Lang) -> &str {
        match lang {
            crate::model::Lang::Zh => &self.zh,
            crate::model::Lang::En => &self.en,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pet {
    pub id: String,
    pub zh: String,
    pub en: String,
    pub glyph: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub id: String,
    pub file: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SeedDoc {
    #[serde(default)]
    pub hosts: BTreeMap<String, String>,
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub schema: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageKeys {
    pub prefs: String,
    pub devs: String,
    pub wiz: String,
    pub log: String,
    pub pet: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MetaDoc {
    pub product: Value,
    pub storage_keys: StorageKeys,
    #[serde(default)]
    pub constraints: Value,
}

impl MetaDoc {
    fn decode(raw: &str) -> Result<Self, VovError> {
        let value: Value = serde_json::from_str(raw)
            .map_err(|error| VovError::InvalidData(format!("meta.json: {error}")))?;
        // meta.json uses storageKeys, not storage_keys: take it explicitly.
        let storage_keys = value
            .get("storageKeys")
            .cloned()
            .ok_or_else(|| VovError::InvalidData("meta.json missing storageKeys".into()))
            .and_then(|raw_keys| {
                serde_json::from_value::<StorageKeys>(raw_keys).map_err(|error| {
                    VovError::InvalidData(format!("meta.json storageKeys: {error}"))
                })
            })?;
        Ok(Self {
            product: value.get("product").cloned().unwrap_or(Value::Null),
            storage_keys,
            constraints: value.get("constraints").cloned().unwrap_or(Value::Null),
        })
    }

    pub fn validate_storage_keys(&self) -> Result<(), VovError> {
        let pairs = [
            ("prefs", &self.storage_keys.prefs, KEY_PREFS),
            ("devs", &self.storage_keys.devs, KEY_DEVICES),
            ("wiz", &self.storage_keys.wiz, KEY_WIZARD),
            ("log", &self.storage_keys.log, KEY_LOG),
            ("pet", &self.storage_keys.pet, KEY_PET),
        ];
        for (name, actual, used) in pairs {
            if actual != used {
                return Err(VovError::InvalidData(format!(
                    "meta.json storageKeys.{name}='{actual}' but the state layer uses '{used}'"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct DataBundle {
    pub brands: BTreeMap<String, Brand>,
    pub types: BTreeMap<String, LocalizedText>,
    pub seed: SeedDoc,
    pub prefs_defaults: Prefs,
    pub prefs_options: Value,
    pub i18n: I18n,
    pub pets: Vec<Pet>,
    pub skins: Vec<Skin>,
    pub meta: MetaDoc,
}

impl DataBundle {
    pub fn embedded() -> Result<Self, VovError> {
        Self::parse(
            BRANDS_RAW, SEED_RAW, PREFS_RAW, I18N_RAW, TYPES_RAW, PETS_RAW, SKINS_RAW, META_RAW,
            BRAND_RAW,
        )
    }

    /// Read the same nine JSON files from disk (used by tests that want to prove
    /// the embedded copies still match app/data/*.json).
    pub fn from_dir(dir: &Path) -> Result<Self, VovError> {
        let read = |name: &str| -> Result<String, VovError> {
            std::fs::read_to_string(dir.join(name)).map_err(|source| VovError::ReadFile {
                file: dir.join(name).display().to_string(),
                source,
            })
        };
        let brands = read("brands.json")?;
        let seed = read("devices.seed.json")?;
        let prefs = read("prefs.default.json")?;
        let i18n = read("i18n.json")?;
        let types = read("device-types.json")?;
        let pets = read("pets.json")?;
        let skins = read("skins.json")?;
        let meta = read("meta.json")?;
        let brand = read("brand.json")?;
        Self::parse(
            &brands, &seed, &prefs, &i18n, &types, &pets, &skins, &meta, &brand,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn parse(
        brands_raw: &str,
        seed_raw: &str,
        prefs_raw: &str,
        i18n_raw: &str,
        types_raw: &str,
        pets_raw: &str,
        skins_raw: &str,
        meta_raw: &str,
        brand_raw: &str,
    ) -> Result<Self, VovError> {
        let brands: BTreeMap<String, Brand> = serde_json::from_str(brands_raw)
            .map_err(|error| VovError::InvalidData(format!("brands.json: {error}")))?;
        let types: BTreeMap<String, LocalizedText> = serde_json::from_str(types_raw)
            .map_err(|error| VovError::InvalidData(format!("device-types.json: {error}")))?;
        let mut seed: SeedDoc = serde_json::from_str(seed_raw)
            .map_err(|error| VovError::InvalidData(format!("devices.seed.json: {error}")))?;
        let prefs_root: Value = serde_json::from_str(prefs_raw)
            .map_err(|error| VovError::InvalidData(format!("prefs.default.json: {error}")))?;
        let prefs_defaults_value = prefs_root
            .get("defaults")
            .cloned()
            .ok_or_else(|| VovError::InvalidData("prefs.default.json missing defaults".into()))?;
        let prefs_options = prefs_root
            .get("options")
            .cloned()
            .ok_or_else(|| VovError::InvalidData("prefs.default.json missing options".into()))?;
        let prefs_defaults = Prefs::from_defaults_json(&prefs_defaults_value)?;
        validate_defaults(&prefs_defaults, &prefs_options)?;

        let mut i18n = I18n::from_json(i18n_raw)?;
        let brand_root: Value = serde_json::from_str(brand_raw)
            .map_err(|error| VovError::InvalidData(format!("brand.json: {error}")))?;
        let overrides = brand_root
            .get("i18nOverrides")
            .and_then(Value::as_object)
            .ok_or_else(|| VovError::InvalidData("brand.json missing i18nOverrides".into()))?;
        i18n.apply_overrides(overrides)?;

        let pets: Vec<Pet> = serde_json::from_str(pets_raw)
            .map_err(|error| VovError::InvalidData(format!("pets.json: {error}")))?;
        let skins: Vec<Skin> = serde_json::from_str(skins_raw)
            .map_err(|error| VovError::InvalidData(format!("skins.json: {error}")))?;
        let meta = MetaDoc::decode(meta_raw)?;
        meta.validate_storage_keys()?;

        // core.js assigns hosts from the hosts map during init.
        for device in &mut seed.devices {
            if device.host.is_empty() {
                if let Some(host) = seed.hosts.get(&device.id) {
                    device.host = host.clone();
                }
            }
        }

        validate_devices(&seed.devices, &brands, &types)?;

        Ok(Self {
            brands,
            types,
            seed,
            prefs_defaults,
            prefs_options,
            i18n,
            pets,
            skins,
            meta,
        })
    }
}

fn validate_defaults(prefs: &Prefs, options: &Value) -> Result<(), VovError> {
    let mut copy = prefs.clone();
    copy.sanitize(prefs, options);
    if &copy != prefs {
        return Err(VovError::InvalidData(
            "prefs.default.json defaults do not satisfy the declared options".into(),
        ));
    }
    if !prefs.read_only || prefs.telemetry {
        return Err(VovError::InvalidData(
            "prefs.default.json must keep readOnly=true and telemetry=false".into(),
        ));
    }
    Ok(())
}

pub fn validate_devices(
    devices: &[Device],
    brands: &BTreeMap<String, Brand>,
    types: &BTreeMap<String, LocalizedText>,
) -> Result<(), VovError> {
    // An empty list is a legal state, not a schema error: VOV now shows only
    // devices it actually read, and "nothing attached yet" is a real answer.
    // Every entry that *is* present still has to satisfy the contract below.
    let mut errors = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for (index, device) in devices.iter().enumerate() {
        let at = format!("#{index} id='{}'", device.id);
        if device.id.trim().is_empty() {
            errors.push(format!("{at}: id is empty"));
        }
        if !ids.insert(device.id.clone()) {
            errors.push(format!("{at}: duplicate id"));
        }
        if device.name.zh.trim().is_empty() || device.name.en.trim().is_empty() {
            errors.push(format!("{at}: name.zh and name.en are required"));
        }
        if device.name.char_len() > 32 {
            errors.push(format!("{at}: name is longer than 32 characters"));
        }
        if !brands.contains_key(&device.brand) {
            errors.push(format!("{at}: unknown brand '{}'", device.brand));
        }
        if !types.contains_key(&device.device_type) {
            errors.push(format!("{at}: unknown type '{}'", device.device_type));
        }
        if !matches!(device.conn.as_str(), "rf" | "bt" | "usb" | "multi") {
            errors.push(format!(
                "{at}: conn '{}' is not rf|bt|usb|multi",
                device.conn
            ));
        }
        if device.bt.trim().is_empty() {
            errors.push(format!("{at}: bt is empty"));
        }
        if let Some(battery) = device.battery {
            if !(0..=100).contains(&battery) {
                errors.push(format!("{at}: battery {battery} is outside 0-100"));
            }
        }
        if !matches!(
            device.trust.as_str(),
            "verified" | "documented" | "estimated" | "unknown"
        ) {
            errors.push(format!("{at}: trust '{}' is invalid", device.trust));
        }
        if !device.drain.is_finite() || device.drain < 0.0 {
            errors.push(format!("{at}: drain must be a finite number >= 0"));
        }
        if device.provider.trim().is_empty() {
            errors.push(format!("{at}: provider is empty"));
        }
        if !valid_vidpid(&device.vidpid) {
            errors.push(format!(
                "{at}: vidpid '{}' must be uppercase HEX:HEX (for example 0B05:1ACE)",
                device.vidpid
            ));
        }
        if device.seen < 0 {
            errors.push(format!("{at}: seen must be >= 0"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(VovError::Schema(errors.join("; ")))
    }
}

fn valid_vidpid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 9 || bytes[4] != b':' {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        if index == 4 {
            continue;
        }
        if !byte.is_ascii_digit() && !(b'A'..=b'F').contains(byte) {
            return false;
        }
    }
    true
}
