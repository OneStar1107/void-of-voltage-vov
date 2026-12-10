//! Leave the elevated context before the taskbar band is built.
//!
//! Windows refuses to reparent a window into the taskbar when the process that
//! owns it runs at a higher integrity level than Explorer: `SetParent` fails with
//! `ERROR_INVALID_PARAMETER` (87) and the band window collapses to a 0x0 child of
//! the desktop. Nothing is painted and nothing is reported, so the band simply
//! "disappears" while the tray and the panel keep working - which is exactly the
//! failure a copy started from an elevated installer (or an elevated terminal)
//! shows.
//!
//! The app needs no administrator rights (read-only HID queries), so when it
//! finds itself elevated it starts a second, medium-integrity copy through
//! Explorer's token and exits. The replacement is the copy the user sees.

#![cfg(windows)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TokenElevation, TokenPrimary,
    TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_DUPLICATE, TOKEN_ASSIGN_PRIMARY,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessWithTokenW, GetCurrentProcess, OpenProcess, OpenProcessToken,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error(context: &str) -> String {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    format!("{context} failed ({code})")
}

/// True when this process runs with an elevated token.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut c_void,
            size,
            &mut size,
        );
        let _ = CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// The PID of the process that owns the taskbar (Explorer).
fn shell_pid() -> Result<u32, String> {
    unsafe {
        let class = wide("Shell_TrayWnd");
        let taskbar = FindWindowW(class.as_ptr(), std::ptr::null());
        if taskbar.is_null() {
            return Err("the taskbar window was not found".to_string());
        }
        let mut pid = 0u32;
        if GetWindowThreadProcessId(taskbar, &mut pid) == 0 || pid == 0 {
            return Err(last_error("GetWindowThreadProcessId"));
        }
        Ok(pid)
    }
}

/// Starts this executable again with Explorer's (medium) token and returns the
/// new process id. The caller exits; the replacement is the running app.
pub fn relaunch_unelevated(exe: &Path, extra_args: &[String]) -> Result<u32, String> {
    let pid = shell_pid()?;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Err(last_error("OpenProcess"));
        }
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            process,
            TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY,
            &mut token,
        ) == 0
        {
            let _ = CloseHandle(process);
            return Err(last_error("OpenProcessToken"));
        }
        let mut primary: HANDLE = std::ptr::null_mut();
        if DuplicateTokenEx(
            token,
            0x0200_0000, // MAXIMUM_ALLOWED
            std::ptr::null(),
            SecurityImpersonation,
            TokenPrimary,
            &mut primary,
        ) == 0
        {
            let _ = CloseHandle(token);
            let _ = CloseHandle(process);
            return Err(last_error("DuplicateTokenEx"));
        }

        let mut command_line = format!("\"{}\"", exe.display());
        for argument in extra_args {
            command_line.push(' ');
            command_line.push_str(argument);
        }
        command_line.push_str(&format!(
            " --deelevated --restart-wait=15000 --wait-for-pid={}",
            std::process::id()
        ));
        let mut command_line: Vec<u16> = command_line.encode_utf16().chain(std::iter::once(0)).collect();
        let application = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();

        let mut startup: STARTUPINFOW = std::mem::zeroed();
        startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        let mut info: PROCESS_INFORMATION = std::mem::zeroed();
        let created = CreateProcessWithTokenW(
            primary,
            // LOGON_WITH_PROFILE: the replacement needs the user's normal
            // environment (APPDATA, LOCALAPPDATA, TEMP). Without it the child
            // starts with no profile environment, WebView2 cannot create its
            // user data folder and the copy dies before showing anything.
            windows_sys::Win32::System::Threading::LOGON_WITH_PROFILE,
            application.as_ptr(),
            command_line.as_mut_ptr(),
            0,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut info,
        );
        let result = if created == 0 {
            Err(last_error("CreateProcessWithTokenW"))
        } else {
            let _ = CloseHandle(info.hThread);
            let _ = CloseHandle(info.hProcess);
            Ok(info.dwProcessId)
        };
        let _ = CloseHandle(primary);
        let _ = CloseHandle(token);
        let _ = CloseHandle(process);
        result
    }
}
