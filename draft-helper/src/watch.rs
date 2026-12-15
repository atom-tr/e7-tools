use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use e7_common::app::open_target;
use e7_common::capture::Capturer;
use e7_common::debug::DebugDir;
use e7_common::stop::StopFlag;

use crate::advisor::{first_pick, Draft};
use crate::vision::{CardState, DraftRead, DraftVision, Stage};

const TICK: Duration = Duration::from_millis(600);
const DEBUG_KEEP: u32 = 30;
const DEBUG_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Default, Clone)]
pub struct Tracker {
    slots: [Vec<Option<String>>; 2],
    prebans: Vec<String>,
    banned: [Option<String>; 2],
    first: Option<bool>,
    stage: Option<Stage>,
    last_raw: Option<String>,
}

impl Tracker {
    pub fn known(&self) -> [Vec<Option<String>>; 2] {
        self.slots.clone()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn signature(r: &DraftRead) -> String {
        let cards =
            r.me.iter().chain(&r.opp).map(|c| format!("{:?}{:?}", c.hero, c.state)).collect::<Vec<_>>().join(",");
        format!("{:?}|{cards}|{:?}", r.stage, r.prebans)
    }

    pub fn update(&mut self, r: &DraftRead) -> bool {
        let raw = Self::signature(r);
        let steady = self.last_raw.as_deref() == Some(raw.as_str());
        self.last_raw = Some(raw);
        if !steady {
            return false;
        }
        let before = self.draft();
        if self.slots[0].is_empty() {
            self.slots = [vec![None; 5], vec![None; 5]];
        }
        let sides = [&r.me, &r.opp];
        let locked = |s: usize, i: usize| {
            let c = &sides[s][i];
            (c.state == CardState::Locked).then(|| c.hero.clone()).flatten()
        };
        let new_match = matches!(r.stage, Stage::MyTurn | Stage::OppTurn)
            && (0..2)
                .any(|s| (0..5).any(|i| matches!((&self.slots[s][i], locked(s, i)), (Some(a), Some(b)) if *a != b)));
        if new_match {
            let raw = self.last_raw.take();
            self.reset();
            self.last_raw = raw;
            self.slots = [vec![None; 5], vec![None; 5]];
        }
        for s in 0..2 {
            for i in 0..5 {
                if let Some(h) = locked(s, i) {
                    self.slots[s][i] = Some(h);
                }
                let c = &sides[s][i];
                if matches!(r.stage, Stage::Ban | Stage::Ready) && (c.dimmed || c.state == CardState::Dark) {
                    if let Some(h) = self.slots[s][i].clone().or_else(|| c.hero.clone()) {
                        if self.slots[s][i].is_none() {
                            self.slots[s][i] = Some(h.clone());
                        }
                        let ban_side = s;
                        self.banned[ban_side] = Some(h);
                    }
                }
            }
        }
        if let Some(p) = &r.prebans {
            let got: Vec<String> = p.iter().flatten().cloned().collect();
            if got.len() > self.prebans.len() || (got.len() == self.prebans.len() && !got.is_empty()) {
                self.prebans = got;
            }
        }
        self.stage = Some(r.stage);
        let n = |s: usize| self.slots[s].iter().filter(|h| h.is_some()).count();
        if self.first.is_none() {
            self.first = first_pick(n(0), n(1), Some(r.stage));
        }
        self.draft() != before
    }

    pub fn draft(&self) -> Draft {
        let list = |s: usize| self.slots[s].iter().flatten().cloned().collect::<Vec<_>>();
        Draft {
            stage: self.stage,
            me: if self.slots[0].is_empty() { vec![] } else { list(0) },
            opp: if self.slots[1].is_empty() { vec![] } else { list(1) },
            prebans: self.prebans.clone(),
            banned: self.banned.clone(),
            first: self.first,
        }
    }
}

pub enum Event {
    Draft(Draft),
    GameRect(e7_common::window::ScreenRect),
    Idle,
    Error(String),
}

pub struct Watcher {
    stop: StopFlag,
    pub events: Receiver<Event>,
}

impl Watcher {
    pub fn start(cfg: crate::config::DraftConfig, vision: DraftVision) -> Self {
        let stop = StopFlag::new();
        let (tx, events) = mpsc::channel();
        let flag = stop.clone();
        std::thread::spawn(move || {
            let mut rect = None;
            let (mut capturer, handle) = match open_target(&cfg) {
                Ok((target, surface)) => (Capturer::new(target.handle, surface, cfg.capture), target.handle),
                Err(e) => {
                    let _ = tx.send(Event::Error(format!("{e:#}")));
                    return;
                }
            };
            let mut tracker = Tracker::default();
            let mut idle = false;
            let mut debug = DebugDir::new(cfg.debug.then(e7_common::config::debug_dir)).rotating(DEBUG_KEEP);
            let mut last_save = std::time::Instant::now() - Duration::from_secs(60);
            let mut last_stage = None;
            while flag.sleep(TICK) {
                if let Ok(r) = e7_common::window::window_rect(handle) {
                    if rect != Some(r) {
                        rect = Some(r);
                        if tx.send(Event::GameRect(r)).is_err() {
                            return;
                        }
                    }
                }
                let frame = match capturer.capture() {
                    Ok(f) => f,
                    Err(e) => {
                        if tx.send(Event::Error(format!("{e:#}"))).is_err() || !flag.sleep(Duration::from_secs(2)) {
                            return;
                        }
                        continue;
                    }
                };
                let read = vision.read(&frame, Some(&tracker.known()));
                if debug.enabled() {
                    let stage = read.as_ref().map(|r| r.stage);
                    if stage != last_stage || last_save.elapsed() > DEBUG_EVERY {
                        last_stage = stage;
                        last_save = std::time::Instant::now();
                        debug.save(&frame.to_rgb(), "draft");
                    }
                }
                match read {
                    Some(r) => {
                        idle = false;
                        if tracker.update(&r) && tx.send(Event::Draft(tracker.draft())).is_err() {
                            return;
                        }
                    }
                    None if !idle => {
                        idle = true;
                        if tx.send(Event::Idle).is_err() {
                            return;
                        }
                    }
                    None => {}
                }
            }
        });
        Self { stop, events }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::Card;

    fn card(hero: Option<&str>, state: CardState) -> Card {
        Card {
            hero: hero.map(String::from),
            guess: String::new(),
            state,
            score: 0.9,
            gap: 0.2,
            gain: 1.0,
            dimmed: false,
        }
    }

    fn read(stage: Stage, me: &[Option<&str>], opp: &[Option<&str>]) -> DraftRead {
        let side = |v: &[Option<&str>]| {
            (0..5)
                .map(|i| match v.get(i).copied().flatten() {
                    Some(h) => card(Some(h), CardState::Locked),
                    None => card(None, CardState::Empty),
                })
                .collect()
        };
        DraftRead { stage, stage_score: 1.0, me: side(me), opp: side(opp), prebans: None }
    }

    #[test]
    fn needs_two_equal_frames_and_keeps_picks_when_the_screen_is_covered() {
        let mut t = Tracker::default();
        let r = read(Stage::OppTurn, &[Some("c1001")], &[]);
        assert!(!t.update(&r));
        assert!(t.update(&r));
        assert_eq!(t.draft().me, vec!["c1001".to_string()]);
        assert_eq!(t.draft().first, Some(true));
        let covered = read(Stage::MyTurn, &[], &[]);
        t.update(&covered);
        t.update(&covered);
        assert_eq!(t.draft().me, vec!["c1001".to_string()]);
        let flicker = read(Stage::OppTurn, &[Some("c1001")], &[Some("c2002")]);
        assert!(!t.update(&flicker));
        assert!(t.draft().opp.is_empty());
    }

    #[test]
    fn a_different_locked_hero_starts_a_new_draft() {
        let mut t = Tracker::default();
        let a = read(Stage::OppTurn, &[Some("c1001")], &[]);
        t.update(&a);
        t.update(&a);
        let b = read(Stage::OppTurn, &[Some("c3003")], &[]);
        t.update(&b);
        t.update(&b);
        assert_eq!(t.draft().me, vec!["c3003".to_string()]);
    }
}
