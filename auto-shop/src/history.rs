use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::shop::{group_thousands, COVENANT, FRIENDSHIP, FRIENDSHIP_POINTS, MYSTIC};

pub const DIR_NAME: &str = "ShopRefreshHistory";
pub const EXPORT_NAME: &str = "ShopStats.csv";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub time: String,
    pub seconds: f64,
    pub refreshes: u64,
    pub skystones: u64,
    pub gold: u64,
    pub covenant: Option<u64>,
    pub mystic: Option<u64>,
    pub friendship: Option<u64>,
    pub friendship_points: Option<u64>,
}

impl Session {
    pub fn lists_seen(&self) -> u64 {
        self.refreshes + 1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ItemTotal {
    pub bought: u64,
    pub lists: u64,
}

impl ItemTotal {
    fn add(&mut self, count: Option<u64>, lists: u64) {
        if let Some(c) = count {
            self.bought += c;
            self.lists += lists;
        }
    }

    pub fn rate(&self) -> Option<f64> {
        (self.lists > 0).then(|| self.bought as f64 / self.lists as f64)
    }

    pub fn one_in(&self) -> Option<f64> {
        (self.bought > 0).then(|| self.lists as f64 / self.bought as f64)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub sessions: u64,
    pub seconds: f64,
    pub refreshes: u64,
    pub skystones: u64,
    pub gold: u64,
    pub covenant: ItemTotal,
    pub mystic: ItemTotal,
    pub first: String,
    pub last: String,
}

pub fn dir(base: &Path) -> PathBuf {
    base.join(DIR_NAME)
}

fn parse_duration(text: &str) -> f64 {
    let mut secs = 0.0;
    for part in text.trim().split(':') {
        secs = secs * 60.0 + part.parse::<f64>().unwrap_or(0.0);
    }
    secs
}

pub fn parse_csv(text: &str) -> Vec<Session> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else { return Vec::new() };
    let header: Vec<&str> = header.split(',').map(str::trim).collect();
    let col = |name: &str| header.iter().position(|h| *h == name);
    let (time, duration, refresh, sky, gold) =
        (col("Time"), col("Duration"), col("Refresh count"), col("Skystone spent"), col("Gold spent"));
    let (cov, mys, fb, fp) = (col(COVENANT.name), col(MYSTIC.name), col(FRIENDSHIP.name), col(FRIENDSHIP_POINTS.name));
    lines
        .filter_map(|line| {
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let get = |i: Option<usize>| i.and_then(|i| cells.get(i)).copied();
            let num = |i: Option<usize>| get(i).and_then(|v| v.parse::<u64>().ok());
            let refreshes = num(refresh)?;
            Some(Session {
                time: get(time).unwrap_or_default().to_string(),
                seconds: get(duration).map(parse_duration).unwrap_or(0.0),
                refreshes,
                skystones: num(sky).unwrap_or(refreshes * 3),
                gold: num(gold).unwrap_or(0),
                covenant: num(cov),
                mystic: num(mys),
                friendship: num(fb),
                friendship_points: num(fp),
            })
        })
        .collect()
}

pub fn load(base: &Path) -> Result<Vec<Session>> {
    let dir = dir(base);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut sessions = Vec::new();
    for entry in std::fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if !(name.starts_with("refreshAttempt") && name.ends_with(".csv")) {
            continue;
        }
        let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        sessions.extend(parse_csv(&text));
    }
    sessions.sort_by(|a, b| a.time.cmp(&b.time));
    Ok(sessions)
}

pub fn totals(sessions: &[Session]) -> Totals {
    let mut t = Totals::default();
    for s in sessions {
        t.sessions += 1;
        t.seconds += s.seconds;
        t.refreshes += s.refreshes;
        t.skystones += s.skystones;
        t.gold += s.gold;
        t.covenant.add(s.covenant, s.lists_seen());
        t.mystic.add(s.mystic, s.lists_seen());
    }
    t.first = sessions.first().map(|s| s.time.clone()).unwrap_or_default();
    t.last = sessions.last().map(|s| s.time.clone()).unwrap_or_default();
    t
}

fn opt(v: Option<u64>) -> String {
    v.map(|v| v.to_string()).unwrap_or_default()
}

pub fn to_csv(sessions: &[Session]) -> String {
    let mut out = String::from(
        "Time,Duration (s),Refreshes,Skystone spent,Gold spent,Covenant bookmark,Mystic medal,Friendship bookmark,Friendship points\n",
    );
    for s in sessions {
        let _ = writeln!(
            out,
            "{},{:.0},{},{},{},{},{},{},{}",
            s.time,
            s.seconds,
            s.refreshes,
            s.skystones,
            s.gold,
            opt(s.covenant),
            opt(s.mystic),
            opt(s.friendship),
            opt(s.friendship_points)
        );
    }
    out
}

pub fn export(sessions: &[Session], path: &Path) -> Result<()> {
    std::fs::write(path, to_csv(sessions)).with_context(|| format!("write {}", path.display()))
}

fn rate_text(item: &ItemTotal, expected: f64) -> String {
    match (item.rate(), item.one_in()) {
        (None, _) => "not tracked".into(),
        (Some(_), None) => format!("0 in {} lists (expected 1 in {:.0})", item.lists, 1.0 / expected),
        (Some(r), Some(n)) => {
            format!("{} ({:.2}% of lists, 1 in {n:.0}; expected 1 in {:.0})", item.bought, r * 100.0, 1.0 / expected)
        }
    }
}

pub fn rows(t: &Totals) -> Vec<(String, String)> {
    let rates = crate::estimator::Rates::builtin();
    vec![
        ("Runs".into(), format!("{} ({} to {})", t.sessions, short_date(&t.first), short_date(&t.last))),
        ("Run time".into(), e7_common::gui::fmt_secs(t.seconds)),
        ("Refreshes".into(), group_thousands(t.refreshes)),
        ("Skystone spent".into(), group_thousands(t.skystones)),
        ("Gold spent".into(), group_thousands(t.gold)),
        (COVENANT.name.into(), rate_text(&t.covenant, rates.covenant)),
        (MYSTIC.name.into(), rate_text(&t.mystic, rates.mystic)),
    ]
}

fn short_date(time: &str) -> &str {
    time.get(..10).unwrap_or(time)
}

pub fn report(t: &Totals) -> String {
    if t.sessions == 0 {
        return "No runs recorded yet.".into();
    }
    rows(t).into_iter().map(|(k, v)| format!("{k:<18} {v}")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Time,Duration,Refresh count,Skystone spent,Gold spent,Covenant bookmark,Mystic medal\n\
        2026-12-12 20:57:01.075000,0:00:47.439134,12,36,184000,1,0\n\
        2026-12-12 21:39:54.576000,1:00:00.000000,99,297,280000,0,1\n";

    #[test]
    fn parses_history_rows() {
        let s = parse_csv(SAMPLE);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].refreshes, 12);
        assert_eq!(s[0].covenant, Some(1));
        assert_eq!(s[0].friendship, None);
        assert!((s[1].seconds - 3600.0).abs() < 1e-6);
    }

    #[test]
    fn totals_count_lists_per_item() {
        let t = totals(&parse_csv(SAMPLE));
        assert_eq!(t.refreshes, 111);
        assert_eq!(t.skystones, 333);
        assert_eq!(t.covenant, ItemTotal { bought: 1, lists: 113 });
        assert_eq!(t.mystic.bought, 1);
        assert_eq!(t.first, "2026-12-12 20:57:01.075000");
    }

    #[test]
    fn untracked_items_do_not_count_lists() {
        let text = "Time,Duration,Refresh count,Skystone spent,Gold spent,Mystic medal\nt,0:00:01,9,27,0,0\n";
        let t = totals(&parse_csv(text));
        assert_eq!(t.covenant.lists, 0);
        assert_eq!(t.mystic.lists, 10);
    }

    #[test]
    fn export_has_one_row_per_run() {
        let csv = to_csv(&parse_csv(SAMPLE));
        assert_eq!(csv.lines().count(), 3);
        assert!(csv.lines().nth(1).unwrap().ends_with(",1,0,,"));
    }
}
