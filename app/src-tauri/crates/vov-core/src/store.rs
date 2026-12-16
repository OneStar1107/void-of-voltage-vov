use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::charge;
use crate::curve;
use crate::data::{
    validate_devices, DataBundle, StorageKeys, KEY_DEVICES, KEY_LOG, KEY_PET, KEY_PREFS, KEY_WIZARD,
};
use crate::error::VovError;
use crate::i18n::I18n;
use crate::model::{
    Device, DeviceState, History48Point, HistoryPoint, Lang, LocalizedText, LogEntry, Notification,
    PetState, PowerState, Remaining, WidgetState, Wizard,
};
use crate::power::{self, Signals, Transport, Watch};
use crate::prefs::Prefs;
use crate::samples::{self, Samples, Trend};
use crate::sampling::{self as sampling, PresenceInput, PresenceMemory, PresencePolicy, Sample, SampleStatus};
use crate::standard;
use crate::rules::{
    self, fmt_pct, format_hhmm, in_dnd, minutes_of_day, now_millis, remaining,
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
    /// Per-device daily level history (see [DayPoint]). Its own key so a state
    /// file written before it existed simply loads with no curve.
    #[serde(
        rename = "rp.history.v1",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub history: Option<Value>,
    /// Per-device five-minute history for the last 48 hours. Its own key keeps
    /// the daily records in `rp.history.v1` readable by older builds.
    #[serde(
        rename = "rp.history48.v1",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub history48: Option<Value>,
}

/// One calendar day of measured levels for one device.
///
/// Why this exists: the sample ring is memory-only and covers roughly an hour,
/// so a "14-day" curve folded from it was the same afternoon cut into fourteen
/// slices — a flat line that called itself statistics. A day record is written
/// from the reading itself, so the curve behind the sparkline reports what the
/// device actually did over days: the low it fell to, the high it was charged
/// back to, and where it ended.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayPoint {
    /// Local day index: days since 1970-01-01 in the user's own offset.
    pub day: i64,
    pub min: i32,
    pub max: i32,
    pub last: i32,
    /// Real readings folded into this day. 0 in a state file written before the
    /// field existed; the UI must not present that as "zero samples".
    #[serde(default)]
    pub samples: u32,
    /// Total time the device was asleep during this local day, in milliseconds.
    /// Completed sleep windows are banked here when the device wakes; a sleep
    /// still in progress is added live by the snapshot.
    #[serde(default)]
    pub standby_ms: u64,
}

/// How many days one device keeps. Seven-day and fourteen-day views both fit,
/// and the file stays small (30 small integers per device).
pub const HISTORY_DAYS: usize = 30;
/// The oldest a day record may be before it is written to disk.
///
/// An idle refresh must not turn into a disk write every 30 s (the same reason
/// the ring is not persisted), but the day record has to survive a restart, so
/// it is flushed at most this often once it has changed.
pub const HISTORY_SAVE_MS: u64 = 300_000;

/// Resolution of the short history. Five minutes gives 576 buckets for a full
/// 48-hour window: a useful chart without turning state.json into a log file.
pub const HISTORY48_BUCKET_MS: u64 = 5 * 60_000;
pub const HISTORY48_WINDOW_MS: u64 = 48 * 60 * 60 * 1000;
pub const HISTORY48_MAX_BUCKETS: usize = (HISTORY48_WINDOW_MS / HISTORY48_BUCKET_MS) as usize;

/// The local calendar day a timestamp falls in.
pub fn local_day_index(timestamp_ms: u64, utc_offset_minutes: i32) -> i64 {
    let local = timestamp_ms as i64 + i64::from(utc_offset_minutes) * 60_000;
    local.div_euclid(86_400_000)
}

/// UTC millisecond timestamp of 00:00 for one local day index.
pub fn local_day_start_ms(day: i64, utc_offset_minutes: i32) -> u64 {
    let local = day * 86_400_000 - i64::from(utc_offset_minutes) * 60_000;
    local.max(0) as u64
}

/// Keep only well-formed buckets, ordered by bucket start, within a 48-hour
/// window of the newest bucket and under the point cap. Used when loading an
/// optional history block, so a hand-edited file cannot create unbounded data.
fn sanitize_history48(raw: BTreeMap<String, Vec<History48Point>>) -> BTreeMap<String, Vec<History48Point>> {
    let mut out = BTreeMap::new();
    for (id, points) in raw {
        if id.trim().is_empty() {
            continue;
        }
        let mut cleaned: Vec<History48Point> = points
            .into_iter()
            .filter_map(|mut point| {
                if point.t == 0 {
                    return None;
                }
                if point.at < point.t {
                    point.at = point.t;
                }
                point.min = point.min.clamp(0, 100);
                point.max = point.max.clamp(0, 100);
                point.last = point.last.clamp(0, 100);
                point.max = point.max.max(point.min).max(point.last);
                point.min = point.min.min(point.last);
                if point.samples == 0 {
                    point.samples = 1;
                }
                Some(point)
            })
            .collect();
        cleaned.sort_by_key(|point| point.t);
        if let Some(newest) = cleaned.last().map(|point| point.t) {
            let cutoff = newest.saturating_sub(HISTORY48_WINDOW_MS);
            cleaned.retain(|point| point.t > cutoff);
        }
        if cleaned.len() > HISTORY48_MAX_BUCKETS {
            let drop = cleaned.len() - HISTORY48_MAX_BUCKETS;
            cleaned.drain(0..drop);
        }
        if !cleaned.is_empty() {
            out.insert(id, cleaned);
        }
    }
    out
}


/// One pass over one device, as the probe saw it.
///
/// The level is [Option] because "paired but silent" has no level, and the charge
/// flag is [Option] because most protocols on this machine have no such field. A
/// `bool` in either place is how "unknown" used to become "no".
#[derive(Clone, Copy, Debug)]
pub struct ReadingUpdate<'a> {
    pub battery: Option<i32>,
    /// S1, verbatim: `None` when the protocol carries no charge bit.
    pub charge_flag: Option<bool>,
    /// S3: the device answered this pass.
    pub online: bool,
    pub asleep: bool,
    pub transport: Transport,
    /// S5, the machine's AC state. No reader for it exists yet
    /// (`Win32_Battery` would be the source), and it is veto-only anyway.
    pub ac: Option<bool>,
    /// The level came from the device this pass.
    ///
    /// `false` means the number was derived (the wizard's runtime estimate): it
    /// may set the row's level, but it is not a measurement, so it does not enter
    /// the sample ring and it is not evidence about power.
    pub measured: bool,
    pub trust: &'a str,
    pub provider: &'a str,
    pub now_ms: u64,
}

impl<'a> ReadingUpdate<'a> {
    /// A pass that read `battery` from an online device whose protocol has no
    /// charge bit — the default for the T7 and every Bluetooth peripheral.
    pub fn new(battery: Option<i32>, trust: &'a str, provider: &'a str, now_ms: u64) -> Self {
        Self {
            battery,
            charge_flag: None,
            online: true,
            asleep: false,
            transport: Transport::Rf {
                receiver_present: false,
            },
            ac: None,
            measured: true,
            trust,
            provider,
            now_ms,
        }
    }

    pub fn with_charge_flag(mut self, charge_flag: Option<bool>) -> Self {
        self.charge_flag = charge_flag;
        self
    }

    pub fn with_online(mut self, online: bool) -> Self {
        self.online = online;
        self
    }

    pub fn with_asleep(mut self, asleep: bool) -> Self {
        self.asleep = asleep;
        self
    }

    pub fn with_transport(mut self, transport: Transport) -> Self {
        self.transport = transport;
        self
    }

    /// `false` for a value that was derived rather than read.
    pub fn with_measured(mut self, measured: bool) -> Self {
        self.measured = measured;
        self
    }
}

/// A projected level for a row that charges without reporting one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChargeProjection {
    /// Percent, 0..=100.
    pub level: i32,
    /// Whole minutes the curve says are left.
    pub minutes: i64,
}

/// What one [StateStore::apply_reading] call did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    /// A field on the row changed, so state.json was written.
    pub changed: bool,
    /// The device answered this pass: a real sample landed even when nothing on
    /// the row moved. This is the difference the old `Ok(false)` could not
    /// express — a quiet refresh and a failed one looked identical.
    pub read: bool,
    /// The verdict the power machine reached for this pass.
    pub power: PowerState,
    /// The verdict before this pass. A difference is a real power edge (the
    /// owner put the device on its dock/cable or took it off) and is what the
    /// edge log and the settle read are keyed on.
    pub previous_power: PowerState,
}

/// The two localized sentences one alert carries, in both languages.
///
/// The toast shows one language and the log records both, so one builder serves
/// the read (current language) and the log (both languages).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertText {
    pub title_zh: String,
    pub title_en: String,
    pub body_zh: String,
    pub body_en: String,
}

impl AlertText {
    /// The title in the requested language.
    pub fn title(&self, lang: Lang) -> &str {
        if lang == Lang::En {
            &self.title_en
        } else {
            &self.title_zh
        }
    }

    /// The body in the requested language.
    pub fn body(&self, lang: Lang) -> &str {
        if lang == Lang::En {
            &self.body_en
        } else {
            &self.body_zh
        }
    }
}

/// Build the localized title and body of one alert.
///
/// Pure: the caller passes the device name and level it already resolved, so the
/// notification self-test can render the same sentence for a device that has no
/// row. The name and the level live in the sentence itself, because a toast that
/// only says "time to charge" names nothing (PRD section 6.5).
pub fn alert_text(
    i18n: &I18n,
    kind: &str,
    name: Option<(&str, &str)>,
    level: Option<i32>,
) -> Result<AlertText, VovError> {
    let (title_key, body_key) = match kind {
        "low" => ("notifLow", "notifLowBody"),
        "full" => ("notifFull", "notifFullBody"),
        "charge" => ("notifCharge", "notifChargeBody"),
        "test" => ("notifTest", "notifTestBody"),
        other => return Err(VovError::InvalidNotification(other.to_string())),
    };
    let (name_zh, name_en) = name.unwrap_or(("", ""));
    // A level nobody measured renders as the em dash, never as "0" (hard rule 2).
    let level_text = match level {
        Some(value) => value.clamp(0, 100).to_string(),
        None => UNKNOWN_PERCENT.to_string(),
    };
    let vars_zh = [("name", name_zh), ("n", level_text.as_str())];
    let vars_en = [("name", name_en), ("n", level_text.as_str())];
    Ok(AlertText {
        title_zh: i18n.t(Lang::Zh, title_key, &vars_zh)?,
        title_en: i18n.t(Lang::En, title_key, &vars_en)?,
        body_zh: i18n.t(Lang::Zh, body_key, &vars_zh)?,
        body_en: i18n.t(Lang::En, body_key, &vars_en)?,
    })
}

/// 超过这么久没有任何真实读数，界面就从「已休眠」改成「未连接」。
/// 依据：接收器对「设备睡了」和「设备切走了」回的都是 FF AA，协议层分不出来；
/// 30 分钟是经验阈值——真睡着的键盘通常会被碰醒，切走的不会自己回来。
const UNLINKED_AFTER_MS: u64 = 30 * 60 * 1000;

/// 验证钩子：`VOV_UNLINKED_AFTER_MS=60000` 把这档门槛临时缩到 1 分钟，
/// 这样「未连接 · N 分钟前读数」不用真等半小时就能看到。
/// 只在读环境变量，测试不设它，所以断言仍然走默认的 30 分钟。
fn unlinked_after_ms() -> u64 {
    std::env::var("VOV_UNLINKED_AFTER_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(|value| value.max(1_000))
        .unwrap_or(UNLINKED_AFTER_MS)
}
/// How long a measured level stays the row's anchor before the charge curve
/// takes over. Under two minutes the number is still the device's own.
const CHARGE_FRESH_MS: u64 = 120_000;

/// A projection needs at least this much elapsed time to mean anything: right
/// after the charger takes over the measured level is still the best answer.
const CHARGE_MIN_ELAPSED_MIN: f64 = 2.0;

pub struct StateStore {
    data: DataBundle,
    state_path: PathBuf,
    prefs: Prefs,
    devices: Vec<Device>,
    /// One ring of real readings per device id, kept in memory.
    ///
    /// Deliberately not part of state.json: `save()` rewrites the whole file, so
    /// persisting a sample on every 30 s pass would turn idle refreshes into a
    /// disk write each (docs/charging-detection.md §10.7 flags the cost as
    /// unevaluated). The consequence is honest and visible: after a restart the
    /// curve starts empty and the UI says there is not enough data yet, instead
    /// of drawing a line the app never measured.
    samples: BTreeMap<String, Samples>,
    /// The live power machine per device id.
    ///
    /// [Device::power] is the persisted verdict; this is the hysteresis memory
    /// behind it — how long a new verdict has been seen, and whether the device
    /// was ever on power. It has to survive between passes or the two-condition
    /// gates in [crate::power] could never be satisfied; it is not persisted
    /// because a restart may honestly forget and re-earn it.
    watches: BTreeMap<String, Watch>,

    /// One entry per device: its day records, oldest first (see [DayPoint]).
    history: BTreeMap<String, Vec<DayPoint>>,
    /// A day record changed since the last save, so a periodic flush will keep
    /// it. Without this flag the next pass would see an unchanged record (it was
    /// already updated in memory) and the day would never reach disk.
    history_dirty: bool,
    /// When the day records were last written, for the flush rate limit.
    history_saved_at: u64,
    /// Per-device five-minute buckets covering at most the last 48 hours,
    /// oldest first. Only accepted, strictly newer real measurements enter.
    history48: BTreeMap<String, Vec<History48Point>>,
    /// The single presence memory per device (misses, answer/measure clocks,
    /// connecting/asleep). Never persisted; Device keeps the persisted flags.
    presence: BTreeMap<String, PresenceMemory>,
    /// The projected level last handed to the UI per device. Ephemeral: it only
    /// exists so a charge tick can say "the estimate moved" instead of repainting
    /// the band every time the watchdog wakes up.
    charge_shown: BTreeMap<String, i32>,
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
            samples: BTreeMap::new(),
            history: BTreeMap::new(),
            history48: BTreeMap::new(),
            history_dirty: false,
            history_saved_at: 0,
            watches: BTreeMap::new(),
            presence: BTreeMap::new(),
            charge_shown: BTreeMap::new(),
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
        self.history.clear();
        self.history48.clear();
        self.history_dirty = false;
        self.history_saved_at = 0;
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
        let mut devices = match &state.devices {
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
        // `connecting` describes the link at this instant, not a fact to resume:
        // a state file written mid-transition must not make a restarted app claim
        // a link is still being built.
        for device in &mut devices {
            device.connecting = false;
        }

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

        let history = match &state.history {
            Some(value) => serde_json::from_value::<BTreeMap<String, Vec<DayPoint>>>(
                value.clone(),
            )
            .map_err(|error| VovError::StateInvalid {
                path: self.state_path.clone(),
                reason: format!("history: {error}"),
            })?,
            None => BTreeMap::new(),
        };

        let history48 = match &state.history48 {
            Some(value) => serde_json::from_value::<BTreeMap<String, Vec<History48Point>>>(
                value.clone(),
            )
            .map(sanitize_history48)
            .map_err(|error| VovError::StateInvalid {
                path: self.state_path.clone(),
                reason: format!("history48: {error}"),
            })?,
            None => BTreeMap::new(),
        };

        self.prefs = prefs;
        self.devices = devices;
        self.wizard = wizard;
        self.log = log;
        self.pet = pet;
        self.widget = widget;
        self.history = history;
        self.history48 = history48;
        self.history_dirty = false;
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
            history: if self.history.is_empty() {
                None
            } else {
                Some(
                    serde_json::to_value(&self.history)
                        .map_err(|error| VovError::Serialize(error.to_string()))?,
                )
            },
            history48: if self.history48.is_empty() {
                None
            } else {
                Some(
                    serde_json::to_value(&self.history48)
                        .map_err(|error| VovError::Serialize(error.to_string()))?,
                )
            },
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
                self.history_dirty = false;
                self.history_saved_at = now_millis().max(0) as u64;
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
            .map(|device| state_of(device, self.low_threshold_for(&device.id)))
    }

    /// Threshold for one device, including its stored override.
    fn low_threshold_for(&self, id: &str) -> i32 {
        self.prefs.low_threshold_for(id)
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

    /// The real curve for one device: buckets of measured samples, oldest first.
    ///
    /// Empty means "we have not measured this device twice yet" — the UI renders
    /// its 数据不足 state. There is no fallback series, because a fabricated one
    /// is exactly what this replaced.
    pub fn history(&self, id: &str, days: usize) -> Result<Vec<HistoryPoint>, VovError> {
        self.by_id(id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        Ok(self.history_of(id, days))
    }

    /// The fine-grained, last-48-hour series for one device, oldest first.
    /// Each point is a five-minute bucket with min/max/last, the newest real
    /// measurement time (`at`), sample count and observed power verdict. It is
    /// independent of the daily (`history`) series.
    pub fn history48(&self, id: &str) -> Result<Vec<History48Point>, VovError> {
        self.by_id(id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        Ok(self.history48.get(id).cloned().unwrap_or_default())
    }

    /// Like [Self::history_of], but ages are counted back from `today` instead
    /// of from the newest record. A device last seen three days ago must leave
    /// three empty slots on the right of the chart, not present its last day as
    /// "today".
    fn history_of_at(&self, id: &str, points: usize, today: i64) -> Vec<HistoryPoint> {
        let points = if points == 0 { 14 } else { points };
        if let Some(days) = self.history.get(id) {
            let mut out: Vec<HistoryPoint> = days
                .iter()
                .filter_map(|point| {
                    let age = today - point.day;
                    if age < 0 || age >= points as i64 {
                        return None;
                    }
                    Some(HistoryPoint {
                        day: age,
                        value: point.last,
                        min: point.min,
                        max: point.max,
                        samples: point.samples,
                    })
                })
                .collect();
            if !out.is_empty() {
                // Oldest (largest age) first, newest last, which is the order
                // every chart already draws in.
                out.sort_by(|left, right| right.day.cmp(&left.day));
                return out;
            }
        }
        match self.samples.get(id) {
            Some(ring) => rules::history(ring.as_slice(), points),
            None => Vec::new(),
        }
    }

    /// Minutes of runtime left at the learned pace, with the ring's freshest
    /// slope blended in when the ring covers enough time.
    ///
    /// This is the "N days H hours left" number's source. It is a forecast, not
    /// a measurement: the wording says 还可用, and it improves as the device
    /// teaches its own drain ([Device::drain], [Device::drain_samples]).
    pub fn runtime_minutes(&self, device: &Device) -> Option<i64> {
        let level = device.battery?;
        // A sleeping device still has a runtime: the forecast is built from its
        // last measured level and learned pace, and the row already says it is
        // asleep. Only a charger (a different question) has no runtime.
        if matches!(
            device.power,
            PowerState::Charging | PowerState::FullOnPower
        ) {
            return None;
        }
        let recent = self
            .samples
            .get(&device.id)
            .and_then(Samples::slope_per_hour);
        let learned = if device.drain.is_finite() && device.drain > 0.0 {
            Some(device.drain)
        } else {
            None
        };
        let rate = match (recent, learned) {
            (Some((recent, span)), Some(learned)) => {
                // A full ring is about an hour; even then it only earns half the
                // weight, because one gaming session is not the device's lifetime.
                let weight = (span / 2.5).clamp(0.0, 0.5);
                recent * weight + learned * (1.0 - weight)
            }
            (Some((recent, _)), None) => recent,
            (None, Some(learned)) => learned,
            (None, None) => 2.0,
        };
        Some((f64::from(level.clamp(0, 100)) / rate * 60.0).round().max(0.0) as i64)
    }

    fn history_of(&self, id: &str, points: usize) -> Vec<HistoryPoint> {
        let points = if points == 0 { 14 } else { points };
        // Day records first: they cover weeks, and each point carries the range
        // the device actually moved through that day. One recorded day is not a
        // curve yet, so a fresh install falls back to the hour-wide ring and the
        // UI can still show "not enough history" instead of a straight line.
        if let Some(days) = self.history.get(id) {
            if days.len() >= 2 {
                let mut sorted = days.clone();
                sorted.sort_by_key(|point| point.day);
                let newest = sorted.last().map(|point| point.day).unwrap_or(0);
                let start = sorted.len().saturating_sub(points);
                return sorted[start..]
                    .iter()
                    .map(|point| HistoryPoint {
                        day: newest - point.day,
                        value: point.last,
                        min: point.min,
                        max: point.max,
                        samples: point.samples,
                    })
                    .collect();
            }
        }
        match self.samples.get(id) {
            Some(ring) => rules::history(ring.as_slice(), points),
            None => Vec::new(),
        }
    }

    /// Fold one fresh, accepted real measurement into its five-minute bucket.
    /// A bucket aggregates multiple real readings; a repeated or older event
    /// timestamp (cache hit / sleep replay / late delivery) is ignored so it
    /// cannot refresh timestamps, counts or ranges. Returns true when stored
    /// data moved, which arms the periodic save.
    fn record_history48(
        &mut self,
        id: &str,
        event_ms: u64,
        level: i32,
        power: PowerState,
    ) -> bool {
        if event_ms == 0 {
            return false;
        }
        let level = level.clamp(0, 100);
        let bucket = event_ms - (event_ms % HISTORY48_BUCKET_MS);
        let list = self.history48.entry(id.to_string()).or_default();
        if let Some(last) = list.last_mut() {
            // Not a new measurement: ignore replays, identical timestamps and
            // anything older than the newest accepted sample.
            if event_ms <= last.at {
                return false;
            }
            if last.t == bucket {
                if level < last.min {
                    last.min = level;
                }
                if level > last.max {
                    last.max = level;
                }
                last.last = level;
                last.at = event_ms;
                last.power = power;
                last.samples = last.samples.saturating_add(1);
                return true;
            }
        }
        list.push(History48Point {
            t: bucket,
            at: event_ms,
            min: level,
            max: level,
            last: level,
            samples: 1,
            power,
        });
        let cutoff = bucket.saturating_sub(HISTORY48_WINDOW_MS);
        let mut drop_count = 0usize;
        while drop_count < list.len() && list[drop_count].t <= cutoff {
            drop_count += 1;
        }
        if drop_count > 0 {
            list.drain(0..drop_count);
        }
        if list.len() > HISTORY48_MAX_BUCKETS {
            let extra = list.len() - HISTORY48_MAX_BUCKETS;
            list.drain(0..extra);
        }
        true
    }

    /// Fold one measured level into its local day. Returns true when the record
    /// actually moved, which is what arms the next flush.
    fn record_day(&mut self, id: &str, now_ms: u64, level: i32) -> bool {
        let day = local_day_index(now_ms, self.utc_offset_minutes);
        let level = level.clamp(0, 100);
        let list = self.history.entry(id.to_string()).or_default();
        if let Some(last) = list.last_mut() {
            if last.day == day {
                let mut moved = last.last != level;
                if level < last.min {
                    last.min = level;
                    moved = true;
                }
                if level > last.max {
                    last.max = level;
                    moved = true;
                }
                last.last = level;
                last.samples = last.samples.saturating_add(1);
                return moved;
            }
            if day < last.day {
                // The clock moved backwards (a manual change or a DST edge):
                // fold into the newest row instead of writing an out-of-order day.
                let mut moved = last.last != level;
                if level < last.min {
                    last.min = level;
                    moved = true;
                }
                if level > last.max {
                    last.max = level;
                    moved = true;
                }
                last.last = level;
                last.samples = last.samples.saturating_add(1);
                return moved;
            }
        }
        list.push(DayPoint {
            day,
            min: level,
            max: level,
            last: level,
            samples: 1,
            standby_ms: 0,
        });
        if list.len() > HISTORY_DAYS {
            let cut = list.len() - HISTORY_DAYS;
            list.drain(0..cut);
        }
        true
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

    /// Set one device's low-battery override (5..=50), or pass None to remove
    /// it. Rejecting an unknown device keeps stale ids out of the pref map.
    pub fn set_low_threshold(&mut self, id: &str, threshold: Option<i64>) -> Result<(), VovError> {
        if self.by_id(id).is_none() {
            return Err(VovError::DeviceNotFound(id.to_string()));
        }
        if let Some(value) = threshold {
            let valid = (crate::prefs::LOW_THRESHOLD_MIN..=crate::prefs::LOW_THRESHOLD_MAX)
                .contains(&value);
            if !valid {
                return Err(VovError::InvalidPref {
                    key: "lowThresholds".into(),
                    reason: "threshold must be an integer from 5 to 50".into(),
                });
            }
        }
        self.prefs.set_low_threshold_override(id, threshold)?;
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
        /* Pinning is the panel's "lock to the top" and it has no cap: the owner
           asked for unlimited stacking, newest above the previous one. The old
           loop unpinned the oldest beyond MAX_TASKBAR_SLOTS, which silently took
           a row off the top while the user was adding another. */
        let next_seq = self
            .devices
            .iter()
            .map(|device| device.pin_seq)
            .max()
            .unwrap_or(0)
            + 1;
        self.devices[index].pinned = on;
        self.devices[index].pin_seq = if on { next_seq } else { 0 };
        let name = self.devices[index].name.clone();
        self.push_named_log("pin", "devPinned", &name, on)?;
        self.changed()
    }

    /// Put the device rows in the order the user dragged them into.
    ///
    /// The ids that are named come first, in that order. Rows the caller did not
    /// mention keep their relative order and follow them, so a partial list from
    /// a filtered panel cannot drop or shuffle the rest. Unknown ids are ignored,
    /// and a repeated id only counts once. The order is the display order and
    /// nothing else: pinning still decides the 桌面 tab, the slot cap and the
    /// featured filter, but no longer decides where a row appears.
    pub fn reorder(&mut self, ids: &[String]) -> Result<(), VovError> {
        let mut ordered: Vec<Device> = Vec::with_capacity(self.devices.len());
        let mut taken = vec![false; self.devices.len()];
        for id in ids {
            if let Some(position) = self.devices.iter().position(|device| &device.id == id) {
                if !taken[position] {
                    taken[position] = true;
                    ordered.push(self.devices[position].clone());
                }
            }
        }
        for (position, device) in self.devices.iter().enumerate() {
            if !taken[position] {
                ordered.push(device.clone());
            }
        }
        let unchanged = ordered.len() == self.devices.len()
            && ordered
                .iter()
                .zip(self.devices.iter())
                .all(|(next, current)| next.id == current.id);
        if unchanged {
            return Ok(());
        }
        // save() serializes the Vec as it stands, so this is the whole write.
        self.devices = ordered;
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
            "widget" => self.devices[index].widget_show = on,
            other => {
                return Err(VovError::InvalidData(format!(
                    "surface must be chip | tray | widget, got {other}"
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

    /// Turn the per-device tray icon off (or on) for every row in one write.
    ///
    /// Used by the one-time migration that stops VOV from registering four
    /// identical "Void Of Voltage" notifiers in Windows' tray settings. The
    /// per-device switch keeps working afterwards; this only sets the default
    /// once, for a table written before that default existed.
    pub fn set_all_tray_show(&mut self, on: bool) -> Result<bool, VovError> {
        let mut changed = false;
        for device in self.devices.iter_mut() {
            if device.tray_show != on {
                device.tray_show = on;
                changed = true;
            }
        }
        if changed {
            self.changed()?;
        }
        Ok(changed)
    }

    pub fn forget(&mut self, id: &str) -> Result<(), VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let name = self.devices[index].name.clone();
        self.devices.remove(index);
        self.samples.remove(id);
        self.history48.remove(id);
        self.watches.remove(id);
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
        // A caller-supplied level is not a measurement, so it carries no
        // measurement timestamp: the cross-restart rise rule must not compare a
        // later reading against a number some preview wrote.
        self.devices[index].battery_at = 0;
        self.devices[index].seen = 0;
        self.changed()?;
        Ok(clamped)
    }

    /// Preview/adaptation writes: battery, charging, asleep, seen, trust, provider.
    /// Never accepts arbitrary JSON and never writes to a device.
    /// Give an existing row a newly-known brand.
    ///
    /// The brand is derived from the endpoint (VID/PID) and is not a user edit,
    /// so it cannot go through set_device (which intentionally rejects the
    /// field). Without this, a row created before a brand existed — the FlyDigi
    /// BS2 Pro before 0.8.0 — keeps saying "unknown" forever because a refresh
    /// only ever updates the reading.
    pub fn adopt_brand(&mut self, id: &str, brand: &str) -> Result<bool, VovError> {
        if !self.data.brands.contains_key(brand) {
            return Ok(false);
        }
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        if self.devices[index].brand == brand {
            return Ok(false);
        }
        let mut next = self.devices[index].clone();
        next.brand = brand.to_string();
        validate_devices(
            std::slice::from_ref(&next),
            &self.data.brands,
            &self.data.types,
        )
        .map_err(|error| VovError::InvalidData(error.to_string()))?;
        self.devices[index] = next;
        self.changed()?;
        Ok(true)
    }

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
                    // Same rule as [StateStore::set_battery]: a patched level is
                    // not a measurement and may not keep the timestamp.
                    next.battery_at = 0;
                }
                "charging" => {
                    next.charging = value.as_bool().ok_or_else(|| {
                        VovError::InvalidData("charging must be a boolean".into())
                    })?;
                    // Keep the two in step without inventing a negative: a
                    // caller that says "it is charging" also earns `Charging`,
                    // while "not charging" may only withdraw the claim, never
                    // assert it (that is the whole point of `Unknown`).
                    next.power = if next.charging {
                        PowerState::Charging
                    } else {
                        PowerState::Unknown
                    };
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
        let edited_power = object.contains_key("charging");
        validate_devices(
            std::slice::from_ref(&next),
            &self.data.brands,
            &self.data.types,
        )
        .map_err(|error| VovError::InvalidData(error.to_string()))?;
        self.devices[index] = next;
        if edited_power {
            // A hand-edited verdict must not be overwritten by the machine's
            // memory of the one it had before the edit: forget the streak and
            // re-seed from the row on the next pass.
            self.watches.remove(id);
        }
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

    /// Record one alert for a device row and return it.
    pub fn notify(
        &mut self,
        kind: &str,
        device_id: Option<&str>,
    ) -> Result<Notification, VovError> {
        let (name, level) = match device_id {
            Some(id) => {
                let device = self
                    .by_id(id)
                    .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
                (
                    Some((device.name.zh.clone(), device.name.en.clone())),
                    device.battery,
                )
            }
            None => (None, None),
        };
        self.record_notification(
            kind,
            device_id,
            name.as_ref().map(|(zh, en)| (zh.as_str(), en.as_str())),
            level,
        )
    }

    /// Record one alert with an explicit name and level.
    ///
    /// The notification self-test needs a plausible sentence on a machine with no
    /// device attached, and the text builders must not need a row to exist. This
    /// is that entry point; [Self::notify] is the device-row wrapper.
    pub fn record_notification(
        &mut self,
        kind: &str,
        device_id: Option<&str>,
        name: Option<(&str, &str)>,
        level: Option<i32>,
    ) -> Result<Notification, VovError> {
        let lang = self.prefs.lang();
        let text = alert_text(&self.data.i18n, kind, name, level)?;
        let muted = in_dnd(&self.prefs, self.local_minutes());
        let notification = Notification {
            id: format!("n{}{}", now_millis(), self.notifs.len()),
            kind: kind.to_string(),
            title: text.title(lang).to_string(),
            body: text.body(lang).to_string(),
            t: now_millis(),
            muted,
            dev: device_id.map(|id| id.to_string()),
        };
        self.notifs.insert(0, notification.clone());
        self.notifs.truncate(NOTIFICATION_CAP);
        self.push_log("notify", &text.title_zh, &text.title_en);
        self.changed()?;
        Ok(notification)
    }

    /// Compatibility translation of the old pass description into the unified
    /// contract. Runtime readers call [StateStore::apply_sample] directly; this
    /// wrapper stays for existing callers/tests and derives the estimated case
    /// separately (an estimate is never a hardware sample).
    pub fn apply_reading(
        &mut self,
        id: &str,
        update: &ReadingUpdate,
    ) -> Result<Applied, VovError> {
        if !update.measured {
            return self.apply_estimate(id, update);
        }
        let sample = if !update.online {
            Sample::miss(update.now_ms, update.transport, update.trust, update.provider)
        } else if update.battery.is_some() || update.charge_flag.is_some() {
            let level = update.battery.map(|value| value.clamp(0, 100) as u8);
            Sample::verdict(
                level,
                update.charge_flag,
                update.now_ms,
                update.now_ms,
                update.transport,
                update.trust,
                update.provider,
            )
        } else {
            Sample::alive(
                update.now_ms,
                update.now_ms,
                update.transport,
                update.trust,
                update.provider,
            )
        };
        self.apply_sample(id, &sample, update.now_ms)
    }

    /// Derived levels (the wizard's runtime estimate) are not hardware samples:
    /// they set the row's level and drop its measurement timestamp, and never
    /// touch presence, the sample ring, charging evidence or the power machine.
    fn apply_estimate(&mut self, id: &str, update: &ReadingUpdate) -> Result<Applied, VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let previous_power = self.devices[index].power;
        let clamped = update.battery.map(|value| value.clamp(0, 100));
        let level = clamped.or(self.devices[index].battery);
        let next_trust = Self::trusted(update.trust)?;
        if clamped.is_some() {
            self.devices[index].battery_at = 0;
        }
        let current = &self.devices[index];
        let changed = current.battery != level
            || current.trust != next_trust
            || (!update.provider.trim().is_empty() && current.provider != update.provider);
        if changed {
            let device = &mut self.devices[index];
            device.battery = level;
            device.trust = next_trust;
            if !update.provider.trim().is_empty() {
                device.provider = update.provider.to_string();
            }
            device.seen = 0;
            self.changed()?;
        }
        Ok(Applied {
            changed,
            read: false,
            power: previous_power,
            previous_power,
        })
    }

    /// The only hardware-sample write entry.
    ///
    /// Order: validate contract → pure presence step → only an accepted fresh
    /// Verdict updates the ring/trend/battery timestamps and charge evidence →
    /// only Verdict and Miss call the power machine → presence transitions
    /// downgrade stale charge claims → session projection/learning → persist if
    /// something visible moved. now_ms is the current time used for ages and
    /// timeout migrations; the sample carries its own polled/sampled timestamps.
    pub fn apply_sample(
        &mut self,
        id: &str,
        sample: &Sample,
        now_ms: u64,
    ) -> Result<Applied, VovError> {
        sample
            .validate()
            .map_err(|error| VovError::InvalidData(error.to_string()))?;
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let next_trust = Self::trusted(&sample.trust)?;
        let previous_power = self.devices[index].power;
        let was_asleep = self.devices[index].asleep;
        let policy = PresencePolicy::for_device(sample.transport, &self.devices[index].device_type);
        let memory = self
            .presence
            .get(id)
            .copied()
            .unwrap_or_else(|| self.seed_presence(id, index, now_ms));
        let mut memory = memory;
        let was_unreachable = memory.unreachable;
        memory.has_level = self.devices[index].battery.is_some();
        let (memory, effect) = if sample.status == SampleStatus::Deferred {
            sampling::step(
                memory,
                PresenceInput::Tick { at_ms: now_ms },
                now_ms,
                &policy,
            )
        } else {
            sampling::step(memory, PresenceInput::Sample(sample), now_ms, &policy)
        };
        self.presence.insert(id.to_string(), memory);

        let accepted = effect.accepted_verdict;
        let alive = sample.status == SampleStatus::Alive && effect.answered;
        let missed = sample.status == SampleStatus::Miss;
        let deferred = sample.status == SampleStatus::Deferred;
        let stale_verdict = sample.status == SampleStatus::Verdict && !accepted;
        let asleep_now = memory.asleep;
        let connecting_now = memory.connecting;

        let clamped = if accepted {
            sample.battery.map(|value| value as i32)
        } else {
            None
        };
        let charge_flag = if accepted { sample.charge } else { None };
        let event_ms = if accepted {
            sample.sampled_at_ms.unwrap_or(now_ms)
        } else {
            now_ms
        };
        let level = clamped.or(self.devices[index].battery);

        // 1. The ring/day history accepts only a fresh, in-order Verdict, at its
        //    own sampling time. A late prefetch keeps the time it was read.
        if let Some(level_value) = clamped {
            self.samples
                .entry(id.to_string())
                .or_default()
                .push(event_ms, level_value as u8);
            if self.record_day(id, event_ms, level_value) {
                self.history_dirty = true;
            }
            if self.history_dirty
                && now_ms.saturating_sub(self.history_saved_at) >= HISTORY_SAVE_MS
            {
                self.save()?;
            }
        }

        // 1b. Cross-restart trend evidence follows the same accepted event time.
        let before_level = self.devices[index].battery;
        let before_at = self.devices[index].battery_at;
        let mut rise_at = self.devices[index].rise_at;
        if let Some(level_value) = clamped {
            if samples::is_rise(before_level, before_at, event_ms, level_value) {
                rise_at = event_ms;
            }
            let device = &mut self.devices[index];
            device.battery_at = event_ms;
            device.rise_at = rise_at;
        }

        // 2. The power machine: Verdict supplies a real answer; Miss is the only
        //    absence it hears. Alive/Deferred never fabricate charge evidence.
        let alive_charge_stale = alive
            && matches!(
                self.devices[index].power,
                PowerState::Charging | PowerState::FullOnPower
            )
            && memory.last_verdict_ms > 0
            && now_ms.saturating_sub(memory.last_verdict_ms) >= power::CHARGE_STALE_MS;
        let downgrade = effect.entered_connecting
            || effect.entered_asleep
            || effect.entered_unreachable
            || alive_charge_stale;
        let mut next_power = if accepted || missed {
            let previous = *self
                .watches
                .entry(id.to_string())
                .or_insert_with(|| Watch::starting_at(self.devices[index].power, event_ms));
            let signals = if accepted {
                Signals {
                    online: true,
                    charge_flag,
                    level: clamped.map(|value| value as u8),
                    trend: Some(samples::trend_with_rise(
                        self.samples
                            .get(id)
                            .map(Samples::trend)
                            .unwrap_or(Trend::Unknown),
                        rise_at,
                        event_ms,
                    )),
                    ac: None,
                    transport: sample.transport,
                }
            } else {
                Signals::offline(sample.transport)
            };
            let watch = power::resolve(previous, signals, event_ms);
            self.watches.insert(id.to_string(), watch);
            watch.state()
        } else {
            self.devices[index].power
        };
        if downgrade {
            // Old evidence is downgraded with presence: a sleeping/connecting row
            // may not keep an old charging claim or an active projection session.
            next_power = PowerState::Unknown;
            self.watches.remove(id);
            self.charge_shown.remove(id);
        }
        let next_charging = next_power.is_charging();

        // 2b/2c. Charge sessions and learning, only from accepted measurements.
        let was_on_power = matches!(
            self.devices[index].power,
            PowerState::Charging | PowerState::FullOnPower
        );
        let now_on_power = matches!(next_power, PowerState::Charging | PowerState::FullOnPower);
        let previous_level = self.devices[index].battery;
        let mut power_since = self.devices[index].power_since;
        let mut charge_start = self.devices[index].charge_start;
        let mut charge_entry = self.devices[index].charge_entry;
        let mut charge_rate = self.devices[index].charge_rate;
        let mut charge_samples = self.devices[index].charge_samples;
        let mut drain_samples = self.devices[index].drain_samples;
        let mut drain = self.devices[index].drain;
        let mut sleep_drain = self.devices[index].sleep_drain;
        let mut sleep_samples = self.devices[index].sleep_samples;
        let mut sleep_since = self.devices[index].sleep_since;
        let mut sleep_last_ms = self.devices[index].sleep_last_ms;
        let mut sleep_last_drop = self.devices[index].sleep_last_drop;
        let mut power_off_at = self.devices[index].power_off_at;
        if was_on_power && !now_on_power {
            power_off_at = event_ms;
        }
        // The standby window is measured from the moment the presence state
        // really entered sleep (or, for rows written before sleepSince existed,
        // from the last accepted reading) to the first fresh reading after
        // waking. It is stored even when the level did not move: "slept 6 h 12 m,
        // lost 0%" is a real measurement, not the same thing as "never slept".
        let sleep_started = if sleep_since > 0 { sleep_since } else { before_at };
        let waking = !asleep_now && (was_asleep || sleep_since > 0);
        let sleep_minutes = if waking && sleep_started > 0 && event_ms > sleep_started {
            (event_ms - sleep_started) as f64 / 60_000.0
        } else {
            0.0
        };
        if waking {
            if let Some(level_now) = clamped {
                if sleep_started > 0 && event_ms > sleep_started {
                    sleep_last_ms = event_ms - sleep_started;
                    sleep_last_drop = before_level
                        .map(|from| (from - level_now).max(0))
                        .unwrap_or(0);
                    // Bank the part of this completed sleep window that falls on
                    // the local day the device woke in. A window crossing midnight
                    // only adds today's slice; the snapshot already showed that
                    // slice live while the device was still asleep.
                    let day_now = local_day_index(event_ms, self.utc_offset_minutes);
                    let day_start = local_day_start_ms(day_now, self.utc_offset_minutes);
                    let from = sleep_started.max(day_start);
                    if event_ms > from {
                        let mut banked = false;
                        if let Some(list) = self.history.get_mut(id) {
                            if let Some(point) = list.iter_mut().rev().find(|point| point.day == day_now) {
                                point.standby_ms = point.standby_ms.saturating_add(event_ms - from);
                                banked = true;
                            }
                        }
                        if banked {
                            self.history_dirty = true;
                        }
                    }
                }
            }
            sleep_since = 0;
        } else if asleep_now && !was_asleep && sleep_since == 0 {
            sleep_since = now_ms.max(1);
        }
        if let Some(level_value) = clamped {
            if let Some(from) = before_level.filter(|_| before_at > 0) {
                let minutes = event_ms.saturating_sub(before_at) as f64 / 60_000.0;
                if level_value > from && now_on_power && was_on_power {
                    if let Some(learned) = charge::scale_for_session(from, level_value, minutes) {
                        charge_rate = charge::blend_scale(charge_rate, learned);
                        charge_samples = charge_samples.saturating_add(1);
                    }
                } else if level_value < from
                    && !now_on_power
                    && !was_on_power
                    && (power_off_at == 0 || before_at >= power_off_at)
                {
                    if was_asleep {
                        let standby_minutes = if sleep_minutes >= 1.0 { sleep_minutes } else { minutes };
                        if let Some(learned) = curve::drain_per_hour(from, level_value, standby_minutes) {
                            sleep_drain = curve::blend_drain(sleep_drain, learned);
                            sleep_samples = sleep_samples.saturating_add(1);
                        }
                    } else if previous_power != PowerState::Offline {
                        if let Some(learned) = curve::drain_per_hour(from, level_value, minutes) {
                            drain = curve::blend_drain(drain, learned);
                            drain_samples = drain_samples.saturating_add(1);
                        }
                    }
                }
            }
        }
        if now_on_power && (!was_on_power || power_since == 0) {
            power_since = event_ms;
            charge_start = event_ms;
            charge_entry = previous_level.unwrap_or(0);
        } else if now_on_power && accepted && clamped.is_some() {
            power_since = event_ms;
        }
        if !now_on_power {
            if charge_start > 0 && charge_entry > 0 {
                if let Some(exit) = clamped {
                    let minutes = event_ms.saturating_sub(charge_start) as f64 / 60_000.0;
                    if let Some(learned) = charge::scale_for_session(charge_entry, exit, minutes) {
                        charge_rate = charge::blend_scale(charge_rate, learned);
                    }
                }
            }
            power_since = 0;
            charge_start = 0;
            charge_entry = 0;
        }

        // Fine-grained history uses the same accepted, in-order real verdict
        // as the daily record, but its own replay guard rejects repeated events.
        if accepted {
            if let Some(level_value) = clamped {
                if self.record_history48(id, event_ms, level_value, next_power) {
                    self.history_dirty = true;
                }
            }
        }
        let apply_identity = accepted || (missed && !deferred && !stale_verdict);
        let trust_now = if apply_identity {
            next_trust
        } else {
            self.devices[index].trust.clone()
        };
        let unreachable_changed = memory.unreachable != was_unreachable;
        let current = &self.devices[index];
        let changed = unreachable_changed
            || current.battery != level
            || current.charging != next_charging
            || current.power != next_power
            || current.asleep != asleep_now
            || current.connecting != connecting_now
            || current.trust != trust_now
            || current.power_since != power_since
            || current.charge_start != charge_start
            || current.charge_entry != charge_entry
            || current.charge_rate != charge_rate
            || current.charge_samples != charge_samples
            || current.drain_samples != drain_samples
            || current.drain != drain
            || current.sleep_drain != sleep_drain
            || current.sleep_samples != sleep_samples
            || current.sleep_since != sleep_since
            || current.sleep_last_ms != sleep_last_ms
            || current.sleep_last_drop != sleep_last_drop
            || current.power_off_at != power_off_at
            || (apply_identity
                && !sample.provider.trim().is_empty()
                && current.provider != sample.provider);
        if changed {
            let device = &mut self.devices[index];
            device.battery = level;
            device.charging = next_charging;
            device.power = next_power;
            device.asleep = asleep_now;
            device.connecting = connecting_now;
            device.trust = trust_now;
            device.power_since = power_since;
            device.charge_start = charge_start;
            device.charge_entry = charge_entry;
            device.charge_rate = charge_rate;
            device.charge_samples = charge_samples;
            device.drain_samples = drain_samples;
            device.drain = drain;
            device.sleep_drain = sleep_drain;
            device.sleep_samples = sleep_samples;
            device.sleep_since = sleep_since;
            device.sleep_last_ms = sleep_last_ms;
            device.sleep_last_drop = sleep_last_drop;
            device.power_off_at = power_off_at;
            if apply_identity && !sample.provider.trim().is_empty() {
                device.provider = sample.provider.clone();
            }
            device.seen = 0;
            self.changed()?;
        }
        // The visible row may not have moved on a routine 30 s read, so flush
        // the short history on the same five-minute budget as the daily one.
        if self.history_dirty
            && now_ms.saturating_sub(self.history_saved_at) >= HISTORY_SAVE_MS
        {
            self.save()?;
        }
        Ok(Applied {
            changed,
            read: accepted,
            power: next_power,
            previous_power,
        })
    }

    /// First presence memory for a row in this process, derived only from state
    /// the row already persisted plus the live power watch's last answer.
    fn seed_presence(&self, id: &str, index: usize, now_ms: u64) -> PresenceMemory {
        let device = &self.devices[index];
        let watch_answer = self
            .watches
            .get(id)
            .map(|watch| watch.last_answer_ms())
            .unwrap_or(0);
        PresenceMemory {
            misses: 0,
            last_attempt_ms: 0,
            last_answer_ms: watch_answer.max(device.battery_at),
            last_measured_ms: device.battery_at,
            last_verdict_ms: watch_answer.max(device.battery_at),
            connecting: device.connecting,
            asleep: device.asleep,
            unreachable: false,
            last_fail_unreachable: false,
            connecting_since_ms: if device.connecting { now_ms } else { 0 },
            last_active_ms: 0,
            has_level: device.battery.is_some(),
        }
    }

    /// Record real per-device input activity (Raw Input) for this row. It never
    /// invents a reading and never makes a row online; when the row was asleep it
    /// enters the transitional "connecting" state (keeping the last real level and
    /// timestamp) so the watcher can immediately re-read a fresh verdict.
    /// Returns true when the visible state changed and must be persisted/emitted.
    pub fn note_activity(&mut self, id: &str, at_ms: u64) -> Result<bool, VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let transport = Transport::from_conn(&self.devices[index].conn, true);
        let policy = PresencePolicy::for_device(transport, &self.devices[index].device_type);
        let memory = self
            .presence
            .get(id)
            .copied()
            .unwrap_or_else(|| self.seed_presence(id, index, at_ms));
        let (memory, effect) = sampling::step(
            memory,
            PresenceInput::Activity { at_ms },
            at_ms,
            &policy,
        );
        self.presence.insert(id.to_string(), memory);
        if !effect.entered_connecting {
            return Ok(false);
        }
        let device = &mut self.devices[index];
        device.connecting = true;
        device.asleep = false;
        device.charging = false;
        device.power = PowerState::Unknown;
        device.power_since = 0;
        device.charge_start = 0;
        device.charge_entry = 0;
        device.seen = 0;
        self.watches.remove(id);
        self.charge_shown.remove(id);
        self.changed()?;
        Ok(true)
    }

    fn trusted(trust: &str) -> Result<String, VovError> {
        if matches!(trust, "verified" | "documented" | "estimated" | "unknown") {
            Ok(trust.to_string())
        } else {
            Err(VovError::InvalidData(format!("unknown trust '{trust}'")))
        }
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
        if self.devices[index].asleep == asleep && !self.devices[index].connecting {
            return Ok(false);
        }
        self.devices[index].asleep = asleep;
        self.devices[index].connecting = false;
        let memory = self.presence.entry(id.to_string()).or_default();
        memory.asleep = asleep;
        memory.connecting = false;
        memory.has_level = self.devices[index].battery.is_some();
        self.changed()?;
        Ok(true)
    }

    /// 蓝牙键盘暂时读不到新鲜的厂商帧、但还不能断定它已休眠：显示「正在连接」，
    /// 不再在「已休眠」和「在线」之间来回跳。保留最后电量，清掉旧充电闪电。
    pub fn mark_bluetooth_connecting(&mut self, id: &str) -> Result<bool, VovError> {
        let Some(index) = self.devices.iter().position(|device| device.id == id) else {
            return Ok(false);
        };
        let device = &mut self.devices[index];
        let changed = !device.connecting
            || device.asleep
            || device.charging
            || device.power != PowerState::Unknown
            || device.power_since != 0
            || device.charge_start != 0
            || device.charge_entry != 0;
        if !changed {
            return Ok(false);
        }
        device.connecting = true;
        device.asleep = false;
        device.charging = false;
        device.power = PowerState::Unknown;
        device.power_since = 0;
        device.charge_start = 0;
        device.charge_entry = 0;
        device.seen = 0;
        self.watches.remove(id);
        self.charge_shown.remove(id);
        let memory = self.presence.entry(id.to_string()).or_default();
        memory.connecting = true;
        memory.asleep = false;
        memory.unreachable = false;
        memory.misses = 0;
        memory.last_attempt_ms = 0;
        self.changed()?;
        Ok(true)
    }

    /// 蓝牙外设未激活（GATT 只剩全零心跳帧）时，把它标成「已休眠」，但**保留最后
    /// 一次真实电量**——任务栏电量区对休眠设备的约定是：照常显示（变暗 + 空心环），
    /// 固定过的设备不能因为睡着了就从任务栏消失。只清掉充电位、供电会话与状态机
    /// 记忆，避免旧电量 + 闪电继续冒充实时充电；任何一次真实厂商帧到达都会立即
    /// 把电量与充电位刷新回来。
    pub fn mark_bluetooth_inactive(&mut self, id: &str) -> Result<bool, VovError> {
        let Some(index) = self.devices.iter().position(|device| device.id == id) else {
            return Ok(false);
        };
        // 自愈：上一版错误地把电量清成了 None。若当天历史里还留着最后一条真实读数，
        // 用它恢复「上一次测到的电量」，这样升级后休眠芯片立刻回来（开机读到的真值
        // 到了照样覆盖它）。
        let recovered = if self.devices[index].battery.is_none() {
            self.history
                .get(id)
                .and_then(|days| days.last())
                .map(|point| point.last)
                .filter(|value| (1..=100).contains(value))
        } else {
            None
        };
        let device = &mut self.devices[index];
        let changed = device.charging
            || device.power != PowerState::Unknown
            || !device.asleep
            || device.connecting
            || device.power_since != 0
            || device.charge_start != 0
            || device.charge_entry != 0
            || recovered.is_some();
        if !changed {
            return Ok(false);
        }
        if let Some(level) = recovered {
            device.battery = Some(level);
            device.battery_at = crate::rules::now_millis().max(1) as u64;
        }
        // 保留 device.battery / battery_at / rise_at 作为「上次真实读数」，
        // 界面据 asleep 显示「已休眠 · 最后电量」。只撤销充电结论与供电会话。
        device.charging = false;
        device.power = PowerState::Unknown;
        device.asleep = true;
        device.connecting = false;
        device.power_since = 0;
        device.charge_start = 0;
        device.charge_entry = 0;
        device.seen = 0;
        self.watches.remove(id);
        self.charge_shown.remove(id);
        let memory = self.presence.entry(id.to_string()).or_default();
        memory.connecting = false;
        memory.asleep = true;
        memory.unreachable = false;
        memory.misses = 0;
        memory.last_attempt_ms = 0;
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
        // A removed row must not leave its history behind: a later device that
        // happens to reuse the id would inherit samples it never measured.
        let live: std::collections::BTreeSet<&str> =
            self.devices.iter().map(|device| device.id.as_str()).collect();
        self.samples.retain(|id, _| live.contains(id.as_str()));
        self.history48.retain(|id, _| live.contains(id.as_str()));
        self.watches.retain(|id, _| live.contains(id.as_str()));
        self.presence.retain(|id, _| live.contains(id.as_str()));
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

    /// 链路可能换了（2.4G ↔ 有线 ↔ 蓝牙），表里那行的 conn / bt 标签要跟着改。
    /// 不改 id：这是同一台设备，任务栏上必须是同一行。
    pub fn set_conn_label(&mut self, id: &str, conn: &str, bt: &str) -> Result<bool, VovError> {
        let Some(device) = self.devices.iter_mut().find(|device| device.id == id) else {
            return Ok(false);
        };
        if device.conn == conn && device.bt == bt {
            return Ok(false);
        }
        device.conn = conn.to_string();
        device.bt = bt.to_string();
        self.changed()?;
        Ok(true)
    }

    /// Mark a row as USB-powered-only (no battery channel) or clear that mark
    /// when its transport/capability changes. Only discovery calls this; a real
    /// battery reading always keeps the ordinary percentage path.
    pub fn set_wired_only(&mut self, id: &str, wired: bool) -> Result<bool, VovError> {
        let Some(device) = self.devices.iter_mut().find(|device| device.id == id) else {
            return Ok(false);
        };
        if device.wired_only == wired {
            return Ok(false);
        }
        device.wired_only = wired;
        self.changed()?;
        Ok(true)
    }

    /// Remove one row. Used to retire a Bluetooth copy that the scan merge has
    /// folded into the receiver row: leaving it would put a second, identical
    /// chip on the band for one physical device.
    pub fn remove_device(&mut self, id: &str) -> Result<bool, VovError> {
        let before = self.devices.len();
        self.devices.retain(|device| device.id != id);
        if self.devices.len() == before {
            return Ok(false);
        }
        self.samples.remove(id);
        self.history48.remove(id);
        self.watches.remove(id);
        self.presence.remove(id);
        self.charge_shown.remove(id);
        self.changed()?;
        Ok(true)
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
            let state = state_of(device, self.low_threshold_for(&device.id));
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

/// 是否属于「充电时读不到电量、只能投影」的那类设备。
///
/// 目前只有西伯利亚 T7 GT：它在底座上只回链路断开 + 在供电，没有电量字节。
/// 其余设备（包括 ROG 夜魔 X 蓝牙键盘）都会在充电时继续报真实电量，
/// 它们的数字只能来自测量，不能来自曲线推算。
fn device_reports_no_level_while_charging(device: &Device) -> bool {
    device.provider.to_ascii_lowercase().contains("xiberia") || device.id.contains("36f9")
}

    /// The level a charging row should show, given the curve and the time that
    /// passed since its last real measurement.
    ///
    /// Returns None when the row is not on power, has no measured anchor, or the
    /// anchor is fresh: a device that still answers must keep its own number.
    pub fn projection(&self, device: &Device, now_ms: u64) -> Option<ChargeProjection> {
        let entry = device.battery?;
        if !matches!(
            device.power,
            PowerState::Charging | PowerState::FullOnPower
        ) {
            return None;
        }
        // 只有「边充电边报不出电量」的设备才需要曲线投影：目前是 XIBERIA T7 GT
        // 底座（链路被底座拉断，回包不带电量）。ROG 蓝牙键盘会持续报真实电量；
        // 以前对键盘也套 2%/分钟的曲线，官方还是 77% 时 VOV 已在 2 分钟后写成
        // 「≈83%」，真读数一到又跳回 77/78（用户 2026-12-14 实测）。能测量的
        // 设备永远不该被估算覆盖。
        if !Self::device_reports_no_level_while_charging(device) {
            return None;
        }
        if device.power_since == 0 || device.charge_entry <= 0 || device.battery_at == 0 {
            return None;
        }
        // While a level is fresh it is the truth; the projection only covers the
        // silence after the charger took the device off its radio.
        if now_ms.saturating_sub(device.battery_at) < CHARGE_FRESH_MS {
            return None;
        }
        let elapsed_min = now_ms.saturating_sub(device.power_since) as f64 / 60_000.0;
        if elapsed_min < CHARGE_MIN_ELAPSED_MIN {
            return None;
        }
        let projected = charge::level_after(entry, elapsed_min, device.charge_rate);
        // 没有真实读数绝不把投影写成 100%：底座实测 94→100 要半个多小时，旧逻辑
        // 在二十来分钟就报「≈100%」，而底座仍在充电。投影最高 99%，100 只来自测量。
        let level = projected.min(100 - 1);
        if level <= entry {
            return None;
        }
        let minutes = charge::minutes_to_full(level, device.charge_rate).round() as i64;
        Some(ChargeProjection {
            level,
            minutes: minutes.max(0),
        })
    }

    /// Recompute every projection and report whether any visible number moved.
    ///
    /// Called by the reader's charge loop about once a minute. Without it the
    /// projection would only reach the UI on the next real reading, which is
    /// exactly what never happens while the headset is docked.
    pub fn charge_tick(&mut self, now_ms: u64) -> bool {
        let mut live: Vec<(String, i32)> = Vec::new();
        for device in &self.devices {
            if let Some(projection) = self.projection(device, now_ms) {
                live.push((device.id.clone(), projection.level));
            }
        }
        let ids: std::collections::BTreeSet<&str> =
            live.iter().map(|(id, _)| id.as_str()).collect();
        let before = self.charge_shown.len();
        self.charge_shown.retain(|id, _| ids.contains(id.as_str()));
        let mut changed = self.charge_shown.len() != before;
        for (id, level) in live {
            if self.charge_shown.get(&id) != Some(&level) {
                self.charge_shown.insert(id, level);
                changed = true;
            }
        }
        changed
    }

    /// True when the presence rule reached the lowest-priority unavailable
    /// state: the state/data channel itself could not be read past threshold.
    /// Connecting and asleep are deliberately not reported here.
    pub fn is_unreachable(&self, id: &str) -> bool {
        self.presence
            .get(id)
            .map(|memory| memory.unreachable && !memory.connecting && !memory.asleep)
            .unwrap_or(false)
    }

    pub fn snapshot(&self) -> Result<Snapshot, VovError> {
        self.snapshot_at(crate::rules::now_millis() as u64)
    }

    /// [StateStore::snapshot] against an explicit clock, so a test can stand at
    /// a chosen minute of a charge instead of waiting for the wall clock.
    pub fn snapshot_at(&self, now_ms: u64) -> Result<Snapshot, VovError> {
        let lang = self.prefs.lang();
        let today = local_day_index(now_ms, self.utc_offset_minutes);
        let day_start = local_day_start_ms(today, self.utc_offset_minutes);
        let mut devices = Vec::with_capacity(self.devices.len());
        for device in &self.devices {
            let banked_standby = self
                .history
                .get(&device.id)
                .and_then(|days| days.iter().rev().find(|point| point.day == today))
                .map(|point| point.standby_ms)
                .unwrap_or(0);
            let ongoing_standby = if device.asleep {
                let started = if device.sleep_since > 0 {
                    device.sleep_since
                } else {
                    device.battery_at
                };
                if started > 0 {
                    now_ms.saturating_sub(started.max(day_start))
                } else {
                    0
                }
            } else {
                0
            };
            let today_standby_ms = banked_standby
                .saturating_add(ongoing_standby)
                .min(now_ms.saturating_sub(day_start));
            let state = state_of(device, self.low_threshold_for(&device.id));
            let unreachable_channel = self.is_unreachable(&device.id);
            // 超过 30 分钟没有任何真实读数：它不是睡着了，是不在这条链路上。
            // 接收器的 FF AA 对「睡了」和「切走了」是同一句话，所以只能按时间
            // 给一个诚实的说法——并带上「多久以前读到的」，让用户自己判断。
            let unlinked = device.asleep
                && device.battery_at > 0
                && now_ms.saturating_sub(device.battery_at) >= unlinked_after_ms();
            // A docked headset answers "on power" and nothing else. While that
            // silence lasts, the row shows the curve's projection and says so;
            // the moment a real level arrives the projection disappears.
            let projection = self.projection(device, now_ms);
            let shown_level = projection.map(|item| item.level).or(device.battery);
            let pct = if state == DeviceState::Wired {
                "\u{221e}".to_string()
            } else {
                match shown_level {
                    Some(level) => level.to_string(),
                    None => UNKNOWN_PERCENT.to_string(),
                }
            };
            // A device that reports while charging gets the learned curve too,
            // not the shipped 12 %/h placeholder: the same model that projects a
            // silent dock now answers "full in N minutes" for every brand.
            let learned_charge = if projection.is_none()
                && matches!(
                    device.power,
                    PowerState::Charging | PowerState::FullOnPower
                )
            {
                shown_level.map(|level| {
                    charge::minutes_to_full(level, device.charge_rate)
                        .round()
                        .max(0.0) as i64
                })
            } else {
                None
            };
            let runtime = self.runtime_minutes(device);
            let remain = match (projection, learned_charge, runtime) {
                (Some(item), _, _) => Some(Remaining {
                    charging: true,
                    minutes: item.minutes,
                }),
                (None, Some(minutes), _) => Some(Remaining {
                    charging: true,
                    minutes,
                }),
                (None, None, Some(minutes)) => Some(Remaining {
                    charging: false,
                    minutes,
                }),
                (None, None, None) => remaining(device),
            };
            let remain_value = match remain {
                Some(item) if item.charging => {
                    let minutes = item.minutes.to_string();
                    self.data.i18n.t(lang, "toFull", &[("m", minutes.as_str())])?
                }
                Some(item) => rules::remain_text_minutes(&self.data.i18n, lang, item.minutes)?,
                None => String::new(),
            };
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
            // The power sentence is resolved here, not in the UI: the six keys
            // are part of the i18n contract and the shell has no business
            // knowing which one a state maps to.
            let power_key = device.power.power_key();
            let power_label = self.data.i18n.t(lang, power_key, &[])?;
            let mut view = DeviceView::new(
                device,
                state,
                state_label,
                pct,
                remain,
                remain_value,
                device.name.get(lang).to_string(),
                brand
                    .map(|item| item.get(lang).to_string())
                    .unwrap_or_default(),
                brand.map(|item| item.abbr.clone()).unwrap_or_default(),
                brand.map(|item| item.color.clone()).unwrap_or_default(),
                type_label,
                host_text,
                self.history_of_at(&device.id, 7, today),
                self.history_of_at(&device.id, 14, today),
            )
            .with_power(device.power, power_key, power_label);
            view.today_standby_ms = today_standby_ms;
            if unlinked {
                // 文案里带分钟数，和「约 {m} 分钟充满」同一套占位符机制。
                let minutes = (now_ms.saturating_sub(device.battery_at) / 60_000).max(1);
                let minutes_text = minutes.to_string();
                view.state = "unlinked".to_string();
                view.state_key = "stDisconnected".to_string();
                view.state_label = self
                    .data
                    .i18n
                    .t(lang, "stDisconnectedAgo", &[("m", minutes_text.as_str())])?;
            }
            // 蓝牙外设未激活时，界面与官方应用一样不再展示上次的电量和连接，
            // 只留「已休眠 · —」；按键唤醒后 GATT 帧一到会立即恢复真实读数。
            if device.battery.is_none() && device.conn == "bt" && !device.connecting {
                view.state = "asleep".to_string();
                view.state_key = "stAsleep".to_string();
                view.state_label = self.data.i18n.t(lang, "stAsleep", &[])?;
                view.remaining = None;
                view.remain_text = String::new();
            }
            if unreachable_channel {
                // Lowest-priority state: the read channel itself is unavailable
                // (not connected / read failed / timed out past threshold). Keep
                // the last real battery and when it was read; never show it online.
                let minutes = (now_ms.saturating_sub(device.battery_at) / 60_000) as i64;
                view.state = "unlinked".to_string();
                view.state_key = "stDisconnected".to_string();
                view.state_label = if device.battery.is_some() && device.battery_at > 0 && minutes >= 1 {
                    let minutes_text = minutes.to_string();
                    self.data
                        .i18n
                        .t(lang, "stDisconnectedAgo", &[("m", minutes_text.as_str())])?
                } else {
                    self.data.i18n.t(lang, "stDisconnected", &[])?
                };
                view.remaining = None;
                view.remain_text = String::new();
                view.standard = standard::classify(&standard::Evidence {
                    connected: false,
                    connecting: false,
                    asleep: false,
                    link_down: false,
                    battery: device.battery.map(|value| value.clamp(0, 100) as u8),
                    charge: None,
                    power: PowerState::Unknown,
                    transport: Transport::from_conn(&device.conn, true),
                    provider: device.provider.as_str(),
                    low_threshold: self.low_threshold_for(&device.id).clamp(0, 100) as u8,
                })
                .view(lang);
            }
            view.est = projection.is_some();
            view.est_minutes = projection.map(|item| item.minutes);
            if let Some(item) = projection {
                // The UI reads `battery` for the number, the ring and the tone.
                // Handing it the projection keeps every surface consistent; the
                // store's own row keeps the measured value untouched.
                view.device.battery = Some(item.level);
            }
            // The stats page's empty state is a progress report, not an excuse:
            // it needs to know how many days are already recorded.
            view.history_days = self.history.get(&device.id).map(Vec::len).unwrap_or(0);
            // The standard taxonomy is a translation of the row, computed once
            // here so the three skins cannot each invent their own sentence.
            view.standard = standard::classify(&standard::Evidence {
                connected: !device.asleep && device.power != PowerState::Offline,
                connecting: device.connecting,
                asleep: device.asleep,
                // XIBERIA is the one reader whose charge verdict is the receiver
                // link flag itself: link-down is "on the dock or the cable".
                link_down: device.provider.eq_ignore_ascii_case("xiberia")
                    && matches!(
                        device.power,
                        PowerState::Charging | PowerState::FullOnPower
                    ),
                battery: device
                    .battery
                    .map(|value| value.clamp(0, 100) as u8),
                charge: match device.power {
                    PowerState::Charging => Some(true),
                    PowerState::PoweredIdle => Some(false),
                    _ => None,
                },
                power: device.power,
                transport: Transport::from_conn(&device.conn, true),
                provider: device.provider.as_str(),
                low_threshold: self.low_threshold_for(&device.id).clamp(0, 100) as u8,
            })
            .view(lang);
            if unreachable_channel {
                // The unavailable state is lowest priority: its standard taxonomy
                // must be the disconnected code, not the normal online classification.
                view.standard = standard::classify(&standard::Evidence {
                    connected: false,
                    connecting: false,
                    asleep: false,
                    link_down: false,
                    battery: device.battery.map(|value| value.clamp(0, 100) as u8),
                    charge: None,
                    power: PowerState::Unknown,
                    transport: Transport::from_conn(&device.conn, true),
                    provider: device.provider.as_str(),
                    low_threshold: self.low_threshold_for(&device.id).clamp(0, 100) as u8,
                })
                .view(lang);
            }
            devices.push(view);
        }

        let app = AppInfo {
            name: self.data.i18n.t(lang, "appName", &[])?,
            short: "VOV".to_string(),
            brand_line: self.data.i18n.t(lang, "brandLine", &[])?,
            // The shell pins this through vov-core/build.rs; CARGO_PKG_VERSION
            // here is the domain crate and drifted from the app version.
            version: env!("VOV_APP_VERSION").to_string(),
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

#[cfg(test)]
mod reorder_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn open_temp() -> (StateStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vov-reorder-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("state.json");
        let mut store =
            StateStore::open_with_data(path.clone(), DataBundle::embedded().expect("embedded data"))
                .expect("open store");
        for id in ["m1", "k1", "h1", "g1"] {
            store.upsert_device(row(id)).expect("upsert row");
        }
        (store, path)
    }

    fn row(id: &str) -> Device {
        Device {
            id: id.to_string(),
            name: LocalizedText {
                zh: id.to_string(),
                en: id.to_string(),
            },
            brand: "rog".to_string(),
            device_type: "mouse".to_string(),
            conn: "rf".to_string(),
            bt: "2.4G".to_string(),
            battery: Some(88),
            charging: false,
            power: PowerState::Unknown,
            wired_only: false,
            battery_at: 0,
            rise_at: 0,
            asleep: false,
            connecting: false,
            pinned: false,
            pin_seq: 0,
            trust: "verified".to_string(),
            drain: 1.0,
            provider: "test".to_string(),
            vidpid: "0B05:1ACE".to_string(),
            seen: 0,
            hidden: false,
            host: String::new(),
            chip_show: true,
            tray_show: true,
            widget_show: true,
            power_since: 0,
            charge_start: 0,
            charge_entry: 0,
            charge_rate: 0.0,
            charge_samples: 0,
            drain_samples: 0,
            power_off_at: 0,
            sleep_drain: 0.0,
            sleep_samples: 0,
            sleep_since: 0,
            sleep_last_ms: 0,
            sleep_last_drop: 0,
        }
    }

    fn ids(store: &StateStore) -> Vec<String> {
        store
            .devices()
            .iter()
            .map(|device| device.id.clone())
            .collect()
    }

    #[test]
    fn named_ids_lead_and_the_rest_keep_their_order() {
        let (mut store, _path) = open_temp();
        let before = store.revisions();
        store
            .reorder(&["h1".to_string(), "missing".to_string(), "m1".to_string()])
            .expect("reorder");
        assert_eq!(ids(&store), ["h1", "m1", "k1", "g1"]);
        assert!(store.revisions() > before, "a real move is persisted");
    }

    #[test]
    fn an_unchanged_order_does_not_write() {
        let (mut store, _path) = open_temp();
        let before = store.revisions();
        let same = ids(&store);
        store.reorder(&same).expect("reorder");
        // Unknown and repeated ids cannot fake a change either.
        store
            .reorder(&[
                same[0].clone(),
                "missing".to_string(),
                same[0].clone(),
                same[1].clone(),
                same[2].clone(),
                same[3].clone(),
            ])
            .expect("reorder");
        assert_eq!(store.revisions(), before);
    }

    #[test]
    fn the_new_order_is_what_the_next_launch_reads() {
        let (mut store, path) = open_temp();
        store
            .reorder(&["g1".to_string(), "m1".to_string()])
            .expect("reorder");
        assert_eq!(ids(&store), ["g1", "m1", "k1", "h1"]);
        drop(store);
        let reopened = StateStore::open_with_data(path, DataBundle::embedded().expect("data"))
            .expect("reopen store");
        assert_eq!(ids(&reopened), ["g1", "m1", "k1", "h1"]);
    }

    #[test]
    fn reorder_does_not_touch_pinning() {
        let (mut store, _path) = open_temp();
        store.pin("m1", true).expect("pin");
        store
            .reorder(&["k1".to_string(), "m1".to_string()])
            .expect("reorder");
        assert_eq!(ids(&store), ["k1", "m1", "h1", "g1"]);
        let pinned: Vec<&str> = store
            .pinned()
            .iter()
            .map(|device| device.id.as_str())
            .collect();
        assert_eq!(pinned, ["m1"]);
        assert!(store.by_id("m1").expect("row").pinned);
    }
}
#[cfg(test)]
mod reading_tests {
    use super::*;
    use crate::sampling::Sample;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn open_temp() -> StateStore {
        let dir = std::env::temp_dir().join(format!(
            "vov-reading-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
        let mut store = StateStore::open_with_data(
            dir.join("state.json"),
            DataBundle::embedded().expect("data"),
        )
        .expect("open store");
        store.upsert_device(row("m1")).expect("upsert row");
        store
    }

    fn row(id: &str) -> Device {
        Device {
            id: id.to_string(),
            name: LocalizedText {
                zh: id.to_string(),
                en: id.to_string(),
            },
            brand: "rog".to_string(),
            device_type: "mouse".to_string(),
            conn: "rf".to_string(),
            bt: "2.4G".to_string(),
            battery: None,
            charging: false,
            power: PowerState::Unknown,
            wired_only: false,
            battery_at: 0,
            rise_at: 0,
            asleep: true,
            connecting: false,
            pinned: false,
            pin_seq: 0,
            trust: "documented".to_string(),
            drain: 1.0,
            provider: "test".to_string(),
            vidpid: "0B05:1ACE".to_string(),
            seen: 0,
            hidden: false,
            host: String::new(),
            chip_show: true,
            tray_show: true,
            widget_show: true,
            power_since: 0,
            charge_start: 0,
            charge_entry: 0,
            charge_rate: 0.0,
            charge_samples: 0,
            drain_samples: 0,
            power_off_at: 0,
            sleep_drain: 0.0,
            sleep_samples: 0,
            sleep_since: 0,
            sleep_last_ms: 0,
            sleep_last_drop: 0,
        }
    }

    fn pass(level: Option<i32>, now_ms: u64) -> ReadingUpdate<'static> {
        ReadingUpdate::new(level, "documented", "test", now_ms)
            .with_transport(Transport::Rf {
                receiver_present: true,
            })
            .with_asleep(false)
    }

    /// The distinction the old `Ok(false)` collapsed: a pass that read the device
    /// and found nothing new is not the same as a pass that read nothing.
    #[test]
    fn a_read_that_changes_nothing_is_still_a_read() {
        let mut store = open_temp();
        let first = store
            .apply_reading("m1", &pass(Some(80), 1_000))
            .expect("first");
        assert!(first.changed);
        assert!(first.read);
        assert_eq!(first.power, PowerState::Unknown);

        let again = store
            .apply_reading("m1", &pass(Some(80), 31_000))
            .expect("again");
        assert!(!again.changed, "nothing on the row moved");
        assert!(again.read, "but the device did answer");
        assert_eq!(store.history("m1", 14).expect("history").len(), 2);

        // A pass with no answer is the other case: no sample, so no read.
        let silence = store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(None, "documented", "test", 61_000)
                    .with_online(false)
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("silence");
        assert!(!silence.read);
        assert_eq!(store.history("m1", 14).expect("history").len(), 2);
    }

    /// A pass with no answer must not erase the last real level, and one silent
    /// pass is not evidence of sleep either: a 2.4G channel alternates answers
    /// and FF AA while the device is in use, so the row only greys out after a
    /// run of misses with no answer for three minutes.
    #[test]
    fn a_row_silent_for_half_an_hour_says_disconnected() {
        // 接收器的 FF AA 对「睡了」和「切走了」是同一句话，所以按时间分档：
        // 90 秒~30 分钟说「已休眠」，超过 30 分钟说「未连接 · N 分钟前读数」。
        let mut store = open_temp();
        store.apply_reading("m1", &pass(Some(66), 1_000)).expect("first");
        let silent = |now| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        store.apply_reading("m1", &silent(61_000)).expect("silence 1");
        store.apply_reading("m1", &silent(121_000)).expect("silence 2");

        // 29 分钟：还没到门槛，仍然是「已休眠」。
        let early = store.snapshot_at(29 * 60_000).expect("early");
        let row = early.devices.iter().find(|d| d.device.id == "m1").expect("row");
        assert_eq!(row.state_key, "stAsleep", "29 minutes is still asleep");

        // 31 分钟：改成「未连接」，并带上多久以前读到的。
        let late = store.snapshot_at(31 * 60_000).expect("late");
        let row = late.devices.iter().find(|d| d.device.id == "m1").expect("row");
        assert_eq!(row.state_key, "stDisconnected", "half an hour means gone");
        assert!(
            row.state_label.contains('分'),
            "the label carries how long ago the last reading was: {}",
            row.state_label
        );
    }

    #[test]
    fn silence_keeps_the_last_level_until_a_run_of_misses() {
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(78), 1_000))
            .expect("first");
        let silent = |now| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_asleep(true)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        store.apply_reading("m1", &silent(61_000)).expect("silence 1");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.battery, Some(78), "the last real level stays");
        assert!(!device.asleep, "one FF AA is not sleep");
        // 第二次不应答、而且距上次真实读数已经超过 90 秒：不再挂着「在线」。
        // 一次 FF AA 仍然不算（上一断言），但一台真的没在用的设备不能一直健康。
        store.apply_reading("m1", &silent(121_000)).expect("silence 2");
        assert!(store.by_id("m1").expect("row").asleep, "silent past the window sleeps");
        store.apply_reading("m1", &silent(181_000)).expect("silence 3");
        assert!(store.by_id("m1").expect("row").asleep, "still asleep");
        // Any answer wakes it immediately.
        store
            .apply_reading("m1", &pass(Some(78), 182_000))
            .expect("answer");
        assert!(!store.by_id("m1").expect("row").asleep, "an answer wakes the row");
    }

    /// The legacy bool is a projection of the verdict, never an independent fact.
    #[test]
    fn the_legacy_charging_flag_follows_the_verdict() {
        let mut store = open_temp();
        let charging = ReadingUpdate::new(Some(40), "verified", "test", 1_000)
            .with_charge_flag(Some(true))
            .with_asleep(false);
        store.apply_reading("m1", &charging).expect("first");
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(40), "verified", "test", 61_000)
                    .with_charge_flag(Some(true))
                    .with_asleep(false),
            )
            .expect("second");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.power, PowerState::Charging);
        assert!(device.charging, "the old bool must agree with the verdict");

        // A protocol with no charge bit may not flip it to false.
        store
            .apply_reading("m1", &pass(Some(40), 91_000))
            .expect("no flag");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.power, PowerState::Unknown);
        assert!(!device.charging);
    }

    // ---- the projected charge of a docked headset ---------------------------

    /// The XIBERIA case end to end: a measured 96 %, then the dock answers
    /// "on power" with no level. The row must keep moving instead of freezing,
    /// must mark the number as a projection, and must learn from the session.
    #[test]
    fn a_docked_headset_projects_the_charge_instead_of_freezing() {
        use crate::power::Transport;
        let t0 = 5_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(96), t0))
            .expect("measured on the link");
        let docked = |at: u64| {
            ReadingUpdate::new(None, "verified", "xiberia", at)
                .with_charge_flag(Some(true))
                .with_asleep(false)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        let applied = store
            .apply_reading("m1", &docked(t0 + 1_000))
            .expect("on the dock");
        assert_eq!(applied.power, PowerState::Charging);
        {
            let device = store.by_id("m1").expect("row");
            assert_eq!(device.power_since, t0 + 1_000);
            assert_eq!(device.charge_entry, 96);
            assert_eq!(device.battery, Some(96), "the measured level is untouched");
            // Two minutes in, the measurement is still the best answer.
            assert!(store.projection(device, t0 + 61_000).is_none());
        }
        // 实测校准后曲线更慢：六分钟只走 1 个百分点（旧表会走 2 个）。
        let device = store.by_id("m1").expect("row").clone();
        let projected = store
            .projection(&device, t0 + 6 * 60_000)
            .expect("a projection exists");
        assert_eq!(projected.level, 97, "{projected:?}");
        assert!(store.charge_tick(t0 + 6 * 60_000));
        assert!(!store.charge_tick(t0 + 6 * 60_000), "no repaint without a move");
        let snapshot = store.snapshot_at(t0 + 6 * 60_000).expect("snapshot");
        let view = snapshot
            .devices
            .iter()
            .find(|view| view.device.id == "m1")
            .expect("view");
        assert!(view.est, "the surface must know it is not a measurement");
        assert_eq!(view.pct, "97");
        assert_eq!(view.device.battery, Some(97), "every surface reads one number");
        assert!(view.remain_text.contains("分钟"), "{}", view.remain_text);

        // 30 分钟后取下、读到 100%：实测曲线说 96→100 约 23.5 分钟，这次用了约 30 分钟。
        // 满电结束的会话只能证明「至少充到 100 时是满的」，不能据此把基准学快；
        // 学慢也不允许（会推翻用户实测），所以 charge_rate 保持 0。
        let lifted = store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(100), "verified", "xiberia", t0 + 30 * 60_000)
                    .with_charge_flag(Some(false))
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("off the dock");
        assert_ne!(lifted.power, PowerState::Charging);
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.power_since, 0, "no session, no anchor");
        assert_eq!(device.charge_start, 0);
        assert_eq!(device.charge_rate, 0.0, "a slow full session teaches nothing");
        let snapshot = store.snapshot_at(t0 + 30 * 60_000).expect("snapshot");
        let view = snapshot
            .devices
            .iter()
            .find(|view| view.device.id == "m1")
            .expect("view");
        assert!(!view.est);
        assert_eq!(view.pct, "100");
    }

    /// 回归（2026-12-14 用户实测 T7 GT）：94%→100% 底座实际用了半个多小时；投影
    /// 必须按实测变慢，而且没有真实读数绝不允许显示 100%（最高 99%）。
    #[test]
    fn a_dock_projection_stops_at_99_until_a_real_100_arrives() {
        use crate::power::Transport;
        let t0 = 5_000_000u64;
        let mut store = open_temp();
        let docked = |at: u64| {
            ReadingUpdate::new(None, "verified", "XIBERIA T7 · 55 10 01 query", at)
                .with_charge_flag(Some(true))
                .with_transport(Transport::Rf { receiver_present: true })
                .with_asleep(false)
        };
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(94), "verified", "XIBERIA T7 · 55 10 01 query", t0)
                    .with_charge_flag(Some(false))
                    .with_transport(Transport::Rf { receiver_present: true })
                    .with_asleep(false),
            )
            .expect("measured 94");
        store.apply_reading("m1", &docked(t0 + 1_000)).expect("on dock");
        let device = store.by_id("m1").expect("row").clone();
        // 10 分钟后只到 95% 附近（旧表这时已 98%+）。
        let ten = store.projection(&device, t0 + 10 * 60_000).expect("projection");
        assert!(ten.level <= 96, "ten minutes in should still be around 95, got {}", ten.level);
        // 就算放一个小时，没有真实读数也只能到 99%。
        let long = store.projection(&device, t0 + 90 * 60_000).expect("projection");
        assert_eq!(long.level, 99, "never claim 100% from a projection");
        let snapshot = store.snapshot_at(t0 + 90 * 60_000).expect("snapshot");
        let view = snapshot.devices.iter().find(|v| v.device.id == "m1").expect("view");
        assert!(view.est);
        assert_eq!(view.pct, "99");
        // 真读到 100% 才显示 100，且不再是估算。
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(100), "verified", "XIBERIA T7 · 55 10 01 query", t0 + 95 * 60_000)
                    .with_charge_flag(Some(false))
                    .with_transport(Transport::Rf { receiver_present: true })
                    .with_asleep(false),
            )
            .expect("off dock at 100");
        let snapshot = store.snapshot_at(t0 + 95 * 60_000).expect("snapshot");
        let view = snapshot.devices.iter().find(|v| v.device.id == "m1").expect("view");
        assert!(!view.est);
        assert_eq!(view.pct, "100");
    }

    /// 回归（2026-12-14 用户实测）：蓝牙键盘会继续报真实电量（77%，与官方一致），
    /// 绝不能因为 2 分钟没有新读数就被 2%/分钟的曲线写成「≈83%」，真读数一到又跳回来。
    /// 只有「充电时读不到电量」的 T7 底座才允许投影。
    #[test]
    fn a_reporting_bluetooth_keyboard_is_never_overwritten_by_the_curve() {
        use crate::power::Transport;
        let t0 = 5_000_000u64;
        let mut store = open_temp();
        store.upsert_device(row("kb")).expect("upsert keyboard row");
        let pass = |at: u64| {
            ReadingUpdate::new(Some(77), "documented", "Windows PnP · Bluetooth battery", at)
                .with_charge_flag(Some(true))
                .with_transport(Transport::Bt)
                .with_asleep(false)
        };
        store.apply_reading("kb", &pass(t0)).expect("measured while charging");
        assert_eq!(store.by_id("kb").expect("row").power, PowerState::Charging);
        for minutes in [3u64, 6, 30] {
            let at = t0 + minutes * 60_000;
            let device = store.by_id("kb").expect("row").clone();
            assert!(
                store.projection(&device, at).is_none(),
                "a keyboard that reports its own level must not be projected at +{minutes} min"
            );
            let snapshot = store.snapshot_at(at).expect("snapshot");
            let view = snapshot
                .devices
                .iter()
                .find(|view| view.device.id == "kb")
                .expect("view");
            assert!(!view.est, "must not be marked as an estimate");
            assert_eq!(view.pct, "77");
            assert_eq!(view.device.battery, Some(77));
        }
        // The T7 docked headset still projects: its provider cannot report a level on the dock.
        let mut store2 = open_temp();
        store2.upsert_device(row("m2")).expect("upsert headset row");
        store2
            .apply_reading(
                "m2",
                &ReadingUpdate::new(Some(77), "verified", "XIBERIA T7 · 55 10 01 query", t0)
                    .with_charge_flag(Some(false))
                    .with_transport(Transport::Rf { receiver_present: true })
                    .with_asleep(false),
            )
            .expect("measured on the link");
        store2
            .apply_reading(
                "m2",
                &ReadingUpdate::new(None, "verified", "XIBERIA T7 · 55 10 01 query", t0 + 30_000)
                    .with_charge_flag(Some(true))
                    .with_transport(Transport::Rf { receiver_present: true })
                    .with_asleep(false),
            )
            .expect("docked");
        let device = store2.by_id("m2").expect("row").clone();
        assert!(store2.projection(&device, t0 + 6 * 60_000).is_some(), "T7 dock still projects");
    }

    /// 回归（2026-12-14 用户实测）：蓝牙插线过渡期间应显示「正在连接」而不是
    /// 在休眠和在线之间来回跳；连接态保留最后电量，收到真实充电帧立刻进入充电。
    #[test]
    fn a_connecting_bluetooth_keyboard_shows_connecting_and_keeps_its_level() {
        use crate::power::Transport;
        let t0 = 5_000_000u64;
        let mut store = open_temp();
        let mut keyboard = row("kb");
        keyboard.conn = "bt".to_string();
        keyboard.bt = "Bluetooth".to_string();
        store.upsert_device(keyboard).expect("upsert keyboard row");
        let pass = |level: i32, flag: bool, at: u64| {
            ReadingUpdate::new(Some(level), "documented", "Windows PnP · Bluetooth battery", at)
                .with_charge_flag(Some(flag))
                .with_transport(Transport::Bt)
                .with_asleep(false)
        };
        store.apply_reading("kb", &pass(79, false, t0)).expect("online not charging");
        assert!(store.mark_bluetooth_connecting("kb").expect("connecting"));
        let snapshot = store.snapshot_at(t0 + 3_000).expect("snapshot");
        let view = snapshot.devices.iter().find(|v| v.device.id == "kb").expect("view");
        assert_eq!(view.state_key, "stConnecting");
        assert_eq!(view.pct, "79", "last measured level stays on the connecting chip");
        assert_eq!(view.device.charging, false);
        assert!(view.device.connecting);
        assert!(!store.mark_bluetooth_connecting("kb").expect("second call"), "idempotent");
        // A real charging frame clears connecting immediately.
        store.apply_reading("kb", &pass(81, true, t0 + 4_000)).expect("charging");
        let snapshot = store.snapshot_at(t0 + 4_000).expect("snapshot");
        let view = snapshot.devices.iter().find(|v| v.device.id == "kb").expect("view");
        assert_eq!(view.state_key, "stCharging");
        assert_eq!(view.pct, "81");
        assert!(!view.device.connecting);
    }

    /// 回归（2026-12-14 用户纠正）：蓝牙键盘未激活/休眠时，任务栏仍要保留芯片——
    /// 显示最后一次真实电量（变暗 + 空心环），只去掉充电位和充电闪电；不能把电量
    /// 清成「—」让固定过的设备从任务栏消失。按键唤醒后厂商帧一到立即恢复真实值。
    #[test]
    fn an_inactive_bluetooth_keyboard_keeps_its_last_level_as_asleep_and_wakes_measured() {
        use crate::power::Transport;
        let t0 = 5_000_000u64;
        let mut store = open_temp();
        let mut keyboard = row("kb");
        keyboard.conn = "bt".to_string();
        keyboard.bt = "Bluetooth".to_string();
        store.upsert_device(keyboard).expect("upsert keyboard row");
        let pass = |level: Option<i32>, at: u64| {
            ReadingUpdate::new(level, "documented", "Windows PnP · Bluetooth battery", at)
                .with_charge_flag(Some(true))
                .with_transport(Transport::Bt)
                .with_asleep(false)
        };
        store.apply_reading("kb", &pass(Some(79), t0)).expect("measured while active");
        assert_eq!(store.by_id("kb").expect("row").battery, Some(79));

        assert!(store.mark_bluetooth_inactive("kb").expect("go inactive"));
        let snapshot = store.snapshot_at(t0 + 5_000).expect("snapshot");
        let view = snapshot.devices.iter().find(|v| v.device.id == "kb").expect("view");
        assert_eq!(view.pct, "79", "the last measured level stays visible while asleep");
        assert_eq!(view.device.battery, Some(79));
        assert!(view.device.battery_at > 0, "the last-reading timestamp is kept");
        assert!(!view.est, "sleeping is not an estimate");
        assert_eq!(view.state_key, "stAsleep");
        assert_eq!(view.device.charging, false, "no stale bolt while asleep");
        assert_eq!(view.device.power, PowerState::Unknown);
        assert!(!store.mark_bluetooth_inactive("kb").expect("second call"), "idempotent");

        // User presses a key: a real vendor frame arrives with fresh battery + charging bit.
        let woke = t0 + 60_000;
        store.apply_reading("kb", &pass(Some(81), woke)).expect("woke up");
        let snapshot = store.snapshot_at(woke).expect("snapshot");
        let view = snapshot.devices.iter().find(|v| v.device.id == "kb").expect("view");
        assert_eq!(view.pct, "81");
        assert_eq!(view.device.battery, Some(81));
        assert_eq!(view.state_key, "stCharging");
        assert!(!view.est);
    }

    /// A partial session is a clean measurement, so the curve learns from it.
    #[test]
    fn a_finished_charge_session_teaches_the_curve() {
        use crate::power::Transport;
        let t0 = 20_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(40), t0))
            .expect("measured");
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(None, "verified", "xiberia", t0 + 1_000)
                    .with_charge_flag(Some(true))
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("on the dock");
        // Five minutes later the owner picks it up: 40 -> 50 where the table says
        // four minutes, so the learned scale lands just under 1.
        let lifted = store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(50), "verified", "xiberia", t0 + 5 * 60_000)
                    .with_charge_flag(Some(false))
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("off the dock");
        assert_ne!(lifted.power, PowerState::Charging);
        let device = store.by_id("m1").expect("row");
        assert!(
            device.charge_rate > 0.85 && device.charge_rate < 1.0,
            "learned {}",
            device.charge_rate
        );
    }

    /// A device that reports while charging teaches the charge curve, whatever
    /// its brand or protocol is.
    #[test]
    fn a_measured_rise_while_charging_teaches_the_curve() {
        use crate::power::Transport;
        let t0 = 30_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(40), t0))
            .expect("measured");
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(None, "verified", "xiberia", t0 + 1_000)
                    .with_charge_flag(Some(true))
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("on the dock");
        // Two minutes later it really answers 44 %. The table says 40 -> 44
        // takes 1.6 minutes, so the learned scale is 0.8 and the first blend
        // lands between 0.8 and 1.0.
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(44), "verified", "xiberia", t0 + 121_000)
                    .with_charge_flag(Some(true))
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("a real rise");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.charge_samples, 1);
        assert!(
            device.charge_rate > 0.9 && device.charge_rate < 1.0,
            "learned {}",
            device.charge_rate
        );
    }

    /// A measured drop while off power teaches the runtime, for every device.
    #[test]
    fn a_measured_drop_while_idle_teaches_the_runtime() {
        let t0 = 40_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(90), t0))
            .expect("measured");
        // Three hours later the device really answers 84 %: 2 %/h.
        store
            .apply_reading("m1", &pass(Some(84), t0 + 3 * 60 * 60 * 1_000))
            .expect("a real drop");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.drain_samples, 1);
        assert!(
            device.drain > 1.1 && device.drain < 1.3,
            "learned {}",
            device.drain
        );
        assert_eq!(
            crate::rules::remaining(device).map(|rest| rest.charging),
            Some(false)
        );
    }

    /// "Full in N minutes" for a charging device uses the learned curve, not the
    /// shipped 12 %/h placeholder (which would say 250 minutes at 50 %).
    #[test]
    fn the_snapshot_reports_the_learned_time_to_full() {
        use crate::power::Transport;
        let t0 = 50_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(50), t0))
            .expect("measured");
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(Some(50), "verified", "test", t0 + 1_000)
                    .with_charge_flag(Some(true))
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("charging");
        let snapshot = store.snapshot_at(t0 + 2_000).expect("snapshot");
        let view = snapshot
            .devices
            .iter()
            .find(|view| view.device.id == "m1")
            .expect("view");
        let minutes = view.remaining.as_ref().map(|rest| rest.minutes).unwrap_or(-1);
        // 按实测校准后的曲线：50→100 约 64 分钟（顶部 95→100 占 29.4 分钟）。
        assert!(
            (58..=68).contains(&minutes),
            "50 % should be about 64 minutes on the calibrated curve, got {minutes}"
        );
        assert!(view.remain_text.contains(&minutes.to_string()), "{}", view.remain_text);
    }

    /// History ages are counted back from today, so a day the app never saw
    /// stays a gap instead of shifting the axis.
    #[test]
    fn history_ages_are_counted_back_from_today_and_gaps_stay_gaps() {
        let day = 86_400_000u64;
        let t0 = 1_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(80), t0))
            .expect("day zero");
        store
            .apply_reading("m1", &pass(Some(70), t0 + 2 * day))
            .expect("two days later");
        let snapshot = store.snapshot_at(t0 + 2 * day + 60_000).expect("snapshot");
        let view = snapshot
            .devices
            .iter()
            .find(|view| view.device.id == "m1")
            .expect("view");
        let ages: Vec<i64> = view.history14.iter().map(|point| point.day).collect();
        assert_eq!(ages, vec![2, 0], "oldest first, day one absent");
        assert_eq!(view.history14[0].value, 80);
        assert_eq!(view.history14[1].value, 70);
    }

    /// The runtime sentence uses the learned pace, not the shipped table alone.
    #[test]
    fn runtime_uses_the_learned_pace() {
        let hour = 3_600_000u64;
        let t0 = 60_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(90), t0))
            .expect("first");
        store
            .apply_reading("m1", &pass(Some(84), t0 + hour))
            .expect("a measured drop");
        let device = store.by_id("m1").expect("row");
        let minutes = store.runtime_minutes(device).expect("runtime");
        // 84 % at a blended 2..6 %/h is 14 to 42 hours.
        assert!(
            (14 * 60..=42 * 60).contains(&minutes),
            "runtime {minutes} min"
        );
    }

    /// A drop measured across a doze window teaches the standby rate, not the
    /// in-use rate: "overnight" and "while gaming" are different questions.
    #[test]
    fn a_drop_across_a_sleep_window_teaches_the_standby_rate() {
        let hour = 3_600_000u64;
        let t0 = 70_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(90), t0))
            .expect("measured");
        store.mark_presence("m1", true).expect("asleep");
        assert!(store.by_id("m1").expect("row").asleep);
        store
            .apply_reading("m1", &pass(Some(86), t0 + 4 * hour))
            .expect("woke up");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.sleep_samples, 1);
        assert!(
            device.sleep_drain > 0.9 && device.sleep_drain < 1.1,
            "standby {}",
            device.sleep_drain
        );
        assert_eq!(device.drain_samples, 0, "a doze window is not active drain");
    }

    /// A sleep window is recorded with its real duration even when the level
    /// did not move; that duration is what the stats card shows before a drain
    /// rate can be learned. Entering sleep stamps sleepSince for the progress
    /// display, and waking with a drop still teaches the standby rate over the
    /// actual sleep window (not over the time since the last reading if that is
    /// different).
    #[test]
    fn a_sleep_window_keeps_its_duration_even_without_a_drop() {
        let hour = 3_600_000u64;
        let t0 = 71_000_000u64;
        let mut store = open_temp();
        store.apply_reading("m1", &pass(Some(90), t0)).expect("measured");
        // Two unanswered passes enter the asleep state and stamp sleepSince.
        let silent = |now| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_asleep(true)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        store.apply_reading("m1", &silent(t0 + 60_001)).expect("silence 1");
        assert!(!store.by_id("m1").expect("row").asleep, "one miss is not sleep");
        let asleep_at = t0 + 120_001;
        store.apply_reading("m1", &silent(asleep_at)).expect("asleep");
        let device = store.by_id("m1").expect("row");
        assert!(device.asleep, "the miss enters sleep");
        assert_eq!(device.sleep_since, asleep_at, "sleepSince is stamped at entry");
        // Waking six hours later with no level change still records the window.
        store.apply_reading("m1", &pass(Some(90), asleep_at + 6 * hour)).expect("woke");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.sleep_last_ms, 6 * hour, "real standby duration");
        assert_eq!(device.sleep_last_drop, 0);
        assert_eq!(device.sleep_since, 0, "the next sleep starts a new window");
        assert_eq!(device.sleep_samples, 0, "no drop means no invented rate");
    }

    #[test]
    fn today_standby_sums_sleep_windows_and_splits_at_midnight() {
        let minute = 60_000u64;
        let hour = 60 * minute;
        let day0 = 10 * 86_400_000u64;
        let t0 = day0 + 23 * hour;
        let mut store = open_temp();
        store.apply_reading("m1", &pass(Some(90), t0)).expect("measured");
        let silent = |now| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_asleep(true)
                .with_transport(Transport::Rf { receiver_present: true })
        };
        store.apply_reading("m1", &silent(t0 + 60_001)).expect("miss 1");
        let asleep_at = t0 + 120_001;
        store.apply_reading("m1", &silent(asleep_at)).expect("asleep");
        let snap = store.snapshot_at(asleep_at + 30 * minute).expect("snap");
        let view = snap.devices.iter().find(|v| v.device.id == "m1").expect("view");
        assert_eq!(view.today_standby_ms, 30 * minute, "ongoing sleep counts live");
        // Wake at 01:00 next day: only the part after midnight belongs to today.
        let wake = day0 + 25 * hour;
        store.apply_reading("m1", &pass(Some(80), wake)).expect("woke");
        let snap = store.snapshot_at(wake + minute).expect("snap");
        let view = snap.devices.iter().find(|v| v.device.id == "m1").expect("view");
        assert_eq!(view.today_standby_ms, hour, "midnight split keeps today's slice");
        // A second sleep the same day adds to the daily total instead of replacing it.
        let t1 = wake + minute;
        store.apply_reading("m1", &silent(t1 + 60_001)).expect("miss 1");
        let sleep2 = t1 + 120_001;
        store.apply_reading("m1", &silent(sleep2)).expect("asleep again");
        let wake2 = sleep2 + 45 * minute;
        store.apply_reading("m1", &pass(Some(78), wake2)).expect("woke again");
        let snap = store.snapshot_at(wake2 + minute).expect("snap");
        let view = snap.devices.iter().find(|v| v.device.id == "m1").expect("view");
        assert_eq!(view.today_standby_ms, hour + 45 * minute, "daily total sums every sleep window");
    }

    /// The day record keeps how many readings it saw, so the chart can say how
    /// strong its evidence is.
    #[test]
    fn a_day_record_counts_its_real_readings() {
        let t0 = 80_000_000u64;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(80), t0))
            .expect("one");
        store
            .apply_reading("m1", &pass(Some(79), t0 + 60_000))
            .expect("two");
        let snapshot = store.snapshot_at(t0 + 120_000).expect("snapshot");
        let view = snapshot
            .devices
            .iter()
            .find(|view| view.device.id == "m1")
            .expect("view");
        let point = view.history14.last().expect("today");
        assert_eq!(point.samples, 2);
        assert_eq!(point.day, 0);
    }

    // ---- the cross-restart rise evidence (docs/charging-detection.md §11) ---

    fn rise_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vov-rise-{}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
        dir.join("state.json")
    }

    fn open_at(path: &Path) -> StateStore {
        StateStore::open_with_data(path.to_path_buf(), DataBundle::embedded().expect("data"))
            .expect("open store")
    }

    /// The measured case this round exists for: the T7 GT says 78, then 87 two
    /// hours later, and its protocol has no charge bit at all. The rise is the
    /// only evidence there is, and it has to survive the entry gate (2 passes,
    /// 60 s) before the row may claim a charger.
    #[test]
    fn a_rise_measured_two_hours_apart_becomes_charging() {
        let t0 = 1_000;
        let two_hours = 2 * 60 * 60 * 1_000;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(78), t0))
            .expect("first");
        let risen = store
            .apply_reading("m1", &pass(Some(87), t0 + two_hours))
            .expect("rise");
        assert_eq!(risen.power, PowerState::Unknown, "one pass is not the gate");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.battery_at, t0 + two_hours, "the level was measured now");
        assert_eq!(device.rise_at, t0 + two_hours, "and the rise is remembered");

        // 61 s on, the same level: this pass compares 87 to 87 and can no longer
        // see the rise, so only the memory of it can carry the answer.
        let settled = store
            .apply_reading("m1", &pass(Some(87), t0 + two_hours + 61_000))
            .expect("second");
        assert_eq!(settled.power, PowerState::Charging);
        assert!(settled.changed);
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.power, PowerState::Charging);
        assert!(device.charging, "the old bool follows the verdict");
        assert_eq!(device.rise_at, t0 + two_hours, "no new rise, no new stamp");
    }

    /// A level that does not move proves nothing: an idle pack and a pack
    /// charging on a dock both sit still between steps.
    #[test]
    fn a_level_that_does_not_move_stays_unknown() {
        let t0 = 1_000;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(87), t0))
            .expect("first");
        let quiet = store
            .apply_reading("m1", &pass(Some(87), t0 + 61_000))
            .expect("flat");
        assert_eq!(quiet.power, PowerState::Unknown);
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.rise_at, 0);
        assert_eq!(device.power, PowerState::Unknown);
        assert!(!device.charging);
    }

    /// A drop is a pack doing the work, not a verdict about the charger: the
    /// two-point rule must never turn "it went down" into [PowerState::Unplugged].
    #[test]
    fn a_fall_is_not_evidence_against_a_charger() {
        let t0 = 1_000;
        let two_hours = 2 * 60 * 60 * 1_000;
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(87), t0))
            .expect("first");
        let dropped = store
            .apply_reading("m1", &pass(Some(60), t0 + two_hours))
            .expect("fall");
        assert_ne!(dropped.power, PowerState::Unplugged);
        assert_eq!(dropped.power, PowerState::Unknown);
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.rise_at, 0, "a fall records no rise");
        assert_eq!(device.power, PowerState::Unknown);
    }

    /// The point of the two fields: they are in state.json, so the evidence
    /// outlives the process. Reopening the store is what a restart is.
    #[test]
    fn the_rise_evidence_survives_a_restart() {
        let path = rise_path("restart");
        let t0 = 1_000;
        let two_hours = 2 * 60 * 60 * 1_000;
        {
            let mut store = open_at(&path);
            store.upsert_device(row("m1")).expect("upsert row");
            store
                .apply_reading("m1", &pass(Some(78), t0))
                .expect("first");
        }

        let mut store = open_at(&path);
        let kept = store.by_id("m1").expect("row");
        assert_eq!(kept.battery, Some(78));
        assert_eq!(kept.battery_at, t0, "the timestamp came back with the level");

        store
            .apply_reading("m1", &pass(Some(87), t0 + two_hours))
            .expect("rise");
        store
            .apply_reading("m1", &pass(Some(87), t0 + two_hours + 61_000))
            .expect("gate");
        assert_eq!(store.by_id("m1").expect("row").power, PowerState::Charging);
    }

    /// The 9-second gap measured on this machine (t7-trace.log, 2026-12-11
    /// 22:03:32): the headset stops answering before the receiver's docked
    /// answer arrives. The row must say "connecting", not keep the last 100%.
    #[test]
    fn a_recent_answer_then_silence_says_connecting() {
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(80), 1_000))
            .expect("answer");
        let miss = |now: u64| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        store.apply_reading("m1", &miss(4_000)).expect("miss 1");
        assert!(
            !store.by_id("m1").expect("row").connecting,
            "one miss is the normal FF AA of a 2.4G channel"
        );
        store.apply_reading("m1", &miss(7_000)).expect("miss 2");
        let device = store.by_id("m1").expect("row");
        assert!(device.connecting, "two misses over 3.5 s is a link being rebuilt");
        assert!(!device.asleep, "waiting is not sleep");
        assert_eq!(device.battery, Some(80), "the last level is kept, not shown");
        assert_eq!(
            rules::state_of(device, 20),
            DeviceState::Connecting,
            "the waiting state must win over the stale reading"
        );
    }

    #[test]
    fn an_answer_ends_the_wait_immediately() {
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(80), 1_000))
            .expect("answer");
        let silent = |now: u64| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        store.apply_reading("m1", &silent(4_000)).expect("miss 1");
        store.apply_reading("m1", &silent(7_000)).expect("miss 2");
        assert!(store.by_id("m1").expect("row").connecting);
        store
            .apply_reading("m1", &pass(Some(79), 8_000))
            .expect("answer");
        let device = store.by_id("m1").expect("row");
        assert!(!device.connecting);
        assert_eq!(device.battery, Some(79));
        assert_eq!(rules::state_of(device, 20), DeviceState::Ok);
    }

    /// The waiting window is bounded: a device that never comes back must end in
    /// sleep, never by quietly returning to the stale number it was hiding.
    #[test]
    fn the_waiting_window_ends_in_sleep_not_a_stale_number() {
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(80), 1_000))
            .expect("answer");
        let silent = |now: u64| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        // 窗口上界 2026-12-14 从 15 秒放宽到 60 秒（让键盘等外设也能看到这个
        // 过渡态），所以 16 秒仍在等待中，要过了 60 秒才结束。
        for now in [4_000u64, 7_000, 10_000, 13_000, 16_000, 30_000, 59_000] {
            store.apply_reading("m1", &silent(now)).expect("miss");
        }
        assert!(
            store.by_id("m1").expect("row").connecting,
            "59 s of silence is still inside the wait"
        );
        // 61_000 时静默正好 60 s，仍落在外界上（<= 成立），要再往后一轮。
        store.apply_reading("m1", &silent(63_000)).expect("miss");
        let device = store.by_id("m1").expect("row");
        assert!(!device.connecting, "the wait is over");
        assert!(device.asleep, "and the row is asleep, not full again");
        assert_eq!(rules::state_of(device, 75), DeviceState::Asleep);
    }

    #[test]
    fn a_device_that_never_answered_never_waits() {
        let mut store = open_temp();
        store
            .apply_reading(
                "m1",
                &ReadingUpdate::new(None, "documented", "test", 3_000)
                    .with_online(false)
                    .with_transport(Transport::Rf {
                        receiver_present: true,
                    }),
            )
            .expect("miss");
        assert!(
            !store.by_id("m1").expect("row").connecting,
            "there is no link to rebuild if it never answered"
        );
    }

    /// The waiting state must survive the whole view pipeline, not only the row
    /// flag: the three skins read state/stateLabel and the panel reads
    /// standard.code, so this asserts the payload they actually receive.
    #[test]
    fn the_snapshot_renders_connecting_with_the_standard_code() {
        let mut store = open_temp();
        store
            .apply_reading("m1", &pass(Some(100), 1_000))
            .expect("answer");
        let silent = |now: u64| {
            ReadingUpdate::new(None, "documented", "test", now)
                .with_online(false)
                .with_transport(Transport::Rf {
                    receiver_present: true,
                })
        };
        store.apply_reading("m1", &silent(4_000)).expect("miss 1");
        store.apply_reading("m1", &silent(7_000)).expect("miss 2");
        let snapshot = store.snapshot().expect("snapshot");
        let view = &snapshot.devices[0];
        assert_eq!(view.state, "connecting");
        assert_eq!(view.state_label, "\u{6b63}\u{5728}\u{8fde}\u{63a5}");
        assert_eq!(view.standard.code, "204");
        assert_eq!(view.standard.label, "\u{91cd}\u{8fde}\u{4e2d}");
        assert_eq!(view.standard.detail, "204 重连中");
        assert_eq!(view.pct, "100", "the old level is still carried for the label");
    }

    /// 0.9.1.1 is not valid Cargo semver, so it is injected from
    /// package.metadata.release-version. The About page reads this exact value.
    ///
    /// The assertion compares against the number the shell manifest declares
    /// *right now* instead of a literal: a hardcoded copy rots on every release
    /// (0.9.2.1 shipped with this test failing because nobody re-ran it after
    /// the bump), and the point of the check is that the two never drift.
    #[test]
    fn the_about_version_is_the_release_number() {
        let shell = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
        let text = std::fs::read_to_string(shell).expect("read the shell manifest");
        let declared = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("release-version = \""))
            .and_then(|rest| rest.split('"').next())
            .expect("release-version in [package.metadata]");
        assert_eq!(env!("VOV_APP_VERSION"), declared);
        let parts: Vec<&str> = declared.split('.').collect();
        assert!(parts.len() >= 3, "release number needs at least 3 parts: {declared}");
        assert!(
            parts.iter().all(|part| part.parse::<u32>().is_ok()),
            "release number must be numeric: {declared}"
        );
    }

    // ---- unified Sample entry: the presence boundaries fixed by contract -------

    fn verdict_at(level: Option<u8>, charge: Option<bool>, at: u64, transport: Transport) -> Sample {
        Sample::verdict(level, charge, at, at, transport, "verified", "test")
    }

    #[test]
    fn alive_never_writes_a_reading_and_never_wakes_a_sleeping_row() {
        let mut store = open_temp();
        let alive = Sample::alive(1_000, 1_000, Transport::Rf { receiver_present: true }, "documented", "test");
        let first = store.apply_sample("m1", &alive, 1_000).expect("alive");
        assert!(!first.read, "alive is not a new battery reading");
        assert!(!first.changed);
        let device = store.by_id("m1").expect("row");
        assert!(device.asleep, "a heartbeat cannot wake an asleep device");
        assert_eq!(device.battery, None);

        store.apply_sample("m1", &verdict_at(Some(77), Some(false), 2_000, Transport::Rf { receiver_present: true }), 2_000).expect("verdict");
        let history_before = store.history("m1", 14).expect("history").len();
        let alive = Sample::alive(3_000, 3_000, Transport::Rf { receiver_present: true }, "documented", "test");
        let second = store.apply_sample("m1", &alive, 3_000).expect("alive awake");
        assert!(!second.read);
        assert!(!second.changed, "a heartbeat does not create a UI-visible change");
        let device = store.by_id("m1").expect("row");
        assert!(!device.asleep);
        assert_eq!(device.battery, Some(77));
        assert_eq!(store.history("m1", 14).expect("history").len(), history_before, "alive never enters the sample ring");
    }

    #[test]
    fn a_heartbeat_keeps_a_mouse_online_without_fresh_verdicts_and_old_charge_ages_out() {
        let mut store = open_temp();
        store.devices[0].conn = "bt".to_string();
        let t0 = 1_000_000u64;
        store.apply_sample("m1", &verdict_at(Some(86), Some(true), t0, Transport::Bt), t0).expect("charging verdict");
        assert!(store.by_id("m1").expect("row").charging);
        for offset in (1_000..=50_000).step_by(1_000) {
            let alive = Sample::alive(t0 + offset, t0 + offset, Transport::Bt, "documented", "test");
            store.apply_sample("m1", &alive, t0 + offset).expect("heartbeat");
        }
        let device = store.by_id("m1").expect("row");
        assert!(!device.asleep && !device.connecting, "heartbeats keep an awake mouse online");
        assert_eq!(device.battery, Some(86), "alive injected no battery");
        let late = t0 + power::CHARGE_STALE_MS + 1_000;
        let alive = Sample::alive(late, late, Transport::Bt, "documented", "test");
        store.apply_sample("m1", &alive, late).expect("late heartbeat");
        let device = store.by_id("m1").expect("row");
        assert!(!device.asleep, "still awake because it answered");
        assert_eq!(device.power, PowerState::Unknown, "stale charge evidence expires");
        assert!(!device.charging);
        assert_eq!(device.battery, Some(86));
    }

    #[test]
    fn deferred_adds_no_miss_and_cannot_wake_or_extend_anything() {
        let mut store = open_temp();
        store.devices[0].asleep = true;
        let deferred = Sample::deferred(5_000, Transport::Rf { receiver_present: true }, "documented", "test");
        let applied = store.apply_sample("m1", &deferred, 5_000).expect("deferred");
        assert!(!applied.changed && !applied.read);
        assert!(store.by_id("m1").expect("row").asleep);
        let memory = store.presence.get("m1").expect("presence");
        assert_eq!(memory.misses, 0);
        assert_eq!(memory.last_attempt_ms, 0);
    }

    #[test]
    fn a_prefetched_sample_keeps_its_own_time_and_an_older_verdict_cannot_rewind_the_row() {
        let mut store = open_temp();
        let rf = Transport::Rf { receiver_present: true };
        let early = Sample::verdict(Some(66), None, 5_000, 5_000, rf, "verified", "test");
        store.apply_sample("m1", &early, 25_000).expect("late prefetch");
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.battery, Some(66));
        assert_eq!(device.battery_at, 5_000, "write time must not replace the sampling time");
        assert_eq!(store.samples.get("m1").map(|ring| ring.len()), Some(1));

        let older = Sample::verdict(Some(40), Some(true), 4_000, 4_000, rf, "verified", "test");
        let applied = store.apply_sample("m1", &older, 30_000).expect("out of order");
        assert!(!applied.read);
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.battery, Some(66));
        assert_eq!(device.battery_at, 5_000);
        assert!(!device.charging, "an old verdict adds no charge evidence");
        assert_eq!(store.samples.get("m1").map(|ring| ring.len()), Some(1));
    }

    #[test]
    fn an_on_power_verdict_has_no_fake_zero_and_still_drives_the_99_cap() {
        let mut store = open_temp();
        let t0 = 5_000_000u64;
        let rf = Transport::Rf { receiver_present: true };
        store.apply_sample("m1", &Sample::verdict(Some(94), Some(false), t0, t0, rf, "verified", "xiberia"), t0).expect("measured");
        let docked = Sample::verdict(None, Some(true), t0 + 1_000, t0 + 1_000, rf, "verified", "xiberia");
        let applied = store.apply_sample("m1", &docked, t0 + 1_000).expect("on power");
        assert_eq!(applied.power, PowerState::Charging);
        let device = store.by_id("m1").expect("row");
        assert_eq!(device.battery, Some(94), "battery stays the last real level");
        let device = device.clone();
        let projected = store.projection(&device, t0 + 90 * 60_000).expect("projection");
        assert_eq!(projected.level, 99, "projection never invents 100%");
    }

    #[test]
    fn a_charging_bluetooth_mouse_can_still_sleep_and_loses_its_old_charge_claim() {
        let mut store = open_temp();
        store.devices[0].conn = "bt".to_string();
        let t0 = 10_000_000u64;
        store.apply_sample("m1", &verdict_at(Some(82), Some(true), t0, Transport::Bt), t0).expect("charging verdict");
        let device = store.by_id("m1").expect("row");
        assert!(!device.asleep && device.charging, "starts awake and charging");
        // Two real misses insert connecting first; the old charge claim is
        // downgraded at that transition while the last real level is preserved.
        for offset in (500..=1_000u64).step_by(500) {
            let miss = Sample::miss(t0 + offset, Transport::Bt, "documented", "test");
            store.apply_sample("m1", &miss, t0 + offset).expect("miss");
        }
        let device = store.by_id("m1").expect("row");
        assert!(device.connecting, "two real misses show connecting before asleep");
        assert!(!device.asleep, "connecting is a transition, not asleep");
        assert_eq!(device.power, PowerState::Unknown, "old charging claim is downgraded while connecting");
        assert!(!device.charging);
        assert_eq!(device.battery, Some(82), "the last real level is kept during connecting");
        // Inactive while still failing: after the connecting dwell it sleeps, even
        // though the last verdict said charging.
        for offset in (1_500..=7_000u64).step_by(500) {
            let miss = Sample::miss(t0 + offset, Transport::Bt, "documented", "test");
            store.apply_sample("m1", &miss, t0 + offset).expect("miss");
        }
        let device = store.by_id("m1").expect("row");
        assert!(device.asleep, "charging does not prevent sleep");
        assert!(!device.connecting);
        assert_eq!(device.battery, Some(82), "the last measured level is preserved");
        assert!(!device.charging);
    }

    #[test]
    fn activity_moves_a_sleeping_mouse_to_connecting_and_the_watcher_waits_for_a_verdict() {
        let mut store = open_temp();
        store.devices[0].conn = "bt".to_string();
        let t0 = 30_000_000u64;
        store.apply_sample("m1", &verdict_at(Some(80), Some(false), t0, Transport::Bt), t0).expect("verdict");
        store.mark_bluetooth_inactive("m1").expect("asleep");
        assert!(store.note_activity("m1", t0 + 10_000).expect("activity"));
        let device = store.by_id("m1").expect("row");
        assert!(device.connecting && !device.asleep, "activity starts connecting, never online");
        assert_eq!(device.battery, Some(80), "last real level is preserved");
        // A heartbeat during the wake attempt keeps connecting, not online.
        let alive = Sample::alive(t0 + 10_200, t0 + 10_200, Transport::Bt, "documented", "test");
        store.apply_sample("m1", &alive, t0 + 10_200).expect("alive");
        assert!(store.by_id("m1").expect("row").connecting);
        // Fresh charging verdict restores the higher-priority charging state.
        let fresh = verdict_at(Some(81), Some(true), t0 + 10_500, Transport::Bt);
        let applied = store.apply_sample("m1", &fresh, t0 + 10_500).expect("wake verdict");
        assert!(applied.read);
        let device = store.by_id("m1").expect("row");
        assert!(!device.connecting && !device.asleep);
        assert!(device.charging, "fresh charge bit is the highest-priority state");
        assert_eq!(applied.power, PowerState::Charging);
    }

    #[test]
    fn a_heartbeat_cannot_wake_a_sleeping_bluetooth_mouse_but_a_new_verdict_can() {
        let mut store = open_temp();
        store.devices[0].conn = "bt".to_string();
        let t0 = 20_000_000u64;
        store.apply_sample("m1", &verdict_at(Some(80), Some(false), t0, Transport::Bt), t0).expect("verdict");
        store.mark_bluetooth_inactive("m1").expect("asleep");
        let alive = Sample::alive(t0 + 10_000, t0 + 10_000, Transport::Bt, "documented", "test");
        let applied = store.apply_sample("m1", &alive, t0 + 10_000).expect("heartbeat while asleep");
        assert!(!applied.changed && !applied.read);
        assert!(store.by_id("m1").expect("row").asleep, "heartbeat must not show the old value as online");
        let woke = verdict_at(None, Some(false), t0 + 20_000, Transport::Bt);
        let applied = store.apply_sample("m1", &woke, t0 + 20_000).expect("verdict after wake");
        assert!(applied.read);
        assert!(!store.by_id("m1").expect("row").asleep);
    }


    #[test]
    fn unreachable_ble_mouse_shows_disconnected_with_last_reading_time_and_recovers_only_via_fresh_verdict() {
        let mut store = open_temp();
        store.devices[0].conn = "bt".to_string();
        let t0 = 60_000_000u64;
        store
            .apply_sample("m1", &verdict_at(Some(82), Some(true), t0, Transport::Bt), t0)
            .expect("charging verdict");
        // Two failed/unreachable channel reads insert connecting first.
        store
            .apply_sample("m1", &Sample::miss_unreachable(t0 + 1_000, Transport::Bt, "documented", "test"), t0 + 1_000)
            .expect("miss 1");
        store
            .apply_sample("m1", &Sample::miss_unreachable(t0 + 1_500, Transport::Bt, "documented", "test"), t0 + 1_500)
            .expect("miss 2");
        let connecting = store.snapshot_at(t0 + 1_500).expect("snapshot connecting");
        let view = &connecting.devices[0];
        assert_eq!(view.state_key, "stConnecting", "connecting is shown first");
        assert_eq!(view.pct, "82", "last true reading is kept during connecting");
        assert_eq!(view.standard.code, "204");
        assert!(store.by_id("m1").expect("row").connecting);
        // Past the threshold: explicitly unavailable/not connected, never asleep/online.
        store
            .apply_sample("m1", &Sample::miss_unreachable(t0 + 8_000, Transport::Bt, "documented", "test"), t0 + 8_000)
            .expect("threshold");
        assert!(store.is_unreachable("m1"));
        let device = store.by_id("m1").expect("row");
        assert!(!device.connecting && !device.asleep, "unavailable is its own lowest state");
        assert!(!device.charging, "old charging claim is withdrawn");
        let unavailable = store.snapshot_at(t0 + 8_000).expect("snapshot unavailable");
        let view = &unavailable.devices[0];
        assert_eq!(view.state_key, "stDisconnected");
        assert_eq!(view.state_label, "\u{672a}\u{8fde}\u{63a5}");
        assert_eq!(view.pct, "82", "last real battery stays visible");
        assert_eq!(view.standard.code, "205");
        assert_eq!(view.standard.label, "\u{5df2}\u{65ad}\u{5f00}");
        assert_eq!(store.by_id("m1").expect("row").battery_at, t0, "last reading time is preserved");
        // With time elapsed the label keeps the last-reading age.
        let later = store.snapshot_at(t0 + 120_000).expect("later");
        let view = &later.devices[0];
        assert!(view.state_label.contains("\u{672a}\u{8fde}\u{63a5}") && view.state_label.contains("2"), "got {}", view.state_label);
        // Real activity moves it to connecting (not online) and a fresh verdict restores Ok.
        assert!(store.note_activity("m1", t0 + 130_000).expect("activity"));
        let activity = store.snapshot_at(t0 + 130_000).expect("activity snapshot");
        assert_eq!(activity.devices[0].state_key, "stConnecting");
        assert!(!activity.devices[0].device.asleep);
        store
            .apply_sample("m1", &verdict_at(Some(83), Some(false), t0 + 130_500, Transport::Bt), t0 + 130_500)
            .expect("fresh verdict");
        let ok = store.snapshot_at(t0 + 130_500).expect("ok snapshot");
        assert_ne!(ok.devices[0].state_key, "stDisconnected");
        assert_eq!(ok.devices[0].pct, "83");
        assert!(!store.is_unreachable("m1"));
        assert!(!store.by_id("m1").expect("row").connecting);
    }


    #[test]
    fn asleep_activity_retry_timeout_then_success_follows_the_approved_flow() {
        let mut store = open_temp();
        store.devices[0].conn = "bt".to_string();
        let t0 = 80_000_000u64;
        store.apply_sample("m1", &verdict_at(Some(80), Some(false), t0, Transport::Bt), t0).expect("online verdict");
        store.mark_bluetooth_inactive("m1").expect("asleep");
        assert_eq!(store.snapshot_at(t0 + 1_000).expect("snap").devices[0].state_key, "stAsleep");
        // 已休眠 → (用户操作) → 正在连接
        assert!(store.note_activity("m1", t0 + 10_000).expect("activity"));
        let connecting = store.snapshot_at(t0 + 10_000).expect("snap");
        assert_eq!(connecting.devices[0].state_key, "stConnecting");
        assert_eq!(connecting.devices[0].pct, "80", "last true reading kept during connecting");
        // First read fails: stays connecting (not immediately unavailable).
        store.apply_sample("m1", &Sample::miss_unreachable(t0 + 10_500, Transport::Bt, "documented", "test"), t0 + 10_500).expect("retry 1");
        assert_eq!(store.snapshot_at(t0 + 10_500).expect("snap").devices[0].state_key, "stConnecting");
        assert!(!store.is_unreachable("m1"));
        store.apply_sample("m1", &Sample::miss_unreachable(t0 + 11_000, Transport::Bt, "documented", "test"), t0 + 11_000).expect("retry 2");
        assert!(!store.is_unreachable("m1"));
        // Third failed retry after the connecting dwell: explicitly unavailable.
        store.apply_sample("m1", &Sample::miss_unreachable(t0 + 16_200, Transport::Bt, "documented", "test"), t0 + 16_200).expect("timeout");
        assert!(store.is_unreachable("m1"));
        let failed = store.snapshot_at(t0 + 16_200).expect("snap");
        assert_eq!(failed.devices[0].state_key, "stDisconnected");
        assert_eq!(failed.devices[0].state_label, "\u{672a}\u{8fde}\u{63a5}");
        assert_eq!(failed.devices[0].pct, "80");
        // Another operation retries: unavailable -> connecting -> fresh verdict.
        assert!(store.note_activity("m1", t0 + 20_000).expect("activity 2"));
        assert_eq!(store.snapshot_at(t0 + 20_000).expect("snap").devices[0].state_key, "stConnecting");
        store.apply_sample("m1", &verdict_at(Some(83), Some(true), t0 + 20_300, Transport::Bt), t0 + 20_300).expect("success charging");
        let charging = store.snapshot_at(t0 + 20_300).expect("snap");
        assert_eq!(charging.devices[0].state_key, "stCharging");
        assert_eq!(charging.devices[0].pct, "83");
        assert!(!charging.devices[0].device.connecting);
        // Fresh discharging verdict: online/discharging state (not charging).
        store.apply_sample("m1", &verdict_at(Some(83), Some(false), t0 + 21_000, Transport::Bt), t0 + 21_000).expect("success discharging");
        let online = store.snapshot_at(t0 + 21_000).expect("snap");
        assert_eq!(online.devices[0].state_key, "stOk");
        assert_eq!(online.devices[0].pct, "83");
    }

    #[test]
    fn a_wired_only_row_is_wired_power_not_unknown_or_zero() {
        let mut store = open_temp();
        let now = crate::rules::now_millis().max(1) as u64;
        store.set_conn_label("m1", "usb", "2.4G").expect("wire conn");
        store.set_device("m1", &serde_json::json!({ "battery": null, "asleep": false })).expect("no battery channel");
        store.set_wired_only("m1", true).expect("wired capability");
        let sample = Sample::alive(now, now, Transport::Wired, "documented", "USB HID wired-only");
        store.apply_sample("m1", &sample, now).expect("alive");
        let snapshot = store.snapshot_at(now).expect("snapshot");
        let view = snapshot.devices.iter().find(|view| view.device.id == "m1").expect("row");
        assert_eq!(view.state, "wired");
        assert_eq!(view.state_key, "stWired");
        assert_eq!(view.pct, "\u{221e}");
        assert!(view.device.battery.is_none(), "no fake battery level");
        assert!(view.remaining.is_none(), "no runtime forecast for wired power");
        // A disconnected/offline wired-only row is not kept alive by the flag.
        let mut later = now;
        for _ in 0..12 {
            later += 30_000;
            let miss = Sample::miss(later, Transport::Wired, "documented", "USB HID wired-only");
            store.apply_sample("m1", &miss, later).expect("unplug");
        }
        let gone = store.snapshot_at(later).expect("snapshot");
        let row = gone.devices.iter().find(|view| view.device.id == "m1").expect("row");
        assert_ne!(row.state, "wired", "unplugged wired-only must stop claiming power");
    }

}


#[cfg(test)]
mod history_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    const DAY: u64 = 86_400_000;

    fn open_temp() -> (StateStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vov-history-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("state.json");
        let mut store =
            StateStore::open_with_data(path.clone(), DataBundle::embedded().expect("embedded data"))
                .expect("open store");
        store.upsert_device(row("m1")).expect("upsert row");
        (store, path)
    }

    fn row(id: &str) -> Device {
        Device {
            id: id.to_string(),
            name: LocalizedText {
                zh: id.to_string(),
                en: id.to_string(),
            },
            brand: "rog".to_string(),
            device_type: "mouse".to_string(),
            conn: "rf".to_string(),
            bt: "2.4G".to_string(),
            battery: Some(88),
            charging: false,
            power: PowerState::Unknown,
            wired_only: false,
            battery_at: 0,
            rise_at: 0,
            asleep: false,
            connecting: false,
            pinned: false,
            pin_seq: 0,
            trust: "verified".to_string(),
            drain: 1.0,
            provider: "test".to_string(),
            vidpid: "0B05:1ACE".to_string(),
            seen: 0,
            hidden: false,
            host: String::new(),
            chip_show: true,
            tray_show: true,
            widget_show: true,
            power_since: 0,
            charge_start: 0,
            charge_entry: 0,
            charge_rate: 0.0,
            charge_samples: 0,
            drain_samples: 0,
            power_off_at: 0,
            sleep_drain: 0.0,
            sleep_samples: 0,
            sleep_since: 0,
            sleep_last_ms: 0,
            sleep_last_drop: 0,
        }
    }

    fn pass(level: i32, now_ms: u64) -> ReadingUpdate<'static> {
        ReadingUpdate::new(Some(level), "verified", "test", now_ms).with_online(true)
    }

    #[test]
    fn the_curve_spans_days_and_keeps_each_days_range() {
        let (mut store, _path) = open_temp();
        store.apply_reading("m1", &pass(90, 1_000)).expect("d0 a");
        store.apply_reading("m1", &pass(80, 61_000)).expect("d0 b");
        store.apply_reading("m1", &pass(95, DAY + 1_000)).expect("d1");
        store.apply_reading("m1", &pass(60, 2 * DAY + 1_000)).expect("d2");

        let series = store.history("m1", 14).expect("history");
        assert_eq!(series.len(), 3, "one point per recorded day");
        // Oldest first, like the ring-based fallback: the sparkline draws left to
        // right, so index 0 must be the oldest day.
        assert_eq!(series[0].day, 2);
        assert_eq!(series[2].day, 0);
        assert_eq!(series[0].value, 80);
        assert_eq!(series[0].min, 80);
        assert_eq!(series[0].max, 90);
        assert_eq!(series[1].value, 95);
        assert_eq!(series[2].value, 60);
    }

    #[test]
    fn day_records_survive_a_restart() {
        let (mut store, path) = open_temp();
        store.apply_reading("m1", &pass(90, 1_000)).expect("d0");
        store.apply_reading("m1", &pass(85, DAY + 1_000)).expect("d1");
        store.save().expect("save");

        let reopened = StateStore::open_with_data(path, DataBundle::embedded().expect("data"))
            .expect("reopen");
        let series = reopened.history("m1", 14).expect("history");
        assert_eq!(series.len(), 2, "the day records are what survives a restart");
        assert_eq!(series[1].value, 85, "newest day is last");
        assert_eq!(series[0].value, 90);
    }

    #[test]
    fn one_recorded_day_falls_back_to_the_measured_hour() {
        let (mut store, _path) = open_temp();
        store.apply_reading("m1", &pass(90, 1_000)).expect("a");
        store.apply_reading("m1", &pass(88, 31_000)).expect("b");
        let series = store.history("m1", 7).expect("history");
        assert!(!series.is_empty(), "two measured samples are a curve");
        assert!(series.iter().all(|point| point.day == 0));
        assert_eq!(series.last().map(|point| point.value), Some(88));
    }

    #[test]
    fn the_widget_allow_list_is_its_own_switch() {
        let (mut store, _path) = open_temp();
        assert!(store.by_id("m1").map(|d| d.widget_show).unwrap_or(false));
        store.set_surface("m1", "widget", false).expect("off");
        assert!(!store.by_id("m1").map(|d| d.widget_show).unwrap_or(true));
        assert!(store.by_id("m1").map(|d| d.chip_show).unwrap_or(false));
        store.set_surface("m1", "widget", true).expect("on");
        assert!(store.by_id("m1").map(|d| d.widget_show).unwrap_or(false));
        assert!(store.set_surface("m1", "screen", true).is_err());
    }

    #[test]
    fn short_history_buckets_real_readings_and_ignores_a_replay() {
        let (mut store, _path) = open_temp();
        let base = 1_700_000_000_000u64;
        store.apply_reading("m1", &pass(80, base)).expect("first");
        store.apply_reading("m1", &pass(70, base + 60_000)).expect("second");
        // Same event timestamp again (a cache/sleep replay): no new sample,
        // no refreshed timestamp and no widened range.
        store.apply_reading("m1", &pass(40, base + 60_000)).expect("replay");
        store.apply_reading("m1", &pass(90, base + 300_000)).expect("next bucket");
        let points = store.history48("m1").expect("history48");
        assert_eq!(points.len(), 2);
        assert_eq!((points[0].min, points[0].max, points[0].last), (70, 80, 70));
        assert_eq!(points[0].samples, 2);
        assert_eq!(points[0].at, base + 60_000);
        assert_eq!(points[1].last, 90);
        assert_eq!(points[1].samples, 1);
        assert!(store.history48("missing").is_err());
    }

    #[test]
    fn short_history_is_bounded_to_48h_and_survives_restart() {
        let (mut store, path) = open_temp();
        // Aligned to a five-minute bucket boundary so the expected newest
        // bucket start is exact.
        let base = 1_700_000_100_000u64;
        for index in 0..580u64 {
            store
                .apply_reading(
                    "m1",
                    &pass(50 + (index % 30) as i32, base + index * HISTORY48_BUCKET_MS),
                )
                .expect("measured pass");
        }
        let before = store.history48("m1").expect("history48");
        assert_eq!(before.len(), HISTORY48_MAX_BUCKETS);
        assert_eq!(before.last().map(|p| p.t), Some(base + 579 * HISTORY48_BUCKET_MS));
        store.save().expect("save");
        let reopened = StateStore::open_with_data(path, DataBundle::embedded().expect("data"))
            .expect("reopen");
        assert_eq!(reopened.history48("m1").expect("history48"), before);
        let daily = reopened.history("m1", 14).expect("daily history");
        assert!(!daily.is_empty());
        assert_eq!(daily.iter().map(|p| p.samples).sum::<u32>(), 580);
    }
}
