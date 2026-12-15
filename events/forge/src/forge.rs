use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use e7_common::capture::{Capturer, Frame};
use e7_common::input::Input;
use e7_common::pixels::{self, color, Rect};
use e7_common::screens::{found, found_lit, Screens};
use e7_common::stop::StopFlag;
use e7_common::vision::{self, Scene, Template};

mod pos {
    pub const STORAGE: (f64, f64) = (0.695, 0.873);
    pub const SELL_ALL: (f64, f64) = (0.500, 0.865);
    pub use e7_common::screens::pos::TAP_CLOSE;
    pub const UPGRADE: (f64, f64) = (0.053, 0.630);
    pub const FEVER: (f64, f64) = (0.805, 0.889);
    pub const MISSION: (f64, f64) = (0.875, 0.176);
    pub const CHALLENGE: (f64, f64) = (0.500, 0.181);
    pub const CHALLENGE_GO: (f64, f64) = (0.500, 0.879);
    pub const CHALLENGE_BACK: (f64, f64) = (0.455, 0.722);
}

const MISSION_BOX: (f64, f64, f64, f64) = (0.766, 0.090, 0.980, 0.255);
const MISSION_GLOW: [(f64, f64, f64, f64); 2] = [(0.980, 0.097, 0.988, 0.257), (0.766, 0.256, 0.980, 0.267)];
const STARS: [(f64, f64); 4] = [(0.471, 0.2125), (0.4906, 0.2125), (0.5094, 0.2125), (0.5289, 0.2125)];
const STORAGE_TEXT: Rect = (848.0 / 1280.0, 612.0 / 720.0, 970.0 / 1280.0, 641.0 / 720.0);
const GLYPH: (u32, u32) = (12, 18);
const GLYPH_CHARS: &str = "0123456789/";

const CARDS_BOX: (f64, f64, f64, f64) = (0.04, 0.50, 0.98, 0.93);

const ARROW_ROWS: (f64, f64) = (0.833, 0.889);
const ARROW_TO_BUTTON: f64 = -0.045;
const BADGE_BOX: (f64, f64, f64, f64) = (0.050, 0.555, 0.085, 0.615);

const THRESHOLD: f32 = 0.8;
const MAX_UPGRADE_CLICKS: u32 = 300;
const MISSION_COOLDOWN: Duration = Duration::from_secs(300);
const CHALLENGE_COOLDOWN: Duration = Duration::from_secs(600);
const LOST_LIMIT: Duration = Duration::from_secs(120);
const UPGRADE_COOLDOWN: Duration = Duration::from_secs(90);
const REOPEN_AFTER: Duration = Duration::from_secs(15);
const REOPEN_COOLDOWN: Duration = Duration::from_secs(60);
const FEVER_COOLDOWN: Duration = Duration::from_secs(20);

struct StorageReader {
    glyphs: Vec<Vec<f32>>,
}

impl StorageReader {
    fn load() -> Result<Self> {
        let sheet = image::load_from_memory(include_bytes!("../assets/storage_digits.png"))
            .context("load embedded storage_digits.png")?
            .to_luma8();
        let (gw, gh) = GLYPH;
        anyhow::ensure!(
            sheet.width() == gw * GLYPH_CHARS.len() as u32 && sheet.height() == gh,
            "storage_digits.png has the wrong size"
        );
        let glyphs = (0..GLYPH_CHARS.len() as u32)
            .map(|j| {
                let g = image::imageops::crop_imm(&sheet, j * gw, 0, gw, gh).to_image();
                g.pixels().map(|p| p.0[0] as f32 / 255.0).collect()
            })
            .collect();
        Ok(Self { glyphs })
    }

    fn read(&self, frame: &Frame) -> Option<u32> {
        let text = self.text(frame)?;
        let (left, right) = text.split_once('/')?;
        let (n, cap) = (left.parse::<u32>().ok()?, right.parse::<u32>().ok()?);
        (n <= cap).then_some(n)
    }

    fn text(&self, frame: &Frame) -> Option<String> {
        let (x0, y0, x1, y1) = STORAGE_TEXT;
        let (w, h) = (frame.width as f64, frame.height as f64);
        let crop = image::imageops::crop_imm(
            &frame.to_gray(),
            (x0 * w) as u32,
            (y0 * h) as u32,
            ((x1 - x0) * w) as u32,
            ((y1 - y0) * h) as u32,
        )
        .to_image();
        let (cw, ch) = (((x1 - x0) * 1280.0).round() as u32, ((y1 - y0) * 720.0).round() as u32);
        let crop = image::imageops::resize(&crop, cw, ch, image::imageops::FilterType::Triangle);
        let ink = |x: u32, y: u32| crop.get_pixel(x, y).0[0] < 120;
        let mut out = String::new();
        let mut x = 0;
        while x < cw {
            if !(0..ch).any(|y| ink(x, y)) {
                x += 1;
                continue;
            }
            let start = x;
            while x < cw && (0..ch).any(|y| ink(x, y)) {
                x += 1;
            }
            let rows: Vec<u32> = (0..ch).filter(|&y| (start..x).any(|xx| ink(xx, y))).collect();
            let (top, bottom) = (*rows.first()?, *rows.last()?);
            let glyph = image::GrayImage::from_fn(x - start, bottom - top + 1, |gx, gy| {
                image::Luma([if ink(start + gx, top + gy) { 255 } else { 0 }])
            });
            let g = image::imageops::resize(&glyph, GLYPH.0, GLYPH.1, image::imageops::FilterType::Triangle);
            let g: Vec<f32> = g.pixels().map(|p| p.0[0] as f32 / 255.0).collect();
            let (best, dist) = self
                .glyphs
                .iter()
                .enumerate()
                .map(|(i, t)| (i, t.iter().zip(&g).map(|(a, b)| (a - b).abs()).sum::<f32>()))
                .min_by(|a, b| a.1.total_cmp(&b.1))?;
            if dist > 0.3 * (GLYPH.0 * GLYPH.1) as f32 {
                return None;
            }
            out.push(GLYPH_CHARS.as_bytes()[best] as char);
        }
        Some(out)
    }
}

pub struct ForgeOptions {
    pub sell_at: u32,
    pub upgrade: bool,
    pub no_fever: bool,
    pub missions: bool,
    pub challenge: bool,
    pub poll: Duration,
    pub tap_delay: Duration,
    pub debug_dir: Option<std::path::PathBuf>,
}

struct Anchors {
    title: Template,
    full: Template,
    storage: Template,
    sell_all: Template,
    upgrade: Template,
    fever_full: Template,
    challenge_go: Template,
    challenge_failed: Template,
    lobby_forge: Template,
    counter: StorageReader,
}

impl Anchors {
    fn load() -> Result<Self> {
        let t = |b: &[u8], n: &str| Template::from_png_bytes(b).with_context(|| format!("load embedded {n}"));
        Ok(Self {
            title: t(include_bytes!("../assets/forge_title.png"), "forge_title.png")?,
            full: t(include_bytes!("../assets/forge_full.png"), "forge_full.png")?,
            storage: t(include_bytes!("../assets/forge_storage.png"), "forge_storage.png")?,
            sell_all: t(include_bytes!("../assets/forge_sell_all.png"), "forge_sell_all.png")?,
            upgrade: t(include_bytes!("../assets/forge_upgrade.png"), "forge_upgrade.png")?,
            fever_full: t(include_bytes!("../assets/forge_fever_full.png"), "forge_fever_full.png")?,
            challenge_go: t(include_bytes!("../assets/forge_challenge_go.png"), "forge_challenge_go.png")?,
            challenge_failed: t(include_bytes!("../assets/forge_challenge_failed.png"), "forge_challenge_failed.png")?,
            lobby_forge: t(include_bytes!("../assets/lobby_idle_forge.png"), "lobby_idle_forge.png")?,
            counter: StorageReader::load()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Forge { full: bool, fever: bool },
    Storage,
    ChallengePanel,
    ChallengeFailed,
    Popup,
    Upgrade,
    Unknown,
}

#[derive(Default)]
pub struct ForgeStats {
    pub sells: u32,
    pub upgrades: u32,
    pub fevers: u32,
    pub missions: u32,
    pub promotions: u32,
    pub challenge_fails: u32,
}

pub struct Forge<'a> {
    capturer: Capturer,
    input: Input,
    stop: &'a StopFlag,
    opts: ForgeOptions,
    anchors: Anchors,
    screens: Screens,
    debug: e7_common::debug::DebugDir,
    pub stats: ForgeStats,
    started: Instant,
    next_upgrade: Instant,
    next_fever: Instant,
    next_mission: Instant,
    next_challenge: Instant,
    next_reopen: Instant,
}

fn is_orange(frame: &Frame, x: u32, y: u32) -> bool {
    let i = ((y * frame.width + x) * 4) as usize;
    color::orange(frame.bgra[i + 2] as i32, frame.bgra[i + 1] as i32, frame.bgra[i] as i32)
}

fn orange_count(frame: &Frame, rect: Rect) -> u32 {
    pixels::count(frame, rect, color::orange).0
}

fn mission_complete(frame: &Frame) -> bool {
    let d: f64 = MISSION_GLOW.iter().map(|b| pixels::density(frame, *b, color::glow)).sum();
    d > 0.02
}

fn challenge_ready(frame: &Frame) -> bool {
    let (dx, dy) = (3.0 / 1280.0, 3.0 / 720.0);
    STARS.iter().all(|&(x, y)| pixels::count(frame, (x - dx, y - dy, x + dx, y + dy), color::green).0 >= 8)
}

fn upgrade_arrows(frame: &Frame) -> Vec<f64> {
    let (w, h) = (frame.width, frame.height);
    let (y0, y1) = ((ARROW_ROWS.0 * h as f64) as u32, ((ARROW_ROWS.1 * h as f64) as u32).min(h));
    let col: Vec<u32> = (0..w).map(|x| (y0..y1).filter(|&y| is_orange(frame, x, y)).count() as u32).collect();
    let scale = w as f64 / 1280.0;
    let mut out = Vec::new();
    let mut x = 0usize;
    while x < col.len() {
        if col[x] == 0 {
            x += 1;
            continue;
        }
        let start = x;
        let mut sum = 0;
        while x < col.len() && (col[x] > 0 || (x + 3 < col.len() && col[x + 1..x + 4].iter().any(|&c| c > 0))) {
            sum += col[x];
            x += 1;
        }
        let width = (x - start) as f64 / scale;
        if (8.0..=60.0).contains(&width) && sum as f64 / (scale * scale) >= 20.0 {
            let cx = (start + x) as f64 / 2.0 / w as f64;
            if cx + ARROW_TO_BUTTON > 0.04 {
                out.push(cx);
            }
        }
    }
    out
}

impl<'a> Forge<'a> {
    pub fn new(game: e7_common::app::Game, stop: &'a StopFlag, opts: ForgeOptions) -> Result<Self> {
        let e7_common::app::Game { capturer, input, .. } = game;
        let now = Instant::now();
        let debug = e7_common::debug::DebugDir::new(opts.debug_dir.clone());
        Ok(Self {
            capturer,
            input,
            stop,
            opts,
            anchors: Anchors::load()?,
            screens: Screens::new()?,
            debug,
            stats: ForgeStats::default(),
            started: now,
            next_upgrade: now,
            next_fever: now,
            next_mission: now,
            next_challenge: now,
            next_reopen: now,
        })
    }

    fn grab(&mut self) -> Result<(Frame, Scene)> {
        let frame = self.capturer.capture()?;
        let scene = Scene::new(&frame.to_gray());
        Ok((frame, scene))
    }

    fn classify(&self, scene: &Scene) -> Screen {
        Self::classify_with(&self.anchors, &self.screens, scene)
    }

    fn tap(&self, p: (f64, f64)) -> Result<()> {
        self.input.click(p.0, p.1)?;
        self.stop.sleep(self.opts.tap_delay);
        Ok(())
    }

    fn wait_for(&mut self, timeout: Duration, want: impl Fn(Screen) -> bool) -> Result<(Screen, Frame)> {
        let mut last = Screen::Unknown;
        let (anchors, screens) = (&self.anchors, &self.screens);
        let (frame, _) = e7_common::screens::wait_until(
            &mut self.capturer,
            self.stop,
            timeout,
            Duration::from_millis(150),
            |_, scene| {
                last = Self::classify_with(anchors, screens, scene);
                want(last).then_some(())
            },
        )?;
        Ok((last, frame))
    }

    fn save_debug(&mut self, frame: &Frame, name: &str) {
        if self.debug.enabled() {
            self.debug.save(&frame.to_rgb(), &format!("forge-{name}"));
        }
    }

    fn sell_all(&mut self, stored: Option<u32>) -> Result<()> {
        self.tap(pos::STORAGE)?;
        let (s, frame) = self.wait_for(Duration::from_secs(3), |s| s == Screen::Storage)?;
        if s != Screen::Storage {
            self.save_debug(&frame, "no-storage");
            bail!("Storage did not open (screen: {s:?})");
        }
        self.tap(pos::SELL_ALL)?;
        let (s, frame) =
            self.wait_for(Duration::from_secs(3), |s| matches!(s, Screen::Forge { .. } | Screen::Popup))?;
        match s {
            Screen::Forge { full: false, .. } | Screen::Popup => {
                self.stats.sells += 1;
                let why = match stored {
                    Some(n) => format!("{n} items in storage"),
                    None => "Storage full".to_string(),
                };
                e7_common::say!("[{}] {why} -> sold all (sells: {})", self.clock(), self.stats.sells);
                Ok(())
            }
            Screen::Storage => {
                self.save_debug(&frame, "sell-stuck");
                self.input.escape()?;
                bail!("Sell All did not close the Storage panel")
            }
            other => {
                self.save_debug(&frame, "after-sell");
                bail!("unexpected screen after Sell All: {other:?}")
            }
        }
    }

    fn activate_fever(&mut self) -> Result<()> {
        self.tap(pos::FEVER)?;
        self.next_fever = Instant::now() + FEVER_COOLDOWN;
        let (s, frame) = self.wait_for(Duration::from_secs(2), |s| matches!(s, Screen::Forge { fever: false, .. }))?;
        match s {
            Screen::Forge { fever: false, .. } | Screen::Popup => {
                self.stats.fevers += 1;
                e7_common::say!("[{}] Fever activated (total: {})", self.clock(), self.stats.fevers);
                Ok(())
            }
            other => {
                self.save_debug(&frame, "fever");
                bail!("Fever still shows 100% after the click (screen: {other:?})")
            }
        }
    }

    fn upgrade_all(&mut self) -> Result<()> {
        self.tap(pos::UPGRADE)?;
        let (s, frame) = self.wait_for(Duration::from_secs(3), |s| s == Screen::Upgrade)?;
        if s != Screen::Upgrade {
            self.save_debug(&frame, "no-upgrade");
            bail!("Upgrade panel did not open (screen: {s:?})");
        }
        self.stop.sleep(Duration::from_millis(400));
        let mut total = 0u32;
        let result = (|| {
            let (mut stuck, mut empty_looks) = (0, 0);
            let mut last: Option<Frame> = None;
            for _ in 0..MAX_UPGRADE_CLICKS {
                if self.stop.is_stopped() {
                    break;
                }
                let (frame, scene) = self.grab()?;
                if self.classify(&scene) != Screen::Upgrade {
                    self.save_debug(&frame, "upgrade-lost");
                    bail!("Upgrade panel closed unexpectedly");
                }
                if last.as_ref().is_some_and(|l| pixels::difference(l, &frame, CARDS_BOX) < 2.0) {
                    stuck += 1;
                    if stuck >= 2 {
                        self.save_debug(&frame, "upgrade-stuck");
                        break;
                    }
                } else {
                    stuck = 0;
                }
                let Some(cx) = upgrade_arrows(&frame).into_iter().next() else {
                    if empty_looks >= 2 {
                        break;
                    }
                    empty_looks += 1;
                    self.stop.sleep(Duration::from_millis(900));
                    continue;
                };
                empty_looks = 0;
                self.tap((cx + ARROW_TO_BUTTON, 0.872))?;
                total += 1;
                self.stop.sleep(Duration::from_millis(250));
                last = Some(frame);
            }
            Ok::<(), anyhow::Error>(())
        })();
        self.stats.upgrades += total;
        if total == 0 {
            self.next_upgrade = Instant::now() + UPGRADE_COOLDOWN;
        } else {
            e7_common::say!("[{}] Upgraded {} level(s) (total: {})", self.clock(), total, self.stats.upgrades);
        }
        let (s, _) = self.wait_for(Duration::from_millis(100), |_| true)?;
        if s == Screen::Upgrade {
            self.input.escape()?;
            self.wait_for(Duration::from_secs(3), |s| matches!(s, Screen::Forge { .. }))?;
        }
        result
    }

    fn collect_mission(&mut self, before: &Frame) -> Result<()> {
        self.tap(pos::MISSION)?;
        self.stop.sleep(Duration::from_millis(800));
        let (after, _) = self.grab()?;
        if pixels::difference(before, &after, MISSION_BOX) < 2.0 {
            self.next_mission = Instant::now() + MISSION_COOLDOWN;
            self.save_debug(&after, "mission-unchanged");
            return Ok(());
        }
        self.stats.missions += 1;
        e7_common::say!("[{}] Mission complete -> reward collected (total: {})", self.clock(), self.stats.missions);
        Ok(())
    }

    fn challenge(&mut self) -> Result<()> {
        self.next_challenge = Instant::now() + CHALLENGE_COOLDOWN;
        self.tap(pos::CHALLENGE)?;
        let (s, frame) = self.wait_for(Duration::from_secs(3), |s| s == Screen::ChallengePanel)?;
        if s != Screen::ChallengePanel {
            self.save_debug(&frame, "no-challenge-panel");
            bail!("the Challenge panel did not open (screen: {s:?})");
        }
        self.tap(pos::CHALLENGE_GO)?;
        let (s, _) = self.wait_for(Duration::from_secs(3), |s| s != Screen::ChallengePanel)?;
        if s == Screen::ChallengePanel {
            self.tap(pos::TAP_CLOSE)?;
            bail!("the Challenge button did nothing; trying again in {} min", CHALLENGE_COOLDOWN.as_secs() / 60);
        }
        e7_common::say!("[{}] Promotion Challenge started", self.clock());
        let (s, frame) =
            self.wait_for(Duration::from_secs(90), |s| matches!(s, Screen::ChallengeFailed | Screen::Popup))?;
        match s {
            Screen::ChallengeFailed => {
                self.stats.challenge_fails += 1;
                e7_common::say!(
                    "[{}] Challenge failed; upgrading more and trying again in {} min",
                    self.clock(),
                    CHALLENGE_COOLDOWN.as_secs() / 60
                );
                self.tap(pos::CHALLENGE_BACK)?;
                Ok(())
            }
            Screen::Popup => {
                self.stats.promotions += 1;
                self.next_challenge = Instant::now();
                self.save_debug(&frame, "challenge-result");
                e7_common::say!(
                    "[{}] Challenge passed: forge promoted (total: {})",
                    self.clock(),
                    self.stats.promotions
                );
                self.tap(pos::TAP_CLOSE)
            }
            other => {
                self.save_debug(&frame, "challenge-timeout");
                bail!("no Challenge result after 90 s (screen: {other:?})")
            }
        }
    }

    fn clock(&self) -> String {
        let s = self.started.elapsed().as_secs();
        format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }

    pub fn run(&mut self) -> Result<()> {
        let mut last_seen = Instant::now();
        let mut warned = false;
        let mut failures = 0u32;
        while !self.stop.is_stopped() {
            let (frame, scene) = self.grab()?;
            let screen = self.classify(&scene);
            let step = match screen {
                Screen::Forge { full, fever } => {
                    last_seen = Instant::now();
                    warned = false;
                    let now = Instant::now();
                    let badge_lit = orange_count(&frame, BADGE_BOX) >= 15;
                    let stored = self.anchors.counter.read(&frame);
                    let sell = full || (self.opts.sell_at > 0 && stored.is_some_and(|n| n >= self.opts.sell_at));
                    let badge = self.opts.upgrade && now >= self.next_upgrade && badge_lit;
                    let mission = self.opts.missions && now >= self.next_mission && mission_complete(&frame);
                    let upgraded = !self.opts.upgrade || !badge_lit || now < self.next_upgrade;
                    let ready =
                        self.opts.challenge && upgraded && now >= self.next_challenge && challenge_ready(&frame);
                    if fever && !self.opts.no_fever && now >= self.next_fever {
                        self.activate_fever()
                    } else if sell {
                        self.sell_all(stored)
                    } else if mission {
                        self.collect_mission(&frame)
                    } else if badge {
                        self.upgrade_all()
                    } else if ready {
                        self.challenge()
                    } else {
                        Ok(())
                    }
                }
                Screen::ChallengeFailed => {
                    last_seen = Instant::now();
                    self.tap(pos::CHALLENGE_BACK)
                }
                Screen::Popup | Screen::ChallengePanel => {
                    last_seen = Instant::now();
                    e7_common::say!("[{}] Closing a popup", self.clock());
                    self.tap(pos::TAP_CLOSE)
                }
                Screen::Storage | Screen::Upgrade => {
                    last_seen = Instant::now();
                    self.input.escape().map(|_| {
                        self.stop.sleep(Duration::from_millis(500));
                    })
                }
                Screen::Unknown => {
                    if !warned {
                        e7_common::say!("[{}] Forge screen not visible; waiting.", self.clock());
                        self.save_debug(&frame, "unknown");
                        warned = true;
                    }
                    if last_seen.elapsed() > REOPEN_AFTER && Instant::now() >= self.next_reopen {
                        self.next_reopen = Instant::now() + REOPEN_COOLDOWN;
                        e7_common::say!("[{}] Going to the lobby to open the Idle Forge again", self.clock());
                        let (screens, button) = (&self.screens, &self.anchors.lobby_forge);
                        if screens.open_from_lobby(&mut self.capturer, &self.input, self.stop, button)? {
                            last_seen = Instant::now();
                        } else if !self.stop.is_stopped() {
                            e7_common::say!("[{}] Could not open the event from the lobby", self.clock());
                        }
                    }
                    if last_seen.elapsed() > LOST_LIMIT {
                        bail!("forge screen not seen for {} s; stopping", LOST_LIMIT.as_secs());
                    }
                    Ok(())
                }
            };
            match step {
                Ok(()) => {
                    failures = 0;
                    self.publish_status();
                }
                Err(e) => {
                    failures += 1;
                    e7_common::say!("[{}] {e:#}", self.clock());
                    if failures >= 5 {
                        bail!("5 failures in a row; stopping");
                    }
                }
            }
            self.stop.sleep(self.opts.poll);
        }
        Ok(())
    }

    fn publish_status(&self) {
        let st = &self.stats;
        let rows = [
            ("Sell All", st.sells),
            ("Upgrade levels", st.upgrades),
            ("Fever", st.fevers),
            ("Missions", st.missions),
            ("Promotions", st.promotions),
            ("Failed challenges", st.challenge_fails),
        ];
        e7_common::log::set_status(e7_common::log::Status {
            line: format!(
                "Sell {} | Upgrades {} | Fever {} | Missions {} | Promotions {}",
                st.sells, st.upgrades, st.fevers, st.missions, st.promotions
            ),
            progress: None,
            rows: rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        });
    }

    pub fn print_result(&self) {
        e7_common::say!("\n{}", self.summary());
    }

    pub fn summary(&self) -> String {
        format!(
            "Ran {} | Sell All: {} | Upgrade levels: {} | Fever: {} | Missions: {} | Promotions: {} (failed {})",
            self.clock(),
            self.stats.sells,
            self.stats.upgrades,
            self.stats.fevers,
            self.stats.missions,
            self.stats.promotions,
            self.stats.challenge_fails
        )
    }
}

pub fn check(frame: &Frame) -> Result<String> {
    let anchors = Anchors::load()?;
    let screens = Screens::new()?;
    let scene = Scene::new(&frame.to_gray());
    let score = |t: &Template| vision::find(&scene, t, THRESHOLD).1;
    let f = Forge::classify_with(&anchors, &screens, &scene);
    Ok(format!(
        "screen {:?} | storage {:?} | mission done {} challenge ready {} | go {:.3} failed {:.3} | fever {:.3} tap_close {:.3} title {:.3} full {:.3} storage {:.3} sell_all {:.3} upgrade {:.3} | badge px {} | arrows {:?}",
        f,
        anchors.counter.text(frame),
        mission_complete(frame),
        challenge_ready(frame),
        score(&anchors.challenge_go),
        score(&anchors.challenge_failed),
        score(&anchors.fever_full),
        screens.popup_score(&scene),
        score(&anchors.title),
        score(&anchors.full),
        score(&anchors.storage),
        score(&anchors.sell_all),
        score(&anchors.upgrade),
        orange_count(frame, BADGE_BOX),
        upgrade_arrows(frame).iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>()
    ))
}

impl Forge<'_> {
    fn classify_with(a: &Anchors, screens: &Screens, scene: &Scene) -> Screen {
        if found(scene, &a.storage) && found(scene, &a.sell_all) {
            Screen::Storage
        } else if found_lit(scene, &a.challenge_failed) {
            Screen::ChallengeFailed
        } else if found(scene, &a.challenge_go) && screens.popup_score(scene) >= e7_common::screens::THRESHOLD {
            Screen::ChallengePanel
        } else if screens.popup(scene) {
            Screen::Popup
        } else if found(scene, &a.upgrade) && found(scene, &a.title) {
            Screen::Upgrade
        } else if found_lit(scene, &a.title) {
            Screen::Forge { full: found_lit(scene, &a.full), fever: found_lit(scene, &a.fever_full) }
        } else {
            Screen::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_with_counter(png: &[u8]) -> Frame {
        let crop = image::load_from_memory(png).expect("fixture decodes").to_rgb8();
        let mut full = image::RgbImage::from_pixel(1280, 720, image::Rgb([240, 230, 210]));
        image::imageops::replace(&mut full, &crop, 848, 612);
        Frame::from_rgb(&full)
    }

    #[test]
    fn reads_storage_counter() {
        let reader = StorageReader::load().expect("digit sheet loads");
        for (png, want) in [
            (&include_bytes!("../tests/fixtures/storage_407.png")[..], 407),
            (&include_bytes!("../tests/fixtures/storage_424.png")[..], 424),
            (&include_bytes!("../tests/fixtures/storage_455.png")[..], 455),
        ] {
            assert_eq!(reader.read(&frame_with_counter(png)), Some(want));
        }
    }

    #[test]
    fn blank_counter_reads_nothing() {
        let reader = StorageReader::load().expect("digit sheet loads");
        let blank = Frame::from_rgb(&image::RgbImage::from_pixel(1280, 720, image::Rgb([240, 230, 210])));
        assert_eq!(reader.read(&blank), None);
    }

    #[test]
    fn embedded_templates_load() {
        Anchors::load().expect("forge templates load");
        Screens::new().expect("common templates load");
    }
}
