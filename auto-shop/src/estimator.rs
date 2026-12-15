use crate::history::Totals;
use crate::shop::{COVENANT, MYSTIC};

pub const SKYSTONES_PER_REFRESH: u64 = 3;
pub const BOOKMARKS_PER_PURCHASE: u32 = 5;
pub const MEDALS_PER_PURCHASE: u32 = 50;
pub const BOOKMARKS_PER_SUMMON: u32 = 5;
pub const MEDALS_PER_SUMMON: u32 = 50;
pub const MAX_PURCHASES: u32 = 500;
pub const MIN_OWN_LISTS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub covenant: f64,
    pub mystic: f64,
}

impl Rates {
    pub fn builtin() -> Self {
        Self { covenant: 0.006602509 * 6.0, mystic: 0.001700646 * 6.0 }
    }

    pub fn from_history(t: &Totals) -> Option<Self> {
        let enough = |lists: u64, bought: u64| lists >= MIN_OWN_LISTS && bought > 0;
        if !enough(t.covenant.lists, t.covenant.bought) || !enough(t.mystic.lists, t.mystic.bought) {
            return None;
        }
        Some(Self { covenant: t.covenant.rate()?, mystic: t.mystic.rate()? })
    }

    pub fn gold_per_refresh(&self) -> f64 {
        self.covenant * COVENANT.price as f64 + self.mystic * MYSTIC.price as f64
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Goal {
    pub covenant_summons: u32,
    pub mystic_summons: u32,
    pub bookmarks_owned: u32,
    pub medals_owned: u32,
}

impl Goal {
    pub fn purchases(&self) -> (u32, u32) {
        let need = |summons: u32, per_summon: u32, owned: u32, per_purchase: u32| {
            (summons.saturating_mul(per_summon).saturating_sub(owned)).div_ceil(per_purchase).min(MAX_PURCHASES)
        };
        (
            need(self.covenant_summons, BOOKMARKS_PER_SUMMON, self.bookmarks_owned, BOOKMARKS_PER_PURCHASE),
            need(self.mystic_summons, MEDALS_PER_SUMMON, self.medals_owned, MEDALS_PER_PURCHASE),
        )
    }
}

fn at_least(n: u32, lists: u64, p: f64) -> f64 {
    if n == 0 {
        return 1.0;
    }
    if p <= 0.0 || lists < n as u64 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    let r = lists as f64;
    let odds = (p / (1.0 - p)).ln();
    let mut log_pmf = r * (1.0 - p).ln();
    let mut below = 0.0;
    for k in 0..n {
        below += log_pmf.exp();
        let k = k as f64;
        log_pmf += (r - k).ln() - (k + 1.0).ln() + odds;
    }
    (1.0 - below).clamp(0.0, 1.0)
}

pub fn chance_within(goal: &Goal, rates: &Rates, refreshes: u64) -> f64 {
    let (c, m) = goal.purchases();
    let lists = refreshes + 1;
    at_least(c, lists, rates.covenant) * at_least(m, lists, rates.mystic)
}

pub fn refreshes_for(goal: &Goal, rates: &Rates, chance: f64) -> Option<u64> {
    let (c, m) = goal.purchases();
    if c == 0 && m == 0 {
        return Some(0);
    }
    if (c > 0 && rates.covenant <= 0.0) || (m > 0 && rates.mystic <= 0.0) {
        return None;
    }
    let mut hi = 1u64;
    while chance_within(goal, rates, hi) < chance {
        hi = hi.checked_mul(2)?;
        if hi > 100_000_000 {
            return None;
        }
    }
    let mut lo = 0u64;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if chance_within(goal, rates, mid) >= chance {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Some(lo)
}

pub fn expected_refreshes(goal: &Goal, rates: &Rates) -> Option<f64> {
    let end = refreshes_for(goal, rates, 0.999_999)?;
    let mut sum = 0.0;
    for r in 0..end {
        sum += 1.0 - chance_within(goal, rates, r);
    }
    Some(sum)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub purchases: (u32, u32),
    pub mean: f64,
    pub median: u64,
    pub p90: u64,
    pub gold_per_refresh: f64,
}

impl Estimate {
    pub fn skystones(refreshes: f64) -> f64 {
        refreshes * SKYSTONES_PER_REFRESH as f64
    }

    pub fn gold(&self, refreshes: f64) -> f64 {
        refreshes * self.gold_per_refresh
    }

    pub fn lines(&self) -> Vec<String> {
        let row = |label: &str, r: f64| {
            format!(
                "{label:<14} {} refreshes, {} skystones, about {} gold",
                crate::shop::group_thousands(r.round() as u64),
                crate::shop::group_thousands(Self::skystones(r).round() as u64),
                crate::shop::group_thousands(self.gold(r).round() as u64)
            )
        };
        vec![
            format!("Purchases needed: {} Covenant, {} Mystic", self.purchases.0, self.purchases.1),
            row("On average:", self.mean),
            row("50% chance:", self.median as f64),
            row("90% chance:", self.p90 as f64),
        ]
    }
}

pub fn estimate(goal: &Goal, rates: &Rates) -> Option<Estimate> {
    Some(Estimate {
        purchases: goal.purchases(),
        mean: expected_refreshes(goal, rates)?,
        median: refreshes_for(goal, rates, 0.5)?,
        p90: refreshes_for(goal, rates, 0.9)?,
        gold_per_refresh: rates.gold_per_refresh(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(c: u32, m: u32) -> Goal {
        Goal { covenant_summons: c, mystic_summons: m, ..Goal::default() }
    }

    #[test]
    fn builtin_rates_match_the_budget_estimate() {
        let r = Rates::builtin();
        let (gold, cov, mys) = crate::shop::estimate(3000);
        assert!((r.covenant * 1000.0 - cov).abs() < 1e-6);
        assert!((r.mystic * 1000.0 - mys).abs() < 1e-6);
        assert!((r.gold_per_refresh() * 1000.0 / gold as f64 - 1.0).abs() < 0.01);
    }

    #[test]
    fn owned_items_reduce_purchases() {
        let g = Goal { covenant_summons: 10, mystic_summons: 2, bookmarks_owned: 12, medals_owned: 49 };
        assert_eq!(g.purchases(), (8, 2));
        assert_eq!(Goal { mystic_summons: 1, medals_owned: 60, ..Goal::default() }.purchases(), (0, 0));
    }

    #[test]
    fn binomial_tail_is_sane() {
        assert_eq!(at_least(0, 10, 0.1), 1.0);
        assert_eq!(at_least(3, 2, 0.5), 0.0);
        assert!((at_least(1, 10, 0.1) - (1.0 - 0.9f64.powi(10))).abs() < 1e-12);
        assert!((at_least(2, 2, 0.5) - 0.25).abs() < 1e-12);
    }

    #[test]
    fn single_goal_mean_is_close_to_n_over_p() {
        let rates = Rates::builtin();
        let e = estimate(&goal(0, 3), &rates).unwrap();
        let expected = 3.0 / rates.mystic - 1.0;
        assert!((e.mean - expected).abs() / expected < 0.01, "{} vs {expected}", e.mean);
        assert!(e.median as f64 <= e.mean && e.mean < e.p90 as f64);
    }

    #[test]
    fn needing_both_takes_longer_than_either() {
        let rates = Rates::builtin();
        let both = refreshes_for(&goal(20, 1), &rates, 0.9).unwrap();
        assert!(both >= refreshes_for(&goal(20, 0), &rates, 0.9).unwrap());
        assert!(both >= refreshes_for(&goal(0, 1), &rates, 0.9).unwrap());
        assert_eq!(refreshes_for(&goal(0, 0), &rates, 0.9), Some(0));
    }

    #[test]
    fn chance_grows_with_budget() {
        let rates = Rates::builtin();
        let g = goal(5, 1);
        assert!(chance_within(&g, &rates, 100) < chance_within(&g, &rates, 1000));
    }
}
