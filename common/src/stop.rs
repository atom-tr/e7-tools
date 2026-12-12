use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

pub use crate::os::{install_ctrl_handler, parse_key, KeepAwake};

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
        crate::os::key_down(vk);
        while !flag.is_stopped() {
            if crate::os::key_down(vk) && now_ms() >= SYNTHETIC_UNTIL_MS.load(Ordering::SeqCst) {
                crate::say!("\nStop key pressed, stopping ...");
                flag.stop();
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn parses_key_names() {
        assert_eq!(parse_key("esc").ok(), Some(0x1B));
        assert_eq!(parse_key(" F10 ").ok(), Some(0x79));
        assert_eq!(parse_key("q").ok(), Some(b'Q' as i32));
        assert_eq!(parse_key("5").ok(), Some(b'5' as i32));
        assert!(parse_key("f25").is_err());
        assert!(parse_key("nope").is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn parses_key_names() {
        assert_eq!(parse_key("esc").ok(), Some(53));
        assert_eq!(parse_key(" F10 ").ok(), Some(109));
        assert_eq!(parse_key("q").ok(), Some(12));
        assert_eq!(parse_key("5").ok(), Some(23));
        assert!(parse_key("f21").is_err());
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
