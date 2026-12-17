//! Unified read-only diagnostic report (`#VOV-DIAG v1`).
//!
//! Everything here is pure and dependency-free so the snapshot shared by the
//! diagnostics panel, the AI adapter assistant and the legacy `diag_text`
//! field is rendered by one state-free generator. Redaction happens before
//! any truncation; the 96 KiB report cap and 1000-byte line cap are hard
//! guarantees of the returned text.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_REPORT_BYTES: usize = 96 * 1024;
pub const MAX_LINE_BYTES: usize = 1000;

const MAX_HINTS_FIELD_BYTES: usize = 200;
const MAX_ID_BYTES: usize = 96;
const MAX_NAME_BYTES: usize = 256;
const MAX_VIDPID_BYTES: usize = 32;
const MAX_KIND_BYTES: usize = 32;
const MAX_CONN_BYTES: usize = 32;
const MAX_PROVIDER_BYTES: usize = 96;
const MAX_POWER_BYTES: usize = 48;

/// Optional hints supplied by the adapter/ticket flow. Missing fields are
/// rendered as empty strings, never inherited from a previous request.
#[derive(Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagHints {
    pub brand: Option<String>,
    pub model: Option<String>,
    pub conn: Option<String>,
    pub kind: Option<String>,
}

/// Result returned by every diagnostic Tauri command.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiagSession {
    pub session_id: String,
    pub report: String,
    pub bytes: usize,
    pub interfaces: usize,
    pub devices: usize,
    pub truncated: bool,
}

/// One locally generated ticket reference. It is a local reference only, not
/// a server-issued receipt.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TicketRecord {
    pub ref_id: String,
    pub kind: String,
    pub title: String,
    pub channel: String,
    pub created_at: u64,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TicketResult {
    pub ref_id: String,
    pub records: Vec<TicketRecord>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagMode {
    Snapshot,
    Guided,
}

impl DiagMode {
    pub fn as_str(self) -> &'static str {
        match self {
            DiagMode::Snapshot => "snapshot",
            DiagMode::Guided => "guided",
        }
    }
}

/// Stages accepted by `vov_diag_stage` / `vov_diag_finish`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagStage {
    BeforeDisconnect,
    Baseline,
    PowerOff,
    PowerOn,
    Plugged,
    Unplugged,
    Reconnected,
    Finish,
}

impl DiagStage {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "before_disconnect" => Some(DiagStage::BeforeDisconnect),
            "baseline" => Some(DiagStage::Baseline),
            "power_off" => Some(DiagStage::PowerOff),
            "power_on" => Some(DiagStage::PowerOn),
            "plugged" => Some(DiagStage::Plugged),
            "unplugged" => Some(DiagStage::Unplugged),
            "reconnected" => Some(DiagStage::Reconnected),
            "finish" => Some(DiagStage::Finish),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DiagStage::BeforeDisconnect => "before_disconnect",
            DiagStage::Baseline => "baseline",
            DiagStage::PowerOff => "power_off",
            DiagStage::PowerOn => "power_on",
            DiagStage::Plugged => "plugged",
            DiagStage::Unplugged => "unplugged",
            DiagStage::Reconnected => "reconnected",
            DiagStage::Finish => "finish",
        }
    }
}

impl std::fmt::Display for DiagStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One device row reduced to the whitelisted fields of the report.
/// `id` is VOV's own stable id, never a device interface path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagDevice {
    pub id: String,
    pub name: String,
    pub vidpid: String,
    pub kind: String,
    pub conn: String,
    pub provider: String,
    pub battery: Option<i32>,
    pub power: String,
    pub hidden: bool,
}

/// One recorded guided step. A reference percentage, when present, is
/// rendered immediately after its stage line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagEvent {
    pub stage: DiagStage,
    pub skipped: bool,
    pub devices: usize,
    pub ms: u64,
    pub ref_pct: Option<u8>,
}

/// Environment metadata printed on the second line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagMeta {
    pub version: String,
    pub windows: String,
    pub arch: String,
    pub utc: String,
}

impl Default for DiagMeta {
    fn default() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            windows: "unknown".to_string(),
            arch: arch_label(std::env::consts::ARCH).to_string(),
            utc: unix_ms().to_string(),
        }
    }
}

impl DiagMeta {
    /// Current process metadata. The Windows build is supplied by the shell;
    /// the domain crate does not depend on Win32 APIs.
    pub fn current() -> Self {
        let mut meta = Self::default();
        meta.utc = unix_ms().to_string();
        meta
    }

    pub fn with_windows(mut self, build: &str) -> Self {
        self.windows = build.to_string();
        self
    }
}

/// Rendered report plus the counters the Tauri layer returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedDiag {
    pub text: String,
    pub bytes: usize,
    pub interfaces: usize,
    pub devices: usize,
    pub truncated: bool,
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

fn arch_label(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "x64" | "x86_64" | "amd64" => "x64",
        "x86" | "i386" | "i586" | "i686" => "x86",
        "arm64" | "aarch64" => "arm64",
        _ => "unknown",
    }
}

/// `ref_pct` is accepted only in 0..=100. The command layer calls this before
/// touching a session so invalid input never mutates a report.
pub fn validate_ref_pct(pct: Option<u8>) -> Result<(), String> {
    match pct {
        Some(value) if value > 100 => Err(format!(
            "E_DIAG_REF: user_reported_pct must be 0..=100 (got {value})"
        )),
        _ => Ok(()),
    }
}

fn is_invisible(ch: char) -> bool {
    matches!(ch, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{FEFF}')
        || ('\u{200B}'..='\u{200F}').contains(&ch)
        || ('\u{202A}'..='\u{202E}').contains(&ch)
        || ('\u{2060}'..='\u{206F}').contains(&ch)
        || ('\u{FFF9}'..='\u{FFFB}').contains(&ch)
}

fn is_hex(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

/// Matches the contract's MAC / serial style pattern: at least six groups of
/// two hex digits separated by `:` or `-` (e.g. AA:BB:CC:DD:EE:FF).
fn has_hex_serial(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut index = 0usize;
    while index + 2 <= bytes.len() {
        if is_hex(bytes[index]) && is_hex(bytes[index + 1]) {
            let mut groups = 1usize;
            let mut cursor = index + 2;
            while cursor + 2 < bytes.len() {
                let separator = bytes[cursor];
                if (separator == b':' || separator == b'-')
                    && is_hex(bytes[cursor + 1])
                    && is_hex(bytes[cursor + 2])
                {
                    groups += 1;
                    cursor += 3;
                } else {
                    break;
                }
            }
            if groups >= 6 {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn has_windows_user_dir(lower: &[u8]) -> bool {
    let mut index = 0usize;
    while index + 9 <= lower.len() {
        if lower[index].is_ascii_alphabetic()
            && lower[index + 1] == b':'
            && (lower[index + 2] == b'\\' || lower[index + 2] == b'/')
            && &lower[index + 3..index + 8] == b"users"
            && (lower[index + 8] == b'\\' || lower[index + 8] == b'/')
        {
            return true;
        }
        index += 1;
    }
    false
}

fn contains_sensitive(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("\\\\?\\")
        || lower.contains("//?/")
        || lower.contains("hid#vid_")
        || lower.contains("usb#vid_")
    {
        return true;
    }
    has_windows_user_dir(lower.as_bytes()) || has_hex_serial(raw)
}

fn truncate_utf8(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_string();
    }
    let mut end = 0usize;
    for (index, ch) in raw.char_indices() {
        let next = index + ch.len_utf8();
        if next > max_bytes {
            break;
        }
        end = next;
    }
    raw[..end].to_string()
}

/// Redact first, then normalise quotes/control characters/whitespace, then
/// truncate. Re-checking `contains_sensitive` after normalisation catches a
/// secret split by bidi or zero-width characters.
fn clean_field(raw: &str, max_bytes: usize) -> String {
    if contains_sensitive(raw) {
        return "[redacted]".to_string();
    }
    let mut out = String::new();
    let mut pending_space = false;
    for ch in raw.chars() {
        if ch.is_control() || ch.is_whitespace() || is_invisible(ch) {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        if ch == '"' {
            out.push('\'');
        } else {
            out.push(ch);
        }
    }
    if contains_sensitive(&out) {
        return "[redacted]".to_string();
    }
    truncate_utf8(&out, max_bytes)
}

fn clean_token(raw: &str, fallback: &str) -> String {
    let token: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '+'))
        .take(32)
        .collect();
    if token.is_empty() {
        fallback.to_string()
    } else {
        token
    }
}

fn cap_line(line: String) -> String {
    if line.len() <= MAX_LINE_BYTES {
        line
    } else {
        truncate_utf8(&line, MAX_LINE_BYTES)
    }
}

fn hints_line(hints: &DiagHints) -> String {
    let field = |value: &Option<String>| -> String {
        clean_field(value.as_deref().unwrap_or(""), MAX_HINTS_FIELD_BYTES)
    };
    cap_line(format!(
        "[hints] brand=\"{}\" model=\"{}\" conn=\"{}\" kind=\"{}\"",
        field(&hints.brand),
        field(&hints.model),
        field(&hints.conn),
        field(&hints.kind)
    ))
}

fn meta_line(meta: &DiagMeta) -> String {
    format!(
        "VOV={} Windows={} arch={} utc={} read_only=1 telemetry=0 network=0",
        clean_token(&meta.version, "unknown"),
        clean_token(&meta.windows, "unknown"),
        arch_label(&meta.arch),
        clean_token(&meta.utc, "0")
    )
}

fn device_line(device: &DiagDevice) -> String {
    let id = clean_field(&device.id, MAX_ID_BYTES);
    let name = clean_field(&device.name, MAX_NAME_BYTES);
    let vidpid = clean_field(&device.vidpid, MAX_VIDPID_BYTES);
    let kind = clean_field(&device.kind, MAX_KIND_BYTES);
    let conn = clean_field(&device.conn, MAX_CONN_BYTES);
    let provider = clean_field(&device.provider, MAX_PROVIDER_BYTES);
    let power_raw = if device.power.trim().is_empty() {
        "unknown"
    } else {
        device.power.as_str()
    };
    let power = clean_field(power_raw, MAX_POWER_BYTES);
    let battery = match device.battery {
        Some(value) if (0..=100).contains(&value) => value.to_string(),
        _ => "null".to_string(),
    };
    cap_line(format!(
        "device id=\"{}\" name=\"{}\" vidpid=\"{}\" kind=\"{}\" conn=\"{}\" provider=\"{}\" battery={} power=\"{}\" hidden=0",
        id, name, vidpid, kind, conn, provider, battery, power
    ))
}

#[allow(clippy::too_many_arguments)]
fn assemble_report(
    mode: DiagMode,
    devices_count: usize,
    interfaces: usize,
    hints_line: Option<&str>,
    content: &[String],
    stage_count: usize,
    ms: u64,
    meta: &DiagMeta,
    truncated: bool,
) -> (String, usize) {
    let trunc_flag = if truncated { 1 } else { 0 };
    let first = format!(
        "#VOV-DIAG v1 mode={} devices={} interfaces={} ms={} trunc={}",
        mode.as_str(),
        devices_count,
        interfaces,
        ms,
        trunc_flag
    );
    let mut base: Vec<String> = Vec::with_capacity(content.len() + 9);
    base.push(first);
    base.push(meta_line(meta));
    if let Some(hints) = hints_line {
        base.push(cap_line(hints.to_string()));
    }
    base.push("[snapshot]".to_string());
    for line in content {
        base.push(cap_line(line.clone()));
    }
    if truncated {
        base.push("[truncated]".to_string());
    }
    let mut guess = 0usize;
    for _ in 0..64 {
        let coverage = format!(
            "[coverage] devices={} stages={} bytes={} truncated={}",
            devices_count, stage_count, guess, trunc_flag
        );
        let mut all = base.clone();
        all.push(coverage);
        all.push("[end]".to_string());
        let text = all.join("\n");
        let len = text.len();
        if len == guess {
            return (text, len);
        }
        guess = len;
    }
    let coverage = format!(
        "[coverage] devices={} stages={} bytes={} truncated={}",
        devices_count, stage_count, guess, trunc_flag
    );
    let mut all = base;
    all.push(coverage);
    all.push("[end]".to_string());
    let text = all.join("\n");
    let len = text.len();
    (text, len)
}

/// Render a complete report. `content` is ordered as snapshot rows first, then
/// guided stage/reference events. If the full text exceeds 96 KiB, a prefix of
/// whole lines is kept, `[truncated]` is inserted before `[coverage]`, and both
/// truncation flags become 1. Counters still describe the full capture.
pub fn render_report(
    mode: DiagMode,
    devices: &[DiagDevice],
    interfaces: usize,
    hints: Option<&DiagHints>,
    events: &[DiagEvent],
    ms: u64,
    meta: &DiagMeta,
) -> RenderedDiag {
    let devices_count = devices.iter().filter(|device| !device.hidden).count();
    let stage_count = events.len();
    let rendered_hints = hints.map(hints_line);
    let mut content: Vec<String> = Vec::new();
    for device in devices.iter().filter(|device| !device.hidden) {
        content.push(device_line(device));
    }
    for event in events {
        content.push(cap_line(format!(
            "[stage] {} skipped={} devices={} ms={}",
            event.stage.as_str(),
            if event.skipped { 1 } else { 0 },
            event.devices,
            event.ms
        )));
        if let Some(pct) = event.ref_pct {
            if pct <= 100 {
                content.push(format!("[reference] user_reported_pct={pct}"));
            }
        }
    }
    let hints_ref = rendered_hints.as_deref();
    let (full_text, full_len) = assemble_report(
        mode,
        devices_count,
        interfaces,
        hints_ref,
        &content,
        stage_count,
        ms,
        meta,
        false,
    );
    if full_len <= MAX_REPORT_BYTES {
        return RenderedDiag {
            text: full_text,
            bytes: full_len,
            interfaces,
            devices: devices_count,
            truncated: false,
        };
    }
    let mut low = 0usize;
    let mut high = content.len();
    while low < high {
        let mid = low + (high - low + 1) / 2;
        let (_, len) = assemble_report(
            mode,
            devices_count,
            interfaces,
            hints_ref,
            &content[..mid],
            stage_count,
            ms,
            meta,
            true,
        );
        if len <= MAX_REPORT_BYTES {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let (text, bytes) = assemble_report(
        mode,
        devices_count,
        interfaces,
        hints_ref,
        &content[..low],
        stage_count,
        ms,
        meta,
        true,
    );
    RenderedDiag {
        text,
        bytes,
        interfaces,
        devices: devices_count,
        truncated: true,
    }
}

/// Convenience renderer with [DiagMeta::current] for snapshot callers in the
/// domain crate (for example the legacy `diag_text` field).
pub fn snapshot_report(
    devices: &[DiagDevice],
    interfaces: usize,
    hints: Option<&DiagHints>,
    ms: u64,
) -> RenderedDiag {
    render_report(
        DiagMode::Snapshot,
        devices,
        interfaces,
        hints,
        &[],
        ms,
        &DiagMeta::current(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> DiagMeta {
        DiagMeta {
            version: env!("CARGO_PKG_VERSION").to_string(),
            windows: "26100".to_string(),
            arch: "x64".to_string(),
            utc: "1700000000000".to_string(),
        }
    }

    fn device(id: &str, name: &str, battery: Option<i32>) -> DiagDevice {
        DiagDevice {
            id: id.to_string(),
            name: name.to_string(),
            vidpid: "046D:C539".to_string(),
            kind: "mouse".to_string(),
            conn: "rf".to_string(),
            provider: "HID++".to_string(),
            battery,
            power: "ok".to_string(),
            hidden: false,
        }
    }

    fn event(
        stage: DiagStage,
        skipped: bool,
        devices: usize,
        ms: u64,
        ref_pct: Option<u8>,
    ) -> DiagEvent {
        DiagEvent { stage, skipped, devices, ms, ref_pct }
    }

    fn lines(text: &str) -> Vec<&str> {
        text.split('\n').collect()
    }

    fn index_of(lines: &[&str], needle: &str) -> usize {
        lines.iter().position(|line| *line == needle).expect(needle)
    }

    #[test]
    fn header_and_section_order_are_stable() {
        let devices = vec![device("hid-1", "Demo Mouse", Some(78))];
        let hints = DiagHints {
            brand: Some("Demo".to_string()),
            model: Some("Mouse".to_string()),
            conn: Some("rf".to_string()),
            kind: Some("mouse".to_string()),
        };
        let events = vec![event(DiagStage::Baseline, false, 1, 0, None)];
        let rendered = render_report(
            DiagMode::Guided,
            &devices,
            2,
            Some(&hints),
            &events,
            42,
            &meta(),
        );
        let report_lines = lines(&rendered.text);
        assert_eq!(
            report_lines[0],
            "#VOV-DIAG v1 mode=guided devices=1 interfaces=2 ms=42 trunc=0"
        );
        assert_eq!(
            report_lines[1],
            format!(
                "VOV={} Windows=26100 arch=x64 utc=1700000000000 read_only=1 telemetry=0 network=0",
                env!("CARGO_PKG_VERSION")
            )
        );
        assert_eq!(
            report_lines[2],
            "[hints] brand=\"Demo\" model=\"Mouse\" conn=\"rf\" kind=\"mouse\""
        );
        let snapshot_at = index_of(&report_lines, "[snapshot]");
        let device_at = report_lines
            .iter()
            .position(|line| line.starts_with("device "))
            .unwrap();
        let stage_at = report_lines
            .iter()
            .position(|line| line.starts_with("[stage] "))
            .unwrap();
        let coverage_at = report_lines
            .iter()
            .position(|line| line.starts_with("[coverage] "))
            .unwrap();
        let end_at = index_of(&report_lines, "[end]");
        assert!(snapshot_at < device_at);
        assert!(device_at < stage_at);
        assert!(stage_at < coverage_at);
        assert!(coverage_at < end_at);
        assert_eq!(end_at, report_lines.len() - 1);
        assert_eq!(
            report_lines[coverage_at],
            format!("[coverage] devices=1 stages=1 bytes={} truncated=0", rendered.text.len())
        );
        assert_eq!(rendered.bytes, rendered.text.len());
        assert!(!rendered.truncated);
        assert_eq!(rendered.devices, 1);
        assert_eq!(rendered.interfaces, 2);
    }

    #[test]
    fn hints_are_cleaned_and_redacted() {
        let hints = DiagHints {
            brand: Some("Demo\"Mouse\nEvil\u{202E}".to_string()),
            model: Some("AA:BB:CC:DD:EE:FF".to_string()),
            conn: Some("C:\\Users\\alice\\Desktop".to_string()),
            kind: Some("\\?\\hid#vid_1234&pid_5678".to_string()),
        };
        let rendered = render_report(
            DiagMode::Snapshot,
            &[],
            0,
            Some(&hints),
            &[],
            0,
            &meta(),
        );
        let report_lines = lines(&rendered.text);
        let line = report_lines
            .iter()
            .find(|line| line.starts_with("[hints] "))
            .unwrap();
        assert_eq!(
            *line,
            "[hints] brand=\"Demo'Mouse Evil\" model=\"[redacted]\" conn=\"[redacted]\" kind=\"[redacted]\""
        );
        assert!(!line.contains('\n'));
        assert!(!line.contains('\u{202E}'));
        assert!(line.len() <= MAX_LINE_BYTES);
        assert!(!rendered.text.contains("AA:BB:CC:DD:EE:FF"));
        assert!(!rendered.text.contains("C:\\Users\\alice"));
        assert!(!rendered.text.contains("hid#vid_1234"));
    }

    #[test]
    fn sensitive_device_fields_become_redacted() {
        let mut hidden_marker = device("serial-secret", "Visible", Some(50));
        hidden_marker.hidden = true;
        let devices = vec![
            DiagDevice {
                name: "\\?\\hid#vid_046d&pid_c539".to_string(),
                ..device("plain", "ignored", Some(60))
            },
            DiagDevice {
                name: "C:\\Users\\Alice\\Mouse".to_string(),
                ..device("mac-id", "ignored", Some(61))
            },
            DiagDevice {
                id: "AA:BB:CC:DD:EE:FF".to_string(),
                provider: "hid#vid_046d".to_string(),
                ..device("serial-2", "Mouse AA-BB-CC-DD-EE-FF", Some(62))
            },
            hidden_marker,
        ];
        let rendered = render_report(
            DiagMode::Snapshot,
            &devices,
            0,
            None,
            &[],
            0,
            &meta(),
        );
        assert!(!rendered.text.contains("hid#vid_"));
        assert!(!rendered.text.contains("Alice"));
        assert!(!rendered.text.contains("AA:BB:CC:DD:EE:FF"));
        assert!(!rendered.text.contains("AA-BB-CC-DD-EE-FF"));
        assert!(!rendered.text.contains("serial-secret"));
        let device_lines: Vec<&str> = lines(&rendered.text)
            .into_iter()
            .filter(|line| line.starts_with("device "))
            .collect();
        assert_eq!(device_lines.len(), 3);
        assert!(device_lines.iter().all(|line| line.contains("[redacted]")));
        assert!(device_lines.iter().all(|line| line.len() <= MAX_LINE_BYTES));
        assert_eq!(rendered.devices, 3);
    }

    #[test]
    fn hidden_devices_are_excluded_and_zero_or_null_battery_is_honest() {
        let hidden = DiagDevice { hidden: true, ..device("hidden-id", "Hidden Device", Some(99)) };
        let devices = vec![
            device("zero", "Zero Battery", Some(0)),
            device("none", "No Battery", None),
            DiagDevice { battery: Some(101), ..device("out-of-range", "Too High", Some(101)) },
            hidden,
        ];
        let rendered = render_report(
            DiagMode::Snapshot,
            &devices,
            0,
            None,
            &[],
            0,
            &meta(),
        );
        let report_lines = lines(&rendered.text);
        assert!(report_lines[0].contains("devices=3"));
        assert_eq!(report_lines.iter().filter(|line| line.starts_with("device ")).count(), 3);
        assert!(!rendered.text.contains("Hidden Device"));
        assert!(!rendered.text.contains("hidden-id"));
        let zero_line = report_lines.iter().find(|line| line.contains("id=\"zero\"")).unwrap();
        assert!(zero_line.contains(" battery=0 "));
        let none_line = report_lines.iter().find(|line| line.contains("id=\"none\"")).unwrap();
        assert!(none_line.contains(" battery=null "));
        let high_line = report_lines.iter().find(|line| line.contains("id=\"out-of-range\"")).unwrap();
        assert!(high_line.contains(" battery=null "));
        assert!(!rendered.text.contains("0%"));
        assert!(report_lines.iter().filter(|line| line.starts_with("[coverage]")).next().unwrap().contains("devices=3"));
    }

    #[test]
    fn empty_device_table_still_renders_a_complete_report() {
        let rendered = render_report(
            DiagMode::Snapshot,
            &[],
            0,
            None,
            &[],
            0,
            &meta(),
        );
        let report_lines = lines(&rendered.text);
        assert_eq!(report_lines[0], "#VOV-DIAG v1 mode=snapshot devices=0 interfaces=0 ms=0 trunc=0");
        assert_eq!(report_lines[1].contains("Windows=26100"), true);
        assert_eq!(report_lines[2], "[snapshot]");
        assert_eq!(report_lines[3], format!("[coverage] devices=0 stages=0 bytes={} truncated=0", rendered.text.len()));
        assert_eq!(report_lines[4], "[end]");
        assert!(!rendered.text.contains("device "));
        assert_eq!(rendered.bytes, rendered.text.len());
        assert_eq!(rendered.devices, 0);
    }

    #[test]
    fn stages_skip_and_reference_are_rendered_in_order() {
        let devices = vec![device("a", "A", Some(80)), device("b", "B", Some(90))];
        let events = vec![
            event(DiagStage::Baseline, false, 2, 0, None),
            event(DiagStage::PowerOff, true, 2, 123, Some(85)),
            event(DiagStage::Finish, false, 1, 500, None),
        ];
        let rendered = render_report(
            DiagMode::Guided,
            &devices,
            1,
            None,
            &events,
            500,
            &meta(),
        );
        let report_lines = lines(&rendered.text);
        let baseline = index_of(&report_lines, "[stage] baseline skipped=0 devices=2 ms=0");
        let off = index_of(&report_lines, "[stage] power_off skipped=1 devices=2 ms=123");
        let reference = index_of(&report_lines, "[reference] user_reported_pct=85");
        let finish = index_of(&report_lines, "[stage] finish skipped=0 devices=1 ms=500");
        assert!(baseline < off && off < reference && reference < finish);
        assert!(finish < index_of(&report_lines, "[end]"));
        let coverage = report_lines.iter().find(|line| line.starts_with("[coverage]")).unwrap();
        assert!(coverage.contains("stages=3"));
        assert!(coverage.contains(&format!("bytes={} ", rendered.text.len())));
    }

    #[test]
    fn reference_percentage_is_validated_before_rendering() {
        assert!(validate_ref_pct(None).is_ok());
        assert!(validate_ref_pct(Some(0)).is_ok());
        assert!(validate_ref_pct(Some(100)).is_ok());
        assert!(validate_ref_pct(Some(101)).is_err());
        let events = vec![event(DiagStage::Baseline, false, 0, 0, Some(101))];
        let rendered = render_report(
            DiagMode::Guided,
            &[],
            0,
            None,
            &events,
            0,
            &meta(),
        );
        assert!(!rendered.text.contains("[reference]"));
    }

    #[test]
    fn stage_whitelist_is_exact() {
        assert_eq!(DiagStage::parse("before_disconnect"), Some(DiagStage::BeforeDisconnect));
        assert_eq!(DiagStage::parse("baseline"), Some(DiagStage::Baseline));
        assert_eq!(DiagStage::parse("power_off"), Some(DiagStage::PowerOff));
        assert_eq!(DiagStage::parse("power_on"), Some(DiagStage::PowerOn));
        assert_eq!(DiagStage::parse("plugged"), Some(DiagStage::Plugged));
        assert_eq!(DiagStage::parse("unplugged"), Some(DiagStage::Unplugged));
        assert_eq!(DiagStage::parse("reconnected"), Some(DiagStage::Reconnected));
        assert_eq!(DiagStage::parse("finish"), Some(DiagStage::Finish));
        assert_eq!(DiagStage::parse("off"), None);
        assert_eq!(DiagStage::parse("BASELINE"), None);
        assert_eq!(DiagStage::parse("baseline\n[coverage]"), None);
    }

    #[test]
    fn long_names_are_truncated_to_the_line_limit() {
        let long_name = "鼠".repeat(2000);
        let devices = vec![device("long", &long_name, Some(50))];
        let rendered = render_report(
            DiagMode::Snapshot,
            &devices,
            0,
            None,
            &[],
            0,
            &meta(),
        );
        let device_line = lines(&rendered.text)
            .into_iter()
            .find(|line| line.starts_with("device "))
            .unwrap();
        assert!(device_line.len() <= MAX_LINE_BYTES);
        assert!(device_line.starts_with("device id=\"long\" name=\"鼠"));
        assert!(device_line.ends_with("\" hidden=0"));
        assert!(rendered.text.lines().all(|line| line.len() <= MAX_LINE_BYTES));
        assert!(!rendered.truncated);
    }

    #[test]
    fn oversized_reports_are_truncated_after_redaction_and_stay_valid() {
        let secret = "C:\\Users\\Alice\\very-secret-device-path";
        let mut devices = Vec::new();
        for index in 0..900 {
            let name = if index == 870 {
                format!("{secret} {}", "x".repeat(180))
            } else {
                format!("Peripheral {index:04} {}", "x".repeat(140))
            };
            devices.push(device(&format!("id-{index:04}"), &name, Some((index % 100) as i32)));
        }
        let rendered = report_render_truncated(&devices);
        assert!(rendered.truncated);
        assert!(rendered.bytes <= MAX_REPORT_BYTES);
        assert_eq!(rendered.bytes, rendered.text.len());
        assert!(rendered.text.len() <= MAX_REPORT_BYTES);
        assert!(rendered.text.starts_with("#VOV-DIAG v1 mode=snapshot devices=900 "));
        assert!(rendered.text.lines().next().unwrap().ends_with("trunc=1"));
        assert!(rendered.text.contains("\n[truncated]\n"));
        assert!(rendered.text.ends_with("\n[end]"));
        let coverage = rendered.text.lines().rev().nth(1).unwrap();
        assert_eq!(
            coverage,
            format!("[coverage] devices=900 stages=0 bytes={} truncated=1", rendered.bytes)
        );
        assert!(!rendered.text.contains("Alice"));
        assert!(!rendered.text.contains("very-secret-device-path"));
        assert!(rendered.text.lines().all(|line| line.len() <= MAX_LINE_BYTES));
    }

    fn report_render_truncated(devices: &[DiagDevice]) -> RenderedDiag {
        render_report(
            DiagMode::Snapshot,
            devices,
            0,
            None,
            &[],
            0,
            &meta(),
        )
    }

    #[test]
    fn serde_uses_camel_case_for_the_public_contract() {
        let session = DiagSession {
            session_id: "1-1".to_string(),
            report: "x".to_string(),
            bytes: 1,
            interfaces: 2,
            devices: 3,
            truncated: false,
        };
        let value = serde_json::to_value(&session).unwrap();
        assert_eq!(value["sessionId"], "1-1");
        assert_eq!(value["bytes"], 1);
        assert_eq!(value["interfaces"], 2);
        assert_eq!(value["devices"], 3);
        assert_eq!(value["truncated"], false);
        let record = TicketRecord {
            ref_id: "VOV-20261217-ABCD".to_string(),
            kind: "bug".to_string(),
            title: "Demo".to_string(),
            channel: "github".to_string(),
            created_at: 42,
        };
        let value = serde_json::to_value(&record).unwrap();
        assert_eq!(value["refId"], "VOV-20261217-ABCD");
        assert_eq!(value["createdAt"], 42);
        let result = TicketResult { ref_id: record.ref_id.clone(), records: vec![record] };
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(value["refId"], "VOV-20261217-ABCD");
        assert!(value["records"].is_array());
    }
}
