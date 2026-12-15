use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

use e7_common::app::{self, open_target};
use e7_common::capture::{CaptureMode, Capturer, Frame};
use e7_common::config::{self as common_config, ToolConfig};
use e7_common::say;

use crate::config::GearConfig as Config;
use crate::gear::{self, Item, Rank, Slot, Stat};
use crate::{ocr, parse};

#[derive(Parser)]
#[command(name = "e7-gear-check", version = e7_common::app_version!(), about = "Epic Seven: rate an equipment item (Gear Score, reforge, enhance odds); never clicks")]
struct Cli {
    /// Config file (default: config.toml next to the executable).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Read the item shown in game (or in --image) and rate it (default). Never clicks.
    Read(ReadArgs),
    /// Keep reading: rate each item you open in game until Ctrl+C. Never clicks.
    Watch(ReadArgs),
    /// Rate an item typed by hand, e.g. score --enhance 9 --sub spd=10 --sub cc=8 --sub cd=7 --sub atk%=5
    Score(ScoreArgs),
    /// List visible windows, marking the ones recognized as Epic Seven/emulators.
    Windows {
        #[arg(long)]
        children: bool,
    },
    /// Show who made this tool.
    Credits,
}

#[derive(Args, Default, Clone)]
struct ReadArgs {
    /// Read a saved screenshot of the game area instead of the game window.
    #[arg(long)]
    image: Option<PathBuf>,
    /// Exact window title of the game/emulator (default: auto-detect).
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    surface_class: Option<String>,
    #[arg(long, value_enum)]
    capture: Option<CaptureMode>,
    /// Score to aim for (default 60).
    #[arg(long)]
    target: Option<f64>,
}

impl ReadArgs {
    fn apply(&self, cfg: &mut Config) {
        if let Some(v) = self.title.clone() {
            cfg.title = v;
        }
        if let Some(v) = self.surface_class.clone() {
            cfg.surface_class = v;
        }
        if let Some(v) = self.capture {
            cfg.capture = v;
        }
        if let Some(v) = self.target {
            cfg.target_score = v;
        }
    }
}

#[derive(Args, Clone)]
struct ScoreArgs {
    /// Normal, Good, Rare, Heroic or Epic.
    #[arg(long, default_value = "epic")]
    rank: String,
    /// Weapon, Helmet, Armor, Necklace, Ring or Boots.
    #[arg(long)]
    slot: Option<String>,
    /// Item level: 85, 88 or 90 (reforged).
    #[arg(long, default_value_t = 85)]
    level: u32,
    /// Enhance level, 0 to 15.
    #[arg(long, default_value_t = 15)]
    enhance: u32,
    /// Main stat, e.g. atk%, hp, cd.
    #[arg(long)]
    main: Option<String>,
    /// Substat as name=value; names: atk%, def%, hp%, eff, res, cc, cd, spd, atk, def, hp.
    #[arg(long = "sub", required = true)]
    subs: Vec<String>,
    /// Score to aim for (default 60).
    #[arg(long)]
    target: Option<f64>,
}

fn parse_stat(text: &str) -> Result<Stat> {
    Stat::parse(text).ok_or_else(|| anyhow!("unknown stat \"{text}\""))
}

impl ScoreArgs {
    fn item(&self) -> Result<Item> {
        let subs = self
            .subs
            .iter()
            .map(|s| {
                let (name, value) =
                    s.split_once('=').ok_or_else(|| anyhow!("write substats as name=value, not \"{s}\""))?;
                let value: f64 =
                    value.trim().trim_end_matches('%').parse().with_context(|| format!("value in \"{s}\""))?;
                Ok((parse_stat(name)?, value))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Item {
            rank: Rank::parse(&self.rank).ok_or_else(|| anyhow!("unknown rank \"{}\"", self.rank))?,
            slot: self
                .slot
                .as_deref()
                .map(|s| Slot::parse(s).ok_or_else(|| anyhow!("unknown slot \"{s}\"")))
                .transpose()?,
            level: self.level,
            enhance: self.enhance.min(15),
            main: self.main.as_deref().map(parse_stat).transpose()?,
            subs,
            game_score: None,
        })
    }
}

pub fn capture_frame(cfg: &Config, image: Option<&Path>) -> Result<Frame> {
    match image {
        Some(p) => Ok(Frame::from_rgb(&image::open(p).with_context(|| format!("open {}", p.display()))?.to_rgb8())),
        None => {
            let (target, surface) = open_target(cfg)?;
            Capturer::new(target.handle, surface, cfg.capture).capture()
        }
    }
}

pub fn save_debug_frame(frame: &Frame) {
    let dir = common_config::exe_dir().join("debug");
    let path = dir.join("gear.png");
    match std::fs::create_dir_all(&dir).map_err(anyhow::Error::from).and_then(|_| Ok(frame.to_rgb().save(&path)?)) {
        Ok(()) => say!("Saved {}", path.display()),
        Err(e) => say!("Could not save {}: {e:#}", path.display()),
    }
}

pub fn read_item(frame: &Frame) -> Result<(Item, Vec<String>, Vec<parse::TextLine>)> {
    let lines = ocr::read_lines(frame)?;
    let (item, notes) = parse::item_from_lines(&lines);
    Ok((item, notes, lines))
}

fn cmd_read(cfg: &Config, image: Option<&Path>) -> Result<()> {
    let frame = capture_frame(cfg, image)?;
    let (item, notes, lines) = read_item(&frame)?;
    if cfg.debug {
        save_debug_frame(&frame);
        for l in &lines {
            say!("[ocr] {:>5.0},{:<5.0} {:>4.0}x{:<3.0} {}", l.x, l.y, l.width, l.height, l.text);
        }
    }
    for n in notes {
        say!("Note: {n}");
    }
    for line in gear::report(&item, cfg.target_score) {
        say!("{line}");
    }
    Ok(())
}

fn cmd_watch(cfg: &Config) -> Result<()> {
    say!("Watching: open items in game one by one; Ctrl+C to stop. Nothing is clicked.");
    let watcher = crate::watch::Watcher::start(cfg.clone());
    for event in watcher.events.iter() {
        match event {
            crate::watch::Event::Item(item, notes) => {
                say!("");
                for n in notes {
                    say!("Note: {n}");
                }
                for line in gear::report(&item, cfg.target_score) {
                    say!("{line}");
                }
            }
            crate::watch::Event::Error(e) => say!("Watch: {e}"),
        }
    }
    Ok(())
}

pub fn main() {
    app::console_main(|launched_bare| {
        let version = e7_common::app_version!();
        let matches = Cli::command().long_version(e7_common::credit::long_version(version)).get_matches();
        let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
        e7_common::credit::print_run_line("e7-gear-check", version);
        let config_path = cli.config.clone().unwrap_or_else(common_config::default_path);
        let mut cfg: Config = common_config::load(&config_path)?;
        match cli.command.unwrap_or(Command::Read(ReadArgs::default())) {
            Command::Credits => {
                println!("{}", e7_common::credit::block());
                Ok(())
            }
            Command::Windows { children } => {
                app::list_windows(children);
                Ok(())
            }
            Command::Score(args) => {
                let target = args.target.unwrap_or(cfg.target_score);
                for line in gear::report(&args.item()?, target) {
                    say!("{line}");
                }
                Ok(())
            }
            Command::Watch(args) => {
                args.apply(&mut cfg);
                cfg.validate()?;
                cmd_watch(&cfg)
            }
            Command::Read(args) => {
                args.apply(&mut cfg);
                cfg.validate()?;
                if launched_bare {
                    app::wait_enter("Open an item's details in game, then press Enter to read it.");
                }
                cmd_read(&cfg, args.image.as_deref())
            }
        }
    });
}
