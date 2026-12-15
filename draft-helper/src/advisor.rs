use std::collections::HashSet;

use crate::heroes::Heroes;
use crate::model::{Kind, Model};
use crate::vision::{Stage, GUARD};

const MIN_PICK_RATE: f32 = 0.004;
const ROWS: usize = 6;
const REASON_MIN: f32 = 0.08;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub stage: Option<Stage>,
    pub me: Vec<String>,
    pub opp: Vec<String>,
    pub prebans: Vec<String>,
    pub banned: [Option<String>; 2],
    pub first: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub code: String,
    pub name: String,
    pub win: f32,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Advice {
    pub title: String,
    pub win: Option<f32>,
    pub rows: Vec<Row>,
    pub lines: Vec<String>,
}

pub fn first_pick(me: usize, opp: usize, turn: Option<Stage>) -> Option<bool> {
    if me != opp {
        let (big, big_is_me) = if me > opp { (me, true) } else { (opp, false) };
        return Some(if big % 2 == 1 { big_is_me } else { !big_is_me });
    }
    match (me, turn) {
        (0, Some(Stage::MyTurn)) => Some(true),
        (0, Some(Stage::OppTurn)) => Some(false),
        (1 | 3, Some(Stage::MyTurn)) => Some(false),
        (1 | 3, Some(Stage::OppTurn)) => Some(true),
        _ => None,
    }
}

pub struct Advisor<'a> {
    pub model: &'a Model,
    pub heroes: &'a Heroes,
    pub owned: HashSet<String>,
}

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

impl<'a> Advisor<'a> {
    pub fn new(model: &'a Model, heroes: &'a Heroes, owned: &[String]) -> Self {
        let owned = owned.iter().filter_map(|n| heroes.find(n).map(String::from)).collect();
        Self { model, heroes, owned }
    }

    fn row(&self, id: u16, win: f32, note: String) -> Row {
        let code = self.model.codes[id as usize].clone();
        Row { name: self.heroes.name(&code).to_string(), code, win, note }
    }

    fn popular(&self, taken: &HashSet<u16>, owned_only: bool) -> Vec<u16> {
        (0..self.model.codes.len() as u16)
            .filter(|h| !taken.contains(h) && self.model.pick_rate(*h) >= MIN_PICK_RATE)
            .filter(|h| !owned_only || self.owned.is_empty() || self.owned.contains(&self.model.codes[*h as usize]))
            .collect()
    }

    pub fn prebans(&self, taken: &HashSet<u16>) -> Vec<Row> {
        let m = self.model;
        let mut rows: Vec<(f32, u16)> = self
            .popular(taken, false)
            .into_iter()
            .map(|h| {
                let s = &m.stats[h as usize];
                let presence = (s.picked + s.prebanned) as f32 / m.matches.max(1) as f32;
                (presence * m.win_rate(h), h)
            })
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        rows.into_iter()
            .take(ROWS + 2)
            .map(|(_, h)| {
                let s = &m.stats[h as usize];
                let n = m.matches.max(1) as f32;
                self.row(
                    h,
                    m.win_rate(h),
                    format!(
                        "picked {}, pre-banned {}",
                        pct(s.picked as f32 / n / 2.0),
                        pct(s.prebanned as f32 / n / 2.0)
                    ),
                )
            })
            .collect()
    }

    fn name_of(&self, id: u16) -> &str {
        self.heroes.name(&self.model.codes[id as usize])
    }

    fn reasons(&self, kind: Kind, h: u16, mine: &[u16], theirs: &[u16]) -> Vec<String> {
        let m = self.model;
        let mut out = Vec::new();
        let best = |v: Vec<(f32, u16)>| v.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((w, e)) = best(theirs.iter().map(|e| (m.against(kind, h, *e), *e)).collect()) {
            if w >= REASON_MIN {
                out.push(format!("counters {}", self.name_of(e)));
            }
        }
        if let Some((w, e)) = best(theirs.iter().map(|e| (-m.against(kind, h, *e), *e)).collect()) {
            if w >= REASON_MIN {
                out.push(format!("weak to {}", self.name_of(e)));
            }
        }
        if let Some((w, a)) = best(mine.iter().map(|a| (m.ally(kind, h, *a), *a)).collect()) {
            if w >= REASON_MIN {
                out.push(format!("good with {}", self.name_of(a)));
            }
        }
        out
    }

    fn picks_for(
        &self,
        mine: &[u16],
        theirs: &[u16],
        taken: &HashSet<u16>,
        first: Option<bool>,
        owned: bool,
    ) -> Vec<Row> {
        let m = self.model;
        let mut rows: Vec<(f32, u16)> = self
            .popular(taken, owned)
            .into_iter()
            .map(|h| {
                let mut team = mine.to_vec();
                team.push(h);
                (m.win(Kind::Picks, &team, theirs, first), h)
            })
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        rows.into_iter()
            .take(ROWS)
            .map(|(w, h)| {
                let mut note = self.reasons(Kind::Picks, h, mine, theirs);
                note.push(format!("picked {}", pct(m.pick_rate(h))));
                self.row(h, w, note.join(", "))
            })
            .collect()
    }

    pub fn advise(&self, d: &Draft) -> Advice {
        let m = self.model;
        let me = m.ids(&d.me);
        let opp = m.ids(&d.opp);
        let taken: HashSet<u16> = me.iter().chain(&opp).copied().chain(m.ids(&d.prebans)).collect();
        let first = d.first;
        let mut advice = Advice::default();
        if m.matches == 0 {
            advice.title = "No match data yet".into();
            advice.lines.push("Press Update data (or run e7-draft-helper update-data) first.".into());
            return advice;
        }
        let unknown = d.me.len() - me.len() + d.opp.len() - opp.len();
        if unknown > 0 {
            advice.lines.push(format!("{unknown} picked heroes are not in the match data and are left out."));
        }
        let full = d.me.len() == 5 && d.opp.len() == 5;
        match d.stage {
            _ if d.me.is_empty() && d.opp.is_empty() => {
                advice.title = "Pre-ban: most picked and pre-banned".into();
                advice.rows = self.prebans(&taken);
            }
            Some(Stage::Ban) | Some(Stage::Ready) if full => self.final_ban(d, &me, &opp, first, &mut advice),
            Some(Stage::OppTurn) => {
                advice.title = "Opponent's turn: what they may pick".into();
                advice.win = Some(m.win(Kind::Picks, &me, &opp, first));
                advice.rows = self
                    .picks_for(&opp, &me, &taken, first.map(|f| !f), false)
                    .into_iter()
                    .map(|mut r| {
                        r.win = 1.0 - r.win;
                        r
                    })
                    .collect();
                advice.lines.push("Win % here is yours if they pick that hero.".into());
            }
            _ => {
                advice.title = "Your pick".into();
                advice.win = Some(m.win(Kind::Picks, &me, &opp, first));
                advice.rows = self.picks_for(&me, &opp, &taken, first, true);
            }
        }
        if first.is_none() && !full {
            advice.lines.push("Who picks first is not known yet; the first-pick edge is left out.".into());
        }
        advice
    }

    fn final_ban(&self, d: &Draft, me: &[u16], opp: &[u16], first: Option<bool>, advice: &mut Advice) {
        let m = self.model;
        if me.len() != 5 || opp.len() != 5 {
            advice.title = "Final ban".into();
            advice.lines.push("Some heroes are not in the match data; the ban advice needs all ten.".into());
            return;
        }
        let without = |team: &[u16], i: usize| {
            team.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, h)| *h).collect::<Vec<_>>()
        };
        let my_options: Vec<usize> = (0..5).filter(|i| *i != GUARD).collect();
        if let (Some(mine), Some(theirs)) = (&d.banned[0], &d.banned[1]) {
            let mi = d.me.iter().position(|c| c == mine);
            let oi = d.opp.iter().position(|c| c == theirs);
            if let (Some(mi), Some(oi)) = (mi, oi) {
                advice.title = "After the bans".into();
                advice.win = Some(m.win(Kind::Played, &without(me, mi), &without(opp, oi), first));
                return;
            }
        }
        let mut rows: Vec<(f32, usize)> = my_options
            .iter()
            .map(|&e| {
                let avg = my_options
                    .iter()
                    .map(|&b| m.win(Kind::Played, &without(me, b), &without(opp, e), first))
                    .sum::<f32>()
                    / my_options.len() as f32;
                (avg, e)
            })
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        advice.title = "Final ban: ban one of theirs".into();
        advice.win = rows.first().map(|r| r.0);
        advice.rows = rows
            .iter()
            .map(|(w, e)| {
                let h = opp[*e];
                let mut note: Vec<String> = me
                    .iter()
                    .map(|t| (m.against(Kind::Played, h, *t), *t))
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .filter(|(v, _)| *v >= REASON_MIN)
                    .map(|(_, t)| format!("counters your {}", self.name_of(t)))
                    .into_iter()
                    .collect();
                note.push(format!("their pick {}", e + 1));
                self.row(h, *w, note.join(", "))
            })
            .collect();
        let threat = my_options
            .iter()
            .map(|&b| {
                let avg = my_options
                    .iter()
                    .map(|&e| m.win(Kind::Played, &without(me, b), &without(opp, e), first))
                    .sum::<f32>();
                (avg, b)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, b)) = threat {
            advice
                .lines
                .push(format!("They will most likely ban your {}.", self.heroes.name(&m.codes[me[b] as usize])));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{synthetic, Model};

    #[test]
    fn tells_who_picks_first() {
        assert_eq!(first_pick(1, 0, Some(Stage::OppTurn)), Some(true));
        assert_eq!(first_pick(1, 2, Some(Stage::MyTurn)), Some(true));
        assert_eq!(first_pick(3, 2, None), Some(true));
        assert_eq!(first_pick(2, 1, None), Some(false));
        assert_eq!(first_pick(0, 0, Some(Stage::OppTurn)), Some(false));
        assert_eq!(first_pick(1, 1, Some(Stage::MyTurn)), Some(false));
        assert_eq!(first_pick(5, 5, Some(Stage::Ban)), None);
    }

    #[test]
    fn suggests_strong_heroes_and_bans() {
        let model = Model::train(&synthetic(6000));
        let heroes = Heroes::default();
        let a = Advisor::new(&model, &heroes, &[]);
        let mut d = Draft { stage: Some(Stage::MyTurn), first: Some(true), ..Draft::default() };
        d.me = vec![];
        d.opp = vec!["c1010".into()];
        let advice = a.advise(&Draft { me: vec!["c1020".into()], ..d.clone() });
        let top: Vec<&str> = advice.rows.iter().take(3).map(|r| r.code.as_str()).collect();
        assert!(top.contains(&"c1000") && top.contains(&"c1001") && top.contains(&"c1002"), "{top:?}");
        let full = Draft {
            stage: Some(Stage::Ban),
            me: ["c1010", "c1011", "c1012", "c1013", "c1014"].map(String::from).to_vec(),
            opp: ["c1000", "c1015", "c1016", "c1017", "c1018"].map(String::from).to_vec(),
            ..d
        };
        let ban = a.advise(&full);
        assert_eq!(ban.rows[0].code, "c1000", "{:?}", ban.rows);
    }
}
