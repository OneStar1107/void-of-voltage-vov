//! M6: the real readers, wired to the app.
//!
//! A *scan* is read-only and never touches the device table: it lists what is
//! attached and what each protocol answered. A *refresh* folds those answers into
//! the rows the table already owns. The *wizard* is the only path that adds a row,
//! because adding a device is a user decision, not a side effect.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use vov_core::protocols::{self, asus_omni, crociris_x7, hidpp, xiberia, Step};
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
    ("hecate", "edifier"),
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
    ("alienware", "alienware"),
    ("vxe", "atk"),
    ("atk", "atk"),
    ("kzzi", "kzzi"),
    ("vgn", "vgn"),
    ("hexcore", "hexcore"),
    ("ajazz", "ajazz"),
    ("niz", "niz"),
    ("realforce", "realforce"),
    ("hhkb", "hhkb"),
    ("wooting", "wooting"),
    ("finalmouse", "finalmouse"),
    ("xtrfy", "xtrfy"),
    ("mionix", "mionix"),
    ("qpad", "qpad"),
    ("jelly key", "jellykey"),
    ("qwertykeys", "qwertykeys"),
    ("qwerty keys", "qwertykeys"),
    ("qianxingzhe", "qianxingzhe"),
    ("percent studio", "percent"),
    ("zirnex", "zirnex"),
    ("fl-esports", "fl"),
    ("fl esports", "fl"),
    ("raijintek", "raijintek"),
    ("newmen", "newmen"),
    ("mobapad", "mobapad"),
    ("gulikit", "gulikit"),
    ("somic", "somic"),
    ("beyerdynamic", "beyerdynamic"),
    ("moondrop", "moondrop"),
    ("edifier", "edifier"),
    ("epos", "epos"),
    ("poly", "poly"),
    ("plantronics", "poly"),
    ("nacon", "nacon"),
    ("powera", "powera"),
    ("scuf", "scuf"),
    ("hori", "hori"),
    ("xiberia", "siberia"),
    ("crociris", "siberia"),
    ("8bitdo", "8bitdo"),
    ("8bit do", "8bitdo"),
    ("gamesir", "gamesir"),
    ("flydigi", "flydigi"),
    ("betop", "betop"),
    ("zhidong", "zhidong"),
    ("yihu", "yihu"),
    ("达尔优", "dareu"),
    ("迈从", "mchose"),
    ("珂芝", "kzzi"),
    ("前行者", "qianxingzhe"),
    ("狼途", "langtu"),
    ("机械师", "machenike"),
    ("达尔摩鲨", "darmoshark"),
    ("腹灵", "fl"),
    ("雷柏", "rapoo"),
    ("双飞燕", "a4tech"),
    ("血手幽灵", "bloody"),
    ("西伯利亚", "siberia"),
    ("水月雨", "moondrop"),
    ("漫步者", "edifier"),
    ("硕美科", "somic"),
    ("北通", "betop"),
    ("飞智", "flydigi"),
    ("盖世小鸡", "gamesir"),
    ("致动", "zhidong"),
    ("谷粒", "gulikit"),
    ("八位堂", "8bitdo"),
    ("魔派", "mobapad"),
    ("怒喵", "angrymiao"),
    ("外星人", "alienware"),
    ("赛睿", "steelseries"),
    ("海盗船", "corsair"),
    ("罗技", "logitech"),
    ("雷蛇", "razer"),
    ("樱桃", "cherry"),
    ("卓威", "zowie"),
    ("冰豹", "roccat"),
    // Newer protocol families and consumer audio names. Model families sit
    // before short brand fragments, and the whole block stays after the
    // original table so a shared product string keeps its existing precedence.
    ("attack shark", "attackshark"),
    ("attackshark", "attackshark"),
    ("g-wolves", "gwolves"),
    ("gwolves", "gwolves"),
    ("endgame gear", "endgamegear"),
    ("endgamegear", "endgamegear"),
    ("1stplayer", "firstplayer"),
    ("firstplayer", "firstplayer"),
    ("rose technics", "rose"),
    ("rose first angel", "rose"),
    ("弱水时砂", "rose"),
    ("airpods", "apple"),
    ("powerbeats", "beats"),
    ("beats", "beats"),
    ("apple", "apple"),
    ("cloud ii", "hyperx"),
    ("cloud iii", "hyperx"),
    ("cloud alpha", "hyperx"),
    ("cloud flight", "hyperx"),
    ("pulsefire", "hyperx"),
    ("hp ", "hp"),
    ("hewlett", "hp"),
    ("惠普", "hp"),
    ("aula", "aula"),
    ("狼蛛", "aula"),
    ("evision", "evision"),
    ("skn", "skn"),
    ("京造", "jingzao"),
    ("jingzao", "jingzao"),
    ("jamesdonkey", "jamesdonkey"),
    ("贱驴", "jamesdonkey"),
    ("misiom", "misiom"),
    ("觅声", "misiom"),
    ("pmo ", "pmo"),
    ("wobkey", "wob"),
    ("wob ", "wob"),
    ("rainy75", "wob"),
    ("zen65", "wob"),
    ("ticktype", "ticktype"),
    ("塔塔次方", "ticktype"),
    ("evo80", "ticktype"),
    ("evo75", "ticktype"),
    ("evo 80", "ticktype"),
    ("evo 75", "ticktype"),
    ("glorious", "glorious"),
    ("thunderobot", "thunderobot"),
    ("雷神", "thunderobot"),
    ("kysona", "kysona"),
    ("chimera v2", "kysona"),
    ("scyrox", "scyrox"),
    ("赛洛斯", "scyrox"),
    ("angry miao", "angrymiao"),
    ("am infinity", "angrymiao"),
    ("vk m", "valkyrie"),
    ("shanwan", "shanwan"),
    ("shan wan", "shanwan"),
    ("山湾", "shanwan"),
    ("山弯", "shanwan"),
    ("eweadn", "qianxingzhe"),
    ("metapanda", "metapanda"),
    ("jabra", "jabra"),
    ("捷波朗", "jabra"),
    ("skullcandy", "skullcandy"),
    ("jbl", "jbl"),
    ("akg", "akg"),
    ("audeze", "audeze"),
    ("lenovo", "lenovo"),
    ("联想", "lenovo"),
    ("legion", "lenovo"),
    ("xiaomi", "xiaomi"),
    ("小米", "xiaomi"),
    ("aigo", "aigo"),
    ("爱国者", "aigo"),
    ("lofree", "lofree"),
    ("洛斐", "lofree"),
    ("akko", "akko"),
    ("艾酷", "akko"),
    ("monsgeek", "monsgeek"),
    ("魔极客", "monsgeek"),
    ("lamzu", "lamzu"),
    ("兰族", "lamzu"),
    ("wlmouse", "wlmouse"),
    ("影魔", "wlmouse"),
    ("nzxt", "nzxt"),
    ("redragon", "redragon"),
    ("红龙", "redragon"),
    ("inphic", "inphic"),
    ("英菲克", "inphic"),
    ("i-rocks", "irocks"),
    ("irocks", "irocks"),
    ("艾芮克", "irocks"),
    ("valkyrie", "valkyrie"),
    ("瓦尔基里", "valkyrie"),
    ("colorful", "colorful"),
    ("七彩虹", "colorful"),
    ("ganss", "ganss"),
    ("高斯", "ganss"),
    ("xinmeng", "xinmeng"),
    ("新盟", "xinmeng"),
    ("weikav", "weikav"),
    ("维咖", "weikav"),
    ("monka", "monka"),
    ("魔咖", "monka"),
    ("首席玩家", "firstplayer"),
    ("durgod", "durgod"),
    ("杜伽", "durgod"),
    ("nuphy", "nuphy"),
    ("royalaxe", "royalaxe"),
    ("御斧", "royalaxe"),
    ("togar", "togar"),
    ("图阁", "togar"),
    ("waizowl", "waizowl"),
    ("唯硕", "waizowl"),
    ("leobog", "leobog"),
    ("凌豹", "leobog"),
    ("fantech", "fantech"),
    ("zebronics", "zebronics"),
    ("vaxee", "vaxee"),
    ("zygen", "zygen"),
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
    ("373B", "atk"),
    // 3537 is GameSir's vendor id; the one VXE R1 exception is pinned in
    // BRAND_PIDS below so it does not turn every GameSir name into ATK.
    ("3537", "gamesir"),
    ("391D", "vgn"),
    ("9981", "vgn"),
    ("3837", "mchose"),
    ("41E4", "mchose"),
    ("5253", "mchose"),
    ("291D", "mchose"),
    ("2023", "mchose"),
    ("260D", "dareu"),
    ("369B", "machenike"),
    ("362D", "darmoshark"),
    ("3434", "keychron"),
    ("35D8", "moondrop"),
    ("3869", "iqunix"),
    ("1377", "sennheiser"),
    ("0300", "ajazz"),
    ("2D99", "edifier"),
    // HECATE is Edifier's gaming brand; its dongles/cables report under 35BB.
    ("35BB", "edifier"),
    ("10F5", "turtlebeach"),
    ("3710", "pulsar"),
    ("25A7", "pulsar"),
    ("361D", "finalmouse"),
    ("24AE", "rapoo"),
    ("2E3C", "rapoo"),
    ("1956", "bloody"),
    ("413C", "alienware"),
    ("20BC", "betop"),
    ("2DC8", "8bitdo"),
    ("38B1", "ikf"),
    ("0D8C", "ikf"),
    ("20F8", "ikf"),
    ("4C4A", "ikf"),
    ("10D6", "siberia"),
    ("004C", "apple"),
    ("0B0E", "jabra"),
    ("34F0", "skullcandy"),
    ("3329", "audeze"),
    ("17EF", "lenovo"),
    ("2717", "xiaomi"),
    ("388D", "lofree"),
    ("37B0", "lamzu"),
    ("36A7", "wlmouse"),
    ("33E4", "gwolves"),
    ("3367", "endgamegear"),
    ("1E71", "nzxt"),
    ("14A5", "irocks"),
    ("3973", "thunderobot"),
    ("38FF", "rose"),
    ("39A5", "misiom"),
    ("3206", "misiom"),
    ("3A95", "misiom"),
    ("34B7", "jamesdonkey"),
    ("2563", "shanwan"),
    ("25F0", "shanwan"),
];

/// Exact vendor/product pairs whose shared vendor id cannot identify the brand
/// on its own. Checked after the product-name table and before the vendor table.
const BRAND_PIDS: &[(&str, &str)] = &[
    // VXE R1 Wireless uses the same 3537 vendor id as GameSir controllers.
    ("3537:2106", "atk"),
    // 362D is shared by SKN, 京造 and Darmoshark; these rows come from the
    // SKN Ultra-Link table and keep a generic receiver string on the right mark.
    ("362D:D028", "skn"),
    ("362D:D101", "skn"),
    ("362D:1313", "skn"),
    ("362D:1329", "skn"),
    ("362D:132B", "skn"),
    ("362D:D107", "jingzao"),
];

fn brand_for(vidpid: &str, product: &str) -> String {
    let lower = product.to_ascii_lowercase();
    for (needle, brand) in BRAND_NAMES {
        if lower.contains(needle) {
            return (*brand).to_string();
        }
    }
    let pair = vidpid.to_ascii_uppercase();
    for (known, brand) in BRAND_PIDS {
        if pair == *known {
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

/// Brand for one discovered endpoint. The endpoint's own product string wins;
/// when it names no brand, the localized model row supplies a second chance
/// (receivers often expose only a generic name while the protocol resolved the
/// actual model). The fallback never overrides a brand the product named.
fn candidate_brand(candidate: &vov_hid::scan::Candidate) -> String {
    let brand = brand_for(&candidate.vidpid, &candidate.product);
    if brand != "unknown" {
        return brand;
    }
    brand_for(&candidate.vidpid, &candidate.name_en)
}

/// Localized display name for a row created by the wizard. The model names
/// resolved by discovery are kept; the raw product string is only the fallback
/// for endpoints whose scan had no localized name.
fn candidate_names(candidate: &vov_hid::scan::Candidate) -> LocalizedText {
    let fallback = candidate.product.trim();
    let zh = candidate.name_zh.trim();
    let en = candidate.name_en.trim();
    LocalizedText {
        zh: if zh.is_empty() {
            fallback.to_string()
        } else {
            candidate.name_zh.clone()
        },
        en: if en.is_empty() {
            fallback.to_string()
        } else {
            candidate.name_en.clone()
        },
    }
}

/// Display/log label only; never used for logic (capabilities live in the sampler).
const ASUS_PROVIDER: &str = "ASUS Omni · report 0x02 / 0x03";

fn provider_label(protocol: &str) -> String {
    match protocol {
        asus_omni::ID => ASUS_PROVIDER.to_string(),
        vov_core::protocols::asus_rog::ID => {
            "ASUS ROG · 65-byte 00 12 01 output query".to_string()
        }
        vov_core::protocols::asus_rog_audio::ID => {
            "ASUS ROG · headset CC 12 07 / Strix Go feature read-only query".to_string()
        }
        vov_core::protocols::asus_rog_mouse::ID => {
            "ASUS ROG · mouse 00/03 12 07 read-only query".to_string()
        }
        hidpp::ID => "Logitech HID++ 2.0".to_string(),
        "hidpp-unread" => "Logitech HID++ · 已识别，读取失败".to_string(),
        "logitech-centurion" => "Logitech Centurion · FFA0 bridge 0x0104".to_string(),
        "logitech-centurion-unread" => "Logitech Centurion · 已识别，读取失败".to_string(),
        xiberia::ID => "XIBERIA T7 · 55 10 01 query".to_string(),
        crociris_x7::ID => "XIBERIA X7 · AA 12 battery query".to_string(),
        "compx" => "Compx · 17-byte 08 04 query".to_string(),
        vov_core::protocols::yjx_mouse::ID => "YJX · 55 30 → AA 30 battery query".to_string(),
        "dareu-jm" => "Dareu Jm · 17-byte 08 03 → 08 04".to_string(),
        "hid-strength" => "HID · Battery Strength 0x0020".to_string(),
        "xinput" => "XInput 1.4 · 档位估算 5/30/65/100%（非实测百分比）".to_string(),
        "evision-kb" => "EVision / CHERRY · power_info 0x1A".to_string(),
        "airoha-race" => "Airoha RACE · GET_BATTERY 0x30CF".to_string(),
        "mchose-audio" => "Headset · 55 65 / 55 AA status".to_string(),
        "hecate-headset" => "HECATE · 0xFF02:0002 report D0/E0".to_string(),
        "xiberia-k02bs" => "XIBERIA K02BS · 2.4G 无电量通道（蓝牙走系统电池）".to_string(),
        "flydigi-v1" => "Flydigi V1 · 05 EC telemetry".to_string(),
        "sinowealth" => "Sinowealth · 65-byte feature".to_string(),
        "evo-keyboard" => "TickType EVO · 33-byte receiver query".to_string(),
        "hyperx" => "HyperX · simple status query".to_string(),
        "hyperx-alpha-wireless" => "HyperX Cloud Alpha Wireless · FF43 link-checked status".to_string(),
        "hyperx-flight" => "HyperX Cloud Flight · 21 FF 05 电压估算".to_string(),
        "hyperx-cloud3s" => "HyperX Cloud III S · 01C0 64-byte Report 0x0C".to_string(),
        "hyperx-haste1" => "HyperX Pulsefire Haste Wireless · FF00 51 00 status".to_string(),
        "hyperx-flight2" => "HyperX Cloud Flight 2 · FF90 passive (read-only)".to_string(),
        "corsair-bragi" => "Corsair Bragi · 65-byte GET 0x02 / 0x0F".to_string(),
        "corsair-headset-v2" => "Corsair Headset V2 · Bragi GET 0x0F / 0x10".to_string(),
        "corsair-void-elite" => "Corsair Void family · FFC5 C9 64 status".to_string(),
        "corsair-legacy-nxp" => "Corsair Legacy NXP · 64-byte 0E 50 read".to_string(),
        "aula-hfd" => "AULA · HFD AA10 / Sonix 20 01 / F99 MAX".to_string(),
        "aula-by" => "AULA BY · Report 0x13 20-byte".to_string(),
        "atk-nano" => "ATK / VXE · 0xFF05 V2".to_string(),
        "atk-holtek" => "ATK Holtek · FF10 GET_CONFIG 0x82".to_string(),
        "atk-nearlink" => "ATK NearLink · FFB2 power_info 0x1A".to_string(),
        "atk-hfd" => "ATK HFD · FF60 02 96 24".to_string(),
        "atk-hechi" => "ATK HECHI · FFA0 report 0x0B".to_string(),
        "atk-mouseinfo" => "ATK MouseInfo · FFA0/FF88 getMouseInfo 0x13".to_string(),
        "atk-n9" => "ATK N9 V2 耳机 · FF90 55 65 01".to_string(),
        "skn-ultralink" => "SKN Ultra-Link · B3 06".to_string(),
        "vgn-kc2" => "VGN kc2 · B3 06".to_string(),
        "mchose-glw" => "MCHOSE · G87 V2 GLW config".to_string(),
        "mchose-qhw" => "MCHOSE · QHW Report 0x4D battery query".to_string(),
        "mchose-glw-func" => "MCHOSE · GLW func config 05 (G75 V2 / K99 V3)".to_string(),
        "mchose-k87s" => "MCHOSE · K87S GLW active profile (10% bands)".to_string(),
        "mchose-a7-v3" => "MCHOSE A7 V3 · V3 8K Report 0x4D power query".to_string(),
        "mchose-v2-mouse" => "MCHOSE A7/M7/L7 · V2 Feature 0x11 inverted status".to_string(),
        "vgn-dragonfly3" => "VGN Dragonfly 3 · 55 30 battery query".to_string(),
        "razer-90b" => "Razer · 90-byte feature report".to_string(),
        "razer-pa" => "Razer 耳机 · PA 64-byte output query".to_string(),
        "razer-bsv2" => "Razer BlackShark V2 Pro (2020) · 0xFF feature report".to_string(),
        "steelseries" => "SteelSeries · 2.4G output status (single / two-step)".to_string(),
        "rapoo" => "Rapoo · 24AE 被动接收（不发送命令）".to_string(),
        "sony-inzone" => "Sony INZONE · HCI 64-byte Report 0x02".to_string(),
        "shanwan" => "ShanWan 手柄 · 仅识别（无公开电量协议）".to_string(),
        "sony-gamepad" => "Sony DualSense / DualShock · 被动输入报告（不发送命令）".to_string(),
        vov_core::protocols::apple_ble::ID => "Apple Continuity · passive BLE proximity (10% steps)".to_string(),
        "eightbitdo" => "8BitDo Ultimate · D-Input 被动 / 310B 只读查询".to_string(),
        other if other.starts_with("adapter:") => {
            format!("适配规则 · {}", &other["adapter:".len()..])
        }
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
    // Sony INZONE Buds emits three rows (left / right / case) from one
    // receiver vidpid, all with kind "headset". Only their own id identifies
    // a unit; the vidpid+kind and model-key fallbacks below would otherwise
    // fold right and case into whichever row was inserted first.
    if candidate.protocol == vov_core::protocols::sony_inzone::ID
        && candidate.id.split('-').count() > 5
    {
        return None;
    }
    // Apple Continuity components and multi-characteristic Bluetooth battery
    // rows are separate physical units; never borrow another unit's row.
    if candidate.protocol == vov_core::protocols::apple_ble::ID
        || (candidate.id.starts_with("bt-") && candidate.id.contains("-part"))
    {
        return None;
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
    if let Some(id) = fallback {
        return Some(id);
    }
    // Same logical model on another transport (wired / receiver / Bluetooth).
    // Reuse the one existing row so switching links keeps the id and the first
    // scan seeing only one endpoint does not create a second row later. Only
    // adopt when it is the only row of that model and kind: two same-model
    // devices must stay two.
    let model = candidate.logical_model_key();
    let mut same_model = store.devices().iter().filter(|device| {
        device.device_type == candidate.kind
            && vov_hid::scan::model_key_of(&device.device_type, &device.name.zh, &device.name.en)
                == model
    });
    let id = same_model.next()?.id.clone();
    if same_model.next().is_some() {
        return None;
    }
    Some(id)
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

/// Turn one discovery candidate into the single sampling contract. The scan's
/// own acquisition timestamp is preserved (a startup prefetch may land 20 s later).
fn candidate_sample(
    candidate: &vov_hid::scan::Candidate,
    transport: vov_core::Transport,
    provider: &str,
) -> vov_core::sampling::Sample {
    use vov_core::sampling::Sample;
    let polled = candidate
        .sampled_at_ms
        .unwrap_or_else(|| vov_core::rules::now_millis().max(0) as u64);
    if !candidate.connected {
        let sample = Sample::miss(polled, transport, &candidate.trust, provider);
        return if candidate.conn == "bt" { sample.unreachable() } else { sample };
    }
    if candidate.battery.is_some() || candidate.charge_flag.is_some() {
        let battery = candidate.battery.map(|value| value.clamp(0, 100) as u8);
        return Sample::verdict(
            battery,
            candidate.charge_flag,
            polled,
            polled,
            transport,
            &candidate.trust,
            provider,
        );
    }
    Sample::alive(polled, polled, transport, &candidate.trust, provider)
}

fn transport_of(candidate: &vov_hid::scan::Candidate) -> vov_core::Transport {
    vov_core::Transport::from_conn(&candidate.conn, true)
}

/// A row the orphan sweep must leave alone: hidden rows, rows without a vidpid,
/// and rows whose "estimated" level is the wizard's runtime estimate rather than
/// a reader's sample. A reader estimate (XInput's four battery tiers) carries a
/// measurement timestamp; the wizard's estimate clears it (battery_at == 0), so
/// it is still swept offline when the pad disappears.
fn sweep_exempt(device: &Device) -> bool {
    device.hidden
        || device.vidpid.is_empty()
        || (device.trust == "estimated" && device.battery_at == 0)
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
            brand: candidate_brand(&candidate),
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
                name: candidate_names(&candidate),
                brand: candidate_brand(&candidate),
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
                wired_only: false,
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
                sleep_since: 0,
                sleep_last_ms: 0,
                sleep_last_drop: 0,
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

/// One watcher for things a full scan is too slow to see: charge-bit changes,
/// sleepers that need an immediate re-read, and T7's cable/dock transition.
/// Targets are rebuilt from the snapshot on every pass; poll results go through
/// `StateStore::apply_sample` only — this loop never writes device state itself.
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Generation counter + condvar: Raw Input nudges the watcher out of its idle
/// wait immediately, so a sleeping BLE device is re-read on the first input
/// instead of on a fixed timer. No polling happens while every row is asleep.
static WAKE_GENERATION: Mutex<u64> = Mutex::new(0);
static WAKE_CONDVAR: Condvar = Condvar::new();

pub fn notify_activity() {
    if let Ok(mut generation) = WAKE_GENERATION.lock() {
        *generation = generation.wrapping_add(1);
        WAKE_CONDVAR.notify_all();
    }
}

fn wait_for_activity_or_timeout(seen: &mut u64, ms: u64) {
    let Ok(guard) = WAKE_GENERATION.lock() else {
        std::thread::sleep(Duration::from_millis(ms));
        return;
    };
    if *guard != *seen {
        *seen = *guard;
        return;
    }
    if let Ok((guard, _)) = WAKE_CONDVAR.wait_timeout(guard, Duration::from_millis(ms)) {
        *seen = *guard;
    }
}

const CHARGE_GRACE_MS: u64 = 90_000;
const CHARGE_TICK_MS: u64 = 60_000;
/// Charge-state probe cadence. Reading a HID channel is work on the device and
/// on this process, so an idle charger-capable row is only checked every 15 s;
/// a row the owner is actually using gets 2 s, and one that is really on power
/// gets 1 s. Raw Input wakes the loop immediately, so first-touch response does
/// not depend on these values.
const CHARGE_POLL_FAST_MS: u64 = 2_000;
const CHARGE_POLL_SLOW_MS: u64 = 15_000;
const INPUT_MS: u64 = 10_000;
/// Window within which a real input event on a device counts as "in use".
const ACTIVITY_WINDOW_MS: u64 = 5_000;
/// Minimum spacing between forced targeted re-reads while a device is in use.
const ACTIVITY_REREAD_MS: u64 = 500;

/// The few fields one pass needs from a row; capabilities come from the adapter
/// descriptor, never from provider display strings or id fragments.
struct WatchedRow {
    id: String,
    provider: String,
    caps: vov_hid::sampler::Capabilities,
    vidpid: String,
    conn: String,
    device_type: String,
    asleep: bool,
    connecting: bool,
}

/// vidpid → 蓝牙地址，缓存 30 秒；按**显示名**匹配，因为合并后的行保留了接收器的
/// vidpid，而蓝牙节点是另一组 VID/PID。`bt_localized` 负责名字规范化。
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
            let normalized = vov_hid::scan::bt_localized(&vidpid, &node.name)
                .map(|(zh, _, _)| zh.to_string())
                .unwrap_or_else(|| node.name.clone());
            map.insert(normalized, address);
        }
        let summary: Vec<String> = map
            .iter()
            .map(|(name, address)| format!("{name}=0x{address:012X}"))
            .collect();
        edge_log(&format!("bt-address {}", summary.join(", ")));
        *guard = Some((Instant::now(), map));
    }
    guard.as_ref().and_then(|(_, map)| map.get(name_zh).copied())
}

/// Fold one polled Sample through the unified state entry and log power edges.
fn apply_watched(app: &AppHandle, id: &str, provider: &str, sample: &vov_core::sampling::Sample) -> Option<vov_core::Applied> {
    let at = vov_core::rules::now_millis().max(0) as u64;
    let state = app.state::<AppState>();
    let applied = state
        .store
        .lock()
        .ok()
        .and_then(|mut store| store.apply_sample(id, sample, at).ok());
    if let Some(item) = &applied {
        if power_edge(item.previous_power, item.power) {
            edge_log(&format!(
                "id={id} edge={:?}->{:?} status={:?} level={:?} charge={:?} provider={provider}",
                item.previous_power,
                item.power,
                sample.status,
                sample.battery,
                sample.charge
            ));
        }
    }
    applied
}

/// Periodic lightweight refresh used by the refresh timer.
///
/// It re-reads the rows VOV already knows through the sampler's direct routes
/// instead of enumerating every HID collection and walking every vendor
/// protocol again. With `refreshMin = 1` the old path ran a full ~650 ms scan
/// each minute; that spike was the 0.7 %-1.1 % the owner saw in Task Manager.
/// A full discovery still runs on start-up, on a manual refresh, and on device
/// / power events.
pub fn refresh_tick(app: &AppHandle) -> CmdResult<()> {
    let started = std::time::Instant::now();
    let mut sampler = vov_hid::sampler::Sampler::new();
    let mut rows: Vec<(String, String)> = Vec::new();
    {
        let state = app.state::<AppState>();
        let Ok(store) = state.store.lock() else {
            return Err("E_STATE_LOCK: state lock poisoned".to_string());
        };
        let Ok(snapshot) = store.snapshot() else {
            return Err("E_SNAPSHOT: cannot read state".to_string());
        };
        for view in &snapshot.devices {
            if view.device.trust == "estimated" || view.device.hidden || view.device.asleep {
                continue;
            }
            let caps = vov_hid::sampler::capabilities_for(&view.device);
            let address = if caps.bluetooth_gatt {
                bluetooth_address(&view.device.name.zh)
            } else {
                None
            };
            sampler.upsert(vov_hid::sampler::Route::from_device(&view.device, address));
            rows.push((view.device.id.clone(), view.device.provider.clone()));
        }
    }
    let mut read = 0usize;
    let mut changed_any = false;
    for (id, provider) in &rows {
        let Some(sample) = sampler.poll(id, vov_hid::sampler::PollMode::Normal) else {
            continue;
        };
        read += 1;
        if let Some(applied) = apply_watched(app, id, provider, &sample) {
            if applied.changed {
                changed_any = true;
            }
        }
    }
    let elapsed = started.elapsed().as_millis() as i64;
    let log_state = app.state::<AppState>();
    if let Ok(mut store) = log_state.store.lock() {
        let _ = store.record_read(elapsed);
        let zh = format!("定时刷新：{read} 台直接读取 · {elapsed}ms");
        let en = format!("Scheduled refresh: {read} devices read directly · {elapsed}ms");
        let _ = store.add_log("read", &zh, &en);
    }
    drop(log_state);
    if changed_any {
        let snapshot = {
            let state = app.state::<AppState>();
            state.store.lock().ok().and_then(|store| store.snapshot().ok())
        };
        if let Some(snapshot) = snapshot {
            let _ = app.emit("vov://state", &snapshot);
            crate::band_host::refresh(app);
            crate::tray::refresh(app, &snapshot);
            crate::notify::after_read(app, &snapshot);
        }
    }
    Ok(())
}

pub fn watch_wake(app: AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut grace: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        let mut last_force: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        // Last real poll per row. Activity nudges wake the loop at 4 Hz; without
        // this gate every wake-up would also re-read every warm HID channel.
        let mut last_poll: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        let mut last_wait = 0u64;
        let mut last_charge_tick = 0u64;
        let mut sampler = vov_hid::sampler::Sampler::new();
        let mut wake_seen = WAKE_GENERATION.lock().map(|guard| *guard).unwrap_or(0);
        loop {
            let now = vov_core::rules::now_millis().max(0) as u64;
            let mut charging: Vec<WatchedRow> = Vec::new();
            let mut sleepers: Vec<WatchedRow> = Vec::new();
            let mut t7_idle: Vec<WatchedRow> = Vec::new();
            let mut has_on_power = false;
            {
                let state = app.state::<AppState>();
                let Ok(store) = state.store.lock() else { break };
                let Ok(snapshot) = store.snapshot() else { break };
                let mut seen_ids: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                for view in &snapshot.devices {
                    let id = view.device.id.clone();
                    let on_power = matches!(view.state.as_str(), "charging" | "fullOnPower");
                    if on_power {
                        has_on_power = true;
                        grace.insert(id.clone(), now);
                    }
                    let recent = grace
                        .get(&id)
                        .map(|at| now.saturating_sub(*at) <= CHARGE_GRACE_MS)
                        .unwrap_or(false);
                    let caps = vov_hid::sampler::capabilities_for(&view.device);
                    let address = if caps.bluetooth_gatt {
                        bluetooth_address(&view.device.name.zh)
                    } else {
                        None
                    };
                    sampler.upsert(vov_hid::sampler::Route::from_device(&view.device, address));
                    seen_ids.insert(id.clone());
                    let warm = caps.charge_capable || caps.bluetooth_gatt;
                    let dormant = view.device.asleep || store.is_unreachable(&id);
                    let connecting = view.device.connecting;
                    let row = WatchedRow {
                        id,
                        provider: view.device.provider.clone(),
                        caps,
                        vidpid: view.device.vidpid.clone(),
                        conn: view.device.conn.clone(),
                        device_type: view.device.device_type.clone(),
                        asleep: dormant,
                        connecting,
                    };
                    if on_power || recent || warm {
                        charging.push(row);
                    } else if (dormant || connecting) && caps.wake_poll {
                        // Connecting rows stay in the retry loop even when they are
                        // not a warm/charging row; dormant rows only wake on activity.
                        sleepers.push(row);
                    } else if caps.transition_watch && caps.wake_poll {
                        t7_idle.push(row);
                    }
                }
                sampler.retain(|id| seen_ids.contains(id));
                grace.retain(|id, at| now.saturating_sub(*at) <= CHARGE_GRACE_MS && seen_ids.contains(id));
            }
            if charging.is_empty() && sleepers.is_empty() && t7_idle.is_empty() {
                break;
            }
            let mut changed_any = false;
            let mut has_activity = false;
            let mut has_gatt_work = false;
            let mut has_connecting_work = false;
            let mut poll_work = false;
            for row in charging.iter().chain(sleepers.iter()).chain(t7_idle.iter()) {
                // Per-device activity from Raw Input. Fall back to the global mouse
                // hook only when no per-device identity matched (old HID stacks).
                let activity_at = crate::activity::last_activity_ms(
                    &row.vidpid,
                    &row.conn,
                    &row.device_type,
                    ACTIVITY_WINDOW_MS,
                )
                .or_else(|| {
                    if row.device_type == "mouse"
                        && crate::taskbar::recent_input(ACTIVITY_WINDOW_MS as i64)
                    {
                        Some(now)
                    } else {
                        None
                    }
                });
                if activity_at.is_some() {
                    has_activity = true;
                }
                if row.caps.activity_wake {
                    if let Some(at) = activity_at {
                        let state = app.state::<AppState>();
                        let changed = state
                            .store
                            .lock()
                            .ok()
                            .and_then(|mut store| store.note_activity(&row.id, at).ok())
                            .unwrap_or(false);
                        if changed {
                            edge_log(&format!(
                                "id={} activity -> connecting (last level preserved until a fresh verdict)",
                                row.id
                            ));
                            changed_any = true;
                            // Paint the transition before the BLE GATT round-trip so
                            // the UI honestly shows 正在连接 instead of an old value.
                            let snapshot = {
                                let state = app.state::<AppState>();
                                state.store.lock().ok().and_then(|store| store.snapshot().ok())
                            };
                            if let Some(snapshot) = snapshot {
                                let _ = app.emit("vov://state", &snapshot);
                                crate::band_host::refresh(&app);
                                crate::tray::refresh(&app, &snapshot);
                            }
                        }
                    }
                }
                let active_recent = row.caps.activity_wake && activity_at.is_some();
                // No active polling while asleep: a sleeping row is only re-read
                // when this device has real input activity (Raw Input) or when a
                // device notification/resume path explicitly refreshes it.
                if row.asleep && !active_recent {
                    continue;
                }
                poll_work = true;
                if row.caps.bluetooth_gatt {
                    has_gatt_work = true;
                }
                if row.connecting {
                    has_connecting_work = true;
                }
                let force = row.caps.bluetooth_gatt && (row.asleep || active_recent);
                let mode = if force {
                    vov_hid::sampler::PollMode::Force
                } else {
                    vov_hid::sampler::PollMode::Normal
                };
                let gap = if force {
                    ACTIVITY_REREAD_MS
                } else if has_on_power {
                    1_000
                } else if activity_at.is_some() {
                    CHARGE_POLL_FAST_MS
                } else {
                    CHARGE_POLL_SLOW_MS
                };
                if let Some(at) = last_poll.get(&row.id) {
                    if now.saturating_sub(*at) < gap {
                        continue;
                    }
                }
                if mode == vov_hid::sampler::PollMode::Force {
                    let last = last_force.get(&row.id).copied().unwrap_or(0);
                    if last > 0 && now.saturating_sub(last) < ACTIVITY_REREAD_MS {
                        continue;
                    }
                }
                last_poll.insert(row.id.clone(), now);
                let Some(sample) = sampler.poll(&row.id, mode) else { continue };
                if mode == vov_hid::sampler::PollMode::Force {
                    last_force.insert(row.id.clone(), now);
                }
                if row.caps.transition_watch {
                    t7_trace(&format!(
                        "probe id={} status={:?} battery={:?} charge={:?}",
                        row.id, sample.status, sample.battery, sample.charge
                    ));
                }
                let applied = apply_watched(&app, &row.id, &row.provider, &sample);
                let changed = applied.as_ref().map(|item| item.changed).unwrap_or(false);
                if row.caps.transition_watch {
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
                    crate::notify::after_read(&app, &snapshot);
                }
            }
            let charge_wait = if has_on_power {
                // A device that is genuinely on power is the one state whose
                // level moves while the machine is idle. One second is still
                // faster than any UI can show a 1 % step.
                1_000
            } else if crate::taskbar::recent_input(INPUT_MS as i64) || has_activity {
                CHARGE_POLL_FAST_MS
            } else {
                CHARGE_POLL_SLOW_MS
            };
            let wake_wait = if crate::taskbar::recent_input(1_000) || has_activity {
                150
            } else {
                2_500
            };
            let t7_wait = if crate::taskbar::recent_input(INPUT_MS as i64) || has_activity {
                1_000
            } else {
                2_500
            };
            let wait = if !poll_work && !changed_any {
                // Every row is asleep: zero device I/O, only wait for Raw Input
                // activity (condvar) or a slow housekeeping timeout.
                30_000
            } else {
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
                if has_gatt_work {
                    wait = wait.min(400);
                }
                if has_connecting_work {
                    // Retry cadence for a connecting row: fast enough to collect
                    // real failures, never a blind "fixed seconds then sleep" cut.
                    wait = wait.min(250);
                }
                wait.min(30_000)
            };
            if wait != last_wait {
                t7_trace(&format!(
                    "wait={wait} charging={} sleepers={} t7_idle={} poll_work={poll_work}",
                    charging.len(),
                    sleepers.len(),
                    t7_idle.len()
                ));
                last_wait = wait;
            }
            wait_for_activity_or_timeout(&mut wake_seen, wait);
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
            let routes: Vec<(vov_hid::sampler::Route, String)> = {
                let state = app.state::<AppState>();
                let Ok(store) = state.store.lock() else { return };
                let Ok(snapshot) = store.snapshot() else { continue };
                snapshot
                    .devices
                    .iter()
                    .filter_map(|view| {
                        let caps = vov_hid::sampler::capabilities_for(&view.device);
                        if caps.transition_watch {
                            Some((
                                vov_hid::sampler::Route::from_device(&view.device, None),
                                view.device.provider.clone(),
                            ))
                        } else {
                            None
                        }
                    })
                    .collect()
            };
            let mut changed_any = false;
            for (route, provider) in routes {
                let sample = vov_hid::sampler::poll_route(&route, vov_hid::sampler::PollMode::Force);
                t7_trace(&format!(
                    "kick offset={offset} status={:?} battery={:?} charge={:?}",
                    sample.status, sample.battery, sample.charge
                ));
                let Some(applied) = apply_watched(&app, &route.id, &provider, &sample) else {
                    continue;
                };
                t7_trace(&format!("applied id={} changed={}", route.id, applied.changed));
                if applied.changed {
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
                let expected = candidate_brand(candidate);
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
                // 有线-only 能力跟着链路走：同一行切到 2.4G/蓝牙并读得到电量时，
                // 这个标记必须清掉，否则会继续画成有线供电。
                if let Ok(true) = store.set_wired_only(&id, candidate.is_wired_only()) {
                    applied += 1;
                }
                // Every candidate goes through the unified Sample entry, including
                // one that did not answer: Alive updates presence only, Miss lets
                // presence age the row, and Verdict is the only measurement.
                let sample = candidate_sample(candidate, transport, &provider);
                let now = vov_core::rules::now_millis().max(0) as u64;
                match store.apply_sample(&id, &sample, now) {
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
                    name: candidate_names(candidate),
                    brand: candidate_brand(candidate),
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
                    wired_only: candidate.is_wired_only(),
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
                    sleep_since: 0,
                    sleep_last_ms: 0,
                    sleep_last_drop: 0,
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
                        let sample = candidate_sample(candidate, transport, &provider);
                        let now = vov_core::rules::now_millis().max(0) as u64;
                        if let Err(error) = store.apply_sample(&id, &sample, now) {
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
            .filter(|device| device.conn != "bt")
            .map(|device| (device.name.zh.clone(), device.device_type.clone()))
            .collect();

        // 改名之后，旧名字那条记录还躺在 state 里：它的名字能规范化成另一个值，
        // 说明是旧版本写下的自己。名字是合并键，留着它就等于多一行（实测：
        // 蓝牙鼠标从「ROG GIII WIRELESS AIMPOINT」改成「ROG 战刃 3 AP」后变两行）。
        // 删掉它，下一轮扫描会用新名字重建，和接收器行并成一行。
        let stale_names: Vec<String> = store
            .devices()
            .iter()
            .filter(|device| device.conn == "bt")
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
            .filter(|device| !sweep_exempt(device))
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
            // A row that is actually on Bluetooth is a duplicate of its
            // receiver twin; an id that merely started as `bt-` before the
            // logical row moved to a receiver is a real row now.
            let merged_copy = matches!(transport, vov_core::Transport::Bt)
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
            let sample = vov_core::sampling::Sample::miss_unreachable(now, transport, &trust, &provider);
            match store.apply_sample(&id, &sample, now) {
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
        for (pair, brand) in BRAND_PIDS {
            assert!(
                data.brands.contains_key(*brand),
                "exact pair {pair} maps to {brand}, which brands.json does not contain"
            );
        }
        for (key, brand) in &data.brands {
            assert!(!brand.zh.trim().is_empty(), "brand {key} has no zh name");
            assert!(!brand.en.trim().is_empty(), "brand {key} has no en name");
            assert!(
                brand.abbr.chars().count() >= 1 && brand.abbr.chars().count() <= 3,
                "brand {key} abbreviation {:?} is outside 1..=3 characters",
                brand.abbr
            );
            assert!(
                brand.color.starts_with('#') && brand.color.len() == 7,
                "brand {key} color {:?} is not #RRGGBB",
                brand.color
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

    #[test]
    fn xiberia_x7_provider_label_is_distinct_from_the_headset_reader() {
        let x7 = provider_label(crociris_x7::ID);
        assert!(x7.contains("XIBERIA X7") && x7.contains("AA 12"), "label {x7}");
        assert_ne!(x7, provider_label(xiberia::ID));
        assert!(provider_label("mchose-audio").contains("55 65"));
    }

    #[test]
    fn hyperx_extended_families_have_truthful_distinct_provider_labels() {
        let alpha = provider_label("hyperx-alpha-wireless");
        let flight2 = provider_label("hyperx-flight2");
        let simple = provider_label("hyperx");
        assert!(alpha.contains("Cloud Alpha Wireless") && alpha.contains("FF43"));
        assert!(flight2.contains("Cloud Flight 2") && flight2.contains("passive"));
        assert!(flight2.contains("read-only"));
        assert_eq!(provider_label("hyperx-flight2"), flight2);
        assert_ne!(alpha, simple);
        assert_ne!(flight2, simple);
        assert_ne!(alpha, flight2);
        let flight = provider_label("hyperx-flight");
        let cloud3s = provider_label("hyperx-cloud3s");
        let haste1 = provider_label("hyperx-haste1");
        assert!(flight.contains("Cloud Flight") && flight.contains("电压估算"));
        assert!(cloud3s.contains("Cloud III S") && cloud3s.contains("0x0C"));
        assert!(haste1.contains("Haste Wireless"));
        for label in [&flight, &cloud3s, &haste1] {
            assert_ne!(*label, simple);
            assert_ne!(*label, alpha);
            assert_ne!(*label, flight2);
        }
        assert_ne!(flight, cloud3s);
        assert_ne!(flight, haste1);
        assert_ne!(cloud3s, haste1);
    }

    /// Architecture gate: sampling orchestration consumes unified Samples and
    /// adapter capabilities only; brand/provider/ID fragments and direct state
    /// writes must not come back here.
    #[test]
    fn sampling_orchestration_has_no_brand_branches_or_direct_writes() {
        let source = include_str!("probe.rs");
        let slice = |from: &str, to: &str| -> &str {
            let a = source.find(from).expect("start marker");
            let b = source[a..].find(to).expect("end marker") + a;
            &source[a..b]
        };
        let bodies = [
            slice("pub fn watch_wake(", "pub fn kick_transition("),
            slice("pub fn kick_transition(", "/// Scan, then make the device table"),
            slice("pub fn discover(", "pub fn refresh_now("),
        ];
        for body in bodies {
            for forbidden in [
                "ASUS_PROVIDER",
                "0B05:",
                "36f9",
                "XIBERIA",
                "provider ==",
                "provider.contains",
                "vidpid.starts_with",
                "id.contains",
                "mark_bluetooth_",
                "mark_presence(",
                "apply_reading",
                "ReadingUpdate",
            ] {
                assert!(
                    !body.contains(forbidden),
                    "orchestration branch \"{forbidden}\" belongs in an adapter/capability, not probe.rs"
                );
            }
            assert!(body.contains("apply_sample") || body.contains("apply_watched"), "must go through unified apply");
        }
        // Capability and adapter logic lives in vov-hid::sampler.
        let sampler = include_str!("../crates/vov-hid/src/sampler.rs");
        for adapter in ["asus-ble", "asus-omni", "xiberia", "hidpp", "standard-ble"] {
            assert!(sampler.contains(adapter), "missing adapter {adapter}");
        }
    }

    #[test]
    fn a_known_model_row_is_adopted_across_transports_unless_the_model_is_ambiguous() {
        use vov_core::DataBundle;
        let dir = std::env::temp_dir().join(format!("vov-probe-known-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("state.json");
        let mut store = StateStore::open_with_data(path, DataBundle::embedded().expect("data"))
            .expect("open store");
        let row = |id: &str, vidpid: &str, conn: &str| -> Device {
            serde_json::from_value(json!({
                "id": id,
                "name": { "zh": "ROG 夜魔 X", "en": "ROG Azoth X" },
                "brand": "rog",
                "type": "keyboard",
                "conn": conn,
                "bt": "2.4G",
                "battery": 74,
                "trust": "verified",
                "provider": "ASUS Omni",
                "vidpid": vidpid
            }))
            .expect("device row")
        };
        store
            .upsert_device(row("legacy-wired-id", "0B05:1C24", "usb"))
            .expect("seed wired row");
        let candidate = vov_hid::scan::Candidate {
            id: "hid-0b05-1ace-ff00-0001".to_string(),
            vidpid: "0B05:1ACE".to_string(),
            product: "ROG Azoth X".to_string(),
            name_zh: "ROG 夜魔 X".to_string(),
            name_en: "ROG Azoth X".to_string(),
            instance: "receiver-1".to_string(),
            protocol: "asus-omni".to_string(),
            kind: "keyboard".to_string(),
            model_key: Some(vov_hid::scan::MODEL_ASUS_AZOTH_X.to_string()),
            conn: "rf".to_string(),
            battery: Some(74),
            charge_flag: Some(false),
            trust: "verified".to_string(),
            connected: true,
            sampled_at_ms: Some(10),
            note: String::new(),
        };
        // The wired row created before the receiver showed up is adopted: same id,
        // no second row.
        assert_eq!(known_for(&store, &candidate).as_deref(), Some("legacy-wired-id"));

        // A second same-model row makes the model ambiguous; never collapse it
        // onto either physical device.
        store
            .upsert_device(row("second-wired-id", "0B05:1C24", "usb"))
            .expect("seed second row");
        assert_eq!(known_for(&store, &candidate), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

}


#[cfg(test)]
mod extended_tests {
    use super::*;

    #[test]
    fn atk_protocol_labels_are_distinct_and_visible() {
        for (protocol, needle) in [
            ("atk-holtek", "ATK Holtek"),
            ("atk-nearlink", "ATK NearLink"),
            ("atk-hfd", "ATK HFD"),
            ("atk-hechi", "ATK HECHI"),
            ("atk-mouseinfo", "ATK MouseInfo"),
            ("atk-n9", "ATK N9"),
        ] {
            let label = provider_label(protocol);
            assert!(label.contains("ATK") && label.contains(needle), "{protocol}: {label}");
            assert_ne!(label, provider_label("unknown-protocol"));
        }
    }

    #[test]
    fn mchose_qhw_glw_ext_and_vgn_dragonfly3_labels_are_explicit() {
        let neutral = provider_label("unknown-protocol");
        for (protocol, needles) in [
            ("mchose-qhw", &["MCHOSE", "QHW", "0x4D"][..]),
            ("mchose-glw-func", &["MCHOSE", "G75 V2", "K99 V3"][..]),
            ("mchose-k87s", &["MCHOSE", "K87S", "10%"][..]),
            ("mchose-a7-v3", &["MCHOSE", "A7 V3", "0x4D"][..]),
            ("mchose-v2-mouse", &["MCHOSE", "V2", "0x11"][..]),
            ("vgn-dragonfly3", &["VGN Dragonfly 3", "55 30"][..]),
        ] {
            let label = provider_label(protocol);
            for needle in needles {
                assert!(label.contains(needle), "{protocol}: {label} missing {needle}");
            }
            assert_ne!(label, neutral, "{protocol} must not fall through to the generic label");
        }
        assert_eq!(provider_label("mchose-qhw"), "MCHOSE · QHW Report 0x4D battery query");
    }

    #[test]
fn new_corsair_family_provider_labels_are_distinct_and_visible() {
        let elite = provider_label("corsair-void-elite");
        let legacy = provider_label("corsair-legacy-nxp");
        assert!(elite.contains("Corsair") && elite.contains("Void") && elite.contains("C9 64"));
        assert!(legacy.contains("Corsair") && legacy.contains("Legacy NXP") && legacy.contains("0E 50"));
        assert_ne!(elite, provider_label("corsair-headset-v2"));
        assert_ne!(legacy, provider_label("unknown-protocol"));
        assert_eq!(brand_for("1B1C:FFFF", "Corsair Legacy NXP Wireless"), "corsair");
        assert_eq!(brand_for("1B1C:0A55", "Corsair Void Elite Wireless"), "corsair");
    }


    #[test]
fn steelseries_provider_label_covers_single_and_two_step_families() {
        let label = provider_label("steelseries");
        assert!(label.contains("SteelSeries"), "{label}");
        assert!(label.contains("2.4G"), "{label}");
        assert!(label.contains("two-step"), "{label}");
        assert_ne!(label, provider_label("unknown-protocol"));
    }
    /// The 39 Compx names and the builtin adapter rules must resolve through the
    /// real brand_for() path to a key that exists in brands.json, and the new
    /// collection-usage type inference must answer every common top-level usage.
    #[test]
    fn the_asus_rog_direct_keyboard_provider_label_is_its_own() {
        assert_eq!(
            provider_label("asus-rog"),
            "ASUS ROG · 65-byte 00 12 01 output query"
        );
        assert_ne!(provider_label("asus-rog"), provider_label("asus-omni"));
        assert_eq!(brand_for("0B05:196B", "ROG CLAYMORE II"), "rog");
    }

    #[test]
    fn razer_headset_protocol_labels_are_distinct_from_the_90b_mouse_label() {
        let pa = provider_label("razer-pa");
        let bsv2 = provider_label("razer-bsv2");
        let mouse = provider_label("razer-90b");
        assert!(pa.contains("PA"), "{pa}");
        assert!(bsv2.contains("2020") && bsv2.contains("0xFF"), "{bsv2}");
        assert_ne!(pa, mouse);
        assert_ne!(bsv2, mouse);
        assert_ne!(pa, bsv2);
    }

    #[test]
fn the_asus_rog_headset_and_mouse_provider_labels_are_their_own() {
        let headset = provider_label(vov_core::protocols::asus_rog_audio::ID);
        let mouse = provider_label(vov_core::protocols::asus_rog_mouse::ID);
        assert!(headset.contains("ASUS ROG") && headset.contains("CC 12 07"));
        assert!(mouse.contains("ASUS ROG") && mouse.contains("12 07"));
        assert_ne!(headset, mouse);
        for other in [
            provider_label("asus-omni"),
            provider_label("asus-rog"),
            provider_label("unknown-protocol"),
        ] {
            assert_ne!(headset, other);
            assert_ne!(mouse, other);
        }
        assert_eq!(brand_for("0B05:1AFA", "ROG DELTA II"), "rog");
        assert_eq!(brand_for("0B05:1B84", "ROG Pelta"), "rog");
        assert_eq!(brand_for("0B05:1B63", "ROG HARPE ACE MINI"), "rog");    }

    #[test]
    fn new_protocol_tables_resolve_to_known_brands_and_types() {
        let data = vov_core::DataBundle::embedded().expect("embedded data");
        let devices = vov_core::protocols::compx::devices();
        let mut resolved = 0usize;
        let mut unknown = Vec::new();
        for device in &devices {
            let vidpid = format!("{}:{}", device.vid, device.pid);
            let brand = brand_for(&vidpid, &device.name);
            assert!(data.brands.contains_key(&brand), "{brand} missing for {}", device.name);
            assert_eq!(device.kind, "mouse", "Compx row type for {}", device.name);
            if brand == "unknown" {
                unknown.push(device.name.clone());
            } else {
                resolved += 1;
            }
        }
        assert!(
            resolved * 2 >= devices.len(),
            "only {resolved}/{} Compx names resolved a brand (unknown: {unknown:?})",
            devices.len()
        );
        assert_eq!(brand_for("3554:F58A", "VXE R1 Wireless"), "atk");
        assert_eq!(brand_for("260D:1175", "DAREU Receiver"), "dareu");
        assert_eq!(brand_for("41E4:2001", "MCHOSE K87"), "mchose");
        assert_eq!(brand_for("5253:1020", "MCHOSE M7 Ultra"), "mchose");
        for rule in vov_hid::adapter::builtin_rules() {
            assert!(data.brands.contains_key(&rule.brand), "rule {} brand {}", rule.id, rule.brand);
            let vidpid = format!("{}:{}", rule.vid, rule.pid);
            assert_eq!(brand_for(&vidpid, &rule.name), rule.brand, "rule {}", rule.id);
            assert!(matches!(rule.kind.as_str(), "mouse" | "keyboard" | "headset" | "gamepad" | "receiver" | "unknown"), "rule {} kind {}", rule.id, rule.kind);
        }
        // HID usage type inference (used for collections without a usable name).
        use vov_hid::scan::kind_for_collection;
        assert_eq!(kind_for_collection(0x0001, 0x0002, "USB Receiver"), "mouse");
        assert_eq!(kind_for_collection(0x0001, 0x0006, ""), "keyboard");
        assert_eq!(kind_for_collection(0x0001, 0x0005, ""), "gamepad");
        assert_eq!(kind_for_collection(0x000C, 0x0001, ""), "headset");
        assert_eq!(kind_for_collection(0xFF00, 0x0001, ""), "unknown");
        // A product name still wins when it carries a type word.
        assert_eq!(kind_for_collection(0x0001, 0x0002, "Mechanical Keyboard"), "keyboard");
    }

    #[test]
    fn sony_buds_units_stay_three_rows_through_known_for() {
        use vov_core::DataBundle;
        let dir = std::env::temp_dir().join(format!("vov-probe-sony-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("state.json");
        let mut store = StateStore::open_with_data(path, DataBundle::embedded().expect("data"))
            .expect("open store");
        let candidate = |id: &str, name_zh: &str, name_en: &str| vov_hid::scan::Candidate {
            id: id.to_string(),
            vidpid: "054C:0EC2".to_string(),
            product: "INZONE Buds receiver".to_string(),
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            instance: "receiver-1".to_string(),
            protocol: vov_core::protocols::sony_inzone::ID.to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: false,
            sampled_at_ms: None,
            note: String::new(),
        };
        let left = candidate("hid-054c-0ec2-ff04-1-left", "Sony INZONE Buds 左耳", "Sony INZONE Buds Left");
        let right = candidate("hid-054c-0ec2-ff04-1-right", "Sony INZONE Buds 右耳", "Sony INZONE Buds Right");
        let case = candidate("hid-054c-0ec2-ff04-1-case", "Sony INZONE Buds 充电盒", "Sony INZONE Buds Case");
        // Nothing in the store yet: the first row is created and the other two
        // must not adopt it merely because they share vidpid and kind.
        assert_eq!(known_for(&store, &left), None);
        let row: Device = serde_json::from_value(json!({
            "id": left.id,
            "name": { "zh": left.name_zh, "en": left.name_en },
            "brand": "sony",
            "type": "headset",
            "conn": "rf",
            "bt": "2.4G",
            "battery": 50,
            "trust": "documented",
            "provider": provider_label(&left.protocol),
            "vidpid": "054C:0EC2"
        }))
        .expect("device row");
        store.upsert_device(row).expect("insert left ear");
        assert_eq!(known_for(&store, &left).as_deref(), Some(left.id.as_str()));
        assert_eq!(known_for(&store, &right), None, "right ear must not fold into left");
        assert_eq!(known_for(&store, &case), None, "case must not fold into left");
        assert_eq!(provider_label("sony-inzone"), "Sony INZONE · HCI 64-byte Report 0x02");
    }

    #[test]
    fn apple_and_bluetooth_part_rows_keep_their_own_ids() {
        use vov_core::DataBundle;
        let dir = std::env::temp_dir().join(format!("vov-probe-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("state.json");
        let mut store = StateStore::open_with_data(path, DataBundle::embedded().expect("data"))
            .expect("open store");
        let candidate = |id: &str, vidpid: &str, protocol: &str, zh: &str, en: &str| vov_hid::scan::Candidate {
            id: id.to_string(),
            vidpid: vidpid.to_string(),
            product: en.to_string(),
            name_zh: zh.to_string(),
            name_en: en.to_string(),
            instance: "part-unit".to_string(),
            protocol: protocol.to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: "bt".to_string(),
            battery: None,
            charge_flag: None,
            trust: "estimated".to_string(),
            connected: true,
            sampled_at_ms: None,
            note: String::new(),
        };
        let left = candidate("apple-ble-2014-left", "004C:2014", vov_core::protocols::apple_ble::ID, "AirPods Pro · 左耳", "AirPods Pro · Left");
        let right = candidate("apple-ble-2014-right", "004C:2014", vov_core::protocols::apple_ble::ID, "AirPods Pro · 右耳", "AirPods Pro · Right");
        let case = candidate("apple-ble-2014-case", "004C:2014", vov_core::protocols::apple_ble::ID, "AirPods Pro · 充电盒", "AirPods Pro · Case");
        assert_eq!(known_for(&store, &left), None);
        let row: Device = serde_json::from_value(json!({
            "id": left.id,
            "name": { "zh": left.name_zh, "en": left.name_en },
            "brand": "apple",
            "type": "headset",
            "conn": "bt",
            "bt": "BLE",
            "battery": 80,
            "trust": "estimated",
            "provider": provider_label(&left.protocol),
            "vidpid": "004C:2014"
        }))
        .expect("device row");
        store.upsert_device(row).expect("insert left part");
        assert_eq!(known_for(&store, &left).as_deref(), Some(left.id.as_str()));
        assert_eq!(known_for(&store, &right), None, "right ear must not borrow the left row");
        assert_eq!(known_for(&store, &case), None, "case must not borrow the left row");
        assert_eq!(provider_label(vov_core::protocols::apple_ble::ID), "Apple Continuity · passive BLE proximity (10% steps)");

        let base = candidate("bt-keyboard", "1234:5678", "hid-battery", "Split Keyboard", "Split Keyboard");
        let extra = candidate("bt-keyboard-part2", "1234:5678", "hid-battery", "Split Keyboard · Right", "Split Keyboard · Right");
        let base_row: Device = serde_json::from_value(json!({
            "id": base.id,
            "name": { "zh": base.name_zh, "en": base.name_en },
            "brand": "unknown",
            "type": "headset",
            "conn": "bt",
            "bt": "BLE",
            "battery": 90,
            "trust": "documented",
            "provider": provider_label(&base.protocol),
            "vidpid": "1234:5678"
        }))
        .expect("base keyboard row");
        store.upsert_device(base_row).expect("insert split keyboard");
        assert_eq!(known_for(&store, &base).as_deref(), Some(base.id.as_str()));
        assert_eq!(known_for(&store, &extra), None, "extra GATT part must not borrow the base keyboard row");
    }

    #[test]
fn xinput_tier_rows_are_swept_when_gone_but_wizard_estimates_are_left_alone() {
        let row = |trust: &str, battery_at: u64| -> Device {
            let mut device: Device = serde_json::from_value(json!({
                "id": "xinput-045e-0b12-slot0",
                "name": { "zh": "Xbox 无线手柄", "en": "Xbox Wireless Controller" },
                "brand": "xbox",
                "type": "gamepad",
                "conn": "rf",
                "bt": "2.4G",
                "battery": 30,
                "trust": trust,
                "provider": "XInput 1.4 · 档位估算 5/30/65/100%（非实测百分比）",
                "vidpid": "045E:0B12"
            }))
            .expect("device row");
            device.battery_at = battery_at;
            device
        };
        // A reader tier: estimated, but backed by a sample timestamp. When the
        // pad leaves, the sweep must be allowed to mark it offline.
        assert!(!sweep_exempt(&row("estimated", 1_000)));
        // The wizard's runtime estimate has never been measured: leave it alone.
        assert!(sweep_exempt(&row("estimated", 0)));
        // Ordinary measured rows are swept; hidden rows never are.
        assert!(!sweep_exempt(&row("documented", 1_000)));
        let mut hidden = row("documented", 1_000);
        hidden.hidden = true;
        assert!(sweep_exempt(&hidden));
        // The provider label carries the honesty note the UI shows in settings.
        let label = provider_label("xinput");
        assert!(label.starts_with("XInput 1.4"));
        assert!(label.contains("估算"));
    }

    #[test]
fn sony_controller_provider_label_and_brand_are_explicit() {
        let label = provider_label("sony-gamepad");
        assert!(label.contains("Sony"), "{label}");
        assert!(label.contains("被动") && label.contains("不发送命令"), "{label}");
        assert_eq!(brand_for("054C:0CE6", "DualSense Wireless Controller"), "sony");
        assert_eq!(brand_for("054C:05C4", "Wireless Controller"), "sony");
    }

    #[test]
    fn eightbitdo_provider_label_and_brand_are_explicit() {
        let label = provider_label("eightbitdo");
        assert!(label.contains("8BitDo") && label.contains("被动") && label.contains("只读查询"), "{label}");
        assert_eq!(brand_for("2DC8:6012", "8BitDo Ultimate 2 Wireless"), "8bitdo");
        assert_eq!(brand_for("2DC8:310B", "8BitDo Ultimate 2 (2.4G)"), "8bitdo");
    }

    #[test]
    fn new_brand_families_resolve_from_their_product_names_and_vendor_ids() {
        // Apple audio advertisers and Beats model names.
        assert_eq!(brand_for("004C:0001", "test"), "apple");
        assert_eq!(brand_for("0000:0000", "AirPods Pro (2nd generation)"), "apple");
        assert_eq!(brand_for("0000:0000", "Beats Studio Pro"), "beats");
        assert_eq!(brand_for("0000:0000", "Powerbeats Pro"), "beats");
        // Keyboards that previously fell through to unknown or a shared VID.
        assert_eq!(brand_for("0000:0000", "AULA F75"), "aula");
        assert_eq!(brand_for("0000:0000", "狼蛛 F99"), "aula");
        assert_eq!(brand_for("320F:5088", "EVision 无线键盘"), "evision");
        assert_eq!(brand_for("0000:0000", "SKN 青龙 4.0 Ultra"), "skn");
        assert_eq!(brand_for("362D:D028", "USB Receiver"), "skn");
        assert_eq!(brand_for("362D:1313", "USB Receiver"), "skn");
        assert_eq!(brand_for("362D:D107", "2.4G Receiver"), "jingzao");
        assert_eq!(brand_for("0000:0000", "京造 JZ M5"), "jingzao");
        assert_eq!(brand_for("0000:0000", "Keychron / JamesDonkey 无线键盘"), "keychron");
        assert_eq!(brand_for("34B7:0001", "test"), "jamesdonkey");
        assert_eq!(brand_for("0000:0000", "PMO Wave75"), "pmo");
        assert_eq!(brand_for("0000:0000", "TickType EVO80"), "ticktype");
        assert_eq!(brand_for("0000:0000", "evo 75"), "ticktype");
        assert_eq!(brand_for("0000:0000", "WOB Rainy75 V2"), "wob");
        // Headsets, mice and keyboards with their own vendor ids or names.
        assert_eq!(brand_for("39A5:3D21", "test"), "misiom");
        assert_eq!(brand_for("3206:7015", "test"), "misiom");
        assert_eq!(brand_for("3A95:3EE3", "test"), "misiom");
        assert_eq!(brand_for("0000:0000", "觅声 白羊座 Pro"), "misiom");
        assert_eq!(brand_for("38FF:0001", "test"), "rose");
        assert_eq!(brand_for("0000:0000", "弱水时砂 炽天使"), "rose");
        assert_eq!(brand_for("258A:2022", "Glorious Model O Wireless"), "glorious");
        assert_eq!(brand_for("3973:0210", "test"), "thunderobot");
        assert_eq!(brand_for("3554:F512", "Chimera V2"), "kysona");
        assert_eq!(brand_for("3554:F5F4", "Scyrox Wireless Mouse"), "scyrox");
        assert_eq!(brand_for("0000:0000", "怒喵 Infinity"), "angrymiao");
        assert_eq!(brand_for("3151:5007", "AM Infinity 8K"), "angrymiao");
        assert_eq!(brand_for("248A:5C2F", "VK M3 Lite"), "valkyrie");
        assert_eq!(brand_for("249A:0001", "LEOBOG GM2 Wireless Mouse"), "leobog");
        assert_eq!(brand_for("2563:0523", "test"), "shanwan");
        assert_eq!(brand_for("0000:0000", "ShanWan Q34B"), "shanwan");
        assert_eq!(brand_for("0000:0000", "前行者 EWEADN A5"), "qianxingzhe");
        assert_eq!(brand_for("0000:0000", "Metapanda M6 8K"), "metapanda");
        assert_eq!(brand_for("0000:0000", "HyperX Cloud III"), "hyperx");
        assert_eq!(brand_for("0000:0000", "Cloud II"), "hyperx");
        assert_eq!(brand_for("0000:0000", "HP X1000"), "hp");
        // Vendor ids that belong to one mainstream product line.
        assert_eq!(brand_for("0B0E:24C7", "test"), "jabra");
        assert_eq!(brand_for("34F0:3210", "test"), "skullcandy");
        assert_eq!(brand_for("3329:4B19", "test"), "audeze");
        assert_eq!(brand_for("17EF:61DA", "test"), "lenovo");
        assert_eq!(brand_for("2717:5110", "test"), "xiaomi");
        // aigo 游龙 GM80 / GM80 Plus (YJX platform) and other aigo names.
        assert_eq!(brand_for("A8A5:2255", "Aigo GM80 Plus"), "aigo");
        assert_eq!(brand_for("A8A4:2255", "aigo GM80 游龙"), "aigo");
        assert_eq!(brand_for("0000:0000", "爱国者 游龙 GM80"), "aigo");
        assert_eq!(brand_for("388D:0024", "test"), "lofree");
        assert_eq!(brand_for("37B0:0001", "test"), "lamzu");
        assert_eq!(brand_for("36A7:0001", "test"), "wlmouse");
        assert_eq!(brand_for("33E4:0001", "test"), "gwolves");
        assert_eq!(brand_for("3367:1961", "test"), "endgamegear");
        assert_eq!(brand_for("1E71:2101", "test"), "nzxt");
        assert_eq!(brand_for("14A5:0001", "test"), "irocks");
    }

    #[test]
    fn gamesir_vendor_id_is_not_claimed_by_atk() {
        // 3537 is shared: GameSir controllers own the vendor fallback, while the
        // single VXE R1 PID stays on ATK even when the product string is generic.
        assert_eq!(brand_for("3537:100B", "GameSir Cyclone 2"), "gamesir");
        assert_eq!(brand_for("3537:100B", "USB Receiver"), "gamesir");
        assert_eq!(brand_for("3537:6701", "test"), "gamesir");
        assert_eq!(brand_for("3537:2106", "USB Receiver"), "atk");
        assert_eq!(brand_for("3537:2106", "VXE R1 Wireless"), "atk");
    }

    fn brand_test_candidate(
        vidpid: &str,
        product: &str,
        name_zh: &str,
        name_en: &str,
    ) -> vov_hid::scan::Candidate {
        vov_hid::scan::Candidate {
            id: "hid-test".to_string(),
            vidpid: vidpid.to_string(),
            product: product.to_string(),
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            instance: "test".to_string(),
            protocol: "test".to_string(),
            kind: "headset".to_string(),
            model_key: None,
            conn: "rf".to_string(),
            battery: None,
            charge_flag: None,
            trust: "documented".to_string(),
            connected: true,
            sampled_at_ms: None,
            note: String::new(),
        }
    }

    #[test]
    fn candidate_brand_and_wizard_names_keep_the_resolved_model() {
        // A generic endpoint string must not hide the brand the protocol row
        // resolved; the display row also keeps the localized model names.
        let candidate = brand_test_candidate(
            "1234:0001",
            "USB Receiver",
            "觅声 白羊座 Pro",
            "Misiom Aries Pro",
        );
        assert_eq!(brand_for(&candidate.vidpid, &candidate.product), "unknown");
        assert_eq!(candidate_brand(&candidate), "misiom");
        let names = candidate_names(&candidate);
        assert_eq!(names.zh, "觅声 白羊座 Pro");
        assert_eq!(names.en, "Misiom Aries Pro");

        // A brand already named by the product string is never overridden.
        let named = brand_test_candidate("1234:0001", "AULA F75", "AULA F75", "AULA F75");
        assert_eq!(candidate_brand(&named), "aula");

        // With no localized name, the wizard falls back to the raw product.
        let bare = brand_test_candidate("1234:0001", "Raw Product", "", "");
        let fallback = candidate_names(&bare);
        assert_eq!(fallback.zh, "Raw Product");
        assert_eq!(fallback.en, "Raw Product");
    }
}