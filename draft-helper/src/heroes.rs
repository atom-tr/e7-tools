use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const HERO_URL: &str = "https://static-pubcomm.onstove.com/gameRecord/epic7/epic7_hero.json";
pub const FILE: &str = "heroes.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Hero {
    pub name: String,
    pub element: String,
    pub role: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Heroes {
    pub heroes: BTreeMap<String, Hero>,
}

#[derive(Deserialize)]
struct Official {
    en: Vec<OfficialHero>,
}

#[derive(Deserialize)]
struct OfficialHero {
    code: String,
    name: String,
    #[serde(default)]
    job_cd: String,
    #[serde(default)]
    attribute_cd: String,
}

pub fn base_code(code: &str) -> &str {
    code.get(..5).unwrap_or(code)
}

pub fn valid_code(code: &str) -> bool {
    let b = code.as_bytes();
    b.len() == 5 && b[0] == b'c' && b[1..].iter().all(u8::is_ascii_digit)
}

impl Heroes {
    pub fn parse_official(bytes: &[u8]) -> Result<Self> {
        let list: Official = serde_json::from_slice(bytes).context("parse the official hero list")?;
        let heroes = list
            .en
            .into_iter()
            .filter(|h| valid_code(&h.code) && !h.name.is_empty())
            .map(|h| (h.code, Hero { name: h.name, element: h.attribute_cd, role: h.job_cd }))
            .collect();
        Ok(Self { heroes })
    }

    pub fn download(dir: &Path) -> Result<Self> {
        let heroes = Self::parse_official(&crate::http().get(HERO_URL)?)?;
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(FILE), serde_json::to_vec(&heroes)?)?;
        Ok(heroes)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE);
        let bytes = std::fs::read(&path).with_context(|| format!("read {} (run update-data first)", path.display()))?;
        serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))
    }

    pub fn name<'a>(&'a self, code: &'a str) -> &'a str {
        self.heroes.get(base_code(code)).map(|h| h.name.as_str()).unwrap_or(code)
    }

    pub fn find(&self, name: &str) -> Option<&str> {
        let want = name.trim().to_lowercase();
        if want.is_empty() {
            return None;
        }
        if let Some((code, _)) = self.heroes.get_key_value(want.as_str()) {
            return Some(code);
        }
        self.heroes.iter().find(|(_, h)| h.name.to_lowercase() == want).map(|(c, _)| c.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_official_list_and_finds_names() {
        let json =
            br#"{"en":[{"code":"c2007","grade":"5","name":"Arbiter Vildred","job_cd":"assassin","attribute_cd":"dark"},
            {"code":"npc01","name":"x"}],"ko":[]}"#;
        let h = Heroes::parse_official(json).unwrap();
        assert_eq!(h.heroes.len(), 1);
        assert_eq!(h.name("c2007_s01"), "Arbiter Vildred");
        assert_eq!(h.find("arbiter vildred"), Some("c2007"));
        assert_eq!(h.find("c2007"), Some("c2007"));
        assert_eq!(h.find("nobody"), None);
    }
}
