use e7_common::gui::{self as ui_kit, Shell};
use e7_common::say;
use eframe::egui;

use crate::config::ForgeConfig;

const APP_NAME: &str = "E7 Forge Event";

pub fn main() {
    ui_kit::run(APP_NAME, include_bytes!("../assets/icon.ico"), [520.0, 620.0], App::new);
}

struct App {
    cfg: ForgeConfig,
    shell: Shell,
}

impl App {
    fn new(elevated: bool) -> Self {
        let shell = Shell::new(APP_NAME, e7_common::app_version!(), elevated);
        let cfg = ui_kit::load_config::<ForgeConfig>();
        Self { cfg, shell }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.shell.running(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Also Sell All from");
                ui.add(egui::DragValue::new(&mut self.cfg.sell_at).speed(5).range(0..=5000).suffix(" items"));
                ui.weak("(0 = only when full)");
            });
            ui.checkbox(&mut self.cfg.fever, "Activate Fever when its gauge is at 100%");
            ui.checkbox(&mut self.cfg.upgrade, "Buy every upgrade the game marks as affordable");
            ui.checkbox(&mut self.cfg.missions, "Collect completed missions");
            ui.checkbox(&mut self.cfg.challenge, "Start the promotion Challenge when all stars are lit");
            ui.horizontal(|ui| {
                ui.label("Check every");
                ui.add(egui::DragValue::new(&mut self.cfg.poll).speed(0.1).range(0.5..=600.0).suffix(" s"));
            });
            egui::CollapsingHeader::new("Advanced settings").show(ui, |ui| {
                egui::Grid::new("adv").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui_kit::common_settings(ui, &mut self.cfg.common);
                });
                if ui.button("Reset to defaults").clicked() {
                    self.cfg = ForgeConfig::default();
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

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(4.0);
            let cfg = self.cfg.clone();
            self.shell.header(ui, || ui_kit::save_config(&cfg));
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("log").resizable(true).default_height(220.0).min_height(80.0).show(ctx, |ui| {
            self.shell.log_panel(ui);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            self.settings(ui);
            ui.add_space(8.0);
            let (start, check) = self.shell.buttons(ui);
            if !self.shell.running() {
                ui.weak("Open the Idle Forge event (or the lobby) in game, then press Start.");
            }
            if start {
                if let Some(cfg) = ui_kit::validated(&self.cfg) {
                    let key = cfg.stop_key.clone();
                    self.shell.start("forge", &key, move |stop| crate::cli::forge_job(&cfg, stop));
                }
            }
            if check {
                if let Some(cfg) = ui_kit::validated(&self.cfg) {
                    say!("");
                    say!("=== Check (nothing is clicked) ===");
                    if let Err(e) = crate::cli::check(&cfg, None) {
                        say!("Check failed: {e:#}");
                    }
                }
            }
            self.shell.stats_panel(ui);
        });
        self.shell.about_window(ctx, APP_NAME, e7_common::app_version!());
        self.shell.schedule_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shell.shutdown();
        ui_kit::save_config(&self.cfg);
    }
}
