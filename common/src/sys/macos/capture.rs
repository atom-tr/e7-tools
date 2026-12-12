use anyhow::{bail, Context, Result};
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use core_graphics::window::{
    create_image, kCGNullWindowID, kCGWindowImageBoundsIgnoreFraming, kCGWindowImageNominalResolution,
    kCGWindowListOptionIncludingWindow, kCGWindowListOptionOnScreenOnly,
};

use super::{CaptureMode, Frame};
use crate::window::{client_rect_on_screen, window_rect, Handle, ScreenRect};

pub struct Capturer {
    top: Handle,
    mode: CaptureMode,
}

fn cg_rect(r: &ScreenRect) -> CGRect {
    CGRect::new(&CGPoint::new(r.left as f64, r.top as f64), &CGSize::new(r.width as f64, r.height as f64))
}

impl Capturer {
    pub fn new(top: Handle, _surface: Handle, mode: CaptureMode) -> Self {
        Self { top, mode }
    }

    pub fn effective_mode(&self) -> CaptureMode {
        match self.mode {
            CaptureMode::Screen => CaptureMode::Screen,
            _ => CaptureMode::Printwindow,
        }
    }

    pub fn capture(&mut self) -> Result<Frame> {
        let win = window_rect(self.top)?;
        let surface = client_rect_on_screen(self.top)?;
        if surface.width < 16 || surface.height < 16 {
            bail!("game surface is {}x{}; is the window minimized?", surface.width, surface.height);
        }
        let (image, area) = match self.effective_mode() {
            CaptureMode::Screen => (
                create_image(
                    cg_rect(&surface),
                    kCGWindowListOptionOnScreenOnly,
                    kCGNullWindowID,
                    kCGWindowImageNominalResolution,
                ),
                surface,
            ),
            _ => (
                create_image(
                    cg_rect(&win),
                    kCGWindowListOptionIncludingWindow,
                    self.top,
                    kCGWindowImageBoundsIgnoreFraming | kCGWindowImageNominalResolution,
                ),
                win,
            ),
        };
        let image = image.context("could not capture the game window: allow Screen Recording for this app in System Settings > Privacy & Security")?;
        if image.bits_per_pixel() != 32 {
            bail!("unexpected capture format: {} bits per pixel", image.bits_per_pixel());
        }
        let (w, h, stride) = (image.width(), image.height(), image.bytes_per_row());
        let scale = w as f64 / area.width.max(1) as f64;
        let skip = (((surface.top - area.top) as f64) * scale).round().max(0.0) as usize;
        if skip >= h {
            bail!("captured image is {w}x{h}, too small for the game surface");
        }
        let data = image.data();
        let bytes = data.bytes();
        let mut bgra = Vec::with_capacity(w * (h - skip) * 4);
        for row in skip..h {
            let start = row * stride;
            bgra.extend_from_slice(&bytes[start..start + w * 4]);
        }
        let frame = Frame { width: w as u32, height: (h - skip) as u32, bgra };
        if frame.looks_black() {
            bail!("the capture is black: allow Screen Recording for this app in System Settings > Privacy & Security");
        }
        Ok(frame)
    }
}
