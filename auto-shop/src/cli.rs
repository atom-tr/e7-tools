use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use image::Rgb;

use e7_common::app::{self, open_target, Game};
use e7_common::capture::{self, CaptureMode, Capturer};
use e7_common::config::{self as common_config, ToolConfig};
use e7_common::input::{Input, InputMode};
use e7_common::say;
use e7_common::stop::{self, StopFlag};
use e7_common::vision;

use crate::config::ShopConfig as Config;
use crate::shop::{self, ShopRefresher};
use crate::{estimator, history};

#[derive(Parser)]
#[command(name = "e7-auto-shop", version = e7_common::app_version!(), about = "Epic Seven: refresh the Secret Shop and buy Covenant bookmarks and Mystic medals")]
struct Cli {
    /// Config file (default: config.toml next to the executable).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// List visible windows, marking the ones recognized as Epic Seven/emulators.
    Windows {
        /// Also list child windows of recognized emulators (to find `surface_class`).
        #[arg(long)]
        children: bool,
    },
    /// Capture one frame, report detection scores and save an annotated debug/check.png.
    /// Never clicks anything: open the secret shop first.
    Check {
        #[command(flatten)]
        args: RunArgs,
        /// Test detection on a saved screenshot of the game area instead of a live window.
        #[arg(long)]
        image: Option<PathBuf>,
    },
    /// Elevated helper: capture/click on request through files in debug\remote (for diagnosis).
    #[command(hide = true)]
    Serve {
        #[command(flatten)]
        args: RunArgs,
    },
    /// Show totals and hit rates from every recorded run; --export writes them to one CSV.
    Stats {
        #[arg(long)]
        export: Option<PathBuf>,
    },
    /// Estimate how many refreshes (skystones and gold) a summon goal takes.
    Estimate(EstimateArgs),
    /// Show who made this tool.
    Credits,
    /// Run the refresh loop (default when no command is given).
    Run(RunArgs),
}

#[derive(Args, Default, Clone)]
struct RunArgs {
    /// Exact window title of the game/emulator (default: auto-detect).
    #[arg(long)]
    title: Option<String>,
    /// Class name of the child window that renders the game (default: largest child).
    #[arg(long)]
    surface_class: Option<String>,
    /// Skystones to spend; 0 = until the stop key is pressed.
    #[arg(long)]
    budget: Option<u32>,
    /// Buy Covenant bookmarks (default true).
    #[arg(long)]
    covenant: Option<bool>,
    /// Buy Mystic medals (default true).
    #[arg(long)]
    mystic: Option<bool>,
    /// Also buy Friendship bookmarks/points (to test detection).
    #[arg(long)]
    friendship: Option<bool>,
    /// background = mouse stays free; foreground = moves the real cursor.
    #[arg(long, value_enum)]
    input: Option<InputMode>,
    #[arg(long, value_enum)]
    capture: Option<CaptureMode>,
    /// Wait after each click, seconds.
    #[arg(long)]
    tap_delay: Option<f64>,
    /// Extra wait for loading after purchase/refresh, seconds.
    #[arg(long)]
    screenshot_delay: Option<f64>,
    /// Match threshold 0..1 (default 0.8).
    #[arg(long)]
    threshold: Option<f32>,
    /// Stop key: esc, f1-f24, a-z, 0-9, pause, end ...
    #[arg(long)]
    stop_key: Option<String>,
    #[arg(long)]
    random_offset: Option<bool>,
    /// Save annotated screenshots of every match to the debug folder.
    #[arg(long)]
    debug: Option<bool>,
    /// Press Escape to close popups when the shop is hidden (never during a battle).
    #[arg(long)]
    auto_escape: Option<bool>,
    /// Write these settings to the config file.
    #[arg(long)]
    save_config: bool,
    /// Do not wait for Enter before starting.
    #[arg(long, short = 'y')]
    yes: bool,
}

#[derive(Args, Default, Clone)]
struct EstimateArgs {
    /// Covenant summons wanted (5 bookmarks each).
    #[arg(long, default_value_t = 0)]
    covenant: u32,
    /// Mystic summons wanted (50 medals each).
    #[arg(long, default_value_t = 0)]
    mystic: u32,
    /// Covenant bookmarks you already have.
    #[arg(long, default_value_t = 0)]
    bookmarks: u32,
    /// Mystic medals you already have.
    #[arg(long, default_value_t = 0)]
    medals: u32,
    /// Use the hit rates from your own history instead of the built-in ones.
    #[arg(long)]
    own_rates: bool,
    /// Also show the chance to reach the goal with this many skystones.
    #[arg(long)]
    budget: Option<u32>,
}

impl RunArgs {
    fn apply(&self, cfg: &mut Config) {
        macro_rules! set {
            ($($f:ident),*) => { $( if let Some(v) = self.$f.clone() { cfg.$f = v; } )* };
        }
        set!(title, surface_class, budget, covenant, mystic, friendship, input, capture, tap_delay, screenshot_delay);
        set!(threshold, stop_key, random_offset, debug, auto_escape);
    }
}

fn assets_dir() -> PathBuf {
    common_config::exe_dir().join("assets")
}

pub fn check(cfg: &Config, image_path: Option<&Path>) -> Result<image::RgbImage> {
    let frame = match image_path {
        Some(p) => {
            let rgb = image::open(p).with_context(|| format!("open {}", p.display()))?.to_rgb8();
            say!("Image: {} {}x{}", p.display(), rgb.width(), rgb.height());
            capture::Frame::from_rgb(&rgb)
        }
        None => {
            let (target, surface) = open_target(cfg)?;
            let mut capturer = Capturer::new(target.handle, surface, cfg.capture);
            let t0 = std::time::Instant::now();
            let frame = capturer.capture()?;
            say!(
                "Capture: {:?}, {}x{}, {} ms",
                capturer.effective_mode(),
                frame.width,
                frame.height,
                t0.elapsed().as_millis()
            );
            frame
        }
    };

    let all = Config { covenant: true, mystic: true, friendship: true, ..cfg.clone() };
    let items = shop::load_items(&all, &assets_dir())?;
    let t1 = std::time::Instant::now();
    let scene = vision::Scene::new(&frame.to_gray());
    let mut img =
        image::imageops::resize(&frame.to_rgb(), vision::WORK_W, vision::WORK_H, image::imageops::FilterType::Triangle);
    for it in &items {
        let (m, best) = vision::find(&scene, &it.template, cfg.threshold);
        match m {
            Some(m) => {
                let state = if shop::buy_button_available(&frame, &m) { "buyable" } else { "sold" };
                say!("  {:<20} FOUND  score {:.3} at ({}, {}) {state}", it.name, m.score, m.x, m.y);
                let t = &it.template.work;
                shop::draw_rect(
                    &mut img,
                    m.x as i32,
                    m.y as i32,
                    t.width() as i32,
                    t.height() as i32,
                    Rgb([0, 255, 0]),
                );
                shop::draw_target(&mut img, shop::buy_target(&m), Rgb([255, 0, 0]), cfg.random_offset);
            }
            None => say!("  {:<20} -      best score {:.3} (threshold {:.2})", it.name, best, cfg.threshold),
        }
    }
    let anchor = shop::load_anchor(&assets_dir())?;
    let (visible, score) = shop::shop_visible(&scene, &anchor);
    say!("  Shop screen          {}  score {:.3}", if visible { "YES" } else { "NO " }, score);
    say!("  Battle screen        {}", if e7_common::screens::Screens::new()?.battle(&scene) { "YES" } else { "NO" });
    say!("Matching: {} ms", t1.elapsed().as_millis());
    shop::draw_fixed_targets(&mut img, cfg.random_offset);
    let dir = common_config::exe_dir().join("debug");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("check.png");
    img.save(&path).with_context(|| format!("save {}", path.display()))?;
    say!(
        "Saved {} (green = item, red = buy click, magenta = buy confirm, blue = refresh, yellow = scroll)",
        path.display()
    );
    Ok(img)
}

fn cmd_stats(export: Option<&Path>) -> Result<()> {
    let sessions = history::load(&common_config::exe_dir())?;
    say!("{}", history::report(&history::totals(&sessions)));
    if let Some(path) = export {
        history::export(&sessions, path)?;
        say!("Exported {} runs to {}", sessions.len(), path.display());
    }
    Ok(())
}

fn cmd_estimate(args: &EstimateArgs) -> Result<()> {
    let goal = estimator::Goal {
        covenant_summons: args.covenant,
        mystic_summons: args.mystic,
        bookmarks_owned: args.bookmarks,
        medals_owned: args.medals,
    };
    let rates = if args.own_rates {
        let totals = history::totals(&history::load(&common_config::exe_dir())?);
        estimator::Rates::from_history(&totals).with_context(|| {
            format!("your history needs at least {} shop lists with both items bought", estimator::MIN_OWN_LISTS)
        })?
    } else {
        estimator::Rates::builtin()
    };
    say!(
        "Rates: Covenant {:.2}%, Mystic {:.2}% per shop list ({})",
        rates.covenant * 100.0,
        rates.mystic * 100.0,
        if args.own_rates { "your history" } else { "built-in" }
    );
    let est = estimator::estimate(&goal, &rates).context("this goal cannot be reached with these rates")?;
    for line in est.lines() {
        say!("{line}");
    }
    if let Some(budget) = args.budget {
        let refreshes = (budget / 3) as u64;
        say!(
            "With {budget} skystones ({refreshes} refreshes): {:.0}% chance",
            estimator::chance_within(&goal, &rates, refreshes) * 100.0
        );
    }
    Ok(())
}

pub fn shop_job(cfg: &Config, stop: &StopFlag) -> Result<()> {
    let game = Game::open(cfg)?;
    let items = shop::load_items(cfg, &assets_dir())?;
    say!(
        "Budget: {} | Items: {} | Input: {:?} | Capture: {:?}",
        if cfg.budget > 0 { cfg.budget.to_string() } else { "unlimited".into() },
        items.iter().map(|i| i.name).collect::<Vec<_>>().join(", "),
        cfg.input,
        cfg.capture
    );
    shop::print_estimate(cfg.budget);
    let _awake = stop::KeepAwake::new();
    let anchor = shop::load_anchor(&assets_dir())?;
    let mut bot = ShopRefresher::new(cfg, game, items, anchor, stop.clone(), common_config::exe_dir().join("debug"))?;
    let result = bot.run();
    bot.print_result();
    bot.notify_end(&result);
    match shop::write_csv(&history::dir(&common_config::exe_dir()), &bot.stats, &bot.items) {
        Ok(p) => say!("History: {}", p.display()),
        Err(e) => say!("Could not write history: {e:#}"),
    }
    result
}

fn cmd_serve(cfg: &Config) -> Result<()> {
    let (target, surface) = open_target(cfg)?;
    app::run_with_stop_key(&cfg.stop_key, |stop| {
        let mut capturer = Capturer::new(target.handle, surface, cfg.capture);
        let input = Input::new(target.handle, surface, cfg.input);
        e7_common::remote::serve(&common_config::exe_dir().join("debug").join("remote"), &mut capturer, &input, stop)
    })
}

pub fn main() {
    app::console_main(|launched_bare| {
        let version = e7_common::app_version!();
        let matches = Cli::command().long_version(e7_common::credit::long_version(version)).get_matches();
        let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
        e7_common::credit::print_run_line("e7-auto-shop", version);
        let config_path = cli.config.clone().unwrap_or_else(common_config::default_path);
        let mut cfg: Config = common_config::load(&config_path)?;
        match cli.command.unwrap_or(Command::Run(RunArgs::default())) {
            Command::Stats { export } => cmd_stats(export.as_deref()),
            Command::Estimate(args) => cmd_estimate(&args),
            Command::Credits => {
                println!("{}", e7_common::credit::block());
                Ok(())
            }
            Command::Windows { children } => {
                app::list_windows(children);
                Ok(())
            }
            Command::Check { args, image } => {
                args.apply(&mut cfg);
                cfg.validate()?;
                check(&cfg, image.as_deref()).map(|_| ())
            }
            Command::Serve { args } => {
                args.apply(&mut cfg);
                cfg.validate()?;
                cmd_serve(&cfg)
            }
            Command::Run(args) => {
                args.apply(&mut cfg);
                cfg.validate()?;
                if args.save_config || (launched_bare && !config_path.exists()) {
                    common_config::save(&cfg, &config_path)?;
                    say!("Settings saved to {}", config_path.display());
                }
                if cfg.input == InputMode::Background {
                    say!("Background mode: keep the game open (it may be covered by other windows, not minimized).");
                }
                if !args.yes {
                    app::wait_enter("Open the lobby or secret shop in game, then press Enter to start.");
                }
                app::run_with_stop_key(&cfg.stop_key.clone(), |stop| shop_job(&cfg, stop))
            }
        }
    });
}
