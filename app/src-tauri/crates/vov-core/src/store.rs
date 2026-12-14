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
    Device, DeviceState, HistoryPoint, Lang, LocalizedText, LogEntry, Notification, PetState,
    PowerState, Remaining, WidgetState, Wizard,
};
use crate::power::{self, Signals, Transport, Watch};
use crate::prefs::Prefs;
use crate::samples::{self, Samples, Trend};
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

/// The local calendar day a timestamp falls in.
pub fn local_day_index(timestamp_ms: u64, utc_offset_minutes: i32) -> i64 {
    let local = timestamp_ms as i64 + i64::from(utc_offset_minutes) * 60_000;
    local.div_euclid(86_400_000)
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

/// A pass this close behind the previous one is a fast cadence: the reader is
/// polling the channel, so an awake device answers every time.
const FAST_PASS_GAP_MS: u64 = 2_500;
/// Misses that already prove sleep on a fast cadence (about two seconds).
const FAST_MISSES: u8 = 4;
/// Misses needed on a slow cadence, and the silence that must back them: one
/// measured 2.4G doze is 44 s, so 45 s of silence plus three misses is the
/// shortest window that cannot be a doze.
const SLOW_MISSES: u8 = 3;
/// 距上次真实读数超过这么久、并且已经连续两次不应答，就直接判休眠。
/// 不看 fast/slow 的 misses 门槛：`self.misses` 是内存态，进程重启就清零，
/// 而一台拔了线的键盘能在「在线」上挂十几分钟——用户根本没在用的设备，
/// 界面却一直说它很健康。一次 FF AA 仍然不算（第一次不应答不满足 >=2）。
const QUICK_SILENT_MS: u64 = 90_000;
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
const SLOW_SILENT_MS: u64 = 45_000;

/// Consecutive misses before the UI may say "connecting". One FF AA is normal
/// on a 2.4G channel; two in a row (about 4.8 s at the 2.4 s watch cadence) is a
/// link that is no longer there.
const CONNECT_MISSES: u8 = 2;
/// The device must have been silent for this long before it counts: a fast probe
/// that simply missed once is not a broken link yet.
const CONNECT_MIN_SILENT_MS: u64 = 3_500;
/// Give up waiting after this much silence and let the sleep rule take over.
/// Measured on this machine: the T7 GT needs about nine seconds to rebuild its
/// 2.4G link after leaving the dock, so fifteen seconds is the whole transition
/// with room to spare, and a device that was switched off still falls to asleep.
/// 「正在连接」窗口的上界放宽到一分钟：以前 15 秒太窄，键盘切模式时快轮询
/// 几轮就把状态推到休眠/未连接，用户从来看不到这个过渡态；鼠标恰好落进窗口
/// 才有。放宽后所有外设切换链路都会先显示「正在连接 · 上次 N%」，
/// 下界仍是 3.5 秒（避免 2.4G 的 FF AA 抖动被当成切换）。
const CONNECT_MAX_MS: u64 = 60_000;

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
    /// When each device was last *measured*, so the sleep rule can read the
    /// cadence instead of assuming one. A run of misses means something
    /// different at 500 ms than at 60 s: on a fast cadence an awake channel
    /// answers every time, so the run is proof; on a slow one it can be the
    /// peripheral's own doze between two distant samples. Memory only, like
    /// [Self::misses].
    pass_ms: BTreeMap<String, u64>,
    /// One entry per device: its day records, oldest first (see [DayPoint]).
    history: BTreeMap<String, Vec<DayPoint>>,
    /// A day record changed since the last save, so a periodic flush will keep
    /// it. Without this flag the next pass would see an unchanged record (it was
    /// already updated in memory) and the day would never reach disk.
    history_dirty: bool,
    /// When the day records were last written, for the flush rate limit.
    history_saved_at: u64,
    /// Consecutive scans in which a device did not answer (had no reading).
    ///
    /// A 2.4G channel alternates between a real level and FF AA while the device
    /// is in use (measured: 5 answers in 24 s, then 2 misses), so one silent
    /// pass is not evidence of sleep. Only a run of misses, with no answer for a
    /// few minutes, flips the row. Cleared on any answer, never persisted.
    misses: BTreeMap<String, u8>,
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
            history_dirty: false,
            history_saved_at: 0,
            watches: BTreeMap::new(),
            misses: BTreeMap::new(),
            charge_shown: BTreeMap::new(),
            pass_ms: BTreeMap::new(),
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

        self.prefs = prefs;
        self.devices = devices;
        self.wizard = wizard;
        self.log = log;
        self.pet = pet;
        self.widget = widget;
        self.history = history;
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

/// Fold one protocol reading into a device row. Returns what the pass did, so a
    /// caller can tell "read it and nothing moved" from "could not read it".
    ///
    /// The old signature returned `Ok(false)` for both of those, which is why a
    /// quiet refresh and a failed one looked identical. Everything the reading
    /// carried — the level, the charge bit (or the absence of one), whether the
    /// device answered — now travels in [ReadingUpdate] and every one of it lands
    /// somewhere: the sample ring, the power machine, or the row.
    pub fn apply_reading(
        &mut self,
        id: &str,
        update: &ReadingUpdate,
    ) -> Result<Applied, VovError> {
        let index = self
            .devices
            .iter()
            .position(|device| device.id == id)
            .ok_or_else(|| VovError::DeviceNotFound(id.to_string()))?;
        let previous_power = self.devices[index].power;
        let clamped = update.battery.map(|value| value.clamp(0, 100));
        // Hard rule: a device that did not answer keeps the last level it did
        // report. A pass with no level is not evidence of zero, and it is not
        // evidence of "nothing" either — it only greys the row out. Only a
        // reading that actually carries a level may move this field.
        let level = clamped.or(self.devices[index].battery);
        let next_trust = if matches!(
            update.trust,
            "verified" | "documented" | "estimated" | "unknown"
        ) {
            update.trust.to_string()
        } else {
            return Err(VovError::InvalidData(format!(
                "unknown trust '{}'",
                update.trust
            )));
        };
        let now_ms = update.now_ms;
        let was_asleep = self.devices[index].asleep;

        // 0. Presence is decided here, not by one silent pass.
        //
        // A 2.4G channel alternates between a real answer and FF AA while the
        // mouse is sitting on the desk and being used (measured: 5 answers in
        // 24 s, then 2 misses). Treating one FF AA as "asleep" made the row flap
        // every poll and only a manual refresh appeared to fix it. A row flips
        // only after three consecutive misses AND no answer for three minutes;
        // any answer clears the run and wakes it immediately.
        let answered = update.measured && update.online;
        let missed = update.measured && !update.online;
        // How long before this pass the device was last measured. The sleep rule
        // reads it: the same number of misses means different things at 500 ms
        // and at 60 s.
        let gap = if update.measured {
            let previous = self.pass_ms.insert(id.to_string(), now_ms).unwrap_or(0);
            now_ms.saturating_sub(previous)
        } else {
            0
        };
        if answered {
            self.misses.insert(id.to_string(), 0);
        } else if missed {
            let counter = self.misses.entry(id.to_string()).or_insert(0);
            *counter = counter.saturating_add(1);
        }
        let misses = *self.misses.get(id).unwrap_or(&0);
        let silent_for = now_ms.saturating_sub(self.devices[index].battery_at);
        // How many misses are enough depends on how far apart the passes were.
        //
        // A 2.4G channel that is awake alternates answer / FF AA when the polls
        // are seconds apart (measured: 5 answers in 24 s, then 2 misses), so on a
        // slow cadence one silent run proves nothing until the last answer is old
        // enough. On the 500 ms charge cadence the same device answers every time,
        // so four silent passes in a row are already the hardware saying it
        // stopped. The old rule demanded three misses *and* three minutes on both
        // cadences, which is why a peripheral whose vendor sleep timer was set to
        // one minute could sit on "online" for another two.
        // "Connecting" is the window between a real answer and the sleep rule:
        // the device was here seconds ago and is now silent, which is what a 2.4G
        // headset does while it rebuilds its link (measured on this machine: four
        // misses over nine seconds between leaving the dock and the receiver's
        // docked answer). It is deliberately NOT "asleep": a sleeping device has
        // not answered for a long time, a connecting one was just talking.
        let last_answer = self
            .watches
            .get(id)
            .map(|watch| watch.last_answer_ms())
            .unwrap_or(0);
        let silent_since_answer = now_ms.saturating_sub(last_answer);
        let was_connecting = self.devices[index].connecting;
        let connecting_now = update.measured
            && !update.online
            && last_answer > 0
            && misses >= CONNECT_MISSES
            && silent_since_answer >= CONNECT_MIN_SILENT_MS
            && silent_since_answer <= CONNECT_MAX_MS
            && self.devices[index].battery.is_some();

        let asleep_now = if connecting_now {
            // The link is being re-established; the sleep rule's evidence is the
            // same silence, so it must not win the same second the UI starts
            // saying "connecting".
            false
        } else if was_connecting && update.measured && !update.online {
            // The waiting window expired on a miss. Never fall back to the stale
            // number the waiting state existed to hide: the row is asleep until
            // it answers again.
            true
        } else if update.measured {
            if answered {
                false
            } else if was_asleep {
                true
            } else if missed && misses >= 2 && silent_for >= QUICK_SILENT_MS {
                // 已经一分钟没有真实读数、这一轮又不应答：它就是不在了。
                // 不靠 misses 累积——`self.misses` 是内存态，进程重启就清零，
                // 而设备（尤其拔了线的键盘）能在「在线」上挂好几分钟，
                // 期间界面看起来一切正常，用户却根本没法用它打字。
                true
            } else if gap > 0 && gap <= FAST_PASS_GAP_MS {
                misses >= FAST_MISSES
            } else {
                misses >= SLOW_MISSES && silent_for >= SLOW_SILENT_MS
            }
        } else {
            was_asleep
        };

        // 1. The sample ring comes first. A reading that changes no field is
        //    still a measurement, and both the trend and the curve are built from
        //    measurements, not from changes. A derived value (the wizard's
        //    runtime estimate) is not a measurement and never enters the ring.
        if let Some(level) = clamped {
            if update.measured {
                self.samples
                    .entry(id.to_string())
                    .or_default()
                    .push(now_ms, level as u8);
                // The day record is the only part of the curve that survives a
                // restart; the ring above is the last hour, this is the month.
                if self.record_day(id, now_ms, level) {
                    self.history_dirty = true;
                }
                // Flush the day record at most once per window, so a device that
                // answers every 30 s does not write the state file each pass.
                if self.history_dirty
                    && now_ms.saturating_sub(self.history_saved_at) >= HISTORY_SAVE_MS
                {
                    self.save()?;
                }
            }
        }

        // 1b. The cross-restart half of the trend evidence. The ring above is
        //     memory-only, so after a restart there is nothing to compare a
        //     fresh level against; these two timestamps are the only pair that
        //     outlives the process (docs/charging-detection.md §11).
        //
        //     `battery_at` moves with every real measurement, so it always names
        //     when the row's level was last read. `rise_at` moves only when this
        //     pass measured a rise over the previous level, which is what lets
        //     the evidence outlive the next pass: that pass compares against the
        //     level written now, so it can no longer see the rise itself.
        //
        //     Both are written in memory on every pass but, deliberately, are not
        //     part of `changed` below: they travel to state.json with the next
        //     real change (a new level is exactly such a change), which keeps the
        //     persisted pair (level, battery_at) consistent and keeps an idle
        //     refresh from turning into a disk write every 30 s — the same reason
        //     the sample ring is not persisted.
        let before_level = self.devices[index].battery;
        let before_at = self.devices[index].battery_at;
        let mut rise_at = self.devices[index].rise_at;
        if update.measured {
            if let Some(level) = clamped {
                if samples::is_rise(before_level, before_at, now_ms, level) {
                    rise_at = now_ms;
                }
                let device = &mut self.devices[index];
                device.battery_at = now_ms;
                device.rise_at = rise_at;
            }
        } else if clamped.is_some() {
            // A derived level (the wizard's runtime estimate) is not something
            // the device said, so the row's level stops being a measurement and
            // the timestamp may not stay attached to it: a later reading must
            // never be compared against a guessed number.
            self.devices[index].battery_at = 0;
        }

        // 2. The power machine decides every claim about charging. It keeps its
        //    own hysteresis memory between passes, seeded from the persisted
        //    verdict the first time a device is seen in this process.
        let next_power = if update.measured {
            let previous = *self
                .watches
                .entry(id.to_string())
                .or_insert_with(|| Watch::starting_at(self.devices[index].power, now_ms));
            let signals = Signals {
                online: update.online,
                charge_flag: update.charge_flag,
                level: clamped.map(|value| value as u8),
                // The ring is the newest measurement; the rise memory keeps a
                // measured rise alive across the passes the entry gate needs.
                trend: Some(samples::trend_with_rise(
                    self.samples
                        .get(id)
                        .map(Samples::trend)
                        .unwrap_or(Trend::Unknown),
                    rise_at,
                    now_ms,
                )),
                ac: update.ac,
                transport: update.transport,
            };
            let watch = power::resolve(previous, signals, now_ms);
            self.watches.insert(id.to_string(), watch);
            watch.state()
        } else {
            // A derived level says nothing about power, so the verdict stands.
            self.devices[index].power
        };
        // The legacy bool is only a projection: true while, and only while, the
        // machine says `Charging`. That keeps the old UI honest without it
        // needing to know about the new states yet.
        let next_charging = next_power.is_charging();

        // 2b. The charge session that feeds the projected level.
        //
        // A docked XIBERIA T7 GT stops answering with a level, so the row keeps
        // the last number it measured. That is honest but frozen: the owner
        // watched it sit on 96 % for a whole charge. Three timestamps turn the
        // frozen number into a projection the UI can update every minute:
        //
        // * `power_since` anchors "the level was this high when the charger took
        //   over". It moves forward on any real reading while on power, so the
        //   projection always starts from a measurement, never from a guess.
        // * `charge_start`/`charge_entry` are the session's own start, kept
        //   across those re-anchors so the curve can be measured when it ends.
        // * `charge_rate` is the learned correction; see [crate::charge].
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
        let mut power_off_at = self.devices[index].power_off_at;
        if was_on_power && !now_on_power {
            power_off_at = now_ms;
        }

        // 2c. Learning from real readings, for every protocol and brand.
        //
        // The two sessions below are the whole model: a measured rise while the
        // device sits on power teaches the charge curve, and a measured drop
        // while it sits off power teaches the runtime. Neither needs a vendor
        // charge bit, and neither invents a sample: both compare two levels the
        // device actually reported.
        if update.measured {
            if let Some(level) = clamped {
                if let Some(from) = before_level.filter(|_| before_at > 0) {
                    let minutes = now_ms.saturating_sub(before_at) as f64 / 60_000.0;
                    if level > from && now_on_power && was_on_power {
                        if let Some(learned) = charge::scale_for_session(from, level, minutes) {
                            charge_rate = charge::blend_scale(charge_rate, learned);
                            charge_samples = charge_samples.saturating_add(1);
                        }
                    } else if level < from
                        && !now_on_power
                        && !was_on_power
                        && (power_off_at == 0 || before_at >= power_off_at)
                    {
                        // Two different questions share one drop:
                        // * awake -> awake: how fast it drains while in use (the
                        //   runtime forecast);
                        // * asleep -> woken: how much it loses at standby (the
                        //   "overnight" number).
                        // A window that crossed Offline is neither: the device was
                        // absent, and nobody knows whether it was draining.
                        if was_asleep {
                            if let Some(learned) = curve::drain_per_hour(from, level, minutes) {
                                sleep_drain = curve::blend_drain(sleep_drain, learned);
                                sleep_samples = sleep_samples.saturating_add(1);
                            }
                        } else if previous_power != PowerState::Offline {
                            if let Some(learned) = curve::drain_per_hour(from, level, minutes) {
                                drain = curve::blend_drain(drain, learned);
                                drain_samples = drain_samples.saturating_add(1);
                            }
                        }
                    }
                }
            }
        }

        if now_on_power && (!was_on_power || power_since == 0) {
            // A state file written before this feature has no anchor; the first
            // pass after the upgrade starts one instead of waiting for a full
            // unplug/replug cycle the owner may never do while it charges.
            power_since = now_ms;
            charge_start = now_ms;
            charge_entry = previous_level.unwrap_or(0);
        } else if now_on_power && update.measured && clamped.is_some() {
            // Still on power, but the device really answered: the measurement is
            // the new anchor and the session keeps its start for calibration.
            power_since = now_ms;
        }
        if !now_on_power {
            if charge_start > 0 && charge_entry > 0 {
                if let Some(exit) = clamped {
                    let minutes = now_ms.saturating_sub(charge_start) as f64 / 60_000.0;
                    if let Some(learned) = charge::scale_for_session(charge_entry, exit, minutes) {
                        charge_rate = charge::blend_scale(charge_rate, learned);
                    }
                }
            }
            power_since = 0;
            charge_start = 0;
            charge_entry = 0;
        }

        let current = &self.devices[index];
        let changed = current.battery != level
            || current.charging != next_charging
            || current.power != next_power
            || current.asleep != asleep_now
            || current.connecting != connecting_now
            || current.trust != next_trust
            || current.power_since != power_since
            || current.charge_start != charge_start
            || current.charge_entry != charge_entry
            || current.charge_rate != charge_rate
            || current.charge_samples != charge_samples
            || current.drain_samples != drain_samples
            || current.drain != drain
            || current.sleep_drain != sleep_drain
            || current.sleep_samples != sleep_samples
            || current.power_off_at != power_off_at
            || (!update.provider.trim().is_empty() && current.provider != update.provider);
        if changed {
            let device = &mut self.devices[index];
            device.battery = level;
            device.charging = next_charging;
            device.power = next_power;
            device.asleep = asleep_now;
            device.connecting = connecting_now;
            device.trust = next_trust;
            device.power_since = power_since;
            device.charge_start = charge_start;
            device.charge_entry = charge_entry;
            device.charge_rate = charge_rate;
            device.charge_samples = charge_samples;
            device.drain_samples = drain_samples;
            device.drain = drain;
            device.sleep_drain = sleep_drain;
            device.sleep_samples = sleep_samples;
            device.power_off_at = power_off_at;
            if !update.provider.trim().is_empty() {
                device.provider = update.provider.to_string();
            }
            device.seen = 0;
            self.changed()?;
        }
        Ok(Applied {
            changed,
            read: update.measured && update.online,
            power: next_power,
            previous_power,
        })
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
        self.pass_ms.remove(id);
        self.misses.remove(id);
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
        self.pass_ms.remove(id);
        self.misses.remove(id);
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
        self.watches.retain(|id, _| live.contains(id.as_str()));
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

    /// Remove one row. Used to retire a Bluetooth copy that the scan merge has
    /// folded into the receiver row: leaving it would put a second, identical
    /// chip on the band for one physical device.
    pub fn remove_device(&mut self, id: &str) -> Result<bool, VovError> {
        let before = self.devices.len();
        self.devices.retain(|device| device.id != id);
        if self.devices.len() == before {
            return Ok(false);
        }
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

    pub fn snapshot(&self) -> Result<Snapshot, VovError> {
        self.snapshot_at(crate::rules::now_millis() as u64)
    }

    /// [StateStore::snapshot] against an explicit clock, so a test can stand at
    /// a chosen minute of a charge instead of waiting for the wall clock.
    pub fn snapshot_at(&self, now_ms: u64) -> Result<Snapshot, VovError> {
        let lang = self.prefs.lang();
        let today = local_day_index(now_ms, self.utc_offset_minutes);
        let mut devices = Vec::with_capacity(self.devices.len());
        for device in &self.devices {
            let state = state_of(device, self.prefs.threshold());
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
            let pct = match shown_level {
                Some(level) => level.to_string(),
                None => UNKNOWN_PERCENT.to_string(),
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
                low_threshold: self.prefs.threshold().clamp(0, 100) as u8,
            })
            .view(lang);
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
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn open_temp() -> StateStore {
        let dir = std::env::temp_dir().join(format!(
            "vov-reading-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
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
}
