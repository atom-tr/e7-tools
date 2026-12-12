use std::ops::{Deref, DerefMut};

use anyhow::Result;
use e7_common::config::CommonConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ForgeConfig {
    #[serde(flatten)]
    pub common: CommonConfig,
    pub upgrade: bool,
    pub fever: bool,
    pub sell_at: u32,
    pub missions: bool,
    pub challenge: bool,
    pub poll: f64,
}

impl Default for ForgeConfig {
    fn default() -> Self {
        Self {
            common: CommonConfig::default(),
            sell_at: 100,
            upgrade: true,
            fever: true,
            missions: true,
            challenge: true,
            poll: 3.0,
        }
    }
}

impl Deref for ForgeConfig {
    type Target = CommonConfig;
    fn deref(&self) -> &CommonConfig {
        &self.common
    }
}

impl DerefMut for ForgeConfig {
    fn deref_mut(&mut self) -> &mut CommonConfig {
        &mut self.common
    }
}

impl e7_common::config::ToolConfig for ForgeConfig {
    fn validate(&mut self) -> Result<()> {
        self.common.validate()?;
        anyhow::ensure!((0.5..=600.0).contains(&self.poll), "poll must be between 0.5 and 600 s");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use e7_common::config::ToolConfig;

    #[test]
    fn defaults_roundtrip_and_validate() {
        let mut cfg = ForgeConfig::default();
        cfg.validate().expect("defaults are valid");
        let text = toml::to_string_pretty(&cfg).expect("serializes");
        let back: ForgeConfig = toml::from_str(&text).expect("parses");
        assert_eq!(back.sell_at, 100);
        assert!(back.upgrade && back.fever && back.missions && back.challenge);
    }

    #[test]
    fn rejects_bad_poll() {
        let mut cfg = ForgeConfig { poll: 0.1, ..ForgeConfig::default() };
        assert!(cfg.validate().is_err());
    }
}
