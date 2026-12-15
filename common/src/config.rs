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
    pub discord_webhook: String,
    pub telegram_token: String,
    pub telegram_chat_id: String,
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
            discord_webhook: String::new(),
            telegram_token: String::new(),
            telegram_chat_id: String::new(),
        }
    }
}

impl CommonConfig {
    pub fn validate(&mut self) -> Result<()> {
        anyhow::ensure!((0.0..=10.0).contains(&self.tap_delay), "tap_delay must be between 0 and 10 s");
        self.tap_delay = self.tap_delay.max(0.01);
        crate::stop::parse_key(&self.stop_key)?;
        crate::notify::Notifier::from_config(self, "").check()?;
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

pub fn debug_dir() -> PathBuf {
    exe_dir().join("debug")
}

pub fn exe_dir() -> PathBuf {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    outside_app_bundle(dir)
}

fn outside_app_bundle(dir: PathBuf) -> PathBuf {
    let bundle = dir.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    match bundle.and_then(Path::parent) {
        Some(parent) => parent.to_path_buf(),
        None => dir,
    }
}

pub fn default_path() -> PathBuf {
    exe_dir().join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::outside_app_bundle;
    use std::path::PathBuf;

    #[test]
    fn settings_live_next_to_the_app_bundle() {
        let inside = PathBuf::from("/Users/me/Tools/E7 Forge Event.app/Contents/MacOS");
        assert_eq!(outside_app_bundle(inside), PathBuf::from("/Users/me/Tools"));
        let plain = PathBuf::from("C:/Tools/e7-forge-event");
        assert_eq!(outside_app_bundle(plain.clone()), plain);
    }
}
