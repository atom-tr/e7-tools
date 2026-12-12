use std::sync::OnceLock;

use anyhow::{bail, Result};
use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};

use crate::stop::StopFlag;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: CFStringRef, level: u32, name: CFStringRef, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

const COMBINED_SESSION_STATE: i32 = 0;
const ASSERTION_ON: u32 = 255;

pub fn parse_key(name: &str) -> Result<i32> {
    let n = name.trim().to_ascii_lowercase();
    const LETTERS: &[(char, i32)] = &[
        ('a', 0),
        ('s', 1),
        ('d', 2),
        ('f', 3),
        ('h', 4),
        ('g', 5),
        ('z', 6),
        ('x', 7),
        ('c', 8),
        ('v', 9),
        ('b', 11),
        ('q', 12),
        ('w', 13),
        ('e', 14),
        ('r', 15),
        ('y', 16),
        ('t', 17),
        ('1', 18),
        ('2', 19),
        ('3', 20),
        ('4', 21),
        ('6', 22),
        ('5', 23),
        ('9', 25),
        ('7', 26),
        ('8', 28),
        ('0', 29),
        ('o', 31),
        ('u', 32),
        ('i', 34),
        ('p', 35),
        ('l', 37),
        ('j', 38),
        ('k', 40),
        ('n', 45),
        ('m', 46),
    ];
    const F_KEYS: [i32; 20] =
        [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
    let code = match n.as_str() {
        "esc" | "escape" => 53,
        "end" => 119,
        "home" => 115,
        "delete" | "del" => 117,
        "space" => 49,
        "backspace" => 51,
        "tab" => 48,
        ";" => 41,
        "=" => 24,
        "," => 43,
        "-" => 27,
        "." => 47,
        "/" => 44,
        "`" => 50,
        "[" => 33,
        "\\" => 42,
        "]" => 30,
        "'" => 39,
        s if s.chars().count() == 1 => match LETTERS.iter().find(|(c, _)| s.starts_with(*c)) {
            Some((_, code)) => *code,
            None => bail!("unknown key \"{name}\""),
        },
        s if s.starts_with('f') && s.len() <= 3 => match s[1..].parse::<usize>() {
            Ok(k @ 1..=20) => F_KEYS[k - 1],
            _ => bail!("unknown key \"{name}\""),
        },
        _ => bail!("unknown key \"{name}\" (try esc, f1-f20, a-z, 0-9, end ...)"),
    };
    Ok(code)
}

pub fn key_down(code: i32) -> bool {
    unsafe { CGEventSourceKeyState(COMBINED_SESSION_STATE, code as u16) }
}

static CTRL_FLAG: OnceLock<StopFlag> = OnceLock::new();

pub fn install_ctrl_handler(flag: StopFlag) -> Result<()> {
    extern "C" fn handler(_signal: libc::c_int) {
        if let Some(f) = CTRL_FLAG.get() {
            f.stop();
        }
    }
    if CTRL_FLAG.set(flag).is_err() {
        bail!("Ctrl+C handler already installed");
    }
    let previous = unsafe { libc::signal(libc::SIGINT, handler as *const () as libc::sighandler_t) };
    if previous == libc::SIG_ERR {
        bail!("could not install the Ctrl+C handler");
    }
    Ok(())
}

pub struct KeepAwake(Option<u32>);

impl KeepAwake {
    pub fn new() -> Self {
        let kind = CFString::new("PreventUserIdleDisplaySleep");
        let name = CFString::new("E7 tools are running");
        let mut id = 0u32;
        let status = unsafe {
            IOPMAssertionCreateWithName(kind.as_concrete_TypeRef(), ASSERTION_ON, name.as_concrete_TypeRef(), &mut id)
        };
        if status != 0 {
            crate::say!("[warn] could not keep the display awake; the Mac may sleep while running");
            return KeepAwake(None);
        }
        KeepAwake(Some(id))
    }
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            unsafe {
                IOPMAssertionRelease(id);
            }
        }
    }
}

pub fn relaunch_as_admin(_args: &str) -> bool {
    false
}

pub fn message_box(title: &str, text: &str) {
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display alert \"{}\" message \"{}\" as critical", quote(title), quote(text));
    if std::process::Command::new("osascript").args(["-e", &script]).status().is_err() {
        eprintln!("{title}: {text}");
    }
}

pub fn missing_permissions() -> Option<Vec<&'static str>> {
    let mut missing = Vec::new();
    if !unsafe { CGPreflightScreenCaptureAccess() } {
        missing.push("Screen Recording");
    }
    if !unsafe { AXIsProcessTrusted() } {
        missing.push("Accessibility");
    }
    Some(missing)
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
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    LocalTime {
        year: (tm.tm_year + 1900) as u16,
        month: (tm.tm_mon + 1) as u16,
        day: tm.tm_mday as u16,
        hour: tm.tm_hour as u16,
        minute: tm.tm_min as u16,
        second: tm.tm_sec as u16,
        millis: now.subsec_millis() as u16,
    }
}
