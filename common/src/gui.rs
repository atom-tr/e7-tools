use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;
use eframe::egui;

use crate::capture::CaptureMode;
use crate::config::CommonConfig;
use crate::input::InputMode;
use crate::log;
use crate::stop::{self, StopFlag};
use crate::window;

const NO_ELEVATE: &str = "--no-elevate";

pub const GREEN: egui::Color32 = egui::Color32::from_rgb(80, 180, 90);
pub const ORANGE: egui::Color32 = egui::Color32::from_rgb(220, 160, 60);
pub const RED: egui::Color32 = egui::Color32::from_rgb(220, 90, 80);

pub fn run<A: eframe::App + 'static>(
    app_name: &str,
    icon: &[u8],
    size: [f32; 2],
    make: impl FnOnce(bool) -> A + 'static,
) {
    window::enable_dpi_awareness();
    log::enable_gui();
    let elevated = is_admin();
    let game_elevated = window::find_target(None).ok().and_then(|t| window::runs_elevated(t.handle)) == Some(true);
    if !elevated && game_elevated && !std::env::args().any(|a| a == NO_ELEVATE) && relaunch_as_admin() {
        return;
    }
    let mut viewport =
        egui::ViewportBuilder::default().with_title(app_name).with_inner_size(size).with_min_inner_size([440.0, 480.0]);
    if let Some(icon) = load_icon(icon) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let result = eframe::run_native(app_name, options, Box::new(move |_cc| Ok(Box::new(make(elevated)))));
    if let Err(e) = result {
        message_box(app_name, &format!("Could not open the window: {e}"));
    }
}

fn load_icon(bytes: &[u8]) -> Option<egui::IconData> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

pub fn is_admin() -> bool {
    window::is_elevated()
}

pub fn relaunch_as_admin() -> bool {
    crate::os::relaunch_as_admin(NO_ELEVATE)
}

pub use crate::os::message_box;

pub fn fmt_secs(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn texture(ctx: &egui::Context, name: &str, img: &image::RgbImage) -> egui::TextureHandle {
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture(name, egui::ColorImage::from_rgb(size, img.as_raw()), egui::TextureOptions::LINEAR)
}

pub fn rgba_texture(ctx: &egui::Context, name: &str, img: &image::RgbaImage) -> egui::TextureHandle {
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
}

pub fn dock_beside(ctx: &egui::Context, game: window::ScreenRect, size: egui::Vec2) {
    let ppp = if cfg!(windows) { ctx.pixels_per_point() } else { 1.0 };
    let (left, top) = (game.left as f32 / ppp, game.top as f32 / ppp);
    let right = left + game.width as f32 / ppp;
    let height = game.height as f32 / ppp;
    let w = size.x;
    let x = match ctx.input(|i| i.viewport().monitor_size) {
        Some(s) if right + w > s.x && left - w >= 0.0 => left - w,
        Some(s) if right + w > s.x => right - w,
        _ => right,
    };
    let h = (height - 40.0).max(size.y);
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, top)));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
}

struct Job {
    stop: StopFlag,
    handle: JoinHandle<Result<()>>,
    watcher: JoinHandle<()>,
    started: Instant,
}

pub struct Shell {
    pub elevated: bool,
    game: Result<String, String>,
    game_elevated: Option<bool>,
    last_probe: Option<Instant>,
    job: Option<Job>,
    last_elapsed: Option<Duration>,
    log_seen: u64,
    about_open: bool,
}

impl Shell {
    pub fn new(app_name: &str, version: &str, elevated: bool) -> Self {
        crate::credit::print_run_line(app_name, version);
        Self {
            elevated,
            game: Err("looking for the game ...".into()),
            game_elevated: None,
            last_probe: None,
            job: None,
            last_elapsed: None,
            log_seen: 0,
            about_open: std::env::args().any(|a| a == "--about"),
        }
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    pub fn stopping(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.stop.is_stopped())
    }

    pub fn elapsed(&self) -> Duration {
        self.job.as_ref().map(|j| j.started.elapsed()).or(self.last_elapsed).unwrap_or_default()
    }

    pub fn start(&mut self, title: &str, stop_key: &str, job: impl FnOnce(&StopFlag) -> Result<()> + Send + 'static) {
        if self.running() {
            return;
        }
        let vk = match stop::parse_key(stop_key) {
            Ok(vk) => vk,
            Err(e) => {
                say!("Settings error: {e:#}");
                return;
            }
        };
        let stop = StopFlag::new();
        let watcher = stop::spawn_hotkey_watcher(vk, stop.clone());
        let job_stop = stop.clone();
        log::clear_status();
        say!("");
        say!("=== Start {title} (press {stop_key} or Stop to stop) ===");
        let handle = std::thread::spawn(move || job(&job_stop));
        self.last_elapsed = None;
        self.job = Some(Job { stop, handle, watcher, started: Instant::now() });
    }

    pub fn stop(&self) {
        if let Some(j) = &self.job {
            j.stop.stop();
        }
    }

    pub fn poll(&mut self) {
        if !self.job.as_ref().is_some_and(|j| j.handle.is_finished()) {
            return;
        }
        let Some(job) = self.job.take() else { return };
        job.stop.stop();
        let _ = job.watcher.join();
        self.last_elapsed = Some(job.started.elapsed());
        match job.handle.join() {
            Ok(Ok(())) => say!("=== Finished ==="),
            Ok(Err(e)) => say!("=== Stopped: {e:#} ==="),
            Err(_) => say!("=== Stopped: the job crashed ==="),
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(job) = self.job.take() {
            job.stop.stop();
            let _ = job.handle.join();
            let _ = job.watcher.join();
        }
    }

    pub fn probe_game(&mut self, cfg: &CommonConfig) {
        if self.last_probe.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.last_probe = Some(Instant::now());
        let target = window::find_target(cfg.title());
        let game_elevated = target.as_ref().ok().and_then(|t| window::runs_elevated(t.handle));
        if !self.elevated && game_elevated == Some(true) && self.game_elevated != Some(true) {
            say!("The game runs as administrator: restart this tool as administrator, or its clicks will be blocked.");
        }
        self.game_elevated = game_elevated;
        self.game = target
            .and_then(|t| {
                let s = window::find_game_surface(t.handle, cfg.surface_class())?;
                let r = window::client_rect_on_screen(s)?;
                let aspect = r.width as f64 / r.height.max(1) as f64;
                let warn = if (aspect - 16.0 / 9.0).abs() > 0.06 { "  (not 16:9!)" } else { "" };
                Ok(format!("{}  {}x{}{warn}", t.title, r.width, r.height))
            })
            .map_err(|e| format!("{e:#}"));
    }

    pub fn header(&mut self, ui: &mut egui::Ui, before_restart: impl FnOnce()) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("About").clicked() {
                    self.about_open = !self.about_open;
                }
                ui.hyperlink_to(format!("Made by {}", crate::credit::AUTHOR), crate::credit::URL);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label("Game:");
                    match &self.game {
                        Ok(s) => ui.colored_label(GREEN, s),
                        Err(e) => ui.colored_label(RED, e),
                    };
                });
            });
        });
        if let Some(missing) = crate::os::missing_permissions() {
            ui.horizontal(|ui| {
                ui.label("Permissions:");
                if missing.is_empty() {
                    ui.colored_label(GREEN, "ok");
                } else {
                    ui.colored_label(
                        RED,
                        format!("allow {} in System Settings > Privacy & Security", missing.join(" and ")),
                    );
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Administrator:");
            if self.elevated {
                ui.colored_label(GREEN, "yes");
            } else {
                match self.game_elevated {
                    Some(true) => ui.colored_label(RED, "no, the game needs it"),
                    Some(false) => ui.colored_label(GREEN, "not needed"),
                    None => ui.colored_label(ORANGE, "no"),
                };
                if self.game_elevated != Some(false)
                    && ui.add_enabled(!self.running(), egui::Button::new("Restart as administrator")).clicked()
                {
                    before_restart();
                    if relaunch_as_admin() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        });
    }

    pub fn about_window(&mut self, ctx: &egui::Context, app_name: &str, version: &str) {
        if !self.about_open {
            return;
        }
        let dark = ctx.style().visuals.dark_mode;
        let (fg, bg) = if dark {
            (egui::Color32::from_rgb(0xff, 0xd2, 0x3f), egui::Color32::from_rgb(0x0c, 0x0e, 0x12))
        } else {
            (egui::Color32::from_rgb(0x0c, 0x0e, 0x12), egui::Color32::TRANSPARENT)
        };
        let mut open = self.about_open;
        egui::Window::new("About").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.strong(format!("{app_name} {version}"));
                ui.add_space(6.0);
                egui::Frame::none().fill(bg).rounding(8.0).inner_margin(12.0).show(ui, |ui| {
                    let art = egui::RichText::new(crate::credit::FACE_60.trim_end()).monospace().size(9.0).color(fg);
                    ui.add(egui::Label::new(art).wrap_mode(egui::TextWrapMode::Extend));
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(format!("Made by {} â€”", crate::credit::AUTHOR));
                    ui.hyperlink(crate::credit::URL);
                });
                ui.add_space(4.0);
                ui.weak("Free software under the GNU GPL v3.");
            });
        });
        self.about_open = open;
    }

    pub fn buttons(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let (mut start, mut check) = (false, false);
        ui.horizontal(|ui| {
            let big = |t: &str| egui::Button::new(egui::RichText::new(t).size(16.0)).min_size(egui::vec2(110.0, 32.0));
            if self.running() {
                let label = if self.stopping() { "Stopping ..." } else { "Stop" };
                if ui.add(big(label)).clicked() {
                    self.stop();
                }
            } else {
                start = ui.add(big("Start")).clicked();
                check = ui.add(big("Check")).on_hover_text("Detect what is on screen now, without clicking").clicked();
            }
            if ui.button("Open folder").on_hover_text("History, debug screenshots and config.toml").clicked() {
                let _ = std::process::Command::new("explorer").arg(crate::config::exe_dir()).spawn();
            }
        });
        (start, check)
    }

    pub fn log_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong("Log");
            if ui.small_button("Clear").clicked() {
                log::clear_lines();
            }
        });
        let lines = log::lines();
        let count = log::line_count();
        let changed = count != self.log_seen;
        self.log_seen = count;
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            for l in &lines {
                ui.label(egui::RichText::new(l).monospace().size(12.0));
            }
            if changed {
                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            }
        });
    }

    pub fn stats_panel(&self, ui: &mut egui::Ui) {
        let Some(st) = log::status() else { return };
        let elapsed = self.elapsed();
        ui.separator();
        if let Some(p) = &st.progress {
            let frac = (p.done as f32 / p.total.max(1) as f32).clamp(0.0, 1.0);
            let eta = if p.done > 0 && self.running() {
                let left = elapsed.as_secs_f64() / p.done as f64 * p.total.saturating_sub(p.done) as f64;
                format!(", {} left", fmt_secs(left))
            } else {
                String::new()
            };
            ui.add(egui::ProgressBar::new(frac).text(format!("{} / {} {}{eta}", p.done, p.total, p.unit)));
        }
        egui::Grid::new("stats").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
            for (name, value) in &st.rows {
                ui.label(name);
                ui.strong(value);
                ui.end_row();
            }
            ui.label("Time");
            ui.strong(fmt_secs(elapsed.as_secs_f64()));
            ui.end_row();
        });
    }

    pub fn schedule_repaint(&self, ctx: &egui::Context) {
        let next = if self.running() { Duration::from_millis(250) } else { Duration::from_secs(1) };
        ctx.request_repaint_after(next);
    }
}

pub fn load_config<T: crate::config::ToolConfig>() -> T {
    let path = crate::config::default_path();
    crate::config::load(&path).unwrap_or_else(|e| {
        say!("Could not read {}: {e:#}; using defaults", path.display());
        T::default()
    })
}

pub fn save_config<T: crate::config::ToolConfig>(cfg: &T) {
    if let Err(e) = crate::config::save(cfg, &crate::config::default_path()) {
        say!("Could not save settings: {e:#}");
    }
}

pub fn validated<T: crate::config::ToolConfig>(cfg: &T) -> Option<T> {
    let mut checked = cfg.clone();
    if let Err(e) = checked.validate() {
        say!("Settings error: {e:#}");
        return None;
    }
    save_config(cfg);
    Some(checked)
}

pub fn common_settings(ui: &mut egui::Ui, cfg: &mut CommonConfig) {
    ui.label("Stop key");
    ui.add(egui::TextEdit::singleline(&mut cfg.stop_key).desired_width(80.0))
        .on_hover_text("Works from any window: esc, f1-f24, a-z, 0-9, pause, end ...");
    ui.end_row();

    ui.label("Window title");
    ui.add(egui::TextEdit::singleline(&mut cfg.title).hint_text("auto-detect").desired_width(220.0));
    ui.end_row();

    ui.label("Surface class");
    ui.add(egui::TextEdit::singleline(&mut cfg.surface_class).hint_text("largest child").desired_width(220.0));
    ui.end_row();

    ui.label("Input");
    egui::ComboBox::from_id_salt("input").selected_text(format!("{:?}", cfg.input)).show_ui(ui, |ui| {
        ui.selectable_value(&mut cfg.input, InputMode::Background, "Background (mouse stays free)");
        ui.selectable_value(&mut cfg.input, InputMode::Foreground, "Foreground (moves the real cursor)");
    });
    ui.end_row();

    ui.label("Capture");
    egui::ComboBox::from_id_salt("capture").selected_text(format!("{:?}", cfg.capture)).show_ui(ui, |ui| {
        ui.selectable_value(&mut cfg.capture, CaptureMode::Auto, "Auto");
        ui.selectable_value(&mut cfg.capture, CaptureMode::Printwindow, "PrintWindow (window may be covered)");
        ui.selectable_value(&mut cfg.capture, CaptureMode::Screen, "Screen (window must be visible)");
    });
    ui.end_row();

    ui.label("Tap delay");
    ui.add(egui::Slider::new(&mut cfg.tap_delay, 0.05..=2.0).suffix(" s"));
    ui.end_row();

    ui.label("");
    ui.checkbox(&mut cfg.debug, "Save debug screenshots (debug folder)");
    ui.end_row();
}

pub fn notify_settings(ui: &mut egui::Ui, cfg: &mut CommonConfig, app_name: &str) {
    egui::CollapsingHeader::new("Notifications").show(ui, |ui| {
        ui.weak("Send a message to Discord or Telegram when a run ends, stops on an error, or buys a rare item.");
        egui::Grid::new("notify").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Discord webhook");
            ui.add(
                egui::TextEdit::singleline(&mut cfg.discord_webhook)
                    .password(true)
                    .hint_text("https://discord.com/api/webhooks/...")
                    .desired_width(260.0),
            );
            ui.end_row();

            ui.label("Telegram bot token");
            ui.add(egui::TextEdit::singleline(&mut cfg.telegram_token).password(true).desired_width(260.0));
            ui.end_row();

            ui.label("Telegram chat id");
            ui.add(egui::TextEdit::singleline(&mut cfg.telegram_chat_id).desired_width(160.0));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("Send test message").clicked() {
                let notifier = crate::notify::Notifier::from_config(cfg, app_name);
                match notifier.check() {
                    Err(e) => say!("Notification settings: {e:#}"),
                    Ok(()) if !notifier.enabled() => say!("Notifications: no Discord webhook or Telegram bot set"),
                    Ok(()) => {
                        say!("Sending a test notification ...");
                        std::thread::spawn(move || match notifier.send_blocking("Test message: notifications work.") {
                            Ok(()) => say!("Test notification sent"),
                            Err(e) => say!("{e:#}"),
                        });
                    }
                }
            }
            ui.weak(format!(
                "Saved in config.toml; or set {}, {} and {}",
                crate::notify::ENV_DISCORD,
                crate::notify::ENV_TELEGRAM_TOKEN,
                crate::notify::ENV_TELEGRAM_CHAT
            ));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::fmt_secs;

    #[test]
    fn formats_durations() {
        assert_eq!(fmt_secs(0.0), "0:00");
        assert_eq!(fmt_secs(75.9), "1:15");
        assert_eq!(fmt_secs(3723.0), "1:02:03");
    }
}
