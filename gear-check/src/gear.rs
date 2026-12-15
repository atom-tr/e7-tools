use std::fmt;

use anyhow::{bail, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stat {
    AttackPct,
    DefensePct,
    HealthPct,
    Effectiveness,
    EffectResistance,
    CritChance,
    CritDamage,
    Speed,
    Attack,
    Defense,
    Health,
}

pub const ALL_STATS: [Stat; 11] = [
    Stat::AttackPct,
    Stat::DefensePct,
    Stat::HealthPct,
    Stat::Effectiveness,
    Stat::EffectResistance,
    Stat::CritChance,
    Stat::CritDamage,
    Stat::Speed,
    Stat::Attack,
    Stat::Defense,
    Stat::Health,
];

impl Stat {
    pub fn name(self) -> &'static str {
        match self {
            Stat::AttackPct => "Attack %",
            Stat::DefensePct => "Defense %",
            Stat::HealthPct => "Health %",
            Stat::Effectiveness => "Effectiveness",
            Stat::EffectResistance => "Effect Resistance",
            Stat::CritChance => "Crit Chance",
            Stat::CritDamage => "Crit Damage",
            Stat::Speed => "Speed",
            Stat::Attack => "Attack",
            Stat::Defense => "Defense",
            Stat::Health => "Health",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Stat::AttackPct => "atk%",
            Stat::DefensePct => "def%",
            Stat::HealthPct => "hp%",
            Stat::Effectiveness => "eff",
            Stat::EffectResistance => "res",
            Stat::CritChance => "cc",
            Stat::CritDamage => "cd",
            Stat::Speed => "spd",
            Stat::Attack => "atk",
            Stat::Defense => "def",
            Stat::Health => "hp",
        }
    }

    pub fn parse(text: &str) -> Option<Stat> {
        let t = text.trim().to_ascii_lowercase();
        ALL_STATS.into_iter().find(|s| s.short() == t || s.name().to_ascii_lowercase() == t)
    }

    pub fn percent(self) -> bool {
        !matches!(self, Stat::Speed | Stat::Attack | Stat::Defense | Stat::Health)
    }

    pub fn weight(self) -> f64 {
        match self {
            Stat::AttackPct | Stat::DefensePct | Stat::HealthPct | Stat::Effectiveness | Stat::EffectResistance => 1.0,
            Stat::CritChance => 8.0 / 5.0,
            Stat::CritDamage => 8.0 / 7.0,
            Stat::Speed => 2.0,
            Stat::Attack => 3.46 / 39.0,
            Stat::Defense => 4.99 / 31.0,
            Stat::Health => 3.09 / 174.0,
        }
    }

    fn flat(self) -> bool {
        matches!(self, Stat::Attack | Stat::Defense | Stat::Health)
    }

    pub fn reforge_bonus(self, rolls: u32) -> f64 {
        let r = rolls.clamp(1, 6) as usize - 1;
        match self {
            Stat::AttackPct | Stat::DefensePct | Stat::HealthPct | Stat::Effectiveness | Stat::EffectResistance => {
                [1.0, 3.0, 4.0, 5.0, 7.0, 8.0][r]
            }
            Stat::CritChance => (r + 1) as f64,
            Stat::CritDamage => [1.0, 2.0, 3.0, 4.0, 6.0, 7.0][r],
            Stat::Speed => [0.0, 1.0, 2.0, 3.0, 4.0, 4.0][r],
            Stat::Attack => 11.0 * (r + 1) as f64,
            Stat::Defense => 9.0 * (r + 1) as f64,
            Stat::Health => 56.0 * (r + 1) as f64,
        }
    }

    pub fn format(self, value: f64) -> String {
        if self.percent() {
            format!("{value:.0}%")
        } else {
            format!("{value:.0}")
        }
    }
}

impl fmt::Display for Stat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Normal,
    Good,
    Rare,
    Heroic,
    Epic,
}

pub const RANKS: [Rank; 5] = [Rank::Normal, Rank::Good, Rank::Rare, Rank::Heroic, Rank::Epic];

impl Rank {
    pub fn name(self) -> &'static str {
        match self {
            Rank::Normal => "Normal",
            Rank::Good => "Good",
            Rank::Rare => "Rare",
            Rank::Heroic => "Heroic",
            Rank::Epic => "Epic",
        }
    }

    pub fn parse(text: &str) -> Option<Rank> {
        RANKS.into_iter().find(|r| r.name().eq_ignore_ascii_case(text.trim()))
    }

    pub fn starting_subs(self) -> usize {
        match self {
            Rank::Normal => 0,
            Rank::Good => 1,
            Rank::Rare => 2,
            Rank::Heroic => 3,
            Rank::Epic => 4,
        }
    }

    fn power(self) -> f64 {
        match self {
            Rank::Normal => 0.8,
            Rank::Good => 0.85,
            Rank::Rare => 0.9,
            Rank::Heroic => 0.95,
            Rank::Epic => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Weapon,
    Helmet,
    Armor,
    Necklace,
    Ring,
    Boots,
}

pub const SLOTS: [Slot; 6] = [Slot::Weapon, Slot::Helmet, Slot::Armor, Slot::Necklace, Slot::Ring, Slot::Boots];

impl Slot {
    pub fn name(self) -> &'static str {
        match self {
            Slot::Weapon => "Weapon",
            Slot::Helmet => "Helmet",
            Slot::Armor => "Armor",
            Slot::Necklace => "Necklace",
            Slot::Ring => "Ring",
            Slot::Boots => "Boots",
        }
    }

    pub fn parse(text: &str) -> Option<Slot> {
        SLOTS.into_iter().find(|s| s.name().eq_ignore_ascii_case(text.trim()))
    }

    pub fn allows(self, stat: Stat) -> bool {
        match self {
            Slot::Weapon => !matches!(stat, Stat::Defense | Stat::DefensePct),
            Slot::Armor => !matches!(stat, Stat::Attack | Stat::AttackPct),
            _ => true,
        }
    }
}

pub const LEVELS: [u32; 3] = [85, 88, 90];

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub rank: Rank,
    pub slot: Option<Slot>,
    pub level: u32,
    pub enhance: u32,
    pub main: Option<Stat>,
    pub subs: Vec<(Stat, f64)>,
    pub game_score: Option<f64>,
}

impl Default for Item {
    fn default() -> Self {
        Self { rank: Rank::Epic, slot: None, level: 85, enhance: 15, main: None, subs: Vec::new(), game_score: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollRange {
    pub low: f64,
    pub high: f64,
}

pub fn roll_range(stat: Stat, level: u32, rank: Rank) -> RollRange {
    let high_tier = level >= 88;
    let (low, high) = match stat {
        Stat::AttackPct | Stat::DefensePct | Stat::HealthPct | Stat::Effectiveness | Stat::EffectResistance => {
            if high_tier {
                (5.0, 9.0)
            } else {
                (4.0, 8.0)
            }
        }
        Stat::CritChance => (3.0, if high_tier { 6.0 } else { 5.0 }),
        Stat::CritDamage => (4.0, if high_tier { 8.0 } else { 7.0 }),
        Stat::Speed => {
            if high_tier {
                (3.0, 5.0)
            } else {
                (1.0, 4.0)
            }
        }
        Stat::Attack => {
            if high_tier {
                (16.0 * 2.37, 32.0 * 1.67)
            } else {
                (14.0 * 2.37, 28.0 * 1.67)
            }
        }
        Stat::Defense => {
            if high_tier {
                (8.0 * 4.0, 16.0 * 2.5)
            } else {
                (7.0 * 4.0, 14.0 * 2.5)
            }
        }
        Stat::Health => {
            if high_tier {
                (51.0 * 3.5, 102.0 * 2.25)
            } else {
                (45.0 * 3.5, 90.0 * 2.25)
            }
        }
    };
    let power = if stat.flat() { rank.power() } else { 1.0 };
    RollRange { low: (low * power).floor(), high: (high * power).floor() }
}

fn sim_range(stat: Stat, level: u32, rank: Rank) -> (u32, u32) {
    let r = roll_range(stat, level, rank);
    let low = if stat == Stat::Speed && level < 88 { 2.0 } else { r.low };
    (low as u32, r.high as u32)
}

pub fn score_of(subs: &[(Stat, f64)]) -> f64 {
    subs.iter().map(|(s, v)| s.weight() * v).sum()
}

impl Item {
    pub fn score(&self) -> f64 {
        score_of(&self.subs)
    }

    pub fn milestones(&self) -> u32 {
        self.enhance.min(15) / 3
    }

    pub fn total_rolls(&self) -> u32 {
        self.rank.starting_subs() as u32 + self.milestones()
    }

    pub fn reforgeable(&self) -> bool {
        self.level == 85
    }

    pub fn validate(&self) -> Result<()> {
        if self.subs.is_empty() {
            bail!("no substats");
        }
        if self.subs.len() > 4 {
            bail!("an item has at most 4 substats");
        }
        for (i, (s, _)) in self.subs.iter().enumerate() {
            if self.subs[..i].iter().any(|(t, _)| t == s) {
                bail!("{s} is listed twice");
            }
            if Some(*s) == self.main {
                bail!("{s} is the main stat, it cannot also be a substat");
            }
        }
        let expected = (self.rank.starting_subs() + self.milestones() as usize).min(4);
        if self.level != 90 && self.subs.len() != expected {
            bail!(
                "a {} item at +{} has {expected} substats, not {} (check the rank and the enhance level)",
                self.rank.name(),
                self.enhance,
                self.subs.len()
            );
        }
        Ok(())
    }

    pub fn roll_guesses(&self) -> Vec<Vec<u32>> {
        let n = self.subs.len();
        let total = self.total_rolls() as usize;
        if n == 0 || total < n || self.level == 90 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut current = vec![1u32; n];
        fn place(item: &Item, idx: usize, left: u32, current: &mut Vec<u32>, out: &mut Vec<Vec<u32>>) {
            let n = current.len();
            if idx == n - 1 {
                current[idx] = 1 + left;
                if item.fits(idx, current[idx]) {
                    out.push(current.clone());
                }
                return;
            }
            for extra in 0..=left {
                current[idx] = 1 + extra;
                if item.fits(idx, current[idx]) {
                    place(item, idx + 1, left - extra, current, out);
                }
            }
        }
        place(self, 0, (total - n) as u32, &mut current, &mut out);
        out
    }

    fn fits(&self, idx: usize, rolls: u32) -> bool {
        let (stat, value) = self.subs[idx];
        let r = roll_range(stat, self.level, self.rank);
        let rolls = rolls as f64;
        value + 0.5 >= rolls * r.low && value - 0.5 <= rolls * r.high
    }

    fn misfit(&self, rolls: &[u32]) -> f64 {
        self.subs
            .iter()
            .zip(rolls)
            .map(|((stat, value), &n)| {
                let r = roll_range(*stat, self.level, self.rank);
                let mid = n as f64 * (r.low + r.high) / 2.0;
                let half = (n as f64 * (r.high - r.low) / 2.0).max(1.0);
                ((value - mid) / half).powi(2)
            })
            .sum()
    }

    pub fn likely_rolls(&self) -> Option<Vec<u32>> {
        let guesses = self.roll_guesses();
        guesses.into_iter().min_by(|a, b| self.misfit(a).total_cmp(&self.misfit(b)))
    }

    pub fn reforged_with(&self, rolls: &[u32]) -> Vec<(Stat, f64)> {
        self.subs.iter().zip(rolls).map(|((s, v), &n)| (*s, v + s.reforge_bonus(n))).collect()
    }

    pub fn reforged_score_range(&self) -> Option<(f64, f64)> {
        if !self.reforgeable() {
            return None;
        }
        let scores: Vec<f64> = self.roll_guesses().iter().map(|r| score_of(&self.reforged_with(r))).collect();
        let min = scores.iter().copied().reduce(f64::min)?;
        let max = scores.iter().copied().reduce(f64::max)?;
        Some((min, max))
    }
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn between(&mut self, low: u32, high: u32) -> u32 {
        low + (self.next() % (high - low + 1) as u64) as u32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outlook {
    pub trials: usize,
    pub target: f64,
    pub chance: f64,
    pub chance_reforged: Option<f64>,
    pub median: f64,
    pub p90: f64,
    pub median_reforged: Option<f64>,
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[i]
}

pub fn outlook(item: &Item, target: f64, trials: usize, seed: u64) -> Option<Outlook> {
    let start_rolls = item.likely_rolls()?;
    let remaining = 5u32.saturating_sub(item.milestones());
    let mut rng = Rng::new(seed);
    let mut finals = Vec::with_capacity(trials);
    let mut reforged = Vec::with_capacity(trials);
    for _ in 0..trials {
        let mut subs = item.subs.clone();
        let mut rolls = start_rolls.clone();
        for _ in 0..remaining {
            if subs.len() < 4 {
                let options: Vec<Stat> = ALL_STATS
                    .into_iter()
                    .filter(|s| Some(*s) != item.main && !subs.iter().any(|(t, _)| t == s))
                    .filter(|s| item.slot.is_none_or(|slot| slot.allows(*s)))
                    .collect();
                if options.is_empty() {
                    continue;
                }
                let stat = options[rng.below(options.len())];
                let (lo, hi) = sim_range(stat, item.level, item.rank);
                subs.push((stat, rng.between(lo, hi) as f64));
                rolls.push(1);
            } else {
                let i = rng.below(subs.len());
                let (lo, hi) = sim_range(subs[i].0, item.level, item.rank);
                subs[i].1 += rng.between(lo, hi) as f64;
                rolls[i] += 1;
            }
        }
        finals.push(score_of(&subs));
        if item.reforgeable() {
            let after: Vec<(Stat, f64)> =
                subs.iter().zip(&rolls).map(|((s, v), &n)| (*s, v + s.reforge_bonus(n))).collect();
            reforged.push(score_of(&after));
        }
    }
    let chance = finals.iter().filter(|s| **s >= target).count() as f64 / trials as f64;
    let chance_reforged =
        (!reforged.is_empty()).then(|| reforged.iter().filter(|s| **s >= target).count() as f64 / trials as f64);
    finals.sort_by(f64::total_cmp);
    reforged.sort_by(f64::total_cmp);
    Some(Outlook {
        trials,
        target,
        chance,
        chance_reforged,
        median: percentile(&finals, 0.5),
        p90: percentile(&finals, 0.9),
        median_reforged: (!reforged.is_empty()).then(|| percentile(&reforged, 0.5)),
    })
}

pub fn report(item: &Item, target: f64) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "{} {} level {} +{}{}",
        item.rank.name(),
        item.slot.map(Slot::name).unwrap_or("item"),
        item.level,
        item.enhance,
        item.main.map(|m| format!(", main {m}")).unwrap_or_default()
    ));
    if let Err(e) = item.validate() {
        lines.push(format!("Cannot rate it: {e:#}"));
        return lines;
    }
    let rolls = item.likely_rolls();
    for (i, (s, v)) in item.subs.iter().enumerate() {
        let roll = rolls.as_ref().map(|r| format!("  {} roll{}", r[i], if r[i] == 1 { "" } else { "s" }));
        lines.push(format!("  {:<18} {:>5}{}", s.name(), s.format(*v), roll.unwrap_or_default()));
    }
    lines.push(format!("Gear Score: {:.1}", item.score()));
    if let Some(g) = item.game_score {
        lines.push(format!("In-game Equipment Score: {g:.0}"));
    }
    if item.level != 90 && rolls.is_none() {
        lines.push("The values do not fit this rank and enhance level; check them.".into());
        return lines;
    }
    if item.enhance >= 15 {
        let mut best = item.score();
        if let Some((lo, hi)) = item.reforged_score_range() {
            let likely = rolls.as_ref().map(|r| score_of(&item.reforged_with(r))).unwrap_or(lo);
            best = likely;
            if (hi - lo).abs() < 0.05 {
                lines.push(format!("After reforge: {likely:.1}"));
            } else {
                lines.push(format!("After reforge: {likely:.1} (between {lo:.1} and {hi:.1})"));
            }
        }
        let verdict = if item.score() >= target {
            "reaches the target now"
        } else if best >= target {
            "reaches the target after reforge"
        } else {
            "stays below the target"
        };
        lines.push(format!("Target {target:.0}: {verdict}."));
    } else if let Some(o) = outlook(item, target, 20_000, 0x9e37_79b9_7f4a_7c15) {
        lines.push(format!(
            "At +15: {:.0}% chance of {target:.0} or more (median {:.1}, top 10% from {:.1})",
            o.chance * 100.0,
            o.median,
            o.p90
        ));
        if let (Some(c), Some(m)) = (o.chance_reforged, o.median_reforged) {
            lines.push(format!("After reforge: {:.0}% chance of {target:.0} or more (median {m:.1})", c * 100.0));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(enhance: u32, subs: &[(Stat, f64)]) -> Item {
        Item {
            rank: Rank::Epic,
            slot: Some(Slot::Ring),
            level: 85,
            enhance,
            main: Some(Stat::AttackPct),
            subs: subs.to_vec(),
            game_score: None,
        }
    }

    #[test]
    fn gear_score_uses_the_usual_weights() {
        let item =
            ring(15, &[(Stat::Speed, 10.0), (Stat::CritChance, 5.0), (Stat::CritDamage, 7.0), (Stat::Attack, 39.0)]);
        assert!((item.score() - (20.0 + 8.0 + 8.0 + 3.46)).abs() < 1e-9);
    }

    #[test]
    fn flat_roll_ranges_match_known_values() {
        assert_eq!(roll_range(Stat::Attack, 85, Rank::Epic), RollRange { low: 33.0, high: 46.0 });
        assert_eq!(roll_range(Stat::Health, 85, Rank::Epic), RollRange { low: 157.0, high: 202.0 });
        assert_eq!(roll_range(Stat::Defense, 85, Rank::Epic), RollRange { low: 28.0, high: 35.0 });
    }

    #[test]
    fn infers_rolls_and_reforge() {
        let item = ring(
            15,
            &[(Stat::Speed, 14.0), (Stat::CritChance, 4.0), (Stat::HealthPct, 13.0), (Stat::Effectiveness, 6.0)],
        );
        assert_eq!(item.roll_guesses().len(), 2);
        assert_eq!(item.likely_rolls(), Some(vec![5, 1, 2, 1]));
        let after = item.reforged_with(&[5, 1, 2, 1]);
        assert_eq!(
            after,
            vec![(Stat::Speed, 18.0), (Stat::CritChance, 5.0), (Stat::HealthPct, 16.0), (Stat::Effectiveness, 7.0)]
        );
    }

    #[test]
    fn rejects_values_that_cannot_happen() {
        let item =
            ring(0, &[(Stat::Speed, 9.0), (Stat::CritChance, 4.0), (Stat::HealthPct, 6.0), (Stat::Effectiveness, 6.0)]);
        assert!(item.likely_rolls().is_none());
    }

    #[test]
    fn validates_substat_count() {
        let mut item = ring(0, &[(Stat::Speed, 3.0), (Stat::CritChance, 4.0), (Stat::HealthPct, 6.0)]);
        assert!(item.validate().is_err());
        item.rank = Rank::Heroic;
        item.validate().unwrap();
    }

    #[test]
    fn outlook_of_a_fresh_item_is_a_probability() {
        let item =
            ring(0, &[(Stat::Speed, 4.0), (Stat::CritChance, 5.0), (Stat::CritDamage, 7.0), (Stat::AttackPct, 6.0)]);
        let item = Item { main: Some(Stat::Health), ..item };
        let o = outlook(&item, 60.0, 5000, 7).unwrap();
        assert!(o.chance > 0.0 && o.chance < 1.0);
        assert!(o.median <= o.p90);
        assert!(o.chance_reforged.unwrap() >= o.chance);
    }

    #[test]
    fn heroic_items_gain_a_fourth_substat() {
        let mut item = ring(0, &[(Stat::Speed, 4.0), (Stat::CritChance, 5.0), (Stat::CritDamage, 7.0)]);
        item.rank = Rank::Heroic;
        let o = outlook(&item, 0.0, 100, 3).unwrap();
        assert_eq!(o.chance, 1.0);
    }

    #[test]
    fn parses_stat_names() {
        assert_eq!(Stat::parse("SPD"), Some(Stat::Speed));
        assert_eq!(Stat::parse("Crit Damage"), Some(Stat::CritDamage));
        assert_eq!(Stat::parse("atk%"), Some(Stat::AttackPct));
    }
}
