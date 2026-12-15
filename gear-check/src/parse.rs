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
    let lower = text.to_ascii_lowercase();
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

fn has_rank(text: &str) -> bool {
    text.split_whitespace().any(|w| Rank::parse(w.trim_matches(|c: char| !c.is_ascii_alphabetic())).is_some())
}

fn on_item_card(lines: &[TextLine]) -> Vec<TextLine> {
    let Some(anchor) = lines.iter().filter(|l| has_rank(&l.text)).min_by(|a, b| a.y.total_cmp(&b.y)) else {
        return lines.to_vec();
    };
    let margin = 2.0 * anchor.height.max(1.0);
    lines.iter().filter(|l| l.y >= anchor.y - margin && l.x + l.width >= anchor.x - margin).cloned().collect()
}

pub fn item_from_lines(lines: &[TextLine]) -> (Item, Vec<String>) {
    let sorted = rows(&on_item_card(lines));
    let mut item = Item::default();
    let mut notes = Vec::new();

    let mut rank = None;
    let mut slot = None;
    let mut enhance = None;
    let mut level = None;
    for w in words(&sorted) {
        if rank.is_none() {
            rank = Rank::parse(&w);
        }
        if slot.is_none() {
            slot = Slot::parse(&w);
        }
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
    match enhance {
        Some(e) => item.enhance = e,
        None => notes.push("enhance level not found, assumed +15".into()),
    }
    match level {
        Some(l) => item.level = l,
        None => notes.push("item level not found, assumed 85".into()),
    }

    let stats: Vec<(Stat, f64)> = sorted.iter().filter_map(|l| stat_line(&l.text)).collect();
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
    fn skips_hero_totals() {
        let (item, _) = item_from_lines(&lines(&["Speed 40", "Attack 3,456", "Health 12%", "Defense 31"]));
        assert_eq!(item.main, Some(Stat::Speed));
        assert_eq!(item.subs, vec![(Stat::HealthPct, 12.0), (Stat::Defense, 31.0)]);
    }
}
