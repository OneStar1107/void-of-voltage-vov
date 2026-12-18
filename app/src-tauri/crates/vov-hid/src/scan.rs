//! One pass over every endpoint VOV can read, returned as candidates.
//!
//! A scan never writes the device table and never writes a peripheral setting:
//! it opens collections read/write only because a *query* has to be written to
//! be answered, sends nothing but the query reports the protocol modules emit,
//! and closes everything before returning.

use std::time::Instant;

use serde::Serialize;
use vov_core::protocols::{asus_omni, crociris_x7, eightbitdo, hid_battery, hidpp, sony_gamepad, sony_inzone as sony, xiberia, Reading, Step};

use crate::hid;

/// One device a scan found.
#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    /// Stable probe id, safe to persist and to hand back to the app.
    pub id: String,
    pub vidpid: String,
    /// The endpoint's own product string, verbatim, so the diagnostic stays
    /// traceable. Display text is [Candidate::name_zh] / [Candidate::name_en].
    pub product: String,
    /// Localized display name the device table should carry.
    pub name_zh: String,
    pub name_en: String,
    pub instance: String,
    /// asus-omni | hidpp | xiberia | hid-battery
    pub protocol: String,
    /// mouse | keyboard | headset | gamepad | receiver | unknown
    pub kind: String,
    /// Logical model identity shared by the wired, 2.4G and Bluetooth endpoints
    /// of one model (e.g. `asus-azoth-x`). `None` means "not declared": the
    /// merge falls back to the localized name + kind, still under the
    /// uniqueness guard. Only evidence-backed pairs may declare one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_key: Option<String>,
    /// rf | bt | usb
    pub conn: String,
    pub battery: Option<i32>,
    /// S1 verbatim: the device's own charge bit, or `None` when its protocol has
    /// no such field. Never a `bool` standing in for "unknown".
    pub charge_flag: Option<bool>,
    /// Protocol-level trust for a reading that worked: verified | documented.
    pub trust: String,
    /// Windows says the device is currently connected; false means the value is
    /// the last one it reported (the app greys it as asleep).
    pub connected: bool,
    /// Wall-clock time when this endpoint's answer was actually obtained.
    /// Preserved through the startup prefetch so a late write cannot extend online life.
    pub sampled_at_ms: Option<u64>,
    /// ASCII diagnostic that ends up in the state log.
    pub note: String,
}

impl Candidate {
    /// A USB endpoint that is present, answers as a power-only peripheral and
    /// explicitly has no battery channel. Only protocols marked here may claim
    /// this; a battery-capable reader that failed stays Unknown (—) instead.
    pub fn is_wired_only(&self) -> bool {
        self.conn == "usb"
            && self.connected
            && self.battery.is_none()
            && self.charge_flag.is_none()
            && matches!(self.protocol.as_str(), "xinput" | "wired-hid")
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Scan {
    pub devices: Vec<Candidate>,
    /// One line per endpoint that was found but could not be read.
    pub errors: Vec<String>,
    pub elapsed_ms: u64,
}

trait Driver {
    fn start(&mut self) -> Step;
    fn feed(&mut self, report: &[u8]) -> Step;
}

impl Driver for asus_omni::Driver {
    fn start(&mut self) -> Step {
        asus_omni::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        asus_omni::Driver::feed(self, report)
    }
}

impl Driver for hidpp::Driver {
    fn start(&mut self) -> Step {
        hidpp::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        hidpp::Driver::feed(self, report)
    }
}

impl Driver for hid_battery::Driver {
    fn start(&mut self) -> Step {
        hid_battery::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        hid_battery::Driver::feed(self, report)
    }
}

impl Driver for xiberia::Driver {
    fn start(&mut self) -> Step {
        xiberia::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        xiberia::Driver::feed(self, report)
    }
}

/// Drive one protocol conversation: write what it asks for, hand back what comes
/// in, stop when it produces a reading or refuses.
fn converse(driver: &mut dyn Driver, info: &hid::DeviceInfo, timeout_ms: u32) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    let mut step = driver.start();
    for _ in 0..12 {
        match step {
            Step::Send(report) => {
                let length = info.input_len.max(64) as usize;
                // HID 要求写入长度等于这个端点的 OutputReportByteLength：
                // 接收器通道 64 字节，有线键盘 65 字节。协议报文补零到该长度。
                let mut frame = report;
                let wanted = info.output_len as usize;
                if wanted > frame.len() {
                    frame.resize(wanted, 0);
                }
                device.write_report(&frame)?;
                std::thread::sleep(std::time::Duration::from_millis(8));
                let answer = device.read_report(length, timeout_ms)?;
                step = driver.feed(&answer);
            }
            Step::Done(reading) => return Ok(reading),
            Step::Fail(error) => return Err(error.text()),
        }
    }
    Err("E_PROTO: the protocol never settled".to_string())
}

fn kind_for_page(page: u16) -> &'static str {
    match page {
        0xFF00 => "keyboard",
        0xFF01 => "mouse",
        _ => "unknown",
    }
}

/// Peripheral kind from the product name. This is a naming heuristic on purpose:
/// it only picks the icon and the type label, and an honest "unknown" is better
/// than a wrong guess, so an unmatched name stays unknown.
fn kind_from_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    const KEYBOARD: [&str; 9] = [
        "keyboard", "azoth", "falchion", "strix scope", "claymore", "apex", "夜魔", "键盘", "k99",
    ];
    const MOUSE: [&str; 9] = [
        "mouse", "gladius", "harpe", "keris", "spatha", "chakram", "pugio", "impact", "鼠标",
    ];
    const GAMEPAD: [&str; 6] = ["controller", "gamepad", "xbox", "dualsense", "手柄", "flydigi"];
    const HEADSET: [&str; 6] = ["headset", "headphone", "pelta", "cetra", "耳机", "耳麦"];
    if KEYBOARD.iter().any(|token| lower.contains(token)) {
        return "keyboard";
    }
    if MOUSE.iter().any(|token| lower.contains(token)) {
        return "mouse";
    }
    if GAMEPAD.iter().any(|token| lower.contains(token)) {
        return "gamepad";
    }
    if HEADSET.iter().any(|token| lower.contains(token)) {
        return "headset";
    }
    "unknown"
}

/// Device kind from the HID top-level collection usage, the OS's own signal of
/// what a collection is. Used when the product string has no useful word
/// (e.g. "USB Receiver" or a short vendor code).
fn kind_from_collection(usage_page: u16, usage: u16, name: &str) -> &'static str {
    let by_name = kind_from_name(name);
    if by_name != "unknown" {
        return by_name;
    }
    match (usage_page, usage) {
        (0x0001, 0x0001) | (0x0001, 0x0002) => "mouse",
        (0x0001, 0x0006) | (0x0001, 0x0007) => "keyboard",
        (0x0001, 0x0004) | (0x0001, 0x0005) | (0x0001, 0x0008) => "gamepad",
        (0x000C, _) => "headset",
        _ => "unknown",
    }
}

/// Public alias used by the AI adaptation assistant candidate list.
pub fn kind_for_collection(usage_page: u16, usage: u16, name: &str) -> &'static str {
    kind_from_collection(usage_page, usage, name)
}

/// Bluetooth SIG profile ids that make a paired device a peripheral VOV cares
/// about: HID over GATT, and the audio profiles a headset publishes.
fn peripheral_profile(services: &[u16]) -> bool {
    services
        .iter()
        .any(|service| matches!(service, 0x1812 | 0x1108 | 0x110B | 0x111E | 0x184E | 0x111F | 0x1843))
}

// ---------- ASUS Omni pairing table ----------

/// The product ids this build knows inside a pairing table, and the channel each
/// one answers on.
///
/// 0x1C25 is the ROG Azoth X keyboard (the 夜魔 X sold here), 0x1A72 the ROG
/// Gladius III Wireless AimPoint mouse. Both were read out of the pairing table
/// of the receiver on this machine: 01 A0 00 00 answered
/// 01 A0 00 02 00 | 25 1C 02 04 | 72 1A 03 05 ...
pub const PAIRED_KEYBOARD_PID: u16 = 0x1C25;
pub const PAIRED_MOUSE_PID: u16 = 0x1A72;

/// Logical model keys shared by the wired, 2.4G and Bluetooth endpoints of one
/// model. The wired pairing was observed on this machine (1C24 ↔ 1C25,
/// 1A70 ↔ 1A72); the Bluetooth PIDs are the ones bt_localized knows.
pub const MODEL_ASUS_AZOTH_X: &str = "asus-azoth-x";
pub const MODEL_ASUS_GLADIUS3_AP: &str = "asus-gladius3-ap";

/// The channel a known product id belongs to.
fn known_pid_page(pid: u16) -> Option<u16> {
    match pid {
        PAIRED_KEYBOARD_PID => Some(asus_omni::PAGE_KEYBOARD),
        PAIRED_MOUSE_PID => Some(asus_omni::PAGE_MOUSE),
        _ => None,
    }
}

/// The pairing-table slot that belongs to one battery channel.
///
/// Two independent signals, both observed on the receiver here: the slot's
/// channel byte names the report id of the channel that answers for the device
/// (0x02 keyboard, 0x03 mouse) and therefore its usage page, and the product id
/// is a known keyboard or mouse. A receiver with only a mouse paired therefore
/// has no keyboard slot, which is exactly what keeps a phantom keyboard row out
/// of the table.
fn paired_slot_for(slots: &[asus_omni::PairedSlot], page: u16) -> Option<asus_omni::PairedSlot> {
    slots.iter().copied().find(|slot| {
        slot.channel_page() == Some(page) || known_pid_page(slot.pid) == Some(page)
    })
}

/// The receiver a collection belongs to.
///
/// [crate::hid::DeviceInfo::key] drops the &colNN segment, but the interface path
/// still ends in &0&000N: on the receiver here 0xFF02 reports ...&0&0000, 0xFF00
/// ...&0&0001 and 0xFF01 ...&0&0002. Cutting at &0& leaves the interface path of
/// the receiver itself, which all three channels share, while two different
/// receivers keep their own instance hash and stay apart.
fn receiver_key(key: &str) -> &str {
    key.split("&0&").next().unwrap_or(key)
}

/// Read one receiver's pairing table.
///
/// The answer is not a battery reading, so this does not go through the driver:
/// it writes the documented query, reads one 64-byte report and hands it to the
/// parser. An answer without a single slot is an error, not an empty receiver.
fn read_pairing_table(info: &hid::DeviceInfo) -> Result<Vec<asus_omni::PairedSlot>, String> {
    let device = hid::open(&info.path)?;
    let length = info.input_len.max(asus_omni::REPORT_LEN as u16) as usize;
    device.write_report(&asus_omni::pairing_query())?;
    std::thread::sleep(std::time::Duration::from_millis(8));
    let answer = device.read_report(length, 500)?;
    let slots = asus_omni::parse_paired_slots(&answer);
    if slots.is_empty() {
        return Err("the pairing table answered without a slot".to_string());
    }
    Ok(slots)
}

/// Localized name for a receiver channel.
fn asus_names(pid: Option<u16>, page: u16) -> (String, String) {
    match pid {
        Some(PAIRED_KEYBOARD_PID) | Some(asus_omni::PID_WIRED_KEYBOARD) => {
            // 有线键盘与接收器里的键盘通道是同一台设备，名字必须一致，
            // 否则合并时会被当成两台（2026-12-14 实测 1C24 ↔ 1C25）。
            ("ROG 夜魔 X".to_string(), "ROG Azoth X".to_string())
        }
        // 28 characters: validate_devices caps a device name at 32, and the full
        // "ROG Gladius III Wireless AimPoint" is 33, which would make the row
        // fail validation and never reach the table.
        // 有线鼠标与接收器里的鼠标通道是同一台设备，名字必须一致，
        // 否则合并时会被当成两台（2026-12-14 实测 1A70 ↔ 1A72）。
        Some(PAIRED_MOUSE_PID) | Some(asus_omni::PID_WIRED_MOUSE) => (
            "ROG 战刃 3 AP".to_string(),
            "ROG Gladius III Wireless AP".to_string(),
        ),
        Some(0x1A94) | Some(0x1A92) => (
            "ROG 龙鳞 Ace".to_string(),
            "ROG Harpe Ace Aim Lab Edition".to_string(),
        ),
        Some(0x1C10) | Some(0x1C11) | Some(0x1C12) | Some(0x1EC3) => (
            "ROG 夜魔 98 HE / LITE".to_string(),
            "ROG Azoth 96 HE / LITE".to_string(),
        ),
        Some(0x1DA0) => ("ROG 夜魔 II".to_string(), "ROG Azoth II".to_string()),
        Some(0x1B42) => ("ROG 夜魔 Extreme".to_string(), "ROG Azoth Extreme".to_string()),
        Some(0x1CF1) => (
            "ROG 夜魔 Extreme SE".to_string(),
            "ROG Azoth Extreme SE".to_string(),
        ),
        _ => match kind_for_page(page) {
            "mouse" => ("ROG 鼠标".to_string(), "ROG Mouse".to_string()),
            _ => ("ROG 键盘".to_string(), "ROG Keyboard".to_string()),
        },
    }
}

/// Kind for a receiver channel: the paired product id wins over the channel,
/// because that is what the device actually is.
fn asus_kind(pid: Option<u16>, page: u16) -> &'static str {
    match pid {
        Some(PAIRED_KEYBOARD_PID) => "keyboard",
        Some(PAIRED_MOUSE_PID) => "mouse",
        _ => kind_for_page(page),
    }
}

// ---------- XIBERIA T7 ----------

/// Localized name for a XIBERIA endpoint.
///
/// The T7 GT ships as "crocis T7 GT" in its HID product string, which is not the
/// name the owner knows it by, so the display name is fixed per model instead of
/// echoed.
fn xiberia_names(pid: u16, product: &str) -> (String, String) {
    let lower = product.to_ascii_lowercase();
    match pid {
        xiberia::PID_T7_GT => ("西伯利亚 T7 GT".to_string(), "XIBERIA T7 GT".to_string()),
        xiberia::PID_T7 => ("西伯利亚 T7".to_string(), "XIBERIA T7".to_string()),
        _ if lower.contains("t7") => ("西伯利亚 T7".to_string(), "XIBERIA T7".to_string()),
        _ => (product.to_string(), product.to_string()),
    }
}
/// Localized XIBERIA headset names for the shared-PID 55-65 family. The product
/// string disambiguates the models sharing receiver ids: K02BS / WG500S / K01S /
/// S21GS / K03S on 10D6:4801 and K02S Pro / S21 / K03S Wireless 7.1 on 36F9:C001.
fn xiberia_audio_names(pid: &str, fallback: &str, product: &str) -> (String, String) {
    let lower = product.to_ascii_lowercase();
    let en = match pid {
        "4801" if lower.contains("k02bs") => "XIBERIA K02BS",
        "4801" if lower.contains("wg500s") => "XIBERIA WG500S",
        "4801" if lower.contains("k01s") => "XIBERIA K01S",
        "4801" if lower.contains("s21gs") => "XIBERIA S21GS",
        "C001" if lower.contains("k02s") => "XIBERIA K02S Pro",
        "C001" if lower.contains("k05s") => "XIBERIA K05S",
        "C001" if lower.contains("s21") => "XIBERIA S21",
        _ => fallback,
    };
    let zh = match en.strip_prefix("XIBERIA ") {
        Some(rest) => format!("西伯利亚 {rest}"),
        None => en.to_string(),
    };
    (zh, en.to_string())
}

// ---------- Bluetooth ----------

/// Product ids whose Bluetooth row already has a name the owner recognises.
/// 对外可见：`probe.rs` 要用它判断 state 里那条旧记录是不是「改名前的自己」。
pub fn bt_localized(vidpid: &str, product: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let vidpid = vidpid.to_ascii_uppercase();
    let lower = product.to_ascii_lowercase();
    if lower.contains("k02bs") {
        return Some(("西伯利亚 K02BS", "XIBERIA K02BS", "headset"));
    }
    if lower.contains("evo80") {
        return Some(("塔塔次方 EVO80", "TickType EVO80", "keyboard"));
    }
    if lower.contains("evo75") {
        return Some(("塔塔次方 EVO75", "TickType EVO75", "keyboard"));
    }
    if lower.contains("gamesir") {
        return Some(("盖世小鸡 手柄", "GameSir Controller", "gamepad"));
    }
    if vidpid == "37D7:1002" || lower.contains("flydigi") {
        return Some(("飞智 BS2 Pro", "FlyDigi BS2 Pro", "gamepad"));
    }
    // Known Xbox controller pids (USB and Bluetooth variants) must resolve even
    // when an advertised name is missing; any product named "Xbox" still does.
    if crate::xinput::is_xbox_vidpid(&vidpid) || lower.contains("xbox") {
        return Some((
            "Xbox 无线手柄",
            "Xbox Wireless Controller",
            "gamepad",
        ));
    }
    // 0B05:1A87 is the OLD Azoth (the owner's second keyboard). The Azoth X
    // answers 0x1C27 over Bluetooth and 0x1C25 through its own receiver. The
    // merge below matches on the display name, so these two must not share it.
    if vidpid == "0B05:1A87" {
        return Some(("ROG 夜魔", "ROG Azoth", "keyboard"));
    }
    if vidpid == "0B05:1C27" || lower.contains("azoth x") {
        return Some(("ROG 夜魔 X", "ROG Azoth X", "keyboard"));
    }
    if lower.contains("azoth") {
        return Some(("ROG 夜魔", "ROG Azoth", "keyboard"));
    }
    // 0B05:1A74 is the Gladius III over Bluetooth; its advertised name is the
    // abbreviated "ROG GIII WIRELESS AIMPOINT". The merge matches on the
    // display name, so this must be exactly the receiver row's name or the
    // owner gets two mice the moment the mouse is switched to Bluetooth.
    if vidpid == "0B05:1A74" || lower.contains("giii") || lower.contains("gladius") {
        return Some(("ROG 战刃 3 AP", "ROG Gladius III Wireless AP", "mouse"));
    }
    None
}

/// Bluetooth endpoint of a model that also exists over wired/2.4G. Only the
/// pairs the pairing table / known PIDs prove; every other model keeps the
/// name-based fallback of [model_key_of].
/// Conservative Apple model match for overlaying a paired Bluetooth row.
/// Exact PnP vid:pid wins; otherwise qualifiers (pro/max/fit/anc), a specified
/// generation and at least the product family tokens must agree. A generic
/// "AirPods" name therefore never absorbs an arbitrary Apple advertisement.
fn apple_name_matches(product: &str, model_name: &str, vidpid: &str, model: u16) -> bool {
    if vidpid.eq_ignore_ascii_case(&format!("004C:{model:04X}")) {
        return true;
    }
    let product = product.to_ascii_lowercase();
    let model = model_name.to_ascii_lowercase();
    if product.is_empty() || model.is_empty() {
        return false;
    }
    let family = (product.contains("airpods") && model.contains("airpods"))
        || (product.contains("beats") && model.contains("beats"))
        || (product.contains("powerbeats") && model.contains("powerbeats"));
    if !family {
        return false;
    }
    for word in ["pro", "max", "fit", "anc"] {
        if product.contains(word) != model.contains(word) {
            return false;
        }
    }
    let ordinal_digit = if model.contains("1st") {
        Some('1')
    } else if model.contains("2nd") {
        Some('2')
    } else if model.contains("3rd") {
        Some('3')
    } else if model.contains("4th") {
        Some('4')
    } else {
        None
    };
    if let Some(digit) = ordinal_digit {
        return product.chars().any(|c| c == digit);
    }
    let product_tokens: Vec<&str> = product
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let model_tokens: Vec<&str> = model
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let shared = product_tokens
        .iter()
        .filter(|token| model_tokens.contains(token))
        .count();
    shared >= 2
}

fn bt_model_key(vidpid: &str, product: &str) -> Option<&'static str> {
    let vidpid = vidpid.to_ascii_uppercase();
    let lower = product.to_ascii_lowercase();
    // Same precedence as bt_localized: 1A87 is the older Azoth and must never
    // pick up the Azoth X identity, whatever its advertised name says.
    if vidpid == "0B05:1A87" {
        return None;
    }
    if vidpid == "0B05:1C27" || lower.contains("azoth x") {
        return Some(MODEL_ASUS_AZOTH_X);
    }
    if lower.contains("azoth") {
        return None;
    }
    if vidpid == "0B05:1A74" || lower.contains("giii") || lower.contains("gladius") {
        return Some(MODEL_ASUS_GLADIUS3_AP);
    }
    None
}

/// Logical model identity of a persisted row or of a candidate without an
/// explicit [Candidate::model_key]. A state row only carries the localized name
/// and kind across transports, so the few known models map their canonical
/// names back to the same keys the scan declares; everything else uses the
/// display name + kind, which is the identity non-ASUS families already had.
pub fn model_key_of(kind: &str, name_zh: &str, name_en: &str) -> String {
    match (kind, name_zh, name_en) {
        ("keyboard", "ROG 夜魔 X", "ROG Azoth X") => MODEL_ASUS_AZOTH_X.to_string(),
        ("mouse", "ROG 战刃 3 AP", "ROG Gladius III Wireless AP") => {
            MODEL_ASUS_GLADIUS3_AP.to_string()
        }
        _ => format!("{kind}|{name_zh}|{name_en}"),
    }
}

impl Candidate {
    /// Logical model identity shared by every transport of one model.
    pub fn logical_model_key(&self) -> String {
        match &self.model_key {
            Some(key) if !key.is_empty() => key.clone(),
            _ => model_key_of(&self.kind, &self.name_zh, &self.name_en),
        }
    }
}

/// Which live endpoint's answer is the most current when two are equally fresh.
/// USB first (the cable is the physical link in use), then 2.4G, then Bluetooth.
fn source_priority(conn: &str) -> u8 {
    match conn {
        "usb" => 3,
        "rf" => 2,
        "bt" => 1,
        _ => 0,
    }
}

/// Which row survives a merge: the receiver row is the long-lived anchor when
/// there is one, then wired, then Bluetooth. No vendor PID is special-cased.
fn anchor_priority(conn: &str) -> u8 {
    match conn {
        "rf" => 3,
        "usb" => 2,
        "bt" => 1,
        _ => 0,
    }
}

fn reading_tier(candidate: &Candidate) -> u8 {
    if !candidate.connected {
        return 0;
    }
    if candidate.battery.is_some() || candidate.charge_flag.is_some() {
        2
    } else {
        1
    }
}

fn endpoint_token(candidate: &Candidate) -> String {
    let raw = if candidate.instance.is_empty() {
        candidate.id.as_str()
    } else {
        candidate.instance.as_str()
    };
    // Interfaces (mi_XX) of one composite HID device still belong to one
    // physical instance: several collections of one receiver must keep folding
    // together. The per-device hash after '#' stays, so two identical receivers
    // keep two different tokens.
    raw.split('&')
        .filter(|part| !part.to_ascii_lowercase().starts_with("mi_"))
        .collect::<Vec<_>>()
        .join("&")
}

/// Fold the current reading of one logical device onto `anchor`.
///
/// The newest valid source decides conn/protocol/note and (when it has one)
/// the level. A charge-only wired endpoint keeps the newest valid level another
/// live endpoint reported, so plugging the cable never invents 100% and never
/// erases the receiver's percentage. A completely silent device keeps the
/// anchor row untouched (asleep behind a live receiver).
fn fold_reading(devices: &mut [Candidate], anchor: usize, members: &[usize]) {
    let mut primary: Option<usize> = None;
    for &index in members {
        if !devices[index].connected {
            continue;
        }
        let key = (
            reading_tier(&devices[index]),
            devices[index].sampled_at_ms.unwrap_or(0),
            source_priority(&devices[index].conn),
        );
        let better = match primary {
            None => true,
            Some(best) => {
                let b = &devices[best];
                key > (
                    reading_tier(b),
                    b.sampled_at_ms.unwrap_or(0),
                    source_priority(&b.conn),
                )
            }
        };
        if better {
            primary = Some(index);
        }
    }
    let Some(primary) = primary else {
        return;
    };

    let level = devices[primary].battery.or_else(|| {
        members
            .iter()
            .copied()
            .filter(|&index| devices[index].connected && devices[index].battery.is_some())
            .max_by_key(|&index| {
                (
                    devices[index].sampled_at_ms.unwrap_or(0),
                    source_priority(&devices[index].conn),
                    std::cmp::Reverse(index),
                )
            })
            .and_then(|index| devices[index].battery)
    });
    let charge = devices[primary].charge_flag.or_else(|| {
        members
            .iter()
            .copied()
            .filter(|&index| devices[index].connected && devices[index].charge_flag.is_some())
            .max_by_key(|&index| {
                (
                    devices[index].sampled_at_ms.unwrap_or(0),
                    source_priority(&devices[index].conn),
                    std::cmp::Reverse(index),
                )
            })
            .and_then(|index| devices[index].charge_flag)
    });

    let connected = devices[primary].connected;
    let conn = devices[primary].conn.clone();
    let protocol = devices[primary].protocol.clone();
    let trust = devices[primary].trust.clone();
    let note = devices[primary].note.clone();
    let sampled_at_ms = devices[primary].sampled_at_ms;
    let model_key = devices[primary].model_key.clone();

    let row = &mut devices[anchor];
    row.connected = connected;
    row.battery = level;
    row.charge_flag = charge;
    row.conn = conn;
    row.protocol = protocol;
    row.trust = trust;
    row.note = note;
    row.sampled_at_ms = sampled_at_ms;
    if row.model_key.is_none() {
        row.model_key = model_key;
    }
}

/// Merge the endpoints that are the same physical device over different links.
///
/// A device can be visible on its USB cable, through its 2.4G receiver and over
/// Bluetooth, sometimes several at once. The owner counts that as one device:
/// one row survives, the receiver's id when there is a receiver (so switching
/// links never adds a row), and the reading/conn come from the newest live
/// source. If a link is absent or silent the remaining endpoints still answer
/// for the same row.
///
/// Two same-model devices must stay two rows. Endpoints are grouped by logical
/// model + kind, then by transport and physical instance: if any transport has
/// more than one distinct instance of that model, the group is ambiguous (two
/// receivers, two wired keyboards, two Bluetooth devices) and is never folded
/// across transports.
fn merge_transports(mut devices: Vec<Candidate>) -> Vec<Candidate> {
    // A zero, negative or offline level is "no reading", never 0%. Sanitize
    // before any merge so a bogus value cannot win, and so charge-only levels
    // cannot be mistaken for a percentage.
    for device in &mut devices {
        let valid = device.connected
            && device.battery.is_some_and(|level| (1..=100).contains(&level));
        if !valid {
            device.battery = None;
        }
    }
    let count = devices.len();
    let mut visited = vec![false; count];
    let mut drop = vec![false; count];

    for start in 0..count {
        if visited[start] {
            continue;
        }
        let model = devices[start].logical_model_key();
        let kind = devices[start].kind.clone();
        let mut members = Vec::new();
        for index in start..count {
            if !visited[index]
                && devices[index].kind == kind
                && devices[index].logical_model_key() == model
            {
                visited[index] = true;
                members.push(index);
            }
        }
        if members.len() < 2 {
            continue;
        }

        // Several collections of one physical endpoint share its instance and
        // link: fold them into the first, exactly as before.
        let mut endpoints: Vec<usize> = Vec::new();
        for &member in &members {
            let twin = endpoints.iter().copied().find(|&existing| {
                devices[existing].conn == devices[member].conn
                    && endpoint_token(&devices[existing]) == endpoint_token(&devices[member])
            });
            if let Some(existing) = twin {
                fold_reading(&mut devices, existing, &[existing, member]);
                drop[member] = true;
            } else {
                endpoints.push(member);
            }
        }

        // A transport with two distinct physical instances of one model is two
        // real devices. Do not merge anything across links for that model —
        // choosing which receiver a cable belongs to would be a guess.
        let mut ambiguous = false;
        for (position, &left) in endpoints.iter().enumerate() {
            for &right in &endpoints[(position + 1)..] {
                if devices[left].conn == devices[right].conn {
                    ambiguous = true;
                }
            }
        }
        if ambiguous || endpoints.len() < 2 {
            continue;
        }
        let anchor = *endpoints
            .iter()
            .max_by_key(|&&index| {
                (
                    anchor_priority(&devices[index].conn),
                    std::cmp::Reverse(index),
                )
            })
            .expect("at least two endpoints");
        fold_reading(&mut devices, anchor, &endpoints);
        for &endpoint in &endpoints {
            if endpoint != anchor {
                drop[endpoint] = true;
            }
        }
    }

    devices
        .into_iter()
        .enumerate()
        .filter_map(|(index, candidate)| if drop[index] { None } else { Some(candidate) })
        .collect()
}

/// One device's answer, without enumerating the rest of the machine.
///
/// The wake watcher calls this in a tight loop while a row is asleep: a full
/// `scan()` takes about a second on this machine, which is too slow to notice a
/// mouse that was just picked up. Only the collection behind `id` is opened.
pub struct QuickReading {
    /// The measured level, when the device answered with one.
    pub battery: Option<i32>,
    /// The charge bit, when the protocol carries one.
    pub charge: Option<bool>,
    /// Whether the device answered at all. `false` is "no answer", not "0%".
    pub connected: bool,
}

pub fn probe_id(id: &str) -> Option<QuickReading> {
    // 蓝牙行：Windows 不发布电源状态，但华硕私有 GATT 的 `FFF2` 会直接说
    // 「在不在充电」。这里问一次（内部 2 秒缓存），拿到就同时证明设备在线。
    // 电量不动：`battery: None` 让上面保留 Windows 属性读到的值。
    if let Some(rest) = id.strip_prefix("bt-") {
        let address = rest.split(['\\', '/']).find_map(|segment| {
            segment
                .strip_prefix("DEV_")
                .or_else(|| segment.strip_prefix("dev_"))
        });
        if let Some(address) = address.and_then(|text| u64::from_str_radix(text.trim(), 16).ok()) {
            let sample = crate::bt_gatt::sample_force(address);
            return match sample.status {
                vov_core::sampling::SampleStatus::Verdict => Some(QuickReading {
                    battery: sample.battery.map(i32::from),
                    charge: sample.charge,
                    connected: true,
                }),
                vov_core::sampling::SampleStatus::Alive => Some(QuickReading {
                    battery: None,
                    charge: None,
                    connected: true,
                }),
                _ => None,
            };
        }
    }
    // Adapter-rule rows: republish the rule's single query on wake/watch polls.
    if id.starts_with("adp-") {
        let parts: Vec<&str> = id.rsplitn(5, '-').collect();
        if parts.len() == 5 {
            let rule_id = parts[4].strip_prefix("adp-").unwrap_or(parts[4]);
            let rules = crate::adapter::load_rules();
            if let Some(rule) = rules.iter().find(|rule| rule.id == rule_id) {
                let (Ok(usage), Ok(page), Ok(pid), Ok(vid)) = (
                    u16::from_str_radix(parts[0], 16),
                    u16::from_str_radix(parts[1], 16),
                    u16::from_str_radix(parts[2], 16),
                    u16::from_str_radix(parts[3], 16),
                ) else {
                    return None;
                };
                for info in hid::list() {
                    // Match the full rule constraints, not just the four
                    // fields embedded in the generated device id. A changed
                    // rule or a sibling collection with different lengths must
                    // not inherit this row's quick polling.
                    let _ = (vid, pid, page, usage);
                    if crate::adapter::rule_matches_info(rule, &info) {
                        return Some(match crate::adapter::query_rule(rule, &info) {
                            Ok(reading) => QuickReading {
                                battery: Some(reading.battery as i32),
                                charge: reading.charging,
                                connected: true,
                            },
                            Err(_) => QuickReading { battery: None, charge: None, connected: false },
                        });
                    }
                }
            }
        }
        return None;
    }
    // 循环里若先试的端点不应答、后试的端点应答，这里记住失败的那次；
    // 全部走完仍没人应答才用它（例如有线模式下的接收器通道）。
    let mut fallback: Option<QuickReading> = None;
    if let Some(rest) = id.strip_prefix("hid-") {
        let parts: Vec<&str> = rest.split('-').collect();
        if parts.len() < 3 {
            return None;
        }
        let vid = u16::from_str_radix(parts[0], 16).ok()?;
        let pid = u16::from_str_radix(parts[1], 16).ok()?;
        let page = u16::from_str_radix(parts[2], 16).ok()?;
        // ASUS ROG headsets (3.85): the stored id may name the receiver
        // endpoint while the cable answers for the same model (Pelta
        // 1B84/1B82, Strix Go 18D6/18D7). Try every qualifying collection of
        // that logical model, wired first, and prefer a real answer over an
        // asleep endpoint. These exact PIDs never reach the generic ASUS Omni
        // driver below when their own collection guard rejects a collection.
        if vid == vov_core::protocols::asus_rog_audio::VID {
            if vov_core::protocols::asus_rog_audio::row_for(pid).is_some() {
                let all = hid::list();
                let mut eligible: Vec<(
                    &'static vov_core::protocols::asus_rog_audio::Row,
                    &hid::DeviceInfo,
                )> = all
                    .iter()
                    .filter_map(|info| {
                        let row =
                            vov_core::protocols::asus_rog_audio::row_for(info.pid)?;
                        (info.vid == vid
                            && info.usage_page == page
                            && vov_core::protocols::asus_rog_audio::same_model(
                                pid, info.pid,
                            )
                            && vov_core::protocols::asus_rog_audio::collection_matches(
                                row,
                                info.vid,
                                info.pid,
                                info.usage_page,
                                info.usage,
                                hid::interface_number(&info.path),
                                info.input_len,
                                info.output_len,
                                info.feature_len,
                            ))
                        .then_some((row, info))
                    })
                    .collect();
                // The cable is the live link when both endpoints are present.
                eligible.sort_by_key(|(row, _)| row.conn != "usb");
                let matched = !eligible.is_empty();
                for (row, info) in eligible {
                    if let Ok(reading) = crate::asus_rog_audio_io::query(row, info) {
                        return Some(QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        });
                    }
                }
                return if matched {
                    Some(QuickReading { battery: None, charge: None, connected: false })
                } else {
                    None
                };
            }
        }
        // ASUS ROG direct / SpeedNova mice (3.86): exact PID + page +
        // interface + report-length guard. A qualifying but silent endpoint
        // stays connected=false with battery None; a non-qualifying collection
        // is never sent to the generic ASUS Omni path.
        if vid == vov_core::protocols::asus_rog_mouse::VID {
            if let Some(row) = vov_core::protocols::asus_rog_mouse::row_for(pid) {
                let all = hid::list();
                let mut matched = false;
                for info in &all {
                    if info.vid != vid || info.pid != pid || info.usage_page != page {
                        continue;
                    }
                    if !vov_core::protocols::asus_rog_mouse::collection_matches(
                        row,
                        info.vid,
                        info.pid,
                        info.usage_page,
                        info.usage,
                        hid::interface_number(&info.path),
                        info.input_len,
                        info.output_len,
                    ) {
                        continue;
                    }
                    matched = true;
                    if let Ok(reading) = crate::asus_rog_mouse_io::query(row, info) {
                        return Some(QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        });
                    }
                }
                return if matched {
                    Some(QuickReading { battery: None, charge: None, connected: false })
                } else {
                    None
                };
            }
        }
        // Sony INZONE H5 / H9 II / Buds: one validated FF04 collection per
        // receiver. Buds yields three rows from the same collection, so the
        // row id's suffix selects left / right / case.
        if vid == sony::VID {
            let suffix = parts.get(4).copied();
            let all = hid::list();
            let mut eligible = all
                .iter()
                .filter(|info| info.vid == vid && info.pid == pid && info.usage_page == page)
                .filter_map(|info| {
                    sony::model_for_collection(
                        info.vid,
                        info.pid,
                        info.usage_page,
                        info.usage,
                        hid::interface_number(&info.path),
                        info.input_len,
                        info.output_len,
                    )
                    .map(|model| (info, model))
                });
            let Some((info, model)) = eligible.next() else {
                return None;
            };
            if eligible.next().is_some() {
                // More than one eligible collection (or receiver): do not guess.
                return Some(QuickReading {
                    battery: None,
                    charge: None,
                    connected: false,
                });
            }
            let Some(part) = sony::part_from_suffix(model, suffix) else {
                return Some(QuickReading {
                    battery: None,
                    charge: None,
                    connected: false,
                });
            };
            return Some(match crate::sony_inzone_io::query(model, info) {
                Ok(status) => match status
                    .unit(part)
                    .and_then(|unit| unit.level.map(|level| (level, unit.charging)))
                {
                    Some((level, charging)) => QuickReading {
                        battery: Some(i32::from(level)),
                        charge: charging,
                        connected: true,
                    },
                    None => QuickReading {
                        battery: None,
                        charge: None,
                        connected: false,
                    },
                },
                Err(_) => QuickReading {
                    battery: None,
                    charge: None,
                    connected: false,
                },
            });
        }
        // Sony DualSense / DualShock rows are passive-only: look for the live
        // 0001:0005 collection. A present collection that yields no usable
        // report stays connected (Alive) so the row survives with "—", never
        // as an unreachable/vanished device.
        let usage = parts.get(3).and_then(|part| part.parse::<u16>().ok()).unwrap_or(0);
        if vov_core::protocols::sony_gamepad::matches(vid, pid, page, usage) {
            let live = hid::list().into_iter().find(|info| {
                info.vid == vid
                    && info.pid == pid
                    && info.usage_page == page
                    && info.usage == usage
            });
            return live.map(|info| match crate::sony_gamepad_io::query(&info) {
                Ok(reading) => QuickReading {
                    battery: Some(reading.battery as i32),
                    charge: reading.charging,
                    connected: true,
                },
                Err(_) => QuickReading { battery: None, charge: None, connected: true },
            });
        }
        // 8BitDo D-Input rows: passive-only. A present collection that yields
        // no valid report stays connected (Alive), not unreachable.
        if eightbitdo::is_dinput(vid, pid, page, usage) {
            let live = hid::list().into_iter().find(|info| {
                info.vid == vid
                    && info.pid == pid
                    && info.usage_page == page
                    && info.usage == usage
            });
            return live.map(|info| match crate::eightbitdo_io::query_dinput(&info) {
                Ok(reading) => QuickReading {
                    battery: Some(reading.battery as i32),
                    charge: reading.charging,
                    connected: true,
                },
                Err(_) => QuickReading { battery: None, charge: None, connected: true },
            });
        }
        // 8BitDo shared-PID 310B dongle: identity is checked on every poll
        // before the battery query. Unconfirmed/not-Ultimate-2 has no row, so
        // it must not keep one alive; a confirmed Ultimate 2 whose battery
        // query failed stays connected with no new reading.
        if eightbitdo::is_config(vid, pid, page, usage) {
            let live = hid::list().into_iter().find(|info| {
                info.vid == vid
                    && info.pid == pid
                    && info.usage_page == page
                    && info.usage == usage
            });
            return live.and_then(|info| match crate::eightbitdo_io::query_dongle(&info) {
                Ok(reading) => Some(QuickReading {
                    battery: Some(reading.battery as i32),
                    charge: reading.charging,
                    connected: true,
                }),
                Err(crate::eightbitdo_io::DongleError::BatteryFailed(_)) => {
                    Some(QuickReading { battery: None, charge: None, connected: true })
                }
                Err(_) => None,
            });
        }
        // SteelSeries rows (VID 1038) include wildcard usage, interface limits,
        // 8/31/64-byte variants, link-gated two-step variants and two
        // reply-identified 1038:FFFF wildcard rows. Try every matching
        // collection for this receiver and return the first answer.
        if vid == 0x1038 {
            let mut matched = false;
            for info in hid::list() {
                if info.vid != vid || info.pid != pid || info.usage_page != page {
                    continue;
                }
                if let Some(result) = crate::steelseries_io::query_any(&info) {
                    matched = true;
                    if let Ok(reading) = result {
                        return Some(QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        });
                    }
                }
            }
            if matched {
                return Some(QuickReading { battery: None, charge: None, connected: false });
            }
            return None;
        }
        // 弱水时砂 炽天使 2.4G dongle：消费控制 HID 集合没有任何电量通道
        // （见 protocols::rose），但设备确实在线，快读返回 alive、不报电量。
        if vid == vov_core::protocols::rose::VID_24G
            && pid == vov_core::protocols::rose::PID_24G
            && page == vov_core::protocols::rose::CONSUMER_PAGE
            && parts.get(3).and_then(|part| part.parse::<u16>().ok())
                == Some(vov_core::protocols::rose::CONSUMER_CONTROL)
        {
            return Some(QuickReading { battery: None, charge: None, connected: true });
        }
        // 同一台 ASUS 键盘可能挂在接收器上，也可能插着线（0B05:1C24）。
        // 表里那行保留的是接收器的 id，所以这里必须允许用有线端点回答，
        // 否则插线时快读只会问一个不应答的接收器通道，把在线设备标成休眠。
        for info in hid::list() {
            // Rapoo 24AE rows: passive families drain the read-only handle kept
            // open by rapoo_io; GEN1_BA rows are asked with one 0xBA battery
            // query; R7 / nRF54L also try the GET_INPUT_REPORT(7) snapshot. The
            // id's last part is the decimal usage (scan writes "{}", not "{:04x}").
            if vid == vov_core::protocols::rapoo::VID && info.vid == vid && info.pid == pid {
                let usage = parts.get(3).and_then(|part| part.parse::<u16>().ok());
                if info.usage_page == page && usage == Some(info.usage) {
                    if let Some(row) =
                        vov_core::protocols::rapoo::row_for(info.pid, info.usage_page, info.usage)
                    {
                        if info.input_len > 0 {
                            let reading = if row.family == vov_core::protocols::rapoo::Family::Gen1Ba {
                                crate::rapoo_active_io::query_gen1(row, &info).ok()
                            } else {
                                crate::rapoo_io::poll(&info, row.family)
                            };
                            if let Some(reading) = reading {
                                return Some(QuickReading {
                                    battery: Some(reading.battery as i32),
                                    charge: reading.charging,
                                    connected: true,
                                });
                            }
                            // The receiver pushes about every 3 s, so the queue is often
                            // empty at a 250-500 ms charge poll. QuickReading re-stamps an
                            // answer at poll time, so cap the reuse at 10 s: long enough to
                            // bridge the push cadence, short enough that a switched-off
                            // device falls through to the normal sleep path.
                            if row.family != vov_core::protocols::rapoo::Family::Gen1Ba {
                                if crate::rapoo_io::last_within(
                                    &info.path,
                                    std::time::Duration::from_millis(
                                        vov_core::protocols::rapoo::PASSIVE_SILENCE_MS,
                                    ),
                                )
                                .is_some()
                                {
                                    // A pushed report only proves the mouse was recently in use.
                                    // Inside the documented idle-silence grace it is alive, but it
                                    // is NOT a fresh measurement: keep the last real battery and
                                    // send an alive heartbeat so no fake sample enters history.
                                    return Some(QuickReading {
                                        battery: None,
                                        charge: None,
                                        connected: true,
                                    });
                                }
                                // This PID also has a GEN1_BA FF00:000E collection
                                // (1601 / 185A / 1851 / 1870). A silent passive
                                // queue does not mean the active candidate is silent.
                                if vov_core::protocols::rapoo::pid_has_gen1_ba(pid) {
                                    for other in hid::list() {
                                        if other.vid != vid
                                            || other.pid != pid
                                            || other.usage_page != page
                                            || other.usage == info.usage
                                        {
                                            continue;
                                        }
                                        if let Some(other_row) =
                                            vov_core::protocols::rapoo::row_for(pid, page, other.usage)
                                        {
                                            if other_row.family == vov_core::protocols::rapoo::Family::Gen1Ba {
                                                if let Ok(reading) =
                                                    crate::rapoo_active_io::query_gen1(other_row, &other)
                                                {
                                                    return Some(QuickReading {
                                                        battery: Some(reading.battery as i32),
                                                        charge: reading.charging,
                                                        connected: true,
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        return Some(QuickReading { battery: None, charge: None, connected: false });
                    }
                }
            }
            let same_pid = info.pid == pid
                || (vid == asus_omni::VID_ASUS
                    && pid == asus_omni::PID_OMNI_RECEIVER
                    && (info.pid == asus_omni::PID_WIRED_KEYBOARD
                        || info.pid == asus_omni::PID_WIRED_MOUSE));
            if info.vid != vid || !same_pid || info.usage_page != page {
                continue;
            }
            if vov_core::protocols::kzzi_kb::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                return Some(match crate::kzzi_kb_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vov_core::protocols::rose::is_24g_dongle(
                info.vid, info.pid, info.usage_page, info.usage,
            ) {
                return Some(QuickReading { battery: None, charge: None, connected: true });
            }
            // Razer 90-byte feature reports also exist on battery-only primary
            // mouse collections whose capabilities advertise no feature report.
            if crate::razer_io::report_length(&info).is_some() {
                match crate::razer_io::query(&info) {
                    Ok((reading, _, _)) => return Some(QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    }),
                    Err(_) => {
                        fallback = Some(QuickReading { battery: None, charge: None, connected: false });
                        continue;
                    }
                }
            }
            if let Some(row) = vov_core::protocols::skn::row_for(info.vid, info.pid, info.usage_page, info.usage) {
                if !row.readable {
                    return Some(QuickReading { battery: None, charge: None, connected: true });
                }
                match crate::skn_io::query(row, &info) {
                    Ok(reading) => return Some(QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    }),
                    Err(_) => {
                        fallback = Some(QuickReading { battery: None, charge: None, connected: false });
                        continue;
                    }
                }
            }
            if let Some(row) = vov_core::protocols::atk_holtek::admit(
                info.vid, info.pid, info.usage_page, info.usage,
                info.input_len, info.output_len, info.feature_len,
            ) {
                return Some(match crate::atk_holtek_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::atk_nearlink::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                return Some(match crate::atk_nearlink_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::atk_x1_ultimate::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                return Some(match crate::atk_x1_ultimate_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::atk_hfd::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                return Some(match crate::atk_hfd_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: if reading.on_power { None } else { Some(reading.battery as i32) },
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::atk_hechi::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                return Some(match crate::atk_hechi_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::atk_mouseinfo::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                match crate::atk_mouseinfo_io::query(row, &info) {
                    Ok(reading) => {
                        return Some(QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        });
                    }
                    Err(_) => {
                        fallback = Some(QuickReading { battery: None, charge: None, connected: false });
                        continue;
                    }
                }
            }
            if let Some(row) = vov_core::protocols::atk_n9::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                match crate::atk_n9_io::query(row, &info) {
                    Ok(reading) => {
                        return Some(QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        });
                    }
                    Err(_) => {
                        fallback = Some(QuickReading { battery: None, charge: None, connected: false });
                        continue;
                    }
                }
            }
            if vov_core::protocols::hyperx_flight2::eligible(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
            ) {
                return Some(match crate::hyperx_flight2_io::observe(&info) {
                    Ok(Some(observation)) => QuickReading {
                        battery: Some(observation.reading.battery as i32),
                        charge: observation.reading.charging,
                        connected: true,
                    },
                    _ => QuickReading { battery: None, charge: None, connected: false },                });
            }
            if info.output_len == 0 {
                continue;
            }
            // ASUS ROG standalone 65-byte keyboards (公开协议资料 VAR_ROG_KB_1201,
            // ROG Claymore II 0B05:196B on FF00:0001). Must come before the
            // generic ASUS Omni branch below: the Omni driver would send a
            // numbered report id (0x02) to this unnumbered 65-byte channel.
            // Several qualifying collections may exist; try them all and
            // return the first real reading.
            if vid == vov_core::protocols::asus_rog::VID
                && page == vov_core::protocols::asus_rog::PAGE
            {
                if let Some(row) = vov_core::protocols::asus_rog::row_for(pid) {
                    let mut matched = false;
                    for candidate in hid::list() {
                        if !vov_core::protocols::asus_rog::collection_matches(
                            row,
                            candidate.vid,
                            candidate.pid,
                            candidate.usage_page,
                            candidate.usage,
                            candidate.input_len,
                            candidate.output_len,
                            &candidate.product,
                        ) {
                            continue;
                        }
                        matched = true;
                        if let Ok(reading) = crate::asus_rog_io::query(row, &candidate) {
                            return Some(QuickReading {
                                battery: Some(reading.battery as i32),
                                charge: reading.charging,
                                connected: true,
                            });
                        }
                    }
                    if matched {
                        return Some(QuickReading { battery: None, charge: None, connected: false });
                    }
                }
            }
            if vid == asus_omni::VID_ASUS {
                let mut driver =
                    asus_omni::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
                let reading = match converse(&mut driver, &info, 220) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                };
                if reading.connected {
                    return Some(reading);
                }
                fallback = Some(reading);
                continue;
            }
            // XIBERIA / CROCIRIS X7 series mice: 36F9:AA20 (X7 / X7 Pro Max / X7
            // Ultra Max 2.4G receiver), AA22 (X7S 2.4G), AA10/AA21/AA23/AA25
            // (wired X7 / X7S / X7 Pro Max / X7 Ultra Max), FFFF (generic wireless).
            // Only the FF0A:0001 vendor collection answers AA 12; the standard
            // mouse/keyboard collections of the same receiver are never queried.
            if info.vid == vid
                && info.pid == pid
                && info.usage_page == page
                && crociris_x7::eligible(
                    info.vid,
                    info.pid,
                    info.usage_page,
                    info.usage,
                    info.input_len,
                    info.output_len,
                )
            {
                return Some(match crate::crociris_x7_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vid == xiberia::VID_XIBERIA {
                let mut driver =
                    xiberia::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
                let timeout = if info.pid == xiberia::PID_T7_GT { 350 } else { 220 };
                return Some(match converse(&mut driver, &info, timeout) {
                    Ok(reading) => QuickReading {
                        battery: if reading.on_power {
                            None
                        } else {
                            Some(reading.battery as i32)
                        },
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vid == 0x046D {
                // Logitech Centurion bridge headsets answer on FFA0:0001, not
                // on the FF00 HID++ collections endpoints() pairs.
                if crate::logitech_centurion_io::accepts(&info, info.pid) {
                    return Some(match crate::logitech_centurion_io::query(&info) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
                // HID++ needs the paired long/short collections, not whichever
                // collection the id happened to match first: the long one carries
                // the 2.0 requests and the short one the 1.0 register reads.
                let collections = hid::list();
                let endpoints = crate::hidpp_io::endpoints(&collections);
                if let Some(endpoint) = endpoints.iter().find(|endpoint| {
                    let long = &collections[endpoint.long];
                    long.pid == pid && long.usage_page == page
                }) {
                    let long = &collections[endpoint.long];
                    let short = endpoint.short.map(|index| &collections[index]);
                    let mut driver =
                        crate::hidpp_io::driver_for(long, endpoint.mode, endpoint.has_legacy());
                    return Some(match crate::hidpp_io::converse(&mut driver, long, short, 300) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
            }
            let evo_model = if info.vid == vov_core::protocols::evo_keyboard::VID
                && info.usage_page == vov_core::protocols::evo_keyboard::PAGE
                && info.usage == vov_core::protocols::evo_keyboard::USAGE
                && info.input_len >= vov_core::protocols::evo_keyboard::REPORT_LEN
                && info.output_len >= vov_core::protocols::evo_keyboard::REPORT_LEN
            {
                vov_core::protocols::evo_keyboard::model_of(&info.product)
            } else {
                None
            };
            if evo_model == Some("EVO80") || evo_model == Some("EVO75") {
                return Some(match crate::evo_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading {
                        battery: None,
                        charge: None,
                        connected: evo_model == Some("EVO75"),
                    },
                });
            }
            if let Some(rb) = vov_core::protocols::pmo_keyboard::admit(
                info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
            ) {
                if !info.product.to_ascii_lowercase().contains("evo") {
                    return Some(match crate::pmo_keyboard_io::query(&info, rb) {
                        Ok((reading, _)) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
            }
            // CompX 17-byte rows and standard HID Battery Strength fields are
            // answered by the generic path; without this branch the warm poll
            // would treat them as unreachable on the first re-read.
            if info.input_len == 33 && info.output_len == 33 {
                if let Some(proto) = vov_core::protocols::aula_hfd::classify(
                    info.vid, info.pid, info.usage_page, info.usage, &info.product,
                ) {
                    return Some(match crate::aula_hfd_io::query(proto, &info) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
            }
            if vov_core::protocols::aula_by::admit(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            ) && info.input_len == vov_core::protocols::aula_by::REPORT_LEN
                && info.output_len == vov_core::protocols::aula_by::REPORT_LEN
            {
                return Some(match crate::aula_by_io::query(&info) {
                    Ok((reading, _)) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vov_core::protocols::hyperx_alpha_wireless::eligible(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
                info.output_len,
                info.feature_len,
                &info.path,
            ) {
                return Some(match crate::hyperx_alpha_wireless_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::hyperx::ROWS.iter().find(|row| {
                info.output_len >= 52
                    && vov_core::protocols::hyperx::row_matches(
                        row, info.vid, info.pid, info.usage_page, info.usage,
                    )
            }) {
                return Some(match crate::hyperx_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            // HyperX Cloud Flight: 20-byte FF53/FF90:0303 status query, voltage-estimated
            // percentage. A missing/ambiguous strictly admitted collection is never queried.
            if vov_core::protocols::hyperx_flight::ROWS.iter().any(|row| row.vid == vid && row.pid == pid) {
                let all = hid::list();
                let related: Vec<&hid::DeviceInfo> = all
                    .iter()
                    .filter(|info| {
                        info.vid == vid
                            && info.pid == pid
                            && vov_core::protocols::hyperx_flight::ROWS.iter().any(|row| {
                                vov_core::protocols::hyperx_flight::row_matches(
                                    row, info.vid, info.pid, info.usage_page, info.usage,
                                )
                            })
                    })
                    .collect();
                return Some(match hyperx_flight_unique(&related) {
                    Ok(info) => match crate::hyperx_flight_io::query(info) {
                        Ok(reading) => QuickReading {
                            battery: if reading.on_power { None } else { Some(reading.battery as i32) },
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            // HyperX Cloud III S: one 01C0:0001 64-byte primary collection; all collections
            // of the same physical dongle are handed to the IO layer for read/write.
            if vid == vov_core::protocols::hyperx_cloud3s::VID
                && vov_core::protocols::hyperx_cloud3s::pid_supported(pid)
            {
                let all = hid::list();
                let mut groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
                    std::collections::BTreeMap::new();
                for info in all.iter().filter(|info| info.vid == vid && info.pid == pid) {
                    groups.entry(hyperx_physical_key(&info.key)).or_default().push(info);
                }
                let mut matching = groups.values().filter(|group| {
                    group.iter().any(|info| {
                        vov_core::protocols::hyperx_cloud3s::eligible(
                            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
                        )
                    })
                });
                let Some(group) = matching.next() else {
                    return Some(QuickReading { battery: None, charge: None, connected: false });
                };
                if matching.next().is_some() {
                    return Some(QuickReading { battery: None, charge: None, connected: false });
                }
                return Some(match hyperx_cloud3s_unique(group) {
                    Ok(_) => match crate::hyperx_cloud3s_io::query(group) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            // HyperX Pulsefire Haste Wireless: 65-byte FF00:0001 unnumbered report 0x00.
            if vid == vov_core::protocols::hyperx_haste::VID
                && vov_core::protocols::hyperx_haste::pid_supported(pid)
            {
                let all = hid::list();
                let related: Vec<&hid::DeviceInfo> = all
                    .iter()
                    .filter(|info| info.vid == vid && info.pid == pid)
                    .collect();
                return Some(match hyperx_haste_unique(&related) {
                    Ok(info) => match crate::hyperx_haste_io::query(info) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::corsair_bragi::ROWS.iter().find(|row| {
                info.output_len >= vov_core::protocols::corsair_bragi::OUTPUT_LEN
                    && vov_core::protocols::corsair_bragi::row_matches(
                        row, info.vid, info.pid, info.usage_page, info.usage, &info.product,
                    )
            }) {
                return Some(match crate::corsair_bragi_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::corsair_headset::ROWS.iter().find(|row| {
                info.output_len >= vov_core::protocols::corsair_headset::MIN_OUTPUT_LEN
                    && vov_core::protocols::corsair_headset::row_matches(
                        row, info.vid, info.pid, info.usage_page, info.usage, &info.product,
                    )
            }) {
                return Some(match crate::corsair_headset_io::query(row, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            let dareu_lower = info.product.to_ascii_lowercase();
            let is_dareu_jm = info.vid == vov_core::protocols::dareu_jm::VID
                && info.usage_page == vov_core::protocols::dareu_jm::PAGE
                && info.usage == vov_core::protocols::dareu_jm::USAGE
                && info.input_len >= vov_core::protocols::dareu_jm::LEN
                && info.output_len >= vov_core::protocols::dareu_jm::LEN
                && (vov_core::protocols::dareu_jm::name_for_pid(info.pid).is_some()
                    || dareu_lower.contains("a950")
                    || dareu_lower.contains("dareu"));
            if is_dareu_jm {
                return Some(match crate::dareu_jm_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            let is_sinowealth = info.feature_len >= 64
                && info.feature_len <= 128
                && vov_core::protocols::sinowealth::ROWS.iter().any(|(vid_hex, pid_hex, page_hex, usage_hex, _)| {
                    let page = vov_core::protocols::adapter::parse_u16(page_hex).unwrap_or(0);
                    let usage = vov_core::protocols::adapter::parse_u16(usage_hex).unwrap_or(0);
                    vid_hex.eq_ignore_ascii_case(parts[0])
                        && pid_hex.eq_ignore_ascii_case(parts[1])
                        && (page == 0 || page == info.usage_page)
                        && (usage == 0 || usage == info.usage)
                });
            if is_sinowealth {
                return Some(match crate::sinowealth_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if info.vid == vov_core::protocols::gamesir::VID
                && vov_core::protocols::gamesir::known_pid(info.pid)
            {
                match crate::gamesir_io::query(&info) {
                    Ok((reading, _, _)) => {
                        return Some(QuickReading {
                            battery: if reading.on_power { None } else { Some(reading.battery as i32) },
                            charge: reading.charging,
                            connected: true,
                        });
                    }
                    Err(_) => {
                        fallback = Some(QuickReading { battery: None, charge: None, connected: false });
                        continue;
                    }
                }
            }
            let is_flydigi_v1 = (info.vid == 0x04B4 || info.vid == 0x04B5)
                && (0x2410..=0x2415).contains(&info.pid)
                && info.usage_page >= 0xFF00
                && info.output_len >= 12
                && info.output_len <= 64
                && info.input_len >= 16
                && !(info.pid != 0x2412 && info.path.to_ascii_lowercase().contains("&col02"));
            if is_flydigi_v1 {
                return Some(match crate::flydigi_v1_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::mchose_audio::ROWS.iter().find(|row| {
                row.vid.eq_ignore_ascii_case(parts[0])
                    && row.pid.eq_ignore_ascii_case(parts[1])
                    && row.page.map(|page| page == info.usage_page).unwrap_or(true)
                    && row.usage.map(|usage| usage == info.usage).unwrap_or(true)
            }) {
                return Some(match crate::mchose_audio_io::query(row.kind, &info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            let is_race = info.vid == 0x0E8D
                && matches!(info.pid, 0x0704 | 0x0881)
                && info.usage_page == 0xFF13
                && info.usage == 0x0001;
            if is_race {
                return Some(match crate::race_io::query(&info, info.pid == 0x0704) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(variant) = vov_core::protocols::evision_kb::variant_for(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            ) {
                let (need_in, need_out) = vov_core::protocols::evision_kb::min_reports(variant);
                if info.input_len >= need_in && info.output_len >= need_out {
                    return Some(match crate::evision_io::query(&info) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
            }
            if vov_core::protocols::yjx_mouse::is_candidate(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
                info.output_len,
            ) {
                return Some(match crate::yjx_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            let is_compx = vov_core::protocols::compx::devices().iter().any(|entry| {
                entry.vid.eq_ignore_ascii_case(parts[0])
                    && entry.pid.eq_ignore_ascii_case(parts[1])
                    && vov_core::protocols::adapter::parse_u16(&entry.usage_page).ok()
                        == Some(info.usage_page)
                    && vov_core::protocols::adapter::parse_u16(&entry.usage).ok() == Some(info.usage)
            });
            if is_compx {
                return Some(match crate::compx_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vov_core::protocols::mchose_glw::is_candidate(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
                info.output_len,
                &info.product,
            ) {
                return Some(match crate::mchose_glw_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::mchose_glw_ext::row_for(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            ) {
                if vov_core::protocols::mchose_glw_ext::is_candidate(
                    row,
                    info.input_len,
                    info.output_len,
                    info.feature_len,
                    &info.input_report_ids,
                    &info.output_report_ids,
                    &info.path,
                ) {
                    return Some(match crate::mchose_glw_ext_io::query(&info) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
            }
            if vov_core::protocols::mchose_qhw::is_candidate(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
                info.input_len,
                info.output_len,
                &info.input_report_ids,
                &info.output_report_ids,
            ) {
                return Some(match crate::mchose_qhw_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vov_core::protocols::vgn_dragonfly3::row_for(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
            )
            .is_some()
                && vov_core::protocols::vgn_dragonfly3::is_candidate(
                    info.vid,
                    info.pid,
                    info.usage_page,
                    info.usage,
                    info.input_len,
                    info.output_len,
                    &info.input_report_ids,
                    &info.output_report_ids,
                )
            {
                return Some(match crate::vgn_dragonfly3_io::query(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vov_core::protocols::mchose_a7::v3_is_candidate(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
                info.input_len,
                info.output_len,
                &info.input_report_ids,
                &info.output_report_ids,
            ) {
                return Some(match crate::mchose_a7_io::query_v3(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if vov_core::protocols::mchose_a7::v2_is_candidate(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
                info.feature_len,
                info.input_len,
                info.output_len,
                &info.path,
            ) {
                return Some(match crate::mchose_a7_io::query_v2(&info) {
                    Ok(reading) => QuickReading {
                        battery: Some(reading.battery as i32),
                        charge: reading.charging,
                        connected: true,
                    },
                    Err(_) => QuickReading { battery: None, charge: None, connected: false },
                });
            }
            if let Some(row) = vov_core::protocols::vgn_kc2::row_for(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
            ) {
                if info.input_len == vov_core::protocols::vgn_kc2::REPORT_LEN
                    && info.output_len == vov_core::protocols::vgn_kc2::REPORT_LEN
                    && vov_core::protocols::vgn_kc2::interface_matches(row, &info.path)
                {
                    return Some(match crate::vgn_kc2_io::query(&info) {
                        Ok(reading) => QuickReading {
                            battery: Some(reading.battery as i32),
                            charge: reading.charging,
                            connected: true,
                        },
                        Err(_) => QuickReading { battery: None, charge: None, connected: false },
                    });
                }
            }
            if let Ok(Some(strength)) = crate::strength::read(&info) {
                return Some(QuickReading {
                    battery: Some(strength.battery as i32),
                    charge: None,
                    connected: true,
                });
            }
        }
        return fallback;
    }
    if let Some(rest) = id.strip_prefix("apple-ble-") {
        let model_hex = rest.get(..4).unwrap_or("");
        let Ok(model) = u16::from_str_radix(model_hex, 16) else {
            return None;
        };
        let suffix = rest.get(4..).unwrap_or("");
        let advertisement = crate::apple_ble::snapshot()
            .into_iter()
            .find(|(adv, _)| adv.model == model)
            .map(|(adv, _)| adv)?;
        let (battery, charge) = if advertisement.single_battery {
            (advertisement.battery, advertisement.left_charging)
        } else {
            match suffix {
                "-left" => (advertisement.left, advertisement.left_charging),
                "-right" => (advertisement.right, advertisement.right_charging),
                "-case" => (advertisement.case_battery, advertisement.case_charging),
                _ => advertisement.summary(),
            }
        };
        return Some(QuickReading {
            battery: battery.map(i32::from),
            charge,
            connected: true,
        });
    }
    if let Some(raw_key) = id.strip_prefix("bt-") {
        let (key, part_index) = match raw_key.rsplit_once("-part-") {
            Some((base, suffix)) => (
                base,
                u16::from_str_radix(suffix, 16).ok().map(usize::from),
            ),
            None => (raw_key, None),
        };
        for node in crate::bt::read_all() {
            if node.key == key {
                if let Some(handle) = part_index {
                    let Some(address) = u64::from_str_radix(node.address.trim(), 16).ok() else {
                        return None;
                    };
                    let parts = crate::bt_gatt::standard_battery_parts(address);
                    return parts
                        .into_iter()
                        .find(|part| usize::from(part.handle) == handle)
                        .map(|part| QuickReading {
                            battery: Some(i32::from(part.level)),
                            charge: None,
                            connected: true,
                        });
                }
                let level = node
                    .level
                    .and_then(|level| {
                        hid_battery::from_windows_property(level, node.connected.unwrap_or(false))
                            .ok()
                    })
                    .map(|reading| reading.battery as i32);
                return Some(QuickReading {
                    battery: level,
                    charge: None,
                    connected: node.connected.unwrap_or(false),
                });
            }
        }
        // The paired node is gone from the device tree.
        return Some(QuickReading { battery: None, charge: None, connected: false });
    }
    // XInput rows: ask the slot again without enumerating HID. XInput ids are
    // `xinput-<vid>-<pid>-slot<n>`; a missing slot is a real absence, not a miss.
    if let Some(rest) = id.strip_prefix("xinput-") {
        let slot = rest
            .rsplit_once("slot")
            .and_then(|(_, slot)| slot.parse::<u8>().ok())?;
        let pad = crate::xinput::enumerate().into_iter().find(|pad| pad.slot == slot)?;
        let battery = match crate::xinput::classify(pad.battery_type, pad.battery_level) {
            crate::xinput::Battery::Tier { percent, .. } if pad.battery_query_ok => {
                Some(percent as i32)
            }
            _ => None,
        };
        return Some(QuickReading { battery, charge: None, connected: true });
    }
    fallback
}

/// Exact GLW admission: identity/capacity gate plus one eligible collection in
/// the interface group. Two matching collections are ambiguous, so nothing is
/// sent for either (a collection-wide capacity cannot prove per-slot layout).
fn mchose_glw_eligible(info: &hid::DeviceInfo, all: &[hid::DeviceInfo]) -> bool {
    use vov_core::protocols::mchose_glw;
    mchose_glw::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
        &info.product,
    ) && all
        .iter()
        .filter(|other| {
            other.key == info.key
                && mchose_glw::is_candidate(
                    other.vid,
                    other.pid,
                    other.usage_page,
                    other.usage,
                    other.input_len,
                    other.output_len,
                    &other.product,
                )
        })
        .count()
        == 1
}

/// MCHOSE GLW extension admission: exact product identity on the shared
/// 3837:3033 receiver, model-specific descriptor gate, and exactly one
/// identity-matching collection (even a duplicate with bad caps is ambiguous).
fn mchose_glw_ext_eligible(
    info: &hid::DeviceInfo,
    all: &[hid::DeviceInfo],
) -> Option<&'static vov_core::protocols::mchose_glw_ext::Row> {
    use vov_core::protocols::mchose_glw_ext;
    let row = mchose_glw_ext::row_for(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        &info.product,
    )?;
    if !mchose_glw_ext::is_candidate(
        row,
        info.input_len,
        info.output_len,
        info.feature_len,
        &info.input_report_ids,
        &info.output_report_ids,
        &info.path,
    ) {
        return None;
    }
    let count = all
        .iter()
        .filter(|other| {
            other.key == info.key
                && mchose_glw_ext::row_for(
                    other.vid,
                    other.pid,
                    other.usage_page,
                    other.usage,
                    &other.product,
                )
                .is_some_and(|other_row| other_row.model == row.model)
        })
        .count();
    (count == 1).then_some(row)
}

/// MCHOSE QHW admission: exact allowlisted product, FF80:0001, sole report ID
/// 0x4D in both directions, descriptor capacities in range, and one eligible
/// collection identity in the interface group (公开协议资料 rejects duplicates
/// even when the second copy has unusable caps).
fn mchose_qhw_eligible(info: &hid::DeviceInfo, all: &[hid::DeviceInfo]) -> bool {
    use vov_core::protocols::mchose_qhw;
    if !mchose_qhw::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        &info.product,
        info.input_len,
        info.output_len,
        &info.input_report_ids,
        &info.output_report_ids,
    ) {
        return false;
    }
    all.iter()
        .filter(|other| {
            other.key == info.key
                && mchose_qhw::identifies(
                    other.vid,
                    other.pid,
                    other.usage_page,
                    other.usage,
                    &other.product,
                )
        })
        .count()
        == 1
}

/// VGN Dragonfly 3 admission: exact 391D:1A01/1A03 FF01:0010, 65-byte
/// unnumbered input/output with sole report ID 0, one matching collection.
fn vgn_dragonfly3_eligible(
    info: &hid::DeviceInfo,
    all: &[hid::DeviceInfo],
) -> Option<&'static str> {
    use vov_core::protocols::vgn_dragonfly3;
    let name = vgn_dragonfly3::row_for(info.vid, info.pid, info.usage_page, info.usage)?;
    if !vgn_dragonfly3::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
        &info.input_report_ids,
        &info.output_report_ids,
    ) {
        return None;
    }
    let count = all
        .iter()
        .filter(|other| {
            other.key == info.key
                && vgn_dragonfly3::row_for(
                    other.vid,
                    other.pid,
                    other.usage_page,
                    other.usage,
                )
                .is_some()
        })
        .count();
    (count == 1).then_some(name)
}

/// VGN kc2 admission: exact VID:PID row, FFC1:0001, 64-byte input/output,
/// documented interface number and one eligible collection in the group.
fn vgn_kc2_eligible(
    info: &hid::DeviceInfo,
    all: &[hid::DeviceInfo],
) -> Option<&'static vov_core::protocols::vgn_kc2::Row> {
    use vov_core::protocols::vgn_kc2;
    let row = vgn_kc2::row_for(info.vid, info.pid, info.usage_page, info.usage)?;
    if info.input_len != vgn_kc2::REPORT_LEN
        || info.output_len != vgn_kc2::REPORT_LEN
        || !vgn_kc2::interface_matches(row, &info.path)
    {
        return None;
    }
    let count = all
        .iter()
        .filter(|other| {
            other.key == info.key
                && vgn_kc2::row_for(other.vid, other.pid, other.usage_page, other.usage)
                    .is_some_and(|other_row| {
                        vgn_kc2::interface_matches(other_row, &other.path)
                            && other.input_len == vgn_kc2::REPORT_LEN
                            && other.output_len == vgn_kc2::REPORT_LEN
                    })
        })
        .count();
    (count == 1).then_some(row)
}

/// Everything one scan found. Never fails: a device that cannot be read lands in
/// "errors" so the UI can say why instead of silently showing nothing.
/// Exact VID:PID + collection matches inside one device-key group for the
/// Rapoo rows (passive families and the GEN1_BA / wired R7 additions). Only
/// rows listed in `protocols::rapoo::ROWS` qualify: no wildcard PID, no other
/// usage page.
fn rapoo_choices<'a>(
    group: &[&'a hid::DeviceInfo],
    pid: u16,
) -> Vec<(&'a hid::DeviceInfo, &'static vov_core::protocols::rapoo::Row)> {
    group
        .iter()
        .filter(|info| info.pid == pid)
        .filter_map(|info| {
            vov_core::protocols::rapoo::row_for(pid, info.usage_page, info.usage)
                .map(|row| (*info, row))
        })
        .collect()
}


/// Exactly one strictly admitted Cloud Alpha Wireless collection per physical
/// receiver. Multiple matching slices are ambiguous and nothing is queried.
fn hyperx_alpha_unique<'a>(
    group: &[&'a hid::DeviceInfo],
) -> Result<&'a hid::DeviceInfo, String> {
    let mut found = group.iter().copied().filter(|info| {
        vov_core::protocols::hyperx_alpha_wireless::eligible(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            info.input_len,
            info.output_len,
            info.feature_len,
            &info.path,
        )
    });
    let Some(first) = found.next() else {
        return Err("no FF43:0202 mi_03 col01 31-byte collection with feature_len 0 (need exactly one); not queried".to_string());
    };
    if found.next().is_some() {
        return Err("multiple eligible FF43:0202 31-byte collections (need exactly one); not queried".to_string());
    }
    Ok(first)
}

/// Exactly one strictly admitted Cloud Flight 2 passive collection per physical
/// receiver. Other nodes are never opened, and an ambiguous receiver is silent.
fn hyperx_flight2_unique<'a>(
    group: &[&'a hid::DeviceInfo],
) -> Result<&'a hid::DeviceInfo, String> {
    let mut found = group.iter().copied().filter(|info| {
        vov_core::protocols::hyperx_flight2::eligible(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            info.input_len,
        )
    });
    let Some(first) = found.next() else {
        return Err("no FF90:FF00 64-byte input collection (need exactly one); listener not opened".to_string());
    };
    if found.next().is_some() {
        return Err("multiple eligible FF90:FF00 64-byte collections (need exactly one); listener not opened".to_string());
    }
    Ok(first)
}

/// Exactly one strictly admitted Cloud Flight collection per physical receiver.
fn hyperx_flight_unique<'a>(
    group: &[&'a hid::DeviceInfo],
) -> Result<&'a hid::DeviceInfo, String> {
    let mut found = group.iter().copied().filter(|info| {
        vov_core::protocols::hyperx_flight::eligible(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        )
    });
    let Some(first) = found.next() else {
        return Err("no 20/20-byte FF53/FF90:0303 status collection (need exactly one); not queried".to_string());
    };
    if found.next().is_some() {
        return Err("multiple eligible FF53/FF90:0303 20-byte collections (need exactly one); not queried".to_string());
    }
    Ok(first)
}

/// Exactly one strictly admitted Cloud III S primary collection per physical
/// dongle. The IO layer receives the whole dongle group only after this check.
fn hyperx_cloud3s_unique<'a>(
    group: &[&'a hid::DeviceInfo],
) -> Result<&'a hid::DeviceInfo, String> {
    let mut found = group.iter().copied().filter(|info| {
        vov_core::protocols::hyperx_cloud3s::eligible(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        )
    });
    let Some(first) = found.next() else {
        return Err("no 01C0:0001 64/64-byte primary collection (need exactly one); not queried".to_string());
    };
    if found.next().is_some() {
        return Err("multiple eligible 01C0:0001 64-byte collections (need exactly one); not queried".to_string());
    }
    Ok(first)
}

/// Exactly one strictly admitted Pulsefire Haste Wireless collection per PID.
fn hyperx_haste_unique<'a>(
    group: &[&'a hid::DeviceInfo],
) -> Result<&'a hid::DeviceInfo, String> {
    let mut found = group.iter().copied().filter(|info| {
        vov_core::protocols::hyperx_haste::eligible(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        )
    });
    let Some(first) = found.next() else {
        return Err("no 65/65-byte FF00:0001 collection (need exactly one); not queried".to_string());
    };
    if found.next().is_some() {
        return Err("multiple eligible FF00:0001 65-byte collections (need exactly one); not queried".to_string());
    }
    Ok(first)
}

/// Physical identity for the new HyperX rows: drop the composite interface
/// segment as well as collections, so an audio interface and the vendor
/// interface of one dongle produce one row, while two dongles stay apart.
fn hyperx_physical_key(key: &str) -> String {
    let cut = receiver_key(key);
    cut.split('&')
        .filter(|part| !part.starts_with("mi_"))
        .collect::<Vec<_>>()
        .join("&")
}

// ---------- Sony INZONE H5 / H9 II / Buds ----------

/// One physical receiver: `hid::device_key` already dropped `&colNN`; drop
/// `&mi_XX` too so two FF04 collections on different interfaces of the same
/// composite receiver count as one receiver (and as ambiguity when both match).
fn sony_receiver_key(key: &str) -> String {
    key.split('&')
        .filter(|part| !part.to_ascii_lowercase().starts_with("mi_"))
        .collect::<Vec<_>>()
        .join("&")
}

fn sony_candidate_id(info: &hid::DeviceInfo, model: sony::Model, part: sony::Part) -> String {
    let base = format!(
        "hid-{:04x}-{:04x}-{:04x}-{}",
        info.vid, info.pid, info.usage_page, info.usage
    );
    match (model.is_buds(), part.suffix()) {
        (true, Some(suffix)) => format!("{base}-{suffix}"),
        _ => base,
    }
}

/// Turn one Sony query result (or its failure) into the rows the device table
/// shows: one row for H5 / H9 II and three rows for Buds (left, right, case).
/// A recognised receiver keeps its row(s) with `battery: None` when the query
/// failed or a unit reported 0xFF, so the UI shows `—` instead of dropping it.
fn sony_candidates(
    info: &hid::DeviceInfo,
    model: sony::Model,
    result: Result<sony::Status, String>,
    now_ms: u64,
) -> Vec<Candidate> {
    let parts: &[sony::Part] = if model.is_buds() {
        &[sony::Part::Left, sony::Part::Right, sony::Part::Case]
    } else {
        &[sony::Part::Headset]
    };
    let (status, error) = match result {
        Ok(status) => (Some(status), None),
        Err(error) => (None, Some(error)),
    };
    parts
        .iter()
        .map(|&part| {
            let unit = status.as_ref().and_then(|status| status.unit(part));
            let level = unit.and_then(|unit| unit.level);
            let available = level.is_some();
            let charging = if available {
                unit.and_then(|unit| unit.charging)
            } else {
                None
            };
            let (name_zh, name_en) = sony::unit_name(model, part);
            let note = match (&error, unit) {
                (Some(error), _) => format!(
                    "{} recognised; battery query did not answer: {error}",
                    model.name()
                ),
                (None, Some(unit)) if available => format!(
                    "Sony HCI BATTERY_INFO reply: level {}%, charging {:?}",
                    unit.level.unwrap_or(0),
                    unit.charging
                ),
                _ => format!(
                    "{} recognised; reply carries no usable level for this unit",
                    model.name()
                ),
            };
            Candidate {
                id: sony_candidate_id(info, model, part),
                vidpid: info.vidpid(),
                product: if info.product.is_empty() {
                    model.name().to_string()
                } else {
                    info.product.clone()
                },
                name_zh: name_zh.to_string(),
                name_en: name_en.to_string(),
                instance: info.key.clone(),
                protocol: sony::ID.to_string(),
                kind: "headset".to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery: level.map(i32::from),
                charge_flag: charging,
                trust: "documented".to_string(),
                connected: available,
                sampled_at_ms: available.then_some(now_ms),
                note,
            }
        })
        .collect()
}

/// Collections of one ASUS ROG standalone 65-byte keyboard that qualify for the
/// single read-only `00 12 01` query. Several HID collections of one dongle can
/// share the vendor page; only the exact FF00:0001 65/65-byte ones are kept and
/// the scan collapses them to one row. Exact VID:PID + product guard, never a
/// wildcard.
fn asus_rog_choices<'a>(
    row: &vov_core::protocols::asus_rog::Row,
    collections: &'a [hid::DeviceInfo],
) -> Vec<&'a hid::DeviceInfo> {
    collections
        .iter()
        .filter(|info| {
            vov_core::protocols::asus_rog::collection_matches(
                row,
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
                info.output_len,
                &info.product,
            )
        })
        .collect()
}

/// One battery-bearing endpoint per registered row (exact PID): every
/// qualifying HID collection of the keyboard is tried, but they collapse into
/// one device row because a keyboard's several collections are not several
/// keyboards. Pure so the collapse is testable without hardware.
fn asus_rog_groups<'a>(
    collections: &'a [hid::DeviceInfo],
) -> Vec<(
    &'static vov_core::protocols::asus_rog::Row,
    Vec<&'a hid::DeviceInfo>,
)> {
    vov_core::protocols::asus_rog::ROWS
        .iter()
        .filter_map(|row| {
            let choices = asus_rog_choices(row, collections);
            (!choices.is_empty()).then_some((row, choices))
        })
        .collect()
}

/// Build the one candidate row for an ASUS ROG 65-byte keyboard from the query
/// outcome. A failed/silent query still yields a recognised row with
/// `battery: None` (asleep), never drops the keyboard and never shows 0 %.
fn asus_rog_candidate(
    row: &vov_core::protocols::asus_rog::Row,
    info: &hid::DeviceInfo,
    answer: Result<vov_core::protocols::Reading, String>,
) -> (Candidate, Option<String>) {
    let error_line = answer
        .as_ref()
        .err()
        .map(|error| format!("asus-rog {}: {error}", info.label()));
    let (battery, charge_flag, connected, sampled_at_ms, note) = match answer {
        Ok(reading) => (
            Some(reading.battery as i32),
            reading.charging,
            true,
            Some(vov_core::rules::now_millis().max(0) as u64),
            reading.note,
        ),
        Err(error) => (
            None,
            None,
            false,
            None,
            format!(
                "{} recognised; battery query did not answer: {error}",
                row.name_en
            ),
        ),
    };
    let candidate = Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            row.name_en.to_string()
        } else {
            info.product.clone()
        },
        name_zh: row.name_zh.to_string(),
        name_en: row.name_en.to_string(),
        instance: info.key.clone(),
        protocol: vov_core::protocols::asus_rog::ID.to_string(),
        kind: row.kind.to_string(),
        model_key: None,
        conn: row.conn.to_string(),
        battery,
        charge_flag,
        trust: "documented".to_string(),
        connected,
        sampled_at_ms,
        note,
    };
    (candidate, error_line)
}


/// Candidates for Xbox pads exposed through XInput 1.4 (USB cable or the Xbox
/// Wireless Adapter). XInput publishes no percentage: wireless pads only have
/// four coarse tiers, so those rows carry `trust = "estimated"`. A wired pad
/// or one whose battery query does not answer is still returned (battery None,
/// `connected = true`) so it shows as a recognised gamepad with an em dash.
///
/// XInput has no Bluetooth identity and its slots are not persisted hardware
/// ids, so the Bluetooth preference is a count heuristic (the same one the
/// reference reader uses): each connected Bluetooth Xbox gamepad with a real
/// Windows percentage absorbs one wireless-tier XInput row (lowest slot
/// first). Wired/unknown XInput rows are never absorbed, and a Bluetooth row
/// with no battery does not count.
fn xinput_candidates(pads: &[crate::xinput::Pad], existing: &[Candidate]) -> Vec<Candidate> {
    let mut bluetooth_with_level = existing
        .iter()
        .filter(|device| {
            device.conn == "bt"
                && device.kind == "gamepad"
                && device.connected
                && device.battery.is_some()
                && (crate::xinput::is_xbox_vidpid(&device.vidpid)
                    || device.name_en.to_ascii_lowercase().contains("xbox")
                    || device.product.to_ascii_lowercase().contains("xbox"))
        })
        .count();
    let now = vov_core::rules::now_millis().max(0) as u64;
    let mut out = Vec::new();
    for pad in pads {
        // XInput also carries third-party pads (FlyDigi, GameSir, 8BitDo, ...).
        // Dropping every non-Microsoft VID made a controller vanish completely
        // whenever its vendor HID mode was not active. Keep them as recognised
        // gamepads with an honest dash when XInput exposes no percentage; a
        // precise HID reader with a reading still wins through the dedup below.
        let (vid, pid) = pad.identity.unwrap_or((crate::xinput::XBOX_VID, 0));
        let vidpid = format!("{vid:04X}:{pid:04X}");
        if pad.identity.is_some()
            && existing.iter().any(|device| {
                device.kind == "gamepad"
                    && device.connected
                    && device.battery.is_some()
                    && device.vidpid.eq_ignore_ascii_case(&vidpid)
            })
        {
            // A precise HID reader already covers this pad; an XInput tier must
            // not add a second row for it.
            continue;
        }
        let (battery, trust, conn, note) = match crate::xinput::classify(
            pad.battery_type,
            pad.battery_level,
        ) {
            crate::xinput::Battery::Tier { level, percent } => {
                if bluetooth_with_level > 0 {
                    // Windows Bluetooth already publishes an exact Xbox
                    // percentage for this pad family: prefer it over the tier.
                    bluetooth_with_level -= 1;
                    continue;
                }
                (
                    Some(percent as i32),
                    "estimated",
                    "rf",
                    format!(
                        "XInput 1.4 wireless battery tier {level} -> {percent}% estimate; XInput has no percentage"
                    ),
                )
            }
            crate::xinput::Battery::Wired => (
                None,
                "documented",
                "usb",
                "XInput 1.4 wired gamepad: connected, no battery percentage".to_string(),
            ),
            crate::xinput::Battery::UnknownLevel => (
                None,
                "documented",
                "rf",
                format!(
                    "XInput 1.4 battery type 0x{:02X} with unknown level 0x{:02X}: no percentage",
                    pad.battery_type, pad.battery_level
                ),
            ),
            crate::xinput::Battery::Unknown => (
                None,
                "documented",
                "rf",
                format!(
                    "XInput 1.4 battery type 0x{:02X}: no battery percentage{}",
                    pad.battery_type,
                    if pad.battery_query_ok { "" } else { "; battery query failed" }
                ),
            ),
        };
        let (name_zh, name_en) = match vid {
            crate::xinput::XBOX_VID => ("Xbox 无线手柄".to_string(), "Xbox Wireless Controller".to_string()),
            0x04B4 | 0x04B5 => ("飞智 手柄".to_string(), "FlyDigi Controller".to_string()),
            0x3537 => ("盖世小鸡 手柄".to_string(), "GameSir Controller".to_string()),
            0x2DC8 => ("八位堂 手柄".to_string(), "8BitDo Controller".to_string()),
            0x20BC | 0x20DD => ("北通 手柄".to_string(), "BETOP Controller".to_string()),
            0x0F0D => ("HORI 手柄".to_string(), "HORI Controller".to_string()),
            _ => ("游戏手柄".to_string(), "Game Controller".to_string()),
        };
        out.push(Candidate {
            id: format!("xinput-{vid:04x}-{pid:04x}-slot{}", pad.slot),
            vidpid,
            product: name_en.clone(),
            name_zh,
            name_en,
            instance: format!("xinput-slot-{}", pad.slot),
            protocol: "xinput".to_string(),
            kind: "gamepad".to_string(),
            model_key: None,
            conn: conn.to_string(),
            battery,
            charge_flag: None,
            trust: trust.to_string(),
            connected: true,
            sampled_at_ms: Some(now),
            note,
        });
    }
    out
}


/// Build the row for one recognised Sony controller. Even when the passive
/// read failed (minimal Bluetooth report, no report inside the 250 ms window,
/// or a handle another process holds), the HID collection proves the device
/// is present: keep the row connected with battery None (—), never drop it.
fn sony_candidate(info: &hid::DeviceInfo, outcome: Result<Reading, String>) -> Candidate {
    let link = sony_gamepad::link_from_path(&info.path);
    let model = sony_gamepad::Model::from_pid(info.pid);
    let (name_zh, name_en) = model
        .map(sony_gamepad::Model::names)
        .unwrap_or(("索尼手柄", "Sony Controller"));
    let (battery, charge_flag, sampled_at_ms, note) = match outcome {
        Ok(reading) => (
            Some(reading.battery as i32),
            reading.charging,
            Some(vov_core::rules::now_millis().max(0) as u64),
            reading.note,
        ),
        Err(error) => (
            None,
            None,
            None,
            format!("Sony controller recognised; passive read failed: {error}"),
        ),
    };
    Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            name_en.to_string()
        } else {
            info.product.clone()
        },
        name_zh: name_zh.to_string(),
        name_en: name_en.to_string(),
        instance: info.key.clone(),
        protocol: sony_gamepad::ID.to_string(),
        kind: "gamepad".to_string(),
        model_key: None,
        conn: match link {
            sony_gamepad::Link::Bluetooth => "bt",
            sony_gamepad::Link::Usb => "usb",
        }
        .to_string(),
        battery,
        charge_flag,
        trust: "documented".to_string(),
        connected: true,
        sampled_at_ms,
        note,
    }
}

/// Row for a documented 8BitDo D-Input controller. The exact PID + collection
/// prove presence, so a failed passive read still leaves a visible row with
/// battery None (—), never a vanished device or a fabricated 0%.
fn eightbitdo_dinput_candidate(info: &hid::DeviceInfo, outcome: Result<Reading, String>) -> Candidate {
    let (name_zh, name_en) = eightbitdo::dinput_model(info.pid)
        .unwrap_or(("八位堂手柄", "8BitDo Controller"));
    let conn = if eightbitdo::is_bluetooth_path(&info.path) { "bt" } else { "usb" };
    let (battery, charge_flag, sampled_at_ms, note) = match outcome {
        Ok(reading) => (
            Some(reading.battery as i32),
            reading.charging,
            Some(vov_core::rules::now_millis().max(0) as u64),
            reading.note,
        ),
        Err(error) => (
            None,
            None,
            None,
            format!("8BitDo D-Input controller recognised; passive read failed: {error}"),
        ),
    };
    Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            name_en.to_string()
        } else {
            info.product.clone()
        },
        name_zh: name_zh.to_string(),
        name_en: name_en.to_string(),
        instance: info.key.clone(),
        protocol: eightbitdo::ID.to_string(),
        kind: "gamepad".to_string(),
        model_key: None,
        conn: conn.to_string(),
        battery,
        charge_flag,
        trust: "documented".to_string(),
        connected: true,
        sampled_at_ms,
        note,
    }
}

/// Row for the shared-PID 310B X-Input dongle. Only an identity-confirmed
/// Ultimate 2 (Ok or BatteryFailed after 0x6013 was proven) creates a row;
/// another model behind the same PID stays an error, never a mislabelled row.
fn eightbitdo_dongle_candidate(
    info: &hid::DeviceInfo,
    outcome: Result<Reading, crate::eightbitdo_io::DongleError>,
) -> Option<Candidate> {
    let (name_zh, name_en) = eightbitdo::dongle_names();
    let (battery, charge_flag, sampled_at_ms, note) = match outcome {
        Ok(reading) => (
            Some(reading.battery as i32),
            reading.charging,
            Some(vov_core::rules::now_millis().max(0) as u64),
            reading.note,
        ),
        Err(crate::eightbitdo_io::DongleError::BatteryFailed(error)) => (
            None,
            None,
            None,
            format!("8BitDo Ultimate 2 2.4G confirmed (0x6013); {error}"),
        ),
        Err(_) => return None,
    };
    Some(Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            name_en.to_string()
        } else {
            info.product.clone()
        },
        name_zh: name_zh.to_string(),
        name_en: name_en.to_string(),
        instance: info.key.clone(),
        protocol: eightbitdo::ID.to_string(),
        kind: "gamepad".to_string(),
        model_key: None,
        conn: "rf".to_string(),
        battery,
        charge_flag,
        trust: "documented".to_string(),
        connected: true,
        sampled_at_ms,
        note,
    })
}

/// One SteelSeries candidate from an answered row; `battery: None` keeps a
/// recognised collection visible with "—" when its query did not answer.
fn steelseries_candidate(
    info: &hid::DeviceInfo,
    row: &vov_core::protocols::steelseries::Row,
    battery: Option<i32>,
    charge_flag: Option<bool>,
    note: String,
) -> Candidate {
    Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            row.name.to_string()
        } else {
            info.product.clone()
        },
        name_zh: row.name.to_string(),
        name_en: row.name.to_string(),
        instance: info.key.clone(),
        protocol: vov_core::protocols::steelseries::ID.to_string(),
        kind: row.kind.to_string(),
        model_key: None,
        conn: "rf".to_string(),
        battery,
        charge_flag,
        trust: "documented".to_string(),
        connected: true,
        sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
        note,
    }
}

/// Turn one SteelSeries query outcome into a candidate plus the optional error
/// line. A recognised row whose query failed keeps its row with no level ("—").
fn steelseries_candidate_from(
    info: &hid::DeviceInfo,
    row: &vov_core::protocols::steelseries::Row,
    result: Result<Reading, String>,
    wildcard: bool,
) -> (Candidate, Option<String>) {
    match result {
        Ok(reading) => (
            steelseries_candidate(
                info,
                row,
                Some(reading.battery as i32),
                reading.charging,
                reading.note,
            ),
            None,
        ),
        Err(error) => {
            let origin = if wildcard {
                "recognised from its reply"
            } else {
                "recognised"
            };
            (
                steelseries_candidate(
                    info,
                    row,
                    None,
                    None,
                    format!("{} {origin}; battery query did not answer: {error}", row.name),
                ),
                Some(format!(
                    "steelseries{} {}: {error}",
                    if wildcard { " wildcard" } else { "" },
                    info.label()
                )),
            )
        }
    }
}

/// Collections of one ASUS ROG headset that pass the exact VID:PID, vendor
/// collection, interface and report-length guard of `asus_rog_audio`.
fn asus_rog_audio_choices<'a>(
    row: &vov_core::protocols::asus_rog_audio::Row,
    collections: &'a [hid::DeviceInfo],
) -> Vec<&'a hid::DeviceInfo> {
    collections
        .iter()
        .filter(|info| {
            vov_core::protocols::asus_rog_audio::collection_matches(
                row,
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                hid::interface_number(&info.path),
                info.input_len,
                info.output_len,
                info.feature_len,
            )
        })
        .collect()
}

/// One battery-bearing endpoint per exact ROG headset PID. Several matching
/// collections of one receiver collapse into one row; the caller tries each.
fn asus_rog_audio_groups<'a>(
    collections: &'a [hid::DeviceInfo],
) -> Vec<(
    &'static vov_core::protocols::asus_rog_audio::Row,
    Vec<&'a hid::DeviceInfo>,
)> {
    vov_core::protocols::asus_rog_audio::ROWS
        .iter()
        .filter_map(|row| {
            let choices = asus_rog_audio_choices(row, collections);
            (!choices.is_empty()).then_some((row, choices))
        })
        .collect()
}

/// Build the one candidate row for an ASUS ROG headset. A failed/silent query
/// still yields a recognised row with battery None and connected false, never
/// 0 % and never a dropped device.
fn asus_rog_audio_candidate(
    row: &vov_core::protocols::asus_rog_audio::Row,
    info: &hid::DeviceInfo,
    answer: Result<vov_core::protocols::Reading, String>,
) -> (Candidate, Option<String>) {
    let error_line = answer
        .as_ref()
        .err()
        .map(|error| format!("asus-rog-audio {}: {error}", info.label()));
    let (battery, charge_flag, connected, sampled_at_ms, note) = match answer {
        Ok(reading) => (
            Some(reading.battery as i32),
            reading.charging,
            true,
            Some(vov_core::rules::now_millis().max(0) as u64),
            reading.note,
        ),
        Err(error) => (
            None,
            None,
            false,
            None,
            format!(
                "{} recognised; battery query did not answer: {error}",
                row.name_en
            ),
        ),
    };
    let candidate = Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            row.name_en.to_string()
        } else {
            info.product.clone()
        },
        name_zh: row.name_zh.to_string(),
        name_en: row.name_en.to_string(),
        instance: info.key.clone(),
        protocol: vov_core::protocols::asus_rog_audio::ID.to_string(),
        kind: "headset".to_string(),
        model_key: None,
        conn: row.conn.to_string(),
        battery,
        charge_flag,
        trust: row.trust.to_string(),
        connected,
        sampled_at_ms,
        note,
    };
    (candidate, error_line)
}

/// Collections of one ASUS ROG direct / SpeedNova mouse that pass the exact
/// VID:PID, vendor collection, interface and report-length guard.
fn asus_rog_mouse_choices<'a>(
    row: &vov_core::protocols::asus_rog_mouse::Row,
    collections: &'a [hid::DeviceInfo],
) -> Vec<&'a hid::DeviceInfo> {
    collections
        .iter()
        .filter(|info| {
            vov_core::protocols::asus_rog_mouse::collection_matches(
                row,
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                hid::interface_number(&info.path),
                info.input_len,
                info.output_len,
            )
        })
        .collect()
}

fn asus_rog_mouse_groups<'a>(
    collections: &'a [hid::DeviceInfo],
) -> Vec<(
    &'static vov_core::protocols::asus_rog_mouse::Row,
    Vec<&'a hid::DeviceInfo>,
)> {
    vov_core::protocols::asus_rog_mouse::ROWS
        .iter()
        .filter_map(|row| {
            let choices = asus_rog_mouse_choices(row, collections);
            (!choices.is_empty()).then_some((row, choices))
        })
        .collect()
}

/// Build the one candidate row for an ASUS ROG mouse. A silent wired mouse or
/// asleep receiver still gets its recognised row with battery None.
fn asus_rog_mouse_candidate(
    row: &vov_core::protocols::asus_rog_mouse::Row,
    info: &hid::DeviceInfo,
    answer: Result<vov_core::protocols::Reading, String>,
) -> (Candidate, Option<String>) {
    let error_line = answer
        .as_ref()
        .err()
        .map(|error| format!("asus-rog-mouse {}: {error}", info.label()));
    let (battery, charge_flag, connected, sampled_at_ms, note) = match answer {
        Ok(reading) => (
            Some(reading.battery as i32),
            reading.charging,
            true,
            Some(vov_core::rules::now_millis().max(0) as u64),
            reading.note,
        ),
        Err(error) => (
            None,
            None,
            false,
            None,
            format!(
                "{} recognised; battery query did not answer: {error}",
                row.name_en
            ),
        ),
    };
    let candidate = Candidate {
        id: format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        ),
        vidpid: info.vidpid(),
        product: if info.product.is_empty() {
            row.name_en.to_string()
        } else {
            info.product.clone()
        },
        name_zh: row.name_zh.to_string(),
        name_en: row.name_en.to_string(),
        instance: info.key.clone(),
        protocol: vov_core::protocols::asus_rog_mouse::ID.to_string(),
        kind: "mouse".to_string(),
        model_key: None,
        conn: row.conn.to_string(),
        battery,
        charge_flag,
        trust: "documented".to_string(),
        connected,
        sampled_at_ms,
        note,
    };
    (candidate, error_line)
}

/// Run declarative adapter rules against live collections and append their
/// candidates. Shared by the early user-rule pass (user rules take precedence
/// over built-in protocol readers) and the bundled/community rules pass.
fn run_adapter_rules(
    rules: &[vov_core::protocols::adapter::AdapterRule],
    collections: &[hid::DeviceInfo],
    devices: &mut Vec<Candidate>,
    consumed: &mut std::collections::HashSet<String>,
    errors: &mut Vec<String>,
) {
    for rule in rules {
        let protocol = format!("adapter:{}", rule.id);
        if devices.iter().any(|device| device.protocol == protocol) {
            continue;
        }
        let candidates: Vec<&hid::DeviceInfo> = collections
            .iter()
            .filter(|info| !consumed.contains(&info.path))
            .filter(|info| crate::adapter::rule_matches_info(rule, info))
            .collect();
        let mut candidates = candidates;
        if candidates.len() > 1 {
            if let Some(target) = crate::adapter::verified_target_collection(rule) {
                let narrowed: Vec<&hid::DeviceInfo> = candidates
                    .into_iter()
                    .filter(|info| crate::adapter::collection_id(info) == target)
                    .collect();
                candidates = narrowed;
            }
        }
        if rule.is_active() && candidates.len() > 1 {
            errors.push(format!(
                "adapter {} is active but matches {} HID collections; add interface/length/product constraints until one exact target remains",
                rule.id,
                candidates.len()
            ));
            continue;
        }
        let limit = if rule.is_active() { 1 } else { 4 };
        for info in candidates.into_iter().take(limit) {
            let now_ms = vov_core::rules::now_millis().max(0) as u64;
            if crate::adapter::should_skip_rule(rule, info, now_ms) {
                continue;
            }
            match crate::adapter::query_rule(rule, info) {
                Ok(reading) => {
                    crate::adapter::note_rule_succeeded(rule, info);
                    let kind = if rule.kind.is_empty() || rule.kind == "unknown" {
                        kind_from_collection(info.usage_page, info.usage, &info.product)
                    } else {
                        rule.kind.as_str()
                    };
                    devices.push(Candidate {
                        id: format!(
                            "adp-{}-{:04x}-{:04x}-{:04x}-{}",
                            rule.id, info.vid, info.pid, info.usage_page, info.usage
                        ),
                        vidpid: info.vidpid(),
                        product: if info.product.is_empty() {
                            rule.name.clone()
                        } else {
                            info.product.clone()
                        },
                        name_zh: rule.name.clone(),
                        name_en: rule.name.clone(),
                        instance: info.key.clone(),
                        protocol: protocol.clone(),
                        kind: kind.to_string(),
                        model_key: None,
                        conn: rule.conn.clone(),
                        battery: Some(reading.battery as i32),
                        charge_flag: reading.charging,
                        trust: (if crate::adapter::rule_verified(rule) { "verified" } else { "documented" }).to_string(),
                        connected: true,
                        sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                        note: reading.note,
                    });
                    consumed.insert(info.path.clone());
                    break;
                }
                Err(error) => {
                    crate::adapter::note_rule_failed(rule, info, now_ms);
                    errors.push(format!("adapter {} {}: {}", rule.id, info.label(), error));
                }
            }
        }
    }
}
pub fn scan() -> Scan {
    let started = Instant::now();
    let scan_trace = std::env::var_os("VOV_SCAN_TRACE").is_some();
    macro_rules! scan_lap {
        ($name:expr) => {
            if scan_trace {
                eprintln!("scan-lap {:<14} total={}ms", $name, started.elapsed().as_millis());
            }
        };
    }
    let mut devices = Vec::new();
    let mut errors = Vec::new();
    let collections = hid::list();
    scan_lap!("list");
    // Passive Rapoo readers keep a read-only handle between scans so pushed
    // reports queued by Windows are not lost; close handles whose collection
    // is no longer enumerated.
    crate::rapoo_io::reap(collections.iter().map(|info| info.path.as_str()));
    // The HyperX Cloud Flight 2 dongle pushes a ~70 Hz heartbeat and drops state
    // frames when nobody drains its input ring, so its read-only listener is
    // also persistent across scans and reaped when the collection disappears.
    crate::hyperx_flight2_io::reap(collections.iter().map(|info| info.path.as_str()));
    // Collections already answered by a vendor driver; the standard battery
    // strength field and adapter rules never create a second row for them.
    let mut consumed: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 0. User-imported adapter rules run first. A rule is an explicit user
    //    instruction (often the fix for a device whose built-in reader fails or
    //    has the wrong layout); built-in readers must not consume the collection
    //    before it gets a chance. A failed rule consumes nothing, so the vendor
    //    protocols below still run as the fallback.
    let user_rules = crate::adapter::load_user_rules();
    if !user_rules.is_empty() {
        run_adapter_rules(&user_rules, &collections, &mut devices, &mut consumed, &mut errors);
    }

    // 1. ASUS ROG Omni receiver. The pairing table of every receiver is read
    //    first, because it is what proves which device classes are attached: a
    //    channel that answers FF AA can still be a real, paired device (asleep
    //    or switched off), while a channel with no slot behind it must not
    //    become a row at all.
    let mut pairing_tables: Vec<(String, Vec<asus_omni::PairedSlot>)> = Vec::new();
    for info in &collections {
        if info.vid != asus_omni::VID_ASUS
            || !matches!(info.pid, asus_omni::PID_OMNI_RECEIVER | asus_omni::PID_SPEEDNOVA_8K)
            || info.output_len == 0
        {
            continue;
        }
        if info.usage_page != asus_omni::PAGE_PAIRING {
            continue;
        }
        match read_pairing_table(info) {
            Ok(slots) => pairing_tables.push((receiver_key(&info.key).to_string(), slots)),
            Err(error) => errors.push(format!("{} {}: {error}", info.vidpid(), info.label())),
        }
    }

    for info in &collections {
        // 有线键盘（1C24）与有线鼠标（1A70）都不经接收器，各自是一台设备。
        let wired = info.pid == asus_omni::PID_WIRED_KEYBOARD
            || info.pid == asus_omni::PID_WIRED_MOUSE;
        if info.vid != asus_omni::VID_ASUS
            || (!matches!(info.pid, asus_omni::PID_OMNI_RECEIVER | asus_omni::PID_SPEEDNOVA_8K) && !wired)
            || info.output_len == 0
        {
            continue;
        }
        if info.usage_page != asus_omni::PAGE_KEYBOARD && info.usage_page != asus_omni::PAGE_MOUSE {
            continue;
        }
        // 0B05:1AD0's mouse channel belongs to asus_rog_mouse; only its
        // keyboard channel is read here so one mouse never becomes two rows.
        if info.pid == asus_omni::PID_SPEEDNOVA_8K && info.usage_page == asus_omni::PAGE_MOUSE {
            continue;
        }
        // The slot of *this* receiver, matched by the receiver part of the
        // collection key, so two receivers each use their own table.
        // A wired keyboard has no receiver and no pairing table: its own pid is
        // the model id (1C24 == the Azoth X this receiver also holds).
        let key = receiver_key(&info.key);
        let paired = if wired {
            None
        } else {
            pairing_tables
                .iter()
                .find(|(paired_key, _)| paired_key == key)
                .and_then(|(_, slots)| paired_slot_for(slots, info.usage_page))
        };
        let paired_pid = if wired {
            Some(info.pid)
        } else {
            paired.map(|slot| slot.pid)
        };
        let (name_zh, name_en) = asus_names(paired_pid, info.usage_page);
        let kind = asus_kind(paired_pid, info.usage_page).to_string();
        // One logical model across the wired endpoint (1C24/1A70), the paired
        // receiver channel (1C25/1A72) and Bluetooth. Unknown paired PIDs keep
        // no key: their generic name must not fold into a known model.
        let model_key = if info.pid == asus_omni::PID_WIRED_KEYBOARD
            || paired_pid == Some(PAIRED_KEYBOARD_PID)
        {
            Some(MODEL_ASUS_AZOTH_X.to_string())
        } else if info.pid == asus_omni::PID_WIRED_MOUSE
            || paired_pid == Some(PAIRED_MOUSE_PID)
        {
            Some(MODEL_ASUS_GLADIUS3_AP.to_string())
        } else {
            None
        };
        let mut driver = asus_omni::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        // One bounded re-poll: FF AA means the paired device dozed off, and a
        // second read right after usually still answers FF AA. The scan has to
        // stay fast enough for the 立即刷新 button, so this is 1 retry, not the
        // 3s/5s/10s ladder the polling loop would use. A sleeping channel is the
        // slow case here: the old 500 ms + 300 ms + 500 ms worst case cost ~1.3 s
        // per silent channel, and the periodic read runs the whole scan again
        // every minute. The quick reader already uses 220 ms for the same
        // protocol; 300 ms per try and a 150 ms gap keep a real answer inside
        // budget while cutting a silent channel's wait in half.
        let mut answer = converse(&mut driver, info, 300);
        // Only a device that actually answered (the FF AA pair / a frame with
        // no level) is worth a second try: it was awake for an instant. A
        // channel that simply timed out is asleep or unplugged, and polling it
        // again only doubles the wait - this was ~600 ms of every minute's read.
        let retry = matches!(&answer, Err(error) if error.contains("FF AA") || error.contains("no battery level"));
        if retry {
            std::thread::sleep(std::time::Duration::from_millis(150));
            driver = asus_omni::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
            answer = converse(&mut driver, info, 300);
        }
        match answer {
            Ok(reading) => devices.push(Candidate {
                id,
                vidpid: info.vidpid(),
                product: name_en.clone(),
                name_zh,
                name_en,
                instance: info.key.clone(),
                protocol: asus_omni::ID.to_string(),
                kind,
                model_key: model_key.clone(),
                // 有线要标成 usb：power 层据此按「这条链路本身传电」判定，
                // 而不是当成只证明接收器存在的 2.4G。
                conn: if wired { "usb".to_string() } else { "rf".to_string() },
                battery: Some(reading.battery as i32),
                // ROG Azoth 96 HE / Lite: the receiver's level byte is verified,
                // but its charge byte was not verified for the 1C10/1C11/1C12
                // family. Keep charge unknown instead of publishing a false state.
                charge_flag: if matches!(paired_pid, Some(0x1C10) | Some(0x1C11) | Some(0x1C12) | Some(0x1EC3)) {
                    None
                } else {
                    reading.charging
                },
                trust: "verified".to_string(),
                connected: true,
                sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                note: reading.note,
            }),
            Err(error) => match paired_pid {
                // Paired but silent: the device exists, the level is unknown.
                // 0% would be a lie, so battery stays None and the row is asleep.
                Some(pid) => devices.push(Candidate {
                    id,
                    vidpid: info.vidpid(),
                    product: name_en.clone(),
                    name_zh,
                    name_en,
                    instance: info.key.clone(),
                    protocol: asus_omni::ID.to_string(),
                    kind,
                    model_key: model_key.clone(),
                    conn: if wired { "usb".to_string() } else { "rf".to_string() },
                    battery: None,
                    // No answer means no charge bit this pass: `None`, not false.
                    charge_flag: None,
                    trust: "documented".to_string(),
                    connected: false,
                    sampled_at_ms: None,
                    note: format!(
                        "paired pid {pid:04X}, no answer (asleep/off): {error}"
                    ),
                }),
                // No slot on this receiver: this channel belongs to nothing, so
                // reporting it would invent a device.
                None => errors.push(format!(
                    "{} {}: {error} (no paired slot for this channel)",
                    info.vidpid(),
                    info.label()
                )),
            },
        }
        consumed.insert(info.path.clone());
    }

    scan_lap!("asus");
    // 2. XIBERIA T7 headset: 36F9:F009 on 0xFF90 answers `55 10 01 00` and
    //    36F9:F008 on 0xFF00 answers the legacy `55 65 00`. The GT takes up to
    //    ~290 ms because the query crosses the 2.4 GHz link, so it gets a 900 ms
    //    read timeout; the older model answers from the receiver and keeps 300.
    for info in &collections {
        if info.vid != xiberia::VID_XIBERIA || info.output_len == 0 {
            continue;
        }
        if !xiberia::matches(info.vid, info.pid, info.usage_page) {
            continue;
        }
        let mut driver =
            xiberia::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        let timeout = if info.pid == xiberia::PID_T7_GT {
            900
        } else {
            300
        };
        match converse(&mut driver, info, timeout) {
            Ok(reading) => {
                let (name_zh, name_en) = xiberia_names(info.pid, &info.product);
                let on_power = reading.on_power;
                devices.push(Candidate {
                    id,
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        name_en.clone()
                    } else {
                        info.product.clone()
                    },
                    name_zh,
                    name_en,
                    instance: info.key.clone(),
                    protocol: xiberia::ID.to_string(),
                    kind: "headset".to_string(),
                    model_key: None,
                    conn: "rf".to_string(),
                    // A docked/cabled answer proves power, not a percentage:
                    // keep the last real level and let the power machine show
                    // charging/full instead of painting the row asleep.
                    battery: if on_power { None } else { Some(reading.battery as i32) },
                    charge_flag: reading.charging,
                    trust: "verified".to_string(),
                    connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                    note: reading.note,
                });
            }
            Err(error) => {
                // A T7 that does not answer is not a broken scan. It is a headset
                // that is off, out of range, or sitting on its charging dock —
                // where the receiver answers from memory with the link flag
                // clear. The row keeps its last measured level and goes asleep;
                // it is never dropped and its level is never shown as 0%.
                let (name_zh, name_en) = xiberia_names(info.pid, &info.product);
                devices.push(Candidate {
                    id,
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        name_en.clone()
                    } else {
                        info.product.clone()
                    },
                    name_zh,
                    name_en,
                    instance: info.key.clone(),
                    protocol: xiberia::ID.to_string(),
                    kind: "headset".to_string(),
                    model_key: None,
                    conn: "rf".to_string(),
                    battery: None,
                    charge_flag: None,
                    trust: "verified".to_string(),
                    connected: false,
                    sampled_at_ms: None,
                    note: error,
                });
            }
        }
        consumed.insert(info.path.clone());
    }

    scan_lap!("xiberia");
    // 2.05 XIBERIA / CROCIRIS X7 series mice. The 8K 2.4G receiver (36F9:AA20)
    //      serves X7, X7 Pro Max and X7 Ultra Max; AA22 serves X7S; the wired
    //      product ids are AA10/AA21/AA23/AA25 and FFFF is the generic wireless
    //      mouse receiver. Only the FF0A:0001 vendor collection answers `AA 12`.
    //      The receiver/protocol carries no model string, so AA20 is named as the
    //      X7 series and each wired product id keeps its exact model name.
    let mut x7_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = crociris_x7::row_for(info.pid) else {
            continue;
        };
        if !crociris_x7::eligible(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            info.input_len,
            info.output_len,
        ) {
            continue;
        }
        if !x7_seen.insert(info.key.clone()) {
            continue;
        }
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        match crate::crociris_x7_io::query(info) {
            Ok(reading) => {
                devices.push(Candidate {
                    id,
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        row.name_en.to_string()
                    } else {
                        info.product.clone()
                    },
                    name_zh: row.name_zh.to_string(),
                    name_en: row.name_en.to_string(),
                    instance: info.key.clone(),
                    protocol: crociris_x7::ID.to_string(),
                    kind: "mouse".to_string(),
                    model_key: Some(row.model_key.to_string()),
                    conn: row.conn.to_string(),
                    battery: Some(reading.battery as i32),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                    note: reading.note,
                });
            }
            Err(error) => {
                // Recognised mouse whose radio is asleep/off or temporarily
                // unlinked: keep the row visible with an honest dash, never 0%.
                devices.push(Candidate {
                    id,
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        row.name_en.to_string()
                    } else {
                        info.product.clone()
                    },
                    name_zh: row.name_zh.to_string(),
                    name_en: row.name_en.to_string(),
                    instance: info.key.clone(),
                    protocol: crociris_x7::ID.to_string(),
                    kind: "mouse".to_string(),
                    model_key: Some(row.model_key.to_string()),
                    conn: row.conn.to_string(),
                    battery: None,
                    charge_flag: None,
                    trust: "documented".to_string(),
                    connected: false,
                    sampled_at_ms: None,
                    note: error,
                });
            }
        }
        consumed.insert(info.path.clone());
    }

    // 2.95 Logitech Centurion bridge headsets: G PRO X 2 LIGHTSPEED (046D:0AF7),
    //      G522 LIGHTSPEED (046D:0B18), PRO X 3 LIGHTSPEED (046D:0B45) on
    //      FFA0:0001 with 64-byte reports. Only feature discovery and the 0x0104
    //      battery function are sent, through the receiver's 0x0003 bridge.
    for info in &collections {
        if info.vid != crate::logitech_centurion_io::VID
            || info.usage_page != crate::logitech_centurion_io::PAGE
            || info.usage != crate::logitech_centurion_io::USAGE
        {
            continue;
        }
        let Some(model) = crate::logitech_centurion_io::model(info.pid) else {
            continue;
        };
        if !crate::logitech_centurion_io::accepts(info, info.pid) {
            continue;
        }
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        let vidpid = info.vidpid();
        match crate::logitech_centurion_io::query(info) {
            Ok(reading) => devices.push(Candidate {
                id,
                vidpid,
                product: model.to_string(),
                name_zh: model.to_string(),
                name_en: model.to_string(),
                instance: info.key.clone(),
                protocol: crate::logitech_centurion_io::ID.to_string(),
                kind: "headset".to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery: Some(reading.battery as i32),
                charge_flag: reading.charging,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                note: reading.note,
            }),
            Err(error) => {
                errors.push(format!("{vidpid} {}: {error}", info.label()));
                if !devices.iter().any(|device| device.vidpid == vidpid) {
                    devices.push(Candidate {
                        id,
                        vidpid,
                        product: model.to_string(),
                        name_zh: model.to_string(),
                        name_en: model.to_string(),
                        instance: info.key.clone(),
                        protocol: crate::logitech_centurion_io::UNREAD_ID.to_string(),
                        kind: "headset".to_string(),
                        model_key: None,
                        conn: "rf".to_string(),
                        battery: None,
                        charge_flag: None,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: None,
                        note: format!("Logitech Centurion headset recognised; battery read failed: {error}"),
                    });
                }
            }
        }
        consumed.insert(info.path.clone());
    }

    scan_lap!("before-hidpp");
    // 3. Logitech HID++ endpoints. Each physical receiver/cable/headset device is
    //    one endpoint: the long collection (0xFF00:0002, 20-byte reports) carries
    //    the 2.0 requests and the short collection of the same interface
    //    (0xFF00:0001, 7-byte reports) carries HID++ 1.0 register reads and the
    //    receiver's short error frames. Pairing them also stops the short
    //    collection from becoming a second, duplicate row. HID++ 2.0-only
    //    families (PRO X3 SUPERSTRIKE FF43:0301/0302, Bluetooth FF43:0202,
    //    known headsets) are recognised by hidpp_io::endpoints.
    let logitech_endpoints = crate::hidpp_io::endpoints(&collections);
    for endpoint in &logitech_endpoints {
        let long = &collections[endpoint.long];
        let short = endpoint.short.map(|index| &collections[index]);
        if !hidpp::matches(long.vid, long.pid, &long.product, long.usage_page) {
            continue;
        }
        let mut driver = crate::hidpp_io::driver_for(long, endpoint.mode, endpoint.has_legacy());
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            long.vid, long.pid, long.usage_page, long.usage
        );
        let conn = crate::hidpp_io::connection(endpoint.mode);
        match crate::hidpp_io::converse(&mut driver, long, short, 700) {
            Ok(reading) => {
                // Behind a receiver Windows only names the dongle ("USB Receiver").
                // HID++ 0x0005 names the paired device itself, so the panel and the
                // taskbar chip show the mouse/keyboard that is actually reporting.
                let product = driver
                    .device_name()
                    .map(str::to_string)
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| {
                        if long.product.is_empty() {
                            "Logitech".to_string()
                        } else {
                            long.product.clone()
                        }
                    });
                let kind = match driver.device_kind() {
                    Some(kind) => kind,
                    None => kind_from_collection(long.usage_page, long.usage, &long.product),
                }
                .to_string();
                devices.push(Candidate {
                    id,
                    vidpid: long.vidpid(),
                    product: product.clone(),
                    name_zh: product.clone(),
                    name_en: product,
                    instance: long.key.clone(),
                    protocol: hidpp::ID.to_string(),
                    kind,
                    model_key: None,
                    conn: conn.to_string(),
                    battery: Some(reading.battery as i32),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                    note: reading.note,
                });
            }
            Err(error) => {
                errors.push(format!("{} {}: {error}", long.vidpid(), long.label()));
                // A Logitech mouse that fails the HID++ battery walk must still
                // be visible as a Logitech device (battery —), not vanish silently.
                let vidpid = long.vidpid();
                if !devices.iter().any(|device| device.vidpid == vidpid) {
                    let product = if long.product.is_empty() {
                        "Logitech 鼠标".to_string()
                    } else {
                        long.product.clone()
                    };
                    devices.push(Candidate {
                        id: id.clone(),
                        vidpid,
                        product: product.clone(),
                        name_zh: product.clone(),
                        name_en: product,
                        instance: long.key.clone(),
                        protocol: "hidpp-unread".to_string(),
                        kind: kind_from_collection(long.usage_page, long.usage, &long.product).to_string(),
                        model_key: None,
                        conn: conn.to_string(),
                        battery: None,
                        charge_flag: None,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: None,
                        note: format!("Logitech HID++ device recognised; battery read failed: {error}"),
                    });
                }
            }
        }
        consumed.insert(long.path.clone());
        if let Some(short) = short {
            consumed.insert(short.path.clone());
        }
    }
    // A vendor-only Logitech HID++ interface whose collections could not be
    // admitted (ambiguous duplicates or too-short reports) still gets a
    // visible row carrying the reason, instead of disappearing from the scan.
    for (index, reason) in crate::hidpp_io::skipped(&collections, &logitech_endpoints) {
        let info = &collections[index];
        let vidpid = info.vidpid();
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        errors.push(format!("{vidpid} {}: {reason}", info.label()));
        if devices.iter().any(|device| device.id == id || device.vidpid == vidpid) {
            continue;
        }
        let product = if info.product.is_empty() {
            "Logitech 鼠标".to_string()
        } else {
            info.product.clone()
        };
        devices.push(Candidate {
            id,
            vidpid,
            product: product.clone(),
            name_zh: product.clone(),
            name_en: product,
            instance: info.key.clone(),
            protocol: "hidpp-unread".to_string(),
            kind: kind_from_collection(info.usage_page, info.usage, &info.product).to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: None,
            note: format!("Logitech HID++ collection present but not admitted: {reason}"),
        });
    }

    scan_lap!("hidpp");
    // 3.5 Standard HID Battery Strength (Generic Device Controls 0x0006/0x0020).
    //    Any collection that declares the field can be read without a vendor
    //    table, so keyboards and mice from brands with no protocol support still
    //    report a real level. Collections already handled above are skipped.
    for info in &collections {
        if info.input_len == 0 || consumed.contains(&info.path) {
            continue;
        }
        if info.vid == asus_omni::VID_ASUS || info.vid == xiberia::VID_XIBERIA {
            continue;
        }
        // Sony INZONE receivers with the exact FF04 report layout belong to
        // the dedicated BATTERY_INFO path below; a generic strength field on
        // that same collection must not claim it first.
        if vov_core::protocols::sony_inzone::model_for_collection(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            hid::interface_number(&info.path),
            info.input_len,
            info.output_len,
        )
        .is_some()
        {
            continue;
        }
        if let Ok(Some(strength)) = crate::strength::read(info) {
            let (name_zh, name_en) = if info.product.is_empty() {
                ("标准 HID 外设".to_string(), "HID peripheral".to_string())
            } else {
                (info.product.clone(), info.product.clone())
            };
            let kind = kind_from_collection(info.usage_page, info.usage, &info.product);
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    info.vid, info.pid, info.usage_page, info.usage
                ),
                vidpid: info.vidpid(),
                product: info.product.clone(),
                name_zh,
                name_en,
                instance: info.key.clone(),
                protocol: "hid-strength".to_string(),
                kind: kind.to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery: Some(strength.battery as i32),
                charge_flag: None,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                note: strength.note,
            });
            consumed.insert(info.path.clone());
        }
    }

    scan_lap!("standard-hid");
    // Xiaomi Gaming Mouse 2 (2717:5110 wired / 2717:5111 2.4G receiver): vendor FFEF Feature 0x05.
    // Xiaomi Mi Mouse 4 Pro (2717:50FC 2.4G receiver): MI_02 FF03:0000, 33-byte unnumbered
    // Input/Output (32-byte payload + Windows Report-ID 0 slot).
    for info in &collections {
        let mouse4pro = vov_core::protocols::xiaomi::mouse4pro_is_candidate(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            hid::interface_number(&info.path),
            info.input_len,
            info.output_len,
            &info.input_report_ids,
            &info.output_report_ids,
        );
        let gaming2 = info.vid == vov_core::protocols::xiaomi::VID
            && vov_core::protocols::xiaomi::is_gaming2(info.pid)
            && info.usage_page == vov_core::protocols::xiaomi::PAGE
            && (info.usage == 0x0001 || info.usage == 0x0000)
            && info.feature_len >= 64;
        if !mouse4pro && !gaming2 { continue; }
        let vidpid = info.vidpid();
        if devices.iter().any(|device| device.vidpid == vidpid && device.connected) { continue; }
        let id = format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage);
        let product = if info.product.is_empty() {
            if mouse4pro { vov_core::protocols::xiaomi::NAME_EN_MOUSE4PRO.to_string() } else { vov_core::protocols::xiaomi::NAME_EN.to_string() }
        } else {
            info.product.clone()
        };
        let (name_zh, name_en) = if mouse4pro {
            (vov_core::protocols::xiaomi::NAME_ZH_MOUSE4PRO.to_string(), vov_core::protocols::xiaomi::NAME_EN_MOUSE4PRO.to_string())
        } else {
            (vov_core::protocols::xiaomi::NAME_ZH.to_string(), vov_core::protocols::xiaomi::NAME_EN.to_string())
        };
        let conn = if mouse4pro || info.pid == vov_core::protocols::xiaomi::PID_GAMING2_RF { "rf" } else { "usb" };
        let reading = if mouse4pro { crate::xiaomi_io::query_mouse4pro(info) } else { crate::xiaomi_io::query_gaming2(info) };
        let recognised = if mouse4pro { "Xiaomi Mi Mouse 4 Pro" } else { "Xiaomi Gaming Mouse 2" };
        match reading {
            Ok(reading) => devices.push(Candidate {
                id, vidpid: vidpid.clone(), product: product.clone(), name_zh, name_en,
                instance: info.key.clone(), protocol: vov_core::protocols::xiaomi::ID.to_string(), kind: "mouse".to_string(),
                model_key: None, conn: conn.to_string(), battery: Some(reading.battery as i32), charge_flag: reading.charging,
                trust: "documented".to_string(), connected: true, sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64), note: reading.note,
            }),
            Err(error) => {
                errors.push(format!("{} {}: {error}", vidpid, info.label()));
                if !devices.iter().any(|device| device.vidpid == vidpid) {
                    devices.push(Candidate {
                        id, vidpid: vidpid.clone(), product: product.clone(), name_zh, name_en,
                        instance: info.key.clone(), protocol: "xiaomi-unread".to_string(), kind: "mouse".to_string(),
                        model_key: None, conn: conn.to_string(), battery: None, charge_flag: None, trust: "documented".to_string(), connected: true,
                        sampled_at_ms: None, note: format!("{recognised} recognised; battery read failed: {error}"),
                    });
                }
            }
        }
        break;
    }

    // 3.54b YJX-CHIP platform mice (aigo 游龙 GM80 / GM80 Plus and siblings).
    //       Read-only 0x30 battery query on FF01:0010; level at reply payload
    //       byte 8, charge flag at byte 9, 0 = asleep/off. Documented evidence
    //       only: `trust = documented`, never an invented level.
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::yjx_mouse::is_candidate(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
                info.output_len,
            )
        {
            continue;
        }
        let vidpid = info.vidpid();
        if devices
            .iter()
            .any(|device| device.vidpid.eq_ignore_ascii_case(&vidpid))
        {
            continue;
        }
        let wireless = vov_core::protocols::yjx_mouse::is_wireless(info.vid);
        let (name_zh, name_en) = vov_core::protocols::yjx_mouse::names_for(&info.product, wireless);
        let conn = if wireless { "rf" } else { "usb" };
        let device_id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        let product = if info.product.trim().is_empty() {
            name_en.clone()
        } else {
            info.product.clone()
        };
        match crate::yjx_io::query(info) {
            Ok(reading) => {
                devices.push(Candidate {
                    id: device_id,
                    vidpid: vidpid.clone(),
                    product,
                    name_zh,
                    name_en,
                    instance: info.key.clone(),
                    protocol: vov_core::protocols::yjx_mouse::ID.to_string(),
                    kind: "mouse".to_string(),
                    model_key: None,
                    conn: conn.to_string(),
                    battery: Some(reading.battery as i32),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                    note: reading.note,
                });
                consumed.insert(info.path.clone());
            }
            Err(error) => {
                errors.push(format!("yjx {}: {error}", info.label()));
                if !devices
                    .iter()
                    .any(|device| device.vidpid.eq_ignore_ascii_case(&vidpid))
                {
                    devices.push(Candidate {
                        id: device_id,
                        vidpid: vidpid.clone(),
                        product,
                        name_zh,
                        name_en,
                        instance: info.key.clone(),
                        protocol: vov_core::protocols::yjx_mouse::ID.to_string(),
                        kind: "mouse".to_string(),
                        model_key: None,
                        conn: conn.to_string(),
                        battery: None,
                        charge_flag: None,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: None,
                        note: format!("YJX mouse recognised; battery query did not answer: {error}"),
                    });
                    consumed.insert(info.path.clone());
                }
            }
        }
    }

    // 3.55 CompX 17-byte protocol (exact VID:PID table in app/data/compx.json).
    //     Read-only query 08 04, answer 08/09 04 + level at byte 6 + charge flag.
    for entry in vov_core::protocols::compx::devices() {
        let (Ok(vid), Ok(pid)) = (
            u16::from_str_radix(&entry.vid, 16),
            u16::from_str_radix(&entry.pid, 16),
        ) else {
            continue;
        };
        let (Ok(usage_page), Ok(usage)) = (
            vov_core::protocols::adapter::parse_u16(&entry.usage_page),
            vov_core::protocols::adapter::parse_u16(&entry.usage),
        ) else {
            continue;
        };
        let vidpid = format!("{vid:04X}:{pid:04X}");
        if devices.iter().any(|device| device.vidpid == vidpid && device.connected) {
            continue;
        }
        for info in &collections {
            if consumed.contains(&info.path)
                || info.vid != vid
                || info.pid != pid
                || info.usage_page != usage_page
                || info.usage != usage
                || info.input_len < 17
                || info.output_len < 17
                || info.output_len == 20
            {
                continue;
            }
            match crate::compx_io::query(info) {
                Ok(reading) => {
                    devices.push(Candidate {
                        id: format!(
                            "hid-{:04x}-{:04x}-{:04x}-{}",
                            info.vid, info.pid, info.usage_page, info.usage
                        ),
                        vidpid: info.vidpid(),
                        product: if info.product.is_empty() {
                            entry.name.clone()
                        } else {
                            info.product.clone()
                        },
                        name_zh: entry.name.clone(),
                        name_en: entry.name.clone(),
                        instance: info.key.clone(),
                        protocol: "compx".to_string(),
                        kind: entry.kind.clone(),
                        model_key: None,
                        conn: entry.conn.clone(),
                        battery: Some(reading.battery as i32),
                        charge_flag: reading.charging,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                        note: reading.note,
                    });
                    consumed.insert(info.path.clone());
                    break;
                }
                Err(error) => errors.push(format!("compx {}: {error}", info.label())),
            }
        }
    }

    // 3.56 EVision keyboards: 320F ATK/VGN/KZZI/IQUNIX rows plus the CHERRY
    //      EVision (046A:00EA/00E3/01DB/01DA/FFFF) and MX 2.0S WL Pro
    //      (046A:01E0/01DE) rows. The single source of truth for rows, product
    //      guards and report-length minimums is core evision_kb.
    for row in vov_core::protocols::evision_kb::ROWS {
        for info in &collections {
            if consumed.contains(&info.path)
                || info.vid != row.vid
                || info.pid != row.pid
                || info.usage_page != row.page
                || info.usage != row.usage
            {
                continue;
            }
            if !row.product_needle.is_empty()
                && !info.product.to_ascii_uppercase().contains(row.product_needle)
            {
                continue;
            }
            let Some(variant) = vov_core::protocols::evision_kb::variant_for(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            ) else {
                continue;
            };
            let (need_in, need_out) = vov_core::protocols::evision_kb::min_reports(variant);
            if info.input_len < need_in || info.output_len < need_out {
                continue;
            }
            match crate::evision_io::query(info) {
                Ok(reading) => {
                    devices.push(Candidate {
                        id: format!(
                            "hid-{:04x}-{:04x}-{:04x}-{}",
                            info.vid, info.pid, info.usage_page, info.usage
                        ),
                        vidpid: info.vidpid(),
                        product: if info.product.is_empty() {
                            row.name.to_string()
                        } else {
                            info.product.clone()
                        },
                        name_zh: row.name.to_string(),
                        name_en: row.name.to_string(),
                        instance: info.key.clone(),
                        protocol: "evision-kb".to_string(),
                        kind: "keyboard".to_string(),
                        model_key: None,
                        conn: row.conn.to_string(),
                        battery: Some(reading.battery as i32),
                        charge_flag: reading.charging,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                        note: reading.note,
                    });
                    consumed.insert(info.path.clone());
                    break;
                }
                Err(error) => errors.push(format!("evision {}: {error}", info.label())),
            }
        }
    }

    // 3.56b Xiaomi MK84 keyboard (official web G-HUB route K001): EVision
    // controller 320F:00AA/00AB, vendor FF1C:0092, Report ID 4, 63/31-byte
    // payload, read-only 00 00 16 battery query. Not hardware-verified.
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::xiaomi_kbd::is_candidate(
                info.vid, info.pid, info.usage_page, info.usage,
                info.input_len, info.output_len,
                &info.input_report_ids, &info.output_report_ids,
            )
        { continue; }
        let vidpid = info.vidpid();
        if devices.iter().any(|device| device.vidpid == vidpid && device.connected) { continue; }
        let id = format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage);
        let product = if info.product.is_empty() { vov_core::protocols::xiaomi_kbd::NAME_EN.to_string() } else { info.product.clone() };
        let name_zh = vov_core::protocols::xiaomi_kbd::NAME_ZH.to_string();
        let name_en = vov_core::protocols::xiaomi_kbd::NAME_EN.to_string();
        match crate::xiaomi_io::query_mk84(info) {
            Ok(reading) => {
                devices.push(Candidate {
                    id, vidpid: vidpid.clone(), product, name_zh, name_en,
                    instance: info.key.clone(), protocol: vov_core::protocols::xiaomi_kbd::ID.to_string(),
                    kind: "keyboard".to_string(), model_key: None, conn: "usb".to_string(),
                    battery: Some(reading.battery as i32), charge_flag: reading.charging,
                    trust: "documented".to_string(), connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64), note: reading.note,
                });
                consumed.insert(info.path.clone());
                break;
            }
            Err(error) => {
                errors.push(format!("{} {}: {error}", vidpid, info.label()));
                if !devices.iter().any(|device| device.vidpid == vidpid) {
                    devices.push(Candidate {
                        id, vidpid: vidpid.clone(), product, name_zh, name_en,
                        instance: info.key.clone(), protocol: "xiaomi-mk84-unread".to_string(),
                        kind: "keyboard".to_string(), model_key: None, conn: "usb".to_string(),
                        battery: None, charge_flag: None, trust: "documented".to_string(), connected: true,
                        sampled_at_ms: None, note: format!("Xiaomi MK84 recognised; battery read failed: {error}"),
                    });
                }
            }
        }
        break;
    }

    // 3.57 Airoha RACE GET_BATTERY (Angry Miao Infinity .100R2, vendor-bundle
    //      derived; not hardware-verified, so trust stays documented).
    const RACE_ROWS: &[(&str, &str, &str, &str, &str, &str, &str, bool)] = &[
        ("0E8D", "0704", "0xFF13", "0x0001", "Angry Miao Infinity .100R2", "mouse", "rf", true),
        ("0E8D", "0881", "0xFF13", "0x0001", "Angry Miao Infinity .100R2 (Wired)", "mouse", "usb", false),
    ];
    for (vid_hex, pid_hex, page_hex, usage_hex, name, kind, conn, behind_receiver) in RACE_ROWS {
        let (Ok(vid), Ok(pid), Ok(page), Ok(usage)) = (
            u16::from_str_radix(vid_hex, 16),
            u16::from_str_radix(pid_hex, 16),
            vov_core::protocols::adapter::parse_u16(page_hex),
            vov_core::protocols::adapter::parse_u16(usage_hex),
        ) else {
            continue;
        };
        for info in &collections {
            if consumed.contains(&info.path)
                || info.vid != vid
                || info.pid != pid
                || info.usage_page != page
                || info.usage != usage
                || info.output_len < 62
                || info.input_len < 13
            {
                continue;
            }
            match crate::race_io::query(info, *behind_receiver) {
                Ok(reading) => {
                    devices.push(Candidate {
                        id: format!(
                            "hid-{:04x}-{:04x}-{:04x}-{}",
                            info.vid, info.pid, info.usage_page, info.usage
                        ),
                        vidpid: info.vidpid(),
                        product: if info.product.is_empty() {
                            name.to_string()
                        } else {
                            info.product.clone()
                        },
                        name_zh: name.to_string(),
                        name_en: name.to_string(),
                        instance: info.key.clone(),
                        protocol: "airoha-race".to_string(),
                        kind: kind.to_string(),
                        model_key: None,
                        conn: conn.to_string(),
                        battery: Some(reading.battery as i32),
                        charge_flag: reading.charging,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                        note: reading.note,
                    });
                    consumed.insert(info.path.clone());
                    break;
                }
                Err(error) => errors.push(format!("race {}: {error}", info.label())),
            }
        }
    }

    // 3.58 55-65 / 55-AA headset family (MCHOSE V9 / S9 Pro / R9 / X9 and
    //      XIBERIA K03S): exact VID:PID rows from the 公开协议资料 protocol facts.
    for row in vov_core::protocols::mchose_audio::ROWS {
        let (Ok(vid), Ok(pid)) = (u16::from_str_radix(row.vid, 16), u16::from_str_radix(row.pid, 16)) else {
            continue;
        };
        for info in &collections {
            if consumed.contains(&info.path)
                || info.vid != vid
                || info.pid != pid
                || info.output_len < 64
                || info.input_len < 9
            {
                continue;
            }
            if let Some(page) = row.page {
                if info.usage_page != page {
                    continue;
                }
            }
            if let Some(usage) = row.usage {
                if info.usage != usage {
                    continue;
                }
            }
            // XIBERIA K02BS (10D6:4801) shares this PID with the K03S family but has
            // no trusted 2.4G battery reply in any public implementation. Keep the
            // row recognisable (name/type/brand) with no invented level; its
            // Bluetooth mode uses the Windows PnP battery path instead.
            if row.pid == "4801" && info.product.to_ascii_uppercase().contains("K02BS") {
                devices.push(Candidate {
                    id: format!(
                        "hid-{:04x}-{:04x}-{:04x}-{}",
                        info.vid, info.pid, info.usage_page, info.usage
                    ),
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        "K02BS".to_string()
                    } else {
                        info.product.clone()
                    },
                    name_zh: "西伯利亚 K02BS".to_string(),
                    name_en: "XIBERIA K02BS".to_string(),
                    instance: info.key.clone(),
                    protocol: "xiberia-k02bs".to_string(),
                    kind: "headset".to_string(),
                    model_key: None,
                    conn: "rf".to_string(),
                    battery: None,
                    charge_flag: None,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: None,
                    note: "XIBERIA K02BS: no trusted 2.4G battery channel (public readers silent; vendor hub does not show it); Bluetooth mode uses Windows Bluetooth battery".to_string(),
                });
                consumed.insert(info.path.clone());
                break;
            }
            match crate::mchose_audio_io::query(row.kind, info) {
                Ok(reading) => {
                    let (name_zh, name_en) =
                        xiberia_audio_names(row.pid, row.name, &info.product);
                    devices.push(Candidate {
                        id: format!(
                            "hid-{:04x}-{:04x}-{:04x}-{}",
                            info.vid, info.pid, info.usage_page, info.usage
                        ),
                        vidpid: info.vidpid(),
                        product: if info.product.is_empty() {
                            row.name.to_string()
                        } else {
                            info.product.clone()
                        },
                        name_zh,
                        name_en,
                        instance: info.key.clone(),
                        protocol: "mchose-audio".to_string(),
                        kind: "headset".to_string(),
                        model_key: None,
                        conn: "rf".to_string(),
                        battery: Some(reading.battery as i32),
                        charge_flag: reading.charging,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                        note: reading.note,
                    });
                    consumed.insert(info.path.clone());
                    break;
                }
                Err(error) => {
                    errors.push(format!("audio {}: {error}", info.label()));
                    // Recognised headset whose status query went unanswered (or
                    // whose firmware uses another frame): keep the row visible
                    // with an honest dash instead of making the device vanish.
                    let vidpid = info.vidpid();
                    if !devices.iter().any(|d| d.vidpid == vidpid && d.protocol == "mchose-audio") {
                        let (name_zh, name_en) =
                            xiberia_audio_names(row.pid, row.name, &info.product);
                        devices.push(Candidate {
                            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
                            vidpid,
                            product: if info.product.is_empty() { name_en.clone() } else { info.product.clone() },
                            name_zh,
                            name_en,
                            instance: info.key.clone(),
                            protocol: "mchose-audio".to_string(),
                            kind: "headset".to_string(),
                            model_key: None,
                            conn: "rf".to_string(),
                            battery: None,
                            charge_flag: None,
                            trust: "documented".to_string(),
                            connected: true,
                            sampled_at_ms: None,
                            note: format!("headset recognised; status query did not answer: {error}"),
                        });
                    }
                },
            }
        }
    }

    // 3.58 GameSir (盖世小鸡) controllers: FF7A status pads, FFA0 status,
    //      FFF0 input report 0x12. Read-only status queries only.
    for info in &collections {
        if consumed.contains(&info.path)
            || info.vid != vov_core::protocols::gamesir::VID
            || !vov_core::protocols::gamesir::known_pid(info.pid)
        {
            continue;
        }
        let vidpid = info.vidpid();
        if devices.iter().any(|d| {
            d.vidpid == vidpid
                && (d.protocol == vov_core::protocols::gamesir::ID
                    || (d.kind == "gamepad" && d.battery.is_some()))
        }) {
            consumed.insert(info.path.clone());
            continue;
        }
        let (zh, en, battery, charge_flag, connected, note) = match crate::gamesir_io::query(info) {
            Ok((reading, zh, en)) => (
                zh.to_string(),
                en.to_string(),
                if reading.on_power { None } else { Some(reading.battery as i32) },
                reading.charging,
                true,
                reading.note,
            ),
            Err(error) => {
                let (a, b) = vov_core::protocols::gamesir::status_pad_models();
                let named = a
                    .iter()
                    .chain(b.iter())
                    .find(|(pid, _, _)| *pid == info.pid)
                    .map(|(_, zh, en)| (*zh, *en));
                let named = named.or_else(|| {
                    vov_core::protocols::gamesir::REPORT12
                        .iter()
                        .find(|(pid, _, _, _)| *pid == info.pid)
                        .map(|(_, zh, en, _)| (*zh, *en))
                });
                let (zh, en) = named.unwrap_or(("盖世小鸡 手柄", "GameSir Controller"));
                (
                    zh.to_string(),
                    en.to_string(),
                    None,
                    None,
                    false,
                    format!("GameSir controller recognised; battery query did not answer: {error}"),
                )
            }
        };
        devices.push(Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid,
            product: en.clone(),
            name_zh: zh,
            name_en: en,
            instance: info.key.clone(),
            protocol: vov_core::protocols::gamesir::ID.to_string(),
            kind: "gamepad".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.59 Flydigi V1 controllers (Vader 3/4 Pro, Apex 3/4, Direwolf 2):
    //      VID 04B4/04B5, PID 2410..2415, vendor usage page >= 0xFF00, not col02.
    for info in &collections {
        if consumed.contains(&info.path)
            || (info.vid != 0x04B4 && info.vid != 0x04B5)
            || !(0x2410..=0x2415).contains(&info.pid)
            || info.usage_page < 0xFF00
            || info.output_len < 12
            || info.output_len > 64
            || info.input_len < 16
            || (info.pid != 0x2412 && info.path.to_ascii_lowercase().contains("&col02"))
        {
            continue;
        }
        let name = if info.product.is_empty() { "飞智手柄".to_string() } else { info.product.clone() };
        let (battery, charge_flag, note) = match crate::flydigi_v1_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("flydigi-v1 {}: {error}", info.label()));
                (None, None, format!("Flydigi V1 controller recognised; battery query did not answer: {error}"))
            }
        };
        let candidate = Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid: info.vidpid(),
            product: name.clone(),
            name_zh: name.clone(),
            name_en: name.clone(),
            instance: info.key.clone(),
            protocol: "flydigi-v1".to_string(),
            kind: "gamepad".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        };
        if let Some(index) = devices.iter().position(|d| d.protocol == "flydigi-v1" && d.vidpid == info.vidpid()) {
            if battery.is_some() { devices[index] = candidate; }
        } else {
            devices.push(candidate);
        }
        consumed.insert(info.path.clone());
    }

    // 3.60 Sinowealth 65-byte feature protocol: exact-PID rows only (Glorious
    //      Model O Wireless, ThundeRobot X7s Pro/Ultra). Wildcard-PID and
    //      usage_page=0xFFFF rows from the protocol table are not matched here.
    for (vid_hex, pid_hex, page_hex, usage_hex, name) in vov_core::protocols::sinowealth::ROWS {
        let (Ok(vid), Ok(pid)) = (u16::from_str_radix(vid_hex, 16), u16::from_str_radix(pid_hex, 16)) else {
            continue;
        };
        let Ok(page) = vov_core::protocols::adapter::parse_u16(page_hex) else { continue; };
        let Ok(usage) = vov_core::protocols::adapter::parse_u16(usage_hex) else { continue; };
        for info in &collections {
            if consumed.contains(&info.path)
                || info.vid != vid
                || info.pid != pid
                || info.feature_len < 64
                || info.feature_len > 128
            {
                continue;
            }
            if page != 0 && info.usage_page != page {
                continue;
            }
            if usage != 0 && info.usage != usage {
                continue;
            }
            match crate::sinowealth_io::query(info) {
                Ok(reading) => {
                    devices.push(Candidate {
                        id: format!(
                            "hid-{:04x}-{:04x}-{:04x}-{}",
                            info.vid, info.pid, info.usage_page, info.usage
                        ),
                        vidpid: info.vidpid(),
                        product: if info.product.is_empty() {
                            name.to_string()
                        } else {
                            info.product.clone()
                        },
                        name_zh: name.to_string(),
                        name_en: name.to_string(),
                        instance: info.key.clone(),
                        protocol: "sinowealth".to_string(),
                        kind: "mouse".to_string(),
                        model_key: None,
                        conn: "rf".to_string(),
                        battery: Some(reading.battery as i32),
                        charge_flag: reading.charging,
                        trust: "documented".to_string(),
                        connected: true,
                        sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                        note: reading.note,
                    });
                    consumed.insert(info.path.clone());
                    break;
                }
                Err(error) => errors.push(format!("sinowealth {}: {error}", info.label())),
            }
        }
    }

    // 3.61 TickType EVO80 / EVO75 2.4G receivers (36B0, FF60:0061, 33B+).
    //      Both models are recognised by the receiver product string. The
    //      EVO80 asks VIA custom value 7 then falls back to a bounded PMO
    //      session; the EVO75 has no publicly confirmed 2.4G battery reply, so
    //      it is listed as a keyboard with no invented level (Bluetooth mode
    //      uses the Windows battery property).
    for info in &collections {
        if consumed.contains(&info.path)
            || info.vid != vov_core::protocols::evo_keyboard::VID
            || info.usage_page != vov_core::protocols::evo_keyboard::PAGE
            || info.usage != vov_core::protocols::evo_keyboard::USAGE
            || info.input_len < vov_core::protocols::evo_keyboard::REPORT_LEN
            || info.output_len < vov_core::protocols::evo_keyboard::REPORT_LEN
        {
            continue;
        }
        let Some(model) = vov_core::protocols::evo_keyboard::model_of(&info.product) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::evo_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("{} {}: {error}", model.to_ascii_lowercase(), info.label()));
                (
                    None,
                    None,
                    format!("{model} recognised; 2.4G VIA/PMO battery query did not answer: {error}"),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: info.product.clone(),
            name_zh: format!("塔塔次方 {model}"),
            name_en: format!("TickType {model}"),
            instance: info.key.clone(),
            protocol: "evo-keyboard".to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.61b PMO RDR keyboards (PMO 80 / Wave75 / P75 / Aurora 80) on the shared
    //       36B0:3002 receiver or wired 36B0:3004/302B/3009/3012. A receiver
    //       is identified through read-only CMD_GET_DEVICEINFO (0x12); battery
    //       is CMD_GET_BATTERY_STATUS (0x30); the session always writes STOP.
    for info in &collections {
        if consumed.contains(&info.path) || info.product.to_ascii_lowercase().contains("evo") {
            continue;
        }
        let Some(rb) = vov_core::protocols::pmo_keyboard::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let wired = vov_core::protocols::pmo_keyboard::wired_names(info.pid);
        let (battery, charge_flag, note, zh, en) = match crate::pmo_keyboard_io::query(info, rb) {
            Ok((reading, model)) => {
                let (zh, en) = wired.map(|(z, e)| (z.to_string(), e.to_string()))
                    .unwrap_or_else(|| (model.clone(), model.clone()));
                (Some(reading.battery as i32), reading.charging, reading.note, zh, en)
            }
            Err(error) => {
                errors.push(format!("pmo-keyboard {}: {error}", info.label()));
                let (zh, en) = wired.map(|(z, e)| (z.to_string(), e.to_string()))
                    .unwrap_or_else(|| ("PMO 2.4G 键盘".to_string(), "PMO 2.4G Keyboard".to_string()));
                (None, None, format!("PMO keyboard recognised; battery query did not answer: {error}"), zh, en)
            }
        };
        devices.push(Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { en.clone() } else { info.product.clone() },
            name_zh: zh,
            name_en: en,
            instance: info.key.clone(),
            protocol: vov_core::protocols::pmo_keyboard::ID.to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: if info.pid == vov_core::protocols::pmo_keyboard::RECEIVER_PID { "rf" } else { "usb" }.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.62 Dareu Jm 17-byte FF02:0002 protocol. Active status (08 03) is
    //      confirmed first, then the battery command (08 04; level byte 6,
    //      charge enum byte 7). Official web-driver evidence covers 260D:1114 /
    //      1117 / 1175 / 1261; A950 AIR PIDs 1185/1193 (TM275D 电擎版 family)
    //      and any 0x260D FF02:0002 A950 product are also tried here.
    for info in &collections {
        if consumed.contains(&info.path)
            || info.vid != vov_core::protocols::dareu_jm::VID
            || info.usage_page != vov_core::protocols::dareu_jm::PAGE
            || info.usage != vov_core::protocols::dareu_jm::USAGE
            || info.input_len < vov_core::protocols::dareu_jm::LEN
            || info.output_len < vov_core::protocols::dareu_jm::LEN
        {
            continue;
        }
        let lower = info.product.to_ascii_lowercase();
        let known = vov_core::protocols::dareu_jm::name_for_pid(info.pid);
        let looks_like_a950 = lower.contains("a950") || lower.contains("电擎") || lower.contains("a950air");
        if known.is_none() && !looks_like_a950 && !lower.contains("dareu") {
            continue;
        }
        let model = known.unwrap_or(if looks_like_a950 { "A950 AIR" } else { "2.4G Mouse" });
        let outcome = crate::dareu_jm_io::query(info);
        if let Err(error) = &outcome {
            if known.is_some() || looks_like_a950 {
                errors.push(format!("dareu-jm {}: {error}", info.label()));
                devices.push(Candidate {
                    id: format!(
                        "hid-{:04x}-{:04x}-{:04x}-{}",
                        info.vid, info.pid, info.usage_page, info.usage
                    ),
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        format!("DAREU {model}")
                    } else {
                        info.product.clone()
                    },
                    name_zh: format!("达尔优 {model}"),
                    name_en: format!("DAREU {model}"),
                    instance: info.key.clone(),
                    protocol: "dareu-jm".to_string(),
                    kind: "mouse".to_string(),
                    model_key: None,
                    conn: if info.pid == 0x1117 { "usb" } else { "rf" }.to_string(),
                    battery: None,
                    charge_flag: None,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: None,
                    note: format!("Dareu Jm device recognised; active/battery query did not answer: {error}"),
                });
                consumed.insert(info.path.clone());
            }
            break;
        }
        let reading = outcome.unwrap();
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                format!("DAREU {model}")
            } else {
                info.product.clone()
            },
            name_zh: format!("达尔优 {model}"),
            name_en: format!("DAREU {model}"),
            instance: info.key.clone(),
            protocol: "dareu-jm".to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: if info.pid == 0x1117 { "usb" } else { "rf" }.to_string(),
            battery: Some(reading.battery as i32),
            charge_flag: reading.charging,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
            note: reading.note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.63 HyperX simple subset (Cloud II / Cloud III / Cloud II Core /
    //      Cloud Alpha 2 headsets, Pulsefire Haste 2 mice): nine exact rows, one
    //      fixed read-only output query per variant. A row that answers neither
    //      protocol nor battery is still listed (battery None) so the model/type
    //      is recognised.
    for row in vov_core::protocols::hyperx::ROWS {
        for info in &collections {
            if consumed.contains(&info.path)
                || info.output_len < 52
                || !vov_core::protocols::hyperx::row_matches(
                    row, info.vid, info.pid, info.usage_page, info.usage,
                )
            {
                continue;
            }
            let (battery, charge_flag, note) = match crate::hyperx_io::query(row, info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    errors.push(format!("hyperx {}: {error}", info.label()));
                    (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
                }
            };
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    info.vid, info.pid, info.usage_page, info.usage
                ),
                vidpid: info.vidpid(),
                product: if info.product.is_empty() {
                    row.name.to_string()
                } else {
                    info.product.clone()
                },
                name_zh: row.name.to_string(),
                name_en: row.name.to_string(),
                instance: info.key.clone(),
                protocol: "hyperx".to_string(),
                kind: row.kind.to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery,
                charge_flag,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
                note,
            });
            consumed.insert(info.path.clone());
            break;
        }
    }

    // 3.64 AULA HFD AA10 / Sonix 20 01 / F99 MAX two-page keyboard protocols (see
    //      vov_core::protocols::aula_hfd for the exact admission rules).
    for info in &collections {
        if consumed.contains(&info.path) || info.input_len != 33 || info.output_len != 33 {
            continue;
        }
        // Valkyrie VK99 / VK75 / VK-87 share the 05AC:024F / 0C45:FEFE Sonix/HFD
        // 33-byte receiver; keep the product label readable on both languages.
        let lower_name = info.product.to_ascii_lowercase();
        let valkyrie = |needle: &str| lower_name.contains(needle);
        let Some(proto) = vov_core::protocols::aula_hfd::classify(
            info.vid, info.pid, info.usage_page, info.usage, &info.product,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::aula_hfd_io::query(proto, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("aula-hfd {}: {error}", info.label()));
                (None, None, format!("AULA keyboard recognised; battery query did not answer: {error}"))
            }
        };
        let (display_zh, display_en) = if matches!(proto, vov_core::protocols::aula_hfd::Proto::F99Max) {
            ("AULA F99 MAX".to_string(), "AULA F99 MAX".to_string())
        } else if valkyrie("vk99") {
            ("瓦尔基里 VK99".to_string(), "Valkyrie VK99".to_string())
        } else if valkyrie("vk75") || valkyrie("vk 75") {
            ("瓦尔基里 VK75".to_string(), "Valkyrie VK75".to_string())
        } else if valkyrie("vk-87") || valkyrie("vk87") {
            ("瓦尔基里 VK-87".to_string(), "Valkyrie VK-87".to_string())
        } else if info.product.is_empty() {
            ("无线键盘".to_string(), "Wireless keyboard".to_string())
        } else {
            (info.product.clone(), info.product.clone())
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: info.product.clone(),
            name_zh: display_zh,
            name_en: display_en,
            instance: info.key.clone(),
            protocol: "aula-hfd".to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: if info.vid == 0x0C45 && info.pid == 0x800A { "usb" } else { "rf" }.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.64b AULA BY 20-byte Report 0x13 (3554:FA09 shared receiver on
    //       FF02/FF04:0002). Only an AULA model identity (F75 / F87 PRO) is
    //       named; the read-only identity + battery frames live in core aula_by.
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::aula_by::admit(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            )
            || info.input_len != vov_core::protocols::aula_by::REPORT_LEN
            || info.output_len != vov_core::protocols::aula_by::REPORT_LEN
        {
            continue;
        }
        match crate::aula_by_io::query(info) {
            Ok((reading, model)) => {
                devices.push(Candidate {
                    id: format!(
                        "hid-{:04x}-{:04x}-{:04x}-{}",
                        info.vid, info.pid, info.usage_page, info.usage
                    ),
                    vidpid: info.vidpid(),
                    product: info.product.clone(),
                    name_zh: model.to_string(),
                    name_en: model.to_string(),
                    instance: info.key.clone(),
                    protocol: "aula-by".to_string(),
                    kind: "keyboard".to_string(),
                    model_key: None,
                    conn: "rf".to_string(),
                    battery: Some(reading.battery as i32),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                    note: reading.note,
                });
                consumed.insert(info.path.clone());
                break;
            }
            Err(error) => errors.push(format!("aula-by {}: {error}", info.label())),
        }
    }

    // 3.65 ShanWan (山湾/山弯) controller recognition only. No public battery
    //      protocol exists for these pads (checked in the 2026-12-15 survey), so
    //      the row is added with battery None and never invents a level.
    // 3.64c KZZI K20 2.4G receiver (258A:017D, FF02:0002, 20-byte Report 0x13).
    //       The official KZZI HUB (EV) driver maps the K20 to this 258A PID; the
    //       Bluetooth mode keeps using the standard Windows Bluetooth reader.
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::kzzi_kb::admit(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                info.input_len,
                info.output_len,
            )
        {
            continue;
        }
        let (battery, charge_flag, note) = match crate::kzzi_kb_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("kzzi-kb {}: {error}", info.label()));
                (
                    None,
                    None,
                    format!("KZZI K20 recognised; battery query did not answer: {error}"),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                "KZZI K20".to_string()
            } else {
                info.product.clone()
            },
            name_zh: "珂芝 K20".to_string(),
            name_en: "KZZI K20".to_string(),
            instance: info.key.clone(),
            protocol: "kzzi-kb".to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.64d Rose First Angel 2.4G dongle (38FF:0001, Consumer Control HID).
    //       Hardware captures prove the dongle exposes no battery channel; the
    //       headset is still recognised with no level (—), and Bluetooth mode
    //       reads the Windows HFP battery property as before.
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::rose::is_24g_dongle(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
            )
        {
            continue;
        }
        let (name_zh, name_en) = vov_core::protocols::rose::display_names();
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                name_en.to_string()
            } else {
                info.product.clone()
            },
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            instance: info.key.clone(),
            protocol: "rose".to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: None,
            note: "ROSE FIRST ANGEL 2.4G dongle recognised; this dongle has no battery channel — Bluetooth mode uses the Windows battery property".to_string(),
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.65 ShanWan (山湾/山弯) controller recognition only. No public battery
    //      protocol exists for these pads (checked in the 2026-12-15 survey), so
    //      the row is added with battery None and never invents a level.
    let mut shanwan_seen: Vec<(u16, u16)> = Vec::new();
    for info in &collections {
        if consumed.contains(&info.path) || shanwan_seen.contains(&(info.vid, info.pid)) {
            continue;
        }
        let Some(name) = vov_core::protocols::shanwan::classify(info.vid, info.pid, &info.product) else {
            continue;
        };
        shanwan_seen.push((info.vid, info.pid));
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { name.to_string() } else { info.product.clone() },
            name_zh: name.to_string(),
            name_en: "ShanWan Controller".to_string(),
            instance: info.key.clone(),
            protocol: "shanwan".to_string(),
            kind: "gamepad".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: None,
            note: "ShanWan controller recognised; no public battery protocol — level unknown (—)".to_string(),
        });
        consumed.insert(info.path.clone());
    }

    // 3.66 ATK / VXE 0xFF05 V2 mice (A9 PLUS 2.0 / 3.0 families). 64-byte V2
    //      frames: 0x07 battery, 0x0F charge, 0x4A identity; target 1 (mouse
    //      behind the dongle) then target 0 as the IO fallback.
    for info in &collections {
        if consumed.contains(&info.path) || info.output_len < 64 || info.input_len < 8 {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_v2::row_for(info.vid, info.pid, info.usage_page, info.usage) else {
            continue;
        };
        let (battery, charge_flag, name, note) = match crate::atk_v2_io::query(row, info) {
            Ok((reading, name)) => (
                Some(reading.battery as i32), reading.charging, name, reading.note,
            ),
            Err(error) => {
                errors.push(format!("atk-v2 {}: {error}", info.label()));
                (None, None, row.name.to_string(), format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { name.clone() } else { info.product.clone() },
            name_zh: name.clone(),
            name_en: name,
            instance: info.key.clone(),
            protocol: "atk-nano".to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.67 SKN Ultra-Link 8K receiver family (0xFFC1:0001): B3 06 query.
    //      Several endpoints can match one family (a receiver and its wired
    //      sibling); keep trying them until one answers and never stop the
    //      loop after the first device (a second SKN/VGN receiver must still
    //      be discovered).
    for info in &collections {
        if consumed.contains(&info.path) || info.output_len < 64 {
            continue;
        }
        let Some(row) = vov_core::protocols::skn::row_for(info.vid, info.pid, info.usage_page, info.usage) else {
            continue;
        };
        let vidpid = info.vidpid();
        let existing = devices.iter().position(|d| d.vidpid == vidpid && d.protocol == "skn-ultralink");
        if existing.is_some_and(|i| devices[i].battery.is_some()) {
            consumed.insert(info.path.clone());
            continue;
        }
        let (battery, charge_flag, note) = if !row.readable {
            (None, None, format!("{} recognised; this 2.4G battery protocol is not verified yet — level unknown (—)", row.name))
        } else {
            match crate::skn_io::query(row, info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    if existing.is_none() {
                        errors.push(format!("skn-ultralink {}: {error}", info.label()));
                    }
                    (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
                }
            }
        };
        let candidate = Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid,
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: "skn-ultralink".to_string(),
            kind: row.kind.to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            // A readable model whose query failed is present but asleep/offline,
            // not a healthy heartbeat that keeps an old level online.
            connected: !row.readable || battery.is_some(),
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        };
        if let Some(index) = existing { devices[index] = candidate; } else { devices.push(candidate); }
        consumed.insert(info.path.clone());
    }

    // 3.68 Razer 90-byte feature-report mice/keyboards (VID 1532).
    //      Battery class 0x07 command 0x80, charging 0x07/0x84; tx ids 0x1F,
    //      0x3F, 0xFF, 0x08, 0x9F for mice, a per-PID single id for keyboards.
    //      Several feature collections can belong to one device, so try them
    //      all and collapse the answer to one row per VID:PID.
    for info in &collections {
        if consumed.contains(&info.path) || crate::razer_io::report_length(info).is_none() {
            continue;
        }
        let vidpid = info.vidpid();
        let existing = devices.iter().position(|d| d.vidpid == vidpid && d.protocol == "razer-90b");
        if existing.is_some_and(|i| devices[i].battery.is_some()) {
            consumed.insert(info.path.clone());
            continue;
        }
        let attempt = crate::razer_io::query(info);
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        let product = info.product.clone();
        let conn = if product.to_ascii_lowercase().contains("dongle")
            || product.to_ascii_lowercase().contains("receiver")
            || product.to_ascii_lowercase().contains("wireless")
            || product.to_ascii_lowercase().contains("hyperspeed")
        { "rf" } else { "usb" }.to_string();
        match attempt {
            Ok((reading, name, kind)) => {
                let (name_zh, name_en) = vov_core::protocols::razer::model_name(info.pid)
                    .map(|(zh, en)| (zh.to_string(), en.to_string()))
                    .unwrap_or_else(|| (name.clone(), name.clone()));
                let candidate = Candidate {
                    id, vidpid, product: if product.is_empty() { name.clone() } else { product },
                    name_zh, name_en, instance: info.key.clone(),
                    protocol: "razer-90b".to_string(), kind: kind.to_string(), conn,
                    model_key: None,
                    battery: Some(reading.battery as i32), charge_flag: reading.charging,
                    trust: "documented".to_string(), connected: true,
                    sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
                    note: reading.note,
                };
                if let Some(index) = existing { devices[index] = candidate; } else { devices.push(candidate); }
                consumed.insert(info.path.clone());
            }
            Err(error) => {
                if existing.is_none() {
                    let name = if product.is_empty() { "Razer 设备".to_string() } else { product };
                    let (name_zh, name_en) = vov_core::protocols::razer::model_name(info.pid)
                        .map(|(zh, en)| (zh.to_string(), en.to_string()))
                        .unwrap_or_else(|| (name.clone(), name.clone()));
                    devices.push(Candidate {
                        id, vidpid, product: info.product.clone(), name_zh, name_en,
                        instance: info.key.clone(), protocol: "razer-90b".to_string(),
                        kind: if info.usage == 0x0006 { "keyboard" } else { "mouse" }.to_string(),
                        model_key: None,
                        conn, battery: None, charge_flag: None, trust: "documented".to_string(),
                        connected: false, sampled_at_ms: None,
                        note: format!("Razer device recognised; battery query did not answer: {error}"),
                    });
                    errors.push(format!("razer-90b {}: {error}", info.label()));
                }
                consumed.insert(info.path.clone());
            }
        }
    }

    // 3.69 MCHOSE G87 V2 2.4G GLW read-only configuration path (3837:3033,
    //      0001:0000, 64-byte payload in a 65-byte report with report ID 0).
    //      The PID is shared, so the exact product name and capacities are
    //      required; a second matching collection in the same interface group
    //      makes the device ambiguous and nothing is sent. Commands 04/05 only.
    for info in &collections {
        if consumed.contains(&info.path) || !mchose_glw_eligible(info, &collections) {
            continue;
        }
        let name = vov_core::protocols::mchose_glw::MODEL;
        let (battery, charge_flag, note) = match crate::mchose_glw_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("mchose-glw {}: {error}", info.label()));
                (
                    None,
                    None,
                    format!("{name} recognised; battery query did not answer: {error}"),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: name.to_string(),
            name_en: name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::mchose_glw::ID.to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.69a MCHOSE GLW extension models (G75 V2, K99 V3 single function-config;
    //       K87S active-profile traversal that publishes ten-percent bands).
    //       Exact product identity, model-specific descriptor/interface gates
    //       and one matching collection per interface group; read-only only.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = mchose_glw_ext_eligible(info, &collections) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::mchose_glw_ext_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("mchose-glw-ext {}: {error}", info.label()));
                (
                    None,
                    None,
                    format!("{} recognised; battery query did not answer: {error}", row.name),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                row.name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: row.id.to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.69b MCHOSE QHW keyboards (G98 V3 / K87 V3 / G87 V3 on 3837:1015,
    //       FF80:0001, numbered Report 0x4D request/reply). Exact product
    //       allowlist and single report ID; one query, padded to 65 or the
    //       descriptor's actual output length.
    for info in &collections {
        if consumed.contains(&info.path) || !mchose_qhw_eligible(info, &collections) {
            continue;
        }
        let name = vov_core::protocols::mchose_qhw::model_for(&info.product).unwrap_or("MCHOSE QHW");
        let (battery, charge_flag, note) = match crate::mchose_qhw_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("mchose-qhw {}: {error}", info.label()));
                (
                    None,
                    None,
                    format!("{name} recognised; battery query did not answer: {error}"),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: name.to_string(),
            name_en: name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::mchose_qhw::ID.to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.69c VGN Dragonfly 3 SE / Pro receivers (391D:1A01 / 1A03, FF01:0010,
    //       unnumbered 65-byte reports, only 55 30, charging unknown).
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(name) = vgn_dragonfly3_eligible(info, &collections) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::vgn_dragonfly3_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("vgn-dragonfly3 {}: {error}", info.label()));
                (
                    None,
                    None,
                    format!("{name} recognised; battery query did not answer: {error}"),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: name.to_string(),
            name_en: name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::vgn_dragonfly3::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.69d MCHOSE A7 V3 receivers (3837:1018/1014, FF01:0001, Report 0x4D).
    //       Product-string allowlist keeps other shared-PID V3 models out. A
    //       recognized device whose descriptor/read fails is still published
    //       with no level so the row stays visible instead of disappearing.
    let mut a7_v3_groups: Vec<(String, Vec<&hid::DeviceInfo>)> = Vec::new();
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::mchose_a7::v3_identifies(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            )
        {
            continue;
        }
        if let Some((_, members)) = a7_v3_groups.iter_mut().find(|(key, _)| key == &info.key) {
            members.push(info);
        } else {
            a7_v3_groups.push((info.key.clone(), vec![info]));
        }
    }
    for (_key, members) in a7_v3_groups {
        let info = members[0];
        let name = info.product.trim().to_string();
        let (battery, charge_flag, note) = if members.len() != 1 {
            errors.push(format!(
                "mchose-a7-v3 {}: {} matching FF01:0001 collections are ambiguous; nothing sent",
                info.label(), members.len()
            ));
            (None, None, format!("{name} recognised; ambiguous matching collections, not queried"))
        } else if !vov_core::protocols::mchose_a7::v3_is_candidate(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            &info.product,
            info.input_len,
            info.output_len,
            &info.input_report_ids,
            &info.output_report_ids,
        ) {
            errors.push(format!(
                "mchose-a7-v3 {}: descriptor gate failed (needs 64-byte I/O and sole Report 0x4D); nothing sent",
                info.label()
            ));
            (
                None,
                None,
                format!("{name} recognised; descriptor gate failed (64/64 and sole Report 0x4D required), not queried"),
            )
        } else {
            match crate::mchose_a7_io::query_v3(info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    errors.push(format!("mchose-a7-v3 {}: {error}", info.label()));
                    (None, None, format!("{name} recognised; battery query did not answer: {error}"))
                }
            }
        };
        devices.push(Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { name.clone() } else { info.product.clone() },
            name_zh: name.clone(),
            name_en: name.clone(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::mchose_a7::ID_V3.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        for member in &members {
            consumed.insert(member.path.clone());
        }
    }

    // 3.69e MCHOSE V2 mouse family (A7 V2 Ultra on 3837:100b, A7 Pro on
    //        5253:1021, M7/L7/A7 shared receivers) via inverted Feature 0x11.
    //        Recognized rows are retained with no level when the feature gate
    //        fails or the mouse is asleep; only the allowlisted collection is
    //        ever selected (never the FF0B CFU sibling or Report 0x12).
    let mut v2_mouse_groups: Vec<(String, Vec<&hid::DeviceInfo>)> = Vec::new();
    for info in &collections {
        if consumed.contains(&info.path)
            || !vov_core::protocols::mchose_a7::v2_identifies(
                info.vid,
                info.pid,
                info.usage_page,
                info.usage,
                &info.product,
            )
        {
            continue;
        }
        if let Some((_, members)) = v2_mouse_groups.iter_mut().find(|(key, _)| key == &info.key) {
            members.push(info);
        } else {
            v2_mouse_groups.push((info.key.clone(), vec![info]));
        }
    }
    for (_key, members) in v2_mouse_groups {
        let info = members[0];
        let name = info.product.trim().to_string();
        let (battery, charge_flag, note) = if members.len() != 1 {
            errors.push(format!(
                "mchose-v2-mouse {}: {} matching FF01:0001 collections are ambiguous; nothing sent",
                info.label(), members.len()
            ));
            (None, None, format!("{name} recognised; ambiguous matching collections, not queried"))
        } else if !vov_core::protocols::mchose_a7::v2_is_candidate(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            &info.product,
            info.feature_len,
            info.input_len,
            info.output_len,
            &info.path,
        ) {
            errors.push(format!(
                "mchose-v2-mouse {}: identity/product matched but feature or A7 Pro topology gate failed; nothing sent",
                info.label()
            ));
            (
                None,
                None,
                format!("{name} recognised; feature/topology gate failed, not queried"),
            )
        } else {
            match crate::mchose_a7_io::query_v2(info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    errors.push(format!("mchose-v2-mouse {}: {error}", info.label()));
                    (None, None, format!("{name} recognised; battery query did not answer: {error}"))
                }
            }
        };
        let conn = vov_core::protocols::mchose_a7::v2_conn(info.vid, info.pid);
        devices.push(Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { name.clone() } else { info.product.clone() },
            name_zh: name.clone(),
            name_en: name.clone(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::mchose_a7::ID_V2.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        for member in &members {
            consumed.insert(member.path.clone());
        }
    }

    // 3.70 VGN kc2 wireless mouse receivers (391D:1A20..1A3C, 1A3E, FFC1:0001).
    //      Numbered 64-byte Reports B3 06 -> B4 06, level at byte 20 low 7 bits;
    //      charging unknown. The documented interface number is part of the
    //      guard (1, except 0x1A3E on interface 2).
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vgn_kc2_eligible(info, &collections) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::vgn_kc2_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("vgn-kc2 {}: {error}", info.label()));
                (
                    None,
                    None,
                    format!("{} recognised; battery query did not answer: {error}", row.name),
                )
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                row.name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::vgn_kc2::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.71 SteelSeries 2.4G receivers/mice/keyboards/headsets (VID 1038):
    //      exact-PID rows across tier A (one 64-byte query), tier B (special
    //      single-step branches with 8/31-byte minimums) and tier C (link-gated
    //      two-step branches). The same output-length gate 公开协议资料 applies is
    //      kept here; a recognised collection whose query fails still becomes a
    //      candidate with no level ("—").
    for row in vov_core::protocols::steelseries::ROWS {
        let mut failure: Option<(&hid::DeviceInfo, Result<Reading, String>)> = None;
        for info in &collections {
            if consumed.contains(&info.path)
                || (info.output_len as usize)
                    < vov_core::protocols::steelseries::min_output_len(row.variant)
                || !vov_core::protocols::steelseries::row_matches(
                    row,
                    info.vid,
                    info.pid,
                    info.usage_page,
                    info.usage,
                    crate::hid::interface_number(&info.path),
                )
            {
                continue;
            }
            let result = crate::steelseries_io::query(row, info);
            if result.is_err() {
                if failure.is_none() {
                    failure = Some((info, result));
                }
                continue;
            }
            let (candidate, _) = steelseries_candidate_from(info, row, result, false);
            devices.push(candidate);
            consumed.insert(info.path.clone());
            failure = None;
            break;
        }
        if let Some((info, result)) = failure {
            let (candidate, error_line) = steelseries_candidate_from(info, row, result, false);
            if let Some(line) = error_line {
                errors.push(line);
            }
            devices.push(candidate);
            consumed.insert(info.path.clone());
        }
    }

    // 3.71b SteelSeries 1038:FFFF wildcard collections: 公开协议资料 VAR_SS_NOVA7 and
    //       VAR_SS_AEROX have the exact same HID key, so the model is proven by
    //       the reply: NOVA7's 00 B0 is asked first when interface 3 matches,
    //       then AEROX's 00 D2. A header-carrying reply (valid or offline) claims
    //       the row; without proof no model is invented. Once a receiver is
    //       claimed its other collections are not probed again, so one device
    //       never produces two rows.
    let mut wildcard_receivers: std::collections::HashSet<String> = std::collections::HashSet::new();
    for info in &collections {
        if consumed.contains(&info.path)
            || wildcard_receivers.contains(&info.key)
            || info.vid != 0x1038
            || info.pid != 0xFFFF
            || info.usage_page != 0xFFC0
        {
            continue;
        }
        let Some(hit) = crate::steelseries_io::query_wildcard(info) else {
            continue;
        };
        wildcard_receivers.insert(info.key.clone());
        for other in &collections {
            if other.key == info.key {
                consumed.insert(other.path.clone());
            }
        }
        let (candidate, error_line) =
            steelseries_candidate_from(info, hit.row, hit.reading, true);
        if let Some(line) = error_line {
            errors.push(line);
        }
        devices.push(candidate);
    }

    // 3.72 Corsair Bragi / Slipstream 65-byte GET (K65 PLUS Wireless,
    //      Dark Core RGB Pro SE, M75 Wireless). Exact VID:PID + FF42:0001 +
    //      product guard only; the 0xFFFF generic wildcard is not claimed.
    //      Only battery property 0x0F is queried; charging stays unknown.
    for row in vov_core::protocols::corsair_bragi::ROWS {
        for info in &collections {
            if consumed.contains(&info.path)
                || info.output_len < vov_core::protocols::corsair_bragi::OUTPUT_LEN
                || !vov_core::protocols::corsair_bragi::row_matches(
                    row, info.vid, info.pid, info.usage_page, info.usage, &info.product,
                )
            {
                continue;
            }
            let (battery, charge_flag, note) = match crate::corsair_bragi_io::query(row, info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    errors.push(format!("corsair-bragi {}: {error}", info.label()));
                    (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
                }
            };
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    info.vid, info.pid, info.usage_page, info.usage
                ),
                vidpid: info.vidpid(),
                product: if info.product.is_empty() {
                    row.name.to_string()
                } else {
                    info.product.clone()
                },
                name_zh: row.name.to_string(),
                name_en: row.name.to_string(),
                instance: info.key.clone(),
                protocol: vov_core::protocols::corsair_bragi::ID.to_string(),
                kind: row.kind.to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery,
                charge_flag,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
                note,
            });
            consumed.insert(info.path.clone());
            break;
        }
    }

    // 3.73 Corsair Headset V2 (Void v2, Virtuoso Max/SE/XT, HS80 Max): exact
    //      VID:PID + FF42:0001 rows. Framed 65B for the three newer headsets,
    //      bare 64B for Virtuoso SE/XT. Only GET 0x0F and (Virtuoso) 0x10 are
    //      sent; no wake/session or LED command is issued.
    for row in vov_core::protocols::corsair_headset::ROWS {
        for info in &collections {
            if consumed.contains(&info.path)
                || info.output_len < vov_core::protocols::corsair_headset::MIN_OUTPUT_LEN
                || !vov_core::protocols::corsair_headset::row_matches(
                    row, info.vid, info.pid, info.usage_page, info.usage, &info.product,
                )
            {
                continue;
            }
            let (battery, charge_flag, note) = match crate::corsair_headset_io::query(row, info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    errors.push(format!("corsair-headset-v2 {}: {error}", info.label()));
                    (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
                }
            };
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    info.vid, info.pid, info.usage_page, info.usage
                ),
                vidpid: info.vidpid(),
                product: if info.product.is_empty() {
                    row.name.to_string()
                } else {
                    info.product.clone()
                },
                name_zh: row.name.to_string(),
                name_en: row.name.to_string(),
                instance: info.key.clone(),
                protocol: vov_core::protocols::corsair_headset::ID.to_string(),
                kind: "headset".to_string(),
                model_key: None,
                conn: row.conn.to_string(),
                battery,
                charge_flag,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
                note,
            });
            consumed.insert(info.path.clone());
            break;
        }
    }


    // 3.74 Rapoo 24AE input families:
    //      Passive VT nRF54L mice (FF00:0002 Input 07), the VT9 passive family
    //      (FF00:0002, 1221 FF00:000E, Input BB) and the V700DIY-98 keyboard
    //      (FF00:0002 / FF00:000E, Input BD 01 or fallback 07) keep their
    //      retained read-only handle. Wired R7 partners ask GET_INPUT_REPORT(7)
    //      first (still zero writes). GEN1_BA rows send exactly one read-only
    //      0xBA battery query on FF00:000E, with the 公开协议资料 A5 / F7 / FF route.
    //      A PID that has both a passive FF00:0002 row and a GEN1_BA FF00:000E
    //      row (1601 / 185A / 1851) is one device: try the passive collection
    //      first, fall back to the active one, and keep the passive row's id.
    //      All 24AE vendor collections of a known PID are consumed together so
    //      adapter rules cannot list the same device twice.
    let mut rapoo_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
        std::collections::BTreeMap::new();
    for info in &collections {
        if info.vid == vov_core::protocols::rapoo::VID
            && vov_core::protocols::rapoo::pid_known(info.pid)
        {
            rapoo_groups.entry(info.key.clone()).or_default().push(info);
        }
    }
    for related in rapoo_groups.values() {
        let pid = related[0].pid;
        if related.iter().any(|info| info.pid != pid) {
            continue;
        }
        for info in related {
            if info.usage_page == vov_core::protocols::rapoo::PAGE {
                consumed.insert(info.path.clone());
            }
        }
        let choices = rapoo_choices(related, pid);
        if choices.is_empty() {
            continue;
        }
        // An earlier generic reader (standard Battery Strength) may already
        // own a live row for this receiver; never add a second one.
        let vidpid = related[0].vidpid();
        if devices.iter().any(|device| {
            device.connected
                && device.vidpid.eq_ignore_ascii_case(&vidpid)
                && device.kind == choices[0].1.kind
        }) {
            continue;
        }
        if choices.iter().any(|(_, row)| row.kind != choices[0].1.kind) {
            errors.push(format!("rapoo 24AE:{pid:04X}: mixed kinds on one PID; not opened"));
            continue;
        }
        let all_same_family = choices.iter().all(|(_, row)| row.family == choices[0].1.family);
        // Every single-family mouse family has exactly one eligible collection;
        // two of them is an ambiguous receiver and must not be guessed. The
        // keyboard lists its two vendor usages (0002 / 000E); a mixed family
        // group is the expected passive 0002 + GEN1_BA 000E pair.
        if all_same_family
            && choices[0].1.family != vov_core::protocols::rapoo::Family::V700Diy
            && choices.len() != 1
        {
            errors.push(format!(
                "rapoo 24AE:{pid:04X}: {} eligible FF00 collections (need exactly one); not opened",
                choices.len()
            ));
            continue;
        }
        let mut seen_usages = std::collections::HashSet::new();
        if choices.iter().any(|(info, _)| !seen_usages.insert(info.usage)) {
            errors.push(format!(
                "rapoo 24AE:{pid:04X}: duplicate FF00 collections for one usage; not opened"
            ));
            continue;
        }
        // Mixed family: try the passive row first and only then the GEN1_BA
        // query. The identity stays the passive row (ordered[0]) whichever
        // collection answered, so the persisted id does not flip between them.
        let mut ordered = choices.clone();
        if !all_same_family {
            ordered.sort_by_key(|(info, row)| {
                (
                    vov_core::protocols::rapoo::is_active(row.family),
                    row.usage,
                    info.usage,
                )
            });
        }
        let mut tried = None;
        let mut reading = None;
        let mut cached_alive = false;
        for (info, row) in &ordered {
            if info.input_len == 0 {
                continue;
            }
            let candidate = if row.family == vov_core::protocols::rapoo::Family::Gen1Ba {
                crate::rapoo_active_io::query_gen1(row, info).ok()
            } else {
                crate::rapoo_io::poll(info, row.family)
            };
            if candidate.is_some() {
                tried = Some((*info, *row));
                reading = candidate;
                break;
            }
            if row.family != vov_core::protocols::rapoo::Family::Gen1Ba
                && crate::rapoo_io::last_within(
                    &info.path,
                    std::time::Duration::from_millis(
                        vov_core::protocols::rapoo::PASSIVE_SILENCE_MS,
                    ),
                )
                .is_some()
            {
                cached_alive = true;
            }
            if tried.is_none() {
                tried = Some((*info, *row));
            }
            // Old behaviour for a single-family mouse: only its one collection
            // is consulted. The keyboard and a mixed family list keep trying.
            if all_same_family && row.family != vov_core::protocols::rapoo::Family::V700Diy {
                break;
            }
        }
        let (info, row) = if !all_same_family {
            ordered[0]
        } else if reading.is_some() {
            tried.unwrap_or(choices[0])
        } else {
            choices[0]
        };
        let any_active = choices
            .iter()
            .any(|(_, row)| row.family == vov_core::protocols::rapoo::Family::Gen1Ba);
        // The passive mice only push while in use; a quiet queue within the
        // documented idle grace is still a live link. Keep the last real battery
        // in the store (battery None -> alive sample), not a new measurement.
        let connected = reading.is_some() || cached_alive;
        let (battery, charge_flag, note) = match reading {
            Some(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            None if cached_alive => (
                None,
                None,
                format!(
                    "{} recognised; passive heartbeats quiet but within the 90 s idle grace (link alive, no new measurement)",
                    row.name
                ),
            ),
            None => (
                None,
                None,
                if any_active {
                    format!("{} recognised; no battery report this poll (passive silent/asleep, query unanswered)", row.name)
                } else {
                    format!("{} recognised; no passive report this poll (receiver silent/asleep)", row.name)
                },
            ),
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                row.name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: "rapoo".to_string(),
            kind: row.kind.to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected,
            sampled_at_ms: connected.then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
    }


    // 3.75 ATK Holtek FF10:0001 Feature 0 GET_CONFIG (0x82) mouse receivers.
    //      Exact 373B PIDs (10D8 wired X1, 10F0/10F1 receivers, 1178 8K Nano),
    //      Feature report 0/9 bytes and Input 0/10+ bytes only. No output write.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_holtek::admit(
            info.vid, info.pid, info.usage_page, info.usage,
            info.input_len, info.output_len, info.feature_len,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::atk_holtek_io::query(row, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("atk-holtek {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_holtek::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.76 ATK NearLink EVISION FFB2:0001 power_info 0x1A (64-byte report
    //      0x05 wireless / 0x04 wired). Exact PIDs, collection and 64/64 sizes.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_nearlink::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::atk_nearlink_io::query(row, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("atk-nearlink {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_nearlink::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.76b ATK X1 Ultimate (X1 大师版): 373B:11D9 8K dongle / 373B:103D,
    //       FF02:0002, 17-byte report 0x08 command 0x04; level byte 6, wired flag
    //       byte 7. Exact collection and 17/17-byte proof only.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_x1_ultimate::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let (name_zh, name_en) = vov_core::protocols::atk_x1_ultimate::display_names(row, &info.product);
        let (battery, charge_flag, note) = match crate::atk_x1_ultimate_io::query(row, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("atk-x1-ultimate {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_x1_ultimate::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.77 ATK HFD FF60:0061 keyboard battery (373B:111F A87 PRO, 373B:114E A98).
    //      Unnumbered report 0, 33-byte on Windows. Charging hides the level:
    //      keep battery None (never 0%) and publish only the charging flag.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_hfd::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::atk_hfd_io::query(row, info) {
            Ok(reading) => (
                if reading.on_power { None } else { Some(reading.battery as i32) },
                reading.charging,
                reading.note,
            ),
            Err(error) => {
                errors.push(format!("atk-hfd {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_hfd::ID.to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.78 ATK HECI/HECHI FFA0:0002 report 0x0B getMouseInfo 0x13 (64 bytes).
    //      Exact 373B PIDs 1196 (A9 PRO MAX 8K) and 1148 (HECHI 1K). A frame
    //      with wireless_connected != 1 is offline, never a 0% reading.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_hechi::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::atk_hechi_io::query(row, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("atk-hechi {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_hechi::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.79 HyperX remaining families with independent protocol modules:
    //      Cloud Alpha Wireless (03F0:098D, FF43:0202, 31-byte gated query with
    //      a mandatory final link re-check) and Cloud Flight 2 (03F0:0AC1,
    //      FF90:FF00, 64-byte passive push with a persistent read-only drain).
    //      Known PIDs always produce a row, even when the guarded collection is
    //      absent or no reading is available: battery stays None so the UI shows
    //      a dash rather than inventing 0%.
    {
        use vov_core::protocols::{hyperx_alpha_wireless as alpha, hyperx_flight2 as f2};
        let mut alpha_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
            std::collections::BTreeMap::new();
        for info in &collections {
            if info.vid == alpha::VID
                && info.pid == alpha::PID
                && info.usage_page >= 0xFF00
                && !consumed.contains(&info.path)
            {
                alpha_groups
                    .entry(hyperx_physical_key(&info.key))
                    .or_default()
                    .push(info);
            }
        }
        for related in alpha_groups.values() {
            let Some(first) = related.first().copied() else { continue };
            let vidpid = first.vidpid();
            if devices.iter().any(|device| {
                device.connected
                    && device.vidpid.eq_ignore_ascii_case(&vidpid)
                    && device.kind == "headset"
                    && hyperx_physical_key(&device.instance) == hyperx_physical_key(&first.key)
            }) {
                for info in related { consumed.insert(info.path.clone()); }
                continue;
            }
            let representative = related
                .iter()
                .copied()
                .find(|info| info.usage_page == alpha::PAGE && info.usage == alpha::USAGE)
                .unwrap_or(first);
            let (battery, charge_flag, note) = match hyperx_alpha_unique(related) {
                Ok(info) => match crate::hyperx_alpha_wireless_io::query(info) {
                    Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                    Err(error) => {
                        errors.push(format!("hyperx-alpha-wireless {}: {error}", info.label()));
                        (
                            None,
                            None,
                            format!("{} recognised; battery query did not publish: {error}", alpha::NAME),
                        )
                    }
                },
                Err(reason) => {
                    errors.push(format!(
                        "hyperx-alpha-wireless {}: {reason}",
                        representative.label()
                    ));
                    (None, None, format!("{} recognised; {reason}", alpha::NAME))
                }
            };
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    representative.vid, representative.pid, representative.usage_page, representative.usage
                ),
                vidpid,
                product: if representative.product.is_empty() {
                    alpha::NAME.to_string()
                } else {
                    representative.product.clone()
                },
                name_zh: alpha::NAME.to_string(),
                name_en: alpha::NAME.to_string(),
                instance: representative.key.clone(),
                protocol: "hyperx-alpha-wireless".to_string(),
                kind: "headset".to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery,
                charge_flag,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
                note,
            });
            for info in related { consumed.insert(info.path.clone()); }
        }

        let mut flight2_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
            std::collections::BTreeMap::new();
        for info in &collections {
            if info.vid == f2::VID
                && info.pid == f2::PID
                && info.usage_page >= 0xFF00
                && !consumed.contains(&info.path)
            {
                flight2_groups
                    .entry(hyperx_physical_key(&info.key))
                    .or_default()
                    .push(info);
            }
        }
        for related in flight2_groups.values() {
            let Some(first) = related.first().copied() else { continue };
            let vidpid = first.vidpid();
            if devices.iter().any(|device| {
                device.connected
                    && device.vidpid.eq_ignore_ascii_case(&vidpid)
                    && device.kind == "headset"
                    && hyperx_physical_key(&device.instance) == hyperx_physical_key(&first.key)
            }) {
                for info in related { consumed.insert(info.path.clone()); }
                continue;
            }
            let representative = related
                .iter()
                .copied()
                .find(|info| {
                    f2::eligible(info.vid, info.pid, info.usage_page, info.usage, info.input_len)
                })
                .unwrap_or(first);
            let outcome = match hyperx_flight2_unique(related) {
                Ok(info) => crate::hyperx_flight2_io::observe(info),
                Err(reason) => Err(reason),
            };
            let (battery, charge_flag, connected, sampled_at_ms, note) = match outcome {
                Ok(Some(observation)) => (
                    Some(observation.reading.battery as i32),
                    observation.reading.charging,
                    true,
                    observation.measured_at_ms,
                    observation.reading.note,
                ),
                Ok(None) => (
                    None,
                    None,
                    false,
                    None,
                    format!(
                        "{} recognised; read-only listener active, waiting for a level frame (heartbeat ignored)",
                        f2::NAME
                    ),
                ),
                Err(error) => {
                    errors.push(format!("hyperx-flight2 {}: {error}", representative.label()));
                    (
                        None,
                        None,
                        false,
                        None,
                        format!("{} recognised; passive listener unavailable: {error}", f2::NAME),
                    )
                }
            };
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    representative.vid, representative.pid, representative.usage_page, representative.usage
                ),
                vidpid,
                product: if representative.product.is_empty() {
                    f2::NAME.to_string()
                } else {
                    representative.product.clone()
                },
                name_zh: f2::NAME.to_string(),
                name_en: f2::NAME.to_string(),
                instance: representative.key.clone(),
                protocol: "hyperx-flight2".to_string(),
                kind: "headset".to_string(),
                model_key: None,
                conn: "rf".to_string(),
                battery,
                charge_flag,
                trust: "documented".to_string(),
                connected,
                sampled_at_ms,
                note,
            });
            for info in related { consumed.insert(info.path.clone()); }
        }

        // 3.79b HyperX Cloud Flight (0951:16C4 / 1723 / 1749, 03F0:0E90): 20-byte
        //      FF53/FF90:0303 status collection, one 21 FF 05 query; percentage is
        //      a voltage estimate, voltage above 0x100B is on power with no level.
        //      Every known PID produces a row; no/multiple admitted collections
        //      leave the row with `—` and send nothing.
        {
            #[allow(clippy::too_many_arguments)]
            fn emit(
                devices: &mut Vec<Candidate>,
                info: &hid::DeviceInfo,
                vidpid: String,
                name: &str,
                protocol: &str,
                kind: &str,
                conn: &str,
                trust: &str,
                battery: Option<i32>,
                charge_flag: Option<bool>,
                connected: bool,
                sampled_at_ms: Option<u64>,
                note: String,
            ) {
                devices.push(Candidate {
                    id: format!(
                        "hid-{:04x}-{:04x}-{:04x}-{}",
                        info.vid, info.pid, info.usage_page, info.usage
                    ),
                    vidpid,
                    product: if info.product.is_empty() {
                        name.to_string()
                    } else {
                        info.product.clone()
                    },
                    name_zh: name.to_string(),
                    name_en: name.to_string(),
                    instance: info.key.clone(),
                    protocol: protocol.to_string(),
                    kind: kind.to_string(),
                    model_key: None,
                    conn: conn.to_string(),
                    battery,
                    charge_flag,
                    trust: trust.to_string(),
                    connected,
                    sampled_at_ms,
                    note,
                });
            }

            use vov_core::protocols::{hyperx_cloud3s as c3s, hyperx_flight as fl, hyperx_haste as h1};

            let mut flight_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
                std::collections::BTreeMap::new();
            for info in &collections {
                if consumed.contains(&info.path) {
                    continue;
                }
                if fl::ROWS.iter().any(|row| {
                    fl::row_matches(row, info.vid, info.pid, info.usage_page, info.usage)
                }) {
                    flight_groups
                        .entry(hyperx_physical_key(&info.key))
                        .or_default()
                        .push(info);
                }
            }
            for related in flight_groups.values() {
                let Some(first) = related.first().copied() else { continue };
                let vidpid = first.vidpid();
                if devices.iter().any(|device| {
                    device.connected
                        && device.vidpid.eq_ignore_ascii_case(&vidpid)
                        && device.kind == "headset"
                        && hyperx_physical_key(&device.instance) == hyperx_physical_key(&first.key)
                }) {
                    for info in related { consumed.insert(info.path.clone()); }
                    continue;
                }
                let representative = related
                    .iter()
                    .copied()
                    .find(|info| {
                        fl::eligible(info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len)
                    })
                    .unwrap_or(first);
                let (battery, charge_flag, sampled, note) = match hyperx_flight_unique(related) {
                    Ok(info) => match crate::hyperx_flight_io::query(info) {
                        Ok(reading) => {
                            let battery = if reading.on_power { None } else { Some(reading.battery as i32) };
                            (battery, reading.charging, Some(vov_core::rules::now_millis().max(0) as u64), reading.note)
                        }
                        Err(error) => {
                            errors.push(format!("hyperx-flight {}: {error}", info.label()));
                            (None, None, None, format!("{} recognised; battery query did not answer: {error}", fl::NAME))
                        }
                    },
                    Err(reason) => {
                        errors.push(format!("hyperx-flight {}: {reason}", representative.label()));
                        (None, None, None, format!("{} recognised; {reason}", fl::NAME))
                    }
                };
                emit(&mut devices, representative, vidpid, fl::NAME, "hyperx-flight", "headset", "rf", "estimated", battery, charge_flag, true, sampled, note);
                for info in related { consumed.insert(info.path.clone()); }
            }

            // Cloud III S: group every collection of the same physical dongle;
            // exactly one 01C0:0001 64/64-byte primary must exist before IO runs.
            let mut c3s_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
                std::collections::BTreeMap::new();
            for info in &collections {
                if consumed.contains(&info.path) {
                    continue;
                }
                if info.vid == c3s::VID && c3s::pid_supported(info.pid) {
                    c3s_groups
                        .entry(hyperx_physical_key(&info.key))
                        .or_default()
                        .push(info);
                }
            }
            for related in c3s_groups.values() {
                let Some(first) = related.first().copied() else { continue };
                let vidpid = first.vidpid();
                if devices.iter().any(|device| {
                    device.connected
                        && device.vidpid.eq_ignore_ascii_case(&vidpid)
                        && device.kind == "headset"
                        && hyperx_physical_key(&device.instance) == hyperx_physical_key(&first.key)
                }) {
                    for info in related { consumed.insert(info.path.clone()); }
                    continue;
                }
                let representative = related
                    .iter()
                    .copied()
                    .find(|info| {
                        c3s::eligible(info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len)
                    })
                    .unwrap_or(first);
                let (battery, charge_flag, sampled, note) = match hyperx_cloud3s_unique(related) {
                    Ok(_) => match crate::hyperx_cloud3s_io::query(related) {
                        Ok(reading) => (
                            Some(reading.battery as i32),
                            reading.charging,
                            Some(vov_core::rules::now_millis().max(0) as u64),
                            reading.note,
                        ),
                        Err(error) => {
                            errors.push(format!("hyperx-cloud3s {}: {error}", representative.label()));
                            (None, None, None, format!("{} recognised; battery query did not answer: {error}", c3s::NAME))
                        }
                    },
                    Err(reason) => {
                        errors.push(format!("hyperx-cloud3s {}: {reason}", representative.label()));
                        (None, None, None, format!("{} recognised; {reason}", c3s::NAME))
                    }
                };
                emit(&mut devices, representative, vidpid, c3s::NAME, "hyperx-cloud3s", "headset", "rf", "documented", battery, charge_flag, true, sampled, note);
                for info in related { consumed.insert(info.path.clone()); }
            }

            // Pulsefire Haste Wireless: 65-byte FF00:0001 unnumbered report 0x00.
            let mut haste_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
                std::collections::BTreeMap::new();
            for info in &collections {
                if consumed.contains(&info.path) {
                    continue;
                }
                if info.vid == h1::VID && h1::pid_supported(info.pid) {
                    haste_groups
                        .entry(hyperx_physical_key(&info.key))
                        .or_default()
                        .push(info);
                }
            }
            for related in haste_groups.values() {
                let Some(first) = related.first().copied() else { continue };
                let vidpid = first.vidpid();
                if devices.iter().any(|device| {
                    device.connected
                        && device.vidpid.eq_ignore_ascii_case(&vidpid)
                        && device.kind == "mouse"
                        && hyperx_physical_key(&device.instance) == hyperx_physical_key(&first.key)
                }) {
                    for info in related { consumed.insert(info.path.clone()); }
                    continue;
                }
                let representative = related
                    .iter()
                    .copied()
                    .find(|info| {
                        h1::eligible(info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len)
                    })
                    .unwrap_or(first);
                let (battery, charge_flag, sampled, note) = match hyperx_haste_unique(related) {
                    Ok(info) => match crate::hyperx_haste_io::query(info) {
                        Ok(reading) => (
                            Some(reading.battery as i32),
                            reading.charging,
                            Some(vov_core::rules::now_millis().max(0) as u64),
                            reading.note,
                        ),
                        Err(error) => {
                            errors.push(format!("hyperx-haste1 {}: {error}", info.label()));
                            (None, None, None, format!("{} recognised; battery query did not answer: {error}", h1::NAME))
                        }
                    },
                    Err(reason) => {
                        errors.push(format!("hyperx-haste1 {}: {reason}", representative.label()));
                        (None, None, None, format!("{} recognised; {reason}", h1::NAME))
                    }
                };
                emit(
                    &mut devices,
                    representative,
                    vidpid,
                    h1::NAME,
                    "hyperx-haste1",
                    "mouse",
                    h1::connection(representative.pid),
                    "documented",
                    battery,
                    charge_flag,
                    true,
                    sampled,
                    note,
                );
                for info in related { consumed.insert(info.path.clone()); }
            }
        }
    }

    // 3.80 Sony INZONE H5 (054C:0EBF), H9 II (054C:0FA8) and Buds (054C:0EC2):
    //      one Sony vendor collection (FF04, 64-byte Report 0x02 both ways),
    //      one HCI BATTERY_INFO GET per receiver. Buds return left/right/case
    //      in one reply and keep three rows with their own ids. More than one
    //      eligible collection on one receiver is ambiguous: keep the row(s)
    //      with `—` and send nothing. A failed or unavailable answer keeps the
    //      row(s) as well.
    let mut sony_groups: std::collections::BTreeMap<String, Vec<(&hid::DeviceInfo, sony::Model)>> =
        std::collections::BTreeMap::new();
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        if let Some(model) = sony::model_for_collection(
            info.vid,
            info.pid,
            info.usage_page,
            info.usage,
            hid::interface_number(&info.path),
            info.input_len,
            info.output_len,
        ) {
            sony_groups
                .entry(sony_receiver_key(&info.key))
                .or_default()
                .push((info, model));
        }
    }
    for group in sony_groups.values() {
        let now = vov_core::rules::now_millis().max(0) as u64;
        if group.len() != 1 {
            for (info, _) in group {
                consumed.insert(info.path.clone());
            }
            let (info, model) = group[0];
            let error = format!(
                "{} eligible FF04 collections on one receiver (ambiguous); not opened",
                group.len()
            );
            errors.push(format!("sony-inzone {}: {error}", info.label()));
            devices.extend(sony_candidates(info, model, Err(error), now));
            continue;
        }
        let (info, model) = group[0];
        let result = crate::sony_inzone_io::query(model, info);
        if let Err(ref error) = result {
            errors.push(format!("sony-inzone {}: {error}", info.label()));
        }
        devices.extend(sony_candidates(info, model, result, now));
        consumed.insert(info.path.clone());
    }


    // 3.81 ASUS ROG standalone 65-byte keyboards (公开协议资料 VAR_ROG_KB_1201):
    //      ROG Claymore II 0B05:196B on FF00:0001, unnumbered 65/65-byte
    //      reports. Read-only output `00 12 01`; reply `00 12 01 ...` with
    //      level [6] and charge [9] == 1. Exact PID + product guard; never
    //      touches the Omni receiver (1ACE) or its wired keyboards (1C24/1A70).
    //      A dongle exposes several HID collections; every qualifying
    //      collection is tried and one row is emitted, then every collection
    //      of that VID:PID is consumed so the generic readers cannot add a
    //      second row for the same keyboard. On a failed/silent query the row
    //      is still emitted with battery None (asleep), never dropped.
    for (row, choices) in asus_rog_groups(&collections) {
        let choices = choices
            .into_iter()
            .filter(|info| !consumed.contains(&info.path))
            .collect::<Vec<_>>();
        if choices.is_empty() {
            continue;
        }
        let mut picked: Option<(&hid::DeviceInfo, Result<vov_core::protocols::Reading, String>)> =
            None;
        for info in &choices {
            let attempt = crate::asus_rog_io::query(row, info);
            let ok = attempt.is_ok();
            if picked.is_none() || ok {
                picked = Some((*info, attempt));
            }
            if ok {
                break;
            }
        }
        let Some((info, answer)) = picked else { continue };
        let (candidate, error_line) = asus_rog_candidate(row, info, answer);
        if let Some(error_line) = error_line {
            errors.push(error_line);
        }
        devices.push(candidate);
        // All HID collections of this physical dongle belong to the one row.
        for other in &collections {
            if other.vid == info.vid && other.pid == info.pid {
                consumed.insert(other.path.clone());
            }
        }
    }

    // 3.82 Sony DualSense / DualSense Edge / DualShock 4 (054C:0CE6 / 0DF2 /
    //      05C4 / 09CC on 0001:0005): passive input reports only, zero requests.
    //      USB reads the 64-byte input report 0x01 (status at raw[53] for
    //      DualSense, raw[30] for DualShock 4). Bluetooth consumes an
    //      already-active 78-byte report 0x31 / 0x11 with CRC32 (seed 0xA1;
    //      status at raw[54] / raw[32]). No Feature access, no report-mode
    //      switch. A recognised controller always gets a row: when the passive
    //      read fails or only minimal Bluetooth notifications exist, battery
    //      stays None (shown as —) rather than dropping the device or faking 0%.
    let mut sony_groups: std::collections::BTreeMap<(String, u16), Vec<&hid::DeviceInfo>> =
        std::collections::BTreeMap::new();
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        if sony_gamepad::matches(info.vid, info.pid, info.usage_page, info.usage) {
            sony_groups
                .entry((info.key.clone(), info.pid))
                .or_default()
                .push(info);
        }
    }
    for members in sony_groups.values() {
        // Several 0001:0005 collections can appear under one physical device
        // (different interfaces or collections). Narrow by the report the
        // protocol actually needs before refusing as ambiguous.
        let mut picked: Vec<&hid::DeviceInfo> = members.clone();
        if picked.len() > 1 {
            if let Some(model) = sony_gamepad::Model::from_pid(picked[0].pid) {
                let narrowed: Vec<&hid::DeviceInfo> = picked
                    .iter()
                    .copied()
                    .filter(|member| {
                        let link = sony_gamepad::link_from_path(&member.path);
                        let (report_id, _) = sony_gamepad::expected_report(model, link);
                        sony_gamepad::can_read(model, link, member.input_len)
                            && (member.input_report_ids.is_empty()
                                || member.input_report_ids.contains(&report_id))
                    })
                    .collect();
                if narrowed.len() == 1 {
                    picked = narrowed;
                }
            }
        }
        let info = picked[0];
        for member in members {
            consumed.insert(member.path.clone());
        }
        // Two 0001:0005 collections under one physical key are ambiguous; do
        // not guess which one carries the battery report, but keep the row.
        let outcome = if picked.len() == 1 {
            crate::sony_gamepad_io::query(info)
        } else {
            Err(format!(
                "E_SONY: {} matching 0001:0005 collections on one interface; not opened",
                picked.len()
            ))
        };
        if let Err(error) = &outcome {
            errors.push(format!("sony-gamepad {}: {error}", info.label()));
        }
        devices.push(sony_candidate(info, outcome));
    }

    // 3.83 8BitDo Ultimate 2 Wireless / Ultimate 2 Bluetooth / Ultimate 3 on
    //      D-Input collections (2DC8:6012 / 6011 / 202F on 0001:0005 or
    //      0001:0004): passive read-only handles only, zero requests; byte 14
    //      bits 0..6 = 1..100%, bit 7 = charging while below 100%. The shared
    //      X-Input dongle 2DC8:310B on FF7A:0001 first sends one read-only
    //      device-type query; only a proven 0x6013 (Ultimate 2) is followed by
    //      the read-only battery query. A recognised D-Input controller always
    //      gets a row (battery None — when silent); an unconfirmed or different
    //      310B model is reported as an error without inventing an identity.
    let mut eightbitdo_dinput_groups: std::collections::BTreeMap<(String, u16), Vec<&hid::DeviceInfo>> =
        std::collections::BTreeMap::new();
    let mut eightbitdo_config_groups: std::collections::BTreeMap<String, Vec<&hid::DeviceInfo>> =
        std::collections::BTreeMap::new();
    for info in &collections {
        if eightbitdo::is_dinput(info.vid, info.pid, info.usage_page, info.usage) {
            eightbitdo_dinput_groups
                .entry((info.key.clone(), info.pid))
                .or_default()
                .push(info);
        } else if eightbitdo::is_config(info.vid, info.pid, info.usage_page, info.usage) {
            eightbitdo_config_groups
                .entry(info.key.clone())
                .or_default()
                .push(info);
        }
    }
    for members in eightbitdo_dinput_groups.values() {
        let info = members[0];
        for member in members {
            consumed.insert(member.path.clone());
        }
        let outcome = if members.len() == 1 {
            crate::eightbitdo_io::query_dinput(info)
        } else {
            Err(format!(
                "E_8BITDO: {} matching D-Input collections on one interface; not opened",
                members.len()
            ))
        };
        if let Err(error) = &outcome {
            errors.push(format!("eightbitdo {}: {error}", info.label()));
        }
        devices.push(eightbitdo_dinput_candidate(info, outcome));
    }
    for members in eightbitdo_config_groups.values() {
        let info = members[0];
        for member in members {
            consumed.insert(member.path.clone());
        }
        let outcome = if members.len() == 1 {
            crate::eightbitdo_io::query_dongle(info)
        } else {
            Err(crate::eightbitdo_io::DongleError::Unconfirmed(format!(
                "{} matching FF7A:0001 collections on one interface; not opened",
                members.len()
            )))
        };
        match outcome {
            Ok(reading) => {
                if let Some(candidate) = eightbitdo_dongle_candidate(info, Ok(reading)) {
                    devices.push(candidate);
                }
            }
            Err(error) => {
                errors.push(format!("eightbitdo {}: {}", info.label(), error.text()));
                if let Some(candidate) = eightbitdo_dongle_candidate(info, Err(error)) {
                    devices.push(candidate);
                }
            }
        }
    }

    // 3.84 HECATE wireless/wired headset family (35BB:A00B/A211 ... A235/A234)
    //      and GX03/GX05 TWS: FF02:0002, 64-byte reports, report id 0xD0 on
    //      dongles and 0xE0 on cables. The G5 MAX receiver also exposes a 0x02
    //      collection with the same usage and sizes, so a row is only opened on
    //      the collection whose report descriptor proves the expected report id
    //      in both directions. Only the read-only status query (35 BB 01 00) is
    //      ever sent; the ED 01 LED wake is deliberately never emitted here.
    //      A recognized row stays in the table with no level when the headset
    //      does not answer (asleep/off/docked) or no collection proves the id.
    for row in vov_core::protocols::hecate_audio::ROWS {
        let matching: Vec<&hid::DeviceInfo> = collections
            .iter()
            .filter(|info| {
                info.vid == vov_core::protocols::hecate_audio::VID
                    && info.pid == row.pid
                    && info.usage_page == vov_core::protocols::hecate_audio::PAGE
                    && info.usage == vov_core::protocols::hecate_audio::USAGE
            })
            .collect();
        if matching.is_empty() {
            continue;
        }
        let chosen = matching.iter().copied().find(|info| {
            info.input_len >= vov_core::protocols::hecate_audio::REPORT_LEN as u16
                && info.output_len >= vov_core::protocols::hecate_audio::REPORT_LEN as u16
                && vov_core::protocols::hecate_audio::report_ids_match(
                    row,
                    &info.input_report_ids,
                    &info.output_report_ids,
                )
        });
        let collection = chosen.unwrap_or(matching[0]);
        let (battery, charge_flag, connected, sampled_at_ms, note) = match chosen {
            Some(info) => match crate::hecate_audio_io::query(row, info) {
                Ok(reading) => (
                    Some(reading.battery as i32),
                    reading.charging,
                    true,
                    Some(vov_core::rules::now_millis().max(0) as u64),
                    reading.note,
                ),
                Err(error) => {
                    errors.push(format!("hecate {}: {error}", info.label()));
                    (
                        None,
                        None,
                        false,
                        None,
                        format!("{} recognised; battery query did not answer: {error}", row.name),
                    )
                }
            },
            None => (
                None,
                None,
                false,
                None,
                format!(
                    "{} recognised; no FF02:0002 collection declares report id 0x{:02X} in both directions (nothing sent)",
                    row.name, row.report_id
                ),
            ),
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                collection.vid, collection.pid, collection.usage_page, collection.usage
            ),
            vidpid: collection.vidpid(),
            product: if collection.product.is_empty() {
                row.name.to_string()
            } else {
                collection.product.clone()
            },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: collection.key.clone(),
            protocol: vov_core::protocols::hecate_audio::ID.to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected,
            sampled_at_ms,
            note,
        });
        for info in matching {
            consumed.insert(info.path.clone());
        }
    }

    // 3.85 ATK / VXE MouseInfo getMouseInfo 0x13 (VAR_ATK_MOUSEINFO).
    //      Exact 373B:FFFF on FFA0:0002 / FF88:0088 (wireless rows) and
    //      373B:1147 on FFA0:0002 (A9 Pro Max wired); exact 64/64 reports
    //      and report ids proven in both directions by the HID descriptor.
    //      A failed query still keeps a recognised row with battery None (—).
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_mouseinfo::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::atk_mouseinfo_io::query(row, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("atk-mouseinfo {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_mouseinfo::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.86 ATK N9 V2 PRO / Ultimate / ULTRA headsets (Bolutek FF90:0001).
    //      Exact six PIDs, report 0x55, Output 64 and Input 22..=64 bytes with
    //      descriptor proof (including the C-Media constant-only 64B Output).
    //      State 04 full -> 100% not charging; state 1A / 55 0A = offline and
    //      never a percentage. Failed/no-answer rows are kept with battery None.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = vov_core::protocols::atk_n9::admit(
            info.vid, info.pid, info.usage_page, info.usage, info.input_len, info.output_len,
        ) else {
            continue;
        };
        let (battery, charge_flag, note) = match crate::atk_n9_io::query(row, info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("atk-n9 {}: {error}", info.label()));
                (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() { row.name.to_string() } else { info.product.clone() },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::atk_n9::ID.to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: row.conn.to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: (battery.is_some() || charge_flag.is_some()).then(|| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
    }

    // 3.87 Razer wireless headset family: PA and BSV2 2020 (VID 1532).
    //      PA rows use 64-byte output/input reports on FF00:0000 (or FF14),
    //      report id 0x02 (Barracuda Pro also has a rid-1 hardware capture),
    //      the reversible remote handshake and read-only battery 0x21 /
    //      charger 0x2A queries. BSV2 2020 uses the 64-byte 0xFF feature
    //      report on FF00:0001. Exact PID/page/usage and descriptor guards;
    //      a recognised row stays with no level when the headset does not
    //      answer or no collection matches. BlackShark V3 057A is
    //      intentionally absent: 公开协议资料 diagnostics show it runs a
    //      different 60 00 protocol on FF14:0001, never this PA transport.
    for row in vov_core::protocols::razer_audio::ROWS {
        let matching: Vec<&hid::DeviceInfo> = collections
            .iter()
            .filter(|info| {
                info.vid == vov_core::protocols::razer_audio::VID
                    && info.pid == row.pid
                    && info.usage_page == row.page
                    && info.usage == row.usage
            })
            .collect();
        if matching.is_empty() {
            continue;
        }
        let mut reading = None;
        let mut last_error: Option<String> = None;
        for info in &matching {
            if let Err(error) = crate::razer_audio_io::admit(row, info) {
                last_error = Some(error);
                continue;
            }
            match crate::razer_audio_io::query(row, info) {
                Ok(found) => {
                    reading = Some(found);
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }
        let (battery, charge_flag, connected, sampled_at_ms, note) = match reading {
            Some(reading) => {
                let battery = if reading.on_power {
                    None
                } else {
                    Some(reading.battery as i32)
                };
                (
                    battery,
                    reading.charging,
                    true,
                    (battery.is_some() || reading.charging.is_some())
                        .then(|| vov_core::rules::now_millis().max(0) as u64),
                    reading.note,
                )
            }
            None => {
                let error = last_error.unwrap_or_else(|| {
                    "no collection declares the documented report id and size".to_string()
                });
                errors.push(format!(
                    "{} {}: {error}",
                    vov_core::protocols::razer_audio::protocol_id(row),
                    matching[0].label()
                ));
                (
                    None,
                    None,
                    false,
                    None,
                    format!(
                        "{} recognised; battery query did not answer: {error}",
                        row.name
                    ),
                )
            }
        };
        let collection = matching[0];
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                collection.vid, collection.pid, collection.usage_page, collection.usage
            ),
            vidpid: collection.vidpid(),
            product: if collection.product.is_empty() {
                row.name.to_string()
            } else {
                collection.product.clone()
            },
            name_zh: row.name.to_string(),
            name_en: row.name.to_string(),
            instance: collection.key.clone(),
            protocol: vov_core::protocols::razer_audio::protocol_id(row).to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected,
            sampled_at_ms,
            note,
        });
        for info in matching {
            consumed.insert(info.path.clone());
        }
    }

    // 3.88 Corsair Void family (Void / Void Pro / Void Elite / HS70): exact
    //      receiver PIDs from 公开协议资料 / 公开协议资料 / 公开协议资料 plus the
    //      FFC5:0001 collection and product guard. 公开协议资料' 0xFFFF wildcard row
    //      is deliberately not probed. Only the read-only padded `C9 64` status
    //      ask (and 公开协议资料' `00 C9 64` fallback) is sent. A recognized row
    //      stays in the table with battery None when no usable level answers.
    for row in vov_core::protocols::corsair_void_elite::ROWS {
        for info in &collections {
            if consumed.contains(&info.path)
                || info.output_len < vov_core::protocols::corsair_void_elite::MIN_OUTPUT_LEN
                || info.input_len < vov_core::protocols::corsair_void_elite::MIN_INPUT_LEN
                || !vov_core::protocols::corsair_void_elite::row_matches(
                    row, info.vid, info.pid, info.usage_page, info.usage, &info.product,
                )
            {
                continue;
            }
            let (battery, charge_flag, note) = match crate::corsair_void_elite_io::query(row, info) {
                Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
                Err(error) => {
                    errors.push(format!("corsair-void-elite {}: {error}", info.label()));
                    (None, None, format!("{} recognised; battery query did not answer: {error}", row.name))
                }
            };
            devices.push(Candidate {
                id: format!(
                    "hid-{:04x}-{:04x}-{:04x}-{}",
                    info.vid, info.pid, info.usage_page, info.usage
                ),
                vidpid: info.vidpid(),
                product: if info.product.is_empty() {
                    row.name.to_string()
                } else {
                    info.product.clone()
                },
                name_zh: row.name.to_string(),
                name_en: row.name.to_string(),
                instance: info.key.clone(),
                protocol: vov_core::protocols::corsair_void_elite::ID.to_string(),
                kind: row.kind.to_string(),
                model_key: None,
                conn: row.conn.to_string(),
                battery,
                charge_flag,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
                note,
            });
            consumed.insert(info.path.clone());
            break;
        }
    }

    // 3.89 Corsair Legacy NXP wireless mouse: 公开协议资料 VAR_CORSAIR_LEGACY_NXP
    //      row is actual PID 0xFFFF on FFC0:0000 (64-byte output, report id
    //      0x0E). It is admitted only with a non-empty Corsair mouse product
    //      keyword guard, never as an undiscriminating VID wildcard. One
    //      read-only 64-byte `0E 50 ...` ask, bounded three attempts; coarse
    //      status enum only (5/10/30/60/90/100). Failed rows keep battery None.
    for info in &collections {
        if consumed.contains(&info.path)
            || info.output_len < vov_core::protocols::corsair_legacy_nxp::OUTPUT_LEN
            || info.input_len < vov_core::protocols::corsair_legacy_nxp::MIN_INPUT_LEN
            || !vov_core::protocols::corsair_legacy_nxp::row_matches(
                info.vid, info.pid, info.usage_page, info.usage, &info.product,
            )
        {
            continue;
        }
        let row_name = "Corsair Legacy NXP Wireless";
        let (battery, charge_flag, note) = match crate::corsair_legacy_nxp_io::query(info) {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note),
            Err(error) => {
                errors.push(format!("corsair-legacy-nxp {}: {error}", info.label()));
                (None, None, format!("{row_name} recognised; battery query did not answer: {error}"))
            }
        };
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid: info.vidpid(),
            product: if info.product.is_empty() {
                row_name.to_string()
            } else {
                info.product.clone()
            },
            name_zh: row_name.to_string(),
            name_en: row_name.to_string(),
            instance: info.key.clone(),
            protocol: vov_core::protocols::corsair_legacy_nxp::ID.to_string(),
            kind: "mouse".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "estimated".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
        consumed.insert(info.path.clone());
        break;
    }

    // 3.90 ASUS ROG headsets. GearLink: Delta II (1AFA / 1D41), Pelta
    //      dongle (1B84) + USB-C wired (1B82), Cetra SpeedNova (1AD3) on
    //      FF00:0001 interface 3 with exactly 64/64-byte reports; read-only
    //      `CC 12 07` battery and optional `CC 12 08` charging. Strix Go 2.4
    //      (18D6 dongle / 18D7 USB) uses the single feature-report 0xFF
    //      status request and is a 25 % voltage estimate (trust=estimated).
    //      A silent/asleep headset still yields its recognised row with
    //      battery None (shown as —), never 0 %. Pelta's two endpoint rows
    //      share the same display name so merge_transports folds them into
    //      one logical device when both are present.
    for (row, choices) in asus_rog_audio_groups(&collections) {
        let choices = choices
            .into_iter()
            .filter(|info| !consumed.contains(&info.path))
            .collect::<Vec<_>>();
        if choices.is_empty() {
            continue;
        }
        let mut picked: Option<(&hid::DeviceInfo, Result<vov_core::protocols::Reading, String>)> =
            None;
        for info in &choices {
            let attempt = crate::asus_rog_audio_io::query(row, info);
            let ok = attempt.is_ok();
            if picked.is_none() || ok {
                picked = Some((*info, attempt));
            }
            if ok {
                break;
            }
        }
        let Some((info, answer)) = picked else { continue };
        let (candidate, error_line) = asus_rog_audio_candidate(row, info, answer);
        if let Some(error_line) = error_line {
            errors.push(error_line);
        }
        devices.push(candidate);
        for other in &collections {
            if other.vid == info.vid && other.pid == info.pid {
                consumed.insert(other.path.clone());
            }
        }
    }

    // 3.91 ASUS ROG direct / SpeedNova mice. Wired Harpe Ace Mini (1B63) and
    //      Keris II Ace (1B16): MI_00 FF01:0001 65/65-byte, unnumbered report
    //      0, `00 12 07` + zeros. Harpe II Ace over the SpeedNova 8K receiver
    //      (1AD0, MI_02) and Gladius IV Ace (1DBF, MI_03): FF01:0001
    //      64/64-byte, report 3, `03 12 07` + zeros. Never overlaps asus_omni
    //      (1ACE / 1C24 / 1A70) or the 65/65 asus_rog keyboard rows.
    for (row, choices) in asus_rog_mouse_groups(&collections) {
        let choices = choices
            .into_iter()
            .filter(|info| !consumed.contains(&info.path))
            .collect::<Vec<_>>();
        if choices.is_empty() {
            continue;
        }
        let mut picked: Option<(&hid::DeviceInfo, Result<vov_core::protocols::Reading, String>)> =
            None;
        for info in &choices {
            let attempt = crate::asus_rog_mouse_io::query(row, info);
            let ok = attempt.is_ok();
            if picked.is_none() || ok {
                picked = Some((*info, attempt));
            }
            if ok {
                break;
            }
        }
        let Some((info, answer)) = picked else { continue };
        let (candidate, error_line) = asus_rog_mouse_candidate(row, info, answer);
        if let Some(error_line) = error_line {
            errors.push(error_line);
        }
        devices.push(candidate);
        for other in &collections {
            if other.vid == info.vid && other.pid == info.pid {
                consumed.insert(other.path.clone());
            }
        }
    }

    // JIELI TLV wireless audio receiver: a 65-byte query, up to four reads.
    for info in &collections {
        if consumed.contains(&info.path)
            || info.vid != vov_core::protocols::jieli::VID
            || info.usage_page != vov_core::protocols::jieli::USAGE_PAGE
            || info.usage != vov_core::protocols::jieli::USAGE
            || info.output_len < 64
            || info.input_len < 14
        {
            continue;
        }
        match crate::jieli_io::query(info) {
            Ok(reading) => {
                let now = vov_core::rules::now_millis().max(0) as u64;
                devices.push(Candidate {
                    id: format!("hid-{:04x}-{:04x}-{:04x}-1", info.vid, info.pid, info.usage_page),
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        "Wireless Audio Headset".to_string()
                    } else {
                        info.product.clone()
                    },
                    name_zh: "无线音频耳机".to_string(),
                    name_en: "Wireless Audio Headset".to_string(),
                    instance: info.key.clone(),
                    protocol: vov_core::protocols::jieli::ID.to_string(),
                    kind: "headset".to_string(),
                    model_key: None,
                    conn: "rf".to_string(),
                    battery: Some(i32::from(reading.battery)),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(now),
                    note: reading.note,
                });
                for other in &collections {
                    if other.vid == info.vid && other.pid == info.pid {
                        consumed.insert(other.path.clone());
                    }
                }
            }
            Err(error) => errors.push(format!("{} jieli: {error}", info.label())),
        }
    }

    // AJAZZ / EWEADN battery family (four read-only reply layouts).
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let Some(row) = crate::ajazz_io::row_for(info) else {
            continue;
        };
        match crate::ajazz_io::query(info) {
            Ok(reading) => {
                let now = vov_core::rules::now_millis().max(0) as u64;
                let variant = match row.variant {
                    vov_core::protocols::ajazz::Variant::Ajazz0x10 => "0x10",
                    vov_core::protocols::ajazz::Variant::Ajazz0x05 => "0x05",
                    vov_core::protocols::ajazz::Variant::Mkbms => "mkbms",
                    vov_core::protocols::ajazz::Variant::Eweadn0x30 => "eweadn",
                };
                devices.push(Candidate {
                    id: format!("hid-{:04x}-{:04x}-{:04x}-ajazz-{}", info.vid, info.pid, info.usage_page, variant),
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() {
                        row.name.to_string()
                    } else {
                        info.product.clone()
                    },
                    name_zh: row.name.to_string(),
                    name_en: row.name.to_string(),
                    instance: info.key.clone(),
                    protocol: vov_core::protocols::ajazz::ID.to_string(),
                    kind: row.kind.to_string(),
                    model_key: None,
                    conn: row.conn.to_string(),
                    battery: Some(i32::from(reading.battery)),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(now),
                    note: reading.note,
                });
                for other in &collections {
                    if other.key == info.key {
                        consumed.insert(other.path.clone());
                    }
                }
            }
            Err(error) => errors.push(format!("{} ajazz: {error}", info.label())),
        }
    }

    // Jabra GNP / JBL / Lenovo read-only families.
    for info in &collections {
        if consumed.contains(&info.path) {
            continue;
        }
        let mut resolved: Option<Result<Reading, String>> = None;
        let mut row_name = String::new();
        let mut row_kind = "headset".to_string();
        let mut protocol_id = "";
        if let Some(row) = vov_core::protocols::jabra::row_for(info.vid, info.pid, info.usage_page, info.usage) {
            row_name = row.name.to_string();
            row_kind = row.kind.to_string();
            protocol_id = vov_core::protocols::jabra::ID;
            resolved = Some(crate::brand_io::jabra_query(info, row));
        } else if let Some(row) = vov_core::protocols::jbl::row_for(info.vid, info.pid, info.usage_page, info.usage) {
            row_name = row.name.to_string();
            row_kind = row.kind.to_string();
            protocol_id = vov_core::protocols::jbl::ID;
            resolved = Some(crate::brand_io::jbl_query(info, row));
        } else if let Some(row) = vov_core::protocols::lenovo::row_for(info.vid, info.pid, info.usage_page, info.usage) {
            row_name = row.name.to_string();
            row_kind = row.kind.to_string();
            protocol_id = vov_core::protocols::lenovo::ID;
            resolved = Some(crate::brand_io::lenovo_query(info, row));
        }
        let Some(answer) = resolved else {
            continue;
        };
        for other in &collections {
            if other.key == info.key {
                consumed.insert(other.path.clone());
            }
        }
        match answer {
            Ok(reading) => {
                let now = vov_core::rules::now_millis().max(0) as u64;
                let conn = if row_name.to_ascii_lowercase().contains("wired") { "usb" } else { "rf" };
                devices.push(Candidate {
                    id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, protocol_id),
                    vidpid: info.vidpid(),
                    product: if info.product.is_empty() { row_name.clone() } else { info.product.clone() },
                    name_zh: row_name.clone(),
                    name_en: row_name,
                    instance: info.key.clone(),
                    protocol: protocol_id.to_string(),
                    kind: row_kind,
                    model_key: None,
                    conn: conn.to_string(),
                    battery: Some(i32::from(reading.battery)),
                    charge_flag: reading.charging,
                    trust: "documented".to_string(),
                    connected: true,
                    sampled_at_ms: Some(now),
                    note: reading.note,
                });
            }
            Err(error) => errors.push(format!("{} {}: {error}", info.label(), protocol_id)),
        }
    }

    // 3.6 Adapter rules: built-in plus user-imported (see the AI adaptation
    //     assistant). A rule sends one fixed query to a matching collection.
    //     User rules already ran in step 0 (so built-in readers cannot consume
    //     their collection first); run only the built-in/community rest here.
    let remaining_rules: Vec<vov_core::protocols::adapter::AdapterRule> = crate::adapter::load_rules()
        .into_iter()
        .filter(|rule| !user_rules.iter().any(|user| user.id == rule.id))
        .collect();
    run_adapter_rules(&remaining_rules, &collections, &mut devices, &mut consumed, &mut errors);

    // 4. Bluetooth battery Windows already knows about. Only peripherals: a
    //    paired phone also publishes a battery level, and a peripheral battery
    //    tool listing somebody's phone would be wrong. A device qualifies when
    //    Windows saw a HID or audio profile on it, when it is currently one of
    //    the HID collections below, or when its name is a peripheral name.
    let hid_vidpids: Vec<String> = collections.iter().map(|info| info.vidpid()).collect();
    let bt_nodes = crate::bt::read_all();
    let has_apple_bt = bt_nodes.iter().any(|node| {
        let lower = node.name.to_ascii_lowercase();
        lower.contains("airpods")
            || lower.contains("beats")
            || lower.contains("powerbeats")
            || node
                .vidpid
                .as_deref()
                .map(|value| value.to_ascii_uppercase().starts_with("004C:"))
                .unwrap_or(false)
    });
    crate::apple_ble::set_active(has_apple_bt);
    for node in &bt_nodes {
        let by_profile = peripheral_profile(&node.services);
        let by_hid = node
            .vidpid
            .as_ref()
            .map(|vidpid| hid_vidpids.iter().any(|known| known == vidpid))
            .unwrap_or(false);
        let named = kind_from_name(&node.name);
        if !by_profile && !by_hid && named == "unknown" {
            continue;
        }
        let recognized = node
            .vidpid
            .as_deref()
            .and_then(|vidpid| bt_localized(vidpid, &node.name))
            // Some BLE nodes carry no VID:PID in Windows; a distinctive product
            // name (EVO80/EVO75/K02BS) must still give the model and the kind.
            .or_else(|| bt_localized("", &node.name));
        let kind = match recognized {
            Some((_, _, kind)) => kind,
            None => {
                if named != "unknown" {
                    named
                } else if node.services.contains(&0x1812) {
                    // A HID peripheral whose name we do not recognise: ask the
                    // live HID collection of the same vendor/product what it is.
                    node.vidpid
                        .as_ref()
                        .and_then(|vidpid| {
                            collections.iter().find(|info| &info.vidpid() == vidpid)
                        })
                        .map(|info| match info.usage {
                            0x02 => "mouse",
                            0x06 => "keyboard",
                            0x05 => "gamepad",
                            _ => "unknown",
                        })
                        .unwrap_or("unknown")
                } else if !node.services.is_empty()
                    && !node.services.contains(&0x1812)
                    && peripheral_profile(&node.services)
                {
                    "headset"
                } else {
                    "unknown"
                }
            }
        };
        // IsConnected is published on the container, so a paired peripheral can
        // read false while it is actually in use. A live HID collection of the
        // same vendor/product and the same kind is the stronger signal; without
        // it a controller that was being played stayed "asleep" for good.
        // 蓝牙 HID 节点的 `usage` 是 0x0001（Generic Desktop），不是 USB 那套
        // 0x02 鼠标 / 0x06 键盘——类型写在 report descriptor 里。以前这里按 usage
        // 精确匹配，蓝牙键盘的 collection 永远算不出类型，`live_hid_kind` 恒为
        // false；一旦 Windows 的 IsConnected 也报 false，整个充电判定就被当成
        // 「设备不在」跳过了（2026-12-14 实测：电量 70%、rise_at 刚更新、power
        // 却是 unknown）。同 vidpid 的 HID collection 本身就是「它在」的证据，
        // 不要再拿 usage 去细分类型。
        let live_hid_kind = node
            .vidpid
            .as_ref()
            .map(|vidpid| {
                collections.iter().any(|info| {
                    if &info.vidpid() != vidpid {
                        return false;
                    }
                    match info.usage {
                        0x02 => kind == "mouse",
                        0x06 => kind == "keyboard",
                        0x05 => kind == "gamepad",
                        // BLE：usage 不区分类型，vidpid 已经证明是同一台设备。
                        _ => true,
                    }
                })
            })
            .unwrap_or(false);
        // 这条蓝牙行是否算「在线」：Windows 的连接位，或同 vidpid 的 HID 集合。
        let will_connect = node.connected.unwrap_or(false) || live_hid_kind;
        let reading = node
            .level
            .and_then(|level| {
                hid_battery::from_windows_property(level, node.connected.unwrap_or(false)).ok()
            })
            .map(|reading| reading.battery as i32);
        // 厂商 FFF2 帧同时带充电位与设备自己的电量（byte5/byte10）。实测它报 77，
        // 同时间 Windows 蓝牙属性报 78、官方应用显示 77——官方读的就是这份厂商帧。
        // 拿到合法电量时以它为准，取不到才退回 Windows 属性。
        // Some BLE HID peripherals (Xbox-layout third-party pads in particular)
        // never get a Windows battery property even though they expose the
        // standard SIG Battery Service. Read 0x180F/0x2A19 directly as a
        // fallback when the PnP property is absent; never override a real PnP
        // value, and never claim a charge bit from this characteristic.
        // A split keyboard may already expose a Windows PnP aggregate level
        // while still serving two labeled Battery Level characteristics. Read
        // the GATT parts for connected keyboards even when PnP is present so
        // the second half is not hidden by the aggregate row.
        let standard_parts = if will_connect && (reading.is_none() || kind == "keyboard") {
            u64::from_str_radix(node.address.trim(), 16)
                .ok()
                .map(crate::bt_gatt::standard_battery_parts)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let standard_ble = standard_parts.first().map(|part| part.level);
        let reading = reading.or_else(|| standard_ble.map(i32::from));
        let gatt = if will_connect {
            u64::from_str_radix(node.address.trim(), 16)
                .ok()
                .map(crate::bt_gatt::sample_force)
        } else {
            None
        };
        let gatt_verdict = gatt.and_then(|sample| {
            (sample.status == vov_core::sampling::SampleStatus::Verdict).then_some(sample)
        });
        // 华硕蓝牙键盘按「厂商帧电量」为准；GATT 没有结论时绝不回退到 Windows 的缓存值。
        // 实测键盘未激活时 Windows PnP 仍回上次的 79，而 GATT 只剩全零心跳帧——官方应用
        // 此时什么都不显示；回退缓存会让旧电量在休眠时复活。
        let gatt_keyboard = (kind == "keyboard" || kind == "mouse")
            && node
                .vidpid
                .as_deref()
                .map(|vidpid| vidpid.to_ascii_uppercase().starts_with("0B05:"))
                .unwrap_or(false);
        let product = if node.name.is_empty() {
            "Bluetooth".to_string()
        } else {
            node.name.clone()
        };
        let (name_zh, name_en) = match recognized {
            Some((zh, en, _)) => (zh.to_string(), en.to_string()),
            None => (product.clone(), product.clone()),
        };
        // Compare the vendor frame's level with the Windows PnP property when
        // both exist. Agreement (within 1 pp timing skew) keeps the vendor value;
        // a real conflict withholds the level instead of picking one arbitrarily.
        // A charge-only vendor frame (battery None) never falls back to the
        // cached PnP level. A device with no vendor frame uses PnP as its only source.
        let gatt_battery = gatt_verdict.as_ref().and_then(|sample| sample.battery);
        let windows_battery = reading.map(|value| value.clamp(0, 100) as u8);
        let (source_battery, consistency) = if gatt_verdict.is_some() {
            vov_core::sampling::reconcile_battery(gatt_battery, windows_battery)
        } else {
            (windows_battery, vov_core::sampling::Consistency::Single)
        };
        let battery = if gatt_keyboard && gatt_verdict.is_none() {
            None
        } else {
            source_battery.map(i32::from)
        };
        let extra_parts: Vec<crate::bt_gatt::BatteryPart> = standard_parts.into_iter().skip(1).collect();
        let extra_vidpid = node.vidpid.clone().unwrap_or_default();
        let extra_product = product.clone();
        let extra_name_zh = name_zh.clone();
        let extra_name_en = name_en.clone();
        let extra_instance = node.instance.clone();
        let extra_key = node.key.clone();
        let extra_now = vov_core::rules::now_millis().max(0) as u64;
        devices.push(Candidate {
            id: format!("bt-{}", node.key),
            vidpid: node.vidpid.clone().unwrap_or_default(),
            product,
            name_zh,
            name_en,
            instance: node.instance.clone(),
            protocol: hid_battery::ID.to_string(),
            kind: kind.to_string(),
            // Explicit key for the models whose wired/receiver rows share it;
            // every other Bluetooth peripheral falls back to its localized name.
            model_key: bt_model_key(node.vidpid.as_deref().unwrap_or(""), &node.name)
                .map(str::to_string),
            conn: "bt".to_string(),
            battery,
            // Windows 只发布电量、不发布电源状态；但华硕私有 GATT 服务 `FFF0`
            // 的 `FFF2` 会直接告诉「在不在充电」（充电帧 byte1=01/byte8=01）。
            // 问不到就保持 None，让状态机按原有规则处理——绝不猜。
            charge_flag: gatt_verdict.as_ref().and_then(|sample| sample.charge),
            trust: "documented".to_string(),
            connected: will_connect,
            sampled_at_ms: will_connect.then(|| vov_core::rules::now_millis().max(0) as u64),
            note: format!(
                "standard Bluetooth battery, connected={}, consistency={:?}, profiles={:?}",
                node.connected
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "unknown".to_string()),
                consistency,
                node.services
            ),
        });
        for part in extra_parts.into_iter() {
            let suffix = part
                .label
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| format!("Battery {:04X}", part.handle));
            let mut part_zh = extra_name_zh.clone();
            let mut part_en = extra_name_en.clone();
            part_zh.push_str(" · ");
            part_zh.push_str(&suffix);
            part_en.push_str(" · ");
            part_en.push_str(&suffix);
            devices.push(Candidate {
                id: format!("bt-{}-part-{:04X}", extra_key, part.handle),
                vidpid: extra_vidpid.clone(),
                product: extra_product.clone(),
                name_zh: part_zh,
                name_en: part_en,
                instance: extra_instance.clone(),
                protocol: hid_battery::ID.to_string(),
                kind: kind.to_string(),
                model_key: None,
                conn: "bt".to_string(),
                battery: Some(i32::from(part.level)),
                charge_flag: None,
                trust: "documented".to_string(),
                connected: true,
                sampled_at_ms: Some(extra_now),
                note: format!("Bluetooth SIG Battery Service multi-characteristic ({suffix})"),
            });
        }
    }

    // Apple audio proximity advertisements (AirPods / Beats). These messages
    // are passive BLE broadcasts with 10% steps. Overlay one uniquely matching
    // paired Bluetooth row; otherwise expose the advertised unit(s) as rows.
    if has_apple_bt {
        crate::apple_ble::allow_initial_burst();
        let advertisements = crate::apple_ble::snapshot();
        for (adv, adv_at_ms) in advertisements {
            let model_name = vov_core::protocols::apple_ble::model_name(adv.model)
                .unwrap_or("Apple Wireless Audio");
            let model_upper = format!("{:04X}", adv.model);
            let matches: Vec<usize> = devices
                .iter()
                .enumerate()
                .filter_map(|(index, device)| {
                    (device.id.starts_with("bt-")
                        && apple_name_matches(&device.product, model_name, &device.vidpid, adv.model))
                        .then_some(index)
                })
                .collect();
            if matches.len() == 1 {
                let target = &mut devices[matches[0]];
                let (level, charge) = adv.summary();
                if let Some(level) = level {
                    target.battery = Some(i32::from(level));
                    target.trust = "estimated".to_string();
                }
                if let Some(flag) = charge {
                    target.charge_flag = Some(flag);
                }
                target.connected = true;
                target.sampled_at_ms = Some(adv_at_ms);
                if !target.note.contains("Apple Continuity") {
                    target.note.push_str("; Apple Continuity proximity advertisement (10% steps)");
                }
                continue;
            }
            let parts: Vec<(String, String, String, String, Option<u8>, Option<bool>)> = if adv.single_battery {
                vec![(
                    format!("apple-ble-{model_upper}"),
                    model_name.to_string(),
                    model_name.to_string(),
                    format!("apple-ble-{model_upper}"),
                    adv.battery,
                    adv.left_charging,
                )]
            } else {
                adv.parts()
                    .into_iter()
                    .map(|part| {
                        let (zh, en) = part.name();
                        let suffix = part.suffix();
                        (
                            format!("apple-ble-{model_upper}-{suffix}"),
                            format!("{model_name} · {zh}"),
                            format!("{model_name} · {en}"),
                            format!("apple-ble-{model_upper}-{suffix}"),
                            adv.part_level(part),
                            adv.part_charging(part),
                        )
                    })
                    .collect()
            };
            for (id, zh, en, instance, level, charging) in parts {
                devices.push(Candidate {
                    id,
                    vidpid: format!("004C:{model_upper}"),
                    product: model_name.to_string(),
                    name_zh: zh,
                    name_en: en,
                    instance,
                    protocol: vov_core::protocols::apple_ble::ID.to_string(),
                    kind: "headset".to_string(),
                    model_key: None,
                    conn: "bt".to_string(),
                    battery: level.map(i32::from),
                    charge_flag: charging,
                    trust: "estimated".to_string(),
                    connected: true,
                    sampled_at_ms: Some(adv_at_ms),
                    note: "Apple Continuity proximity advertisement (passive BLE, 10% steps)".to_string(),
                });
            }
        }
    }

    // 3.99 Keychron QMK/Launcher keyboards (Z5 Ultra 8K etc): PID 044D/042E
    //      expose FF60:0061 for configuration; no public wired/2.4G battery
    //      query exists, so recognise the model and keep it visible with an
    //      honest dash instead of dropping it. Bluetooth uses system battery.
    for info in &collections {
        if consumed.contains(&info.path)
            || info.vid != 0x3434
            || info.usage_page != 0xFF60
            || info.usage != 0x0061
        {
            continue;
        }
        let vidpid = info.vidpid();
        if devices.iter().any(|d| d.vidpid.eq_ignore_ascii_case(&vidpid) && d.kind == "keyboard") {
            consumed.insert(info.path.clone());
            continue;
        }
        let (zh, en) = match info.pid {
            0x044D => ("Keychron Z5-75 Ultra 8K", "Keychron Z5-75 Ultra 8K"),
            0x042E => ("Keychron Z5-98 Ultra 8K", "Keychron Z5-98 Ultra 8K"),
            _ => ("Keychron 无线键盘", "Keychron Wireless Keyboard"),
        };
        let lower = info.product.to_ascii_lowercase();
        let conn = if lower.contains("2.4g") || lower.contains("wireless") || lower.contains("dongle") {
            "rf"
        } else {
            "usb"
        };
        devices.push(Candidate {
            id: format!("hid-{:04x}-{:04x}-{:04x}-{}", info.vid, info.pid, info.usage_page, info.usage),
            vidpid,
            product: if info.product.is_empty() { en.to_string() } else { info.product.clone() },
            name_zh: zh.to_string(),
            name_en: en.to_string(),
            instance: info.key.clone(),
            protocol: "keychron-qmk".to_string(),
            kind: "keyboard".to_string(),
            model_key: None,
            conn: conn.to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: None,
            note: "Keychron QMK/Launcher keyboard recognised; no public wired/2.4G battery query (Bluetooth uses the system battery property)".to_string(),
        });
        consumed.insert(info.path.clone());
    }

    // 4a. Generic USB HID wired-only keyboards and mice. Walk collections that
    //     no battery reader claimed. A vidpid already represented by a reader
    //     is never duplicated; the row is honest about having no percentage.
    let mut wired_seen: std::collections::HashSet<(String, String)> =
        std::collections::HashSet::new();
    for info in &collections {
        if consumed.contains(&info.path)
            || info.usage_page != 0x01
            || (info.usage != 0x02 && info.usage != 0x06)
        {
            continue;
        }
        let product = info.product.trim();
        if product.is_empty() {
            continue;
        }
        // Internal I2C HID (touchpads / laptop keyboard controllers) can share
        // the mouse/keyboard usage pages after a zero-access enumeration. They
        // are not user peripherals and must not join the wired-power list.
        let product_lower = product.to_ascii_lowercase();
        if product_lower.contains("hidi2c") || info.path.to_ascii_lowercase().contains("i2c") {
            continue;
        }
        let vidpid = info.vidpid();
        if devices
            .iter()
            .any(|device| device.vidpid.eq_ignore_ascii_case(&vidpid))
        {
            continue;
        }
        let kind = if info.usage == 0x02 { "mouse" } else { "keyboard" };
        if !wired_seen.insert((vidpid.clone(), kind.to_string())) {
            continue;
        }
        devices.push(Candidate {
            id: format!(
                "hid-{:04x}-{:04x}-{:04x}-{}",
                info.vid, info.pid, info.usage_page, info.usage
            ),
            vidpid,
            product: info.product.clone(),
            name_zh: info.product.clone(),
            name_en: info.product.clone(),
            instance: info.key.clone(),
            protocol: "wired-hid".to_string(),
            kind: kind.to_string(),
            model_key: None,
            conn: "usb".to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: Some(vov_core::rules::now_millis().max(0) as u64),
            note: "USB HID wired-only: present, no battery channel".to_string(),
        });
    }

    // 4b. XInput 1.4 fallback for Xbox pads on USB or the Xbox Wireless
    //     Adapter. Wireless pads carry only four coarse tiers (marked
    //     trust=estimated); wired/unknown pads stay visible with no percentage.
    //     Bluetooth percentages win over the tier by the count heuristic in
    //     xinput_candidates.
    let pads = crate::xinput::enumerate();
    if !pads.is_empty() {
        let xinput = xinput_candidates(&pads, &devices);
        devices.extend(xinput);
    }

    // 3.92 Misiom (觅声) wireless headsets through the installed O HUB XMOS/JXi
    //      audio control driver (IOCTL 0x2214D3). Non-HID: enumerated separately.
    for found in crate::misiom_io::scan() {
        let (battery, charge_flag, note) = match &found.reading {
            Ok(reading) => (Some(reading.battery as i32), reading.charging, reading.note.clone()),
            Err(error) => (None, None, format!("{} recognised; control-driver battery query did not answer: {error}", found.en)),
        };
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in found.key.bytes() { hash ^= b as u64; hash = hash.wrapping_mul(0x100000001b3); }
        devices.push(Candidate {
            id: format!("misiom-{:04x}-{:04x}-{:016x}", found.vid, found.pid, hash),
            vidpid: format!("{:04X}:{:04X}", found.vid, found.pid),
            product: found.en.to_string(),
            name_zh: found.zh.to_string(),
            name_en: found.en.to_string(),
            instance: found.key.clone(),
            protocol: vov_core::protocols::misiom::ID.to_string(),
            kind: "headset".to_string(),
            model_key: Some(format!("misiom|{:04x}:{:04x}", found.vid, found.pid)),
            conn: "rf".to_string(),
            battery,
            charge_flag,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: battery.map(|_| vov_core::rules::now_millis().max(0) as u64),
            note,
        });
    }

    // 5. One physical device must not be listed twice. A Bluetooth copy that is
    //    currently disconnected is the stale duplicate of the receiver row.
    let devices = merge_transports(devices);

    scan_lap!("end-return");
    Scan {
        devices,
        errors,
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(name_zh: &str, name_en: &str, kind: &str, conn: &str, connected: bool) -> Candidate {
        Candidate {
            id: format!("id-{name_en}"),
            vidpid: "0B05:1ACE".to_string(),
            product: name_en.to_string(),
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            instance: "instance".to_string(),
            protocol: "test".to_string(),
            kind: kind.to_string(),
            model_key: None,
            conn: conn.to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected,
            sampled_at_ms: None,
            note: String::new(),
        }
    }

    #[test]
    fn paired_product_ids_map_to_the_names_the_owner_sees() {
        assert_eq!(
            asus_names(Some(PAIRED_KEYBOARD_PID), asus_omni::PAGE_KEYBOARD),
            ("ROG 夜魔 X".to_string(), "ROG Azoth X".to_string())
        );
        assert_eq!(
            asus_names(Some(PAIRED_MOUSE_PID), asus_omni::PAGE_MOUSE),
            (
                "ROG 战刃 3 AP".to_string(),
                "ROG Gladius III Wireless AP".to_string()
            )
        );
        // An unknown product id falls back to the channel's generic name instead
        // of inventing a model.
        assert_eq!(
            asus_names(None, asus_omni::PAGE_KEYBOARD),
            ("ROG 键盘".to_string(), "ROG Keyboard".to_string())
        );
        assert_eq!(
            asus_names(Some(0x9999), asus_omni::PAGE_MOUSE),
            ("ROG 鼠标".to_string(), "ROG Mouse".to_string())
        );
        assert_eq!(asus_kind(Some(PAIRED_KEYBOARD_PID), asus_omni::PAGE_MOUSE), "keyboard");
        assert_eq!(asus_kind(None, asus_omni::PAGE_MOUSE), "mouse");
    }

    #[test]
    fn every_mapped_name_fits_the_schema_limit() {
        // devices.json validation rejects a name over 32 characters, so a longer
        // string here would silently keep the device out of the table.
        let names = [
            asus_names(Some(PAIRED_KEYBOARD_PID), asus_omni::PAGE_KEYBOARD),
            asus_names(Some(PAIRED_MOUSE_PID), asus_omni::PAGE_MOUSE),
            asus_names(None, asus_omni::PAGE_KEYBOARD),
            asus_names(None, asus_omni::PAGE_MOUSE),
            xiberia_names(xiberia::PID_T7_GT, "crociris T7 GT"),
            xiberia_names(xiberia::PID_T7, "crociris T7"),
        ];
        for (zh, en) in names {
            assert!(!zh.trim().is_empty(), "empty zh name");
            assert!(!en.trim().is_empty(), "empty en name");
            assert!(zh.chars().count() <= 32, "zh name too long: {zh}");
            assert!(en.chars().count() <= 32, "en name too long: {en}");
        }
        let (zh, en, kind) = bt_localized("37D7:1002", "FlyDigi BS2PRO").expect("flydigi");
        assert_eq!((zh, en, kind), ("飞智 BS2 Pro", "FlyDigi BS2 Pro", "gamepad"));
        assert!(zh.chars().count() <= 32 && en.chars().count() <= 32);
        let (zh, en, kind) = bt_localized("045E:0B13", "Xbox Wireless Controller").expect("xbox");
        assert_eq!((zh, en, kind), ("Xbox 无线手柄", "Xbox Wireless Controller", "gamepad"));
        assert!(zh.chars().count() <= 32 && en.chars().count() <= 32);
        // 0B05:1C27 是 Azoth X 的蓝牙通道；0B05:1A87 是另一台老款 Azoth（夜魔）。
        // 两者名字必须不同：合并靠名字匹配，混了就会把一台并进另一台。
        let (zh, en, kind) = bt_localized("0B05:1C27", "ROG AZOTH X").expect("azoth x");
        assert_eq!((zh, en, kind), ("ROG 夜魔 X", "ROG Azoth X", "keyboard"));
        assert!(zh.chars().count() <= 32 && en.chars().count() <= 32);
        let (zh, en, kind) = bt_localized("0B05:1A87", "ROG AZOTH").expect("azoth");
        assert_eq!((zh, en, kind), ("ROG 夜魔", "ROG Azoth", "keyboard"));
        assert!(zh.chars().count() <= 32 && en.chars().count() <= 32);
    }

    #[test]
    fn the_t7_product_string_becomes_the_model_the_owner_knows() {
        // The headset answers "crociris T7 GT" (its OEM string) on this machine.
        assert_eq!(
            xiberia_names(xiberia::PID_T7_GT, "crociris T7 GT"),
            ("西伯利亚 T7 GT".to_string(), "XIBERIA T7 GT".to_string())
        );
        assert_eq!(
            xiberia_names(xiberia::PID_T7, ""),
            ("西伯利亚 T7".to_string(), "XIBERIA T7".to_string())
        );
    }

    #[test]
    fn bluetooth_names_fall_back_to_the_product_string() {
        // 名字里带 "azoth" 但没有 "azoth x" 时，按老款 Azoth 命名：把它写成
        // Azoth X 会让两台不同的键盘在界面上同名，合并逻辑也就分不开了。
        assert_eq!(bt_localized("0B05:1A87", "ROG AZOTH").map(|item| item.0), Some("ROG 夜魔"));
        assert_eq!(bt_localized("0B05:1C27", "ROG AZOTH X").map(|item| item.0), Some("ROG 夜魔 X"));
        assert_eq!(bt_localized("0B05:9999", "ROG AZOTH").map(|item| item.0), Some("ROG 夜魔"));
        assert!(bt_localized("1234:5678", "Some Headset").is_none());
        // 两个名字不同，合并时才不会把老夜魔并进 Azoth X 那行。
        assert_ne!(
            bt_localized("0B05:1A87", "ROG AZOTH").map(|item| item.0),
            bt_localized("0B05:1C27", "ROG AZOTH X").map(|item| item.0)
        );
    }

    #[test]
    fn a_receiver_key_ignores_the_trailing_interface_index() {
        let pairing = "hid#vid_0b05&pid_1ace&mi_02&38e7c7c5&0&0000";
        let keyboard = "hid#vid_0b05&pid_1ace&mi_02&38e7c7c5&0&0001";
        let mouse = "hid#vid_0b05&pid_1ace&mi_02&38e7c7c5&0&0002";
        assert_eq!(receiver_key(pairing), receiver_key(keyboard));
        assert_eq!(receiver_key(keyboard), receiver_key(mouse));
        // A second receiver keeps its own instance hash.
        let other = "hid#vid_0b05&pid_1ace&mi_02&11111111&0&0001";
        assert_ne!(receiver_key(keyboard), receiver_key(other));
    }

    #[test]
    fn a_paired_slot_belongs_to_its_channel() {
        let slots = [
            asus_omni::PairedSlot {
                pid: PAIRED_KEYBOARD_PID,
                raw: [0x25, 0x1C, 0x02, 0x04],
            },
            asus_omni::PairedSlot {
                pid: PAIRED_MOUSE_PID,
                raw: [0x72, 0x1A, 0x03, 0x05],
            },
        ];
        assert_eq!(
            paired_slot_for(&slots, asus_omni::PAGE_KEYBOARD).map(|slot| slot.pid),
            Some(PAIRED_KEYBOARD_PID)
        );
        assert_eq!(
            paired_slot_for(&slots, asus_omni::PAGE_MOUSE).map(|slot| slot.pid),
            Some(PAIRED_MOUSE_PID)
        );
        // A mouse-only receiver has no keyboard slot, which is what keeps a
        // phantom keyboard row out of the table.
        let mouse_only = [slots[1]];
        assert!(paired_slot_for(&mouse_only, asus_omni::PAGE_KEYBOARD).is_none());
    }

    #[test]
    fn a_bluetooth_copy_is_one_device_not_two() {
        // 双模同时在线：键盘一边挂接收器、一边连着蓝牙。对主人来说这是一台，
        // 所以只留一条，而且留接收器那条 —— 它能读到充电位。
        let devices = vec![
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true),
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "bt", true),
            candidate("Xbox 无线手柄", "Xbox Wireless Controller", "gamepad", "bt", true),
        ];
        let kept = merge_transports(devices);
        assert_eq!(kept.len(), 2, "keyboard merged, the standalone gamepad stays");
        assert!(kept.iter().any(|item| item.conn == "rf" && item.kind == "keyboard"));
        assert!(kept.iter().any(|item| item.conn == "bt" && item.kind == "gamepad"));
    }

    #[test]
    fn a_live_bluetooth_link_carries_the_receiver_row() {
        // 键盘切到蓝牙：接收器这一轮不应答，蓝牙是唯一活着的读数。
        // 值来自蓝牙，行还是接收器那一行（id 不变），换链路不会多出一条。
        let mut devices = vec![
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", false),
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "bt", true),
        ];
        devices[0].id = "id-receiver-row".to_string();
        let kept = merge_transports(devices);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].conn, "bt", "the live link supplies the reading");
        assert_eq!(kept[0].id, "id-receiver-row", "the row stays the receiver's row");
    }

    #[test]
    fn a_wired_link_is_the_same_device_as_the_receiver() {
        // 插上 USB 线时键盘自己是 0B05:1C24，接收器通道只会回 FF AA。
        // 对主人来说还是那一台：留接收器那行，读数来自有线。
        let mut devices = vec![
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", false),
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true),
        ];
        devices[0].vidpid = "0B05:1ACE".to_string();
        devices[0].id = "id-receiver-row".to_string();
        devices[1].vidpid = "0B05:1C24".to_string();
        devices[1].battery = Some(66);
        devices[1].charge_flag = Some(true);

        let kept = merge_transports(devices);
        assert_eq!(kept.len(), 1, "wired and receiver are one device");
        assert_eq!(kept[0].id, "id-receiver-row", "the receiver row keeps its id");
        assert_eq!(kept[0].conn, "usb", "the live link supplies the reading");
        assert_eq!(kept[0].battery, Some(66));
        assert_eq!(kept[0].charge_flag, Some(true), "the charge bit travels with it");
    }

    #[test]
    fn a_silent_wired_link_keeps_the_receiver_row() {
        // 拔线回接收器：有线那条不再应答，行还是接收器那行。
        let mut devices = vec![
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true),
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", false),
        ];
        devices[0].vidpid = "0B05:1ACE".to_string();
        devices[1].vidpid = "0B05:1C24".to_string();
        let kept = merge_transports(devices);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].conn, "rf");
    }

    #[test]
    fn a_silent_pair_keeps_the_receiver_row() {
        // 两条都不应答时留住接收器那行：配对表证明设备在，只是睡着了。
        let devices = vec![
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", false),
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "bt", false),
        ];
        let kept = merge_transports(devices);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].conn, "rf");
    }

    #[test]
    fn a_bluetooth_row_without_a_receiver_twin_is_kept() {
        // 只有蓝牙、接收器没插的设备是独立的一台，不能被并进别的行。
        let devices = vec![
            candidate("飞智 BS2 Pro", "FlyDigi BS2 Pro", "gamepad", "bt", false),
            candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", false),
        ];
        assert_eq!(merge_transports(devices).len(), 2);
    }

    #[allow(clippy::too_many_arguments)]
    fn hid_info(
        vid: u16,
        pid: u16,
        page: u16,
        usage: u16,
        input_len: u16,
        output_len: u16,
        product: &str,
        path: &str,
        key: &str,
    ) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: path.to_string(),
            key: key.to_string(),
            vid,
            pid,
            product: product.to_string(),
            usage_page: page,
            usage,
            input_len,
            output_len,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    #[test]
    fn mchose_glw_admission_requires_the_exact_product_and_a_unique_collection() {
        let product = "MCHOSE G87 V2 2.4G";
        let glw = hid_info(0x3837, 0x3033, 0x0001, 0x0000, 65, 65, product, r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a", "group-a");
        assert!(mchose_glw_eligible(&glw, &[glw.clone()]));
        let other_product = hid_info(0x3837, 0x3033, 0x0001, 0x0000, 65, 65, "MCHOSE G75 V2 2.4G", r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a", "group-a");
        assert!(!mchose_glw_eligible(&other_product, &[other_product.clone()]));
        let mut wrong = glw.clone();
        wrong.output_len = 64;
        assert!(!mchose_glw_eligible(&wrong, &[wrong.clone()]));
        let mut wrong = glw.clone();
        wrong.input_len = 66;
        assert!(!mchose_glw_eligible(&wrong, &[wrong.clone()]));
        let mut wrong = glw.clone();
        wrong.usage = 0x0006;
        assert!(!mchose_glw_eligible(&wrong, &[wrong.clone()]));
        // A second matching collection in the same interface group is ambiguous.
        let twin = hid_info(0x3837, 0x3033, 0x0001, 0x0000, 65, 65, product, r"\\?\hid#vid_3837&pid_3033&mi_01&col02#a", "group-a");
        let both = [glw.clone(), twin.clone()];
        assert!(!mchose_glw_eligible(&glw, &both));
        assert!(!mchose_glw_eligible(&twin, &both));
        // Two physical receivers with different interface groups stay separate.
        let second = hid_info(0x3837, 0x3033, 0x0001, 0x0000, 65, 65, product, r"\\?\hid#vid_3837&pid_3033&mi_01&col01#b", "group-b");
        let pair = [glw.clone(), second.clone()];
        assert!(mchose_glw_eligible(&glw, &pair));
        assert!(mchose_glw_eligible(&second, &pair));
    }

    #[test]
    fn vgn_kc2_admission_checks_interface_lengths_and_collection_uniqueness() {
        let path1 = r"\\?\hid#vid_391d&pid_1a20&mi_01&col01#a";
        let kc2 = hid_info(0x391D, 0x1A20, 0xFFC1, 0x0001, 64, 64, "2.4G Receiver", path1, "group-a");
        assert_eq!(vgn_kc2_eligible(&kc2, &[kc2.clone()]).map(|row| row.name), Some("VGN Dragonfly 3 Turbo"));
        let wrong_interface = hid_info(0x391D, 0x1A20, 0xFFC1, 0x0001, 64, 64, "2.4G Receiver", r"\\?\hid#vid_391d&pid_1a20&mi_00&col01#a", "group-a");
        assert!(vgn_kc2_eligible(&wrong_interface, &[wrong_interface.clone()]).is_none());
        let mut wrong_len = kc2.clone();
        wrong_len.input_len = 65;
        assert!(vgn_kc2_eligible(&wrong_len, &[wrong_len.clone()]).is_none());
        let mut wrong_len = kc2.clone();
        wrong_len.output_len = 63;
        assert!(vgn_kc2_eligible(&wrong_len, &[wrong_len.clone()]).is_none());
        let rt_mi1 = hid_info(0x391D, 0x1A3E, 0xFFC1, 0x0001, 64, 64, "2.4G Receiver", r"\\?\hid#vid_391d&pid_1a3e&mi_01&col01#a", "group-a");
        let rt_mi2 = hid_info(0x391D, 0x1A3E, 0xFFC1, 0x0001, 64, 64, "2.4G Receiver", r"\\?\hid#vid_391d&pid_1a3e&mi_02&col01#a", "group-a");
        assert!(vgn_kc2_eligible(&rt_mi1, &[rt_mi1.clone()]).is_none());
        assert_eq!(vgn_kc2_eligible(&rt_mi2, &[rt_mi2.clone()]).map(|row| row.name), Some("VGN Dragonfly 3 RT+"));
        let unknown = hid_info(0x391D, 0x1A37, 0xFFC1, 0x0001, 64, 64, "2.4G Receiver", path1, "group-a");
        assert!(vgn_kc2_eligible(&unknown, &[unknown.clone()]).is_none());
        // A second eligible collection in the group makes both ambiguous.
        let twin = hid_info(0x391D, 0x1A20, 0xFFC1, 0x0001, 64, 64, "2.4G Receiver", r"\\?\hid#vid_391d&pid_1a20&mi_01&col02#a", "group-a");
        let both = [kc2.clone(), twin.clone()];
        assert!(vgn_kc2_eligible(&kc2, &both).is_none());
        assert!(vgn_kc2_eligible(&twin, &both).is_none());
        // Another collection of the same device (standard mouse) does not count.
        let standard = hid_info(0x391D, 0x1A20, 0x0001, 0x0002, 64, 0, "2.4G Receiver", r"\\?\hid#vid_391d&pid_1a20&mi_00&col01#a", "group-a");
        let with_standard = [kc2.clone(), standard];
        assert!(vgn_kc2_eligible(&kc2, &with_standard).is_some());
    }

    #[test]
    fn mchose_qhw_admission_requires_exact_product_ids_and_unambiguous_collection() {
        let product = "MCHOSE G98 V3 2.4G";
        let mut qhw = hid_info(0x3837, 0x1015, 0xFF80, 0x0001, 32, 16, product, r"\\?\hid#vid_3837&pid_1015&mi_01&col02#a", "group-a");
        qhw.input_report_ids = vec![0x4D];
        qhw.output_report_ids = vec![0x4D];
        assert!(mchose_qhw_eligible(&qhw, &[qhw.clone()]));
        for other_name in ["MCHOSE K87 V3 2.4G", "MCHOSE G87 V3 2.4G"] {
            let mut other = qhw.clone();
            other.product = other_name.to_string();
            assert!(mchose_qhw_eligible(&other, &[other.clone()]), "{other_name}");
        }
        for mutation in 0..7 {
            let mut wrong = qhw.clone();
            match mutation {
                0 => wrong.product = "MCHOSE K99 V3 2.4G".to_string(),
                1 => wrong.pid = 0x1017,
                2 => wrong.usage_page = 0xFF31,
                3 => wrong.input_report_ids = vec![0x00],
                4 => wrong.output_report_ids = vec![0x00],
                5 => wrong.input_len = 10,
                _ => wrong.output_len = 8,
            }
            assert!(!mchose_qhw_eligible(&wrong, &[wrong.clone()]), "mutation {mutation}");
        }
        // A second identity-matching collection makes the group ambiguous even
        // when its own caps are unusable.
        let mut twin = qhw.clone();
        twin.path = r"\\?\hid#vid_3837&pid_1015&mi_01&col03#a".to_string();
        twin.input_report_ids.clear();
        let both = [qhw.clone(), twin.clone()];
        assert!(!mchose_qhw_eligible(&qhw, &both));
        assert!(!mchose_qhw_eligible(&twin, &both));
        let mut second = qhw.clone();
        second.key = "group-b".to_string();
        second.path = r"\\?\hid#vid_3837&pid_1015&mi_01&col02#b".to_string();
        let pair = [qhw.clone(), second.clone()];
        assert!(mchose_qhw_eligible(&qhw, &pair));
        assert!(mchose_qhw_eligible(&second, &pair));
    }

    #[test]
    fn mchose_glw_ext_admission_is_model_specific_and_never_reuses_g87() {
        let path1 = r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a";
        let mut g75 = hid_info(0x3837, 0x3033, 0x0001, 0x0000, 65, 65, "MCHOSE G75 V2 2.4G", path1, "group-a");
        g75.input_report_ids = vec![0];
        g75.output_report_ids = vec![0];
        assert_eq!(mchose_glw_ext_eligible(&g75, &[g75.clone()]).map(|row| row.model), Some(vov_core::protocols::mchose_glw_ext::Model::G75V2));
        let mut k99 = g75.clone();
        k99.product = "MCHOSE K99 V3 2.4G".to_string();
        assert_eq!(mchose_glw_ext_eligible(&k99, &[k99.clone()]).map(|row| row.model), Some(vov_core::protocols::mchose_glw_ext::Model::K99V3));
        let mut k99_wrong_if = k99.clone();
        k99_wrong_if.path = r"\\?\hid#vid_3837&pid_3033&mi_00&col01#a".to_string();
        assert!(mchose_glw_ext_eligible(&k99_wrong_if, &[k99_wrong_if.clone()]).is_none());
        let mut g75_feature = g75.clone();
        g75_feature.feature_len = 64;
        assert!(mchose_glw_ext_eligible(&g75_feature, &[g75_feature.clone()]).is_none());
        let mut g87 = g75.clone();
        g87.product = "MCHOSE G87 V2 2.4G".to_string();
        assert!(mchose_glw_ext_eligible(&g87, &[g87.clone()]).is_none(), "existing G87 path stays in mchose_glw");
        let mut k87s = g75.clone();
        k87s.product = "MCHOSE K87S 2.4G".to_string();
        k87s.input_report_ids = vec![5];
        k87s.feature_len = 64;
        assert_eq!(mchose_glw_ext_eligible(&k87s, &[k87s.clone()]).map(|row| row.model), Some(vov_core::protocols::mchose_glw_ext::Model::K87S));
        let mut twin = k99.clone();
        twin.path = r"\\?\hid#vid_3837&pid_3033&mi_01&col02#a".to_string();
        let both = [k99.clone(), twin.clone()];
        assert!(mchose_glw_ext_eligible(&k99, &both).is_none());
        assert!(mchose_glw_ext_eligible(&twin, &both).is_none());
    }

    #[test]
    fn vgn_dragonfly3_admission_requires_exact_pid_collection_and_ids() {
        let mut se = hid_info(0x391D, 0x1A01, 0xFF01, 0x0010, 65, 65, "Dragonfly 3 SE", r"\\?\hid#vid_391d&pid_1a01&col02#a", "group-a");
        se.input_report_ids = vec![0];
        se.output_report_ids = vec![0];
        assert_eq!(vgn_dragonfly3_eligible(&se, &[se.clone()]), Some("VGN Dragonfly3 SE"));
        let mut pro = se.clone();
        pro.pid = 0x1A03;
        assert_eq!(vgn_dragonfly3_eligible(&pro, &[pro.clone()]), Some("VGN Dragonfly3 Pro"));
        for mutation in 0..5 {
            let mut wrong = se.clone();
            match mutation {
                0 => wrong.pid = 0x1A20,
                1 => wrong.usage_page = 0xFF05,
                2 => wrong.input_report_ids = vec![1],
                3 => wrong.output_report_ids = vec![1],
                _ => wrong.input_len = 64,
            }
            assert!(vgn_dragonfly3_eligible(&wrong, &[wrong.clone()]).is_none(), "mutation {mutation}");
        }
        let mut twin = se.clone();
        twin.path = r"\\?\hid#vid_391d&pid_1a01&col03#a".to_string();
        let both = [se.clone(), twin.clone()];
        assert!(vgn_dragonfly3_eligible(&se, &both).is_none());
        assert!(vgn_dragonfly3_eligible(&twin, &both).is_none());
    }

    #[test]
    fn wired_charge_only_keeps_receiver_percent_and_sets_charged_state() {
        let mut receiver = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        receiver.vidpid = "0B05:1ACE".to_string();
        receiver.instance = "receiver-1".to_string();
        receiver.battery = Some(74);
        receiver.charge_flag = Some(false);
        receiver.sampled_at_ms = Some(100);
        let mut wired = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        wired.vidpid = "0B05:1C24".to_string();
        wired.instance = "wired-1".to_string();
        wired.battery = None;
        wired.charge_flag = Some(true);
        wired.sampled_at_ms = Some(200);
        let kept = merge_transports(vec![receiver, wired]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].conn, "usb");
        assert_eq!(kept[0].battery, Some(74), "charge-only wired keeps the receiver level, not 100");
        assert_eq!(kept[0].charge_flag, Some(true));
    }

    #[test]
    fn two_identical_receivers_stay_separate() {
        let mut first = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        first.instance = "receiver-a".to_string();
        first.id = "id-receiver-a".to_string();
        first.battery = Some(80);
        let mut second = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        second.instance = "receiver-b".to_string();
        second.id = "id-receiver-b".to_string();
        second.battery = Some(55);
        let kept = merge_transports(vec![first, second]);
        assert_eq!(kept.len(), 2, "two receivers of one model are two physical devices");
    }

    #[test]
    fn wired_zero_or_offline_never_becomes_zero_percent() {
        let mut receiver = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        receiver.vidpid = "0B05:1ACE".to_string();
        receiver.instance = "receiver-1".to_string();
        receiver.battery = Some(74);
        receiver.sampled_at_ms = Some(100);
        let mut wired = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        wired.vidpid = "0B05:1C24".to_string();
        wired.instance = "wired-1".to_string();
        wired.battery = Some(0);
        wired.sampled_at_ms = Some(200);
        wired.note = "FF AA".to_string();
        let kept = merge_transports(vec![receiver, wired]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].battery, Some(74), "a bogus 0 must not replace a real level");

        let mut lone = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        lone.battery = Some(0);
        let kept = merge_transports(vec![lone]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].battery, None, "0 is never a level");

        let mut offline = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", false);
        offline.battery = Some(0);
        offline.note = "FF AA".to_string();
        let kept = merge_transports(vec![offline]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].battery, None);
        assert!(!kept[0].connected);
    }

    #[test]
    fn newest_valid_source_wins_over_an_older_live_endpoint() {
        let mut wired = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        wired.vidpid = "0B05:1C24".to_string();
        wired.instance = "wired-1".to_string();
        wired.battery = Some(66);
        wired.sampled_at_ms = Some(100);
        let mut receiver = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        receiver.vidpid = "0B05:1ACE".to_string();
        receiver.instance = "receiver-1".to_string();
        receiver.battery = Some(61);
        receiver.sampled_at_ms = Some(300);
        let kept = merge_transports(vec![wired, receiver]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].conn, "rf", "the newest answer decides which link is shown");
        assert_eq!(kept[0].battery, Some(61));
    }

    #[test]
    fn explicit_model_key_merges_a_non_asus_wired_and_receiver_pair() {
        // No 0B05 receiver anywhere: the pair is tied together only by the
        // declared model key, even though the wired endpoint has its own name.
        let mut receiver = candidate(
            "VGN 蜻蜓 F1 V2 SE+",
            "VGN Dragonfly F1 V2 SE+",
            "mouse",
            "rf",
            true,
        );
        receiver.vidpid = "391D:1A32".to_string();
        receiver.instance = "receiver-vgn".to_string();
        receiver.id = "id-receiver".to_string();
        receiver.model_key = Some("vgn-dragonfly-f1-v2-se-plus".to_string());
        receiver.battery = Some(58);
        receiver.sampled_at_ms = Some(100);
        let mut wired = candidate(
            "VGN 蜻蜓 F1 V2 SE+ (有线)",
            "VGN Dragonfly F1 V2 SE+ (Wired)",
            "mouse",
            "usb",
            true,
        );
        wired.vidpid = "391D:1038".to_string();
        wired.instance = "wired-vgn".to_string();
        wired.id = "id-wired".to_string();
        wired.model_key = Some("vgn-dragonfly-f1-v2-se-plus".to_string());
        wired.battery = Some(63);
        wired.charge_flag = Some(true);
        wired.sampled_at_ms = Some(200);
        let kept = merge_transports(vec![wired, receiver]);
        assert_eq!(kept.len(), 1, "same model key, different names, one row");
        assert_eq!(kept[0].id, "id-receiver", "the receiver row is the anchor whatever its order");
        assert_eq!(kept[0].conn, "usb");
        assert_eq!(kept[0].battery, Some(63));
        assert_eq!(kept[0].charge_flag, Some(true));
    }

    #[test]
    fn unplug_wired_falls_back_to_receiver_reading_without_new_row() {
        let mut receiver = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        receiver.vidpid = "0B05:1ACE".to_string();
        receiver.instance = "receiver-1".to_string();
        receiver.id = "id-receiver".to_string();
        receiver.battery = Some(72);
        receiver.sampled_at_ms = Some(100);
        let mut wired = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        wired.vidpid = "0B05:1C24".to_string();
        wired.instance = "wired-1".to_string();
        wired.id = "id-wired".to_string();
        wired.battery = Some(66);
        wired.charge_flag = Some(true);
        wired.sampled_at_ms = Some(200);

        let plugged = merge_transports(vec![receiver.clone(), wired.clone()]);
        assert_eq!(plugged.len(), 1);
        assert_eq!(plugged[0].id, "id-receiver");
        assert_eq!(plugged[0].conn, "usb");
        assert_eq!(plugged[0].battery, Some(66));

        // Cable pulled: the wired endpoint disappears, the receiver answers now.
        let mut after = receiver.clone();
        after.battery = Some(71);
        after.sampled_at_ms = Some(300);
        let kept = merge_transports(vec![after]);
        assert_eq!(kept.len(), 1, "unplugging does not create another row");
        assert_eq!(kept[0].id, "id-receiver");
        assert_eq!(kept[0].conn, "rf");
        assert_eq!(kept[0].battery, Some(71));

        // If the stale wired endpoint is still enumerated but silent, it must
        // neither win nor turn the reading into 0%.
        let mut silent = wired.clone();
        silent.connected = false;
        silent.battery = None;
        silent.charge_flag = None;
        silent.note = "FF AA".to_string();
        let kept = merge_transports(vec![receiver, silent]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "id-receiver");
        assert_eq!(kept[0].conn, "rf");
        assert_eq!(kept[0].battery, Some(72));
    }

    #[test]
    fn a_second_receiver_or_bluetooth_twin_blocks_cross_transport_merging() {
        let mut first = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        first.instance = "receiver-a".to_string();
        first.id = "id-receiver-a".to_string();
        first.battery = Some(80);
        first.sampled_at_ms = Some(100);
        let mut second = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        second.instance = "receiver-b".to_string();
        second.id = "id-receiver-b".to_string();
        second.battery = Some(55);
        second.sampled_at_ms = Some(110);
        let mut wired = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        wired.instance = "wired-1".to_string();
        wired.id = "id-wired".to_string();
        wired.battery = Some(66);
        wired.sampled_at_ms = Some(200);

        // With two receivers of this model we cannot prove which one the cable
        // belongs to, so nothing is folded — three endpoints, three rows.
        let kept = merge_transports(vec![first.clone(), second.clone(), wired.clone()]);
        assert_eq!(kept.len(), 3);
        assert!(kept.iter().all(|row| row.battery.is_some()));

        // Two same-model Bluetooth devices stay two rows as well.
        let mut bt_one = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "bt", true);
        bt_one.instance = "bt-aa".to_string();
        bt_one.id = "bt-aa".to_string();
        let mut bt_two = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "bt", true);
        bt_two.instance = "bt-bb".to_string();
        bt_two.id = "bt-bb".to_string();
        let kept = merge_transports(vec![bt_one, bt_two]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].id, "bt-aa");
        assert_eq!(kept[1].id, "bt-bb");
    }

    #[test]
    fn several_interfaces_of_one_receiver_still_collapse_into_one_row() {
        let mut first = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        first.instance = "hid#vid_0b05&pid_1ace&mi_02&7&abc&0&0001".to_string();
        first.id = "id-first".to_string();
        first.battery = Some(60);
        let mut second = first.clone();
        second.instance = "hid#vid_0b05&pid_1ace&mi_03&7&abc&0&0001".to_string();
        second.id = "id-second".to_string();
        second.battery = Some(62);
        second.sampled_at_ms = Some(50);
        let kept = merge_transports(vec![first, second]);
        assert_eq!(kept.len(), 1, "two interfaces of one receiver are one row");
        assert_eq!(kept[0].id, "id-first");
        assert_eq!(kept[0].battery, Some(62), "the fresher interface answer wins");
    }

    #[test]
    fn bluetooth_plus_wired_plus_receiver_same_model_merge_is_stable() {
        let mut receiver = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "rf", true);
        receiver.vidpid = "0B05:1ACE".to_string();
        receiver.instance = "receiver-1".to_string();
        receiver.id = "id-receiver".to_string();
        receiver.battery = Some(70);
        receiver.charge_flag = Some(false);
        receiver.sampled_at_ms = Some(100);
        let mut wired = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "usb", true);
        wired.vidpid = "0B05:1C24".to_string();
        wired.instance = "wired-1".to_string();
        wired.id = "id-wired".to_string();
        wired.battery = Some(66);
        wired.charge_flag = Some(true);
        wired.sampled_at_ms = Some(200);
        let mut bluetooth = candidate("ROG 夜魔 X", "ROG Azoth X", "keyboard", "bt", true);
        bluetooth.vidpid = "0B05:1C27".to_string();
        bluetooth.instance = "bt-addr".to_string();
        bluetooth.id = "bt-addr".to_string();
        bluetooth.model_key = Some(MODEL_ASUS_AZOTH_X.to_string());
        bluetooth.battery = Some(68);
        bluetooth.sampled_at_ms = Some(50);

        // Both arrival orders yield the same row id and the newest reading.
        let forward = merge_transports(vec![
            bluetooth.clone(),
            wired.clone(),
            receiver.clone(),
        ]);
        let backward = merge_transports(vec![
            receiver.clone(),
            wired.clone(),
            bluetooth.clone(),
        ]);
        for kept in [&forward, &backward] {
            assert_eq!(kept.len(), 1, "BT + wired + receiver is one logical device");
            assert_eq!(kept[0].id, "id-receiver");
            assert_eq!(kept[0].conn, "usb");
            assert_eq!(kept[0].battery, Some(66));
            assert_eq!(kept[0].charge_flag, Some(true));
        }

        // Wired gone, receiver answers fresher than Bluetooth: still the same row.
        let mut receiver_now = receiver.clone();
        receiver_now.battery = Some(70);
        receiver_now.sampled_at_ms = Some(300);
        let kept = merge_transports(vec![bluetooth.clone(), receiver_now]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "id-receiver");
        assert_eq!(kept[0].conn, "rf");
        assert_eq!(kept[0].battery, Some(70));

        // Receiver silent, Bluetooth is the only live source: same id, BT wins.
        let mut receiver_silent = receiver;
        receiver_silent.connected = false;
        receiver_silent.battery = None;
        receiver_silent.charge_flag = None;
        let mut bluetooth_live = bluetooth;
        bluetooth_live.connected = true;
        let kept = merge_transports(vec![receiver_silent, bluetooth_live]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "id-receiver");
        assert_eq!(kept[0].conn, "bt");
        assert_eq!(kept[0].battery, Some(68));
    }

    #[test]
    fn bluetooth_model_keys_match_the_wired_and_receiver_ones() {
        assert_eq!(bt_model_key("0B05:1C27", "ROG AZOTH X"), Some(MODEL_ASUS_AZOTH_X));
        assert_eq!(
            bt_model_key("0B05:1A74", "ROG GIII WIRELESS AIMPOINT"),
            Some(MODEL_ASUS_GLADIUS3_AP)
        );
        assert_eq!(bt_model_key("0B05:1A87", "ROG AZOTH"), None);
        assert_eq!(bt_model_key("0B05:1A87", "ROG AZOTH X"), None);
        assert_eq!(bt_model_key("1234:5678", "Some Headset"), None);
        assert_eq!(
            model_key_of("keyboard", "ROG 夜魔 X", "ROG Azoth X"),
            MODEL_ASUS_AZOTH_X
        );
        assert_eq!(
            model_key_of("mouse", "ROG 战刃 3 AP", "ROG Gladius III Wireless AP"),
            MODEL_ASUS_GLADIUS3_AP
        );
        // The older Azoth is another keyboard and must not join the Azoth X row.
        assert_ne!(
            model_key_of("keyboard", "ROG 夜魔", "ROG Azoth"),
            MODEL_ASUS_AZOTH_X
        );
    }

    fn sony_info(pid: u16, usage: u16, interface: u8) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: format!("hid#vid_054c&pid_{pid:04x}&mi_{interface:02x}&col01#node"),
            key: format!("hid#vid_054c&pid_{pid:04x}&mi_{interface:02x}&node"),
            vid: 0x054C,
            pid,
            product: "INZONE receiver".to_string(),
            usage_page: 0xFF04,
            usage,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    fn sony_reply(tid: u16, pairs: &[(u8, u8)]) -> Vec<u8> {
        let mut report = vec![0u8; sony::REPORT_LEN];
        let length = 12 + pairs.len() * 2;
        report[0] = sony::REPORT_ID;
        report[1] = length as u8;
        report[2] = 0x04;
        report[3] = 0xFF;
        report[4] = (length - 3) as u8;
        report[5..10].copy_from_slice(&[0x00, 0x96, 0xC3, 0x14, 0x04]);
        report[10] = 0x10;
        report[11..13].copy_from_slice(&tid.to_le_bytes());
        for (index, (charge, level)) in pairs.iter().enumerate() {
            report[13 + index * 2] = *charge;
            report[14 + index * 2] = *level;
        }
        let end = length + 1;
        let sum = report[5..end]
            .iter()
            .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        report[end] = sum;
        report
    }

    #[test]
    fn sony_buds_reply_becomes_three_rows_and_survives_merge() {
        let info = sony_info(sony::PID_BUDS, 1, 1);
        let status = sony::parse(
            &sony_reply(7, &[(0, 100), (0, 100), (0, 97)]),
            7,
            sony::Model::Buds,
        )
        .unwrap();
        let rows = sony_candidates(&info, sony::Model::Buds, Ok(status), 2222);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            vec![
                "hid-054c-0ec2-ff04-1-left",
                "hid-054c-0ec2-ff04-1-right",
                "hid-054c-0ec2-ff04-1-case",
            ]
        );
        assert_eq!(rows.iter().map(|row| row.name_en.as_str()).collect::<Vec<_>>(),
            vec!["Sony INZONE Buds Left", "Sony INZONE Buds Right", "Sony INZONE Buds Case"]);
        assert_eq!(rows[0].name_zh, "Sony INZONE Buds 左耳");
        for row in &rows {
            assert_eq!(row.protocol, "sony-inzone");
            assert_eq!(row.kind, "headset");
            assert_eq!(row.conn, "rf");
            assert_eq!(row.vidpid, "054C:0EC2");
            assert!(row.connected);
            assert_eq!(row.sampled_at_ms, Some(2222));
            assert!(row.note.contains("BATTERY_INFO"));
        }
        assert_eq!(rows.iter().map(|row| row.battery).collect::<Vec<_>>(),
            vec![Some(100), Some(100), Some(97)]);
        assert_eq!(rows.iter().map(|row| row.charge_flag).collect::<Vec<_>>(),
            vec![Some(false), Some(false), None]);
        // Three parts of one receiver must stay three rows through transport merge.
        let merged = merge_transports(rows);
        assert_eq!(merged.len(), 3);
        assert!(merged.iter().any(|row| row.id.ends_with("-left")));
        assert!(merged.iter().any(|row| row.id.ends_with("-right")));
        assert!(merged.iter().any(|row| row.id.ends_with("-case")));
    }

    #[test]
    fn sony_failed_or_unavailable_units_keep_rows_without_a_level() {
        let info = sony_info(sony::PID_BUDS, 1, 1);
        let failed = sony_candidates(
            &info,
            sony::Model::Buds,
            Err("E_SONY_INZONE: no matching Sony HCI battery reply".to_string()),
            2222,
        );
        assert_eq!(failed.len(), 3);
        for row in &failed {
            assert_eq!(row.battery, None);
            assert_eq!(row.charge_flag, None);
            assert!(!row.connected);
            assert_eq!(row.sampled_at_ms, None);
            assert!(row.note.contains("battery query did not answer"));
        }
        // Unavailable left (0xFF) and an unusable case value (200) keep the rows;
        // the right ear still reports its own level and charge bit.
        let status = sony::parse(
            &sony_reply(7, &[(0, 0xFF), (1, 55), (0, 200)]),
            7,
            sony::Model::Buds,
        )
        .unwrap();
        let partial = sony_candidates(&info, sony::Model::Buds, Ok(status), 2222);
        assert_eq!(partial.len(), 3);
        assert_eq!((partial[0].battery, partial[0].charge_flag, partial[0].connected), (None, None, false));
        assert_eq!((partial[1].battery, partial[1].charge_flag, partial[1].connected), (Some(55), Some(true), true));
        assert_eq!((partial[2].battery, partial[2].charge_flag, partial[2].connected), (None, None, false));

        // H5 / H9 II keep one row; a silent receiver shows — instead of vanishing.
        let h5 = sony_info(sony::PID_H5, 1, 3);
        let rows = sony_candidates(&h5, sony::Model::H5, Err("E_SONY_INZONE: timeout".to_string()), 2222);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "hid-054c-0ebf-ff04-1");
        assert_eq!(rows[0].name_en, "Sony INZONE H5");
        assert_eq!(rows[0].battery, None);
        assert!(!rows[0].connected);
        let h9 = sony_info(sony::PID_H9_II, 1, 5);
        let status = sony::parse(&sony_reply(7, &[(1, 64)]), 7, sony::Model::H9II).unwrap();
        let rows = sony_candidates(&h9, sony::Model::H9II, Ok(status), 2222);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name_en, "Sony INZONE H9 II");
        assert_eq!(rows[0].battery, Some(64));
        assert_eq!(rows[0].charge_flag, Some(true));
        assert!(rows[0].connected);
    }

    #[test]
    fn sony_receiver_key_ignores_interfaces_but_not_two_receivers() {
        assert_eq!(
            sony_receiver_key("hid#vid_054c&pid_0ebf&mi_03&hash&0&0001"),
            "hid#vid_054c&pid_0ebf&hash&0&0001"
        );
        assert_eq!(
            sony_receiver_key("hid#vid_054c&pid_0ebf&hash&0&0001"),
            "hid#vid_054c&pid_0ebf&hash&0&0001"
        );
        assert_ne!(
            sony_receiver_key("hid#vid_054c&pid_0ebf&hash1&0&0001"),
            sony_receiver_key("hid#vid_054c&pid_0ebf&hash2&0&0001")
        );
    }

    #[test]
    fn rapoo_choices_match_exact_rows_without_wildcards() {
        let mut nrf = hid::DeviceInfo::default();
        nrf.vid = vov_core::protocols::rapoo::VID;
        nrf.pid = 0x1411;
        nrf.usage_page = 0xFF00;
        nrf.usage = 0x0002;
        let mut sibling = nrf.clone();
        sibling.usage = 0x0001;
        let group = vec![&nrf, &sibling];
        let choices = rapoo_choices(&group, 0x1411);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].1.family, vov_core::protocols::rapoo::Family::Nrf54L);
        assert!(rapoo_choices(&group, 0x1412).is_empty(), "the pid must match too");
        // The keyboard lists both vendor collections; the others list one.
        let mut kb2 = nrf.clone();
        kb2.pid = 0x1924;
        kb2.usage = 0x0002;
        let mut kb14 = kb2.clone();
        kb14.usage = 0x000E;
        assert_eq!(rapoo_choices(&[&kb2, &kb14], 0x1924).len(), 2);
        let mut vt9 = nrf.clone();
        vt9.pid = 0x1221;
        vt9.usage = 0x000E;
        let mut vt9_wrong = vt9.clone();
        vt9_wrong.usage = 0x0002;
        let vt9_choices = rapoo_choices(&[&vt9, &vt9_wrong], 0x1221);
        assert_eq!(vt9_choices.len(), 1, "1221 passive fallback is FF00:000E only");
        // No wildcard: an unknown PID never matches even on FF00:0002.
        assert!(rapoo_choices(&[&nrf], 0xFFFF).is_empty());
        assert!(rapoo_choices(&[&nrf], 0x1849).is_empty());
    }

    #[test]
    fn rapoo_active_and_passive_rows_on_one_pid_become_one_mixed_group() {
        let mut passive = hid::DeviceInfo::default();
        passive.vid = vov_core::protocols::rapoo::VID;
        passive.pid = 0x185A;
        passive.usage_page = 0xFF00;
        passive.usage = 0x0002;
        let mut active = passive.clone();
        active.usage = 0x000E;
        let choices = rapoo_choices(&[&active, &passive], 0x185A);
        assert_eq!(choices.len(), 2);
        assert!(choices.iter().any(|(_, row)| row.family == vov_core::protocols::rapoo::Family::Vt9));
        assert!(choices.iter().any(|(_, row)| row.family == vov_core::protocols::rapoo::Family::Gen1Ba));
        // Mixed groups sort passive first; the passive row is the stable id.
        let mut ordered = choices.clone();
        ordered.sort_by_key(|(info, row)| (
            vov_core::protocols::rapoo::is_active(row.family),
            row.usage,
            info.usage,
        ));
        assert_eq!(ordered[0].1.family, vov_core::protocols::rapoo::Family::Vt9);
        assert_eq!(ordered[0].1.usage, 0x0002);
        assert_eq!(ordered[1].1.family, vov_core::protocols::rapoo::Family::Gen1Ba);
        assert_eq!(ordered[1].1.usage, 0x000E);
        // The active-only MT760 row and a wired R7 partner are exact lookups.
        let mut mt = hid::DeviceInfo::default();
        mt.vid = vov_core::protocols::rapoo::VID;
        mt.pid = 0x1870;
        mt.usage_page = 0xFF00;
        mt.usage = 0x000E;
        let mt_choices = rapoo_choices(&[&mt], 0x1870);
        assert_eq!(mt_choices.len(), 1);
        assert_eq!(mt_choices[0].1.family, vov_core::protocols::rapoo::Family::Gen1Ba);
        let mut wired = hid::DeviceInfo::default();
        wired.vid = vov_core::protocols::rapoo::VID;
        wired.pid = 0x4610;
        wired.usage_page = 0xFF00;
        wired.usage = 0x0002;
        let wired_choices = rapoo_choices(&[&wired], 0x4610);
        assert_eq!(wired_choices.len(), 1);
        assert_eq!(wired_choices[0].1.family, vov_core::protocols::rapoo::Family::R7);
    }

    #[test]
    fn rapoo_wired_partner_uses_the_wireless_model_name_and_merges_with_it() {
        let wireless = vov_core::protocols::rapoo::row_for(0x1410, 0xFF00, 0x0002).unwrap();
        let wired_row = vov_core::protocols::rapoo::row_for(0x4610, 0xFF00, 0x0002).unwrap();
        assert_eq!(wireless.name, wired_row.name, "one logical model key for the wired/rf pair");
        let mut receiver = candidate(wireless.name, wireless.name, "mouse", "rf", true);
        receiver.vidpid = "24AE:1410".to_string();
        receiver.instance = "receiver-rapoo".to_string();
        receiver.battery = Some(70);
        let mut wired = candidate(wired_row.name, wired_row.name, "mouse", "usb", true);
        wired.vidpid = "24AE:4610".to_string();
        wired.instance = "wired-rapoo".to_string();
        wired.battery = Some(72);
        wired.charge_flag = Some(true);
        let receiver_id = receiver.id.clone();
        let kept = merge_transports(vec![receiver, wired]);
        assert_eq!(kept.len(), 1, "cable + receiver of one model is one row");
        assert_eq!(kept[0].id, receiver_id, "the receiver stays the anchor");
        assert_eq!(kept[0].conn, "usb", "the live wired reading wins over the rf one");
        assert_eq!(kept[0].battery, Some(72));
    }

    #[test]
    fn hyperx_physical_key_collapses_interfaces_but_keeps_receivers_apart() {
        let vendor = "hid#vid_03f0&pid_098d&mi_03&7abc&0&0000";
        let audio = "hid#vid_03f0&pid_098d&mi_00&7abc&0&0000";
        let other = "hid#vid_03f0&pid_098d&mi_03&8def&0&0000";
        assert_eq!(hyperx_physical_key(vendor), hyperx_physical_key(audio));
        assert_ne!(hyperx_physical_key(vendor), hyperx_physical_key(other));
    }

    #[test]
    fn hyperx_extended_families_require_a_unique_gated_collection() {
        let alpha = hid_info(
            0x03F0,
            0x098D,
            0xFF43,
            0x0202,
            31,
            31,
            "HyperX Cloud Alpha Wireless",
            r"\\?\hid#vid_03f0&pid_098d&mi_03&col01#a",
            "alpha-a",
        );
        assert!(hyperx_alpha_unique(&[&alpha]).is_ok());
        let mut wrong_interface = alpha.clone();
        wrong_interface.path = r"\\?\hid#vid_03f0&pid_098d&mi_02&col01#a".to_string();
        assert!(hyperx_alpha_unique(&[&wrong_interface]).is_err());
        let mut wrong_collection = alpha.clone();
        wrong_collection.path = r"\\?\hid#vid_03f0&pid_098d&mi_03&col02#a".to_string();
        assert!(hyperx_alpha_unique(&[&wrong_collection]).is_err());
        let mut wrong_feature = alpha.clone();
        wrong_feature.feature_len = 2;
        assert!(hyperx_alpha_unique(&[&wrong_feature]).is_err());
        let mut wrong_length = alpha.clone();
        wrong_length.output_len = 32;
        assert!(hyperx_alpha_unique(&[&wrong_length]).is_err());
        let twin = alpha.clone();
        assert!(hyperx_alpha_unique(&[&alpha, &twin]).is_err(), "ambiguity must not send");

        let flight2 = hid_info(
            0x03F0,
            0x0AC1,
            0xFF90,
            0xFF00,
            64,
            0,
            "HyperX Cloud Flight 2",
            r"\\?\hid#vid_03f0&pid_0ac1&mi_02&col01#a",
            "flight2-a",
        );
        assert!(hyperx_flight2_unique(&[&flight2]).is_ok());
        let mut short = flight2.clone();
        short.input_len = 63;
        assert!(hyperx_flight2_unique(&[&short]).is_err());
        let mut sibling = flight2.clone();
        sibling.usage = 0x0001;
        assert!(hyperx_flight2_unique(&[&sibling]).is_err());
        let mut wrong_page = flight2.clone();
        wrong_page.usage_page = 0xFF43;
        assert!(hyperx_flight2_unique(&[&wrong_page]).is_err());
        let twin = flight2.clone();
        assert!(hyperx_flight2_unique(&[&flight2, &twin]).is_err());
    }

    #[test]
    fn hyperx_flight_cloud3s_and_haste_require_one_strict_collection_with_exact_lengths() {
        let flight = hid_info(0x0951, 0x1723, 0xFF90, 0x0303, 20, 20, "HyperX Cloud Flight", r"\\?\hid#vid_0951&pid_1723&mi_03&col01#a", "f");
        assert!(hyperx_flight_unique(&[&flight]).is_ok());
        let mut wrong_page = flight.clone();
        wrong_page.usage_page = 0xFF53;
        assert!(hyperx_flight_unique(&[&wrong_page]).is_err(), "1723 is recorded on FF90 only");
        let mut wrong_len = flight.clone();
        wrong_len.output_len = 15;
        assert!(hyperx_flight_unique(&[&wrong_len]).is_err());
        let twin = flight.clone();
        assert!(hyperx_flight_unique(&[&flight, &twin]).is_err(), "ambiguity must not send");
        // The unknown-page rows accept either documented vendor page.
        let mut unknown = flight.clone();
        unknown.pid = 0x0E90;
        unknown.vid = 0x03F0;
        assert!(hyperx_flight_unique(&[&unknown]).is_ok());
        unknown.usage_page = 0xFF53;
        assert!(hyperx_flight_unique(&[&unknown]).is_ok());

        let mut primary = hid_info(0x03F0, 0x02CC, 0x01C0, 0x0001, 64, 64, "HyperX Cloud III S Wireless", r"\\?\hid#vid_03f0&pid_02cc&mi_03&col01#a", "c3");
        primary.output_report_ids = vec![0x0C];
        let mut sibling = hid_info(0x03F0, 0x02CC, 0xFF00, 0x0001, 64, 64, "HyperX Cloud III S Wireless", r"\\?\hid#vid_03f0&pid_02cc&mi_03&col02#a", "c3");
        sibling.output_report_ids = vec![0x02];
        assert!(hyperx_cloud3s_unique(&[&primary]).is_ok());
        assert!(hyperx_cloud3s_unique(&[&primary, &sibling]).is_ok(), "siblings are not primary collections");
        let twin = primary.clone();
        assert!(hyperx_cloud3s_unique(&[&primary, &twin]).is_err());
        let mut wrong = primary.clone();
        wrong.usage_page = 0x0000;
        assert!(hyperx_cloud3s_unique(&[&wrong]).is_err(), "the 公开协议资料 wildcard page is not admitted");
        wrong = primary.clone();
        wrong.input_len = 63;
        assert!(hyperx_cloud3s_unique(&[&wrong]).is_err());
        wrong = primary.clone();
        wrong.pid = 0x0AC1;
        assert!(hyperx_cloud3s_unique(&[&wrong]).is_err());

        let haste = hid_info(0x03F0, 0x028E, 0xFF00, 0x0001, 65, 65, "HyperX Pulsefire Haste Wireless", r"\\?\hid#vid_03f0&pid_028e&mi_02&col01#a", "h");
        assert!(hyperx_haste_unique(&[&haste]).is_ok());
        let mut cable = haste.clone();
        cable.pid = 0x048E;
        assert!(hyperx_haste_unique(&[&cable]).is_ok());
        let mut short = haste.clone();
        short.input_len = 64;
        assert!(hyperx_haste_unique(&[&short]).is_err());
        let mut wrong_usage = haste.clone();
        wrong_usage.usage = 0x0002;
        assert!(hyperx_haste_unique(&[&wrong_usage]).is_err());
        assert!(hyperx_haste_unique(&[&haste, &haste.clone()]).is_err());
    }

    #[test]
    fn asus_rog_groups_collapse_the_collections_of_one_claymore_into_one_row() {
        // The enumeration from 公开协议资料 issue #1175, as DeviceInfo records:
        // MI_00 / MI_03 keyboard (8-byte input), MI_01 FF00:0001 65/65 vendor
        // collection, MI_02 mouse-ish collections, a 0xFFC0 21-byte collection.
        let kb0 = hid_info(0x0B05, 0x196B, 0x0001, 0x0006, 8, 1, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_00#a", "k0");
        let vendor = hid_info(0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_01&col01#a", "k1");
        let vendor_col2 = hid_info(0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_01&col02#a", "k1");
        let mouse_like = hid_info(0x0B05, 0x196B, 0x0001, 0x0002, 12, 0, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_02&col01#a", "k2");
        let ffc0 = hid_info(0x0B05, 0x196B, 0xFFC0, 0x0001, 21, 0, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_04#a", "k4");
        // A 64-byte Omni receiver channel with the same page/usage lengths-like
        // shape must stay with asus-omni.
        let omni = hid_info(0x0B05, 0x1ACE, 0xFF00, 0x0001, 65, 65, "ROG OMNI RECEIVER", r"\\?\hid#vid_0b05&pid_1ace&mi_02&col02#a", "omni");
        let collections = vec![kb0, vendor, vendor_col2, mouse_like, ffc0, omni.clone()];
        let groups = asus_rog_groups(&collections);
        assert_eq!(groups.len(), 1, "one row for the Claymore II, not per collection");
        assert_eq!(groups[0].0.pid, 0x196B);
        assert_eq!(groups[0].0.name_zh, "ROG 龙骑士 2");
        assert_eq!(groups[0].1.len(), 2, "both 65/65 FF00:0001 collections are tried on that one row");
        for info in &groups[0].1 {
            assert_eq!(info.pid, 0x196B);
            assert_eq!(info.usage_page, 0xFF00);
            assert_eq!(info.usage, 0x0001);
            assert_eq!(info.input_len, 65);
            assert_eq!(info.output_len, 65);
            assert!(info.product.contains("ROG"));
        }
        // Only the vendor collection is in the choices; a 64-byte receiver
        // channel is excluded even though its page is FF00.
        let row = groups[0].0;
        assert!(asus_rog_choices(row, &[omni]).is_empty());
        // No unknown PID is ever claimed.
        let anonymous = hid_info(0x0B05, 0x1999, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II", r"\\?\hid#unknown&a", "u");
        assert!(asus_rog_groups(&[anonymous]).is_empty());
    }

    #[test]
    fn asus_rog_failed_query_still_emits_a_recognized_row_with_no_battery() {
        let row = vov_core::protocols::asus_rog::row_for(0x196B).expect("Claymore II row");
        let info = hid_info(0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_01&col01#a", "k1");
        let (failed, error_line) = asus_rog_candidate(
            row,
            &info,
            Err("E_ASUS_ROG: no reply to 00 12 01".to_string()),
        );
        assert_eq!(failed.protocol, "asus-rog");
        assert_eq!(failed.kind, "keyboard");
        assert_eq!(failed.name_zh, "ROG 龙骑士 2");
        assert_eq!(failed.name_en, "ROG Claymore II");
        assert_eq!(failed.vidpid, "0B05:196B");
        assert_eq!(failed.battery, None, "a silent keyboard is never 0%");
        assert_eq!(failed.charge_flag, None, "no answer means charge is unknown");
        assert!(!failed.connected);
        assert_eq!(failed.sampled_at_ms, None);
        assert!(failed.note.contains("recognised"));
        assert!(failed.note.contains("ROG Claymore II"));
        assert!(error_line.is_some(), "the failure is also reported in scan errors");

        let mut reading = vov_core::protocols::Reading::new(45, Some(false), "ROG Claymore II: 45%");
        reading.battery = 45;
        let (ok, error_line) = asus_rog_candidate(row, &info, Ok(reading));
        assert_eq!(ok.battery, Some(45));
        assert_eq!(ok.charge_flag, Some(false));
        assert!(ok.connected);
        assert!(ok.sampled_at_ms.is_some());
        assert_eq!(ok.id, "hid-0b05-196b-ff00-1");
        assert!(error_line.is_none());
    }


    fn sony_gamepad_info() -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: "hid#vid_054c&pid_0ce6&mi_03#7&abc&0&0000".to_string(),
            key: "hid#vid_054c&pid_0ce6&mi_03#7&abc&0&0000".to_string(),
            vid: 0x054C,
            pid: 0x0CE6,
            product: "DualSense Wireless Controller".to_string(),
            usage_page: 0x0001,
            usage: 0x0005,
            input_len: 64,
            output_len: 0,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    #[test]
    fn a_recognised_sony_controller_always_gets_a_row_even_when_the_passive_read_fails() {
        let info = sony_gamepad_info();
        let ok = sony_candidate(&info, Ok(Reading::new(55, Some(true), "Sony DualSense USB report")));
        assert_eq!(ok.id, "hid-054c-0ce6-0001-5");
        assert_eq!(ok.vidpid, "054C:0CE6");
        assert_eq!(ok.protocol, "sony-gamepad");
        assert_eq!(ok.kind, "gamepad");
        assert_eq!(ok.conn, "usb");
        assert_eq!(ok.name_zh, "索尼 DualSense 手柄");
        assert_eq!(ok.name_en, "Sony DualSense");
        assert_eq!(ok.battery, Some(55));
        assert_eq!(ok.charge_flag, Some(true));
        assert!(ok.connected);
        assert!(ok.sampled_at_ms.is_some());
        assert_eq!(ok.trust, "documented");

        let failed = sony_candidate(&info, Err("E_SONY: no report".to_string()));
        assert_eq!(failed.id, ok.id, "the same row id survives a failed read");
        assert_eq!(failed.protocol, "sony-gamepad");
        assert_eq!(failed.battery, None, "a failed read must never turn into 0%");
        assert_eq!(failed.charge_flag, None);
        assert!(failed.connected, "the HID collection is present, so the row stays visible");
        assert_eq!(failed.sampled_at_ms, None, "no fresh measurement is stamped on a miss");
        assert!(failed.note.contains("passive read failed"));
        assert_eq!(failed.name_zh, "索尼 DualSense 手柄");
    }

    #[test]
    fn every_sony_model_gets_its_own_name_and_transport_label() {
        for (pid, zh, en, conn, path) in [
            (0x0CE6, "索尼 DualSense 手柄", "Sony DualSense", "usb", "hid#vid_054c&pid_0ce6&mi_03#abc"),
            (0x0DF2, "索尼 DualSense Edge", "Sony DualSense Edge", "usb", "hid#vid_054c&pid_0df2&mi_03#abc"),
            (0x05C4, "索尼 DualShock 4", "Sony DualShock 4", "bt", "hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&05c4#abc"),
            (0x09CC, "索尼 DualShock 4", "Sony DualShock 4", "bt", "hid#bthenum_vid&0002054c_pid&09cc#abc"),
        ] {
            let mut info = sony_gamepad_info();
            info.pid = pid;
            info.path = path.to_string();
            let candidate = sony_candidate(&info, Err("E_SONY: minimal report".to_string()));
            assert_eq!(candidate.name_zh, zh);
            assert_eq!(candidate.name_en, en);
            assert_eq!(candidate.conn, conn);
            assert_eq!(candidate.protocol, "sony-gamepad");
            assert_eq!(candidate.battery, None);
            assert_eq!(candidate.charge_flag, None);
            assert!(candidate.connected);
        }
    }

    fn eightbitdo_info(pid: u16, page: u16, usage: u16, path: &str) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: path.to_string(),
            key: path.to_string(),
            vid: 0x2DC8,
            pid,
            product: "8BitDo Controller".to_string(),
            usage_page: page,
            usage,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    #[test]
    fn eightbitdo_dinput_rows_keep_exact_names_and_survive_a_failed_read() {
        let mut info = eightbitdo_info(0x6012, 0x0001, 0x0005, "hid#vid_2dc8&pid_6012&mi_03#abc");
        let ok = eightbitdo_dinput_candidate(&info, Ok(Reading::new(62, Some(true), "8BitDo D-Input report")));
        assert_eq!(ok.id, "hid-2dc8-6012-0001-5");
        assert_eq!(ok.protocol, "eightbitdo");
        assert_eq!(ok.kind, "gamepad");
        assert_eq!(ok.conn, "usb");
        assert_eq!(ok.name_zh, "八位堂 Ultimate 2 无线");
        assert_eq!(ok.name_en, "8BitDo Ultimate 2 Wireless");
        assert_eq!(ok.battery, Some(62));
        assert_eq!(ok.charge_flag, Some(true));
        assert!(ok.sampled_at_ms.is_some());
        assert_eq!(ok.trust, "documented");

        let failed = eightbitdo_dinput_candidate(&info, Err("E_8BITDO: D-Input no frame".to_string()));
        assert_eq!(failed.id, ok.id);
        assert_eq!(failed.battery, None);
        assert_eq!(failed.charge_flag, None);
        assert!(failed.connected, "the exact PID + collection proves presence; the row stays visible");
        assert_eq!(failed.sampled_at_ms, None);
        assert!(failed.note.contains("passive read failed"));

        info.pid = 0x6011;
        info.path = "hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&00022dc8_pid&6011#abc".to_string();
        let bt = eightbitdo_dinput_candidate(&info, Err("no frame".to_string()));
        assert_eq!(bt.conn, "bt");
        assert_eq!(bt.name_zh, "八位堂 Ultimate 2 蓝牙");
        assert_eq!(bt.name_en, "8BitDo Ultimate 2 BT");

        info.pid = 0x202F;
        info.usage = 0x0004;
        info.path = "hid#vid_2dc8&pid_202f&mi_03#abc".to_string();
        let u3 = eightbitdo_dinput_candidate(&info, Err("no frame".to_string()));
        assert_eq!(u3.name_en, "8BitDo Ultimate 3");
        assert_eq!(u3.id, "hid-2dc8-202f-0001-4");
    }

    #[test]
    fn eightbitdo_310b_only_emits_a_row_after_identity_is_proven() {
        let info = eightbitdo_info(0x310B, 0xFF7A, 0x0001, "hid#vid_2dc8&pid_310b&mi_03#abc");
        let ok = eightbitdo_dongle_candidate(&info, Ok(Reading::new(84, Some(true), "8BitDo 310B")))
            .expect("confirmed row");
        assert_eq!(ok.conn, "rf");
        assert_eq!(ok.name_zh, "八位堂 Ultimate 2 2.4G");
        assert_eq!(ok.name_en, "8BitDo Ultimate 2 2.4G");
        assert_eq!(ok.battery, Some(84));
        assert_eq!(ok.charge_flag, Some(true));
        assert_eq!(ok.id, "hid-2dc8-310b-ff7a-1");
        assert_eq!(ok.protocol, "eightbitdo");

        let confirmed_fail = eightbitdo_dongle_candidate(
            &info,
            Err(crate::eightbitdo_io::DongleError::BatteryFailed("E_8BITDO: timeout".to_string())),
        )
        .expect("a confirmed Ultimate 2 whose battery query failed stays visible");
        assert_eq!(confirmed_fail.battery, None);
        assert!(confirmed_fail.connected);
        assert_eq!(confirmed_fail.sampled_at_ms, None);
        assert!(confirmed_fail.note.contains("0x6013"));

        assert!(eightbitdo_dongle_candidate(
            &info,
            Err(crate::eightbitdo_io::DongleError::NotUltimate2(0x6009)),
        )
        .is_none(), "another model behind the shared PID must not get an Ultimate 2 row");
        assert!(eightbitdo_dongle_candidate(
            &info,
            Err(crate::eightbitdo_io::DongleError::Unconfirmed("timeout".to_string())),
        )
        .is_none(), "an unproven identity must not get an Ultimate 2 row");
    }

    #[test]
    fn hecate_wired_and_wireless_rows_are_one_logical_device() {
        let mut wireless = candidate("HECATE G5 MAX", "HECATE G5 MAX", "headset", "rf", true);
        wireless.vidpid = "35BB:A00B".to_string();
        wireless.instance = "hecate-rf".to_string();
        wireless.id = "id-rf".to_string();
        wireless.protocol = vov_core::protocols::hecate_audio::ID.to_string();
        wireless.battery = Some(81);
        wireless.charge_flag = Some(false);
        wireless.sampled_at_ms = Some(100);
        let mut wired = candidate("HECATE G5 MAX", "HECATE G5 MAX", "headset", "usb", true);
        wired.vidpid = "35BB:A211".to_string();
        wired.instance = "hecate-usb".to_string();
        wired.id = "id-usb".to_string();
        wired.protocol = vov_core::protocols::hecate_audio::ID.to_string();
        wired.battery = Some(84);
        wired.charge_flag = Some(true);
        wired.sampled_at_ms = Some(200);
        for order in [vec![wireless.clone(), wired.clone()], vec![wired.clone(), wireless.clone()]] {
            let kept = merge_transports(order);
            assert_eq!(kept.len(), 1, "wired + wireless is one device");
            assert_eq!(kept[0].id, "id-rf", "the receiver row is the long-lived anchor");
            assert_eq!(kept[0].conn, "usb", "the fresher wired answer decides the link");
            assert_eq!(kept[0].battery, Some(84));
            assert_eq!(kept[0].charge_flag, Some(true));
        }
    }

    #[test]
    fn hecate_admission_needs_the_declared_report_id_in_both_directions() {
        use vov_core::protocols::hecate_audio;
        let row = hecate_audio::row_for_pid(0xA00B).unwrap();
        let mut wrong_collection = hid_info(
            0x35BB, 0xA00B, 0xFF02, 0x0002, 64, 64, "HECATE G5 Max",
            r"\\?\hid#vid_35bb&pid_a00b&mi_03&col02#a", "group-a",
        );
        wrong_collection.input_report_ids = vec![0x02];
        wrong_collection.output_report_ids = vec![0x02];
        assert!(!hecate_audio::report_ids_match(row, &wrong_collection.input_report_ids, &wrong_collection.output_report_ids));
        assert!(crate::hecate_audio_io::admit(row, &wrong_collection).is_err());
        let mut right_collection = wrong_collection.clone();
        right_collection.input_report_ids = vec![0xD0];
        right_collection.output_report_ids = vec![0xD0];
        assert!(crate::hecate_audio_io::admit(row, &right_collection).is_ok());
        // Wired rows demand 0xE0, never 0xD0.
        let wired = hecate_audio::row_for_pid(0xA211).unwrap();
        assert!(!hecate_audio::report_ids_match(wired, &right_collection.input_report_ids, &right_collection.output_report_ids));
    }
    #[test]
    fn asus_rog_audio_groups_only_take_the_documented_headset_collection() {
        // Delta II: MI_03 FF00:0001 64/64. Other collections of the same
        // headset, wrong interfaces and 65/65 channels are ignored.
        let good = hid_info(0x0B05, 0x1AFA, 0xFF00, 0x0001, 64, 64, "ROG DELTA II", r"\\?\hid#vid_0b05&pid_1afa&mi_03&col01#a", "a1");
        let other_iface = hid_info(0x0B05, 0x1AFA, 0xFF00, 0x0001, 64, 64, "ROG DELTA II", r"\\?\hid#vid_0b05&pid_1afa&mi_02&col01#a", "a2");
        let other_len = hid_info(0x0B05, 0x1AFA, 0xFF00, 0x0001, 65, 65, "ROG DELTA II", r"\\?\hid#vid_0b05&pid_1afa&mi_03&col02#a", "a3");
        let standard = hid_info(0x0B05, 0x1AFA, 0x0001, 0x0000, 8, 0, "ROG DELTA II", r"\\?\hid#vid_0b05&pid_1afa&mi_00#a", "a4");
        let collections = [good.clone(), other_iface, other_len, standard];
        let groups = asus_rog_audio_groups(&collections);
        assert_eq!(groups.len(), 1, "one row for the Delta II");
        assert_eq!(groups[0].0.pid, 0x1AFA);
        assert_eq!(groups[0].0.name_en, "ROG Delta II");
        assert_eq!(groups[0].1.len(), 1);
        assert_eq!(groups[0].1[0].input_len, 64);
        assert_eq!(groups[0].1[0].usage_page, 0xFF00);
        // An Omni receiver channel / keyboard collection never qualifies.
        let omni = hid_info(0x0B05, 0x1ACE, 0xFF00, 0x0001, 64, 64, "ROG OMNI RECEIVER", r"\\?\hid#vid_0b05&pid_1ace&mi_02&col02#a", "omni");
        let kb = hid_info(0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_01&col01#a", "kb");
        assert!(asus_rog_audio_groups(&[omni, kb]).is_empty());

        // Strix Go 2.4 (18D6 / 18D7): feature report 64 or 65 bytes on
        // MI_03 FF00:0001; its feature channel can exist without input/output.
        for pid in [0x18D6u16, 0x18D7] {
            let mut strix = hid_info(0x0B05, pid, 0xFF00, 0x0001, 0, 0, "ROG STRIX GO 2.4", r"\\?\hid#vid_0b05&pid_18d6&mi_03&col01#a", "s1");
            strix.pid = pid;
            strix.feature_len = 64;
            assert_eq!(asus_rog_audio_groups(&[strix]).len(), 1);
        }
        let mut short = hid_info(0x0B05, 0x18D6, 0xFF00, 0x0001, 0, 0, "ROG STRIX GO 2.4", r"\\?\hid#vid_0b05&pid_18d6&mi_03&col01#a", "s2");
        short.feature_len = 23;
        assert!(asus_rog_audio_groups(&[short]).is_empty());
    }

    #[test]
    fn asus_rog_audio_failed_query_emits_a_recognised_headset_without_zero_percent() {
        let row = vov_core::protocols::asus_rog_audio::row_for(0x1AFA).unwrap();
        let info = hid_info(0x0B05, 0x1AFA, 0xFF00, 0x0001, 64, 64, "ROG DELTA II", r"\\?\hid#vid_0b05&pid_1afa&mi_03&col01#a", "a1");
        let (failed, error_line) = asus_rog_audio_candidate(row, &info, Err("E_ASUS_ROG_AUDIO: FF AA".to_string()));
        assert_eq!(failed.protocol, "asus-rog-audio");
        assert_eq!(failed.kind, "headset");
        assert_eq!(failed.name_zh, "ROG 棱镜 2");
        assert_eq!(failed.name_en, "ROG Delta II");
        assert_eq!(failed.vidpid, "0B05:1AFA");
        assert_eq!(failed.id, "hid-0b05-1afa-ff00-1");
        assert_eq!(failed.battery, None, "a silent headset is never 0%");
        assert_eq!(failed.charge_flag, None);
        assert!(!failed.connected);
        assert_eq!(failed.sampled_at_ms, None);
        assert!(failed.note.contains("recognised"));
        assert!(failed.note.contains("ROG Delta II"));
        assert!(error_line.unwrap().starts_with("asus-rog-audio "));

        let ok_input = hid_info(0x0B05, 0x1B84, 0xFF00, 0x0001, 64, 64, "ROG Pelta", r"\\?\hid#vid_0b05&pid_1b84&mi_03&col03#a", "p1");
        let pelta = vov_core::protocols::asus_rog_audio::row_for(0x1B84).unwrap();
        let reading = vov_core::protocols::Reading::new(64, Some(true), "ROG Pelta: 64%".to_string());
        let (ok, error_line) = asus_rog_audio_candidate(pelta, &ok_input, Ok(reading));
        assert_eq!(ok.battery, Some(64));
        assert_eq!(ok.charge_flag, Some(true));
        assert!(ok.connected);
        assert!(ok.sampled_at_ms.is_some());
        assert_eq!(ok.id, "hid-0b05-1b84-ff00-1");
        assert_eq!(ok.trust, "documented");
        assert_eq!(ok.model_key, None, "the shared display name drives Pelta transport merging");
        assert!(error_line.is_none());

        // Strix Go rows are estimates, never presented as exact measurements.
        let strix_row = vov_core::protocols::asus_rog_audio::row_for(0x18D6).unwrap();
        let mut strix_info = hid_info(0x0B05, 0x18D6, 0xFF00, 0x0001, 0, 0, "ROG STRIX GO 2.4", r"\\?\hid#vid_0b05&pid_18d6&mi_03&col01#a", "s1");
        strix_info.feature_len = 64;
        let estimate = vov_core::protocols::Reading::new(50, Some(false), "ROG Strix Go 2.4: ~50%".to_string());
        let (est, _) = asus_rog_audio_candidate(strix_row, &strix_info, Ok(estimate));
        assert_eq!(est.trust, "estimated");
        assert_eq!(est.kind, "headset");
    }

    #[test]
    fn pelta_dongle_and_wired_rows_fold_into_one_logical_headset_and_wired_reading_wins() {
        let rf = vov_core::protocols::asus_rog_audio::row_for(0x1B84).unwrap();
        let usb = vov_core::protocols::asus_rog_audio::row_for(0x1B82).unwrap();
        let rf_info = hid_info(0x0B05, 0x1B84, 0xFF00, 0x0001, 64, 64, "ROG Pelta", r"\\?\hid#vid_0b05&pid_1b84&mi_03&col03#a", "p1");
        let usb_info = hid_info(0x0B05, 0x1B82, 0xFF00, 0x0001, 64, 64, "ROG Pelta", r"\\?\hid#vid_0b05&pid_1b82&mi_03&col03#b", "p2");
        let (rf_row, _) = asus_rog_audio_candidate(rf, &rf_info, Ok(vov_core::protocols::Reading::new(40, Some(false), "rf 40".to_string())));
        let (usb_row, _) = asus_rog_audio_candidate(usb, &usb_info, Ok(vov_core::protocols::Reading::new(67, Some(true), "usb 67".to_string())));
        assert_eq!(rf_row.id, "hid-0b05-1b84-ff00-1");
        assert_eq!(usb_row.id, "hid-0b05-1b82-ff00-1");
        assert_eq!(rf_row.logical_model_key(), usb_row.logical_model_key());
        let merged = merge_transports(vec![usb_row, rf_row]);
        assert_eq!(merged.len(), 1, "Pelta cable and dongle are one device");
        assert_eq!(merged[0].id, "hid-0b05-1b84-ff00-1", "receiver row keeps its id");
        assert_eq!(merged[0].conn, "usb", "the newer / wired reading supplies the live link");
        assert_eq!(merged[0].battery, Some(67));
        assert_eq!(merged[0].charge_flag, Some(true));
        // Two Pelta receivers stay two rows (ambiguous same-transport twins).
        let (rf_a, _) = asus_rog_audio_candidate(rf, &rf_info, Ok(vov_core::protocols::Reading::new(40, Some(false), "a".to_string())));
        let mut rf_b_info = rf_info.clone();
        rf_b_info.key = r"\\?\hid#vid_0b05&pid_1b84&mi_03#second".to_string();
        let (rf_b, _) = asus_rog_audio_candidate(rf, &rf_b_info, Ok(vov_core::protocols::Reading::new(41, Some(false), "b".to_string())));
        let (usb_c, _) = asus_rog_audio_candidate(usb, &usb_info, Ok(vov_core::protocols::Reading::new(67, Some(true), "usb".to_string())));
        assert_eq!(merge_transports(vec![rf_a, rf_b, usb_c]).len(), 3, "two receivers must not be merged with one cable");
    }

    #[test]
    fn asus_rog_mouse_groups_require_exact_interface_lengths_and_owned_pid() {
        // Harpe Ace Mini (wired): MI_00 FF01:0001 65/65.
        let mini = hid_info(0x0B05, 0x1B63, 0xFF01, 0x0001, 65, 65, "ROG HARPE ACE MINI", r"\\?\hid#vid_0b05&pid_1b63&mi_00&col03#a", "m1");
        // Keris II Ace wired shares the contract on its own PID.
        let keris = hid_info(0x0B05, 0x1B16, 0xFF01, 0x0001, 65, 65, "ROG KERIS II ACE", r"\\?\hid#vid_0b05&pid_1b16&mi_00&col03#a", "m2");
        // Harpe II Ace on SpeedNova 8K: MI_02 FF01:0001 64/64.
        let harpe2 = hid_info(0x0B05, 0x1AD0, 0xFF01, 0x0001, 64, 64, "ROG HARPE II ACE", r"\\?\hid#vid_0b05&pid_1ad0&mi_02&col03#a", "m3");
        // Gladius IV Ace: MI_03 FF01:0001 64/64; MI_02 must not be queried.
        let gladius = hid_info(0x0B05, 0x1DBF, 0xFF01, 0x0001, 64, 64, "ROG GLADIUS IV ACE", r"\\?\hid#vid_0b05&pid_1dbf&mi_03&col03#a", "m4");
        let gladius_wrong = hid_info(0x0B05, 0x1DBF, 0xFF01, 0x0001, 64, 64, "ROG GLADIUS IV ACE", r"\\?\hid#vid_0b05&pid_1dbf&mi_02&col03#a", "m5");
        // Omni receiver channel, keyboard vendor channel and standard mouse
        // collections must never be admitted by the ROG mouse table.
        let omni = hid_info(0x0B05, 0x1ACE, 0xFF01, 0x0001, 64, 64, "ROG OMNI RECEIVER", r"\\?\hid#vid_0b05&pid_1ace&mi_02&col03#a", "omni");
        let kb = hid_info(0x0B05, 0x196B, 0xFF00, 0x0001, 65, 65, "ROG CLAYMORE II", r"\\?\hid#vid_0b05&pid_196b&mi_01&col01#a", "kb");
        let standard = hid_info(0x0B05, 0x1B63, 0x0001, 0x0002, 12, 0, "ROG HARPE ACE MINI", r"\\?\hid#vid_0b05&pid_1b63&mi_01#a", "m6");
        let collections = [mini, keris, harpe2, gladius, gladius_wrong, omni, kb, standard];
        let groups = asus_rog_mouse_groups(&collections);
        let pids: Vec<u16> = groups.iter().map(|(row, _)| row.pid).collect();
        assert_eq!(pids, vec![0x1B63, 0x1B16, 0x1AD0, 0x1DBF]);
        for (row, choices) in &groups {
            assert_eq!(choices.len(), 1, "{:04X}", row.pid);
            assert_eq!(choices[0].usage_page, 0xFF01);
            assert_eq!(choices[0].usage, 0x0001);
            assert_eq!(hid::interface_number(&choices[0].path), Some(row.interface));
        }
    }

    #[test]
    fn asus_rog_mouse_candidate_success_and_failure_never_invent_a_percentage() {
        let row = vov_core::protocols::asus_rog_mouse::row_for(0x1B63).unwrap();
        let info = hid_info(0x0B05, 0x1B63, 0xFF01, 0x0001, 65, 65, "ROG HARPE ACE MINI", r"\\?\hid#vid_0b05&pid_1b63&mi_00&col03#a", "m1");
        let (failed, error_line) = asus_rog_mouse_candidate(row, &info, Err("E_ASUS_ROG_MOUSE: all-zero reply".to_string()));
        assert_eq!(failed.protocol, "asus-rog-mouse");
        assert_eq!(failed.kind, "mouse");
        assert_eq!(failed.name_en, "ROG Harpe Ace Mini");
        assert_eq!(failed.name_zh, "ROG 龙鳞 Ace Mini");
        assert_eq!(failed.vidpid, "0B05:1B63");
        assert_eq!(failed.id, "hid-0b05-1b63-ff01-1");
        assert_eq!(failed.battery, None);
        assert_eq!(failed.charge_flag, None);
        assert!(!failed.connected);
        assert_eq!(failed.sampled_at_ms, None);
        assert!(failed.note.contains("recognised"));
        assert!(error_line.unwrap().starts_with("asus-rog-mouse "));

        let reading = vov_core::protocols::Reading::new(62, Some(false), "62%".to_string());
        let (ok, error_line) = asus_rog_mouse_candidate(row, &info, Ok(reading));
        assert_eq!(ok.battery, Some(62));
        assert_eq!(ok.charge_flag, Some(false));
        assert!(ok.connected);
        assert!(ok.sampled_at_ms.is_some());
        assert_eq!(ok.trust, "documented");
        assert!(error_line.is_none());

        // The SpeedNova receiver row lands on its FF01 id, with its own name.
        let harpe = vov_core::protocols::asus_rog_mouse::row_for(0x1AD0).unwrap();
        let harpe_info = hid_info(0x0B05, 0x1AD0, 0xFF01, 0x0001, 64, 64, "ROG HARPE II ACE", r"\\?\hid#vid_0b05&pid_1ad0&mi_02&col03#a", "m3");
        let (c, _) = asus_rog_mouse_candidate(harpe, &harpe_info, Ok(vov_core::protocols::Reading::new(53, Some(false), "53%".to_string())));
        assert_eq!(c.id, "hid-0b05-1ad0-ff01-1");
        assert_eq!(c.conn, "rf");
        assert_eq!(c.name_en, "ROG Harpe II Ace");
        // A mouse on cable and receiver with different names would stay two rows;
        // our exact rows have distinct names, so only same PID/transport twins fold.
        assert_ne!(row.name_en, harpe.name_en);
        assert_ne!(row.pid, harpe.pid);
    }

}

#[cfg(test)]
mod xinput_tests {
    use super::*;
    use crate::xinput::{
        Pad, BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED,
    };

    fn candidate(name_zh: &str, name_en: &str, kind: &str, conn: &str, connected: bool) -> Candidate {
        Candidate {
            id: format!("id-{name_en}"),
            vidpid: "0B05:1ACE".to_string(),
            product: name_en.to_string(),
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            instance: "instance".to_string(),
            protocol: "test".to_string(),
            kind: kind.to_string(),
            model_key: None,
            conn: conn.to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected,
            sampled_at_ms: None,
            note: String::new(),
        }
    }

    fn pad(slot: u8, vid: u16, pid: u16, battery_type: u8, battery_level: u8) -> Pad {
        Pad {
            slot,
            identity: Some((vid, pid)),
            battery_type,
            battery_level,
            battery_query_ok: true,
        }
    }

    fn bluetooth_xbox(battery: Option<i32>, connected: bool) -> Candidate {
        let mut device = candidate(
            "Xbox 无线手柄",
            "Xbox Wireless Controller",
            "gamepad",
            "bt",
            connected,
        );
        device.id = "bt-bthle-xbox".to_string();
        device.vidpid = "045E:0B13".to_string();
        device.battery = battery;
        device.protocol = "hid-battery".to_string();
        device
    }

    #[test]
    fn wireless_xinput_pad_is_an_estimated_gamepad_not_a_precise_percentage() {
        let pads = vec![pad(0, 0x045E, 0x0B12, BATTERY_TYPE_ALKALINE, 1)];
        let found = xinput_candidates(&pads, &[]);
        assert_eq!(found.len(), 1);
        let device = &found[0];
        assert_eq!(device.kind, "gamepad");
        assert_eq!(device.conn, "rf");
        assert_eq!(device.battery, Some(30));
        assert_eq!(device.trust, "estimated", "tiers are estimates");
        assert_eq!(device.charge_flag, None);
        assert!(device.connected);
        assert_eq!(device.name_zh, "Xbox 无线手柄");
        assert_eq!(device.name_en, "Xbox Wireless Controller");
        assert_eq!(device.vidpid, "045E:0B12");
        assert_eq!(device.id, "xinput-045e-0b12-slot0");
        assert!(device.note.contains("estimate"));
        // The whole tier table; the empty tier stays 5%, never a forbidden 0%.
        for (level, percent) in [(0u8, 5), (1, 30), (2, 65), (3, 100)] {
            let out = xinput_candidates(
                &[pad(1, 0x045E, 0x0B20, BATTERY_TYPE_NIMH, level)],
                &[],
            );
            assert_eq!(out[0].battery, Some(percent));
            assert_eq!(out[0].trust, "estimated");
            assert_ne!(out[0].battery, Some(0));
        }
    }

    #[test]
    fn wired_and_unknown_xinput_pads_stay_visible_without_a_percentage() {
        let pads = vec![
            pad(0, 0x045E, 0x0B00, BATTERY_TYPE_WIRED, 0),
            pad(2, 0x045E, 0x0BEA, BATTERY_TYPE_UNKNOWN, 0),
            pad(3, 0x045E, 0x0B22, BATTERY_TYPE_ALKALINE, 9),
        ];
        let found = xinput_candidates(&pads, &[]);
        assert_eq!(found.len(), 3, "a pad without a level must not disappear");
        for device in &found {
            assert_eq!(device.battery, None);
            assert_eq!(device.trust, "documented");
            assert!(device.connected, "connected with an unknown level, not asleep");
            assert_eq!(device.kind, "gamepad");
        }
        assert_eq!(found[0].conn, "usb");
        assert_eq!(found[0].id, "xinput-045e-0b00-slot0");
        assert_eq!(found[1].conn, "rf");
        assert_eq!(found[2].conn, "rf");
    }

    #[test]
    fn a_bluetooth_xbox_percentage_wins_over_one_xinput_wireless_tier() {
        let existing = vec![bluetooth_xbox(Some(88), true)];
        let pads = vec![
            pad(0, 0x045E, 0x0B12, BATTERY_TYPE_ALKALINE, 1),
            pad(1, 0x045E, 0x0B12, BATTERY_TYPE_ALKALINE, 3),
        ];
        let found = xinput_candidates(&pads, &existing);
        assert_eq!(found.len(), 1, "the first tier is absorbed by the Bluetooth row");
        assert_eq!(found[0].id, "xinput-045e-0b12-slot1", "lowest slot absorbs first");
        assert_eq!(found[0].battery, Some(100));
    }

    #[test]
    fn bluetooth_without_a_percentage_or_a_non_xbox_pad_does_not_absorb_xinput() {
        let pads = vec![pad(0, 0x045E, 0x0B12, BATTERY_TYPE_ALKALINE, 2)];
        // Paired/connected over Bluetooth, but Windows has no percentage: the tier stays.
        let no_level = vec![bluetooth_xbox(None, true)];
        let found = xinput_candidates(&pads, &no_level);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].battery, Some(65));
        // A Bluetooth non-Xbox gamepad with a level does not absorb an Xbox tier.
        let mut other = bluetooth_xbox(Some(80), true);
        other.vidpid = "37D7:1002".to_string();
        other.name_en = "FlyDigi BS2 Pro".to_string();
        other.name_zh = "飞智 BS2 Pro".to_string();
        other.product = "FlyDigi BS2 Pro".to_string();
        assert_eq!(xinput_candidates(&pads, &[other]).len(), 1);
        // A disconnected Bluetooth row with a stale percentage does not count.
        let offline = vec![bluetooth_xbox(Some(88), false)];
        assert_eq!(xinput_candidates(&pads, &offline).len(), 1);
    }

    #[test]
    fn wired_xinput_stays_when_a_bluetooth_xbox_percentage_exists() {
        let existing = vec![bluetooth_xbox(Some(88), true)];
        let pads = vec![pad(1, 0x045E, 0x0B00, BATTERY_TYPE_WIRED, 0)];
        let found = xinput_candidates(&pads, &existing);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].conn, "usb");
        assert_eq!(found[0].battery, None);
    }

    #[test]
    fn third_party_xinput_pads_stay_visible_and_precise_hid_readers_win() {
        let third = vec![pad(0, 0x2DC8, 0x310B, BATTERY_TYPE_ALKALINE, 2)];
        let found = xinput_candidates(&third, &[]);
        assert_eq!(found.len(), 1, "third-party XInput pad stays listed");
        assert_eq!(found[0].name_en, "8BitDo Controller");
        assert_eq!(found[0].battery, Some(65));
        let pads = vec![pad(0, 0x045E, 0x0B12, BATTERY_TYPE_ALKALINE, 2)];
        let mut precise = candidate(
            "Xbox 无线手柄",
            "Xbox Wireless Controller",
            "gamepad",
            "usb",
            true,
        );
        precise.battery = Some(72);
        precise.vidpid = "045E:0B12".to_string();
        assert!(xinput_candidates(&pads, &[precise.clone()]).is_empty());
        precise.battery = None;
        assert_eq!(xinput_candidates(&pads, &[precise]).len(), 1);
    }

    #[test]
    fn a_bluetooth_xbox_without_a_level_and_an_xinput_tier_resolve_to_one_row() {
        let existing = vec![bluetooth_xbox(None, true)];
        let pads = vec![pad(0, 0x045E, 0x0B13, BATTERY_TYPE_ALKALINE, 2)];
        let mut all = existing.clone();
        all.extend(xinput_candidates(&pads, &existing));
        assert_eq!(all.len(), 2);
        let merged = merge_transports(all);
        assert_eq!(merged.len(), 1, "one physical pad is one row");
        assert_eq!(merged[0].battery, Some(65));
        assert_eq!(merged[0].trust, "estimated");
        assert_eq!(merged[0].conn, "rf");
    }

    #[test]
    fn xbox_pids_are_localized_without_a_product_name() {
        for pid in ["0B12", "0B13", "0B20", "0B22", "0BEA"] {
            let vidpid = format!("045E:{pid}");
            assert_eq!(
                bt_localized(&vidpid, ""),
                Some(("Xbox 无线手柄", "Xbox Wireless Controller", "gamepad")),
                "{vidpid}"
            );
        }
    }
    fn steelseries_info(pid: u16, page: u16, usage: u16, path: &str) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: path.to_string(),
            key: path.to_string(),
            vid: 0x1038,
            pid,
            product: String::new(),
            usage_page: page,
            usage,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            ..Default::default()
        }
    }

    #[test]
    fn steelseries_failed_query_keeps_the_recognised_row_with_no_level() {
        let info = steelseries_info(0x1644, 0xFFC0, 0x0001, "hid#vid_1038&pid_1644&mi_03&col01#a");
        let row = vov_core::protocols::steelseries::row_for(0x1038, 0x1644, 0xFFC0, 0x0001, Some(3))
            .expect("apex row");
        let (ok, error_line) = steelseries_candidate_from(
            &info,
            row,
            Ok(Reading::new(75, Some(false), "level 75")),
            false,
        );
        assert!(error_line.is_none());
        assert_eq!(ok.id, "hid-1038-1644-ffc0-1");
        assert_eq!(ok.vidpid, "1038:1644");
        assert_eq!(ok.protocol, "steelseries");
        assert_eq!(ok.kind, "keyboard");
        assert_eq!(ok.conn, "rf");
        assert_eq!(ok.name_en, "SteelSeries Apex Pro TKL 2.4G");
        assert_eq!(ok.battery, Some(75));
        assert_eq!(ok.charge_flag, Some(false));
        assert!(ok.connected);
        assert!(ok.sampled_at_ms.is_some());

        let (failed, error_line) = steelseries_candidate_from(
            &info,
            row,
            Err("E_STEELSERIES: device reports not linked".to_string()),
            false,
        );
        assert_eq!(failed.id, ok.id, "the same row survives a failed query");
        assert_eq!(failed.battery, None, "a failed query is never 0%");
        assert_eq!(failed.charge_flag, None);
        assert!(failed.connected, "the HID collection is present, so the row stays visible");
        assert_eq!(failed.sampled_at_ms, None);
        assert!(failed.note.contains("recognised") && failed.note.contains("did not answer"));
        let line = error_line.expect("failure is reported in scan errors");
        assert!(line.starts_with("steelseries ") && line.contains("1644"));

        // A wildcard row proven only by its header keeps the model name and "—".
        let info = steelseries_info(0xFFFF, 0xFFC0, 0x0001, "hid#vid_1038&pid_ffff&mi_03&col01#b");
        let row =
            vov_core::protocols::steelseries::wildcard_rows_for(0x1038, 0xFFFF, 0xFFC0, 0x0001, Some(3))
                .into_iter()
                .next()
                .expect("nova7 wildcard row");
        let (failed, error_line) = steelseries_candidate_from(
            &info,
            row,
            Err("E_STEELSERIES: no battery level: SteelSeries NOVA7 link byte 0x02 is not 0x03".to_string()),
            true,
        );
        assert_eq!(failed.name_en, "SteelSeries Arctis Nova 7");
        assert_eq!(failed.kind, "headset");
        assert_eq!(failed.battery, None);
        assert!(failed.connected);
        assert!(failed.note.contains("recognised from its reply"));
        assert!(error_line.expect("error line").starts_with("steelseries wildcard "));
    }

    #[test]
    fn xiberia_audio_names_distinguish_shared_pid_models() {
        assert_eq!(
            xiberia_audio_names("4801", "XIBERIA K03S", "K02BS"),
            ("西伯利亚 K02BS".to_string(), "XIBERIA K02BS".to_string())
        );
        assert_eq!(xiberia_audio_names("4801", "XIBERIA K03S", "XIBERIA WG500S").0, "西伯利亚 WG500S");
        assert_eq!(xiberia_audio_names("4801", "XIBERIA K03S", "K01S").0, "西伯利亚 K01S");
        assert_eq!(xiberia_audio_names("4801", "XIBERIA K03S", "S21GS").0, "西伯利亚 S21GS");
        assert_eq!(
            xiberia_audio_names("C001", "XIBERIA K03S Wireless 7.1", "K02S PRO"),
            ("西伯利亚 K02S Pro".to_string(), "XIBERIA K02S Pro".to_string())
        );
        assert_eq!(
            xiberia_audio_names("C001", "XIBERIA K03S Wireless 7.1", "XIBERIA S21 Wireless 7.1"),
            ("西伯利亚 S21".to_string(), "XIBERIA S21".to_string())
        );
        assert_eq!(
            xiberia_audio_names("C001", "XIBERIA K03S Wireless 7.1", "K05S"),
            ("西伯利亚 K05S".to_string(), "XIBERIA K05S".to_string())
        );
        assert_eq!(xiberia_audio_names("F002", "XIBERIA K06S", "XIBERIA K06S Wireless").0, "西伯利亚 K06S");
        assert_eq!(xiberia_audio_names("F001", "XIBERIA T10", "XIBERIA T10 Wireless").0, "西伯利亚 T10");
        // Non-XIBERIA rows keep their family name in both languages.
        assert_eq!(
            xiberia_audio_names("6011", "MCHOSE V9 Pro 2", "MCHOSE V9 Pro 2"),
            ("MCHOSE V9 Pro 2".to_string(), "MCHOSE V9 Pro 2".to_string())
        );
    }
}
