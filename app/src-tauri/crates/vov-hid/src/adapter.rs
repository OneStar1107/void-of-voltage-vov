//! Execute data-driven adapter rules against live HID collections, and keep the
//! user's imported rules under %APPDATA%\\VOV\\adapters.json.
//!
//! Safety: a rule sends exactly one fixed query per call (or zero writes for the
//! get_* / input io modes) and reads one answer. Nothing in this module can loop
//! over commands or alter a device setting. The pure validation and decoding
//! lives in \`vov_core::protocols::adapter\`.

use std::path::PathBuf;
use std::time::Duration;

use vov_core::protocols::adapter::{
    parse_rules, AdapterFile, AdapterRule, MAX_QUERY_BYTES, MAX_RULES,
};
use vov_core::protocols::Reading;

use crate::hid;

const BUILTIN: &str = include_str!("../../../../data/adapters.json");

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
        Ok(rules) => rules,
        Err(error) => {
            eprintln!("E_ADAPTER user: {error}");
            Vec::new()
        }
    }
}

/// Builtin rules plus user rules; a user rule with the same id replaces the
/// builtin one. At most MAX_RULES entries reach the scanner.
pub fn load_rules() -> Vec<AdapterRule> {
    let mut rules = builtin_rules();
    for user in load_user_rules() {
        if let Some(existing) = rules.iter_mut().find(|rule| rule.id == user.id) {
            *existing = user;
        } else if rules.len() < MAX_RULES {
            rules.push(user);
        }
    }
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
    let body = serde_json::to_string_pretty(&AdapterFile {
        version: 1,
        rules: rules.to_vec(),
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
            let device = hid::open(&info.path)?;
            let length = (info.feature_len as usize).max(2);
            device.get_feature(length)?
        }
        "get_input" => {
            let device = hid::open(&info.path)?;
            let length = (info.input_len as usize).max(2);
            device.last_input_report(length)?
        }
        "input" => {
            let device = hid::open(&info.path)?;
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
