//! M6: the real readers, wired to the app.
//!
//! A *scan* is read-only and never touches the device table: it lists what is
//! attached and what each protocol answered. A *refresh* folds those answers into
//! the rows the table already owns. The *wizard* is the only path that adds a row,
//! because adding a device is a user decision, not a side effect.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use vov_core::protocols::{self, asus_omni, hidpp, xiberia, Step};
use vov_core::{Device, LocalizedText, Snapshot, StateStore};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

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

fn brand_for(vidpid: &str, product: &str) -> String {
    let vid = vidpid
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let known = match vid.as_str() {
        "0B05" => "rog",
        "046D" => "logitech",
        "1532" => "razer",
        "1038" => "steelseries",
        "057E" => "nintendo",
        "045E" => "xbox",
        "054C" => "sony",
        // 36F9 is XIBERIA's own vendor id (the 西伯利亚 T7 GT reports it).
        "36F9" => "siberia",
        "35F0" => "siberia",
        "373B" => "mchose",
        // 37D7: FlyDigi. The BS2 Pro reports 37D7:1002; 0.8.0 gave it a
        // brands.json entry so the row stops reading "未知".
        "37D7" => "flydigi",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let lower = product.to_ascii_lowercase();
    if lower.contains("rog") || lower.contains("azoth") {
        return "rog".to_string();
    }
    "unknown".to_string()
}

fn provider_label(protocol: &str) -> String {
    match protocol {
        asus_omni::ID => "ASUS Omni · report 0x02 / 0x03".to_string(),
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
                pinned: false,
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

/// One watcher while any row is asleep.
///
/// A sleeping peripheral does not announce that it woke: the receiver simply
/// starts answering again. Waiting for the next full refresh meant up to a
/// minute of a wrong "asleep" row after the owner picked the mouse up, so this
/// loop probes only the sleeping rows (one lightweight query each) and applies
/// the first real answer. A full scan is not used: it costs about a second.
static WATCHING: AtomicBool = AtomicBool::new(false);

pub fn watch_wake(app: AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        loop {
            let sleepers: Vec<(String, String, String)> = {
                let state = app.state::<AppState>();
                let Ok(store) = state.store.lock() else { break };
                let Ok(snapshot) = store.snapshot() else { break };
                snapshot
                    .devices
                    .iter()
                    .filter(|view| view.device.asleep)
                    .map(|view| {
                        (
                            view.device.id.clone(),
                            view.device.provider.clone(),
                            view.device.trust.clone(),
                        )
                    })
                    .collect()
            };
            if sleepers.is_empty() {
                break;
            }
            let mut woke = false;
            for (id, provider, trust) in &sleepers {
                let Some(reading) = vov_hid::scan::probe_id(id) else { continue };
                if !reading.connected {
                    continue;
                }
                let now = vov_core::rules::now_millis() as u64;
                let update = vov_core::ReadingUpdate::new(reading.battery, trust, provider, now)
                    .with_online(true)
                    .with_charge_flag(reading.charge)
                    .with_asleep(false);
                let state = app.state::<AppState>();
                let changed = state
                    .store
                    .lock()
                    .ok()
                    .and_then(|mut store| store.apply_reading(id, &update).ok())
                    .map(|applied| applied.changed)
                    .unwrap_or(false);
                if changed {
                    woke = true;
                }
                if crate::taskbar::recent_input(250) {
                    // The owner is using the mouse right now; move to the next
                    // sleeping row without waiting out the slow tick.
                    continue;
                }
            }
            if woke {
                let snapshot = {
                    let state = app.state::<AppState>();
                    state.store.lock().ok().and_then(|store| store.snapshot().ok())
                };
                if let Some(snapshot) = snapshot {
                    let _ = app.emit("vov://state", &snapshot);
                    crate::tray::refresh(&app, &snapshot);
                }
            }
            // While the owner is at the mouse, check often enough to show a
            // woken device in well under a second. With no input the same probe
            // runs rarely, so an off controller does not keep a core awake.
            std::thread::sleep(Duration::from_millis(if crate::taskbar::recent_input(1000) {
                150
            } else {
                2500
            }));
        }
        WATCHING.store(false, Ordering::SeqCst);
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
pub fn discover(app: &AppHandle) -> CmdResult<Snapshot> {
    let started = std::time::Instant::now();
    let scan = vov_hid::scan::scan();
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
    for candidate in &scan.devices {
        let provider = provider_label(&candidate.protocol);
        let transport = transport_of(candidate);
        match known_for(&store, candidate) {
            Some(id) => {
                // A row created before its brand was known (FlyDigi before
                // 0.8.0) must adopt the brand now; a refresh otherwise only
                // touches the reading.
                let expected = brand_for(&candidate.vidpid, &candidate.product);
                if let Ok(true) = store.adopt_brand(&id, &expected) {
                    applied += 1;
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
                    pinned: false,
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
                };
                let id = candidate.id.clone();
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

    let elapsed = started.elapsed().as_millis() as i64;
    store
        .record_read(elapsed)
        .map_err(|error| format!("E_READ: {error}"))?;
    let purge_zh = if purged { " · 已清理示例设备" } else { "" };
    let purge_en = if purged { " · sample devices purged" } else { "" };
    let zh = format!(
        "读取完成：{applied} 台更新 · {added} 台新增 · {read_only} 台读到了但无变化 · {quiet} 台没读到 · {failed} 次写入失败 · {} 个端点 · {elapsed}ms{purge_zh}",
        scan.devices.len()
    );
    let en = format!(
        "Read done: {applied} updated · {added} added · {read_only} read unchanged · {quiet} not read · {failed} write failures · {} endpoints · {elapsed}ms{purge_en}",
        scan.devices.len()
    );
    store
        .add_log("read", &zh, &en)
        .map_err(|error| format!("E_LOG: {error}"))?;
    let snapshot = store.snapshot().map_err(|error| format!("E_SNAPSHOT: {error}"))?;
    drop(store);
    let _ = app.emit("vov://state", &snapshot);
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
