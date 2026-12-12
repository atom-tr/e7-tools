use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

#[derive(Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    pub fn sleep(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        while Instant::now() < end {
            if self.is_stopped() {
                return false;
            }
            let left = end.saturating_duration_since(Instant::now());
            thread::sleep(left.min(Duration::from_millis(20)));
        }
        !self.is_stopped()
    }
}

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

static SYNTHETIC_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub fn ignore_keys_for(d: Duration) {
    SYNTHETIC_UNTIL_MS.store(now_ms() + d.as_millis() as u64, Ordering::SeqCst);
}

pub fn spawn_hotkey_watcher(vk: i32, flag: StopFlag) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        unsafe {
            GetAsyncKeyState(vk);
        }
        while !flag.is_stopped() {
            let state = unsafe { GetAsyncKeyState(vk) } as u16;
            if state & 0x8000 != 0 && now_ms() >= SYNTHETIC_UNTIL_MS.load(Ordering::SeqCst) {
                crate::say!("\nStop key pressed, stopping ...");
                flag.stop();
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
    })
}

static CTRL_FLAG: OnceLock<StopFlag> = OnceLock::new();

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

pub struct Rng(u64);

impl Rng {
    pub fn from_time() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn symmetric(&mut self, r: f64) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        (u * 2.0 - 1.0) * r
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_names() {
        assert_eq!(parse_key("esc").ok(), Some(0x1B));
        assert_eq!(parse_key(" F10 ").ok(), Some(0x79));
        assert_eq!(parse_key("q").ok(), Some(b'Q' as i32));
        assert_eq!(parse_key("5").ok(), Some(b'5' as i32));
        assert!(parse_key("f25").is_err());
        assert!(parse_key("nope").is_err());
    }

    #[test]
    fn jitter_stays_in_range() {
        let mut rng = Rng::from_time();
        for _ in 0..1000 {
            let v = rng.symmetric(0.5);
            assert!((-0.5..=0.5).contains(&v));
        }
    }

    #[test]
    fn sleep_returns_false_when_stopped() {
        let flag = StopFlag::new();
        assert!(flag.sleep(Duration::from_millis(5)));
        flag.stop();
        assert!(!flag.sleep(Duration::from_secs(5)));
    }
}
