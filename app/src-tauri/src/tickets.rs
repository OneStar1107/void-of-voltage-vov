//! Local ticket history and guarded external links.
//!
//! References are generated locally (Crockford Base32, four characters) and
//! stored in `%APPDATA%\VOV\tickets.json` with a state-directory fallback.
//! They are local reference numbers, not server-issued receipts.

use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use vov_core::diag::{TicketRecord, TicketResult};

use crate::AppState;

pub const ISSUE_NEW_URL: &str = "https://github.com/Ysto1oarX/VOV/issues/new";
const MAX_RECORDS: usize = 20;
const TITLE_MAX_CHARS: usize = 200;
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

static CODE_SEQ: AtomicU64 = AtomicU64::new(1);

fn history_lock() -> Result<MutexGuard<'static, ()>, String> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .map_err(|_| "E_TICKET_LOCK: ticket history lock poisoned".to_string())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

pub fn validate_kind(kind: &str) -> Result<(), String> {
    match kind {
        "adapt" | "bug" | "idea" => Ok(()),
        _ => Err("E_TICKET_KIND: kind must be adapt, bug or idea".to_string()),
    }
}

pub fn validate_channel(channel: &str) -> Result<(), String> {
    match channel {
        "github" | "email" => Ok(()),
        _ => Err("E_TICKET_CHANNEL: channel must be github or email".to_string()),
    }
}

fn random_code() -> String {
    let seq = CODE_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    // RandomState seeds each hasher from OS entropy without adding a crate.
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());
    hasher.write_u64(seq);
    let value = hasher.finish();
    let mut code = String::with_capacity(4);
    for index in 0..4u32 {
        let slot = ((value >> (index * 5)) & 31) as usize;
        code.push(CROCKFORD[slot] as char);
    }
    code
}

fn make_ref_id(day: &str, code: &str) -> String {
    format!("VOV-{day}-{code}")
}

fn clean_title(raw: &str) -> String {
    let filtered: String = raw
        .chars()
        .map(|ch| if ch.is_control() && !ch.is_whitespace() { ' ' } else { ch })
        .collect();
    let collapsed = filtered.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(TITLE_MAX_CHARS).collect()
}

pub fn tickets_dir(state: &AppState) -> Result<PathBuf, String> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return Ok(PathBuf::from(appdata).join("VOV"));
        }
    }
    let from_store = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.state_path().parent().map(Path::to_path_buf));
    if let Some(directory) = from_store {
        return Ok(directory);
    }
    Err("E_TICKET_PATH: cannot resolve %APPDATA%\\VOV or the state directory".to_string())
}

fn tickets_path(directory: &Path) -> PathBuf {
    directory.join("tickets.json")
}

fn read_records_at(directory: &Path) -> Result<Vec<TicketRecord>, String> {
    let path = tickets_path(directory);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!("E_TICKET_READ: cannot read {}: {error}", path.display()));
        }
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut records: Vec<TicketRecord> = serde_json::from_str(&text)
        .map_err(|error| format!("E_TICKET_READ: invalid {}: {error}", path.display()))?;
    records.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    records.truncate(MAX_RECORDS);
    Ok(records)
}

fn write_records_at(directory: &Path, records: &[TicketRecord]) -> Result<(), String> {
    fs::create_dir_all(directory)
        .map_err(|error| format!("E_TICKET_WRITE: cannot create {}: {error}", directory.display()))?;
    let json = serde_json::to_string_pretty(records)
        .map_err(|error| format!("E_TICKET_WRITE: serialize: {error}"))?;
    let path = tickets_path(directory);
    let temp = directory.join(format!("tickets.json.tmp-{}", std::process::id()));
    let result = (|| -> Result<(), String> {
        let mut file = File::create(&temp)
            .map_err(|error| format!("E_TICKET_WRITE: create {}: {error}", temp.display()))?;
        file.write_all(json.as_bytes())
            .map_err(|error| format!("E_TICKET_WRITE: write {}: {error}", temp.display()))?;
        file.sync_all()
            .map_err(|error| format!("E_TICKET_WRITE: sync {}: {error}", temp.display()))?;
        drop(file);
        fs::rename(&temp, &path)
            .map_err(|error| format!("E_TICKET_WRITE: replace {}: {error}", path.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn record_in(
    directory: &Path,
    kind: &str,
    title: &str,
    channel: &str,
    created_at: u64,
    day: &str,
) -> Result<TicketResult, String> {
    validate_kind(kind)?;
    validate_channel(channel)?;
    let existing = read_records_at(directory)?;
    let mut code = random_code();
    for _ in 0..16 {
        let candidate = make_ref_id(day, &code);
        if !existing.iter().any(|record| record.ref_id == candidate) {
            break;
        }
        code = random_code();
    }
    let ref_id = make_ref_id(day, &code);
    let record = TicketRecord {
        ref_id: ref_id.clone(),
        kind: kind.to_string(),
        title: clean_title(title),
        channel: channel.to_string(),
        created_at,
    };
    let mut records = existing;
    records.insert(0, record);
    records.truncate(MAX_RECORDS);
    write_records_at(directory, &records)?;
    Ok(TicketResult { ref_id, records })
}

pub fn record(
    state: &AppState,
    kind: &str,
    title: &str,
    channel: &str,
) -> Result<TicketResult, String> {
    validate_kind(kind)?;
    validate_channel(channel)?;
    let _guard = history_lock()?;
    let directory = tickets_dir(state)?;
    let day = chrono::Local::now().format("%Y%m%d").to_string();
    record_in(&directory, kind, title, channel, now_ms(), &day)
}

pub fn records(state: &AppState) -> Result<Vec<TicketRecord>, String> {
    let _guard = history_lock()?;
    let directory = tickets_dir(state)?;
    read_records_at(&directory)
}

pub fn allowed_open_url(url: &str) -> bool {
    if url.chars().any(char::is_control) {
        return false;
    }
    url.starts_with(ISSUE_NEW_URL) || url.starts_with("mailto:")
}

pub fn open(url: &str) -> Result<(), String> {
    if !allowed_open_url(url) {
        return Err(
            "E_TICKET_URL: only https://github.com/Ysto1oarX/VOV/issues/new and mailto: URLs may be opened"
                .to_string(),
        );
    }
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("E_TICKET_OPEN: cannot open the default handler: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let directory = std::env::temp_dir().join(format!(
            "vov-ticket-test-{tag}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn kind_and_channel_are_strictly_validated() {
        for kind in ["adapt", "bug", "idea"] {
            assert!(validate_kind(kind).is_ok());
        }
        for kind in ["", "Adapt", "feature", "adapt "] {
            assert!(validate_kind(kind).is_err());
        }
        assert!(validate_channel("github").is_ok());
        assert!(validate_channel("email").is_ok());
        assert!(validate_channel("webhook").is_err());
        assert!(validate_channel("GitHub").is_err());
    }

    #[test]
    fn references_use_four_crockford_characters() {
        assert_eq!(make_ref_id("20261217", "ABCD"), "VOV-20261217-ABCD");
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..64 {
            let code = random_code();
            assert_eq!(code.chars().count(), 4);
            assert!(code.chars().all(|ch| CROCKFORD.contains(&(ch as u8))));
            assert!(!code.chars().any(|ch| matches!(ch, 'I' | 'L' | 'O' | 'U')));
            seen.insert(code);
        }
        assert!(seen.len() > 1, "codes must not repeat deterministically");
    }

    #[test]
    fn history_is_capped_at_twenty_with_newest_first() {
        let directory = temp_dir("history");
        let mut last = None;
        for index in 0..22u64 {
            let result = record_in(
                &directory,
                "bug",
                &format!("  Bug\nnumber {index}  "),
                "github",
                1_000 + index,
                "20261217",
            )
            .unwrap();
            assert!(result.ref_id.starts_with("VOV-20261217-"));
            assert_eq!(result.records[0].ref_id, result.ref_id);
            last = Some(result);
        }
        let last = last.unwrap();
        assert_eq!(last.records.len(), MAX_RECORDS);
        assert_eq!(last.records[0].created_at, 1_021);
        assert_eq!(last.records[0].title, "Bug number 21");
        assert_eq!(last.records[19].created_at, 1_002);
        assert!(last
            .records
            .windows(2)
            .all(|pair| pair[0].created_at >= pair[1].created_at));
        let raw = fs::read_to_string(tickets_path(&directory)).unwrap();
        let parsed: Vec<TicketRecord> = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.len(), MAX_RECORDS);
        assert_eq!(parsed[0].ref_id, last.ref_id);
        assert_eq!(read_records_at(&directory).unwrap(), last.records);
        let entries: Vec<String> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["tickets.json".to_string()]);
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn missing_history_is_empty_and_corrupt_history_is_an_error() {
        let directory = temp_dir("missing");
        assert!(read_records_at(&directory).unwrap().is_empty());
        fs::write(tickets_path(&directory), "{not json").unwrap();
        assert!(read_records_at(&directory).is_err());
        assert!(record_in(&directory, "bug", "x", "github", 1, "20261217").is_err());
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn open_allowlist_accepts_only_vov_issue_and_mailto_urls() {
        assert!(allowed_open_url(
            "https://github.com/Ysto1oarX/VOV/issues/new?title=Hello&body=World"
        ));
        assert!(allowed_open_url("mailto:hyx110702@163.com?subject=VOV"));
        assert!(!allowed_open_url("http://github.com/Ysto1oarX/VOV/issues/new"));
        assert!(!allowed_open_url("https://github.com/evil/VOV/issues/new"));
        assert!(!allowed_open_url("https://example.com/"));
        assert!(!allowed_open_url("javascript:alert(1)"));
        assert!(!allowed_open_url("mailto:a@b.com\r\n"));
        assert!(!allowed_open_url("https://github.com/Ysto1oarX/VOV/issues/new\u{0000}"));
        assert!(open("https://example.com").is_err());
    }
}
