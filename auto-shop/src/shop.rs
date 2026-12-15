use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use image::{Rgb, RgbImage};
use std::cell::RefCell;
use std::time::Instant;

use crate::config::ShopConfig as Config;
use e7_common::app::Game;
use e7_common::capture::Capturer;
use e7_common::input::Input;
use e7_common::notify::Notifier;
use e7_common::screens::Screens;
use e7_common::stop::{Rng, StopFlag};
use e7_common::vision::{self, Match, Scene, Template, WORK_H, WORK_W};
use e7_common::window::{self, WindowInfo};

mod pos {
    pub const SHOP_NEW_LOBBY: (f64, f64) = (0.0411, 0.3835);
    pub const SHOP_OLD_LOBBY: (f64, f64) = (0.4406, 0.2462);
    pub const BUY_FROM_ITEM: (f64, f64) = (0.4718, 0.1000);
    pub const BUY_CONFIRM: (f64, f64) = (0.5677, 0.7037);
    pub const REFRESH: (f64, f64) = (0.1698, 0.9138);
    pub const REFRESH_CONFIRM: (f64, f64) = (0.5828, 0.6411);
    pub const SCROLL_FROM: (f64, f64) = (0.6250, 0.7481);
    pub const SCROLL_TO: (f64, f64) = (0.6250, 0.3629);
    pub const JITTER: (f64, f64) = (75.0 / 1920.0, 25.0 / 1080.0);
}

pub struct ItemDef {
    pub file: &'static str,
    pub name: &'static str,
    pub price: u64,
    pub rare: bool,
    pub png: &'static [u8],
}

pub const COVENANT: ItemDef = ItemDef {
    file: "cov.png",
    name: "Covenant bookmark",
    price: 184_000,
    rare: true,
    png: include_bytes!("../assets/cov.png"),
};
pub const MYSTIC: ItemDef = ItemDef {
    file: "mys.png",
    name: "Mystic medal",
    price: 280_000,
    rare: true,
    png: include_bytes!("../assets/mys.png"),
};
pub const FRIENDSHIP: ItemDef = ItemDef {
    file: "fb.png",
    name: "Friendship bookmark",
    price: 18_000,
    rare: false,
    png: include_bytes!("../assets/fb.png"),
};
pub const FRIENDSHIP_POINTS: ItemDef = ItemDef {
    file: "fp.png",
    name: "Friendship points",
    price: 18_000,
    rare: false,
    png: include_bytes!("../assets/fp.png"),
};

const SHOP_ANCHOR_PNG: &[u8] = include_bytes!("../assets/shop_refresh.png");
const SHOP_ANCHOR_THRESHOLD: f32 = 0.8;
const SOLD_ITEM_THRESHOLD: f32 = 0.6;
const ITEM_COLUMNS: (u32, u32) = (320, 560);
const LIST_COLUMNS: (u32, u32) = (320, 960);
const NEAR_MISS_MARGIN: f32 = 0.1;

pub fn load_anchor(assets_dir: &Path) -> Result<Template> {
    let p = assets_dir.join("shop_refresh.png");
    if p.is_file() {
        let bytes = std::fs::read(&p).with_context(|| format!("read {}", p.display()))?;
        return Template::from_png_bytes(&bytes).with_context(|| format!("load {}", p.display()));
    }
    Template::from_png_bytes(SHOP_ANCHOR_PNG).context("load embedded shop_refresh.png")
}

pub fn shop_visible(scene: &Scene, anchor: &Template) -> (bool, f32) {
    let (m, best) = vision::find(scene, anchor, SHOP_ANCHOR_THRESHOLD);
    let lit = m.is_some_and(|m| vision::brightness_ratio(scene, anchor, &m) > 0.75);
    (lit, best)
}

pub struct ShopItem {
    pub name: &'static str,
    pub price: u64,
    pub rare: bool,
    pub template: Template,
    pub count: u64,
}

pub fn load_item(def: &ItemDef, assets_dir: &Path) -> Result<ShopItem> {
    let override_path = assets_dir.join(def.file);
    let template = if override_path.is_file() {
        let bytes = std::fs::read(&override_path).with_context(|| format!("read {}", override_path.display()))?;
        Template::from_png_bytes(&bytes).with_context(|| format!("load {}", override_path.display()))?
    } else {
        Template::from_png_bytes(def.png).with_context(|| format!("load embedded {}", def.file))?
    };
    Ok(ShopItem { name: def.name, price: def.price, rare: def.rare, template, count: 0 })
}

pub fn load_items(cfg: &Config, assets_dir: &Path) -> Result<Vec<ShopItem>> {
    let mut defs = Vec::new();
    if cfg.covenant {
        defs.push(&COVENANT);
    }
    if cfg.mystic {
        defs.push(&MYSTIC);
    }
    if cfg.friendship {
        defs.push(&FRIENDSHIP);
        defs.push(&FRIENDSHIP_POINTS);
    }
    anyhow::ensure!(!defs.is_empty(), "no item selected to buy");
    defs.into_iter().map(|d| load_item(d, assets_dir)).collect()
}

pub fn estimate(budget: u32) -> (u64, f64, f64) {
    let b = budget as f64;
    ((1691.04536 * b * 2.0) as u64, 0.006602509 * b * 2.0, 0.001700646 * b * 2.0)
}

pub fn print_estimate(budget: u32) {
    if budget < 1000 {
        return;
    }
    let b = budget as f64;
    e7_common::say!("Approximation (EV) based on budget:");
    e7_common::say!(
        "  Gold cost: {} (make sure you have at least this much gold)",
        group_thousands((1691.04536 * b * 2.0) as u64)
    );
    e7_common::say!("  Covenant:  {:.1}", 0.006602509 * b * 2.0);
    e7_common::say!("  Mystic:    {:.1}", 0.001700646 * b * 2.0);
    e7_common::say!("");
}

pub fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub struct Stats {
    pub start_text: String,
    pub started: Instant,
    pub refresh_count: u64,
}

fn local_time_text() -> String {
    let t = e7_common::os::local_time();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06}",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        t.millis as u32 * 1000
    )
}

impl Stats {
    fn begin() -> Self {
        Self { start_text: local_time_text(), started: Instant::now(), refresh_count: 0 }
    }
}

impl Stats {
    fn skystones(&self) -> u64 {
        self.refresh_count * 3
    }
}

fn format_duration(d: Duration) -> String {
    let micros = d.as_micros() as u64;
    let secs = micros / 1_000_000;
    format!("{}:{:02}:{:02}.{:06}", secs / 3600, secs / 60 % 60, secs % 60, micros % 1_000_000)
}

pub fn write_csv(dir: &Path, stats: &Stats, items: &[ShopItem]) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let mut name = String::from("refreshAttempt");
    for it in items {
        name.extend(it.name.chars().take(4));
    }
    name.push_str(".csv");
    let path = dir.join(name);
    let is_new = !path.is_file();
    let mut f =
        OpenOptions::new().create(true).append(true).open(&path).with_context(|| format!("open {}", path.display()))?;
    if is_new {
        let mut header = vec!["Time", "Duration", "Refresh count", "Skystone spent", "Gold spent"];
        header.extend(items.iter().map(|i| i.name));
        writeln!(f, "{}", header.join(","))?;
    }
    let gold: u64 = items.iter().map(|i| i.price * i.count).sum();
    let mut row = vec![
        stats.start_text.clone(),
        format_duration(stats.started.elapsed()),
        stats.refresh_count.to_string(),
        stats.skystones().to_string(),
        gold.to_string(),
    ];
    row.extend(items.iter().map(|i| i.count.to_string()));
    writeln!(f, "{}", row.join(",")).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

pub fn draw_rect(img: &mut RgbImage, x: i32, y: i32, w: i32, h: i32, color: Rgb<u8>) {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let mut put = |px: i32, py: i32| {
        if px >= 0 && py >= 0 && px < iw && py < ih {
            img.put_pixel(px as u32, py as u32, color);
        }
    };
    for t in 0..2 {
        for i in x..x + w {
            put(i, y + t);
            put(i, y + h - 1 - t);
        }
        for j in y..y + h {
            put(x + t, j);
            put(x + w - 1 - t, j);
        }
    }
}

pub fn draw_target(img: &mut RgbImage, n: (f64, f64), color: Rgb<u8>, jitter: bool) {
    let (x, y) = ((n.0 * WORK_W as f64) as i32, (n.1 * WORK_H as f64) as i32);
    if jitter {
        let (jx, jy) = ((pos::JITTER.0 * WORK_W as f64) as i32, (pos::JITTER.1 * WORK_H as f64) as i32);
        draw_rect(img, x - jx, y - jy, 2 * jx, 2 * jy, color);
    }
    draw_rect(img, x - 4, y - 4, 9, 9, color);
}

pub fn buy_button_available(frame: &e7_common::capture::Frame, m: &Match) -> bool {
    let (nx, ny) = buy_target(m);
    let (w, h) = (frame.width as f64, frame.height as f64);
    let x0 = ((nx + 8.0 / WORK_W as f64) * w) as i64;
    let x1 = ((nx + 20.0 / WORK_W as f64) * w) as i64;
    let y0 = ((ny - 6.0 / WORK_H as f64) * h) as i64;
    let y1 = ((ny + 6.0 / WORK_H as f64) * h) as i64;
    let (mut green, mut g_sum, mut n) = (0f64, 0f64, 0f64);
    for y in y0.max(0)..=y1.min(frame.height as i64 - 1) {
        for x in x0.max(0)..=x1.min(frame.width as i64 - 1) {
            let i = ((y as u64 * frame.width as u64 + x as u64) * 4) as usize;
            let (b, g, r) = (frame.bgra[i] as f64, frame.bgra[i + 1] as f64, frame.bgra[i + 2] as f64);
            green += g - r.max(b);
            g_sum += g;
            n += 1.0;
        }
    }
    n > 0.0 && green / n > 15.0 && g_sum / n > 60.0
}

pub fn buy_target(m: &Match) -> (f64, f64) {
    let (x, y) = m.norm();
    (x + pos::BUY_FROM_ITEM.0, y + pos::BUY_FROM_ITEM.1)
}

pub fn draw_fixed_targets(img: &mut RgbImage, jitter: bool) {
    let blue = Rgb([0, 160, 255]);
    let yellow = Rgb([255, 210, 0]);
    draw_target(img, pos::REFRESH, blue, jitter);
    draw_target(img, pos::BUY_CONFIRM, Rgb([255, 0, 255]), jitter);
    draw_target(img, pos::SCROLL_FROM, yellow, false);
    draw_target(img, pos::SCROLL_TO, yellow, false);
}

pub struct ShopRefresher<'a> {
    pub cfg: &'a Config,
    pub target: WindowInfo,
    pub capturer: Capturer,
    pub input: Input,
    pub items: Vec<ShopItem>,
    anchor: Template,
    lobby_shop: Template,
    screens: Screens,
    pub out_of_skystones: bool,
    before_refresh: Option<Scene>,
    pub stop: StopFlag,
    pub debug_dir: PathBuf,
    pub stats: Stats,
    debug: e7_common::debug::DebugDir,
    rng: RefCell<Rng>,
    notifier: Notifier,
}

impl<'a> ShopRefresher<'a> {
    pub fn new(
        cfg: &'a Config,
        game: Game,
        items: Vec<ShopItem>,
        anchor: Template,
        stop: StopFlag,
        debug_dir: PathBuf,
    ) -> Result<Self> {
        let Game { target, capturer, input } = game;
        Ok(Self {
            cfg,
            target,
            capturer,
            input,
            items,
            anchor,
            lobby_shop: e7_common::screens::lobby_secret_shop()?,
            screens: Screens::new()?,
            out_of_skystones: false,
            before_refresh: None,
            stop,
            debug_dir: debug_dir.clone(),
            stats: Stats::begin(),
            debug: e7_common::debug::DebugDir::new(Some(debug_dir.clone())),
            rng: RefCell::new(Rng::from_time()),
            notifier: Notifier::from_config(cfg, "Auto Shop"),
        })
    }

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s.max(0.0))
    }

    fn jitter(&self, p: (f64, f64)) -> (f64, f64) {
        if !self.cfg.random_offset {
            return p;
        }
        let mut rng = self.rng.borrow_mut();
        (p.0 + rng.symmetric(pos::JITTER.0), p.1 + rng.symmetric(pos::JITTER.1))
    }

    fn tap(&self, p: (f64, f64)) -> Result<bool> {
        let (x, y) = self.jitter(p);
        self.input.click(x, y)?;
        Ok(self.stop.sleep(Self::secs(self.cfg.tap_delay)))
    }

    fn check_window(&self) -> Result<()> {
        if !window::is_alive(self.target.handle) {
            bail!("emulator window was closed");
        }
        if window::window_title(self.target.handle) != self.target.title {
            bail!("emulator window title changed (game closed?)");
        }
        if window::restore_if_minimized(self.target.handle) {
            e7_common::say!(
                "\n[window] emulator was minimized, restored it (it can stay behind other windows, just not minimized)"
            );
            self.stop.sleep(Duration::from_millis(500));
        }
        Ok(())
    }

    fn open_shop(&self) -> Result<bool> {
        for p in [pos::SHOP_NEW_LOBBY, pos::SHOP_OLD_LOBBY, pos::SHOP_NEW_LOBBY] {
            self.input.click(p.0, p.1)?;
            if !self.stop.sleep(Duration::from_millis(500)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn capture_stable(&mut self, min: Duration, max: Duration) -> Result<Option<(e7_common::capture::Frame, Scene)>> {
        if !self.stop.sleep(min) {
            return Ok(None);
        }
        let deadline = Instant::now() + max;
        let mut prev = Scene::new(&self.capturer.capture()?.to_gray());
        loop {
            if !self.stop.sleep(Duration::from_millis(80)) {
                return Ok(None);
            }
            let frame = self.capturer.capture()?;
            let scene = Scene::new(&frame.to_gray());
            let diff = vision::difference(&prev, &scene, LIST_COLUMNS.0, LIST_COLUMNS.1);
            let timed_out = Instant::now() >= deadline;
            let still_old = self
                .before_refresh
                .as_ref()
                .is_some_and(|old| vision::difference(old, &scene, LIST_COLUMNS.0, LIST_COLUMNS.1) < 4.0);
            if (diff < 1.5 && !still_old) || timed_out {
                self.before_refresh = None;
                return Ok(Some((frame, scene)));
            }
            prev = scene;
        }
    }

    fn scan(&mut self, min_wait: Duration) -> Result<Option<Vec<(usize, Match)>>> {
        let mut attempt = 0;
        let mut min_wait = min_wait;
        let (frame, scene) = loop {
            let Some((frame, scene)) = self.capture_stable(min_wait, Duration::from_secs(3))? else { return Ok(None) };
            min_wait = Duration::ZERO;
            let (visible, score) = shop_visible(&scene, &self.anchor);
            if visible {
                break (frame, scene);
            }
            attempt += 1;
            if self.cfg.debug {
                e7_common::say!("\n[debug] shop not visible (anchor score {score:.3}), attempt {attempt}");
                self.save_debug(&frame.to_rgb(), &[])?;
            }
            if attempt >= 3 {
                if !self.recover()? {
                    return Ok(None);
                }
                attempt = 0;
                continue;
            }
            if !self.stop.sleep(Duration::from_millis(1000)) {
                return Ok(None);
            }
        };
        let mut found = Vec::new();
        let mut scores = Vec::new();
        let mut near_miss: Option<(usize, f32)> = None;
        for (i, item) in self.items.iter().enumerate() {
            let (m, best) =
                vision::find_in_columns(&scene, &item.template, self.cfg.threshold, ITEM_COLUMNS.0, ITEM_COLUMNS.1);
            scores.push(best);
            if m.is_none() && best >= self.cfg.threshold - NEAR_MISS_MARGIN {
                near_miss = Some((i, best));
            }
            if let Some(m) = m {
                if buy_button_available(&frame, &m) {
                    found.push((i, m));
                } else if self.cfg.debug {
                    e7_common::say!(
                        "
[debug] {} at ({}, {}) is already sold",
                        item.name,
                        m.x,
                        m.y
                    );
                }
            }
        }
        if let Some((i, score)) = near_miss {
            e7_common::say!(
                "
[near-miss] {} best score {:.3} (threshold {:.2}), frame saved",
                self.items[i].name,
                score,
                self.cfg.threshold
            );
            self.save_debug(&frame.to_rgb(), &[])?;
        }
        if self.cfg.debug {
            let names: Vec<String> =
                self.items.iter().zip(&scores).map(|(it, s)| format!("{}={:.3}", &it.name[..4], s)).collect();
            e7_common::say!("\n[debug] best scores: {}", names.join(" "));
            self.save_debug(&frame.to_rgb(), &found)?;
        }
        Ok(Some(found))
    }

    fn save_debug(&mut self, rgb: &RgbImage, found: &[(usize, Match)]) -> Result<()> {
        let mut img = image::imageops::resize(rgb, WORK_W, WORK_H, image::imageops::FilterType::Triangle);
        for (i, m) in found {
            let t = &self.items[*i].template.work;
            draw_rect(&mut img, m.x as i32, m.y as i32, t.width() as i32, t.height() as i32, Rgb([0, 255, 0]));
            draw_target(&mut img, buy_target(m), Rgb([255, 0, 0]), self.cfg.random_offset);
        }
        draw_fixed_targets(&mut img, self.cfg.random_offset);
        self.debug.save(&img, if found.is_empty() { "scan" } else { "match" });
        Ok(())
    }

    fn buy(&mut self, idx: usize, m: &Match) -> Result<Option<bool>> {
        if !self.tap(buy_target(m))? {
            return Ok(None);
        }
        if !self.tap(pos::BUY_CONFIRM)? {
            return Ok(None);
        }
        if !self.stop.sleep(Self::secs(self.cfg.screenshot_delay)) {
            return Ok(None);
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut last_score = 0f32;
        let mut shop_seen = false;
        loop {
            let frame = self.capturer.capture()?;
            let scene = Scene::new(&frame.to_gray());
            let visible = shop_visible(&scene, &self.anchor).0;
            shop_seen |= visible;
            if visible {
                let (again, best) = vision::find_in_columns(
                    &scene,
                    &self.items[idx].template,
                    SOLD_ITEM_THRESHOLD.min(self.cfg.threshold),
                    ITEM_COLUMNS.0,
                    ITEM_COLUMNS.1,
                );
                last_score = best;
                let same_row = again.filter(|a| (a.y as i32 - m.y as i32).abs() <= 8);
                match same_row {
                    Some(a) if !buy_button_available(&frame, &a) => break,
                    _ => {}
                }
            }
            if Instant::now() >= deadline {
                e7_common::say!(
                    "
[buy] {} at ({}, {}) score {:.3} not confirmed as bought ({}); not counted",
                    self.items[idx].name,
                    m.x,
                    m.y,
                    m.score,
                    if shop_seen {
                        format!("item still buyable, score {last_score:.3}")
                    } else {
                        "shop hidden by a dialog".into()
                    }
                );
                self.save_debug(&frame.to_rgb(), &[(idx, *m)])?;
                return Ok(Some(false));
            }
            if !self.stop.sleep(Duration::from_millis(300)) {
                return Ok(None);
            }
        }
        self.items[idx].count += 1;
        let item = &self.items[idx];
        if item.rare {
            self.notifier.send(&format!(
                "Bought {} (#{} this run) after {} refreshes, {} skystones spent",
                item.name,
                item.count,
                self.stats.refresh_count,
                self.stats.skystones()
            ));
        }
        Ok(Some(true))
    }

    fn recover(&mut self) -> Result<bool> {
        let started = Instant::now();
        let (mut escapes, mut opens, mut said_battle) = (0, 0, false);
        loop {
            let frame = self.capturer.capture()?;
            let scene = Scene::new(&frame.to_gray());
            if shop_visible(&scene, &self.anchor).0 {
                if escapes > 0 || opens > 0 || said_battle {
                    e7_common::say!("\n[recover] back in the secret shop");
                }
                return Ok(true);
            }
            if self.cancel_purchase_dialog(&scene)? {
                return Ok(false);
            }
            if self.screens.battle(&scene) {
                if !said_battle {
                    e7_common::say!("\n[recover] a battle is on screen: waiting, no Escape sent");
                    said_battle = true;
                }
                if started.elapsed() > Duration::from_secs(60 * 60) {
                    bail!("battle screen for over an hour; stopped");
                }
                if !self.stop.sleep(Duration::from_secs(3)) {
                    return Ok(false);
                }
                continue;
            }
            if !self.cfg.auto_escape {
                self.save_debug(&frame.to_rgb(), &[])?;
                bail!("the secret shop is not on screen (popup or another screen); stopped (auto_escape is off)");
            }
            let home = self.screens.cancel_quit(&scene, &self.input, &self.stop)?;
            if !home && escapes < 1 {
                e7_common::say!("\n[recover] shop hidden, pressing Escape");
                self.input.escape()?;
                escapes += 1;
            } else if opens < 2 {
                if !home {
                    e7_common::say!("\n[recover] going back to the lobby");
                    if !self.screens.go_home(&mut self.capturer, &self.input, &self.stop, 6)? {
                        if self.stop.is_stopped() {
                            return Ok(false);
                        }
                        let shot = self.capturer.capture()?.to_rgb();
                        self.save_debug(&shot, &[])?;
                        bail!("could not get back to the lobby (screenshot saved in the debug folder); stopped to be safe");
                    }
                }
                e7_common::say!("\n[recover] in the lobby, opening the secret shop");
                let scene = Scene::new(&self.capturer.capture()?.to_gray());
                if !self.open_shop_from(&scene)? {
                    return Ok(false);
                }
                opens += 1;
                escapes = 0;
            } else {
                self.save_debug(&frame.to_rgb(), &[])?;
                bail!(
                    "could not get back to the secret shop (screenshot saved in the debug folder); stopped to be safe"
                );
            }
            if !self.stop.sleep(Duration::from_millis(1500)) {
                return Ok(false);
            }
        }
    }

    fn open_shop_from(&self, scene: &Scene) -> Result<bool> {
        if e7_common::screens::tap_template(scene, &self.input, &self.lobby_shop)? {
            return Ok(self.stop.sleep(Duration::from_millis(1500)));
        }
        self.open_shop()
    }

    fn cancel_purchase_dialog(&mut self, scene: &Scene) -> Result<bool> {
        if !self.screens.cancel_purchase(scene, &self.input, &self.stop)? {
            return Ok(false);
        }
        e7_common::say!("\n[refresh] Not enough Skystones (the game offers to buy some): Cancel, stopping.");
        self.out_of_skystones = true;
        self.wait_shop(Duration::from_secs(3))?;
        Ok(true)
    }

    fn shop_on_screen(&mut self) -> Result<bool> {
        let scene = Scene::new(&self.capturer.capture()?.to_gray());
        Ok(shop_visible(&scene, &self.anchor).0)
    }

    fn wait_shop(&mut self, timeout: Duration) -> Result<Option<bool>> {
        let anchor = &self.anchor;
        let (_, seen) = e7_common::screens::wait_until(
            &mut self.capturer,
            &self.stop,
            timeout,
            Duration::from_millis(80),
            |_, scene| shop_visible(scene, anchor).0.then_some(()),
        )?;
        Ok(if seen.is_some() {
            Some(true)
        } else if self.stop.is_stopped() {
            None
        } else {
            Some(false)
        })
    }

    fn refresh(&mut self) -> Result<bool> {
        self.before_refresh = Some(Scene::new(&self.capturer.capture()?.to_gray()));
        for attempt in 1..=3 {
            let (x, y) = self.jitter(pos::REFRESH);
            self.input.click(x, y)?;
            let deadline = Instant::now() + Duration::from_millis(1200);
            let mut opened = false;
            while Instant::now() < deadline {
                if !self.stop.sleep(Duration::from_millis(80)) {
                    return Ok(false);
                }
                if !self.shop_on_screen()? {
                    opened = true;
                    break;
                }
            }
            if !opened {
                e7_common::say!(
                    "
[refresh] dialog did not open (attempt {attempt}), retrying"
                );
                continue;
            }
            if !self.stop.sleep(Self::secs(self.cfg.tap_delay.min(0.2))) {
                return Ok(false);
            }
            let scene = Scene::new(&self.capturer.capture()?.to_gray());
            if self.cancel_purchase_dialog(&scene)? {
                return Ok(false);
            }
            for _ in 0..2 {
                let (x, y) = self.jitter(pos::REFRESH_CONFIRM);
                self.input.click(x, y)?;
                match self.wait_shop(Duration::from_secs(3))? {
                    None => return Ok(false),
                    Some(true) => {
                        self.stats.refresh_count += 1;
                        return Ok(true);
                    }
                    Some(false) => e7_common::say!(
                        "
[refresh] dialog still open, tapping Confirm again"
                    ),
                }
            }
            if !self.recover()? {
                return Ok(false);
            }
        }
        bail!("could not open the refresh dialog after 3 tries; stopped to be safe")
    }

    fn buy_page(&mut self, bought: &mut [bool], min_wait: Duration) -> Result<bool> {
        for attempt in 0..2 {
            let wait = if attempt == 0 { min_wait } else { Duration::ZERO };
            let Some(found) = self.scan(wait)? else { return Ok(false) };
            let mut failed = false;
            let mut found = found;
            found.sort_by(|a, b| self.items[b.0].price.cmp(&self.items[a.0].price));
            for (i, m) in found {
                if bought[i] {
                    continue;
                }
                match self.buy(i, &m)? {
                    None => return Ok(false),
                    Some(true) => bought[i] = true,
                    Some(false) => failed = true,
                }
            }
            if !failed {
                break;
            }
            if attempt == 0 {
                e7_common::say!(
                    "
[buy] retrying this page once"
                );
                if !self.stop.sleep(Duration::from_millis(500)) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn print_progress(&self) {
        let counts: Vec<String> = self.items.iter().map(|i| format!("{}: {}", &i.name[..4], i.count)).collect();
        let budget = if self.cfg.budget > 0 { format!("/{}", self.cfg.budget) } else { String::new() };
        e7_common::log::set_status(e7_common::log::Status {
            line: format!(
                "Refresh {} | Skystone {}{} | {}",
                self.stats.refresh_count,
                self.stats.skystones(),
                budget,
                counts.join("  ")
            ),
            progress: (self.cfg.budget > 0).then(|| e7_common::log::Progress {
                done: self.stats.skystones(),
                total: self.cfg.budget as u64,
                unit: "skystones",
            }),
            rows: std::iter::once(("Refreshes".to_string(), self.stats.refresh_count.to_string()))
                .chain(self.items.iter().map(|i| (i.name.to_string(), i.count.to_string())))
                .chain(std::iter::once((
                    "Gold spent".to_string(),
                    group_thousands(self.items.iter().map(|i| i.price * i.count).sum()),
                )))
                .collect(),
        });
    }

    pub fn run(&mut self) -> Result<()> {
        self.check_window()?;
        self.input.activate();
        self.stats = Stats::begin();
        if !self.recover()? {
            return Ok(());
        }
        let slide_wait = Self::secs(self.cfg.screenshot_delay.min(0.3));
        let scroll_wait = Duration::from_millis(150);
        let max_refresh = (self.cfg.budget / 3) as u64;

        let timing = std::env::var_os("E7_TIMING").is_some();
        loop {
            self.check_window()?;
            let t0 = Instant::now();

            let mut bought = vec![false; self.items.len()];
            if !self.buy_page(&mut bought, slide_wait)? {
                break;
            }
            let t1 = Instant::now();
            self.print_progress();
            if self.stop.is_stopped() {
                break;
            }

            let from = self.jitter(pos::SCROLL_FROM);
            let to = (from.0, from.1 - (pos::SCROLL_FROM.1 - pos::SCROLL_TO.1));
            self.input.drag(from, to, Duration::from_millis(300))?;
            if !self.buy_page(&mut bought, scroll_wait)? {
                break;
            }
            let t2 = Instant::now();
            self.print_progress();
            if self.stop.is_stopped() {
                break;
            }

            if self.cfg.budget > 0 && self.stats.refresh_count >= max_refresh {
                break;
            }

            if !self.refresh()? {
                break;
            }
            if timing {
                e7_common::say!(
                    "
[timing] page1 {} ms, scroll+page2 {} ms, refresh {} ms",
                    (t1 - t0).as_millis(),
                    (t2 - t1).as_millis(),
                    t2.elapsed().as_millis()
                );
            }
            self.print_progress();
        }
        Ok(())
    }

    pub fn summary(&self) -> String {
        let mut lines = Vec::new();
        if self.out_of_skystones {
            lines.push("Stopped: out of Skystones.".to_string());
        }
        lines.push(format!("Refreshes: {}", self.stats.refresh_count));
        for it in &self.items {
            lines.push(format!("{}: {}", it.name, it.count));
        }
        lines.push(format!("Skystone spent: {}", self.stats.skystones()));
        let gold: u64 = self.items.iter().map(|i| i.price * i.count).sum();
        lines.push(format!("Gold spent: {}", group_thousands(gold)));
        lines.push(format!("Duration: {}", format_duration(self.stats.started.elapsed())));
        lines.join("\n")
    }

    pub fn print_result(&self) {
        e7_common::say!("\n\n--- Result ---");
        e7_common::say!("{}", self.summary());
    }

    pub fn notify_end(&self, result: &Result<()>) {
        self.notifier.job_ended(result, &self.summary());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(1234), "1,234");
        assert_eq!(group_thousands(1234567), "1,234,567");
    }

    #[test]
    fn duration_format() {
        assert_eq!(format_duration(Duration::from_millis(3_723_500)), "1:02:03.500000");
    }

    #[test]
    fn embedded_templates_load() {
        for d in [&COVENANT, &MYSTIC, &FRIENDSHIP] {
            let it = load_item(d, Path::new("does-not-exist")).unwrap();
            assert!(it.template.work.width() > 40);
        }
    }
}
