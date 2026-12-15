use std::path::{Path, PathBuf};

use image::RgbImage;

pub struct DebugDir {
    dir: Option<PathBuf>,
    seq: u32,
    keep: Option<u32>,
}

impl DebugDir {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, seq: 0, keep: None }
    }

    pub fn rotating(mut self, keep: u32) -> Self {
        self.keep = Some(keep.max(1));
        self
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
        self.seq = match self.keep {
            Some(k) => self.seq % k + 1,
            None => self.seq + 1,
        };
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
