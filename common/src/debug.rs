use std::path::{Path, PathBuf};

use image::RgbImage;

pub struct DebugDir {
    dir: Option<PathBuf>,
    seq: u32,
}

impl DebugDir {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, seq: 0 }
    }

    pub fn enabled(&self) -> bool {
        self.dir.is_some()
    }

    pub fn path(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn save(&mut self, img: &RgbImage, name: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        if let Err(e) = std::fs::create_dir_all(dir) {
            crate::say!("[debug] could not create {}: {e}", dir.display());
            return None;
        }
        self.seq += 1;
        let path = dir.join(format!("{name}_{:04}.png", self.seq));
        match img.save(&path) {
            Ok(()) => {
                crate::say!("[debug] saved {}", path.display());
                Some(path)
            }
            Err(e) => {
                crate::say!("[debug] could not save {}: {e}", path.display());
                None
            }
        }
    }
}
