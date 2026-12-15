use e7_common::gui::{self as ui_kit, Shell};
use e7_common::say;
use eframe::egui;

use crate::config::ShopConfig;
use crate::estimator::{self, Estimate, Goal, Rates};
use crate::history::{self, Session, Totals};
use crate::shop::{self, group_thousands};

const APP_NAME: &str = "E7 Auto Shop";

pub fn main() {
    ui_kit::run(APP_NAME, include_bytes!("../assets/icon.ico"), [540.0, 700.0], App::new);
}

struct App {
    cfg: ShopConfig,
    shell: Shell,
    preview: Option<egui::TextureHandle>,
    sessions: Vec<Session>,
    totals: Totals,
    was_running: bool,
    goal: Goal,
    own_rates: bool,
    estimate: Option<(Goal, Rates, Option<Estimate>)>,
}

impl App {
    fn new(elevated: bool) -> Self {
        let shell = Shell::new(APP_NAME, e7_common::app_version!(), elevated);
        let cfg = ui_kit::load_config::<ShopConfig>();
        let mut app = Self {
            cfg,
            shell,
            preview: None,
            sessions: Vec::new(),
            totals: Totals::default(),
            was_running: false,
            goal: Goal { covenant_summons: 10, ..Goal::default() },
            own_rates: false,
            estimate: None,
        };
        app.reload_history();
        app
    }

    fn reload_history(&mut self) {
        match history::load(&e7_common::config::exe_dir()) {
            Ok(s) => self.sessions = s,
            Err(e) => say!("Could not read the history: {e:#}"),
        }
        self.totals = history::totals(&self.sessions);
    }

    fn rates(&self) -> (Rates, bool) {
        match Rates::from_history(&self.totals) {
            Some(own) if self.own_rates => (own, true),
            _ => (Rates::builtin(), false),
        }
    }

    fn statistics(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Statistics (all runs)").show(ui, |ui| {
            if self.totals.sessions == 0 {
                ui.weak("No runs recorded yet. Each run adds a row to the ShopRefreshHistory folder.");
            } else {
                egui::Grid::new("history").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                    for (name, value) in history::rows(&self.totals) {
                        ui.label(name);
                        ui.strong(value);
                        ui.end_row();
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Reload").clicked() {
                    self.reload_history();
                }
                if ui
                    .add_enabled(self.totals.sessions > 0, egui::Button::new("Export CSV"))
                    .on_hover_text(format!("One row per run, saved as {} next to the app", history::EXPORT_NAME))
                    .clicked()
                {
                    let path = e7_common::config::exe_dir().join(history::EXPORT_NAME);
                    match history::export(&self.sessions, &path) {
                        Ok(()) => say!("Exported {} runs to {}", self.sessions.len(), path.display()),
                        Err(e) => say!("Export failed: {e:#}"),
                    }
                }
            });
        });
    }

    fn estimator(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Estimator").show(ui, |ui| {
            ui.weak("How many refreshes a summon goal is likely to take.");
            egui::Grid::new("goal").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Covenant summons");
                ui.add(egui::DragValue::new(&mut self.goal.covenant_summons).range(0..=100));
                ui.label("bookmarks owned");
                ui.add(egui::DragValue::new(&mut self.goal.bookmarks_owned).range(0..=100_000));
                ui.end_row();
                ui.label("Mystic summons");
                ui.add(egui::DragValue::new(&mut self.goal.mystic_summons).range(0..=100));
                ui.label("medals owned");
                ui.add(egui::DragValue::new(&mut self.goal.medals_owned).range(0..=100_000));
                ui.end_row();
            });
            let own_available = Rates::from_history(&self.totals).is_some();
            ui.add_enabled(
                own_available,
                egui::Checkbox::new(&mut self.own_rates, "Use the hit rates from my history"),
            )
            .on_disabled_hover_text(format!(
                "Needs at least {} shop lists with both items bought",
                estimator::MIN_OWN_LISTS
            ));
            let (rates, own) = self.rates();
            if self.estimate.as_ref().is_none_or(|(g, r, _)| *g != self.goal || *r != rates) {
                self.estimate = Some((self.goal, rates, estimator::estimate(&self.goal, &rates)));
            }
            ui.weak(format!(
                "Rates per shop list: Covenant {:.2}%, Mystic {:.2}% ({})",
                rates.covenant * 100.0,
                rates.mystic * 100.0,
                if own { "your history" } else { "built-in" }
            ));
            match self.estimate.as_ref().and_then(|(_, _, e)| e.clone()) {
                None => {
                    ui.colored_label(ui_kit::ORANGE, "This goal cannot be reached with these rates.");
                }
                Some(est) if est.purchases == (0, 0) => {
                    ui.label("You already have enough for this goal.");
                }
                Some(est) => {
                    for line in est.lines() {
                        ui.monospace(line);
                    }
                    if self.cfg.budget > 0 {
                        let chance = estimator::chance_within(&self.goal, &rates, (self.cfg.budget / 3) as u64);
                        ui.label(format!("Chance with the current budget: {:.0}%", chance * 100.0));
                    }
                    ui.add_enabled_ui(!self.shell.running(), |ui| {
                        if ui.button("Use the 90% amount as the budget").clicked() {
                            let budget = Estimate::skystones(est.p90 as f64).ceil() as u64;
                            self.cfg.budget = budget.min(10_000_000) as u32;
                        }
                    });
                }
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.shell.running(), |ui| {
            egui::Grid::new("shop").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Skystones to spend");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.cfg.budget).speed(3.0).range(0..=10_000_000));
                    for b in [300, 1000, 3000] {
                        if ui.small_button(b.to_string()).clicked() {
                            self.cfg.budget = b;
                        }
                    }
                    if ui.small_button("No limit").clicked() {
                        self.cfg.budget = 0;
                    }
                });
                ui.end_row();

                ui.label("");
                if self.cfg.budget == 0 {
                    ui.weak("0 = refresh until you press Stop");
                } else {
                    let (gold, cov, mys) = shop::estimate(self.cfg.budget);
                    ui.weak(format!(
                        "{} refreshes, expected about {cov:.1} Covenant, {mys:.1} Mystic, {} gold",
                        self.cfg.budget / 3,
                        group_thousands(gold)
                    ));
                }
                ui.end_row();

                ui.label("Buy");
                ui.vertical(|ui| {
                    ui.checkbox(&mut self.cfg.covenant, "Covenant bookmarks (184,000 gold)");
                    ui.checkbox(&mut self.cfg.mystic, "Mystic medals (280,000 gold)");
                    ui.checkbox(&mut self.cfg.friendship, "Friendship bookmarks / points (cheap; to test)");
                });
                ui.end_row();
            });

            egui::CollapsingHeader::new("Advanced settings").show(ui, |ui| {
                egui::Grid::new("adv").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui_kit::common_settings(ui, &mut self.cfg.common);

                    ui.label("Screenshot delay");
                    ui.add(egui::Slider::new(&mut self.cfg.screenshot_delay, 0.05..=2.0).suffix(" s"));
                    ui.end_row();

                    ui.label("Match threshold");
                    ui.add(egui::Slider::new(&mut self.cfg.threshold, 0.6..=0.95));
                    ui.end_row();

                    ui.label("");
                    ui.vertical(|ui| {
                        ui.checkbox(
                            &mut self.cfg.auto_escape,
                            "Press Escape when a popup hides the shop (never in battle)",
                        );
                        ui.checkbox(&mut self.cfg.random_offset, "Randomize click positions");
                    });
                    ui.end_row();
                });
                if ui.button("Reset to defaults").clicked() {
                    self.cfg = ShopConfig::default();
                }
            });
            ui_kit::notify_settings(ui, &mut self.cfg.common, APP_NAME);
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shell.poll();
        self.shell.probe_game(&self.cfg.common);
        if self.was_running && !self.shell.running() {
            self.reload_history();
        }
        self.was_running = self.shell.running();

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(4.0);
            let cfg = self.cfg.clone();
            self.shell.header(ui, || ui_kit::save_config(&cfg));
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("log").resizable(true).default_height(200.0).min_height(80.0).show(ctx, |ui| {
            self.shell.log_panel(ui);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.settings(ui);
                ui.add_space(8.0);
                let (start, check) = self.shell.buttons(ui);
                if !self.shell.running() {
                    ui.weak("Open the Secret Shop (or the lobby) in game, then press Start.");
                }
                if start {
                    if let Some(cfg) = ui_kit::validated(&self.cfg) {
                        let key = cfg.stop_key.clone();
                        self.shell.start("shop refresh", &key, move |stop| crate::cli::shop_job(&cfg, stop));
                    }
                }
                if check {
                    if let Some(cfg) = ui_kit::validated(&self.cfg) {
                        say!("");
                        say!("=== Check (nothing is clicked) ===");
                        match crate::cli::check(&cfg, None) {
                            Ok(img) => self.preview = Some(ui_kit::texture(ui.ctx(), "check", &img)),
                            Err(e) => say!("Check failed: {e:#}"),
                        }
                    }
                }
                self.shell.stats_panel(ui);
                ui.separator();
                self.statistics(ui);
                self.estimator(ui);
                if let Some(tex) = &self.preview {
                    ui.separator();
                    egui::CollapsingHeader::new("Last check").default_open(true).show(ui, |ui| {
                        let w = ui.available_width().min(520.0);
                        ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(w, w * 9.0 / 16.0)));
                        ui.weak("green = item found, red = Buy, magenta = confirm, blue = Refresh, yellow = scroll");
                    });
                }
            });
        });
        self.shell.about_window(ctx, APP_NAME, e7_common::app_version!());
        self.shell.schedule_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shell.shutdown();
        ui_kit::save_config(&self.cfg);
    }
}
