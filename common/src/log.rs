use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

const MAX_LINES: usize = 2000;

static GUI: AtomicBool = AtomicBool::new(false);
static STATUS_ON_CONSOLE: AtomicBool = AtomicBool::new(false);
static TOTAL: AtomicU64 = AtomicU64::new(0);
static LINES: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static STATUS: Mutex<Option<Status>> = Mutex::new(None);

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub line: String,
    pub progress: Option<Progress>,
    pub rows: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub unit: &'static str,
}

pub fn enable_gui() {
    GUI.store(true, Ordering::SeqCst);
}

fn gui() -> bool {
    GUI.load(Ordering::SeqCst)
}

#[doc(hidden)]
pub fn line(text: String) {
    if STATUS_ON_CONSOLE.swap(false, Ordering::SeqCst) && !text.starts_with('\n') {
        println!();
    }
    println!("{text}");
    if gui() {
        let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
        for l in text.split('\n').filter(|l| !l.trim().is_empty()) {
            if lines.len() >= MAX_LINES {
                lines.pop_front();
            }
            lines.push_back(l.to_string());
            TOTAL.fetch_add(1, Ordering::SeqCst);
        }
    }
}

#[macro_export]
macro_rules! say {
    ($($t:tt)*) => { $crate::log::line(format!($($t)*)) };
}

pub fn set_status(status: Status) {
    let changed =
        STATUS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.line != status.line).unwrap_or(true);
    if changed || !STATUS_ON_CONSOLE.load(Ordering::SeqCst) {
        print!("\r{}      ", status.line);
        let _ = std::io::stdout().flush();
        STATUS_ON_CONSOLE.store(true, Ordering::SeqCst);
    }
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
}

pub fn status() -> Option<Status> {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn clear_status() {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn lines() -> Vec<String> {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

pub fn clear_lines() {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn line_count() -> u64 {
    TOTAL.load(Ordering::SeqCst)
}
