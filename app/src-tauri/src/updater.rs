//! The one networked feature: check GitHub for a newer release, download it
//! inside the app, install it and come back.
//!
//! Rules this module keeps:
//!
//! * Nothing leaves the machine unless the user asked for it: a launch check is
//!   one HTTPS GET to the public release API, and it is a preference
//!   (`updateCheckOnLaunch`, on by default). Every other byte is the download
//!   the user pressed.
//! * No new crate: HTTPS is `curl.exe` (shipped with Windows 10 1803+), the zip
//!   is expanded by `tar.exe` (Windows 10 1803+), and the swap runs in a small
//!   `.cmd` because the running `vov.exe` cannot overwrite itself.
//! * The asset is the same flat release zip a person downloads by hand, so an
//!   in-app update and a manual install produce the identical tree.
//! * The state machine is reported honestly: idle / checking / latest /
//!   available / downloading / installing / failed, with the real byte count.

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub const REPO: &str = "OneStar1107/void-of-voltage-vov";

fn api_latest() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}
/// CREATE_NO_WINDOW: a helper process must never flash a console.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// DETACHED_PROCESS: the swap script has to outlive this process.
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// idle | checking | latest | available | downloading | installing | failed
    pub state: String,
    pub current: String,
    pub latest: Option<String>,
    pub asset_name: Option<String>,
    pub downloaded_bytes: u64,
    pub size_bytes: Option<u64>,
    pub notes: Option<String>,
    pub published_at: Option<String>,
    pub error: Option<String>,
    pub checked_at: i64,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            state: "idle".to_string(),
            current: current_version(),
            latest: None,
            asset_name: None,
            downloaded_bytes: 0,
            size_bytes: None,
            notes: None,
            published_at: None,
            error: None,
            checked_at: 0,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

static STATUS: OnceLock<Mutex<UpdateStatus>> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);

fn cell() -> &'static Mutex<UpdateStatus> {
    STATUS.get_or_init(|| Mutex::new(UpdateStatus::default()))
}

/// The running build's version, straight from Cargo (never a hand-typed number).
pub fn current_version() -> String {
    // 0.9.1.1 is not valid Cargo/Tauri semver, so it is injected from
    // package.metadata.release-version (see build.rs).
    env!("VOV_RELEASE_VERSION").to_string()
}

pub fn status() -> UpdateStatus {
    let mut value = cell()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    value.current = current_version();
    value
}

fn update<F: FnOnce(&mut UpdateStatus)>(change: F) {
    if let Ok(mut guard) = cell().lock() {
        change(&mut guard);
    }
}

fn publish(app: &AppHandle) {
    let _ = app.emit("vov://update", status());
}

fn fail(app: &AppHandle, message: impl Into<String>) {
    let message = message.into();
    update(|status| {
        status.state = "failed".to_string();
        status.error = Some(message);
        status.checked_at = now_ms();
    });
    BUSY.store(false, Ordering::SeqCst);
    publish(app);
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

/// Compare dotted versions; a non-numeric suffix never counts as newer.
fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(text: &str) -> Vec<u64> {
        text.trim_start_matches(['v', 'V'])
            .split(['.', '-', '+'])
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    }
    let next = parts(candidate);
    let now = parts(current);
    for index in 0..next.len().max(now.len()) {
        let a = next.get(index).copied().unwrap_or(0);
        let b = now.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

/// The proxy the browser would use.
///
/// curl.exe ignores Windows' WinINET proxy settings, so on a machine that
/// reaches GitHub through a local proxy (the common setup here: 127.0.0.1:7890)
/// the release API answers but the asset on github.com times out. 0.8.1 reads
/// the same settings the browser does: the HTTPS/HTTP proxy environment
/// variables first, then HKCU\...\Internet Settings (ProxyEnable/ProxyServer,
/// including the per-protocol "http=...;https=..." form).
fn proxy_url() -> Option<String> {
    for key in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(normalise_proxy(value));
            }
        }
    }
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").ok()?;
    let server = server.trim();
    if server.is_empty() {
        return None;
    }
    let value = if server.contains('=') {
        let mut picked: Option<&str> = None;
        let mut https: Option<&str> = None;
        for part in server.split(';') {
            let Some((scheme, address)) = part.split_once('=') else {
                continue;
            };
            if scheme.eq_ignore_ascii_case("https") {
                https = Some(address.trim());
            } else if scheme.eq_ignore_ascii_case("http") {
                picked = Some(address.trim());
            }
        }
        https.or(picked)?
    } else {
        server
    };
    if value.is_empty() {
        None
    } else {
        Some(normalise_proxy(value))
    }
}

fn normalise_proxy(value: &str) -> String {
    if value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("socks5://")
        || value.starts_with("socks5h://")
    {
        value.to_string()
    } else {
        format!("http://{value}")
    }
}

/// curl writes its progress meter to stderr; the first line is the table
/// header, which is not an error. Pick the first line that actually says
/// something (curl errors start with "curl: (").
fn curl_error_line(stderr: &str) -> String {
    let mut fallback = String::new();
    for line in stderr.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // curl's own error lines are the only ones worth showing.
        if line.starts_with("curl:") {
            return line.to_string();
        }
        if line.starts_with('%')
            || line.contains("Dload")
            || line.contains("Xferd")
            || line.contains("Average Speed")
            || line.contains("--:--:--")
        {
            continue;
        }
        fallback = line.to_string();
    }
    if fallback.is_empty() {
        "no detail from curl".to_string()
    } else {
        fallback
    }
}

fn curl_json(url: &str) -> Result<String, String> {
    let mut command = Command::new("curl.exe");
    command.args([
        "-fsSL",
        "-S",
        "--connect-timeout",
        "15",
        "--max-time",
        "30",
        "-H",
        "User-Agent: Void-Of-Voltage",
        "-H",
        "Accept: application/vnd.github+json",
    ]);
    if let Some(proxy) = proxy_url() {
        command.args(["--proxy", &proxy]);
    }
    let output = command
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("E_UPDATE: cannot run curl.exe: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "E_UPDATE: GitHub answered {} ({})",
            output.status.code().unwrap_or(-1),
            curl_error_line(&String::from_utf8_lossy(&output.stderr))
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("E_UPDATE: {error}"))
}

/// The tag of the newest release, read from GitHub's plain HTML redirect.
///
/// The REST API is authenticated nowhere here, so every machine gets 60
/// requests per hour per IP. A machine behind a shared proxy (the normal setup
/// on this project) shares that budget with everyone else on the exit node and
/// starts getting 403 "API rate limit exceeded" while a release is perfectly
/// available. The releases/latest redirect carries no such budget: it answers
/// 302 -> /releases/tag/vX, and the effective URL is the version.
fn latest_tag_by_redirect() -> Result<String, String> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    let output = curl_output(
        &[
            "-fsSL",
            "-S",
            "-o",
            "NUL",
            "-w",
            "%{url_effective}",
            "--connect-timeout",
            "15",
            "--max-time",
            "30",
            "-H",
            "User-Agent: Void-Of-Voltage",
            &url,
        ],
        "E_UPDATE: cannot read the latest release",
    )?;
    let effective = String::from_utf8_lossy(&output).trim().to_string();
    tag_from_release_url(&effective)
        .ok_or_else(|| format!("E_UPDATE: the latest release page did not name a tag ({effective})"))
}

/// Run curl.exe with the same proxy and no-console rules as every other call.
fn curl_output(args: &[&str], context: &str) -> Result<Vec<u8>, String> {
    let mut command = Command::new("curl.exe");
    command.args(args);
    if let Some(proxy) = proxy_url() {
        command.args(["--proxy", &proxy]);
    }
    let output = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{context}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{context}: GitHub answered {} ({})",
            output.status.code().unwrap_or(-1),
            curl_error_line(&String::from_utf8_lossy(&output.stderr))
        ));
    }
    Ok(output.stdout)
}

/// ".../releases/tag/v0.9.4.1.0.9.2" -> "v0.9.4.1.0.9.2".
fn tag_from_release_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches('/');
    let rest = trimmed.rsplit_once("/tag/")?.1;
    if rest.is_empty() || rest.contains('/') || rest.contains('?') || rest.contains('#') {
        return None;
    }
    Some(rest.to_string())
}

/// The flat zip name this repository has used for every release.
fn derived_asset(tag: &str) -> Option<(String, String)> {
    let version = tag.trim_start_matches(['v', 'V']);
    if version.is_empty() || version.contains('/') {
        return None;
    }
    let name = format!("VOV-{version}-win64.zip");
    let url = format!("https://github.com/{REPO}/releases/download/{tag}/{name}");
    Some((name, url))
}

/// Size of the release zip, taken from the download's own Content-Length.
/// A release whose asset is missing fails here, and the caller falls back to
/// the API (which can still describe unusual asset names).
fn remote_size(url: &str) -> Result<u64, String> {
    let output = curl_output(
        &[
            "-fsSIL",
            "-S",
            "--connect-timeout",
            "15",
            "--max-time",
            "30",
            "-H",
            "User-Agent: Void-Of-Voltage",
            url,
        ],
        "E_UPDATE: the release zip is not downloadable",
    )?;
    let text = String::from_utf8_lossy(&output);
    let mut size = 0;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim().eq_ignore_ascii_case("content-length") {
                size = value.trim().parse::<u64>().unwrap_or(0);
            }
        }
    }
    Ok(size)
}

fn release_from_tag(tag: &str) -> Result<Release, String> {
    let (name, url) =
        derived_asset(tag).ok_or_else(|| format!("E_UPDATE: bad release tag {tag}"))?;
    let size = remote_size(&url)?;
    Ok(Release {
        tag_name: tag.to_string(),
        body: None,
        published_at: None,
        assets: vec![Asset {
            name,
            browser_download_url: url,
            size,
        }],
    })
}

fn fetch_latest_api() -> Result<Release, String> {
    let body = curl_json(&api_latest())?;
    serde_json::from_str(&body).map_err(|error| format!("E_UPDATE: release json: {error}"))
}

fn fetch_latest() -> Result<Release, String> {
    match latest_tag_by_redirect() {
        Ok(tag) => match release_from_tag(&tag) {
            Ok(release) => Ok(release),
            // The zip did not answer (renamed or not uploaded): the API is
            // the only source that can tell us the real asset name.
            Err(redirect_error) => fetch_latest_api()
                .map_err(|api_error| format!("{redirect_error}; {api_error}")),
        },
        Err(redirect_error) => fetch_latest_api()
            .map_err(|api_error| format!("{redirect_error}; {api_error}")),
    }
}

fn pick_asset(release: &Release) -> Option<&Asset> {
    release
        .assets
        .iter()
        .find(|asset| asset.name.ends_with("-win64.zip"))
        .or_else(|| release.assets.iter().find(|asset| asset.name.ends_with(".zip")))
}

/// Check for a newer release.
///
/// `auto` is the launch check: it only reports (a newer version leaves the
/// 关于 page with a working 下载并安装 button). A **manual** check goes all the
/// way, because that is what pressing 检查更新 means: download, install, restart.
pub fn check(app: &AppHandle, auto: bool) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    update(|status| {
        status.state = "checking".to_string();
        status.error = None;
    });
    publish(app);

    let handle = app.clone();
    std::thread::spawn(move || {
        let release = match fetch_latest() {
            Ok(release) => release,
            Err(error) => {
                fail(&handle, error);
                return;
            }
        };
        let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
        let newer = is_newer(&latest, &current_version());
        let asset = pick_asset(&release);
        update(|status| {
            status.latest = Some(latest.clone());
            status.notes = release.body.clone();
            status.published_at = release.published_at.clone();
            status.asset_name = asset.map(|item| item.name.clone());
            status.size_bytes = asset.map(|item| item.size);
            status.checked_at = now_ms();
            status.error = None;
            status.state = if newer { "available" } else { "latest" }.to_string();
        });
        publish(&handle);

        if newer && !auto {
            match asset {
                Some(asset) => {
                    if let Err(error) = install(&handle, asset) {
                        fail(&handle, error);
                    }
                }
                None => fail(&handle, "E_UPDATE: the release carries no zip asset"),
            }
        } else {
            BUSY.store(false, Ordering::SeqCst);
        }
    });
}

/// Download and install what the last check found.
pub fn apply(app: &AppHandle) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let release = match fetch_latest() {
            Ok(release) => release,
            Err(error) => {
                fail(&handle, error);
                return;
            }
        };
        let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
        if !is_newer(&latest, &current_version()) {
            update(|status| {
                status.state = "latest".to_string();
                status.latest = Some(latest);
                status.checked_at = now_ms();
            });
            BUSY.store(false, Ordering::SeqCst);
            publish(&handle);
            return;
        }
        let Some(asset) = pick_asset(&release) else {
            fail(&handle, "E_UPDATE: the release carries no zip asset");
            return;
        };
        update(|status| {
            status.latest = Some(latest);
            status.asset_name = Some(asset.name.clone());
            status.size_bytes = Some(asset.size);
            status.notes = release.body.clone();
        });
        if let Err(error) = install(&handle, asset) {
            fail(&handle, error);
        }
    });
}

fn staging_dir(version: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("VOV").join("update").join(version)
}

/// Download, unpack, and hand the swap to a detached script, then leave.
fn install(app: &AppHandle, asset: &Asset) -> Result<(), String> {
    let latest = status().latest.unwrap_or_default();
    let dir = staging_dir(&latest);
    std::fs::create_dir_all(&dir).map_err(|error| format!("E_UPDATE: {error}"))?;
    let zip = dir.join(&asset.name);
    let _ = std::fs::remove_file(&zip);

    update(|status| {
        status.state = "downloading".to_string();
        status.downloaded_bytes = 0;
        status.size_bytes = Some(asset.size);
        status.error = None;
    });
    publish(app);

    let mut command = Command::new("curl.exe");
    command.args([
        "-fsSL",
        "-S",
        "--connect-timeout",
        "15",
        "--retry",
        "2",
        "--retry-delay",
        "1",
        "--max-time",
        "600",
        "-H",
        "User-Agent: Void-Of-Voltage",
        "-o",
    ]);
    command.arg(&zip);
    if let Some(proxy) = proxy_url() {
        command.args(["--proxy", &proxy]);
    }
    let mut child = command
        .arg(&asset.browser_download_url)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("E_UPDATE: cannot start the download: {error}"))?;

    // Real progress: the file on disk is the only honest byte count.
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let written = std::fs::metadata(&zip).map(|meta| meta.len()).unwrap_or(0);
        update(|status| status.downloaded_bytes = written);
        publish(app);
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let mut detail = String::new();
                    if let Some(mut stderr) = child.stderr.take() {
                        use std::io::Read;
                        let mut buffer = Vec::new();
                        let _ = stderr.read_to_end(&mut buffer);
                        detail = curl_error_line(&String::from_utf8_lossy(&buffer));
                    }
                    return Err(format!("E_UPDATE: download failed ({detail})"));
                }
                break;
            }
            Ok(None) => {}
            Err(error) => return Err(format!("E_UPDATE: {error}")),
        }
    }

    if std::fs::metadata(&zip).map(|meta| meta.len()).unwrap_or(0) == 0 {
        return Err("E_UPDATE: the downloaded archive is empty".to_string());
    }

    update(|status| status.state = "installing".to_string());
    publish(app);

    let unpacked = dir.join("files");
    let _ = std::fs::remove_dir_all(&unpacked);
    std::fs::create_dir_all(&unpacked).map_err(|error| format!("E_UPDATE: {error}"))?;
    let status = Command::new("tar.exe")
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&unpacked)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("E_UPDATE: cannot run tar.exe: {error}"))?;
    if !status.status.success() {
        return Err(format!(
            "E_UPDATE: cannot expand the archive ({})",
            String::from_utf8_lossy(&status.stderr).trim().lines().next().unwrap_or("")
        ));
    }
    if !unpacked.join("vov.exe").is_file() {
        return Err("E_UPDATE: the archive does not contain vov.exe".to_string());
    }

    let exe = std::env::current_exe().map_err(|error| format!("E_UPDATE: {error}"))?;
    let target = exe
        .parent()
        .ok_or_else(|| "E_UPDATE: the executable has no folder".to_string())?
        .to_path_buf();
    let script = dir.join("apply-update.cmd");
    write_script(&script, &unpacked, &target, &exe)?;

    Command::new("cmd.exe")
        .arg("/C")
        .arg(&script)
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("E_UPDATE: cannot start the installer: {error}"))?;

    // Give the script a beat to start before the process it waits on goes away.
    std::thread::sleep(Duration::from_millis(600));
    app.exit(0);
    Ok(())
}

/// The swap script. It waits for this process to exit (a running exe cannot be
/// overwritten), copies the new tree over the install folder, and starts it.
///
/// Kept as a file rather than a one-liner so a failure is inspectable: the log
/// next to it says what happened.
fn write_script(path: &Path, source: &Path, target: &Path, exe: &Path) -> Result<(), String> {
    let log = path.with_extension("log");
    let body = format!(
        "@echo off\r\nsetlocal\r\nset SRC={source}\r\nset DST={target}\r\nset EXE={exe}\r\nset LOG={log}\r\necho update %DATE% %TIME%>\"%LOG%\"\r\nrem Wait for the old process to release the exe. No pipes here: a detached cmd\r\nrem can block forever on tasklist | find while stdin is null, which left the\r\nrem app closed and the update unfinished (found by the 0.8.5 end-to-end run).\r\nping -n 3 127.0.0.1 >nul\r\nset tries=0\r\n:copy\r\nrobocopy \"%SRC%\" \"%DST%\" /E /NFL /NDL /NJH /NJS /NP /R:5 /W:1 >>\"%LOG%\" 2>&1\r\nif not errorlevel 8 goto copied\r\nset /a tries=%tries%+1\r\nif %tries% GEQ 30 goto failed\r\necho retry %tries%>>\"%LOG%\"\r\nping -n 3 127.0.0.1 >nul\r\ngoto copy\r\n:failed\r\necho copy failed with %ERRORLEVEL%>>\"%LOG%\"\r\nexit /b 1\r\n:copied\r\nstart \"\" \"%EXE%\"\r\nping -n 4 127.0.0.1 >nul\r\nrmdir /s /q \"{staging}\" >nul 2>&1\r\ndel \"%~f0\" >nul 2>&1\r\n",
        source = source.display(),
        target = target.display(),
        exe = exe.display(),
        log = log.display(),
        staging = path.parent().map(|parent| parent.display().to_string()).unwrap_or_default(),
    );
    let mut file = std::fs::File::create(path).map_err(|error| format!("E_UPDATE: {error}"))?;
    file.write_all(body.as_bytes())
        .map_err(|error| format!("E_UPDATE: {error}"))?;
    Ok(())
}

/// The launch check: cheap, silent, and only when the preference allows it.
pub fn check_on_launch(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(6000));
        check(&handle, true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_values_get_a_scheme_without_one() {
        assert_eq!(normalise_proxy("127.0.0.1:7890"), "http://127.0.0.1:7890");
        assert_eq!(normalise_proxy("http://127.0.0.1:7890"), "http://127.0.0.1:7890");
        assert_eq!(normalise_proxy("socks5h://127.0.0.1:7891"), "socks5h://127.0.0.1:7891");
    }

    #[test]
    fn a_release_redirect_names_its_tag() {
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/tag/v0.9.4.1.0.9.2"),
            Some("v0.9.4.1.0.9.2".to_string())
        );
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/tag/v0.9.4.1.0.9.2/"),
            Some("v0.9.4.1.0.9.2".to_string())
        );
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/latest"),
            None
        );
        assert_eq!(
            tag_from_release_url("https://github.com/o/r/releases/tag/v1.0.0?x=1"),
            None
        );
        assert_eq!(tag_from_release_url(""), None);
    }

    #[test]
    fn the_tag_derives_the_flat_zip_the_same_way_every_release_is_named() {
        let (name, url) = derived_asset("v0.9.4.1.0.9.2").expect("asset");
        assert_eq!(name, "VOV-0.9.4.1.0.9.2-win64.zip");
        assert_eq!(
            url,
            "https://github.com/OneStar1107/void-of-voltage-vov/releases/download/v0.9.4.1.0.9.2/VOV-0.9.4.1.0.9.2-win64.zip"
        );
        assert!(derived_asset("v").is_none());
    }

    #[test]
    fn the_progress_table_is_not_reported_as_the_error() {
        // Exactly what 0.7.0 showed in the UI: curl's meter header, captured as
        // the first stderr line, instead of the connection error below it.
        let stderr = "  % Total    % Received % Xferd  Average Speed   Time    Time     Time  Current\n                                 Dload  Upload   Total   Spent    Left  Speed\n\r  0     0    0     0    0     0      0      0 --:--:-- --:--:-- --:--:--     0\ncurl: (28) Failed to connect to github.com:443 after 21049 ms: Could not connect to server";
        assert_eq!(
            curl_error_line(stderr),
            "curl: (28) Failed to connect to github.com:443 after 21049 ms: Could not connect to server"
        );
        assert_eq!(curl_error_line("  % Total    % Received\n"), "no detail from curl");
    }
}
