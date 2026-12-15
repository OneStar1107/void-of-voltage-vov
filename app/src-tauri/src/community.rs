//! Automatic community adapter rules.
//!
//! Users submit successfully tested rules from the AI adapt assistant through a
//! GitHub Issue. A repository workflow validates and merges accepted rules
//! into app/data/community-adapters.json. This module fetches that public
//! file (no user data is sent) after startup, validates it with the same Rust
//! rule parser, caches it, and triggers a fresh device read when it changed.

use std::process::{Command, Stdio};
use std::time::Duration;

use tauri::AppHandle;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn sources() -> Vec<String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    vec![
        // GitHub Contents API carries the file inline, so it stays reachable
        // when raw.githubusercontent is blocked; the raw media type avoids a
        // base64 decode. Anonymous quota is 60/hour, ample for one fetch/start.
        format!("https://api.github.com/repos/Ysto1oarX/VOV/contents/app/data/community-adapters.json?ref=main&t={stamp}"),
        format!("https://raw.githubusercontent.com/Ysto1oarX/VOV/main/app/data/community-adapters.json?t={stamp}"),
        // jsDelivr works in mainland China. The t= parameter keeps CDN copies
        // from hiding a just-merged rule for hours.
        format!("https://cdn.jsdelivr.net/gh/Ysto1oarX/VOV@main/app/data/community-adapters.json?t={stamp}"),
        format!("https://fastly.jsdelivr.net/gh/Ysto1oarX/VOV@main/app/data/community-adapters.json?t={stamp}"),
    ]
}

/// Start a one-shot background refresh; never blocks startup and never shows a
/// console window. Network failure is silent for the user and only logged.
pub fn spawn_refresh(app: AppHandle) {
    std::thread::spawn(move || {
        // Let the initial hardware scan and WebView startup finish first.
        std::thread::sleep(Duration::from_millis(4000));
        match refresh(&app) {
            Ok(Some(count)) => {
                eprintln!("VOV_COMMUNITY updated: {count} rules");
                // Apply the new pool immediately. discover() serialises through
                // the store; a sleeping device may make this take a moment.
                if let Err(error) = crate::probe::refresh_now(&app) {
                    eprintln!("E_COMMUNITY refresh: {error}");
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("E_COMMUNITY: {error}"),
        }
    });
}

fn fetch(url: &str) -> Result<String, String> {
    let mut command = Command::new("curl.exe");
    command.args([
        "-fsSL",
        "--connect-timeout", "4",
        "--max-time", "12",
        "-H", "User-Agent: Void-Of-Voltage",
        "-H", "Accept: application/vnd.github.raw+json",
    ]);
    if let Ok(proxy) = std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("HTTP_PROXY")) {
        if !proxy.trim().is_empty() {
            command.args(["--proxy", proxy.trim()]);
        }
    }
    command.arg(url).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().map_err(|error| format!("curl: {error}"))?;
    if !output.status.success() {
        return Err(format!("curl failed: {}", output.status));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("curl body: {error}"))
}

/// Returns Ok(Some(count)) when a valid community file changed the cache (or
/// there was no cache yet); Ok(None) when nothing new arrived.
fn refresh(app: &AppHandle) -> Result<Option<usize>, String> {
    let _ = app;
    let cache = vov_hid::adapter::community_cache_path()
        .ok_or_else(|| "APPDATA is not set".to_string())?;
    let previous = std::fs::read_to_string(&cache).ok();
    let mut last_error = "no source answered".to_string();
    for url in sources() {
        match fetch(&url) {
            Ok(text) => {
                if previous.as_deref() == Some(text.as_str()) {
                    return Ok(None);
                }
                match vov_hid::adapter::save_community_rules_text(&text) {
                    Ok(count) => {
                        return if count == 0 && previous.is_none() {
                            Ok(None)
                        } else {
                            Ok(Some(count))
                        };
                    }
                    Err(error) => last_error = error,
                }
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
