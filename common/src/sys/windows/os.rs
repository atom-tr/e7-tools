use anyhow::{bail, Result};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use crate::stop::StopFlag;

pub fn parse_key(name: &str) -> Result<i32> {
    let n = name.trim().to_ascii_lowercase();
    let vk = match n.as_str() {
        "esc" | "escape" => 0x1B,
        "pause" => 0x13,
        "end" => 0x23,
        "home" => 0x24,
        "insert" => 0x2D,
        "delete" | "del" => 0x2E,
        "space" => 0x20,
        "backspace" => 0x08,
        "tab" => 0x09,
        "scrolllock" => 0x91,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0].to_ascii_uppercase() as i32,
        s if s.starts_with('f') && s.len() <= 3 => match s[1..].parse::<i32>() {
            Ok(k @ 1..=24) => 0x70 + k - 1,
            _ => bail!("unknown key \"{name}\""),
        },
        _ => bail!("unknown key \"{name}\" (try esc, f1-f24, a-z, 0-9, pause, end ...)"),
    };
    Ok(vk)
}

pub fn key_down(code: i32) -> bool {
    (unsafe { GetAsyncKeyState(code) } as u16) & 0x8000 != 0
}

static CTRL_FLAG: std::sync::OnceLock<StopFlag> = std::sync::OnceLock::new();

pub fn install_ctrl_handler(flag: StopFlag) -> Result<()> {
    unsafe extern "system" fn handler(_ctrl_type: u32) -> BOOL {
        if let Some(f) = CTRL_FLAG.get() {
            f.stop();
        }
        BOOL(1)
    }
    if CTRL_FLAG.set(flag).is_err() {
        bail!("Ctrl+C handler already installed");
    }
    unsafe { SetConsoleCtrlHandler(Some(handler), true) }
        .map_err(|e| anyhow::anyhow!("SetConsoleCtrlHandler failed: {e}"))
}

pub struct KeepAwake;

impl KeepAwake {
    pub fn new() -> Self {
        let prev = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
        if prev.0 == 0 {
            crate::say!("[warn] could not keep the display awake; the PC may lock while running");
        }
        KeepAwake
    }
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

pub fn relaunch_as_admin(args: &str) -> bool {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(args);
    let verb = HSTRING::from("runas");
    let h = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(exe.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    h.0 as isize > 32
}

pub fn message_box(title: &str, text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONERROR);
    }
}

pub fn missing_permissions() -> Option<Vec<&'static str>> {
    None
}

pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millis: u16,
}

pub fn local_time() -> LocalTime {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    LocalTime {
        year: t.wYear,
        month: t.wMonth,
        day: t.wDay,
        hour: t.wHour,
        minute: t.wMinute,
        second: t.wSecond,
        millis: t.wMilliseconds,
    }
}
