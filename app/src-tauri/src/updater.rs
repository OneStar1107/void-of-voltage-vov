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
    env!("CARGO_PKG_VERSION").to_string()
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

fn curl_json(url: &str) -> Result<String, String> {
    let output = Command::new("curl.exe")
        .args([
            "-fsSL",
            "--max-time",
            "30",
            "-H",
            "User-Agent: Void-Of-Voltage",
            "-H",
            "Accept: application/vnd.github+json",
            url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("E_UPDATE: cannot run curl.exe: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "E_UPDATE: GitHub answered {} ({})",
            output.status.code().unwrap_or(-1),
            detail.trim().lines().next().unwrap_or("no detail")
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("E_UPDATE: {error}"))
}

fn fetch_latest() -> Result<Release, String> {
    let body = curl_json(&api_latest())?;
    serde_json::from_str(&body).map_err(|error| format!("E_UPDATE: release json: {error}"))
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

    let mut child = Command::new("curl.exe")
        .args([
            "-fL",
            "--retry",
            "2",
            "--retry-delay",
            "1",
            "--max-time",
            "600",
            "-H",
            "User-Agent: Void-Of-Voltage",
            "-o",
        ])
        .arg(&zip)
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
                        detail = String::from_utf8_lossy(&buffer)
                            .trim()
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .to_string();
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
        "@echo off\r\nsetlocal\r\nset SRC={source}\r\nset DST={target}\r\nset EXE={exe}\r\nset LOG={log}\r\necho update %DATE% %TIME%>\"%LOG%\"\r\n:wait\r\ntasklist /FI \"IMAGENAME eq vov.exe\" 2>nul | find /I \"vov.exe\" >nul\r\nif not errorlevel 1 (\r\n  timeout /t 1 /nobreak >nul\r\n  goto wait\r\n)\r\nrobocopy \"%SRC%\" \"%DST%\" /E /NFL /NDL /NJH /NJS /NP /R:3 /W:1 >>\"%LOG%\" 2>&1\r\nif errorlevel 8 (\r\n  echo copy failed with %ERRORLEVEL%>>\"%LOG%\"\r\n  exit /b 1\r\n)\r\nstart \"\" \"%EXE%\"\r\ntimeout /t 3 /nobreak >nul\r\nrmdir /s /q \"{staging}\" >nul 2>&1\r\ndel \"%~f0\" >nul 2>&1\r\n",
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
