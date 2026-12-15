use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use e7_common::gui::{self as ui_kit, Shell};
use e7_common::say;
use eframe::egui;

use crate::advisor::{Advice, Advisor, Draft};
use crate::cli::Data;
use crate::config::{data_dir, DraftConfig};
use crate::vision::DraftVision;
use crate::watch::{Event, Watcher};

const APP_NAME: &str = "E7 Draft Helper";
const FULL: [f32; 2] = [540.0, 700.0];
const COMPACT: [f32; 2] = [360.0, 420.0];

pub fn main() {
    ui_kit::run(APP_NAME, include_bytes!("../assets/icon.ico"), FULL, App::new);
}

struct App {
    cfg: DraftConfig,
    shell: Shell,
    data: Option<Arc<Data>>,
    loading: Option<Receiver<anyhow::Result<Data>>>,
    was_running: bool,
    watcher: Option<Watcher>,
    draft: Draft,
    advice: Advice,
    waiting: bool,
    owned_text: String,
    compact: bool,
    icons: HashMap<String, Option<egui::TextureHandle>>,
    need_data: Option<String>,
}

impl App {
    fn new(elevated: bool) -> Self {
        let shell = Shell::new(APP_NAME, e7_common::app_version!(), elevated);
        let cfg = ui_kit::load_config::<DraftConfig>();
        let owned_text = cfg.owned.join(", ");
        let mut app = Self {
            cfg,
            shell,
            data: None,
            loading: None,
            was_running: false,
            watcher: None,
            draft: Draft::default(),
            advice: Advice::default(),
            waiting: true,
            owned_text,
            compact: false,
            icons: HashMap::new(),
            need_data: None,
        };
        app.reload();
        app
    }

    fn reload(&mut self) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Data::load(&data_dir()));
        });
        self.loading = Some(rx);
    }

    fn poll_loading(&mut self) {
        let Some(rx) = &self.loading else { return };
        if let Ok(result) = rx.try_recv() {
            self.loading = None;
            match result {
                Ok(d) => {
                    say!("Match data: {} matches, {} heroes", d.model.matches, d.model.codes.len());
                    self.data = Some(Arc::new(d));
                    self.refresh_advice();
                }
                Err(e) => say!("Could not load the match data: {e:#}"),
            }
        }
    }

    fn refresh_advice(&mut self) {
        if let Some(d) = &self.data {
            self.advice = Advisor::new(&d.model, &d.heroes, &self.cfg.owned).advise(&self.draft);
        }
    }

    fn set_compact(&mut self, ctx: &egui::Context, on: bool) {
        if self.compact == on {
            return;
        }
        self.compact = on;
        let (level, size) =
            if on { (egui::WindowLevel::AlwaysOnTop, COMPACT) } else { (egui::WindowLevel::Normal, FULL) };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(size[0], size[1])));
    }

    fn missing_data(&self) -> Option<String> {
        let dir = data_dir();
        let no_pictures = !dir.join(crate::art::TEMPLATES).exists();
        let no_matches = self.data.as_ref().is_none_or(|d| d.model.matches == 0);
        match (no_pictures, no_matches) {
            (false, false) => None,
            (true, true) => Some("There is no hero picture and no match data yet.".into()),
            (true, false) => Some("The hero pictures are missing, so the draft cannot be read.".into()),
            (false, true) => Some("There is no match data yet, so there is nothing to suggest.".into()),
        }
    }

    fn update_data(&mut self) {
        if let Some(cfg) = ui_kit::validated(&self.cfg) {
            let key = cfg.stop_key.clone();
            self.shell.start("update data", &key, move |stop| crate::cli::update_data(&cfg, false, stop));
        }
    }

    fn need_data_window(&mut self, ctx: &egui::Context) {
        let Some(why) = self.need_data.clone() else { return };
        let mut open = true;
        let mut action = None;
        egui::Window::new("Update data first")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(why);
                ui.label(format!(
                    "Press Update data once before following a draft. It downloads the hero pictures and the \
                     recent matches of {} top players, which takes about 15 to 40 minutes.",
                    self.cfg.players
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Update data now").clicked() {
                        action = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        action = Some(false);
                    }
                });
            });
        if action.is_some() || !open {
            self.need_data = None;
        }
        if action == Some(true) {
            self.update_data();
        }
    }

    fn start_watch(&mut self, ctx: &egui::Context) {
        if let Some(why) = self.missing_data() {
            self.need_data = Some(why);
            return;
        }
        let Some(cfg) = ui_kit::validated(&self.cfg) else { return };
        let vision = match DraftVision::load(&data_dir()) {
            Ok(v) => v,
            Err(e) => {
                say!("{e:#}");
                self.need_data = Some(format!("The hero pictures could not be read: {e:#}"));
                return;
            }
        };
        say!("");
        say!("=== Following the draft (nothing is clicked) ===");
        self.draft = Draft::default();
        self.refresh_advice();
        self.watcher = Some(Watcher::start(cfg, vision));
        self.set_compact(ctx, true);
    }

    fn stop_watch(&mut self, ctx: &egui::Context) {
        if self.watcher.take().is_some() {
            say!("Stopped following the draft.");
        }
        self.set_compact(ctx, false);
    }

    fn poll_watch(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.watcher else { return };
        let mut ended = false;
        let mut changed = None;
        let mut game = None;
        loop {
            match w.events.try_recv() {
                Ok(Event::Draft(d)) => {
                    self.waiting = false;
                    changed = Some(d);
                }
                Ok(Event::Idle) => self.waiting = true,
                Ok(Event::GameRect(r)) => game = Some(r),
                Ok(Event::Error(e)) => say!("Watch: {e}"),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    ended = true;
                    break;
                }
            }
        }
        if let Some(d) = changed {
            self.draft = d;
            self.refresh_advice();
        }
        if let Some(r) = game {
            if self.cfg.sidecar && self.compact {
                ui_kit::dock_beside(ctx, r, egui::vec2(COMPACT[0], COMPACT[1]));
            }
        }
        if ended {
            self.stop_watch(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }

    fn name(&self, code: &str) -> String {
        match &self.data {
            Some(d) => d.heroes.name(code).to_string(),
            None => code.to_string(),
        }
    }

    fn icon(&mut self, ctx: &egui::Context, code: &str) -> Option<egui::TextureHandle> {
        let base = crate::heroes::base_code(code).to_string();
        self.icons
            .entry(base.clone())
            .or_insert_with(|| {
                let path = data_dir().join(crate::art::ICONS).join(format!("{base}.png"));
                let img = image::open(path).ok()?.to_rgba8();
                Some(ui_kit::rgba_texture(ctx, &format!("hero-{base}"), &img))
            })
            .clone()
    }

    fn hero(&mut self, ui: &mut egui::Ui, code: &str, size: f32) {
        let name = self.name(code);
        match self.icon(ui.ctx(), code) {
            Some(t) => {
                ui.add(egui::Image::new(&t).fit_to_exact_size(egui::vec2(size, size)).rounding(size / 2.0))
                    .on_hover_text(&name);
            }
            None => {
                ui.label(&name);
            }
        }
    }

    fn team(&mut self, ui: &mut egui::Ui, label: &str, list: &[String]) {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            for c in list {
                self.hero(ui, c, 26.0);
            }
        });
    }

    fn advice_view(&mut self, ui: &mut egui::Ui) {
        if self.watcher.is_some() && self.waiting {
            ui.weak("Waiting for a World Arena draft on screen...");
        }
        let d = self.draft.clone();
        if let Some(f) = d.first {
            ui.label(if f { "You pick first" } else { "You pick second" });
        }
        if !d.prebans.is_empty() {
            self.team(ui, "Pre-bans", &d.prebans);
        }
        if !d.me.is_empty() || !d.opp.is_empty() {
            self.team(ui, "You", &d.me);
            self.team(ui, "Opponent", &d.opp);
        }
        ui.add_space(4.0);
        let title = match self.advice.win {
            Some(w) => format!("{}  -  win chance {:.0}%", self.advice.title, w * 100.0),
            None => self.advice.title.clone(),
        };
        ui.strong(title);
        let rows = self.advice.rows.clone();
        egui::Grid::new("advice").num_columns(3).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
            for r in &rows {
                ui.horizontal(|ui| {
                    self.hero(ui, &r.code, 34.0);
                    ui.strong(&r.name);
                });
                ui.monospace(format!("{:>3.0}%", r.win * 100.0));
                ui.add(egui::Label::new(egui::RichText::new(&r.note).weak()).wrap());
                ui.end_row();
            }
        });
        for l in self.advice.lines.clone() {
            ui.weak(l);
        }
    }

    fn compact_view(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if ui.button("Stop").clicked() {
                self.stop_watch(ctx);
            }
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| self.advice_view(ui));
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.shell.running(), |ui| {
            egui::Grid::new("set").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Players to download");
                ui.add(egui::DragValue::new(&mut self.cfg.players).range(10..=20000).speed(10));
                ui.end_row();
                ui.label("Keep matches of the last");
                ui.add(egui::DragValue::new(&mut self.cfg.days).range(1..=365).suffix(" days"));
                ui.end_row();
                ui.label("Window while following");
                ui.checkbox(&mut self.cfg.sidecar, "Stick to the side of the game window");
                ui.end_row();
                ui.label("Only suggest heroes I own");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.owned_text)
                            .hint_text("names, comma separated; empty = all"),
                    )
                    .changed()
                {
                    self.cfg.owned =
                        self.owned_text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
                    self.refresh_advice();
                }
                ui.end_row();
            });
            egui::CollapsingHeader::new("Advanced settings").show(ui, |ui| {
                egui::Grid::new("adv").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui_kit::common_settings(ui, &mut self.cfg.common);
                });
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shell.poll();
        self.poll_loading();
        self.poll_watch(ctx);
        let running = self.shell.running();
        if self.was_running && !running {
            self.reload();
        }
        self.was_running = running;
        if self.compact {
            self.compact_view(ctx);
            return;
        }
        self.shell.probe_game(&self.cfg.common);
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(4.0);
            let cfg = self.cfg.clone();
            self.shell.header(ui, || ui_kit::save_config(&cfg));
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("log").resizable(true).default_height(180.0).min_height(80.0).show(ctx, |ui| {
            self.shell.log_panel(ui);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let watch = egui::Button::new(egui::RichText::new("Follow draft").size(16.0))
                        .min_size(egui::vec2(140.0, 32.0));
                    if ui
                        .add_enabled(!running && self.loading.is_none(), watch)
                        .on_hover_text("Small window on top of the game that reads the draft; never clicks")
                        .clicked()
                    {
                        self.start_watch(ctx);
                    }
                    if running {
                        if ui.button("Stop update").clicked() {
                            self.shell.stop();
                        }
                    } else if ui
                        .button("Update data")
                        .on_hover_text("Download hero pictures and recent top matches")
                        .clicked()
                    {
                        self.update_data();
                    }
                });
                match (&self.data, &self.loading) {
                    (_, Some(_)) => {
                        ui.weak("Loading match data...");
                    }
                    (Some(d), None) if d.model.matches > 0 => {
                        ui.weak(format!(
                            "{} matches, {} heroes; model right on {:.0}% of held-out matches",
                            d.model.matches,
                            d.model.codes.len(),
                            d.model.accuracy[1] * 100.0
                        ));
                    }
                    _ => {
                        ui.weak("No match data yet: press Update data (takes 15 to 40 minutes the first time).");
                    }
                }
                ui.separator();
                self.settings(ui);
                ui.separator();
                self.advice_view(ui);
            });
        });
        self.need_data_window(ctx);
        self.shell.about_window(ctx, APP_NAME, e7_common::app_version!());
        self.shell.schedule_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.watcher = None;
        self.shell.shutdown();
        ui_kit::save_config(&self.cfg);
    }
}
