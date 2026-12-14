//! M6: the real readers, wired to the app.
//!
//! A *scan* is read-only and never touches the device table: it lists what is
//! attached and what each protocol answered. A *refresh* folds those answers into
//! the rows the table already owns. The *wizard* is the only path that adds a row,
//! because adding a device is a user decision, not a side effect.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use vov_core::protocols::{self, asus_omni, hidpp, xiberia, Step};
use vov_core::{Device, LocalizedText, Snapshot, StateStore};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

/// Timestamped T7 trace, enabled by --t7-trace.
///
/// The plug/unplug numbers (5 s / 10 s) cannot be attributed without knowing
/// whether the receiver only started returning link-down ten seconds after the
/// cable went in, or VOV only asked ten seconds later. One line per state change
/// plus one per wait change answers that from the user's own plug.
pub(crate) fn t7_trace(line: &str) {
    if std::env::var_os("VOV_T7_TRACE").is_none() {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let path = std::path::PathBuf::from(local).join("VOV").join("t7-trace.log");
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    let stamp = chrono::Local::now().format("%H:%M:%S%.3f");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{stamp} {line}");
    }
}


/// One line per power edge in %LOCALAPPDATA%\VOV\edges.log.
///
/// The owner asked to compare VOV against the vendor application at exactly the
/// moments that matter: put on the dock, taken off, cable in, cable out. VOV
/// cannot read another application's window (and would not: the vendor's number
/// comes from the same bytes we read), so it records *its* reading and the raw
/// answer at each edge instead. If the vendor app shows a different number at
/// the same second, the log shows which side was reading what.
///
/// Capped at `EDGE_LOG_BYTES`: the file keeps the newest 200 lines once it grows
/// past that, so a long-running install cannot accumulate an unbounded log.
pub(crate) fn edge_log(line: &str) {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let path = std::path::PathBuf::from(local).join("VOV").join("edges.log");
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    append_capped(&path, &format!("{stamp} {line}"));
}

/// Append one line, rotating to the newest 200 lines once the file is over
/// [EDGE_LOG_BYTES]. Split out so the cap is testable without touching the
/// real profile.
fn append_capped(path: &std::path::Path, line: &str) {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > EDGE_LOG_BYTES {
            if let Ok(existing) = std::fs::read_to_string(path) {
                let lines: Vec<&str> = existing.lines().collect();
                let start = lines.len().saturating_sub(200);
                let kept = lines[start..].join("\n");
                let _ = std::fs::write(path, format!("{kept}\n"));
            }
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write as _;
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn the_edge_log_keeps_the_newest_lines_and_never_grows_without_bound() {
        let dir = std::env::temp_dir().join(format!("vov-edge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("edges.log");
        let filler = "x".repeat(120);
        for index in 0..2000 {
            append_capped(&path, &format!("line-{index}-{filler}"));
        }
        let text = std::fs::read_to_string(&path).expect("log");
        let bytes = std::fs::metadata(&path).expect("meta").len();
        assert!(
            bytes <= EDGE_LOG_BYTES + 200,
            "the log grew to {bytes} bytes"
        );
        assert!(text.contains("line-1999-"), "the newest line is kept");
        assert!(!text.contains("line-0-"), "the oldest line was retired");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

const EDGE_LOG_BYTES: u64 = 64 * 1024;

/// True when the pass crossed the on-power line in either direction: put on a
/// dock or cable, or taken off. A 2.4G device dozing into `Offline` every few
/// minutes is not an edge and must not fill the log.
fn power_edge(previous: vov_core::PowerState, next: vov_core::PowerState) -> bool {
    let on_power = |state: vov_core::PowerState| {
        matches!(
            state,
            vov_core::PowerState::Charging | vov_core::PowerState::FullOnPower
        )
    };
    on_power(previous) != on_power(next)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanDevice {
    pub id: String,
    pub vidpid: String,
    /// The endpoint's own product string, verbatim.
    pub product: String,
    /// The name the device table would carry: localized, and the model's real
    /// name when the product string is an OEM code (crocis T7 GT).
    pub name_zh: String,
    pub name_en: String,
    pub brand: String,
    pub kind: String,
    pub protocol: String,
    pub conn: String,
    pub battery: Option<i32>,
    /// S1 verbatim: the device's own charge bit, or `None` when the protocol has
    /// none. The wizard shows the difference instead of printing "not charging"
    /// for hardware that never said anything.
    pub charge_flag: Option<bool>,
    pub trust: String,
    /// The row in the device table that already covers this hardware, if any.
    pub known_device_id: Option<String>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanView {
    pub scanned_at: i64,
    pub elapsed_ms: u64,
    pub devices: Vec<ScanDevice>,
    pub errors: Vec<String>,
}

/// One pasted report the wizard tried to read.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    pub ok: bool,
    pub battery: Option<i32>,
    pub charge_flag: Option<bool>,
    pub protocol: String,
    /// Why it failed, in ASCII (the UI wraps it in localized copy).
    pub reason: String,
    /// A real report shape the user can compare against.
    pub example: String,
}

/// Name fragments that identify a brand on their own. Longer, more specific
/// fragments come first: "turtle beach" before "beach", "royal kludge" before
/// "royal", "xbox" before "microsoft" (an Xbox pad is a Microsoft device but it
/// wears the sphere, not the four squares).
const BRAND_NAMES: &[(&str, &str)] = &[
    ("turtle beach", "turtlebeach"),
    ("royal kludge", "royal"),
    ("cooler master", "coolermaster"),
    ("8bit do", "8bitdo"),
    ("jelly key", "jellykey"),
    ("percent studio", "percent"),
    ("qwerty keys", "qwertykeys"),
    ("qianxingzhe", "qianxingzhe"),
    ("darmoshark", "darmoshark"),
    ("raijintek", "raijintek"),
    ("finalmouse", "finalmouse"),
    ("steelseries", "steelseries"),
    ("beyerdynamic", "beyerdynamic"),
    ("sennheiser", "sennheiser"),
    ("logitech", "logitech"),
    ("machenike", "machenike"),
    ("plantronics", "poly"),
    ("playstation", "sony"),
    ("dualsense", "sony"),
    ("dualshock", "sony"),
    ("joy-con", "nintendo"),
    ("nintendo", "nintendo"),
    ("microsoft", "microsoft"),
    ("hyperx", "hyperx"),
    ("kingston", "kingston"),
    ("corsair", "corsair"),
    ("moondrop", "moondrop"),
    ("edifier", "edifier"),
    ("gulikit", "gulikit"),
    ("gamesir", "gamesir"),
    ("mobapad", "mobapad"),
    ("zhidong", "zhidong"),
    ("yihu", "yihu"),
    ("keychron", "keychron"),
    ("lemokey", "lemokey"),
    ("iqunix", "iqunix"),
    ("wooting", "wooting"),
    ("pulsar", "pulsar"),
    ("xiberia", "siberia"),
    ("cherry", "cherry"),
    ("zowie", "zowie"),
    ("benq", "zowie"),
    ("dareu", "dareu"),
    ("rapoo", "rapoo"),
    ("a4tech", "a4tech"),
    ("bloody", "bloody"),
    ("mchose", "mchose"),
    ("langtu", "langtu"),
    ("roccat", "roccat"),
    ("nacon", "nacon"),
    ("powera", "powera"),
    ("scuf", "scuf"),
    ("hori", "hori"),
    ("somic", "somic"),
    ("wizzar", "wizzar"),
    ("newmen", "newmen"),
    ("epos", "epos"),
    ("flydigi", "flydigi"),
    ("betop", "betop"),
    ("8bitdo", "8bitdo"),
    ("xbox", "xbox"),
    ("razer", "razer"),
    ("sony", "sony"),
    ("asus", "rog"),
    ("azoth", "rog"),
    ("rog", "rog"),
];

/// Vendor ids where one brand owns the whole product line. A name fragment wins
/// first, so a Microsoft mouse reports "microsoft" while a 045E controller still
/// reports "xbox".
const BRAND_VIDS: &[(&str, &str)] = &[
    ("0B05", "rog"),
    ("046D", "logitech"),
    ("1532", "razer"),
    ("1038", "steelseries"),
    ("057E", "nintendo"),
    ("045E", "xbox"),
    ("054C", "sony"),
    // 36F9 is XIBERIA's own vendor id (the T7 GT reports it).
    ("36F9", "siberia"),
    ("35F0", "siberia"),
    ("373B", "mchose"),
    // 37D7: FlyDigi. The BS2 Pro reports 37D7:1002; 0.8.0 gave it a
    // brands.json entry so the row stops reading "未知".
    ("37D7", "flydigi"),
    ("046A", "cherry"),
    ("1B1C", "corsair"),
    ("2516", "coolermaster"),
    ("0951", "hyperx"),
    ("047F", "poly"),
    ("1395", "sennheiser"),
    ("1E7D", "roccat"),
    ("09DA", "a4tech"),
    ("24AE", "rapoo"),
    ("2DC8", "8bitdo"),
    ("0F0D", "hori"),
];

fn brand_for(vidpid: &str, product: &str) -> String {
    let lower = product.to_ascii_lowercase();
    for (needle, brand) in BRAND_NAMES {
        if lower.contains(needle) {
            return (*brand).to_string();
        }
    }
    let vid = vidpid
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    for (known, brand) in BRAND_VIDS {
        if vid == *known {
            return (*brand).to_string();
        }
    }
    "unknown".to_string()
}

fn provider_label(protocol: &str) -> String {
    match protocol {
        asus_omni::ID => ASUS_PROVIDER.to_string(),
        hidpp::ID => "Logitech HID++ 2.0".to_string(),
        xiberia::ID => "XIBERIA T7 · 55 10 01 query".to_string(),
        _ => "Windows PnP · Bluetooth battery".to_string(),
    }
}

/// The table row that already covers this hardware: same vendor/product first,
/// then the same device type (one receiver serves a mouse and a keyboard).
fn known_for(store: &StateStore, candidate: &vov_hid::scan::Candidate) -> Option<String> {
    if candidate.vidpid.is_empty() {
        return None;
    }
    // The row this endpoint created keeps the candidate id, so an exact id hit is
    // the same hardware and is reused first. It also keeps two receivers that
    // serve one device each from collapsing onto the first vidpid+kind match.
    if store.by_id(&candidate.id).is_some() {
        return Some(candidate.id.clone());
    }
    // A known kind must match the row's kind. The old any-kind fallback merged
    // the mouse channel of one receiver into the keyboard row (both share
    // 0B05:1ACE), so the mouse disappeared from the table. An unknown candidate
    // may still borrow the first row of the same vidpid.
    let mut fallback = None;
    for device in store.devices() {
        if !device.vidpid.eq_ignore_ascii_case(&candidate.vidpid) {
            continue;
        }
        if device.device_type == candidate.kind {
            return Some(device.id.clone());
        }
        if candidate.kind == "unknown" && fallback.is_none() {
            fallback = Some(device.id.clone());
        }
    }
    fallback
}

/// How this candidate's bytes reach the machine, which decides what "online"
/// proves: a wire carries power too, a dongle only proves the dongle.
///
/// A candidate exists because a receiver slot or an answer backed it, so the
/// pairing evidence is present for every 2.4G row a scan returns.
/// 面板与设置里那一列「链路」显示的文字。有线与蓝牙不能都写成 2.4G。
fn transport_label(conn: &str) -> &'static str {
    match conn {
        "usb" => "USB",
        "bt" => "Bluetooth",
        _ => "2.4G",
    }
}

fn transport_of(candidate: &vov_hid::scan::Candidate) -> vov_core::Transport {
    vov_core::Transport::from_conn(&candidate.conn, true)
}

fn view(store: &StateStore, scan: vov_hid::scan::Scan) -> ScanView {
    let devices = scan
        .devices
        .into_iter()
        .map(|candidate| ScanDevice {
            id: candidate.id.clone(),
            vidpid: candidate.vidpid.clone(),
            product: candidate.product.clone(),
            name_zh: candidate.name_zh.clone(),
            name_en: candidate.name_en.clone(),
            brand: brand_for(&candidate.vidpid, &candidate.product),
            kind: candidate.kind.clone(),
            protocol: candidate.protocol.clone(),
            conn: candidate.conn.clone(),
            battery: candidate.battery,
            charge_flag: candidate.charge_flag,
            trust: candidate.trust.clone(),
            known_device_id: known_for(store, &candidate),
            note: candidate.note.clone(),
        })
        .collect();
    ScanView {
        scanned_at: vov_core::rules::now_millis(),
        elapsed_ms: scan.elapsed_ms,
        devices,
        errors: scan.errors,
    }
}

#[tauri::command]
pub async fn vov_probe_scan(app: AppHandle) -> CmdResult<ScanView> {
    let scan = tauri::async_runtime::spawn_blocking(vov_hid::scan::scan)
        .await
        .map_err(|error| format!("E_SCAN: {error}"))?;
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    Ok(view(&store, scan))
}

fn example_report() -> String {
    // A real ASUS Omni keyboard answer: report 0x02, opcode 0x12, channel 0x01.
    "02 12 01 00 00 00 3D 00 00 01 00 ...".to_string()
}

#[tauri::command]
pub fn vov_wizard_parse_capture(text: String) -> CaptureResult {
    let fail = |reason: String| CaptureResult {
        ok: false,
        battery: None,
        charge_flag: None,
        protocol: String::new(),
        reason,
        example: example_report(),
    };
    let bytes = match protocols::parse_hex(&text) {
        Ok(bytes) => bytes,
        Err(error) => return fail(error.text()),
    };
    // ASUS Omni: report 0x02 is the keyboard channel, 0x03 the mouse channel.
    let page = match bytes.first() {
        Some(0x02) => Some(0xFF00u16),
        Some(0x03) => Some(0xFF01u16),
        _ => None,
    };
    if let Some(page) = page {
        let mut driver = asus_omni::Driver::new(0x0B05, 0x1ACE, page, "");
        if let Step::Done(reading) = driver.feed(&bytes) {
            return CaptureResult {
                ok: true,
                battery: Some(reading.battery as i32),
                charge_flag: reading.charging,
                protocol: asus_omni::ID.to_string(),
                reason: String::new(),
                example: example_report(),
            };
        }
    }
    // Logitech HID++: a 7-byte short report or a 20-byte long report.
    if matches!(bytes.first(), Some(0x10) | Some(0x11)) {
        let mut driver = hidpp::Driver::new(0x046D, 0xC094, 0xFF00, "");
        if let Step::Done(reading) = driver.feed(&bytes) {
            return CaptureResult {
                ok: true,
                battery: Some(reading.battery as i32),
                charge_flag: reading.charging,
                protocol: hidpp::ID.to_string(),
                reason: String::new(),
                example: example_report(),
            };
        }
    }
    fail(format!(
        "read {} bytes but none of the known layouts matched",
        bytes.len()
    ))
}

fn estimate_percent(hours: f64) -> i32 {
    // The prototype's rule, kept deliberately: 12 measured hours is a full pack.
    let raw = hours / 12.0 * 100.0;
    raw.round().clamp(1.0, 96.0) as i32
}

#[tauri::command]
pub async fn vov_wizard_finish(
    app: AppHandle,
    device_id: Option<String>,
    probe_id: Option<String>,
    battery: Option<i32>,
    hours: Option<f64>,
    path: Option<String>,
) -> CmdResult<Snapshot> {
    let route = path.unwrap_or_else(|| "estimate".to_string());
    let scan = if device_id.is_none() {
        Some(
            tauri::async_runtime::spawn_blocking(vov_hid::scan::scan)
                .await
                .map_err(|error| format!("E_SCAN: {error}"))?,
        )
    } else {
        None
    };

    let state = app.state::<AppState>();
    let mut store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;

    // Which device does this finish apply to?
    let target = match device_id {
        Some(id) => Some(id),
        None => {
            let wanted = probe_id.ok_or_else(|| "E_WIZARD: no device".to_string())?;
            let candidate = scan
                .as_ref()
                .and_then(|scan| scan.devices.iter().find(|item| item.id == wanted).cloned())
                .ok_or_else(|| "E_WIZARD: that endpoint is gone, scan again".to_string())?;
            let reading = battery.or(candidate.battery);
            let (value, trust, provider) = match (reading, hours) {
                (Some(value), _) => (
                    value,
                    candidate.trust.clone(),
                    provider_label(&candidate.protocol),
                ),
                (None, Some(hours)) => (
                    estimate_percent(hours),
                    "estimated".to_string(),
                    "估算 · 实测续航".to_string(),
                ),
                (None, None) => {
                    return Err("E_WIZARD: nothing to write, the device did not answer".to_string())
                }
            };
            let id = format!("probe-{}", slug(&candidate.id));
            let device = Device {
                id: id.clone(),
                name: LocalizedText {
                    zh: candidate.product.clone(),
                    en: candidate.product.clone(),
                },
                brand: brand_for(&candidate.vidpid, &candidate.product),
                device_type: if candidate.kind == "unknown" {
                    "receiver".to_string()
                } else {
                    candidate.kind.clone()
                },
                conn: candidate.conn.clone(),
                bt: if candidate.conn == "bt" {
                    "Bluetooth".to_string()
                } else {
                    "2.4G".to_string()
                },
                battery: Some(value.clamp(0, 100)),
                // The row starts without a verdict: the wizard is writing a
                // level, not claiming anything about power.
                charging: false,
                power: vov_core::PowerState::Unknown,
                asleep: !candidate.connected,
                connecting: false,
                pinned: false,
                pin_seq: 0,
                trust,
                drain: 2.6,
                provider,
                vidpid: candidate.vidpid.clone(),
                // The wizard writes a level, not a measurement history.
                battery_at: 0,
                rise_at: 0,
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
            };
            store
                .upsert_device(device)
                .map_err(|error| format!("E_WIZARD: {error}"))?;
            Some(id)
        }
    };

    if let (Some(id), Some(value)) = (target.as_ref(), battery) {
        if device_id_known(&store, id) {
            let trust = if route == "estimate" {
                "estimated"
            } else {
                "verified"
            };
            // The wizard writes a level it either parsed (a real answer, so the
            // device is online) or estimated from the user's measured runtime.
            // It never claims a charge bit it did not see, so `charge_flag` stays
            // `None` on this path.
            let update = vov_core::ReadingUpdate::new(
                Some(value),
                trust,
                "适配向导",
                vov_core::rules::now_millis() as u64,
            )
            // An estimate is the user's measured runtime divided by 12, not a
            // device answer: it earns a level and no evidence at all.
            .with_measured(route != "estimate");
            store
                .apply_reading(id, &update)
                .map_err(|error| format!("E_WIZARD: {error}"))?;
        }
    }
    store
        .wizard_set(&json!({ "step": 3, "done": true, "path": route }))
        .map_err(|error| format!("E_WIZARD: {error}"))?;
    let snapshot = store.snapshot().map_err(|error| format!("E_SNAPSHOT: {error}"))?;
    let _ = app.emit("vov://state", &snapshot);
    crate::band_host::refresh(&app);
    crate::tray::refresh(&app, &snapshot);
    Ok(snapshot)
}

fn device_id_known(store: &StateStore, id: &str) -> bool {
    store.devices().iter().any(|device| device.id == id)
}

fn slug(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// One watcher for the two things a full scan is too slow to see.
///
/// A sleeping peripheral does not announce that it woke: the receiver simply
/// starts answering again. And a row that is on power can change its charge bit
/// between two refresh ticks — the vendor apps show that in milliseconds, which
/// is exactly what a 60 s timer cannot do. Both problems have the same shape:
/// probe only the rows that can change, one lightweight query each, and apply
/// the answer the moment it arrives. A full scan is never used here: it costs
/// about a second on this machine.
///
/// Targets, rebuilt from the snapshot on every pass so a row that changed
/// elsewhere is picked up without restarting the thread:
/// * every row the machine calls `charging` / `fullOnPower`, plus every row that
///   was one of those within [CHARGE_GRACE_MS] — the grace notices a cable that
///   is pulled a few seconds after the pack settled;
/// * every row marked asleep, so it wakes on its first answer.
///
/// Cadence: while a charge row exists, [CHARGE_POLL_FAST_MS] when the owner
/// touched the mouse or keyboard in the last [INPUT_MS], otherwise
/// [CHARGE_POLL_SLOW_MS] (the equivalent of G-Helper's hidden 6 s poll, widened
/// so an idle machine stays at zero frames). The asleep rows keep their own
/// 150 ms / 2.5 s ladder; when both kinds are present the sooner one wins. With
/// nothing in either set the thread exits and the next read starts it again, so
/// nothing polls while everything is quiet.
static WATCHING: AtomicBool = AtomicBool::new(false);

/// How long a row that left `Charging` is still probed.
const CHARGE_GRACE_MS: u64 = 90_000;
/// 拿到最后一帧真实厂商帧之后，至少这么久没有任何电量帧就按「外设未激活」处理。
/// bt_gatt 自己的 HOLD 是 6 秒，这里再加 10 秒，合计约 16 秒，足够跨过插拔时的短暂过渡帧。
const BT_INACTIVE_AFTER_MS: u64 = 10_000;
/// 连续这么久没有新鲜厂商帧 → 进入「正在连接」过渡态（不是立刻判休眠）。
const BT_CONNECT_AFTER_MS: u64 = 2_500;
/// 在「正在连接」里收到持续的「未充电」帧也要等这么久才退出连接态，
/// 避免插线过程中「过渡帧 / 空闲帧」交替把状态刷成 在线↔连接。
const BT_CONNECT_STABLE_MS: u64 = 10_000;
/// At the machine: 500 ms. A cable and a dock change the charge bit in the same
/// instant the hardware sees them, and a two-second poll put a visible delay
/// between the plug and the bolt. This is the cadence the vendor tools use while
/// someone is sitting in front of the machine.
/// How often the projected charge level is allowed to move the UI. One minute
/// is finer than the curve (a percent takes 3-5 minutes near full) and coarse
/// enough that a docked headset does not turn into a repaint timer.
const CHARGE_TICK_MS: u64 = 60_000;

const CHARGE_POLL_FAST_MS: u64 = 500;
/// Away from the machine: two seconds. Slow enough that the peripheral's own
/// firmware can still fall asleep (a 500 ms poll would keep waking it and the
/// row could never say "asleep"), fast enough that a cable pulled while the
/// owner stepped away is noticed in about eight seconds instead of three
/// minutes.
const CHARGE_POLL_SLOW_MS: u64 = 2_000;
/// Mouse/keyboard input inside this window means the owner is here. Ten seconds
/// rather than three: a reader pauses to think, and dropping to the slow cadence
/// on every pause would put a two-second hole exactly where the next plug lands.
const INPUT_MS: u64 = 10_000;

/// The provider string [provider_label] writes for the ASUS Omni channels. Those
/// are the rows whose protocol carries a live charge bit, so they are the ones
/// worth keeping warm: the bit is the only thing that can prove "charging" the
/// moment the hardware knows it.
const ASUS_PROVIDER: &str = "ASUS Omni · report 0x02 / 0x03";

/// The few fields one probe pass needs from a row.
struct WatchedRow {
    id: String,
    provider: String,
    trust: String,
    /// 蓝牙行的设备地址：Windows 不给充电位，只能拿它去问厂商的 GATT
    /// （`FFF0`/`FFF2`）。非蓝牙行是 `None`。
    address: Option<u64>,
    /// 当前表里的电量，用来判断厂商帧里的电量是否与系统属性不同（78 vs 77）。
    battery: Option<i32>,
    /// 华硕蓝牙键盘：只有它走「正在连接 / 已休眠 / 唤醒读真值」的规则。
    gatt_keyboard: bool,
    /// 当前是否已经是休眠状态（来自页面快照）。已休眠且没有新鲜帧时保持休眠，
    /// 不能每 12.5 秒又跳一次「正在连接」。
    asleep: bool,
    /// 鼠标：12 07 只在活动时零星出现，不能像键盘那样用 2.5s/10s 的 GATT 静默当休眠。
    is_mouse: bool,
    /// The Wired/Rf/Bt distinction has to survive the wake path too: a wired
    /// device that stops answering has been unplugged, a 2.4G one may just be
    /// asleep, and the power machine treats those differently.
    transport: vov_core::Transport,
}

/// vidpid → 蓝牙地址。Windows 的蓝牙列表枚举一次约 10~30ms，而快读循环
/// 每 150ms 就转一圈，所以缓存 30 秒；插拔线不会改变地址。
/// 按**显示名**找蓝牙地址，而不是 vidpid：合并后的行保留了接收器的
/// `0B05:1ACE`，而蓝牙节点的 vidpid 是 `0B05:1C27/1A74`，两者永远对不上。
/// `bt_localized` 负责把广播名（`ROG AZOTH X`）规范成行名（`ROG 夜魔 X`）。
fn bluetooth_address(name_zh: &str) -> Option<u64> {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, BTreeMap<String, u64>)>> = Mutex::new(None);
    const TTL: Duration = Duration::from_secs(30);

    let mut guard = CACHE.lock().ok()?;
    let stale = guard
        .as_ref()
        .map(|(at, _)| at.elapsed() >= TTL)
        .unwrap_or(true);
    if stale {
        let mut map = BTreeMap::new();
        for node in vov_hid::bt::read_all() {
            let Some(address) = u64::from_str_radix(node.address.trim(), 16).ok() else {
                continue;
            };
            let vidpid = node.vidpid.clone().unwrap_or_default();
            // 规范化后的名字才和行名可比；解析不出就退回原始广播名。
            let normalized = vov_hid::scan::bt_localized(&vidpid, &node.name)
                .map(|(zh, _, _)| zh.to_string())
                .unwrap_or_else(|| node.name.clone());
            map.insert(normalized, address);
        }
        // 诊断：这张表决定了蓝牙行能不能问到 GATT，30 秒最多一行。
        let summary: Vec<String> = map
            .iter()
            .map(|(name, address)| format!("{name}=0x{address:012X}"))
            .collect();
        edge_log(&format!("bt-address {}", summary.join(", ")));
        *guard = Some((Instant::now(), map));
    }
    // 每次轮询都写一行会把 edges.log 的 200 行窗口刷满（快轮询下每秒十几次），
    // 地址表刷新那行（bt-address）已经够定位；这里不再逐次记录。
    guard.as_ref().and_then(|(_, map)| map.get(name_zh).copied())
}

pub fn watch_wake(app: AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        // Rows that left a charge state recently, and when. Memory only; the
        // periodic read re-runs [discover], which restarts this thread, so losing
        // it costs at most one refresh interval of notice.
        let mut grace: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        // 蓝牙键盘连续多久拿不到厂商帧就认为它未激活：到时间后清掉电量与闪电，
        // 等用户按键唤醒它，再在下一轮用真实帧恢复（与官方应用表现一致）。
        let mut bt_silent: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        // 0 = 正常（稳定态），1 = 正在连接（过渡态）；以及进入连接态后持续收到
        // 「未充电」帧的起点，用来决定何时允许回到正常态。
        let mut bt_phase: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
        let mut bt_false_since: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        // Consecutive fast-probe misses per row. A 2.4G device that stops
        // answering has usually gone to its firmware sleep; the periodic read
        // only runs every 1-30 minutes and its slow rule needs 3 minutes, which
        // is why an ASUS keyboard sat "online" long after its own display said
        // asleep. Four misses at the fast cadence (about 2 s) are the same proof
        // the periodic scan uses, just delivered while it matters.
        let mut misses: std::collections::BTreeMap<String, u8> =
            std::collections::BTreeMap::new();
        let mut last_wait = 0u64;
        // The projected charge level only moves with the clock, so nothing else
        // in this loop would ever repaint it. One tick a minute is enough: at the
        // top of the curve a whole percent takes five minutes.
        let mut last_charge_tick = 0u64;
        loop {
            let now = vov_core::rules::now_millis() as u64;
            let mut charging: Vec<WatchedRow> = Vec::new();
            let mut sleepers: Vec<WatchedRow> = Vec::new();
            // A T7 GT that is off both the dock and the cable is not on the
            // device tree, so no WM_DEVICECHANGE fires when the cable goes in.
            // It still has to be watched: one link query a second while the
            // owner is active, one every 2.5 s while idle. This is the only
            // software signal the hardware exposes for "cable plugged".
            let mut t7_idle: Vec<WatchedRow> = Vec::new();
            // A row that is on power is the one that can lose the cable at any
            // moment; when one exists the fast pass drops to 250 ms instead of
            // waiting for the idle cadence. That is the unplug half of "the
            // vendor app notices instantly".
            let mut has_on_power = false;
            {
                let state = app.state::<AppState>();
                let Ok(store) = state.store.lock() else { break };
                let Ok(snapshot) = store.snapshot() else { break };
                for view in &snapshot.devices {
                    let on_power = matches!(view.state.as_str(), "charging" | "fullOnPower");
                    if on_power {
                        has_on_power = true;
                        grace.insert(view.device.id.clone(), now);
                    }
                    let recent = grace
                        .get(&view.device.id)
                        .map(|at| now.saturating_sub(*at) <= CHARGE_GRACE_MS)
                        .unwrap_or(false);
                    // 蓝牙行的 id 是接收器的锚点（`hid-0b05-1ace-…`），里面没有
                    // 蓝牙地址，只有 vidpid；所以每一轮拿 Windows 的蓝牙列表
                    // 反查一次地址，供 GATT 读充电位用。
                    let address = if view.device.conn == "bt" {
                        bluetooth_address(&view.device.name.zh)
                    } else {
                        None
                    };
                    let row = || WatchedRow {
                        id: view.device.id.clone(),
                        provider: view.device.provider.clone(),
                        trust: view.device.trust.clone(),
                        address,
                        battery: view.device.battery,
                        // 华硕蓝牙键盘与蓝牙鼠标都走同一套厂商 GATT 状态机
                        // （键盘 12 01 帧、鼠标 12 07 帧，各自解码器在 bt_gatt）。
                        gatt_keyboard: view.device.conn == "bt"
                            && view.device.vidpid.starts_with("0B05:")
                            && (view.device.device_type == "keyboard"
                                || view.device.device_type == "mouse"),
                        asleep: view.device.asleep,
                        is_mouse: view.device.device_type == "mouse",
                        transport: vov_core::Transport::from_conn(&view.device.conn, true),
                    };
                    // A charge-capable row stays warm even when it is off power:
                    // plugging a cable into the device does not touch the host's
                    // device tree, so no WM_DEVICECHANGE fires and the periodic
                    // scan is the only thing that would ever notice it. These are
                    // also the rows whose own charge bit proves "charging", which
                    // is why they are polled instead of guessed from a level.
                    // 蓝牙的华硕设备也算常热：插拔线在系统里没有任何事件，
                    // 只有主动问 GATT（`FFF2`）才知道在不在充电。
                    let warm = view.device.provider == ASUS_PROVIDER
                        || (view.device.conn == "bt" && view.device.vidpid.starts_with("0B05:"));
                    let is_t7 = view.device.id.contains("36f9")
                        || view.device.provider.contains("XIBERIA");
                    // 诊断：蓝牙行的分流条件只看一次（写多了会刷爆 edge.log）。
                    if view.device.conn == "bt" {
                        static SEEN: std::sync::atomic::AtomicBool =
                            std::sync::atomic::AtomicBool::new(false);
                        if !SEEN.swap(true, Ordering::Relaxed) {
                            edge_log(&format!(
                                "bt-row id={} conn={} vidpid={} provider={} address={:?} on_power={on_power} recent={recent} warm={warm} asleep={}",
                                view.device.id, view.device.conn, view.device.vidpid, view.device.provider, address, view.device.asleep
                            ));
                        }
                    }
                    if on_power || recent || warm {
                        charging.push(row());
                    } else if view.device.asleep {
                        sleepers.push(row());
                    } else if is_t7 {
                        t7_idle.push(row());
                    }
                }
                // Forget the grace of rows that went away entirely.
                grace.retain(|id, at| {
                    now.saturating_sub(*at) <= CHARGE_GRACE_MS
                        && snapshot.devices.iter().any(|view| &view.device.id == id)
                });
            }
            if charging.is_empty() && sleepers.is_empty() && t7_idle.is_empty() {
                break;
            }
            let mut changed_any = false;
            for row in charging
                .iter()
                .chain(sleepers.iter())
                .chain(t7_idle.iter())
            {
                // 蓝牙行的 id 指向接收器锚点，`probe_id` 在那里只会问 HID 端点——
                // 蓝牙模式下它必然不应答，于是充电位永远拿不到、还会被误判离线。
                // 有地址时改问厂商的 GATT（`FFF2` 的 byte8）；问不到就跳过这一轮，
                // 不拿「不知道」去覆盖上一轮的状态。
                let reading = if let Some(address) = row.address {
                    // 问得到：用设备的陈述。
                    // 问不到（例如鼠标的 `FFF2` 是另一套格式）：仍然报「在线但充电位未知」，
                    // **不能跳过**——跳过等于让上一次的「充电中」永远挂着，而用户看到的
                    // 是「拔了线充电标还在」。让状态机自己按无证据规则老化它。
                    // 已休眠的蓝牙键盘：没人按键时不主动读 GATT，免得不断唤醒它的蓝牙链路；
                    // 每 400ms 看一次系统最近有没有键鼠输入，有输入（按键唤醒）才去读。
                    if row.gatt_keyboard && row.asleep && !crate::taskbar::recent_input(3_000) {
                        continue;
                    }
                    let status = vov_hid::bt_gatt::status(address);
                    // 华硕蓝牙键盘：区分「稳定的设备陈述」与「只是记着上一次结论」。
                    // 没有新鲜帧时先进「正在连接」，而不是在 已休眠↔在线 之间来回跳；
                    // 连接态里只有真正的 Some(true) 才立刻进充电，或连续 10 秒稳定
                    // 未充电才回到在线；完全没有任何新鲜帧达 10 秒才判休眠（保留最后电量）。
                    if row.gatt_keyboard {
                        let phase = *bt_phase.get(&row.id).unwrap_or(&0);
                        let fresh = status.fresh;
                        // 只要设备回了任何已知厂商帧（例如鼠标的 51 36 心跳），它在说话：
                        // 不能因为没有 12 07 结论帧就误判休眠，也要能把已休眠的鼠标唤醒。
                        let heard = status.alive || fresh;
                        // 用户要求：从休眠唤醒必须重新读到真实帧（电量+充电位）才能更新界面；
                        // 心跳帧/旧结论只用于证明设备还在说话，不能拿旧电量直接当在线显示。
                        if row.asleep && !fresh {
                            continue;
                        }
                        // 鼠标 12 07 只在活动时零星出现：静默窗口按鼠标放宽（连接 60s、休眠 180s），
                        // 不再像键盘那样 2.5s/10s 就判。
                        let (connect_after, inactive_after) = if row.is_mouse {
                            (60_000u64, 180_000u64)
                        } else {
                            (BT_CONNECT_AFTER_MS, BT_INACTIVE_AFTER_MS)
                        };
                        if phase == 0 && !fresh && !heard {
                            // 已经睡了就保持休眠，等真正的厂商帧（fresh）把它唤醒；
                            // 否则会陷入 休眠→连接→休眠 的循环。
                            if row.asleep {
                                bt_silent.remove(&row.id);
                                continue;
                            }
                            let since = *bt_silent.entry(row.id.clone()).or_insert(now);
                            if now.saturating_sub(since) >= connect_after {
                                let state = app.state::<AppState>();
                                let changed = state
                                    .store
                                    .lock()
                                    .ok()
                                    .and_then(|mut store| store.mark_bluetooth_connecting(&row.id).ok())
                                    .unwrap_or(false);
                                bt_phase.insert(row.id.clone(), 1);
                                bt_false_since.remove(&row.id);
                                if changed {
                                    edge_log(&format!("id={} bluetooth connecting: no fresh vendor frame", row.id));
                                    changed_any = true;
                                }
                            }
                            continue;
                        }
                        if phase == 1 {
                            if fresh && status.charge == Some(true) {
                                bt_phase.insert(row.id.clone(), 0);
                                bt_false_since.remove(&row.id);
                                bt_silent.remove(&row.id);
                                // fall through: real charging frame -> apply immediately
                            } else if fresh || heard {
                                // device is talking but still says not charging: stay
                                // "connecting" until that is consistent for a while.
                                bt_silent.remove(&row.id);
                                let since = *bt_false_since.entry(row.id.clone()).or_insert(now);
                                if now.saturating_sub(since) < BT_CONNECT_STABLE_MS {
                                    continue;
                                }
                                bt_phase.insert(row.id.clone(), 0);
                                bt_false_since.remove(&row.id);
                                bt_silent.remove(&row.id);
                                // fall through: stable not-charging verdict
                            } else {
                                bt_false_since.remove(&row.id);
                                let since = *bt_silent.entry(row.id.clone()).or_insert(now);
                                if now.saturating_sub(since) >= inactive_after {
                                    let state = app.state::<AppState>();
                                    let changed = state
                                        .store
                                        .lock()
                                        .ok()
                                        .and_then(|mut store| store.mark_bluetooth_inactive(&row.id).ok())
                                        .unwrap_or(false);
                                    bt_phase.insert(row.id.clone(), 0);
                                    bt_silent.remove(&row.id);
                                    if changed {
                                        edge_log(&format!(
                                            "id={} bluetooth inactive: asleep, keeping last measured level until the keyboard wakes",
                                            row.id
                                        ));
                                        changed_any = true;
                                    }
                                }
                                continue;
                            }
                        }
                        if heard {
                            bt_silent.remove(&row.id);
                        }
                    }
                    // 厂商帧 byte5/byte10 是设备自己的电量（实测 77，与官方应用一致），
                    // 而 Windows 蓝牙属性同一时刻会报 78。只有与表里不同才写回，避免
                    // 每个轮询都把同一个数当新测量塞进样本环。
                    let battery = if status.battery.is_some() && status.battery != row.battery {
                        status.battery
                    } else {
                        None
                    };
                    Some(vov_hid::scan::QuickReading {
                        battery,
                        charge: status.charge,
                        connected: true,
                    })
                } else {
                    vov_hid::scan::probe_id(&row.id)
                };
                let Some(reading) = reading else { continue };
                if row.id.contains("36f9") {
                    t7_trace(&format!(
                        "probe id={} connected={} battery={:?} charge={:?}",
                        row.id, reading.connected, reading.battery, reading.charge
                    ));
                }
                // No answer is the periodic read's evidence for most rows, but an
                // ASUS row is polled here exactly because its FF AA / standby
                // answer is the device's own sleep statement. Waiting for the
                // periodic scan made the row lag minutes behind the hardware.
                if !reading.connected {
                    if row.provider == ASUS_PROVIDER {
                        let count = misses.entry(row.id.clone()).or_insert(0);
                        *count = count.saturating_add(1);
                        if *count >= 4 {
                            let state = app.state::<AppState>();
                            let changed = state
                                .store
                                .lock()
                                .ok()
                                .and_then(|mut store| store.mark_presence(&row.id, true).ok())
                                .unwrap_or(false);
                            if changed {
                                changed_any = true;
                            }
                        }
                    } else {
                        // A device that answered a moment ago and is silent now
                        // is reconnecting, not asleep. Feeding the miss is what
                        // lets the store age the row and the UI say "connecting";
                        // without it the 2.4G headset kept painting its last
                        // "100%" for the whole nine-second gap measured in
                        // %LOCALAPPDATA%/VOV/t7-trace.log (2026-12-11 22:03:32).
                        let at = vov_core::rules::now_millis() as u64;
                        let update =
                            vov_core::ReadingUpdate::new(None, &row.trust, &row.provider, at)
                                .with_online(false)
                                .with_transport(row.transport);
                        let state = app.state::<AppState>();
                        let applied = state
                            .store
                            .lock()
                            .ok()
                            .and_then(|mut store| store.apply_reading(&row.id, &update).ok());
                        let changed = applied.as_ref().map(|item| item.changed).unwrap_or(false);
                        if let Some(item) = &applied {
                            if power_edge(item.previous_power, item.power) {
                                edge_log(&format!(
                                    "id={} edge={:?}->{:?} level=none (no answer) provider={}",
                                    row.id, item.previous_power, item.power, row.provider
                                ));
                            }
                        }
                        if row.id.contains("36f9") {
                            t7_trace(&format!("miss applied id={} changed={changed}", row.id));
                        }
                        if changed {
                            changed_any = true;
                        }
                    }
                    continue;
                }
                misses.insert(row.id.clone(), 0);
                let at = vov_core::rules::now_millis() as u64;
                let update =
                    vov_core::ReadingUpdate::new(reading.battery, &row.trust, &row.provider, at)
                        .with_online(true)
                        .with_charge_flag(reading.charge)
                        .with_asleep(false)
                        .with_transport(row.transport);
                let state = app.state::<AppState>();
                let applied = state
                    .store
                    .lock()
                    .ok()
                    .and_then(|mut store| store.apply_reading(&row.id, &update).ok());
                let changed = applied.as_ref().map(|item| item.changed).unwrap_or(false);
                if let Some(item) = &applied {
                    if power_edge(item.previous_power, item.power) {
                        // The edge read itself: the level this pass measured, or
                        // "none" when the answer carries no level (a dock takes
                        // the level away but still proves power).
                        edge_log(&format!(
                            "id={} edge={:?}->{:?} level={:?} charge={:?} provider={}",
                            row.id,
                            item.previous_power,
                            item.power,
                            reading.battery,
                            reading.charge,
                            row.provider
                        ));
                    }
                }
                if row.id.contains("36f9") {
                    t7_trace(&format!("applied id={} changed={changed}", row.id));
                }
                if changed {
                    changed_any = true;
                }
            }
            if has_on_power && now.saturating_sub(last_charge_tick) >= CHARGE_TICK_MS {
                last_charge_tick = now;
                let ticked = {
                    let state = app.state::<AppState>();
                    state
                        .store
                        .lock()
                        .map(|mut store| store.charge_tick(now))
                        .unwrap_or(false)
                };
                if ticked {
                    changed_any = true;
                }
            }
            if changed_any {
                let snapshot = {
                    let state = app.state::<AppState>();
                    state.store.lock().ok().and_then(|store| store.snapshot().ok())
                };
                if let Some(snapshot) = snapshot {
                    let _ = app.emit("vov://state", &snapshot);
                    crate::band_host::refresh(&app);
                    crate::tray::refresh(&app, &snapshot);
                    // A window a projection moved is not a new reading, so the
                    // alert path below still only fires on real samples; the
                    // emit above is what repaints the digit.
                    crate::notify::after_read(&app, &snapshot);
                }
            }
            // The fastest active cadence wins: a charging row has to follow a
            // cable, a sleeping row has to follow the owner's hand.
            let charge_wait = if has_on_power {
                250
            } else if crate::taskbar::recent_input(INPUT_MS as i64) {
                CHARGE_POLL_FAST_MS
            } else {
                CHARGE_POLL_SLOW_MS
            };
            let wake_wait = if crate::taskbar::recent_input(1_000) {
                150
            } else {
                2_500
            };
            // The T7 idle watch is a real poll: 1 s while the owner is using the
            // machine, 2.5 s at rest. A faster loop for a device that is not on
            // power would keep its 2.4G radio awake and cost battery.
            let t7_wait = if crate::taskbar::recent_input(INPUT_MS as i64) {
                1_000
            } else {
                2_500
            };
            let has_gatt_keyboard = charging
                .iter()
                .chain(sleepers.iter())
                .chain(t7_idle.iter())
                .any(|row| row.gatt_keyboard);
            let mut wait = u64::MAX;
            if !charging.is_empty() {
                wait = wait.min(charge_wait);
            }
            if !sleepers.is_empty() {
                wait = wait.min(wake_wait);
            }
            if !t7_idle.is_empty() {
                wait = wait.min(t7_wait);
            }
            // 有蓝牙键盘在监控时，循环最多睡 400ms：休眠中不碰 GATT，只在用户按键
            // 后尽快（≤400ms）发现输入并去读帧。空转只是一次时间戳比较，开销可忽略。
            if has_gatt_keyboard {
                wait = wait.min(400);
            }
            if wait != last_wait {
                t7_trace(&format!(
                    "wait={wait} charging={} sleepers={} t7_idle={}",
                    charging.len(),
                    sleepers.len(),
                    t7_idle.len()
                ));
                last_wait = wait;
            }
            std::thread::sleep(Duration::from_millis(wait));
        }
        WATCHING.store(false, Ordering::SeqCst);
    });
}

/// Probe the T7 GT the moment the device tree changes.
///
/// A full scan takes hundreds of milliseconds and the arrival ladder can spend
/// several seconds before the first usable answer; the T7 GT only needs one
/// 64-byte question, and its link-down reply arrives in 1-2 ms. This thread asks
/// the row directly at 0/80/160/320/640/1200/2000 ms and applies the first real
/// answer, so plugging or unplugging the cable is reflected on the next frame
/// instead of on the next scan.
static TRANSITION_GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn kick_transition(app: &AppHandle) {
    let generation = TRANSITION_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    t7_trace(&format!("kick start gen={generation}"));
    let app = app.clone();
    std::thread::spawn(move || {
        let offsets = [0u64, 80, 160, 320, 640, 1_200, 2_000];
        let mut elapsed = 0u64;
        for offset in offsets {
            if TRANSITION_GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if offset > elapsed {
                std::thread::sleep(Duration::from_millis(offset - elapsed));
            }
            elapsed = offset;
            let rows: Vec<WatchedRow> = {
                let state = app.state::<AppState>();
                let Ok(store) = state.store.lock() else { return };
                let Ok(snapshot) = store.snapshot() else { continue };
                snapshot
                    .devices
                    .iter()
                    .filter(|view| {
                        view.device.id.contains("36f9")
                            || view.device.provider.contains("XIBERIA")
                    })
                    .map(|view| WatchedRow {
                        id: view.device.id.clone(),
                        provider: view.device.provider.clone(),
                        trust: view.device.trust.clone(),
                        address: None,
                        battery: view.device.battery,
                        gatt_keyboard: false,
                        asleep: view.device.asleep,
                        is_mouse: view.device.device_type == "mouse",
                        transport: vov_core::Transport::from_conn(&view.device.conn, true),
                    })
                    .collect()
            };
            let mut changed_any = false;
            for row in rows {
                let Some(reading) = vov_hid::scan::probe_id(&row.id) else { continue };
                t7_trace(&format!(
                    "kick offset={offset} connected={} battery={:?} charge={:?}",
                    reading.connected, reading.battery, reading.charge
                ));
                if !reading.connected {
                    continue;
                }
                let at = vov_core::rules::now_millis() as u64;
                let update =
                    vov_core::ReadingUpdate::new(reading.battery, &row.trust, &row.provider, at)
                        .with_online(true)
                        .with_charge_flag(reading.charge)
                        .with_asleep(false)
                        .with_transport(row.transport);
                let state = app.state::<AppState>();
                let changed = state
                    .store
                    .lock()
                    .ok()
                    .and_then(|mut store| store.apply_reading(&row.id, &update).ok())
                    .map(|applied| applied.changed)
                    .unwrap_or(false);
                if row.id.contains("36f9") {
                    t7_trace(&format!("applied id={} changed={changed}", row.id));
                }
                if changed {
                    changed_any = true;
                }
            }
            if changed_any {
                let snapshot = {
                    let state = app.state::<AppState>();
                    state.store.lock().ok().and_then(|store| store.snapshot().ok())
                };
                if let Some(snapshot) = snapshot {
                    let _ = app.emit("vov://state", &snapshot);
                    crate::band_host::refresh(&app);
                    crate::tray::refresh(&app, &snapshot);
                    crate::notify::after_read(&app, &snapshot);
                }
            }
        }
    });
}

/// Scan, then make the device table match the hardware that was read.
///
/// One path for every reader action: the tray's 立即刷新 and the settings' 重新扫描
/// both land here, so "real hardware only" holds whichever button was pressed.
/// Three steps, in order:
///
/// 1. purge the M1 sample rows (the devices.seed.json ids). VOV shows what it
///    actually read, so the sample table is a migration, not content;
/// 2. fold every answer into the row that already covers the endpoint, or create
///    the row the endpoint is missing. A device the receiver says is paired but
///    which does not answer (asleep/off) keeps its last level and only goes
///    asleep — it is never treated as 0%;
/// 3. record the read, log what moved, and refresh the tray and the UI.
/// One scan, started while WebView2 is still booting.
///
/// The enumeration is Win32 I/O plus protocol waits; none of it needs the event
/// loop, so it overlaps the browser start instead of following it. `discover`
/// consumes this result when it is still fresh, which is what lets the band paint
/// real levels on its first frame after a login launch.
static PREFETCH: Mutex<Option<(Instant, vov_hid::scan::Scan)>> = Mutex::new(None);
static PREFETCHING: AtomicBool = AtomicBool::new(false);

pub fn prefetch_start() {
    if PREFETCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        crate::boot::mark("scan-prefetch-begin");
        let scan = vov_hid::scan::scan();
        crate::boot::mark(&format!("scan-prefetch-done:{}dev", scan.devices.len()));
        if let Ok(mut slot) = PREFETCH.lock() {
            *slot = Some((Instant::now(), scan));
        }
        PREFETCHING.store(false, Ordering::SeqCst);
    });
}

fn take_prefetched() -> Option<vov_hid::scan::Scan> {
    let mut slot = PREFETCH.lock().ok()?;
    let (at, scan) = slot.take()?;
    if at.elapsed() > Duration::from_secs(20) {
        return None;
    }
    Some(scan)
}

/// Wait for the startup scan when it is still running: scanning a second time in
/// parallel would double the USB traffic and hand the store two racing results.
fn take_prefetch_waiting(max: Duration) -> Option<vov_hid::scan::Scan> {
    let deadline = Instant::now() + max;
    loop {
        if let Some(scan) = take_prefetched() {
            return Some(scan);
        }
        if !PREFETCHING.load(Ordering::SeqCst) {
            // The prefetch finished but its result was already taken (or it
            // failed): one scan of our own is the honest fallback.
            return take_prefetched();
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn discover(app: &AppHandle) -> CmdResult<Snapshot> {
    let started = std::time::Instant::now();
    crate::boot::mark("discover-begin");
    let scan = match take_prefetch_waiting(Duration::from_millis(2500)) {
        Some(scan) => {
            crate::boot::mark(&format!("discover-prefetch:{}dev", scan.devices.len()));
            scan
        }
        None => {
            crate::boot::mark("discover-scan-begin");
            let scan = vov_hid::scan::scan();
            crate::boot::mark(&format!("discover-scan-done:{}dev", scan.devices.len()));
            scan
        }
    };
    let state = app.state::<AppState>();
    let mut store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;

    let purged = store
        .purge_seed_devices()
        .map_err(|error| format!("E_DISCOVER: {error}"))?;

    let mut applied = 0usize;
    let mut added = 0usize;
    let mut quiet = 0usize;
    let mut failed = 0usize;
    // A pass that reached a device but changed nothing is not a failed pass; the
    // counters below keep those two apart instead of folding both into "quiet".
    let mut read_only = 0usize;
    // Every row this scan could have spoken for. A row that is not in here after
    // the loop is hardware that is no longer attached (a receiver that was
    // unplugged, a Bluetooth device that was removed), and it must not keep a
    // live-looking chip: see the sweep below.
    let mut touched: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for candidate in &scan.devices {
        let provider = provider_label(&candidate.protocol);
        let transport = transport_of(candidate);
        match known_for(&store, candidate) {
            Some(id) => {
                touched.insert(id.clone());
                // A row created before its brand was known (FlyDigi before
                // 0.8.0) must adopt the brand now; a refresh otherwise only
                // touches the reading.
                let expected = brand_for(&candidate.vidpid, &candidate.product);
                if let Ok(true) = store.adopt_brand(&id, &expected) {
                    applied += 1;
                }
                // 同一台设备换了链路也要更新那一行的标签，否则有线连接会一直
                // 显示成 2.4G。
                if let Ok(true) =
                    store.set_conn_label(&id, &candidate.conn, transport_label(&candidate.conn))
                {
                    applied += 1;
                }
                // 华硕蓝牙键盘的「正在连接 / 已休眠」由 watch_wake 统一管理。
                // discover 只要没拿到电量或充电位，就不要用一次空回答把 connecting/asleep
                // 翻回 online——那会让插线过渡时出现「休眠↔在线」来回跳。
                if candidate.conn == "bt"
                    && candidate.vidpid.to_ascii_uppercase().starts_with("0B05:")
                    && (candidate.kind == "keyboard" || candidate.kind == "mouse")
                    && candidate.charge_flag.is_none()
                    && candidate.battery.is_none()
                {
                    continue;
                }
                // Every candidate goes through apply_reading, including one that
                // did not answer: "no answer" is a signal (S3) that the power
                // machine needs, and the level stays `None` so the last real
                // reading is not erased.
                let update = vov_core::ReadingUpdate::new(
                    candidate.battery,
                    &candidate.trust,
                    &provider,
                    vov_core::rules::now_millis() as u64,
                )
                .with_charge_flag(candidate.charge_flag)
                .with_online(candidate.connected)
                .with_asleep(!candidate.connected)
                .with_transport(transport);
                match store.apply_reading(&id, &update) {
                    Ok(result) if result.changed => applied += 1,
                    Ok(result) if result.read => read_only += 1,
                    Ok(_) => quiet += 1,
                    Err(error) => {
                        eprintln!("E_DISCOVER: cannot update {id}: {error}");
                        failed += 1;
                    }
                }
            }
            None => {
                let device = Device {
                    id: candidate.id.clone(),
                    name: LocalizedText {
                        zh: candidate.name_zh.clone(),
                        en: candidate.name_en.clone(),
                    },
                    brand: brand_for(&candidate.vidpid, &candidate.product),
                    device_type: if candidate.kind == "unknown" {
                        "receiver".to_string()
                    } else {
                        candidate.kind.clone()
                    },
                    conn: candidate.conn.clone(),
                    bt: if candidate.conn == "bt" {
                        "Bluetooth".to_string()
                    } else {
                        "2.4G".to_string()
                    },
                    // A paired device that did not answer has no level: the row
                    // is created empty and asleep instead of at 0%.
                    battery: candidate.battery.map(|value| value.clamp(0, 100)),
                    // A brand new row has no verdict yet. The machine below fills
                    // it on this very pass if the device answered.
                    charging: false,
                    power: vov_core::PowerState::Unknown,
                    asleep: !candidate.connected,
                    connecting: false,
                    pinned: false,
                    pin_seq: 0,
                    trust: candidate.trust.clone(),
                    drain: 2.6,
                    provider: provider.clone(),
                    vidpid: candidate.vidpid.clone(),
                    // A brand new row has no history yet; the pass below fills
                    // it if the device answered.
                    battery_at: 0,
                    rise_at: 0,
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
                };
                let id = candidate.id.clone();
                touched.insert(id.clone());
                match store.upsert_device(device) {
                    Ok(()) => {
                        // The row exists now, so the same reading can drive the
                        // power machine and the sample ring that the update path
                        // uses. Skipping this would leave a new device Unknown
                        // until the next refresh, which reads as "the app does
                        // not know" for something it just measured.
                        let update = vov_core::ReadingUpdate::new(
                            candidate.battery,
                            &candidate.trust,
                            &provider,
                            vov_core::rules::now_millis() as u64,
                        )
                        .with_charge_flag(candidate.charge_flag)
                        .with_online(candidate.connected)
                        .with_asleep(!candidate.connected)
                        .with_transport(transport);
                        if let Err(error) = store.apply_reading(&id, &update) {
                            eprintln!("E_DISCOVER: cannot seed {id}: {error}");
                        }
                        added += 1;
                    }
                    Err(error) => {
                        eprintln!("E_DISCOVER: cannot add {}: {error}", candidate.id);
                        failed += 1;
                    }
                }
            }
        }
    }

    // A row whose hardware is gone must stop claiming to be online.
    //
    // `discover` only folds the candidates the scan returned, so an endpoint that
    // disappeared was never told "you did not answer": the row kept the verdict
    // and the level of its last pass and — now that the band draws sleeping
    // devices too — stayed on the taskbar as a live chip for a receiver that was
    // unplugged.
    //
    // Only a pass that enumerated nothing (`scan.devices` empty) is a failed
    // enumeration. `scan.errors` is per-endpoint (a pairing page that did not
    // answer, a channel with no slot) and says nothing about the endpoints that
    // did come back — skipping the sweep for those kept a **wired** row on
    // "charging" after the cable was pulled, because the unplugged endpoint is
    // exactly the one that stops appearing. An estimated row has no reader at
    // all and is the user's number, not a measurement, so it is left alone; a
    // hidden row is a user decision.
    let mut gone = 0usize;
    if !scan.devices.is_empty() {
        let now = vov_core::rules::now_millis() as u64;
        // Rows the scan no longer produced split into two kinds, and they must
        // not be treated the same way:
        //   · a Bluetooth row that duplicates a receiver row is not hardware
        //     that went away — the merge folded it into the receiver row, so
        //     the copy has to disappear or the band keeps two identical chips;
        //   · anything else really is gone and only stops claiming to be online.
        let receiver_rows: Vec<(String, String)> = store
            .devices()
            .iter()
            .filter(|device| !device.id.starts_with("bt-"))
            .map(|device| (device.name.zh.clone(), device.device_type.clone()))
            .collect();

        // 改名之后，旧名字那条记录还躺在 state 里：它的名字能规范化成另一个值，
        // 说明是旧版本写下的自己。名字是合并键，留着它就等于多一行（实测：
        // 蓝牙鼠标从「ROG GIII WIRELESS AIMPOINT」改成「ROG 战刃 3 AP」后变两行）。
        // 删掉它，下一轮扫描会用新名字重建，和接收器行并成一行。
        let stale_names: Vec<String> = store
            .devices()
            .iter()
            .filter(|device| device.id.starts_with("bt-"))
            .filter(|device| {
                vov_hid::scan::bt_localized("", device.name.en.as_str())
                    .map(|(zh, en, _)| zh != device.name.zh || en != device.name.en)
                    .unwrap_or(false)
            })
            .map(|device| device.id.clone())
            .collect();
        for id in &stale_names {
            let _ = store.remove_device(id);
        }

        let orphans: Vec<(String, String, String, vov_core::Transport, String, String)> = store
            .devices()
            .iter()
            .filter(|device| !touched.contains(&device.id))
            .filter(|device| {
                !device.hidden && !device.vidpid.is_empty() && device.trust != "estimated"
            })
            .map(|device| {
                (
                    device.id.clone(),
                    device.provider.clone(),
                    device.trust.clone(),
                    // No pairing slot backs a row that is not in the scan: the
                    // receiver itself is gone, so this is "hardware removed",
                    // not "device asleep behind a live receiver".
                    vov_core::Transport::from_conn(&device.conn, false),
                    device.name.zh.clone(),
                    device.device_type.clone(),
                )
            })
            .collect();
        for (id, provider, trust, transport, name_zh, kind) in orphans {
            let merged_copy = id.starts_with("bt-")
                && receiver_rows
                    .iter()
                    .any(|(zh, device_type)| *zh == name_zh && *device_type == kind);
            if merged_copy {
                match store.remove_device(&id) {
                    Ok(true) => gone += 1,
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("E_DISCOVER: cannot retire duplicate {id}: {error}");
                        failed += 1;
                    }
                }
                continue;
            }
            let update = vov_core::ReadingUpdate::new(None, &trust, &provider, now)
                .with_online(false)
                // Asleep, not merely offline: the band draws a sleeping device
                // with its hollow marker instead of as a live chip (a row left
                // "online but offline" painted exactly like a working one).
                .with_asleep(true)
                .with_transport(transport);
            match store.apply_reading(&id, &update) {
                Ok(result) if result.changed => gone += 1,
                Ok(_) => {}
                Err(error) => {
                    eprintln!("E_DISCOVER: cannot retire {id}: {error}");
                    failed += 1;
                }
            }
        }
    }

    let elapsed = started.elapsed().as_millis() as i64;
    store
        .record_read(elapsed)
        .map_err(|error| format!("E_READ: {error}"))?;
    let purge_zh = if purged { " · 已清理示例设备" } else { "" };
    let purge_en = if purged { " · sample devices purged" } else { "" };
    let zh = format!(
        "读取完成：{applied} 台更新 · {added} 台新增 · {read_only} 台读到了但无变化 · {quiet} 台没读到 · {gone} 台已不在 · {failed} 次写入失败 · {} 个端点 · {elapsed}ms{purge_zh}",
        scan.devices.len()
    );
    let en = format!(
        "Read done: {applied} updated · {added} added · {read_only} read unchanged · {quiet} not read · {gone} no longer attached · {failed} write failures · {} endpoints · {elapsed}ms{purge_en}",
        scan.devices.len()
    );
    store
        .add_log("read", &zh, &en)
        .map_err(|error| format!("E_LOG: {error}"))?;
    let snapshot = store.snapshot().map_err(|error| format!("E_SNAPSHOT: {error}"))?;
    drop(store);
    let _ = app.emit("vov://state", &snapshot);
    crate::band_host::refresh(app);
    crate::tray::refresh(app, &snapshot);
    // The notification engine runs on every read, after the store lock is gone:
    // this is the consumer notifyEnabled / threshold / fullAlert / dnd /
    // gameDefer were missing.
    crate::notify::after_read(app, &snapshot);
    // A row that just went asleep starts its fast wake watch; the guard makes a
    // second refresh while it runs a no-op.
    watch_wake(app.clone());
    Ok(snapshot)
}

/// The 立即读取 / 立即刷新 entry point. The command layer and the tray already call
/// this name; it is the same discover pass, so both buttons behave identically.
pub fn refresh_now(app: &AppHandle) -> CmdResult<Snapshot> {
    discover(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every brand brand_for() can return must exist in brands.json.
    ///
    /// Regression guard for 2026-12-11: 37D7 mapped to "flydigi", the table had
    /// no such key, and every FlyDigi BS2 Pro insert failed validation with
    /// "unknown brand" — the scan saw five endpoints, added four, and the fifth
    /// only ever showed up as "1 次写入失败" in the read log. Walking both tables
    /// covers the whole brand set now, not just the vendors that were tested.
    #[test]
    fn every_brand_the_probe_returns_exists_in_the_data() {
        let data = vov_core::DataBundle::embedded().expect("embedded data");
        for (needle, brand) in BRAND_NAMES {
            assert!(
                data.brands.contains_key(*brand),
                "name fragment {needle} maps to {brand}, which brands.json does not contain"
            );
        }
        for (vid, brand) in BRAND_VIDS {
            assert!(
                data.brands.contains_key(*brand),
                "vendor {vid} maps to {brand}, which brands.json does not contain"
            );
        }
        let vids = [
            "0B05:1ACE",
            "046D:C094",
            "1532:007E",
            "1038:1234",
            "057E:2009",
            "045E:0B13",
            "054C:0CE6",
            "36F9:F009",
            "35F0:0001",
            "373B:0001",
            "37D7:1002",
            "0000:0000",
        ];
        for vidpid in vids {
            let brand = brand_for(vidpid, "test");
            assert!(
                data.brands.contains_key(&brand),
                "brand_for({vidpid}) = {brand}, which brands.json does not contain"
            );
        }
    }

    /// The product string decides before the vendor id does, so one vendor that
    /// makes both controllers and office mice keeps both marks.
    #[test]
    fn the_product_name_wins_over_the_vendor_table() {
        assert_eq!(brand_for("1234:5678", "Rapoo V300 Wireless"), "rapoo");
        assert_eq!(brand_for("1234:5678", "Turtle Beach Stealth 700"), "turtlebeach");
        assert_eq!(brand_for("1234:5678", "Microsoft Basic Optical Mouse"), "microsoft");
        assert_eq!(brand_for("045E:0B13", "Xbox Wireless Controller"), "xbox");
        assert_eq!(brand_for("1234:5678", "Nothing Here"), "unknown");
    }
}
