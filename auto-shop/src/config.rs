use std::ops::{Deref, DerefMut};

use anyhow::Result;
use e7_common::config::CommonConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShopConfig {
    #[serde(flatten)]
    pub common: CommonConfig,
    pub budget: u32,
    pub covenant: bool,
    pub mystic: bool,
    pub friendship: bool,
    pub screenshot_delay: f64,
    pub threshold: f32,
    pub random_offset: bool,
    pub auto_escape: bool,
}

impl Default for ShopConfig {
    fn default() -> Self {
        Self {
            common: CommonConfig::default(),
            budget: 0,
            covenant: true,
            mystic: true,
            friendship: false,
            screenshot_delay: 0.3,
            threshold: 0.8,
            random_offset: false,
            auto_escape: true,
        }
    }
}

impl Deref for ShopConfig {
    type Target = CommonConfig;
    fn deref(&self) -> &CommonConfig {
        &self.common
    }
}

impl DerefMut for ShopConfig {
    fn deref_mut(&mut self) -> &mut CommonConfig {
        &mut self.common
    }
}

impl e7_common::config::ToolConfig for ShopConfig {
    fn validate(&mut self) -> Result<()> {
        self.common.validate()?;
        anyhow::ensure!((0.0..=10.0).contains(&self.screenshot_delay), "screenshot_delay must be between 0 and 10 s");
        anyhow::ensure!((0.3..=0.99).contains(&self.threshold), "threshold must be between 0.3 and 0.99");
        anyhow::ensure!(self.budget <= 100_000_000, "budget is too large");
        anyhow::ensure!(self.covenant || self.mystic || self.friendship, "select at least one item to buy");
        self.screenshot_delay = self.screenshot_delay.max(0.01);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use e7_common::config::ToolConfig;

    #[test]
    fn defaults_roundtrip_and_validate() {
        let mut cfg = ShopConfig::default();
        cfg.validate().expect("defaults are valid");
        let text = toml::to_string_pretty(&cfg).expect("serializes");
        let back: ShopConfig = toml::from_str(&text).expect("parses");
        assert_eq!(back.budget, cfg.budget);
        assert_eq!(back.common.stop_key, "esc");
    }

    #[test]
    fn partial_file_keeps_defaults() {
        let cfg: ShopConfig = toml::from_str("budget = 300\n").expect("parses");
        assert_eq!(cfg.budget, 300);
        assert!(cfg.covenant && cfg.mystic);
    }
}
