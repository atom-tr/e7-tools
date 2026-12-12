use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::capture::CaptureMode;
use crate::input::InputMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CommonConfig {
    pub title: String,
    pub surface_class: String,
    pub input: InputMode,
    pub capture: CaptureMode,
    pub tap_delay: f64,
    pub stop_key: String,
    pub debug: bool,
}

impl Default for CommonConfig {
    fn default() -> Self {
        Self {
            title: String::new(),
            surface_class: String::new(),
            input: InputMode::Background,
            capture: CaptureMode::Auto,
            tap_delay: 0.3,
            stop_key: "esc".into(),
            debug: false,
        }
    }
}

impl CommonConfig {
    pub fn validate(&mut self) -> Result<()> {
        anyhow::ensure!((0.0..=10.0).contains(&self.tap_delay), "tap_delay must be between 0 and 10 s");
        self.tap_delay = self.tap_delay.max(0.01);
        crate::stop::parse_key(&self.stop_key)?;
        Ok(())
    }

    pub fn title(&self) -> Option<&str> {
        (!self.title.is_empty()).then_some(self.title.as_str())
    }

    pub fn surface_class(&self) -> Option<&str> {
        (!self.surface_class.is_empty()).then_some(self.surface_class.as_str())
    }
}

pub trait ToolConfig: Serialize + DeserializeOwned + Default + Clone {
    fn validate(&mut self) -> Result<()>;
}

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    if !path.exists() {
        return Ok(T::default());
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parse {}", path.display()))
}

pub fn save<T: Serialize>(value: &T, path: &Path) -> Result<()> {
    let text = toml::to_string_pretty(value).context("serialize config")?;
    std::fs::write(path, text).with_context(|| format!("write {}", path.display()))
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_path() -> PathBuf {
    exe_dir().join("config.toml")
}
