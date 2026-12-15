use std::ops::{Deref, DerefMut};

use anyhow::Result;
use e7_common::config::CommonConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GearConfig {
    #[serde(flatten)]
    pub common: CommonConfig,
    pub target_score: f64,
}

impl Default for GearConfig {
    fn default() -> Self {
        Self { common: CommonConfig::default(), target_score: 60.0 }
    }
}

impl Deref for GearConfig {
    type Target = CommonConfig;
    fn deref(&self) -> &CommonConfig {
        &self.common
    }
}

impl DerefMut for GearConfig {
    fn deref_mut(&mut self) -> &mut CommonConfig {
        &mut self.common
    }
}

impl e7_common::config::ToolConfig for GearConfig {
    fn validate(&mut self) -> Result<()> {
        self.common.validate()?;
        anyhow::ensure!((0.0..=200.0).contains(&self.target_score), "target_score must be between 0 and 200");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use e7_common::config::ToolConfig;

    #[test]
    fn defaults_roundtrip_and_validate() {
        let mut cfg = GearConfig::default();
        cfg.validate().expect("defaults are valid");
        let back: GearConfig = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert_eq!(back.target_score, 60.0);
    }
}
