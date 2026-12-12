use anyhow::{bail, Result};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetParent};

use crate::capture::Capturer;
use crate::config::CommonConfig;
use crate::input::Input;
use crate::stop::{self, StopFlag};
use crate::window::{self, WindowInfo};

pub fn open_target(cfg: &CommonConfig) -> Result<(WindowInfo, HWND)> {
    let target = window::find_target(cfg.title())?;
    let surface = window::find_game_surface(target.hwnd, cfg.surface_class())?;
    window::restore_if_minimized(target.hwnd);
    let rect = window::client_rect_on_screen(surface)?;
    say!("Window:  \"{}\" [{}]", target.title, target.class);
    if surface != target.hwnd {
        say!("Surface: child [{}] {}x{}", window::window_class(surface), rect.width, rect.height);
    } else {
        say!("Surface: window client area {}x{}", rect.width, rect.height);
    }
    let aspect = rect.width as f64 / rect.height.max(1) as f64;
    if (aspect - 16.0 / 9.0).abs() > 0.06 {
        say!(
            "WARNING: game surface aspect {aspect:.3} is not 16:9; detection and clicks may be off. \
             Try --surface-class (see `windows --children`) or set the emulator to a 16:9 resolution."
        );
    }
    Ok((target, surface))
}

pub struct Game {
    pub target: WindowInfo,
    pub capturer: Capturer,
    pub input: Input,
}

impl Game {
    pub fn open(cfg: &CommonConfig) -> Result<Self> {
        let (target, surface) = open_target(cfg)?;
        if window::runs_elevated(target.hwnd) == Some(true) && !window::is_elevated() {
            bail!("the game runs as administrator: run this tool as administrator too, or Windows blocks its clicks");
        }
        Ok(Self {
            capturer: Capturer::new(target.hwnd, surface, cfg.capture),
            input: Input::new(target.hwnd, surface, cfg.input),
            target,
        })
    }
}

pub fn list_windows(children: bool) {
    for w in window::list_windows() {
        let mark = if window::is_recognized(&w.title) { "*" } else { " " };
        say!("{mark} {}  [{}]", w.title, w.class);
        if children && window::is_recognized(&w.title) {
            print_children(w.hwnd, 1);
        }
    }
    say!("\n* = recognized automatically");
}

fn print_children(parent: HWND, depth: usize) {
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            (*(l.0 as *mut Vec<HWND>)).push(h);
            BOOL(1)
        }
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(parent, Some(cb), LPARAM(&mut all as *mut _ as isize));
    }
    for h in all.into_iter().filter(|h| unsafe { GetParent(*h) }.ok() == Some(parent)) {
        let size = window::client_rect_on_screen(h).map(|r| format!("{}x{}", r.width, r.height)).unwrap_or_default();
        say!("{}- [{}] {} \"{}\"", "  ".repeat(depth), window::window_class(h), size, window::window_title(h));
        print_children(h, depth + 1);
    }
}

pub fn wait_enter(msg: &str) {
    println!("{msg}");
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
}

pub fn run_with_stop_key<T>(stop_key: &str, job: impl FnOnce(&StopFlag) -> Result<T>) -> Result<T> {
    let vk = stop::parse_key(stop_key)?;
    let stop = StopFlag::new();
    stop::install_ctrl_handler(stop.clone())?;
    let watcher = stop::spawn_hotkey_watcher(vk, stop.clone());
    say!("Press \"{stop_key}\" (anywhere) or Ctrl+C to stop.\n");
    let result = job(&stop);
    stop.stop();
    let _ = watcher.join();
    result
}

pub fn console_main(run: impl FnOnce(bool) -> Result<()>) {
    window::enable_dpi_awareness();
    let launched_bare = std::env::args().len() == 1;
    let code = match run(launched_bare) {
        Ok(()) => 0,
        Err(e) => {
            say!("\nError: {e:#}");
            1
        }
    };
    if launched_bare {
        wait_enter("\nPress Enter to exit ...");
    }
    std::process::exit(code);
}
