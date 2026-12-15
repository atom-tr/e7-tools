use std::collections::HashMap;

use crate::matches::Match;

const MIN_GAMES: u32 = 20;
const EPOCHS: usize = 4;
const LR: f32 = 0.03;
const L2_HERO: f32 = 2e-4;
const L2_PAIR: f32 = 3e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picks,
    Played,
}

#[derive(Debug, Clone, Default)]
pub struct HeroStats {
    pub picked: u32,
    pub played: u32,
    pub wins: u32,
    pub banned: u32,
    pub prebanned: u32,
}

#[derive(Debug, Clone, Default)]
struct Weights {
    bias: f32,
    hero: Vec<f32>,
    ally: HashMap<(u16, u16), f32>,
    cross: HashMap<(u16, u16), f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub codes: Vec<String>,
    index: HashMap<String, u16>,
    pub stats: Vec<HeroStats>,
    pub matches: usize,
    pub accuracy: [f32; 2],
    pub scale: [f32; 2],
    picks: Weights,
    played: Weights,
}

fn pair(a: u16, b: u16) -> (u16, u16) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

fn sigmoid(z: f32) -> f32 {
    1.0 / (1.0 + (-z).exp())
}

fn calibrate(zs: &[(f32, bool)]) -> f32 {
    if zs.len() < 200 {
        return 1.0;
    }
    let loss = |s: f32| -> f32 {
        zs.iter()
            .map(|(z, y)| {
                let p = sigmoid(z * s).clamp(1e-6, 1.0 - 1e-6);
                if *y {
                    -p.ln()
                } else {
                    -(1.0 - p).ln()
                }
            })
            .sum()
    };
    (1..=30).map(|i| i as f32 * 0.05).min_by(|a, b| loss(*a).total_cmp(&loss(*b))).unwrap_or(1.0)
}

impl Weights {
    fn z(&self, mine: &[u16], theirs: &[u16], first: Option<bool>) -> f32 {
        let mut z = match first {
            Some(true) => self.bias,
            Some(false) => -self.bias,
            None => 0.0,
        };
        let hero = |h: u16| self.hero.get(h as usize).copied().unwrap_or(0.0);
        let ally = |team: &[u16]| {
            let mut s = 0.0;
            for (i, a) in team.iter().enumerate() {
                for b in &team[i + 1..] {
                    s += self.ally.get(&pair(*a, *b)).copied().unwrap_or(0.0);
                }
            }
            s
        };
        z += mine.iter().map(|h| hero(*h)).sum::<f32>() - theirs.iter().map(|h| hero(*h)).sum::<f32>();
        z += ally(mine) - ally(theirs);
        for t in mine {
            for e in theirs {
                if t != e {
                    let v = self.cross.get(&pair(*t, *e)).copied().unwrap_or(0.0);
                    z += if t < e { v } else { -v };
                }
            }
        }
        z
    }

    fn center(&mut self, weight: &[f32]) {
        let total: f32 = weight.iter().sum::<f32>().max(1.0);
        let mean = self.hero.iter().zip(weight).map(|(h, w)| h * w).sum::<f32>() / total;
        self.hero.iter_mut().for_each(|h| *h -= mean);
        let pairs = self.ally.len().max(1) as f32;
        let mean = self.ally.values().sum::<f32>() / pairs;
        self.ally.values_mut().for_each(|v| *v -= mean);
    }

    fn train(n: usize, rows: &[(Vec<u16>, Vec<u16>, bool)]) -> Self {
        let mut w = Self { hero: vec![0.0; n], ..Self::default() };
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut order: Vec<usize> = (0..rows.len()).collect();
        for epoch in 0..EPOCHS {
            for i in (1..order.len()).rev() {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                order.swap(i, (rng % (i as u64 + 1)) as usize);
            }
            let lr = LR / (1.0 + epoch as f32);
            for &r in &order {
                let (fp, sp, fp_win) = &rows[r];
                let g = f32::from(u8::from(*fp_win)) - sigmoid(w.z(fp, sp, Some(true)));
                w.bias += lr * g;
                for (team, sign) in [(fp, 1.0f32), (sp, -1.0)] {
                    for h in team {
                        let v = &mut w.hero[*h as usize];
                        *v += lr * (sign * g - L2_HERO * *v);
                    }
                    for (i, a) in team.iter().enumerate() {
                        for b in &team[i + 1..] {
                            let v = w.ally.entry(pair(*a, *b)).or_default();
                            *v += lr * (sign * g - L2_PAIR * *v);
                        }
                    }
                }
                for t in fp {
                    for e in sp {
                        if t != e {
                            let s = if t < e { 1.0 } else { -1.0 };
                            let v = w.cross.entry(pair(*t, *e)).or_default();
                            *v += lr * (s * g - L2_PAIR * *v);
                        }
                    }
                }
            }
        }
        w
    }
}

impl Model {
    pub fn train(matches: &[Match]) -> Self {
        let mut count: HashMap<&str, u32> = HashMap::new();
        for m in matches {
            for side in &m.picks {
                for h in side {
                    *count.entry(h.as_str()).or_default() += 1;
                }
            }
        }
        let mut codes: Vec<String> =
            count.iter().filter(|(_, n)| **n >= MIN_GAMES).map(|(c, _)| c.to_string()).collect();
        codes.sort();
        let index: HashMap<String, u16> = codes.iter().enumerate().map(|(i, c)| (c.clone(), i as u16)).collect();
        let mut model = Self {
            stats: vec![HeroStats::default(); codes.len()],
            codes,
            index,
            matches: matches.len(),
            ..Self::default()
        };
        let ids =
            |v: &mut dyn Iterator<Item = &str>| v.filter_map(|h| model.index.get(h).copied()).collect::<Vec<u16>>();
        let mut rows_picks = Vec::with_capacity(matches.len());
        let mut rows_played = Vec::with_capacity(matches.len());
        for m in matches {
            for side in 0..2 {
                let won = m.fp_win == (side == 0);
                for h in &m.picks[side] {
                    if let Some(&i) = model.index.get(h) {
                        let s = &mut model.stats[i as usize];
                        s.picked += 1;
                        if *h == m.banned[side] {
                            s.banned += 1;
                        } else {
                            s.played += 1;
                            s.wins += u32::from(won);
                        }
                    }
                }
                for h in &m.prebans[side] {
                    if let Some(&i) = model.index.get(h) {
                        model.stats[i as usize].prebanned += 1;
                    }
                }
            }
            rows_picks.push((
                ids(&mut m.picks[0].iter().map(String::as_str)),
                ids(&mut m.picks[1].iter().map(String::as_str)),
                m.fp_win,
            ));
            rows_played.push((ids(&mut m.played(0)), ids(&mut m.played(1)), m.fp_win));
        }
        let split = rows_picks.len() * 9 / 10;
        let n = model.codes.len();
        for (k, rows) in [(0, &rows_picks), (1, &rows_played)] {
            let held = Weights::train(n, &rows[..split]);
            let test = &rows[split..];
            let right = test.iter().filter(|(a, b, y)| (held.z(a, b, Some(true)) > 0.0) == *y).count();
            model.accuracy[k] = if test.is_empty() { 0.0 } else { right as f32 / test.len() as f32 };
            let zs: Vec<(f32, bool)> = test.iter().map(|(a, b, y)| (held.z(a, b, Some(true)), *y)).collect();
            model.scale[k] = calibrate(&zs);
        }
        model.picks = Weights::train(n, &rows_picks);
        model.played = Weights::train(n, &rows_played);
        let picked: Vec<f32> = model.stats.iter().map(|s| s.picked as f32).collect();
        model.picks.center(&picked);
        model.played.center(&picked);
        model
    }

    pub fn id(&self, code: &str) -> Option<u16> {
        self.index.get(crate::heroes::base_code(code)).copied()
    }

    pub fn ids<'a>(&self, codes: impl IntoIterator<Item = &'a String>) -> Vec<u16> {
        codes.into_iter().filter_map(|c| self.id(c)).collect()
    }

    pub fn win(&self, kind: Kind, mine: &[u16], theirs: &[u16], first: Option<bool>) -> f32 {
        let k = match kind {
            Kind::Picks => 0,
            Kind::Played => 1,
        };
        sigmoid(self.weights(kind).z(mine, theirs, first) * self.scale[k])
    }

    fn weights(&self, kind: Kind) -> &Weights {
        match kind {
            Kind::Picks => &self.picks,
            Kind::Played => &self.played,
        }
    }

    pub fn ally(&self, kind: Kind, a: u16, b: u16) -> f32 {
        self.weights(kind).ally.get(&pair(a, b)).copied().unwrap_or(0.0)
    }

    pub fn against(&self, kind: Kind, t: u16, e: u16) -> f32 {
        if t == e {
            return 0.0;
        }
        let v = self.weights(kind).cross.get(&pair(t, e)).copied().unwrap_or(0.0);
        if t < e {
            v
        } else {
            -v
        }
    }

    pub fn stats_of(&self, code: &str) -> Option<&HeroStats> {
        self.id(code).map(|i| &self.stats[i as usize])
    }

    pub fn pick_rate(&self, id: u16) -> f32 {
        self.stats[id as usize].picked as f32 / self.matches.max(1) as f32 / 2.0
    }

    pub fn win_rate(&self, id: u16) -> f32 {
        let s = &self.stats[id as usize];
        (s.wins as f32 + 10.0) / (s.played as f32 + 20.0)
    }
}

#[cfg(test)]
pub fn synthetic(n: usize) -> Vec<Match> {
    let mut rng = 12345u64;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut out = Vec::new();
    for seq in 0..n {
        let mut pool: Vec<u32> = (0..30).collect();
        let mut team = |r: &mut dyn FnMut() -> u64| {
            (0..5).map(|_| pool.remove((r() % pool.len() as u64) as usize)).collect::<Vec<u32>>()
        };
        let fp = team(&mut next);
        let sp = team(&mut next);
        let strong = |t: &[u32]| t.iter().filter(|h| **h < 3).count() as i64;
        let edge = strong(&fp) - strong(&sp);
        let fp_win = if edge != 0 { edge > 0 } else { next() % 2 == 0 };
        let code = |h: &u32| format!("c{:04}", 1000 + h);
        let fpc: Vec<String> = fp.iter().map(code).collect();
        let spc: Vec<String> = sp.iter().map(code).collect();
        out.push(Match {
            seq: seq as u64,
            day: "2026-12-01 00:00:00".into(),
            fp_win,
            banned: [fpc[4].clone(), spc[4].clone()],
            picks: [fpc, spc],
            prebans: [vec![], vec![]],
            grades: [String::new(), String::new()],
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_that_strong_heroes_win() {
        let m = Model::train(&synthetic(6000));
        let id = |c: &str| m.id(c).unwrap();
        assert!(m.accuracy[0] > 0.7, "{:?}", m.accuracy);
        let strong = m.win(Kind::Picks, &[id("c1000"), id("c1001")], &[id("c1010"), id("c1011")], None);
        assert!(strong > 0.7, "{strong}");
        let even = m.win(Kind::Picks, &[id("c1010")], &[id("c1011")], None);
        assert!((0.35..0.65).contains(&even), "{even}");
    }
}
