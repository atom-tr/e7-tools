use image::GrayImage;

#[cfg_attr(windows, path = "sys/windows/capture.rs")]
#[cfg_attr(target_os = "macos", path = "sys/macos/capture.rs")]
mod imp;

pub use imp::Capturer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    /// Try PrintWindow first, fall back to the screen if it returns a black frame.
    Auto,
    /// Background capture through DWM; window may be covered, not minimized.
    Printwindow,
    /// Copy from the desktop; window must be visible on screen.
    Screen,
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Frame {
    pub fn from_rgb(img: &image::RgbImage) -> Self {
        let bgra = img.pixels().flat_map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect();
        Self { width: img.width(), height: img.height(), bgra }
    }

    pub fn to_gray(&self) -> GrayImage {
        let mut out = GrayImage::new(self.width, self.height);
        for (px, chunk) in out.pixels_mut().zip(self.bgra.as_chunks::<4>().0) {
            let (b, g, r) = (chunk[0] as u32, chunk[1] as u32, chunk[2] as u32);
            px.0[0] = ((r * 299 + g * 587 + b * 114 + 500) / 1000) as u8;
        }
        out
    }

    pub fn to_rgb(&self) -> image::RgbImage {
        let mut out = image::RgbImage::new(self.width, self.height);
        for (px, chunk) in out.pixels_mut().zip(self.bgra.as_chunks::<4>().0) {
            px.0 = [chunk[2], chunk[1], chunk[0]];
        }
        out
    }

    pub fn looks_black(&self) -> bool {
        let mut bright = 0usize;
        let mut total = 0usize;
        for chunk in self.bgra.as_chunks::<4>().0.iter().step_by(7) {
            total += 1;
            if chunk[0] > 16 || chunk[1] > 16 || chunk[2] > 16 {
                bright += 1;
            }
        }
        total == 0 || bright * 100 < total
    }
}
