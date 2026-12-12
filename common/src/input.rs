use std::time::Duration;

use anyhow::{bail, Context, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, SendInput, INPUT, INPUT_0, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEINPUT, VK_ESCAPE, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, PostMessageW, SetCursorPos, SetForegroundWindow, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE,
};

use crate::window::client_rect_on_screen;

const MK_LBUTTON: usize = 0x0001;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum InputMode {
    /// PostMessage to the emulator window: mouse stays free, window can be covered.
    Background,
    /// Real cursor via SendInput: window must be visible, mouse is busy.
    Foreground,
}

pub struct Input {
    top: HWND,
    surface: HWND,
    mode: InputMode,
}

fn make_lparam(x: i32, y: i32) -> LPARAM {
    LPARAM((((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF)) as isize)
}

impl Input {
    pub fn new(top: HWND, surface: HWND, mode: InputMode) -> Self {
        Self { top, surface, mode }
    }

    fn to_client(&self, nx: f64, ny: f64) -> Result<(i32, i32)> {
        let r = client_rect_on_screen(self.surface)?;
        let x = (nx.clamp(0.0, 1.0) * (r.width - 1) as f64).round() as i32;
        let y = (ny.clamp(0.0, 1.0) * (r.height - 1) as f64).round() as i32;
        Ok((x, y))
    }

    fn to_screen(&self, nx: f64, ny: f64) -> Result<(i32, i32)> {
        let r = client_rect_on_screen(self.surface)?;
        let (x, y) = self.to_client(nx, ny)?;
        Ok((r.left + x, r.top + y))
    }

    fn post(&self, msg: u32, wparam: usize, x: i32, y: i32) -> Result<()> {
        unsafe { PostMessageW(self.surface, msg, WPARAM(wparam), make_lparam(x, y)) }.map_err(|e| {
            if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
                anyhow::anyhow!("PostMessage was blocked (game runs elevated?): run this tool as administrator")
            } else {
                anyhow::anyhow!("PostMessage failed: {e}")
            }
        })
    }

    pub fn activate(&self) {
        if self.mode != InputMode::Foreground {
            return;
        }
        unsafe {
            if GetForegroundWindow() == self.top {
                return;
            }
            keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            let _ = SetForegroundWindow(self.top);
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    fn send_button(&self, down: bool) -> Result<()> {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP },
                    ..Default::default()
                },
            },
        };
        let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        if sent != 1 {
            bail!("SendInput was blocked (game runs elevated?): run this tool as administrator");
        }
        Ok(())
    }

    fn move_cursor(&self, x: i32, y: i32) -> Result<()> {
        unsafe { SetCursorPos(x, y) }.context("SetCursorPos failed")
    }

    pub fn click(&self, nx: f64, ny: f64) -> Result<()> {
        match self.mode {
            InputMode::Background => {
                let (x, y) = self.to_client(nx, ny)?;
                self.post(WM_MOUSEMOVE, 0, x, y)?;
                self.post(WM_LBUTTONDOWN, MK_LBUTTON, x, y)?;
                std::thread::sleep(Duration::from_millis(40));
                self.post(WM_LBUTTONUP, 0, x, y)?;
            }
            InputMode::Foreground => {
                self.activate();
                let (x, y) = self.to_screen(nx, ny)?;
                self.move_cursor(x, y)?;
                std::thread::sleep(Duration::from_millis(20));
                self.send_button(true)?;
                std::thread::sleep(Duration::from_millis(40));
                self.send_button(false)?;
            }
        }
        Ok(())
    }

    pub fn escape(&self) -> Result<()> {
        const ESC_SCAN: isize = 0x01;
        match self.mode {
            InputMode::Background => {
                let down = LPARAM(1 | (ESC_SCAN << 16));
                let up = LPARAM(1 | (ESC_SCAN << 16) | (1 << 30) | (1 << 31));
                let send =
                    |msg: u32, lp: LPARAM| unsafe { PostMessageW(self.top, msg, WPARAM(VK_ESCAPE.0 as usize), lp) };
                send(WM_KEYDOWN, down).map_err(|e| anyhow::anyhow!("PostMessage(Escape) failed: {e}"))?;
                std::thread::sleep(Duration::from_millis(50));
                send(WM_KEYUP, up).map_err(|e| anyhow::anyhow!("PostMessage(Escape) failed: {e}"))?;
            }
            InputMode::Foreground => {
                self.activate();
                crate::stop::ignore_keys_for(Duration::from_millis(300));
                unsafe {
                    keybd_event(VK_ESCAPE.0 as u8, 0x01, KEYBD_EVENT_FLAGS(0), 0);
                    std::thread::sleep(Duration::from_millis(50));
                    keybd_event(VK_ESCAPE.0 as u8, 0x01, KEYEVENTF_KEYUP, 0);
                }
            }
        }
        Ok(())
    }

    pub fn drag(&self, from: (f64, f64), to: (f64, f64), duration: Duration) -> Result<()> {
        const STEPS: u32 = 15;
        let step_sleep = duration / STEPS;
        match self.mode {
            InputMode::Background => {
                let (x0, y0) = self.to_client(from.0, from.1)?;
                let (x1, y1) = self.to_client(to.0, to.1)?;
                self.post(WM_MOUSEMOVE, 0, x0, y0)?;
                self.post(WM_LBUTTONDOWN, MK_LBUTTON, x0, y0)?;
                for i in 1..=STEPS {
                    std::thread::sleep(step_sleep);
                    let t = i as f64 / STEPS as f64;
                    let x = x0 + ((x1 - x0) as f64 * t).round() as i32;
                    let y = y0 + ((y1 - y0) as f64 * t).round() as i32;
                    self.post(WM_MOUSEMOVE, MK_LBUTTON, x, y)?;
                }
                std::thread::sleep(Duration::from_millis(80));
                self.post(WM_LBUTTONUP, 0, x1, y1)?;
            }
            InputMode::Foreground => {
                self.activate();
                let (x0, y0) = self.to_screen(from.0, from.1)?;
                let (x1, y1) = self.to_screen(to.0, to.1)?;
                self.move_cursor(x0, y0)?;
                std::thread::sleep(Duration::from_millis(50));
                self.send_button(true)?;
                let result = (|| {
                    for i in 1..=STEPS {
                        std::thread::sleep(step_sleep);
                        let t = i as f64 / STEPS as f64;
                        let x = x0 + ((x1 - x0) as f64 * t).round() as i32;
                        let y = y0 + ((y1 - y0) as f64 * t).round() as i32;
                        self.move_cursor(x, y)?;
                    }
                    std::thread::sleep(Duration::from_millis(80));
                    Ok::<(), anyhow::Error>(())
                })();
                self.send_button(false)?;
                result?;
            }
        }
        Ok(())
    }
}
