use std::path::Path;

use anyhow::{Context, Result};
use e7_common::say;
use rayon::prelude::*;
use serde::Deserialize;

use crate::heroes::{base_code, valid_code};
use crate::vision::{self, Part, Templates};

pub const TEMPLATES: &str = "templates.bin.gz";
pub const ICONS: &str = "icons";
pub const ICON_SIZE: u32 = 40;
const STAMP: &str = "templates.sha";
const TREE_URL: &str = "https://api.github.com/repos/CeciliaBot/E7Assets-Temp/git/trees/main?recursive=1";
const RAW_URL: &str = "https://raw.githubusercontent.com/CeciliaBot/E7Assets-Temp/main/";

#[derive(Deserialize)]
struct Tree {
    sha: String,
    tree: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wide,
    Round,
}

pub fn picture(path: &str) -> Option<(String, Kind)> {
    let name = path.strip_prefix("assets/face/")?.strip_suffix(".png")?;
    let (code, kind) = name.rsplit_once('_')?;
    let kind = match kind {
        "l" => Kind::Wide,
        "s" => Kind::Round,
        _ => return None,
    };
    let base = base_code(code);
    let skin = &code[base.len()..];
    let skin_ok =
        skin.is_empty() || (skin.len() == 4 && skin.starts_with("_s") && skin[2..].bytes().all(|b| b.is_ascii_digit()));
    if !valid_code(base) || !skin_ok || (kind == Kind::Round && !skin.is_empty()) {
        return None;
    }
    Some((code.to_string(), kind))
}

pub fn build(pictures: &[(String, Kind, image::RgbaImage)]) -> Templates {
    let mut cards: Vec<Part> = (0..4).map(|_| Part::default()).collect();
    let mut preban = Part::default();
    for (code, kind, img) in pictures {
        let base = base_code(code);
        match kind {
            Kind::Wide => {
                for (i, part) in cards.iter_mut().enumerate() {
                    vision::card_template(part, i, base, img);
                }
            }
            Kind::Round => vision::preban_template(&mut preban, base, img),
        }
    }
    Templates { cards, preban }
}

pub fn update(dir: &Path, force: bool) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let tree: Tree = serde_json::from_slice(&crate::http().get(TREE_URL)?).context("parse the hero picture list")?;
    let stamp = dir.join(STAMP);
    if !force
        && dir.join(TEMPLATES).exists()
        && dir.join(ICONS).is_dir()
        && std::fs::read_to_string(&stamp).ok().as_deref() == Some(tree.sha.as_str())
    {
        say!("Hero pictures: no change since the last update.");
        return Ok(());
    }
    let wanted: Vec<(String, Kind, String)> =
        tree.tree.into_iter().filter_map(|n| picture(&n.path).map(|(c, k)| (c, k, n.path))).collect();
    say!("Downloading {} hero pictures (they are turned into small templates and not kept)...", wanted.len());
    let pool = rayon::ThreadPoolBuilder::new().num_threads(6).build()?;
    let pictures: Vec<(String, Kind, image::RgbaImage)> = pool.install(|| {
        wanted
            .par_iter()
            .filter_map(|(code, kind, path)| {
                let got = crate::http()
                    .get(&format!("{RAW_URL}{path}"))
                    .and_then(|b| Ok(image::load_from_memory(&b)?.to_rgba8()));
                match got {
                    Ok(img) => Some((code.clone(), *kind, img)),
                    Err(e) => {
                        say!("skip {path}: {e:#}");
                        None
                    }
                }
            })
            .collect()
    });
    let mut pictures = pictures;
    pictures.sort_by(|a, b| a.0.cmp(&b.0));
    let templates = build(&pictures);
    templates.save(&dir.join(TEMPLATES))?;
    let icons = dir.join(ICONS);
    std::fs::create_dir_all(&icons)?;
    for (code, kind, img) in &pictures {
        if *kind == Kind::Round {
            let small = image::imageops::resize(img, ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Lanczos3);
            small.save(icons.join(format!("{code}.png"))).with_context(|| format!("save the icon of {code}"))?;
        }
    }
    std::fs::write(&stamp, &tree.sha)?;
    let size = std::fs::metadata(dir.join(TEMPLATES)).map(|m| m.len()).unwrap_or(0);
    say!(
        "Templates: {} card pictures, {} pre-ban icons, {:.1} MB",
        templates.cards[0].codes.len(),
        templates.preban.codes.len(),
        size as f64 / 1e6
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_hero_pictures_only() {
        assert_eq!(picture("assets/face/c1091_l.png"), Some(("c1091".into(), Kind::Wide)));
        assert_eq!(picture("assets/face/c1091_s01_l.png"), Some(("c1091_s01".into(), Kind::Wide)));
        assert_eq!(picture("assets/face/c1091_s.png"), Some(("c1091".into(), Kind::Round)));
        assert_eq!(picture("assets/face/c1091_s01_s.png"), None);
        assert_eq!(picture("assets/face/m0001_l.png"), None);
        assert_eq!(picture("assets/other/c1091_l.png"), None);
    }
}
