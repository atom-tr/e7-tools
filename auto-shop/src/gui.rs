use e7_common::gui::{self as ui_kit, Shell};
use e7_common::say;
use eframe::egui;

use crate::config::ShopConfig;
use crate::shop::{self, group_thousands};

const APP_NAME: &str = "E7 Auto Shop";

pub fn main() {
    ui_kit::run(APP_NAME, include_bytes!("../assets/icon.ico"), [540.0, 700.0], App::new);
}

struct App {
    cfg: ShopConfig,
    shell: Shell,
    preview: Option<egui::TextureHandle>,
}

impl App {
    fn new(elevated: bool) -> Self {
        let shell = Shell::new(APP_NAME, e7_common::app_version!(), elevated);
        let cfg = ui_kit::load_config::<ShopConfig>();
        Self { cfg, shell, preview: None }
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
