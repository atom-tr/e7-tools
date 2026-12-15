use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

use anyhow::Result;
use e7_common::config::CommonConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DraftConfig {
    #[serde(flatten)]
    pub common: CommonConfig,
    pub players: u32,
    pub days: u32,
    pub owned: Vec<String>,
    pub sidecar: bool,
}

impl Default for DraftConfig {
    fn default() -> Self {
        Self { common: CommonConfig::default(), players: 1000, days: 60, owned: Vec::new(), sidecar: true }
    }
}

impl Deref for DraftConfig {
    type Target = CommonConfig;
    fn deref(&self) -> &CommonConfig {
        &self.common
    }
}

impl DerefMut for DraftConfig {
    fn deref_mut(&mut self) -> &mut CommonConfig {
        &mut self.common
    }
}

impl e7_common::config::ToolConfig for DraftConfig {
    fn validate(&mut self) -> Result<()> {
        self.common.validate()?;
        anyhow::ensure!((10..=20000).contains(&self.players), "players must be between 10 and 20000");
        anyhow::ensure!((1..=365).contains(&self.days), "days must be between 1 and 365");
        Ok(())
    }
}

pub fn data_dir() -> PathBuf {
    e7_common::config::exe_dir().join("data")
}
