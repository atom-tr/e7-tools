use e7_common::gui::{self as ui_kit, Shell};
use e7_common::say;
use eframe::egui;

use crate::config::GearConfig;
use crate::gear::{self, Item, Slot, Stat, ALL_STATS, LEVELS, RANKS, SLOTS};
use crate::watch::{Event, Watcher};

const APP_NAME: &str = "E7 Gear Check";

pub fn main() {
    ui_kit::run(APP_NAME, include_bytes!("../assets/icon.ico"), [560.0, 720.0], App::new);
}

struct App {
    cfg: GearConfig,
    shell: Shell,
    item: Item,
    result: Option<(Item, u64, Vec<String>)>,
    watcher: Option<Watcher>,
    notes: Vec<String>,
    compact: bool,
}

impl App {
    fn new(elevated: bool) -> Self {
        let shell = Shell::new(APP_NAME, e7_common::app_version!(), elevated);
        let cfg = ui_kit::load_config::<GearConfig>();
        let item = Item {
            subs: vec![(Stat::Speed, 4.0), (Stat::CritChance, 5.0), (Stat::CritDamage, 7.0), (Stat::AttackPct, 6.0)],
            enhance: 0,
            main: Some(Stat::Health),
            slot: Some(Slot::Helmet),
            ..Item::default()
        };
        Self { cfg, shell, item, result: None, watcher: None, notes: Vec::new(), compact: false }
    }

    fn read_from_game(&mut self) {
        say!("");
        say!("=== Read item (nothing is clicked) ===");
        let Some(cfg) = ui_kit::validated(&self.cfg) else { return };
        let frame = match crate::cli::capture_frame(&cfg, None) {
            Ok(f) => f,
            Err(e) => {
                say!("Read failed: {e:#}");
                return;
            }
        };
        match crate::cli::read_item(&frame) {
            Ok((item, notes, lines)) => {
                if cfg.debug {
                    crate::cli::save_debug_frame(&frame);
                    for l in &lines {
                        say!("[ocr] {:>5.0},{:<5.0} {:>4.0}x{:<3.0} {}", l.x, l.y, l.width, l.height, l.text);
                    }
                }
                for n in notes {
                    say!("Note: {n}");
                }
                if item.subs.is_empty() {
                    say!("Nothing to rate; the form keeps the previous item.");
                } else {
                    say!("Read {} substats; check them below and fix anything misread.", item.subs.len());
                    self.item = item;
                }
            }
            Err(e) => say!("Read failed: {e:#}"),
        }
    }

    fn start_watch(&mut self, ctx: &egui::Context) {
        let Some(cfg) = ui_kit::validated(&self.cfg) else { return };
        say!("");
        say!("=== Watch: reads each item you open in game (nothing is clicked) ===");
        self.watcher = Some(Watcher::start(cfg));
        self.set_compact(ctx, true);
    }

    fn stop_watch(&mut self, ctx: &egui::Context) {
        if self.watcher.take().is_some() {
            say!("Watch stopped.");
        }
        self.set_compact(ctx, false);
    }

    fn set_compact(&mut self, ctx: &egui::Context, on: bool) {
        if self.compact == on {
            return;
        }
        self.compact = on;
        let (level, size) = if on {
            (egui::WindowLevel::AlwaysOnTop, egui::vec2(380.0, 330.0))
        } else {
            (egui::WindowLevel::Normal, egui::vec2(560.0, 720.0))
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }

    fn poll_watch(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.watcher else { return };
        let mut failed = false;
        loop {
            match w.events.try_recv() {
                Ok(Event::Item(item, notes)) => {
                    say!("Read {} {}", item.slot.map(Slot::name).unwrap_or("item"), describe(&item));
                    self.item = item;
                    self.notes = notes;
                }
                Ok(Event::Error(e)) => say!("Watch: {e}"),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            self.stop_watch(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }

    fn compact_view(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Stop watching").clicked() {
                    self.stop_watch(ctx);
                }
                ui.label("Target");
                ui.add(egui::DragValue::new(&mut self.cfg.target_score).range(0.0..=200.0).speed(0.5));
            });
            ui.separator();
            ui.strong(format!(
                "{} {} +{}",
                self.item.rank.name(),
                self.item.slot.map(Slot::name).unwrap_or("item"),
                self.item.enhance
            ));
            ui.label(describe(&self.item));
            for n in &self.notes {
                ui.weak(n);
            }
            egui::ScrollArea::vertical().show(ui, |ui| self.results(ui));
        });
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        let item = &mut self.item;
        egui::Grid::new("item").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Rank");
            egui::ComboBox::from_id_salt("rank").selected_text(item.rank.name()).show_ui(ui, |ui| {
                for r in RANKS {
                    ui.selectable_value(&mut item.rank, r, r.name());
                }
            });
            ui.end_row();

            ui.label("Slot");
            egui::ComboBox::from_id_salt("slot").selected_text(item.slot.map(Slot::name).unwrap_or("any")).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut item.slot, None, "any");
                    for s in SLOTS {
                        ui.selectable_value(&mut item.slot, Some(s), s.name());
                    }
                },
            );
            ui.end_row();

            ui.label("Item level");
            ui.horizontal(|ui| {
                for l in LEVELS {
                    ui.selectable_value(
                        &mut item.level,
                        l,
                        if l == 90 { "90 (reforged)".to_string() } else { l.to_string() },
                    );
                }
            });
            ui.end_row();

            ui.label("Enhance");
            ui.add(egui::Slider::new(&mut item.enhance, 0..=15).prefix("+"));
            ui.end_row();

            ui.label("Main stat");
            stat_combo(ui, "main", &mut item.main);
            ui.end_row();
        });

        ui.add_space(4.0);
        ui.strong("Substats");
        let mut remove = None;
        egui::Grid::new("subs").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
            for (i, (stat, value)) in item.subs.iter_mut().enumerate() {
                let mut choice = Some(*stat);
                stat_combo(ui, &format!("sub{i}"), &mut choice);
                if let Some(s) = choice {
                    *stat = s;
                }
                ui.add(egui::DragValue::new(value).range(0.0..=2000.0).speed(0.2).suffix(if stat.percent() {
                    "%"
                } else {
                    ""
                }));
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            item.subs.remove(i);
        }
        if item.subs.len() < 4 && ui.small_button("Add substat").clicked() {
            if let Some(s) =
                ALL_STATS.into_iter().find(|s| Some(*s) != item.main && !item.subs.iter().any(|(t, _)| t == s))
            {
                item.subs.push((s, 0.0));
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Target score");
            ui.add(egui::DragValue::new(&mut self.cfg.target_score).range(0.0..=200.0).speed(0.5));
        });
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        let key = self.cfg.target_score.to_bits();
        if self.result.as_ref().is_none_or(|(i, k, _)| *i != self.item || *k != key) {
            self.result = Some((self.item.clone(), key, gear::report(&self.item, self.cfg.target_score)));
        }
        if let Some((_, _, lines)) = &self.result {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for l in lines {
                    ui.monospace(l);
                }
            });
        }
    }
}

fn describe(item: &Item) -> String {
    item.subs
        .iter()
        .map(|(s, v)| if s.percent() { format!("{} {v}%", s.name()) } else { format!("{} {v}", s.name()) })
        .collect::<Vec<_>>()
        .join(", ")
}

fn stat_combo(ui: &mut egui::Ui, id: &str, stat: &mut Option<Stat>) {
    egui::ComboBox::from_id_salt(id).width(150.0).selected_text(stat.map(Stat::name).unwrap_or("unknown")).show_ui(
        ui,
        |ui| {
            for s in ALL_STATS {
                ui.selectable_value(stat, Some(s), s.name());
            }
        },
    );
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shell.probe_game(&self.cfg.common);
        self.poll_watch(ctx);
        if self.compact {
            self.compact_view(ctx);
            return;
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(4.0);
            let cfg = self.cfg.clone();
            self.shell.header(ui, || ui_kit::save_config(&cfg));
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("log").resizable(true).default_height(160.0).min_height(80.0).show(ctx, |ui| {
            self.shell.log_panel(ui);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let big = egui::Button::new(egui::RichText::new("Read from game").size(16.0))
                        .min_size(egui::vec2(150.0, 32.0));
                    if ui.add(big).on_hover_text("Reads the item details on screen; never clicks").clicked() {
                        self.read_from_game();
                    }
                    let watch = egui::Button::new(egui::RichText::new("Watch").size(16.0)).min_size(egui::vec2(90.0, 32.0));
                    if ui
                        .add(watch)
                        .on_hover_text("Small window on top of the game that reads each item you open; never clicks")
                        .clicked()
                    {
                        self.start_watch(ctx);
                    }
                    if ui.button("Open folder").clicked() {
                        let _ = std::process::Command::new("explorer").arg(e7_common::config::exe_dir()).spawn();
                    }
                });
                ui.weak("Open an item's details in game and press Read from game, or press Watch and click through your items in game.");
                ui.separator();
                self.form(ui);
                ui.separator();
                self.results(ui);
                egui::CollapsingHeader::new("Advanced settings").show(ui, |ui| {
                    egui::Grid::new("adv").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui_kit::common_settings(ui, &mut self.cfg.common);
                    });
                });
                ui.weak(
                    "Gear Score = Atk%/Def%/HP%/Eff/Res + Speed x2 + Crit Chance x1.6 + Crit Damage x1.14 \
                     + flat Atk x3.46/39 + flat Def x4.99/31 + flat HP x3.09/174.",
                );
            });
        });
        self.shell.about_window(ctx, APP_NAME, e7_common::app_version!());
        self.shell.schedule_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        ui_kit::save_config(&self.cfg);
    }
}
