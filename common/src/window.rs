use anyhow::{bail, Context, Result};

#[cfg_attr(windows, path = "sys/windows/window.rs")]
#[cfg_attr(target_os = "macos", path = "sys/macos/window.rs")]
mod imp;

#[cfg(target_os = "macos")]
pub use imp::owner_pid;
pub use imp::{
    client_rect_on_screen, enable_dpi_awareness, find_game_surface, is_alive, is_elevated, list_windows,
    print_children, restore_if_minimized, runs_elevated, window_class, window_rect, window_title, Handle,
};

pub const RECOGNIZED_TITLES: &[&str] = &[
    "Epic Seven",
    "BlueStacks App Player",
    "LDPlayer",
    "MuMu Player 12",
    "에픽세븐",
    "Google Play Games on PC Emulator",
];

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub handle: Handle,
    pub title: String,
    pub class: String,
}

pub fn is_google_play_title(title: &str) -> bool {
    for prefix in ["Epic Seven - ", "에픽세븐 - "] {
        if let Some(rest) = title.strip_prefix(prefix) {
            return !rest.is_empty() && rest.chars().all(|c| c.is_alphanumeric() || c == '_');
        }
    }
    false
}

pub fn is_recognized(title: &str) -> bool {
    RECOGNIZED_TITLES.contains(&title) || is_google_play_title(title)
}

pub fn find_target(title: Option<&str>) -> Result<WindowInfo> {
    let windows = list_windows();
    if let Some(t) = title {
        return windows
            .into_iter()
            .find(|w| w.title == t)
            .with_context(|| format!("no visible window titled exactly \"{t}\" (run `windows` to list titles)"));
    }
    let mut sorted: Vec<&str> = RECOGNIZED_TITLES.to_vec();
    sorted.sort();
    for t in sorted {
        if let Some(w) = windows.iter().find(|w| w.title == t) {
            return Ok(w.clone());
        }
    }
    if let Some(w) = windows.iter().find(|w| is_google_play_title(&w.title)) {
        return Ok(w.clone());
    }
    bail!("no emulator window found automatically; pass --title (run `windows` to list titles)")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}
