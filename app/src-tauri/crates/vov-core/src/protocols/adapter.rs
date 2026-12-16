//! Data-driven adapter rules: a user (or an AI agent) describes one read-only
//! HID query and where the answer carries the level. The executor lives in
//! `vov-hid::adapter`. This module is pure: parse, validate and decode bytes.
//!
//! Contract: a rule sends exactly one fixed query (or none for
//! get_feature / get_input / input) and reads one answer. Nothing here can loop
//! over commands. The rule schema is published to the AI adaptation assistant
//! (app/ui/adapt.js), so keep the field names stable and document every offset
//! as "0-based, counting the report id at byte 0 of the HID report".

use serde::{Deserialize, Serialize};
use serde::de::Error as DeError;

use super::{Error, Reading};

pub const MAX_RULES: usize = 64;
pub const MAX_QUERY_BYTES: usize = 128;
pub const MAX_REPLY_BYTES: usize = 256;
pub const MAX_TIMEOUT_MS: u32 = 3000;
pub const ALLOWED_IO: &[&str] = &["output", "feature", "get_feature", "get_input", "input"];

fn default_io() -> String {
    "output".to_string()
}

fn de_opt_u16<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u16::try_from(value).ok())
            .map(Some)
            .ok_or_else(|| D::Error::custom("expected a 16-bit number")),
        Some(serde_json::Value::String(text)) => parse_u16(&text)
            .map(Some)
            .map_err(D::Error::custom),
        Some(_) => Err(D::Error::custom("expected a number or a hex string")),
    }
}

fn de_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .map(Some)
            .ok_or_else(|| D::Error::custom("expected a number")),
        Some(serde_json::Value::String(text)) => {
            let trimmed = text.trim();
            let parsed = if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
                u32::from_str_radix(hex, 16).ok()
            } else {
                trimmed.parse::<u32>().ok()
            };
            parsed.map(Some).ok_or_else(|| D::Error::custom("expected an offset number"))
        }
        Some(_) => Err(D::Error::custom("expected a number")),
    }
}

/// Parse a 16-bit value written either in decimal or with a 0x prefix.
pub fn parse_u16(text: &str) -> Result<u16, String> {
    let trimmed = text.trim();
    let (digits, radix) = match trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        Some(rest) => (rest, 16),
        None => (trimmed, 16),
    };
    u16::from_str_radix(digits, radix).map_err(|_| format!("not a 16-bit hex value: '{text}'"))
}

fn normalize_u16(text: &str) -> Result<u16, String> {
    parse_u16(text)
}

fn parse_hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '|')) {
        if token.is_empty() {
            continue;
        }
        let digits = token
            .strip_prefix("0x")
            .or_else(|| token.strip_prefix("0X"))
            .unwrap_or(token);
        if digits.is_empty() || digits.len() % 2 != 0 {
            return Err(format!("hex token '{token}' must have an even number of digits"));
        }
        let mut index = 0;
        while index < digits.len() {
            let pair = &digits[index..index + 2];
            let byte = u8::from_str_radix(pair, 16)
                .map_err(|_| format!("'{token}' is not hexadecimal"))?;
            bytes.push(byte);
            index += 2;
        }
    }
    if bytes.is_empty() {
        return Err("no hex bytes".to_string());
    }
    Ok(bytes)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ByteMatch {
    pub offset: u32,
    pub mask: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BatteryField {
    pub offset: u32,
    /// One byte mask, default FF.
    #[serde(default)]
    pub mask: Option<String>,
    /// Multiply the masked raw byte by this, then add `add`. Defaults 1 and 0.
    #[serde(default)]
    pub scale: Option<f64>,
    #[serde(default)]
    pub add: Option<f64>,
    /// XOR the raw byte with 0xFF before masking (some vendors invert replies).
    #[serde(default)]
    pub invert: bool,
}

impl BatteryField {
    fn mask_byte(&self) -> Result<u8, String> {
        match &self.mask {
            None => Ok(0xFF),
            Some(text) => {
                let bytes = parse_hex_bytes(text)?;
                if bytes.len() != 1 {
                    return Err("battery.mask must be exactly one byte, e.g. \"7F\"".to_string());
                }
                Ok(bytes[0])
            }
        }
    }

    pub fn decode(&self, reply: &[u8]) -> Result<u8, Error> {
        let at = self.offset as usize;
        let byte = *reply
            .get(at)
            .ok_or_else(|| Error::short(reply.len(), at + 1))?;
        let mask = self.mask_byte().map_err(Error::no_reading)?;
        if mask == 0 {
            return Err(Error::no_reading("battery mask 00 reads nothing"));
        }
        let byte = if self.invert { !byte } else { byte };
        let raw = (byte & mask) as f64;
        let value = raw * self.scale.unwrap_or(1.0) + self.add.unwrap_or(0.0);
        if !value.is_finite() {
            return Err(Error::no_reading("battery scale produced a non-finite value"));
        }
        let rounded = value.round();
        if !(0.0..=100.0).contains(&rounded) {
            return Err(Error::OutOfRange(rounded as i64));
        }
        Ok(rounded as u8)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlagMatch {
    pub offset: u32,
    pub mask: String,
    pub value: String,
    /// XOR the byte with 0xFF before comparing (some vendors invert the flags).
    #[serde(default)]
    pub invert: bool,
}

impl FlagMatch {
    fn matches(&self, reply: &[u8]) -> Result<bool, Error> {
        let at = self.offset as usize;
        let byte = *reply
            .get(at)
            .ok_or_else(|| Error::short(reply.len(), at + 1))?;
        let byte = if self.invert { !byte } else { byte };
        let mask = parse_hex_bytes(&self.mask).map_err(Error::no_reading)?;
        let value = parse_hex_bytes(&self.value).map_err(Error::no_reading)?;
        if mask.len() != 1 || value.len() != 1 {
            return Err(Error::no_reading("flag mask/value must be one byte"));
        }
        if mask[0] == 0 {
            return Err(Error::no_reading("flag mask 00 matches nothing"));
        }
        Ok((byte & mask[0]) == (value[0] & mask[0]))
    }
}

/// One adapter rule. Every offset is 0-based over the whole HID report as
/// returned by the transport: byte 0 is the report id.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AdapterRule {
    /// Stable lowercase id: [a-z0-9._-], 1..=40 chars.
    pub id: String,
    /// Human name shown in the device table, e.g. "MCHOSE K87".
    pub name: String,
    /// Brand key from app/data/brands.json (empty = infer from the product name).
    #[serde(default)]
    pub brand: String,
    /// Four hex digits, or "*".
    pub vid: String,
    /// Four hex digits, or "*".
    pub pid: String,
    /// Optional HID usage page filter, e.g. "0xFF00" or 65280.
    #[serde(default, deserialize_with = "de_opt_u16")]
    pub usage_page: Option<u16>,
    #[serde(default, deserialize_with = "de_opt_u16")]
    pub usage: Option<u16>,
    /// Optional USB interface number (`MI_xx`, 0-based). None = any.
    #[serde(default)]
    pub interface: Option<u8>,
    /// Optional exact HID report lengths from HidP_GetCaps. None = any.
    #[serde(default)]
    pub input_len: Option<u16>,
    #[serde(default)]
    pub output_len: Option<u16>,
    #[serde(default)]
    pub feature_len: Option<u16>,
    /// Optional case-insensitive substring of the OS product string.
    #[serde(default)]
    pub product_contains: Option<String>,
    /// Output report to send (hex, report id first), or a feature report for io=feature.
    /// Empty for io=get_feature/get_input/input.
    #[serde(default)]
    pub query: String,
    /// output | feature | get_feature | get_input | input
    #[serde(default = "default_io")]
    pub io: String,
    /// mouse | keyboard | headset | gamepad | receiver | unknown
    #[serde(default)]
    pub kind: String,
    /// rf | usb | bt
    #[serde(default = "default_conn")]
    pub conn: String,
    /// Response byte signatures that must all match before a level is trusted.
    #[serde(default)]
    pub expect: Vec<ByteMatch>,
    pub battery: BatteryField,
    /// Flag that is true while charging. When absent the charge state is unknown.
    #[serde(default)]
    pub charging: Option<FlagMatch>,
    /// Flag that is true when the battery is full. A full match counts as on power.
    #[serde(default)]
    pub full: Option<FlagMatch>,
    #[serde(default, deserialize_with = "de_opt_u32")]
    pub timeout_ms: Option<u32>,
    /// Where the bytes came from (official driver, capture, issue link).
    #[serde(default)]
    pub evidence: String,
    /// True only after a real hardware read matched. Imported rules start false.
    #[serde(default)]
    pub verified: bool,
}

fn default_conn() -> String {
    "rf".to_string()
}

impl AdapterRule {
    /// Output/Feature writes are active queries to the device, even when the
    /// protocol meaning is "read battery". Treat them as the risky class.
    pub fn is_active(&self) -> bool {
        matches!(self.io.as_str(), "output" | "feature")
    }

    pub fn timeout(&self) -> u32 {
        self.timeout_ms.unwrap_or(500).min(MAX_TIMEOUT_MS)
    }

    pub fn query_bytes(&self) -> Result<Vec<u8>, String> {
        if self.query.trim().is_empty() {
            Ok(Vec::new())
        } else {
            parse_hex_bytes(&self.query)
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 40
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
        {
            return Err(format!(
                "id '{}' must be 1..=40 chars of lowercase a-z, 0-9, '.', '_' or '-'",
                self.id
            ));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 64 {
            return Err("name must be 1..=64 characters".to_string());
        }
        for (label, value) in [("vid", &self.vid), ("pid", &self.pid)] {
            if value != "*" && normalize_u16(value).is_err() {
                return Err(format!("{label} '{}' must be four hex digits or '*'", value));
            }
        }
        if !ALLOWED_IO.contains(&self.io.as_str()) {
            return Err(format!(
                "io '{}' is not one of {}",
                self.io,
                ALLOWED_IO.join(", ")
            ));
        }
        if self.is_active() {
            if self.vid == "*" || self.pid == "*" {
                return Err(format!(
                    "io '{}' is an active query and must use an exact vid and pid; wildcards are only allowed for passive readers",
                    self.io
                ));
            }
            if self.usage_page.is_none() || self.usage.is_none() {
                return Err(format!(
                    "io '{}' is an active query and must pin both usage_page and usage collection filters",
                    self.io
                ));
            }
        }
        if let Some(product) = &self.product_contains {
            if product.trim().is_empty() {
                return Err("product_contains must not be empty when present".to_string());
            }
        }
        if matches!(self.kind.as_str(), "" | "unknown") {
            // allowed: scan falls back to the collection's own usage
        } else if !matches!(
            self.kind.as_str(),
            "mouse" | "keyboard" | "headset" | "gamepad" | "receiver"
        ) {
            return Err(format!("kind '{}' is not a device type", self.kind));
        }
        if !matches!(self.conn.as_str(), "rf" | "usb" | "bt") {
            return Err(format!("conn '{}' must be rf, usb or bt", self.conn));
        }
        let needs_query = matches!(self.io.as_str(), "output" | "feature");
        match self.query_bytes() {
            Ok(bytes) => {
                if needs_query && bytes.is_empty() {
                    return Err(format!("io '{}' needs a non-empty query", self.io));
                }
                if !bytes.is_empty() && bytes.len() > MAX_QUERY_BYTES {
                    return Err(format!(
                        "query is {} bytes; at most {MAX_QUERY_BYTES} are allowed",
                        bytes.len()
                    ));
                }
            }
            Err(error) => return Err(format!("query: {error}")),
        }
        if self.io != "output" && self.io != "feature" && !self.query.trim().is_empty() {
            // not harmful, but a get_* / input rule never sends: reject to avoid
            // the author believing a query reaches the device.
            return Err(format!("io '{}' never sends; leave query empty", self.io));
        }
        for (index, item) in self.expect.iter().enumerate() {
            if item.offset as usize >= MAX_REPLY_BYTES {
                return Err(format!("expect[{index}].offset is too large"));
            }
            let mask = parse_hex_bytes(&item.mask).map_err(|e| format!("expect[{index}].mask: {e}"))?;
            let value = parse_hex_bytes(&item.value).map_err(|e| format!("expect[{index}].value: {e}"))?;
            if mask.len() != 1 || value.len() != 1 {
                return Err(format!("expect[{index}] mask/value must be one byte"));
            }
            if mask[0] == 0 {
                return Err(format!("expect[{index}].mask must be non-zero"));
            }
        }
        if self.battery.offset as usize >= MAX_REPLY_BYTES {
            return Err("battery.offset is too large".to_string());
        }
        if self.battery.mask_byte()? == 0 {
            return Err("battery.mask must be non-zero".to_string());
        }
        let scale = self.battery.scale.unwrap_or(1.0);
        if !scale.is_finite() || scale <= 0.0 {
            return Err("battery.scale must be a positive finite number".to_string());
        }
        if let Some(flag) = &self.charging {
            for (label, text) in [("mask", &flag.mask), ("value", &flag.value)] {
                let bytes = parse_hex_bytes(text).map_err(|e| format!("charging.{label}: {e}"))?;
                if bytes.len() != 1 {
                    return Err(format!("charging.{label} must be one byte"));
                }
            }
            if flag.offset as usize >= MAX_REPLY_BYTES {
                return Err("charging.offset is too large".to_string());
            }
            if parse_hex_bytes(&flag.mask).ok().and_then(|bytes| bytes.first().copied()) == Some(0) {
                return Err("charging.mask must be non-zero".to_string());
            }
        }
        if let Some(flag) = &self.full {
            for (label, text) in [("mask", &flag.mask), ("value", &flag.value)] {
                let bytes = parse_hex_bytes(text).map_err(|e| format!("full.{label}: {e}"))?;
                if bytes.len() != 1 {
                    return Err(format!("full.{label} must be one byte"));
                }
            }
            if flag.offset as usize >= MAX_REPLY_BYTES {
                return Err("full.offset is too large".to_string());
            }
            if parse_hex_bytes(&flag.mask).ok().and_then(|bytes| bytes.first().copied()) == Some(0) {
                return Err("full.mask must be non-zero".to_string());
            }
        }
        Ok(())
    }

    pub fn normalized(mut self) -> Result<Self, String> {
        self.vid = self.vid.trim().to_ascii_uppercase();
        self.pid = self.pid.trim().to_ascii_uppercase();
        self.io = self.io.trim().to_ascii_lowercase();
        self.kind = self.kind.trim().to_ascii_lowercase();
        self.conn = self.conn.trim().to_ascii_lowercase();
        self.id = self.id.trim().to_ascii_lowercase();
        if let Some(product) = self.product_contains.take() {
            let trimmed = product.trim();
            if !trimmed.is_empty() {
                self.product_contains = Some(trimmed.to_string());
            }
        }
        self.validate()?;
        Ok(self)
    }

    /// Full matcher used by the live scanner and by the adapter test command.
    /// Optional constraints are strictly checked when present: a missing OS
    /// descriptor value never satisfies an explicit length/interface guard.
    #[allow(clippy::too_many_arguments)]
    pub fn matches_device(
        &self,
        vid: u16,
        pid: u16,
        usage_page: u16,
        usage: u16,
        interface: Option<u8>,
        input_len: Option<u16>,
        output_len: Option<u16>,
        feature_len: Option<u16>,
        product: &str,
    ) -> bool {
        let vid_ok = self.vid == "*" || normalize_u16(&self.vid).ok() == Some(vid);
        let pid_ok = self.pid == "*" || normalize_u16(&self.pid).ok() == Some(pid);
        if !vid_ok || !pid_ok {
            return false;
        }
        if let Some(want) = self.usage_page {
            if want != usage_page {
                return false;
            }
        }
        if let Some(want) = self.usage {
            if want != usage {
                return false;
            }
        }
        if let Some(want) = self.interface {
            if interface != Some(want) {
                return false;
            }
        }
        if let Some(want) = self.input_len {
            if input_len != Some(want) {
                return false;
            }
        }
        if let Some(want) = self.output_len {
            if output_len != Some(want) {
                return false;
            }
        }
        if let Some(want) = self.feature_len {
            if feature_len != Some(want) {
                return false;
            }
        }
        if let Some(needle) = &self.product_contains {
            if !product.to_lowercase().contains(&needle.to_lowercase()) {
                return false;
            }
        }
        true
    }

    /// Announcement-only shortcut for callers that only know the four basic
    /// fields. Live code must use `matches_device` so interface/length/product
    /// guards are not silently skipped.
    pub fn matches_collection(&self, vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
        self.matches_device(vid, pid, usage_page, usage, None, None, None, None, "")
    }

    /// Decode one reply. Never guesses: a failed signature or an out-of-range
    /// level is an error, not 0%.
    pub fn evaluate(&self, reply: &[u8]) -> Result<Reading, Error> {
        for item in &self.expect {
            let at = item.offset as usize;
            let byte = *reply
                .get(at)
                .ok_or_else(|| Error::short(reply.len(), at + 1))?;
            let mask = parse_hex_bytes(&item.mask).map_err(Error::no_reading)?;
            let value = parse_hex_bytes(&item.value).map_err(Error::no_reading)?;
            if (byte & mask[0]) != (value[0] & mask[0]) {
                return Err(Error::unexpected(format!(
                    "byte {at} is {:02X}, expected {:02X} under mask {:02X}",
                    byte, value[0], mask[0]
                )));
            }
        }
        let battery = self.battery.decode(reply)?;
        let charging = match &self.charging {
            None => None,
            Some(flag) => Some(flag.matches(reply)?),
        };
        let full = match &self.full {
            None => false,
            Some(flag) => flag.matches(reply)?,
        };
        let charging = match (charging, full) {
            (Some(_flag), true) => Some(true),
            (Some(flag), false) => Some(flag),
            (None, true) => Some(true),
            (None, false) => None,
        };
        let note = format!(
            "adapter {} level {}%{}{}",
            self.id,
            battery,
            match charging {
                Some(true) => " charging",
                Some(false) => " not charging",
                None => " charge unknown",
            },
            if full { " full" } else { "" }
        );
        let mut reading = Reading::new(battery, charging, note);
        reading.charging = charging;
        Ok(reading)
    }
}

/// The persisted file: {"version":1,"rules":[...]}. Parsing also accepts a bare
/// array or a single rule object so an agent answer can be imported directly.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterFile {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub rules: Vec<AdapterRule>,
}

fn default_version() -> u32 {
    1
}

fn raw_rules_from_json(text: &str) -> Result<Vec<AdapterRule>, String> {
    match serde_json::from_str::<AdapterFile>(text) {
        Ok(file) => Ok(file.rules),
        Err(file_error) => match serde_json::from_str::<Vec<AdapterRule>>(text) {
            Ok(rules) => Ok(rules),
            Err(_) => match serde_json::from_str::<AdapterRule>(text) {
                Ok(rule) => Ok(vec![rule]),
                Err(_) => Err(format!("not an adapter rule file: {file_error}")),
            },
        },
    }
}

/// Chat agents often wrap the JSON block in prose; strip markdown fences and
/// stray trailing commas before retrying. Never invents data — only syntax.
fn clean_json_candidate(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escape = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escape { escape = false; } else if c == '\\' { escape = true; } else if c == '"' { in_string = false; }
            continue;
        }
        if c == '"' { in_string = true; out.push(c); continue; }
        if c == ',' {
            let mut look = chars.clone();
            while matches!(look.peek(), Some(ch) if ch.is_whitespace()) { look.next(); }
            if matches!(look.peek(), Some('}') | Some(']')) { continue; }
        }
        out.push(c);
    }
    out
}

fn fenced_json_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let Some(body_start) = after.find('\n') else { break };
        let body = &after[body_start + 1..];
        let Some(stop) = body.find("```") else { break };
        out.push(body[..stop].trim().to_string());
        rest = &body[stop + 3..];
    }
    out
}

fn outer_json_slice(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().position(|c| *c == '{' || *c == '[')?;
    let end = chars.iter().rposition(|c| *c == '}' || *c == ']')?;
    if end <= start { return None; }
    Some(chars[start..=end].iter().collect())
}

pub fn parse_rules(text: &str) -> Result<Vec<AdapterRule>, String> {
    let base = text.trim_start_matches('\u{feff}').replace('\u{200b}', "");
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return Err("empty adapter rule text".to_string());
    }
    let mut candidates: Vec<String> = vec![trimmed.to_string()];
    candidates.extend(fenced_json_blocks(trimmed));
    if let Some(outer) = outer_json_slice(trimmed) { candidates.push(outer); }
    let mut last_error = String::new();
    let mut tried: std::collections::HashSet<String> = std::collections::HashSet::new();
    for candidate in candidates {
        let first = candidate.trim().to_string();
        if first.is_empty() { continue; }
        for variant in [first.clone(), clean_json_candidate(&first)] {
            if !tried.insert(variant.clone()) { continue; }
            match raw_rules_from_json(&variant) {
                Ok(raw) => {
                    let mut rules: Vec<AdapterRule> = Vec::new();
                    for rule in raw {
                    let mut rule = rule.normalized()?;
                    // Never trust a rule's claimed verification; only a live
                    // local test receipt written by VOV can mark it verified.
                    rule.verified = false;
                        if rules.iter().any(|other| other.id == rule.id) {
                            return Err(format!("duplicate rule id '{}'", rule.id));
                        }
                        rules.push(rule);
                    }
                    if rules.len() > MAX_RULES {
                        return Err("at most MAX_RULES adapter rules are allowed".to_string());
                    }
                    return Ok(rules);
                }
                Err(error) => last_error = error,
            }
        }
    }
    Err(format!("{last_error}（提示：可直接粘贴 Agent 的 ```json 代码块；代码围栏、前后说明文字和尾随逗号会自动忽略）"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AdapterRule {
        serde_json::from_str(
            r##"{
              "id":"demo-mouse","name":"Demo Mouse","brand":"demo",
              "vid":"1234","pid":"5678","usage_page":"0xFF00","usage":"0x0001",
              "query":"0x5A 0x81 0x00","io":"output",
              "expect":[{"offset":0,"mask":"0xFF","value":"0xA1"}],
              "battery":{"offset":6,"mask":"0x7F"},
              "charging":{"offset":6,"mask":"0x80","value":"0x80"},
              "kind":"mouse","conn":"rf","verified":false
            }"##,
        )
        .expect("sample rule must parse")
    }

    #[test]
    fn a_rule_decodes_level_and_charge_flag() {
        let rule = sample().normalized().unwrap();
        let reply = [0xA1, 0, 0, 0, 0, 0, 0x80 | 64, 0];
        let reading = rule.evaluate(&reply).unwrap();
        assert_eq!(reading.battery, 64);
        assert_eq!(reading.charging, Some(true));
    }

    #[test]
    fn a_wrong_signature_is_rejected_not_guessed() {
        let rule = sample();
        let reply = [0xA0, 0, 0, 0, 0, 0, 64, 0];
        assert!(rule.evaluate(&reply).is_err());
    }

    #[test]
    fn a_level_above_100_is_out_of_range() {
        let rule = sample();
        let reply = [0xA1, 0, 0, 0, 0, 0, 50, 0];
        let mut bad = rule.clone();
        bad.battery.scale = Some(5.0);
        assert!(matches!(bad.evaluate(&reply), Err(Error::OutOfRange(_))));
    }

    #[test]
    fn a_short_reply_is_a_short_report() {
        let rule = sample();
        assert!(matches!(rule.evaluate(&[0xA1]), Err(Error::ShortReport { .. })));
    }

    #[test]
    fn invalid_ids_and_missing_queries_are_rejected() {
        let mut rule = sample();
        rule.id = "Bad Id".into();
        assert!(rule.validate().is_err());
        let mut rule = sample();
        rule.query = String::new();
        assert!(rule.validate().is_err());
        let mut rule = sample();
        rule.io = "get_feature".into();
        assert!(rule.validate().is_err());
        rule.query = String::new();
        assert!(rule.validate().is_ok());
    }

    #[test]
    fn the_file_accepts_an_object_an_array_and_a_single_rule() {
        let one = sample();
        let json = serde_json::to_string(&one).unwrap();
        assert_eq!(parse_rules(&json).unwrap().len(), 1);
        assert_eq!(parse_rules(&format!("[{json}]")).unwrap().len(), 1);
        assert_eq!(parse_rules(&format!("{{\"version\":1,\"rules\":[{json}]}}")).unwrap().len(), 1);
    }

    #[test]
    fn duplicates_are_rejected() {
        let one = sample();
        let json = serde_json::to_string(&one).unwrap();
        assert!(parse_rules(&format!("[{json},{json}]")).is_err());
    }

    #[test]
    fn matching_respects_vid_pid_and_optional_usage() {
        let rule = sample().normalized().unwrap();
        assert!(rule.matches_collection(0x1234, 0x5678, 0xFF00, 0x0001));
        assert!(!rule.matches_collection(0x1234, 0x5678, 0xFF01, 0x0001));
        assert!(!rule.matches_collection(0x1234, 0x9999, 0xFF00, 0x0001));
    }

    #[test]
    fn wildcard_matches_any_pid() {
        let mut rule = sample();
        rule.pid = "*".into();
        assert!(rule.matches_collection(0x1234, 0x0001, 0xFF00, 0x0001));
    }

    #[test]
    fn active_queries_reject_wildcards_and_missing_usage_filters() {
        let mut wildcard = sample();
        wildcard.pid = "*".into();
        assert!(wildcard.validate().is_err(), "active wildcard rule must be rejected");

        let mut no_usage = sample();
        no_usage.usage_page = None;
        assert!(no_usage.validate().is_err(), "active rule without usage_page must be rejected");

        let mut passive = sample();
        passive.pid = "*".into();
        passive.io = "get_input".into();
        passive.query = String::new();
        assert!(passive.validate().is_ok(), "passive wildcard readers remain possible when constrained elsewhere");
    }

    #[test]
    fn device_constraints_select_one_exact_collection() {
        let mut rule = sample();
        rule.interface = Some(2);
        rule.input_len = Some(17);
        rule.output_len = Some(17);
        rule.feature_len = Some(0);
        rule.product_contains = Some("mouse".into());
        rule.validate().unwrap();
        assert!(rule.matches_device(
            0x1234, 0x5678, 0xFF00, 0x0001, Some(2), Some(17), Some(17), Some(0), "Demo Wireless Mouse"
        ));
        assert!(!rule.matches_device(
            0x1234, 0x5678, 0xFF00, 0x0001, Some(3), Some(17), Some(17), Some(0), "Demo Wireless Mouse"
        ));
        assert!(!rule.matches_device(
            0x1234, 0x5678, 0xFF00, 0x0001, Some(2), Some(18), Some(17), Some(0), "Demo Wireless Mouse"
        ));
        assert!(!rule.matches_device(
            0x1234, 0x5678, 0xFF00, 0x0001, Some(2), Some(17), Some(17), Some(0), "Other Device"
        ));
    }

    #[test]
    fn parsing_ignores_an_agent_claimed_verified_flag() {
        let mut rule = sample();
        rule.verified = true;
        let json = serde_json::to_string(&rule).unwrap();
        let parsed = parse_rules(&json).unwrap();
        assert!(!parsed[0].verified, "external rule text must not self-certify verification");
    }

    #[test]
    fn fenced_json_blocks_are_accepted() {
        let rule = sample();
        let json = serde_json::to_string_pretty(&rule).unwrap();
        let reply = format!("这是适配规则：\n\n```json\n{json}\n```\n\n请实测。");
        let got = parse_rules(&reply).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "demo-mouse");
        let fenced_rules = format!("```json\n{{\"version\":1,\"rules\":[{json}]}}\n```");
        assert_eq!(parse_rules(&fenced_rules).unwrap().len(), 1);
    }

    #[test]
    fn trailing_commas_and_surrounding_prose_are_tolerated() {
        let text = "Agent 的回答：\n{\"version\":1,\"rules\":[{ \"id\":\"demo-mouse\", \"name\":\"Demo Mouse\", \"vid\":\"1234\", \"pid\":\"5678\", \"usage_page\":\"0xFF00\", \"usage\":\"0x0001\", \"query\":\"01\", \"io\":\"output\", \"kind\":\"mouse\", \"conn\":\"rf\", \"battery\":{\"offset\":1,}, },],}";
        let rules = parse_rules(text).unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].battery.offset, 1);
    }

}
