use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use e7_common::say;
use e7_common::stop::StopFlag;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FILE: &str = "matches.tsv.gz";
const PLAYERS: &str = "players.json";
const API: &str = "https://e7api.onstove.com/gameApi/";
pub const WORLDS: [&str; 6] = ["world_steam", "world_global", "world_kor", "world_asia", "world_jpn", "world_eu"];
const PAUSE: Duration = Duration::from_millis(800);
const REFRESH_HOURS: u64 = 20;
const MAX_FAILS: u32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub seq: u64,
    pub day: String,
    pub fp_win: bool,
    pub picks: [Vec<String>; 2],
    pub prebans: [Vec<String>; 2],
    pub banned: [String; 2],
    pub grades: [String; 2],
}

impl Match {
    pub fn played(&self, side: usize) -> impl Iterator<Item = &str> {
        let ban = &self.banned[side];
        self.picks[side].iter().map(String::as_str).filter(move |h| *h != ban.as_str())
    }

    fn to_line(&self) -> String {
        let j = |v: &[String]| v.join(",");
        [
            self.seq.to_string(),
            self.day.clone(),
            u8::from(self.fp_win).to_string(),
            j(&self.picks[0]),
            j(&self.picks[1]),
            j(&self.prebans[0]),
            j(&self.prebans[1]),
            self.banned[0].clone(),
            self.banned[1].clone(),
            self.grades[0].clone(),
            self.grades[1].clone(),
        ]
        .join("\t")
    }

    fn from_line(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 11 {
            return None;
        }
        let list = |s: &str| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>();
        let m = Self {
            seq: f[0].parse().ok()?,
            day: f[1].to_string(),
            fp_win: f[2] == "1",
            picks: [list(f[3]), list(f[4])],
            prebans: [list(f[5]), list(f[6])],
            banned: [f[7].to_string(), f[8].to_string()],
            grades: [f[9].to_string(), f[10].to_string()],
        };
        (m.picks[0].len() == 5 && m.picks[1].len() == 5).then_some(m)
    }

    pub fn from_battle(b: &Value) -> Option<Self> {
        let side = |deck: &Value| -> Option<(Vec<String>, String, Vec<String>, bool)> {
            let heroes = deck.get("hero_list")?.as_array()?;
            if heroes.len() != 5 {
                return None;
            }
            let code =
                |h: &Value| h.get("hero_code").and_then(Value::as_str).map(|c| crate::heroes::base_code(c).to_string());
            let flag = |h: &Value, k: &str| h.get(k).and_then(Value::as_i64) == Some(1);
            let picks: Vec<String> = heroes.iter().map(code).collect::<Option<_>>()?;
            let banned: Vec<&Value> = heroes.iter().filter(|h| flag(h, "ban")).collect();
            if banned.len() != 1 {
                return None;
            }
            let prebans = deck
                .get("preban_list")
                .and_then(Value::as_array)
                .map(|l| l.iter().filter_map(Value::as_str).map(|c| crate::heroes::base_code(c).to_string()).collect())
                .unwrap_or_default();
            Some((picks, code(banned[0])?, prebans, heroes.iter().any(|h| flag(h, "first_pick"))))
        };
        let me = side(b.get("my_deck")?)?;
        let enemy = side(b.get("enemy_deck")?)?;
        let win = b.get("iswin").and_then(Value::as_i64)?;
        if me.3 == enemy.3 || !(win == 1 || win == 2) {
            return None;
        }
        let s = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let (me_first, me_won) = (me.3, win == 1);
        let (grade_me, grade_enemy) = (s("grade_code"), s("enemy_grade_code"));
        let (fp, sp, gfp, gsp) =
            if me_first { (me, enemy, grade_me, grade_enemy) } else { (enemy, me, grade_enemy, grade_me) };
        Some(Self {
            seq: s("battle_seq").parse().ok()?,
            day: s("battle_day").chars().take(19).collect(),
            fp_win: me_won == me_first,
            picks: [fp.0, sp.0],
            prebans: [fp.2, sp.2],
            banned: [fp.1, sp.1],
            grades: [gfp, gsp],
        })
    }
}

pub fn load(dir: &Path) -> Result<Vec<Match>> {
    let path = dir.join(FILE);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let file = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(file.as_slice()).read_to_string(&mut text).context("unpack matches")?;
    Ok(text.lines().filter_map(Match::from_line).collect())
}

pub fn save(dir: &Path, matches: &[Match]) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    for m in matches {
        writeln!(gz, "{}", m.to_line())?;
    }
    let path = dir.join(FILE);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, gz.finish()?)?;
    std::fs::rename(&tmp, &path).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn keep_recent(matches: &mut Vec<Match>, days: u32) {
    let Some(newest) = matches.iter().map(|m| m.day.clone()).max() else { return };
    let cutoff = shift_day(&newest, -(i64::from(days)));
    matches.retain(|m| m.day >= cutoff);
    matches.sort_by_key(|m| m.seq);
    matches.dedup_by_key(|m| m.seq);
}

fn shift_day(day: &str, days: i64) -> String {
    let (y, m, d) = (day.get(0..4), day.get(5..7), day.get(8..10));
    let (Some(y), Some(m), Some(d)) = (
        y.and_then(|v| v.parse::<i64>().ok()),
        m.and_then(|v| v.parse::<i64>().ok()),
        d.and_then(|v| v.parse::<i64>().ok()),
    ) else {
        return String::new();
    };
    let n = days_from_civil(y, m, d) + days;
    let (y, m, d) = civil_from_days(n);
    format!("{y:04}-{m:02}-{d:02}")
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Players {
    fetched: BTreeMap<String, u64>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn call(method: &str, query: &[(&str, &str)], stop: &StopFlag) -> Result<Value> {
    let mut q = vec![("lang", "en")];
    q.extend_from_slice(query);
    let url = format!("{API}{method}?{}", e7_common::net::query(&q));
    let mut last = None;
    for attempt in 0..3u64 {
        match crate::http()
            .post(&url, "application/json;charset=UTF-8", b"")
            .and_then(|b| Ok(serde_json::from_slice::<Value>(&b)?))
        {
            Ok(v) => {
                stop.sleep(PAUSE);
                return Ok(v.pointer("/value/result_body").cloned().unwrap_or(Value::Null));
            }
            Err(e) => {
                last = Some(e);
                if !stop.sleep(Duration::from_secs(5 * (attempt + 1))) {
                    break;
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("stopped"))).with_context(|| format!("call {method}"))
}

fn key(no: i64, world: &str) -> String {
    format!("{no}@{world}")
}

pub fn collect(dir: &Path, max_players: u32, days: u32, stop: &StopFlag) -> Result<usize> {
    std::fs::create_dir_all(dir)?;
    let mut matches = load(dir)?;
    let mut seen: BTreeSet<u64> = matches.iter().map(|m| m.seq).collect();
    let players_path = dir.join(PLAYERS);
    let mut players: Players =
        std::fs::read(&players_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let fresh_after = now_secs().saturating_sub(REFRESH_HOURS * 3600);

    let seasons: Vec<String> = call("getSeasonList", &[], stop)?
        .as_array()
        .map(|l| l.iter().filter_map(|s| s.get("season_code")?.as_str().map(String::from)).take(2).collect())
        .unwrap_or_default();
    let mut ranked: Vec<(i64, String)> = Vec::new();
    for world in WORLDS {
        for season in &seasons {
            let mut got = Vec::new();
            for page in 1..=10u32 {
                if stop.is_stopped() {
                    bail!("stopped");
                }
                let p = page.to_string();
                let body = call(
                    "getWorldUserRankingDetail",
                    &[("season_code", season), ("world_code", world), ("current_page", &p)],
                    stop,
                )?;
                let Some(list) = body.as_array().filter(|l| !l.is_empty()) else { break };
                got.extend(list.iter().filter_map(|u| Some((u.get("nick_no")?.as_i64()?, world.to_string()))));
            }
            if !got.is_empty() {
                say!("{world}: {} ranked players ({season})", got.len());
                ranked.extend(got);
                break;
            }
        }
    }

    let mut opponents: HashMap<(i64, String), u32> = HashMap::new();
    let (mut done, mut fails, mut added) = (0u32, 0u32, 0usize);
    let mut queue: Vec<(i64, String)> = ranked;
    queue.reverse();
    while done < max_players && !stop.is_stopped() {
        let next = queue.pop().or_else(|| {
            let best = opponents.iter().max_by_key(|(_, n)| **n).map(|(k, _)| k.clone())?;
            opponents.remove(&best);
            Some(best)
        });
        let Some((no, world)) = next else { break };
        let k = key(no, &world);
        if players.fetched.get(&k).is_some_and(|t| *t >= fresh_after) {
            continue;
        }
        let nick = no.to_string();
        let body = match call("getBattleList", &[("nick_no", &nick), ("world_code", &world), ("season_code", "")], stop)
        {
            Ok(b) => {
                fails = 0;
                b
            }
            Err(e) => {
                fails += 1;
                say!("failed {fails}/{MAX_FAILS}: {e:#}");
                if fails >= MAX_FAILS {
                    break;
                }
                continue;
            }
        };
        for b in body.get("battle_list").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(o), Some(w)) = (
                b.get("matchPlayerNicknameno").and_then(Value::as_i64),
                b.get("enemy_world_code").and_then(Value::as_str),
            ) {
                if !players.fetched.get(&key(o, w)).is_some_and(|t| *t >= fresh_after) {
                    *opponents.entry((o, w.to_string())).or_default() += 1;
                }
            }
            if let Some(m) = Match::from_battle(b) {
                if seen.insert(m.seq) {
                    matches.push(m);
                    added += 1;
                }
            }
        }
        players.fetched.insert(k, now_secs());
        done += 1;
        if done % 50 == 0 {
            say!("{done} players, {} matches ({added} new)", matches.len());
            keep_recent(&mut matches, days);
            save(dir, &matches)?;
            std::fs::write(&players_path, serde_json::to_vec(&players)?)?;
        }
    }
    keep_recent(&mut matches, days);
    save(dir, &matches)?;
    std::fs::write(&players_path, serde_json::to_vec(&players)?)?;
    say!("Matches: {} in the last {days} days ({added} new from {done} players)", matches.len());
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battle() -> Value {
        serde_json::json!({
            "battle_seq": "93123156", "battle_day": "2026-12-14 14:37:26.0", "iswin": 1,
            "grade_code": "warlord", "enemy_grade_code": "champion",
            "my_deck": {"hero_list": [
                {"hero_code": "c7016", "first_pick": 0, "ban": 0}, {"hero_code": "c2131", "first_pick": 0, "ban": 1},
                {"hero_code": "c1104", "first_pick": 0, "ban": 0}, {"hero_code": "c5111", "first_pick": 0, "ban": 0},
                {"hero_code": "c5154_s01", "first_pick": 0, "ban": 0}], "preban_list": ["c2148", "c2185"]},
            "enemy_deck": {"hero_list": [
                {"hero_code": "c2188", "first_pick": 1, "ban": 0}, {"hero_code": "c1183", "first_pick": 0, "ban": 0},
                {"hero_code": "c5147", "first_pick": 0, "ban": 0}, {"hero_code": "c5002", "first_pick": 0, "ban": 0},
                {"hero_code": "c5112", "first_pick": 0, "ban": 1}], "preban_list": ["c2186", "c2181"]}
        })
    }

    #[test]
    fn parses_a_battle_with_the_first_picker_first() {
        let m = Match::from_battle(&battle()).unwrap();
        assert_eq!(m.picks[0][0], "c2188");
        assert_eq!(m.picks[1][4], "c5154");
        assert!(!m.fp_win);
        assert_eq!(m.banned, ["c5112".to_string(), "c2131".to_string()]);
        assert_eq!(m.grades, ["champion".to_string(), "warlord".to_string()]);
        assert_eq!(m.played(1).count(), 4);
        assert_eq!(Match::from_line(&m.to_line()), Some(m));
    }

    #[test]
    fn rejects_incomplete_battles() {
        let mut b = battle();
        b["my_deck"]["hero_list"][0]["ban"] = 1.into();
        assert!(Match::from_battle(&b).is_none());
    }

    #[test]
    fn shifts_days_across_months() {
        assert_eq!(shift_day("2026-03-01 10:00:00", -1), "2026-02-28");
        assert_eq!(shift_day("2026-01-10", -60), "2025-11-11");
    }
}
