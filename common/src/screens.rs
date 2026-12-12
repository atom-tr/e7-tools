use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::capture::{Capturer, Frame};
use crate::input::Input;
use crate::stop::StopFlag;
use crate::vision::{self, Scene, Template};

pub mod pos {
    pub const TAP_CLOSE: (f64, f64) = (0.500, 0.963);
    pub const PURCHASE_CANCEL: (f64, f64) = (0.4156, 0.7528);
    pub const QUIT_CANCEL: (f64, f64) = (0.4164, 0.640);
}

pub const THRESHOLD: f32 = 0.8;

pub struct Screens {
    tap_close: Template,
    purchase: Template,
    quit: Template,
    battle: Vec<Template>,
}

fn load(bytes: &[u8], name: &str) -> Result<Template> {
    Template::from_png_bytes(bytes).with_context(|| format!("load embedded {name}"))
}

pub fn found_lit(scene: &Scene, t: &Template) -> bool {
    match vision::find(scene, t, THRESHOLD).0 {
        Some(m) => vision::brightness_ratio(scene, t, &m) > 0.75,
        None => false,
    }
}

pub fn found(scene: &Scene, t: &Template) -> bool {
    vision::find(scene, t, THRESHOLD).0.is_some()
}

impl Screens {
    pub fn new() -> Result<Self> {
        Ok(Self {
            tap_close: load(include_bytes!("../assets/tap_close.png"), "tap_close.png")?,
            purchase: load(include_bytes!("../assets/purchase_skystone.png"), "purchase_skystone.png")?,
            quit: load(include_bytes!("../assets/quit_dialog.png"), "quit_dialog.png")?,
            battle: vec![
                load(include_bytes!("../assets/battle_pause.png"), "battle_pause.png")?,
                load(include_bytes!("../assets/battle_timeline.png"), "battle_timeline.png")?,
            ],
        })
    }

    pub fn popup(&self, scene: &Scene) -> bool {
        found_lit(scene, &self.tap_close)
    }

    pub fn popup_score(&self, scene: &Scene) -> f32 {
        vision::find(scene, &self.tap_close, THRESHOLD).1
    }

    pub fn purchase_dialog(&self, scene: &Scene) -> bool {
        found(scene, &self.purchase)
    }

    pub fn quit_dialog(&self, scene: &Scene) -> bool {
        found(scene, &self.quit)
    }

    pub fn battle(&self, scene: &Scene) -> bool {
        self.battle.iter().any(|t| found(scene, t))
    }

    pub fn close_popup(&self, scene: &Scene, input: &Input, stop: &StopFlag) -> Result<bool> {
        if !self.popup(scene) {
            return Ok(false);
        }
        input.click(pos::TAP_CLOSE.0, pos::TAP_CLOSE.1)?;
        stop.sleep(Duration::from_millis(500));
        Ok(true)
    }

    pub fn cancel_purchase(&self, scene: &Scene, input: &Input, stop: &StopFlag) -> Result<bool> {
        if !self.purchase_dialog(scene) {
            return Ok(false);
        }
        input.click(pos::PURCHASE_CANCEL.0, pos::PURCHASE_CANCEL.1)?;
        stop.sleep(Duration::from_millis(800));
        Ok(true)
    }

    pub fn cancel_quit(&self, scene: &Scene, input: &Input, stop: &StopFlag) -> Result<bool> {
        if !self.quit_dialog(scene) {
            return Ok(false);
        }
        input.click(pos::QUIT_CANCEL.0, pos::QUIT_CANCEL.1)?;
        stop.sleep(Duration::from_millis(800));
        Ok(true)
    }

    pub fn go_home(&self, capturer: &mut Capturer, input: &Input, stop: &StopFlag, max_escapes: u32) -> Result<bool> {
        let mut escapes = 0;
        let deadline = Instant::now() + Duration::from_secs(20 * 60);
        while escapes <= max_escapes && Instant::now() < deadline {
            if stop.is_stopped() {
                return Ok(false);
            }
            let scene = Scene::new(&capturer.capture()?.to_gray());
            if self.cancel_quit(&scene, input, stop)? {
                return Ok(true);
            }
            if self.battle(&scene) {
                if !stop.sleep(Duration::from_secs(3)) {
                    return Ok(false);
                }
                continue;
            }
            if !self.cancel_purchase(&scene, input, stop)? {
                input.escape()?;
                escapes += 1;
            }
            if !stop.sleep(Duration::from_millis(1200)) {
                return Ok(false);
            }
        }
        Ok(false)
    }
}

pub fn lobby_secret_shop() -> Result<Template> {
    load(include_bytes!("../assets/lobby_secret_shop.png"), "lobby_secret_shop.png")
}

pub fn tap_template(scene: &Scene, input: &Input, tpl: &Template) -> Result<bool> {
    let Some(m) = vision::find(scene, tpl, THRESHOLD).0 else { return Ok(false) };
    let (x, y) = m.norm();
    let cx = x + tpl.work.width() as f64 / 2.0 / vision::WORK_W as f64;
    let cy = y + tpl.work.height() as f64 / 2.0 / vision::WORK_H as f64;
    input.click(cx, cy)?;
    Ok(true)
}

impl Screens {
    pub fn open_from_lobby(
        &self,
        capturer: &mut Capturer,
        input: &Input,
        stop: &StopFlag,
        button: &Template,
    ) -> Result<bool> {
        if !self.go_home(capturer, input, stop, 8)? {
            return Ok(false);
        }
        let scene = Scene::new(&capturer.capture()?.to_gray());
        if !tap_template(&scene, input, button)? {
            return Ok(false);
        }
        Ok(stop.sleep(Duration::from_millis(2500)))
    }
}

pub fn wait_until<T>(
    capturer: &mut Capturer,
    stop: &StopFlag,
    timeout: Duration,
    poll: Duration,
    mut check: impl FnMut(&Frame, &Scene) -> Option<T>,
) -> Result<(Frame, Option<T>)> {
    let t0 = Instant::now();
    loop {
        let frame = capturer.capture()?;
        let scene = Scene::new(&frame.to_gray());
        if let Some(v) = check(&frame, &scene) {
            return Ok((frame, Some(v)));
        }
        if t0.elapsed() > timeout || !stop.sleep(poll) {
            return Ok((frame, None));
        }
    }
}
