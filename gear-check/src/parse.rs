use crate::gear::{Item, Rank, Slot, Stat, LEVELS};

#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

const MAX_GAP_IN_HEIGHTS: f32 = 20.0;

pub fn rows(lines: &[TextLine]) -> Vec<TextLine> {
    let mut sorted = lines.to_vec();
    sorted.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Vec<TextLine>> = Vec::new();
    for line in sorted {
        let joined = rows.iter_mut().rev().take(3).find(|row| {
            let first = &row[0];
            let height = first.height.max(line.height).max(1.0);
            let near = row.iter().any(|l| {
                let gap = (line.x - (l.x + l.width)).max(l.x - (line.x + line.width));
                gap < MAX_GAP_IN_HEIGHTS * height
            });
            (line.y - first.y).abs() < 0.5 * height && near
        });
        match joined {
            Some(row) => row.push(line),
            None => rows.push(vec![line]),
        }
    }
    rows.into_iter()
        .map(|mut row| {
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
            let right = row.iter().map(|l| l.x + l.width).fold(f32::MIN, f32::max);
            TextLine {
                text: row.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" "),
                x: row[0].x,
                y: row.iter().map(|l| l.y).fold(f32::MAX, f32::min),
                width: right - row[0].x,
                height: row.iter().map(|l| l.height).fold(0.0, f32::max),
            }
        })
        .collect()
}

const NAMES: [(&str, Stat, Stat); 13] = [
    ("critical hit chance", Stat::CritChance, Stat::CritChance),
    ("critical hit damage", Stat::CritDamage, Stat::CritDamage),
    ("crit chance", Stat::CritChance, Stat::CritChance),
    ("crit damage", Stat::CritDamage, Stat::CritDamage),
    ("crit. chance", Stat::CritChance, Stat::CritChance),
    ("crit. damage", Stat::CritDamage, Stat::CritDamage),
    ("effect resistance", Stat::EffectResistance, Stat::EffectResistance),
    ("effectiveness", Stat::Effectiveness, Stat::Effectiveness),
    ("attack", Stat::AttackPct, Stat::Attack),
    ("defense", Stat::DefensePct, Stat::Defense),
    ("health", Stat::HealthPct, Stat::Health),
    ("speed", Stat::Speed, Stat::Speed),
    ("resistance", Stat::EffectResistance, Stat::EffectResistance),
];

fn number_after(rest: &str) -> Option<(f64, bool)> {
    let start = rest.find(|c: char| c.is_ascii_digit())?;
    let tail = &rest[start..];
    let end = tail.find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).unwrap_or(tail.len());
    let digits: String = tail[..end].chars().filter(|c| *c != ',').collect();
    let value: f64 = digits.trim_end_matches('.').parse().ok()?;
    let percent = tail[end..].trim_start().starts_with('%');
    Some((value, percent))
}

pub fn stat_line(text: &str) -> Option<(Stat, f64)> {
    let lower = text.split_whitespace().map(fix_percent).collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    let (pos, name, pct, flat) = NAMES
        .iter()
        .filter_map(|(n, p, f)| lower.find(n).map(|i| (i, *n, *p, *f)))
        .min_by_key(|(i, n, _, _)| (*i, usize::MAX - n.len()))?;
    let before = &lower[..pos];
    if before.chars().any(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let (value, percent) = number_after(&lower[pos + name.len()..])?;
    Some((if percent { pct } else { flat }, value))
}

fn plausible_sub(stat: Stat, value: f64) -> bool {
    let max = match stat {
        Stat::Attack => 400.0,
        Stat::Defense => 300.0,
        Stat::Health => 1700.0,
        Stat::Speed => 40.0,
        _ => 70.0,
    };
    value > 0.0 && value <= max
}

fn plausible_main(stat: Stat, value: f64) -> bool {
    let max = match stat {
        Stat::Attack => 700.0,
        Stat::Defense => 400.0,
        Stat::Health => 3500.0,
        Stat::Speed => 60.0,
        _ => 90.0,
    };
    value > 0.0 && value <= max
}

fn words(lines: &[TextLine]) -> impl Iterator<Item = String> + '_ {
    lines.iter().flat_map(|l| {
        l.text
            .split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '[' || c == ']')
            .map(|w| w.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '+')).to_string())
            .collect::<Vec<_>>()
    })
}

fn clean(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_ascii_alphabetic())
}

fn rank_of(text: &str) -> Option<Rank> {
    text.split_whitespace().map(clean).find(|w| !w.is_empty()).and_then(Rank::parse)
}

fn has_rank(text: &str) -> bool {
    rank_of(text).is_some()
}

fn slot_of(text: &str) -> Option<Slot> {
    text.split_whitespace().map(clean).find_map(Slot::parse)
}

fn title_slot(text: &str) -> bool {
    text.split_whitespace().map(clean).find(|w| !w.is_empty()).and_then(Slot::parse).is_some()
}

fn anchor(lines: &[TextLine]) -> Option<&TextLine> {
    let first = |f: fn(&str) -> bool| lines.iter().filter(|l| f(&l.text)).min_by(|a, b| a.y.total_cmp(&b.y));
    first(has_rank).or_else(|| first(title_slot))
}

pub fn card_region(lines: &[TextLine], width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let a = anchor(lines)?;
    let h = a.height.max(8.0);
    let x = (a.x - 7.0 * h).max(0.0) as u32;
    let y = (a.y - 2.0 * h).max(0.0) as u32;
    let w = width.saturating_sub(x);
    let hgt = (32.0 * h).min((height - y.min(height)) as f32) as u32;
    (w > 0 && hgt > 0).then_some((x, y, w, hgt))
}

pub fn inside(l: &TextLine, (x, y, w, h): (u32, u32, u32, u32)) -> bool {
    l.x >= x as f32
        && l.y >= y as f32
        && l.x + l.width <= (x + w) as f32 + 1.0
        && l.y + l.height <= (y + h) as f32 + 1.0
}

pub fn icon_region(lines: &[TextLine]) -> Option<(u32, u32, u32, u32)> {
    let a = anchor(lines)?;
    let h = a.height.max(8.0);
    let x = (a.x - 6.0 * h).max(0.0);
    let y = (a.y - 1.5 * h).max(0.0);
    Some((x as u32, y as u32, (a.x - x) as u32, (5.5 * h) as u32))
}

fn overlaps(a: &TextLine, b: &TextLine) -> bool {
    let x = a.x < b.x + b.width && b.x < a.x + a.width;
    let y = a.y < b.y + b.height && b.y < a.y + a.height;
    x && y
}

pub fn merge_lines(lines: &mut Vec<TextLine>, extra: Vec<TextLine>) {
    for e in extra {
        if !lines.iter().any(|l| overlaps(l, &e)) {
            lines.push(e);
        }
    }
}

fn fix_percent(token: &str) -> String {
    let t = token.trim();
    for bad in ["0/0", "0/6", "0/o", "o/o"] {
        if let Some(digits) = t.strip_suffix(bad) {
            if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
                return format!("{digits}%");
            }
        }
    }
    t.to_string()
}

fn guess_enhance_and_level(item: &Item, enhance: Option<u32>, level: Option<u32>) -> (u32, u32) {
    let fits = |enhance: u32, level: u32| !Item { enhance, level, ..item.clone() }.roll_guesses().is_empty();
    let enhances: Vec<u32> = match enhance {
        Some(e) => vec![e],
        None => (0..=5).map(|m| m * 3).collect(),
    };
    if item.subs.is_empty() {
        return (enhance.unwrap_or(15), level.unwrap_or(85));
    }
    let levels: Vec<u32> = match level {
        Some(l) => vec![l],
        None => vec![85],
    };
    for &l in &levels {
        for &e in &enhances {
            let expected = (item.rank.starting_subs() + (e / 3) as usize).min(4);
            if expected == item.subs.len() && fits(e, l) {
                return (e, l);
            }
        }
    }
    (enhance.unwrap_or(15), level.unwrap_or(90))
}

fn on_item_card(lines: &[TextLine]) -> Vec<TextLine> {
    let Some(anchor) = anchor(lines) else {
        return lines.to_vec();
    };
    let h = anchor.height.max(1.0);
    lines.iter().filter(|l| l.y >= anchor.y - 2.0 * h && l.x >= anchor.x - 7.0 * h).cloned().collect()
}

fn equipment_score(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase().replace(' ', "");
    let pos = lower.find("equipmentscore")?;
    number_after(&lower[pos + "equipmentscore".len()..]).map(|(v, _)| v)
}

pub fn item_from_lines(lines: &[TextLine]) -> (Item, Vec<String>) {
    let sorted = rows(&on_item_card(lines));
    let mut item = Item::default();
    let mut notes = Vec::new();

    let anchor_at =
        sorted.iter().position(|l| has_rank(&l.text)).or_else(|| sorted.iter().position(|l| title_slot(&l.text)));
    let rank = anchor_at.and_then(|i| rank_of(&sorted[i].text));
    let slot = anchor_at.and_then(|i| sorted[i..sorted.len().min(i + 2)].iter().find_map(|l| slot_of(&l.text)));
    let mut enhance = None;
    let mut level = None;
    for w in words(&sorted) {
        if enhance.is_none() {
            if let Some(n) = w.strip_prefix('+').and_then(|n| n.parse::<u32>().ok()).filter(|n| *n <= 15) {
                enhance = Some(n);
            }
        }
        if level.is_none() {
            level = w.parse::<u32>().ok().filter(|n| LEVELS.contains(n));
        }
    }
    match rank {
        Some(r) => item.rank = r,
        None => notes.push("rank not found, assumed Epic".into()),
    }
    item.slot = slot;
    if let Some(e) = enhance {
        item.enhance = e;
    }
    if let Some(l) = level {
        item.level = l;
    }

    item.game_score = sorted.iter().rev().find_map(|l| equipment_score(&l.text));
    let stats: Vec<(Stat, f64)> =
        sorted.iter().filter(|l| equipment_score(&l.text).is_none()).filter_map(|l| stat_line(&l.text)).collect();
    let mut rest = stats.as_slice();
    if let Some(((stat, value), tail)) = rest.split_first() {
        if plausible_main(*stat, *value) {
            item.main = Some(*stat);
            rest = tail;
        }
    }
    for (stat, value) in rest {
        if item.subs.len() == 4 {
            break;
        }
        if Some(*stat) == item.main || item.subs.iter().any(|(s, _)| s == stat) || !plausible_sub(*stat, *value) {
            continue;
        }
        item.subs.push((*stat, *value));
    }
    if enhance.is_none() || level.is_none() {
        let (e, l) = guess_enhance_and_level(&item, enhance, level);
        if enhance.is_none() {
            item.enhance = e;
            notes.push(format!(
                "enhance level not shown in text; the values fit +{e} (change it if the badge says otherwise)"
            ));
        }
        if level.is_none() {
            item.level = l;
            notes.push(match l {
                90 => "item level not shown in text; the values are too high for level 85, assumed a reforged 90 \
                       (pick 88 if it is a level 88 item)"
                    .into(),
                l => format!("item level not shown in text, assumed {l}"),
            });
        }
    }
    if item.main.is_none() {
        notes.push("main stat not found".into());
    }
    if item.subs.is_empty() {
        notes.push("no substats found: open the item's details in game and try again".into());
    }
    (item, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(texts: &[&str]) -> Vec<TextLine> {
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| TextLine { text: t.to_string(), x: 0.0, y: i as f32 * 30.0, width: 100.0, height: 20.0 })
            .collect()
    }

    #[test]
    fn reads_stat_lines() {
        assert_eq!(stat_line("Attack 12%"), Some((Stat::AttackPct, 12.0)));
        assert_eq!(stat_line("Attack 45"), Some((Stat::Attack, 45.0)));
        assert_eq!(stat_line("Critical Hit Damage 21 %"), Some((Stat::CritDamage, 21.0)));
        assert_eq!(stat_line("Health 1,234"), Some((Stat::Health, 1234.0)));
        assert_eq!(stat_line("Effect Resistance 8%"), Some((Stat::EffectResistance, 8.0)));
        assert_eq!(stat_line("Speed 14"), Some((Stat::Speed, 14.0)));
        assert_eq!(stat_line("Set Effect: Attack +45%"), None);
        assert_eq!(stat_line("Critical Hit Damage 240/6"), Some((Stat::CritDamage, 24.0)));
        assert_eq!(stat_line("HealthO 90/0"), Some((Stat::HealthPct, 9.0)));
        assert_eq!(stat_line("Speed 20"), Some((Stat::Speed, 20.0)));
    }

    #[test]
    fn builds_an_item() {
        let (item, notes) = item_from_lines(&lines(&[
            "+15 Epic Ring",
            "85",
            "Attack 65%",
            "Speed 14",
            "Critical Hit Chance 4%",
            "Health 13%",
            "Effectiveness 6%",
        ]));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(item.rank, Rank::Epic);
        assert_eq!(item.slot, Some(Slot::Ring));
        assert_eq!(item.enhance, 15);
        assert_eq!(item.level, 85);
        assert_eq!(item.main, Some(Stat::AttackPct));
        assert_eq!(item.subs.len(), 4);
        assert_eq!(item.subs[0], (Stat::Speed, 14.0));
    }

    #[test]
    fn joins_names_and_values_on_one_row() {
        let parts = vec![
            TextLine { text: "52%".into(), x: 900.0, y: 101.0, width: 40.0, height: 20.0 },
            TextLine { text: "Critical Hit Damage".into(), x: 700.0, y: 100.0, width: 180.0, height: 22.0 },
            TextLine { text: "Speed".into(), x: 700.0, y: 140.0, width: 50.0, height: 20.0 },
            TextLine { text: "9".into(), x: 900.0, y: 139.0, width: 10.0, height: 20.0 },
            TextLine { text: "Attack 3,456".into(), x: 40.0, y: 100.0, width: 120.0, height: 20.0 },
        ];
        let joined: Vec<String> = rows(&parts).into_iter().map(|l| l.text).collect();
        assert_eq!(joined, vec!["Critical Hit Damage 52%", "Attack 3,456", "Speed 9"]);
    }

    #[test]
    fn reads_an_ocr_screen() {
        let raw = [
            (80.0, 204.0, 120.0, 20.0, "Attack 3,456"),
            (761.0, 126.0, 246.0, 26.0, "+12 Epic Necklace"),
            (760.0, 164.0, 24.0, 17.0, "85"),
            (761.0, 206.0, 256.0, 26.0, "Critical Hit Damage"),
            (761.0, 254.0, 61.0, 21.0, "Speed"),
            (760.0, 288.0, 61.0, 17.0, "Attack"),
            (761.0, 322.0, 180.0, 17.0, "Critical Hit Chance"),
            (762.0, 356.0, 61.0, 17.0, "Health"),
            (1101.0, 206.0, 55.0, 22.0, "52%"),
            (1100.0, 254.0, 11.0, 17.0, "9"),
            (1102.0, 288.0, 40.0, 17.0, "12%"),
            (1100.0, 322.0, 30.0, 17.0, "4%"),
            (1102.0, 356.0, 30.0, 17.0, "171"),
        ];
        let lines: Vec<TextLine> = raw
            .iter()
            .map(|(x, y, w, h, t)| TextLine { text: t.to_string(), x: *x, y: *y, width: *w, height: *h })
            .collect();
        let (item, notes) = item_from_lines(&lines);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(item.main, Some(Stat::CritDamage));
        assert_eq!(
            item.subs,
            vec![(Stat::Speed, 9.0), (Stat::AttackPct, 12.0), (Stat::CritChance, 4.0), (Stat::Health, 171.0)]
        );
    }

    #[test]
    fn reads_the_live_inventory_card() {
        let raw = [
            (402.0, 232.0, 66.0, 30.0, "j % 180/1"),
            (886.0, 98.0, 229.0, 21.0, "EquipmentScore 1126/1200"),
            (974.0, 186.0, 68.0, 18.0, "Epic Ring"),
            (884.0, 332.0, 60.0, 18.0, "Attack"),
            (884.0, 374.0, 150.0, 20.0, "Critical Hit Damage"),
            (885.0, 396.0, 50.0, 16.0, "Health"),
            (884.0, 418.0, 144.0, 16.0, "Critical Hit Chance"),
            (884.0, 441.0, 48.0, 20.0, "Speed"),
            (885.0, 474.0, 140.0, 21.0, "Equipment Score"),
            (1176.0, 333.0, 42.0, 18.0, "65%"),
            (1176.0, 375.0, 42.0, 18.0, "24%"),
            (1188.0, 396.0, 30.0, 17.0, "9%"),
            (1188.0, 418.0, 30.0, 18.0, "6%"),
            (1195.0, 440.0, 23.0, 18.0, "20"),
            (1188.0, 474.0, 32.0, 17.0, "111"),
        ];
        let lines: Vec<TextLine> = raw
            .iter()
            .map(|(x, y, w, h, t)| TextLine { text: t.to_string(), x: *x, y: *y, width: *w, height: *h })
            .collect();
        let (item, notes) = item_from_lines(&lines);
        assert!(notes.iter().any(|n| n.contains("reforged")), "{notes:?}");
        assert_eq!(item.main, Some(Stat::AttackPct));
        assert_eq!(item.level, 90);
        assert_eq!(item.enhance, 15);
        assert_eq!(item.game_score, Some(111.0));
        assert_eq!(
            item.subs,
            vec![(Stat::CritDamage, 24.0), (Stat::HealthPct, 9.0), (Stat::CritChance, 6.0), (Stat::Speed, 20.0)]
        );
        assert!(card_region(&lines, 1280, 720).is_some());
    }

    #[test]
    fn skips_hero_totals() {
        let (item, _) = item_from_lines(&lines(&["Speed 40", "Attack 3,456", "Health 12%", "Defense 31"]));
        assert_eq!(item.main, Some(Stat::Speed));
        assert_eq!(item.subs, vec![(Stat::HealthPct, 12.0), (Stat::Defense, 31.0)]);
    }
}
