//! Execute data-driven adapter rules against live HID collections, and keep the
//! user's imported rules under %APPDATA%\\VOV\\adapters.json.
//!
//! Safety: a rule sends exactly one fixed query per call (or zero writes for the
//! get_* / input io modes) and reads one answer. Nothing in this module can loop
//! over commands or alter a device setting. The pure validation and decoding
//! lives in \`vov_core::protocols::adapter\`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use vov_core::protocols::adapter::{
    parse_rules, AdapterFile, AdapterRule, MAX_QUERY_BYTES, MAX_RULES,
};
use vov_core::protocols::Reading;

use crate::hid;

const BUILTIN: &str = include_str!("../../../../data/adapters.json");
const COMMUNITY_BUNDLED: &str = include_str!("../../../../data/community-adapters.json");

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct VerificationRecord {
    state: String,
    target: String,
    checked_at_ms: u64,
    reply_fingerprint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct VerificationFile {
    #[serde(default = "default_verification_version")]
    version: u32,
    #[serde(default)]
    records: BTreeMap<String, VerificationRecord>,
}

impl Default for VerificationFile {
    fn default() -> Self {
        Self { version: 1, records: BTreeMap::new() }
    }
}

fn default_verification_version() -> u32 { 1 }

#[derive(Default)]
struct BackoffEntry {
    misses: u32,
    next_try_ms: u64,
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Stable local fingerprint of a rule's declarative content. The untrusted
/// `verified` field is excluded; only VOV's own live-test receipt can verify.
pub fn rule_fingerprint(rule: &AdapterRule) -> String {
    // Include only behavior-bearing fields. Display labels/evidence and future
    // serde additions must not invalidate an existing local test receipt.
    let semantic = serde_json::json!({
        "schema": 2,
        "vid": rule.vid,
        "pid": rule.pid,
        "usage_page": rule.usage_page,
        "usage": rule.usage,
        "interface": rule.interface,
        "input_len": rule.input_len,
        "output_len": rule.output_len,
        "feature_len": rule.feature_len,
        "product_contains": rule.product_contains,
        "query": rule.query,
        "io": rule.io,
        "expect": rule.expect,
        "battery": rule.battery,
        "charging": rule.charging,
        "full": rule.full,
        "timeout_ms": rule.timeout_ms,
    });
    format!("{:016x}", fnv1a64(semantic.to_string().as_bytes()))
}

fn reply_fingerprint(reply: &[u8]) -> String {
    format!("{:016x}", fnv1a64(reply))
}

/// One stable id for a live HID collection. It includes the path so two
/// identical collections of one receiver never collapse into one target; the
/// path itself is hashed and never sent to the page or logs.
pub fn collection_id(info: &hid::DeviceInfo) -> String {
    let interface = hid::interface_number(&info.path).map(|v| v.to_string()).unwrap_or_else(|| "-".to_string());
    let basis = format!(
        "{}|{}|{:04X}:{:04X}|{}:{}:{}|{}|{}",
        info.vidpid(),
        info.product,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
        info.feature_len,
        interface,
        info.path
    );
    format!("col-{:016x}", fnv1a64(basis.as_bytes()))
}

/// Full rule-to-collection matcher including interface, report lengths and
/// optional product substring. Shared by the scanner, test command and probe.
pub fn rule_matches_info(rule: &AdapterRule, info: &hid::DeviceInfo) -> bool {
    rule.matches_device(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
        Some(info.input_len),
        Some(info.output_len),
        Some(info.feature_len),
        &info.product,
    )
}

fn verification_path_from(base: &Path) -> PathBuf {
    base.join("VOV").join("adapter-verification.json")
}

fn verification_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))?;
    Some(verification_path_from(&PathBuf::from(base)))
}

fn load_verification_file() -> VerificationFile {
    let Some(path) = verification_path() else { return VerificationFile::default(); };
    let Ok(text) = std::fs::read_to_string(&path) else { return VerificationFile::default(); };
    match serde_json::from_str(&text) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("E_ADAPTER verification: {error}");
            VerificationFile::default()
        }
    }
}

fn save_verification_file(file: &VerificationFile) -> Result<(), String> {
    let path = verification_path().ok_or_else(|| "APPDATA is not set".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("E_ADAPTER verification mkdir: {error}"))?;
    }
    let body = serde_json::to_string_pretty(file).map_err(|error| format!("E_ADAPTER verification encode: {error}"))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, body.as_bytes()).map_err(|error| format!("E_ADAPTER verification write: {error}"))?;
    std::fs::rename(&temporary, &path).map_err(|error| format!("E_ADAPTER verification replace: {error}"))?;
    Ok(())
}

/// Apply VOV's local live-test receipts to rules loaded from disk. External
/// files and model answers always parse with verified=false.
pub fn apply_verification_marks(rules: &mut [AdapterRule]) {
    let file = load_verification_file();
    for rule in rules {
        rule.verified = file
            .records
            .get(&rule_fingerprint(rule))
            .map(|record| matches!(record.state.as_str(), "live_tested" | "hardware_verified"))
            .unwrap_or(false);
    }
}

/// Collection id recorded by the successful live test for this exact rule, if any.
pub fn verified_target_collection(rule: &AdapterRule) -> Option<String> {
    let file = load_verification_file();
    let record = file.records.get(&rule_fingerprint(rule))?;
    if !matches!(record.state.as_str(), "live_tested" | "hardware_verified") {
        return None;
    }
    let target = record.target.split_whitespace().next().unwrap_or("");
    if target.starts_with("col-") {
        Some(target.to_string())
    } else {
        None
    }
}

pub fn rule_verified(rule: &AdapterRule) -> bool {
    let file = load_verification_file();
    file.records
        .get(&rule_fingerprint(rule))
        .map(|record| matches!(record.state.as_str(), "live_tested" | "hardware_verified"))
        .unwrap_or(false)
}

/// Persist the receipt of a successful, single-target live test. This is the
/// only path that may make a rule eligible for saving/enabled scanning.
pub fn record_live_test(rule: &AdapterRule, reply: &[u8], target: &str) -> Result<(), String> {
    let mut file = load_verification_file();
    file.version = 1;
    file.records.insert(
        rule_fingerprint(rule),
        VerificationRecord {
            state: "live_tested".to_string(),
            target: target.to_string(),
            checked_at_ms: now_ms(),
            reply_fingerprint: reply_fingerprint(reply),
        },
    );
    save_verification_file(&file)
}

pub fn forget_verification(rule: &AdapterRule) {
    let mut file = load_verification_file();
    if file.records.remove(&rule_fingerprint(rule)).is_some() {
        if let Err(error) = save_verification_file(&file) {
            eprintln!("E_ADAPTER verification remove: {error}");
        }
    }
    reset_backoff(rule);
}

fn backoff_table() -> &'static Mutex<BTreeMap<String, BackoffEntry>> {
    static TABLE: OnceLock<Mutex<BTreeMap<String, BackoffEntry>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// Failure retry ramp: first retry next poll, then 1m / 5m / 15m / 1h.
pub fn backoff_delay_ms(misses: u32) -> u64 {
    match misses {
        0 | 1 => 0,
        2 => 60_000,
        3 => 300_000,
        4 => 900_000,
        _ => 3_600_000,
    }
}

fn backoff_key(rule: &AdapterRule, info: &hid::DeviceInfo) -> String {
    format!("{}|{}", rule_fingerprint(rule), collection_id(info))
}

pub fn should_skip_rule(rule: &AdapterRule, info: &hid::DeviceInfo, at_ms: u64) -> bool {
    match backoff_table().lock() {
        Ok(table) => table.get(&backoff_key(rule, info)).map(|entry| entry.next_try_ms > at_ms).unwrap_or(false),
        Err(_) => false,
    }
}

pub fn note_rule_failed(rule: &AdapterRule, info: &hid::DeviceInfo, at_ms: u64) {
    if let Ok(mut table) = backoff_table().lock() {
        let entry = table.entry(backoff_key(rule, info)).or_default();
        entry.misses = entry.misses.saturating_add(1);
        entry.next_try_ms = at_ms.saturating_add(backoff_delay_ms(entry.misses));
    }
}

pub fn note_rule_succeeded(rule: &AdapterRule, info: &hid::DeviceInfo) {
    if let Ok(mut table) = backoff_table().lock() {
        table.remove(&backoff_key(rule, info));
    }
}

pub fn reset_backoff(rule: &AdapterRule) {
    let prefix = format!("{}|", rule_fingerprint(rule));
    if let Ok(mut table) = backoff_table().lock() {
        table.retain(|key, _| !key.starts_with(&prefix));
    }
}

/// Rules that ship with the app. A malformed builtin file is a build-time bug;
/// returning none keeps the app usable instead of taking the scan down.
pub fn builtin_rules() -> Vec<AdapterRule> {
    match parse_rules(BUILTIN) {
        Ok(rules) => rules,
        Err(error) => {
            eprintln!("E_ADAPTER builtin: {error}");
            Vec::new()
        }
    }
}

/// Per-entry tolerant parse used only when a saved file has one bad or
/// outdated rule: keep every valid rule instead of discarding the whole file.
fn parse_rules_tolerant(text: &str) -> (Vec<AdapterRule>, usize) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return (Vec::new(), 0);
    };
    let items = value
        .get("rules")
        .and_then(|rules| rules.as_array())
        .cloned()
        .or_else(|| value.as_array().cloned())
        .unwrap_or_default();
    let total = items.len();
    let mut rules = Vec::new();
    for item in items {
        match serde_json::from_value::<AdapterRule>(item) {
            Ok(rule) => match rule.normalized() {
                Ok(mut rule) => {
                    rule.verified = false;
                    rules.push(rule);
                }
                Err(error) => eprintln!("E_ADAPTER rule skipped: {error}"),
            },
            Err(error) => eprintln!("E_ADAPTER rule parse: {error}"),
        }
    }
    (rules, total)
}

/// %APPDATA%\\VOV\\adapters.json — same folder as the app's state file.
pub fn user_rules_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))?;
    Some(PathBuf::from(base).join("VOV").join("adapters.json"))
}

/// User rules on disk. A missing file is normal; a malformed one is reported
/// once on stderr and skipped (the builtin rules keep working).
pub fn load_user_rules() -> Vec<AdapterRule> {
    let Some(path) = user_rules_path() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    match parse_rules(&text) {
        Ok(mut rules) => {
            apply_verification_marks(&mut rules);
            rules
        }
        Err(error) => {
            eprintln!("E_ADAPTER user: {error}");
            let (mut rules, total) = parse_rules_tolerant(&text);
            eprintln!("E_ADAPTER user recovered {}/{} rules", rules.len(), total);
            apply_verification_marks(&mut rules);
            rules
        }
    }
}

fn community_cache_path_from(base: &std::path::Path) -> PathBuf {
    base.join("VOV").join("community-adapters.json")
}

/// %APPDATA%\\VOV\\community-adapters.json — the auto-updated community rule cache.
pub fn community_cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))?;
    Some(community_cache_path_from(std::path::Path::new(&base)))
}

/// Community rules bundled in the installer. Empty at first; the live file is
/// fetched from the repository by the shell and cached on disk.
pub fn bundled_community_rules() -> Vec<AdapterRule> {
    match parse_rules(COMMUNITY_BUNDLED) {
        Ok(rules) => rules,
        Err(error) => {
            eprintln!("E_ADAPTER community bundled: {error}");
            Vec::new()
        }
    }
}

/// Cached community rules, else the bundled snapshot. A malformed cache is
/// ignored (bundled rules keep working) and will be replaced by the next fetch.
pub fn load_community_rules() -> Vec<AdapterRule> {
    if let Some(path) = community_cache_path() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            match parse_rules(&text) {
                Ok(rules) => return rules,
                Err(error) => {
                    eprintln!("E_ADAPTER community cache: {error}");
                    let (rules, total) = parse_rules_tolerant(&text);
                    if !rules.is_empty() {
                        eprintln!("E_ADAPTER community recovered {}/{} rules", rules.len(), total);
                        return rules;
                    }
                }
            }
        }
    }
    bundled_community_rules()
}

/// Validate a fetched community payload with the same parser as every other
/// rule file, then atomically store it in the cache. Returns the rule count.
pub fn save_community_rules_text(text: &str) -> Result<usize, String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| format!("E_COMMUNITY json: {error}"))?;
    if !value.get("rules").map(|rules| rules.is_array()).unwrap_or(false) {
        return Err("E_COMMUNITY: missing rules array".to_string());
    }
    let rules = parse_rules(text)?;
    let path = community_cache_path().ok_or_else(|| "APPDATA is not set".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("E_COMMUNITY mkdir: {error}"))?;
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text.as_bytes()).map_err(|error| format!("E_COMMUNITY write: {error}"))?;
    std::fs::rename(&temporary, &path).map_err(|error| format!("E_COMMUNITY replace: {error}"))?;
    Ok(rules.len())
}

/// Merge the layers: builtin ids are locked (community cannot shadow them),
/// community ids are added once, then user rules replace same-id entries or
/// append up to MAX_RULES. Kept pure so precedence is unit-testable.
fn merge_rules(
    mut rules: Vec<AdapterRule>,
    community: &[AdapterRule],
    user: &[AdapterRule],
) -> Vec<AdapterRule> {
    for item in community {
        if rules.iter().any(|rule| rule.id == item.id) {
            continue;
        }
        if rules.len() < MAX_RULES {
            rules.push(item.clone());
        }
    }
    for item in user {
        if let Some(existing) = rules.iter_mut().find(|rule| rule.id == item.id) {
            *existing = item.clone();
        } else if rules.len() < MAX_RULES {
            rules.push(item.clone());
        }
    }
    rules
}

/// Builtin + community + user rules. Same-id precedence: builtin > community for
/// locked builtin ids, user overrides anything. At most MAX_RULES reach the scanner.
pub fn load_rules() -> Vec<AdapterRule> {
    let mut rules = merge_rules(builtin_rules(), &load_community_rules(), &load_user_rules());
    apply_verification_marks(&mut rules);
    rules
}

/// Persist the user's rule list (builtin rules are never written here).
pub fn save_user_rules(rules: &[AdapterRule]) -> Result<(), String> {
    if rules.len() > MAX_RULES {
        return Err(format!("at most {MAX_RULES} user rules are allowed"));
    }
    let path = user_rules_path().ok_or_else(|| "APPDATA is not set".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("E_ADAPTER mkdir: {error}"))?;
    }
    let mut clean = rules.to_vec();
    for rule in &mut clean {
        // The file on disk is input, not a trust authority. Verification is
        // stored separately in adapter-verification.json.
        rule.verified = false;
    }
    let body = serde_json::to_string_pretty(&AdapterFile {
        version: 1,
        rules: clean,
    })
    .map_err(|error| format!("E_ADAPTER encode: {error}"))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, body.as_bytes()).map_err(|error| format!("E_ADAPTER write: {error}"))?;
    std::fs::rename(&temporary, &path).map_err(|error| format!("E_ADAPTER replace: {error}"))?;
    Ok(())
}


/// Execute one rule against one collection and return the raw answer too.
/// Byte offsets are entire-report offsets (byte 0 is the report id) — identical
/// for output, feature and input modes.
pub fn query_rule_with_reply(
    rule: &AdapterRule,
    info: &hid::DeviceInfo,
) -> Result<(Reading, Vec<u8>), String> {
    rule.validate().map_err(|error| format!("E_ADAPTER rule: {error}"))?;
    let query = rule.query_bytes().map_err(|error| format!("E_ADAPTER query: {error}"))?;
    if query.len() > MAX_QUERY_BYTES {
        return Err("E_ADAPTER query is too long".to_string());
    }
    let answer: Vec<u8> = match rule.io.as_str() {
        "output" => {
            let device = hid::open(&info.path)?;
            let mut frame = query;
            let wanted = (info.output_len as usize).max(frame.len());
            frame.resize(wanted, 0);
            device.write_report(&frame)?;
            std::thread::sleep(Duration::from_millis(8));
            let length = (info.input_len as usize).max(64);
            device.read_report(length, rule.timeout())?
        }
        "feature" => {
            let device = hid::open(&info.path)?;
            let mut frame = query;
            let wanted = (info.feature_len as usize).max(frame.len());
            frame.resize(wanted, 0);
            device.set_feature(&frame)?;
            std::thread::sleep(Duration::from_millis(20));
            let length = (info.feature_len as usize).max(frame.len()).max(2);
            device.get_feature(length)?
        }
        "get_feature" => {
            let device = hid::open_passive(&info.path)?;
            let length = (info.feature_len as usize).max(2);
            device.get_feature(length)?
        }
        "get_input" => {
            let device = hid::open_passive(&info.path)?;
            let length = (info.input_len as usize).max(2);
            device.last_input_report(length)?
        }
        "input" => {
            let device = hid::open_passive(&info.path)?;
            let length = (info.input_len as usize).max(64);
            device.read_report(length, rule.timeout())?
        }
        other => return Err(format!("E_ADAPTER unsupported io '{other}'")),
    };
    let reading = rule
        .evaluate(&answer)
        .map_err(|error| format!("E_ADAPTER {}: {}", rule.id, error.text()))?;
    Ok((reading, answer))
}

/// Execute one rule against one collection, returning only the decoded reading.
pub fn query_rule(rule: &AdapterRule, info: &hid::DeviceInfo) -> Result<Reading, String> {
    query_rule_with_reply(rule, info).map(|(reading, _)| reading)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(id: &str, name: &str) -> AdapterRule {
        let text = format!("{{\"id\":\"{id}\",\"name\":\"{name}\",\"vid\":\"1111\",\"pid\":\"2222\",\"usage_page\":\"0xFF00\",\"usage\":\"0x0001\",\"query\":\"01\",\"io\":\"output\",\"kind\":\"mouse\",\"conn\":\"rf\",\"battery\":{{\"offset\":1}}}}");
        parse_rules(&text).unwrap().remove(0)
    }
    #[test]
    fn community_cannot_shadow_builtin_ids_but_user_can_override() {
        let builtin = vec![rule("builtin-a", "Builtin")];
        let community = vec![rule("builtin-a", "Sneaky"), rule("community-b", "Community")];
        let user = vec![rule("builtin-a", "User override"), rule("community-b", "User B")];
        let merged = merge_rules(builtin, &community, &user);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].name, "User override");
        assert_eq!(merged[1].name, "User B");
        let merged2 = merge_rules(vec![rule("builtin-a", "Builtin")], &community, &[]);
        assert_eq!(merged2.len(), 2);
        assert_eq!(merged2[0].name, "Builtin");
        assert_eq!(merged2[1].id, "community-b");
    }
    #[test]
    fn community_file_format_is_a_rules_array_and_validates() {
        assert!(parse_rules(COMMUNITY_BUNDLED).is_ok());
        let bundled = crate::adapter::bundled_community_rules();
        assert!(bundled.len() <= MAX_RULES);
    }

    fn device(path: &str, product: &str) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: path.to_string(),
            key: "device-key".to_string(),
            vid: 0x1111,
            pid: 0x2222,
            product: product.to_string(),
            usage_page: 0xFF00,
            usage: 0x0001,
            input_len: 17,
            output_len: 17,
            feature_len: 0,
            input_report_ids: vec![0],
            output_report_ids: vec![0],
        }
    }

    #[test]
    fn full_matcher_checks_interface_lengths_and_product() {
        let mut constrained = rule("constrained", "Constrained");
        constrained.interface = Some(2);
        constrained.input_len = Some(17);
        constrained.output_len = Some(17);
        constrained.feature_len = Some(0);
        constrained.product_contains = Some("mouse".to_string());
        let right = device(r"\\?\hid#vid_1234&pid_5678&mi_02&col01#abc", "Demo Wireless Mouse");
        let wrong_interface = device(r"\\?\hid#vid_1234&pid_5678&mi_03&col01#abc", "Demo Wireless Mouse");
        let wrong_product = device(r"\\?\hid#vid_1234&pid_5678&mi_02&col01#abc", "Keyboard");
        assert!(rule_matches_info(&constrained, &right));
        assert!(!rule_matches_info(&constrained, &wrong_interface));
        assert!(!rule_matches_info(&constrained, &wrong_product));
        let mut too_short = right.clone();
        too_short.input_len = 16;
        assert!(!rule_matches_info(&constrained, &too_short));
    }

    #[test]
    fn collection_ids_separate_sibling_collections() {
        let a = device(r"\\?\hid#vid_1234&pid_5678&mi_02&col01#abc", "Demo Mouse");
        let b = device(r"\\?\hid#vid_1234&pid_5678&mi_02&col02#abc", "Demo Mouse");
        assert_ne!(collection_id(&a), collection_id(&b));
        assert!(collection_id(&a).starts_with("col-"));
    }

    #[test]
    fn fingerprint_ignores_claimed_verified_flag() {
        let mut rule = rule("fp", "FP");
        let first = rule_fingerprint(&rule);
        rule.verified = true;
        assert_eq!(first, rule_fingerprint(&rule));
        rule.query = "02".to_string();
        assert_ne!(first, rule_fingerprint(&rule));
    }

    #[test]
    fn failure_backoff_ramps_and_is_bounded() {
        assert_eq!(backoff_delay_ms(0), 0);
        assert_eq!(backoff_delay_ms(1), 0);
        assert_eq!(backoff_delay_ms(2), 60_000);
        assert_eq!(backoff_delay_ms(3), 300_000);
        assert_eq!(backoff_delay_ms(4), 900_000);
        assert_eq!(backoff_delay_ms(99), 3_600_000);
    }
}
