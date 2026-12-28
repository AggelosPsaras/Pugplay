//! All Windows calls. The tracker only asks for each program's path (and, for
//! Java programs, whether the command line is Minecraft's). It never opens or reads a game's memory.

use crate::matcher::Proc;
use crate::minecraft::is_game;
use std::ptr::{null, null_mut};
use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Console::FreeConsole;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// PugPlay's name, or a test build's own, which then has its own data, lock,
/// autostart entry and key.
pub fn name() -> &'static str {
    NAME.get().map_or("PugPlay", |n| n)
}

/// Call before anything else here.
pub fn set_name(name: &str) {
    let _ = NAME.set(name.into());
}

/// Where the database and the covers are.
pub fn data_dir() -> Result<std::path::PathBuf, std::env::VarError> {
    Ok(std::path::PathBuf::from(std::env::var("LOCALAPPDATA")?).join(name()))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn processes() -> Vec<Proc> {
    let mut out = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            let (mut path, mut minecraft) = (None, false);
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
            if !h.is_null() {
                let mut buf = [0u16; 2048];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
                    path = Some(long_path(String::from_utf16_lossy(&buf[..len as usize])));
                }
                if name.eq_ignore_ascii_case("javaw.exe") || name.eq_ignore_ascii_case("java.exe") {
                    minecraft = command_line(h).is_some_and(|c| is_game(&c));
                }
                CloseHandle(h);
            }
            out.push(Proc { pid: e.th32ProcessID, name, path, minecraft });
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

/// When a program started, in Unix seconds, if it is running. The first copy counts.
pub fn started(exe: &str) -> Option<i64> {
    let start = |pid| unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [made, a, b, c] = &mut t;
        let ok = GetProcessTimes(h, made, a, b, c) != 0;
        CloseHandle(h);
        // Counted in steps of 100 ns since 1601.
        let n = (t[0].dwHighDateTime as i64) << 32 | t[0].dwLowDateTime as i64;
        ok.then_some(n / 10_000_000 - 11_644_473_600)
    };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let (mut first, mut ok) = (None::<i64>, Process32FirstW(snap, &mut e));
        while ok != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(exe) {
                first = first.into_iter().chain(start(e.th32ProcessID)).min();
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        first
    }
}

/// Programs started through a short path (C:\Users\LONGNA~1\...) report it
/// that way, which would never match a game's folder.
fn long_path(p: String) -> String {
    if !p.contains('~') {
        return p;
    }
    let mut buf = [0u16; 2048];
    let n = unsafe { GetLongPathNameW(wide(&p).as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n > buf.len() { p } else { String::from_utf16_lossy(&buf[..n]) }
}

/// Can hold a login token: never save, print or pass this on.
unsafe fn command_line(h: HANDLE) -> Option<String> {
    const PROCESS_COMMAND_LINE: i32 = 60;
    let mut need = 0u32;
    NtQueryInformationProcess(h, PROCESS_COMMAND_LINE, null_mut(), 0, &mut need);
    if need == 0 {
        return None;
    }
    // u64s, so the UNICODE_STRING at the start is aligned.
    let mut buf = vec![0u64; need as usize / 8 + 2];
    let size = (buf.len() * 8) as u32;
    if NtQueryInformationProcess(h, PROCESS_COMMAND_LINE, buf.as_mut_ptr() as _, size, &mut need) < 0 {
        return None;
    }
    let s = &*(buf.as_ptr() as *const UNICODE_STRING);
    if s.Buffer.is_null() {
        return None;
    }
    Some(String::from_utf16_lossy(std::slice::from_raw_parts(s.Buffer, s.Length as usize / 2)))
}

pub fn foreground_pid() -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    pid
}

/// Seconds since the last keyboard, mouse or Xbox-style controller input.
#[derive(Default)]
pub struct Idle {
    packets: [Option<u32>; 4],
    pad_at: Option<std::time::Instant>,
}

impl Idle {
    pub fn secs(&mut self) -> i64 {
        for i in 0..4 {
            let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
            let now = (unsafe { XInputGetState(i as u32, &mut st) } == 0).then_some(st.dwPacketNumber);
            if now.is_some() && self.packets[i].is_some() && now != self.packets[i] {
                self.pad_at = Some(std::time::Instant::now());
            }
            self.packets[i] = now;
        }
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let keys = unsafe {
            if GetLastInputInfo(&mut li) != 0 { GetTickCount().wrapping_sub(li.dwTime) as i64 / 1000 } else { 0 }
        };
        self.pad_at.map_or(keys, |t| keys.min(t.elapsed().as_secs() as i64))
    }
}

/// False if another tracker is already running. Held until the program exits.
pub fn single_instance() -> bool {
    unsafe {
        let h = CreateMutexW(null(), 0, wide(&format!("Local\\{}Tracker", name())).as_ptr());
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if taken && !h.is_null() {
            // Holding on to it would keep the lock alive after its owner quits.
            CloseHandle(h);
        }
        !h.is_null() && !taken
    }
}

pub fn hide_console() {
    unsafe { FreeConsole() };
}

pub fn open(target: &str, args: &str) -> bool {
    let (op, t, a) = (wide("open"), wide(target), wide(args));
    // Many games only find their files when started from their own folder.
    let p = std::path::Path::new(target);
    let dir = p.parent().filter(|_| p.is_file()).map(|d| wide(&d.to_string_lossy()));
    let d = dir.as_ref().map_or(null(), |d| d.as_ptr());
    unsafe { ShellExecuteW(null_mut(), op.as_ptr(), t.as_ptr(), a.as_ptr(), d, SW_SHOWNORMAL) as isize > 32 }
}

/// The desktop app's file name, next to the command-line version.
pub const APP_EXE: &str = "pugplay-app.exe";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// The command Windows runs at sign-in, if autostart is on.
pub fn autostart_command() -> Option<String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN).ok()?.get_value(name()).ok()
}

/// The desktop app as the installer put it on this PC.
pub fn installed_app() -> Option<std::path::PathBuf> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let key = format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", name());
    let dir: String = RegKey::predef(HKEY_CURRENT_USER).open_subkey(key).ok()?.get_value("InstallLocation").ok()?;
    Some(std::path::Path::new(dir.trim_matches('"')).join(APP_EXE)).filter(|p| p.is_file())
}

pub fn autostart_on(exe: &std::path::Path, args: &str) -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    k.set_value(name(), &format!("\"{}\" {args}", exe.display()))
}

pub fn autostart_off() -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    match k.delete_value(name()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Whether a program has a window open, even a minimised or covered one.
pub fn has_window(pid: u32) -> bool {
    unsafe extern "system" fn look(h: HWND, found: LPARAM) -> BOOL {
        let (want, mut pid) = (&mut *(found as *mut (u32, bool)), 0);
        GetWindowThreadProcessId(h, &mut pid);
        want.1 |= pid == want.0 && IsWindowVisible(h) != 0;
        !want.1 as BOOL
    }
    let mut found = (pid, false);
    unsafe { EnumWindows(Some(look), &mut found as *mut _ as LPARAM) };
    found.1
}

/// Whether any part of a window shows on screen: not minimised, closed or
/// covered by other windows. Checks a grid of points.
pub fn can_be_seen(window: isize) -> bool {
    const STEPS: i32 = 8;
    let h = window as HWND;
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if IsWindowVisible(h) == 0 || IsIconic(h) != 0 || GetWindowRect(h, &mut r) == 0 {
            return false;
        }
        let at = |from: i32, to: i32, i: i32| from + (to - from) * (2 * i + 1) / (2 * STEPS);
        (0..STEPS * STEPS).any(|i| {
            let p = POINT { x: at(r.left, r.right, i % STEPS), y: at(r.top, r.bottom, i / STEPS) };
            GetAncestor(WindowFromPoint(p), GA_ROOT) == h
        })
    }
}

/// Runs the current thread at background priority, for both CPU and disk.
pub fn background_thread() {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

/// Folders that hold many different things, wherever Windows keeps them.
pub fn shared_folders() -> Vec<std::path::PathBuf> {
    let ids = [
        &FOLDERID_Desktop, &FOLDERID_PublicDesktop, &FOLDERID_Downloads, &FOLDERID_Documents, &FOLDERID_Pictures,
        &FOLDERID_Videos, &FOLDERID_Music, &FOLDERID_Profile, &FOLDERID_Public, &FOLDERID_LocalAppData,
        &FOLDERID_RoamingAppData, &FOLDERID_ProgramData, &FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86,
        &FOLDERID_UserProgramFiles, &FOLDERID_Windows, &FOLDERID_System,
    ];
    let mut out = vec![std::env::temp_dir()];
    out.extend(std::env::var_os("OneDrive").map(Into::into));
    for id in ids {
        let mut p = null_mut();
        unsafe {
            if SHGetKnownFolderPath(id, 0, null_mut(), &mut p) == 0 {
                let len = (0..).take_while(|i| *p.add(*i) != 0).count();
                out.push(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)).into());
            }
            windows_sys::Win32::System::Com::CoTaskMemFree(p as _);
        }
    }
    out
}

pub struct Drive {
    /// Such as "C:".
    pub name: String,
    pub label: String,
    pub total: i64,
    pub free: i64,
}

/// Fixed drives, not USB sticks or network folders.
pub fn drives() -> Vec<Drive> {
    const FIXED: u32 = 3;
    let all = unsafe { GetLogicalDrives() };
    let mut out = vec![];
    for i in (0..26u8).filter(|i| all & (1 << i) != 0) {
        let name = format!("{}:", (b'A' + i) as char);
        let root = wide(&format!("{name}\\"));
        let (mut free, mut total, mut label) = (0u64, 0u64, [0u16; 64]);
        unsafe {
            if GetDriveTypeW(root.as_ptr()) != FIXED
                || GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, null_mut()) == 0
            {
                continue;
            }
            GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr(), 64, null_mut(), null_mut(), null_mut(), null_mut(), 0);
        }
        let len = label.iter().position(|c| *c == 0).unwrap_or(0);
        out.push(Drive { name, label: String::from_utf16_lossy(&label[..len]), total: total as i64, free: free as i64 });
    }
    out
}

/// Small secrets, kept in Windows Credential Manager.
pub mod secret {
    use super::wide;
    use std::ptr::null_mut;
    use windows_sys::Win32::Security::Credentials::*;

    pub fn get(name: &str) -> Option<String> {
        let mut c: *mut CREDENTIALW = null_mut();
        unsafe {
            if CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 {
                return None;
            }
            let (data, len) = ((*c).CredentialBlob, (*c).CredentialBlobSize as usize);
            let v = if data.is_null() { vec![] } else { std::slice::from_raw_parts(data, len).to_vec() };
            CredFree(c as _);
            String::from_utf8(v).ok().filter(|s| !s.is_empty())
        }
    }

    pub fn set(name: &str, value: &str) -> bool {
        let (mut target, mut blob) = (wide(name), value.as_bytes().to_vec());
        unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = target.as_mut_ptr();
            c.CredentialBlob = blob.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0) != 0
        }
    }

    pub fn delete(name: &str) {
        unsafe { CredDeleteW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}
