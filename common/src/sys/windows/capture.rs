use anyhow::{bail, Context, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};

use super::{CaptureMode, Frame};
use crate::window::{client_rect_on_screen, window_rect, ScreenRect};

const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;

pub struct Capturer {
    top: HWND,
    surface: HWND,
    mode: CaptureMode,
    auto_uses_screen: bool,
    black_frames: u32,
}

impl Capturer {
    pub fn new(top: HWND, surface: HWND, mode: CaptureMode) -> Self {
        Self { top, surface, mode, auto_uses_screen: false, black_frames: 0 }
    }

    pub fn effective_mode(&self) -> CaptureMode {
        match self.mode {
            CaptureMode::Auto if self.auto_uses_screen => CaptureMode::Screen,
            CaptureMode::Auto => CaptureMode::Printwindow,
            m => m,
        }
    }

    pub fn capture(&mut self) -> Result<Frame> {
        let surface = client_rect_on_screen(self.surface)?;
        if surface.width < 16 || surface.height < 16 {
            bail!("game surface is {}x{}; is the window minimized?", surface.width, surface.height);
        }
        match self.effective_mode() {
            CaptureMode::Screen => capture_screen(surface),
            _ => {
                let frame = match capture_printwindow(self.top, surface) {
                    Ok(f) => f,
                    Err(e) if self.mode == CaptureMode::Auto => {
                        crate::say!("[capture] {e:#}; switching to screen capture (keep the game visible)");
                        self.auto_uses_screen = true;
                        return capture_screen(surface);
                    }
                    Err(e) => return Err(e),
                };
                if frame.looks_black() {
                    if self.mode == CaptureMode::Auto {
                        self.black_frames += 1;
                        if self.black_frames == 3 {
                            crate::say!("\n[capture] PrintWindow keeps returning black (maximized/fullscreen game?); using screen capture, keep the game uncovered or run it windowed");
                        }
                        return capture_screen(surface);
                    }
                    bail!("PrintWindow returned a black frame; try --capture screen");
                }
                self.black_frames = 0;
                Ok(frame)
            }
        }
    }
}

struct MemDc {
    hdc: HDC,
    bmp: HBITMAP,
    old: windows::Win32::Graphics::Gdi::HGDIOBJ,
}

impl MemDc {
    fn new(reference: HDC, w: i32, h: i32) -> Result<Self> {
        unsafe {
            let hdc = CreateCompatibleDC(reference);
            if hdc.is_invalid() {
                bail!("CreateCompatibleDC failed");
            }
            let bmp = CreateCompatibleBitmap(reference, w, h);
            if bmp.is_invalid() {
                let _ = DeleteDC(hdc);
                bail!("CreateCompatibleBitmap failed ({w}x{h})");
            }
            let old = SelectObject(hdc, bmp);
            Ok(Self { hdc, bmp, old })
        }
    }

    fn read(&self, w: i32, h: i32, crop: (i32, i32, i32, i32)) -> Result<Frame> {
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut full = vec![0u8; (w * h * 4) as usize];
        let lines = unsafe {
            GetDIBits(self.hdc, self.bmp, 0, h as u32, Some(full.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS)
        };
        if lines != h {
            bail!("GetDIBits copied {lines} of {h} lines");
        }
        let (cx, cy, cw, ch) = crop;
        if cx < 0 || cy < 0 || cx + cw > w || cy + ch > h {
            bail!("game surface ({cx},{cy} {cw}x{ch}) lies outside the captured {w}x{h} window");
        }
        let mut bgra = Vec::with_capacity((cw * ch * 4) as usize);
        for row in cy..cy + ch {
            let start = ((row * w + cx) * 4) as usize;
            bgra.extend_from_slice(&full[start..start + (cw * 4) as usize]);
        }
        Ok(Frame { width: cw as u32, height: ch as u32, bgra })
    }
}

impl Drop for MemDc {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.hdc);
        }
    }
}

fn capture_printwindow(top: HWND, surface: ScreenRect) -> Result<Frame> {
    let win = window_rect(top)?;
    unsafe {
        let screen_dc = GetDC(HWND::default());
        if screen_dc.is_invalid() {
            bail!("GetDC failed");
        }
        let result = (|| {
            let mem = MemDc::new(screen_dc, win.width, win.height)?;
            if !PrintWindow(top, mem.hdc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool() {
                bail!("PrintWindow failed (if the game runs as administrator, run this tool as administrator too)");
            }
            mem.read(
                win.width,
                win.height,
                (surface.left - win.left, surface.top - win.top, surface.width, surface.height),
            )
        })();
        ReleaseDC(HWND::default(), screen_dc);
        result.context("PrintWindow capture")
    }
}

fn capture_screen(surface: ScreenRect) -> Result<Frame> {
    unsafe {
        let screen_dc = GetDC(HWND::default());
        if screen_dc.is_invalid() {
            bail!("GetDC failed");
        }
        let result = (|| {
            let mem = MemDc::new(screen_dc, surface.width, surface.height)?;
            BitBlt(mem.hdc, 0, 0, surface.width, surface.height, screen_dc, surface.left, surface.top, SRCCOPY)
                .context("BitBlt failed")?;
            mem.read(surface.width, surface.height, (0, 0, surface.width, surface.height))
        })();
        ReleaseDC(HWND::default(), screen_dc);
        result.context("screen capture")
    }
}
