use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

use e7_common::app::{self, open_target, Game};
use e7_common::capture::{self, CaptureMode, Capturer};
use e7_common::config::{self as common_config, ToolConfig};
use e7_common::input::InputMode;
use e7_common::say;
use e7_common::stop::{self, StopFlag};

use crate::config::ForgeConfig as Config;
use crate::forge;

#[derive(Parser)]
#[command(name = "e7-forge-event", version = e7_common::app_version!(), about = "Epic Seven: keep Artena's Idle Forge event crafting")]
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
        #[arg(long)]
        children: bool,
    },
    /// Print what is detected on the current screen (or --image); never clicks.
    Check {
        #[command(flatten)]
        args: RunArgs,
        #[arg(long)]
        image: Option<PathBuf>,
    },
    /// Show who made this tool.
    Credits,
    /// Run the forge loop (default when no command is given).
    Run(RunArgs),
}

#[derive(Args, Default, Clone)]
struct RunArgs {
    /// Exact window title of the game/emulator (default: auto-detect).
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    surface_class: Option<String>,
    /// Also buy every upgrade the game marks as affordable.
    #[arg(long)]
    upgrade: Option<bool>,
    /// Activate Fever when its gauge is at 100% (default true).
    #[arg(long)]
    fever: Option<bool>,
    /// Also Sell All once the storage holds this many items (default 100; 0 = only when full).
    #[arg(long)]
    sell_at: Option<u32>,
    /// Collect completed missions (default true).
    #[arg(long)]
    missions: Option<bool>,
    /// Start the promotion Challenge when all its stars are lit (default true).
    #[arg(long)]
    challenge: Option<bool>,
    /// Seconds between screen checks.
    #[arg(long)]
    poll: Option<f64>,
    #[arg(long, value_enum)]
    input: Option<InputMode>,
    #[arg(long, value_enum)]
    capture: Option<CaptureMode>,
    #[arg(long)]
    tap_delay: Option<f64>,
    #[arg(long)]
    stop_key: Option<String>,
    #[arg(long)]
    debug: Option<bool>,
    /// Write these settings to the config file.
    #[arg(long)]
    save_config: bool,
    /// Do not wait for Enter before starting.
    #[arg(long, short = 'y')]
    yes: bool,
}

impl RunArgs {
    fn apply(&self, cfg: &mut Config) {
        macro_rules! set {
            ($($f:ident),*) => { $( if let Some(v) = self.$f.clone() { cfg.$f = v; } )* };
        }
        set!(
            title,
            surface_class,
            sell_at,
            upgrade,
            fever,
            missions,
            challenge,
            poll,
            input,
            capture,
            tap_delay,
            stop_key,
            debug
        );
    }
}

pub fn check(cfg: &Config, image_path: Option<&Path>) -> Result<()> {
    let frame = match image_path {
        Some(p) => {
            capture::Frame::from_rgb(&image::open(p).with_context(|| format!("open {}", p.display()))?.to_rgb8())
        }
        None => {
            let (target, surface) = open_target(cfg)?;
            Capturer::new(target.handle, surface, cfg.capture).capture()?
        }
    };
    say!("{}", forge::check(&frame)?);
    Ok(())
}

pub fn forge_job(cfg: &Config, stop: &StopFlag) -> Result<()> {
    let game = Game::open(cfg)?;
    say!(
        "Forge: Sell All when storage is full{}{}{}{}{}; check every {}s",
        if cfg.sell_at > 0 { format!(" or holds {}+ items", cfg.sell_at) } else { String::new() },
        if cfg.fever { ", activate Fever at 100%" } else { "" },
        if cfg.missions { ", collect missions" } else { "" },
        if cfg.challenge { ", start the Challenge when ready" } else { "" },
        if cfg.upgrade { ", buy affordable upgrades" } else { "" },
        cfg.poll
    );
    let _awake = stop::KeepAwake::new();
    let opts = forge::ForgeOptions {
        upgrade: cfg.upgrade,
        no_fever: !cfg.fever,
        sell_at: cfg.sell_at,
        missions: cfg.missions,
        challenge: cfg.challenge,
        poll: Duration::from_secs_f64(cfg.poll),
        tap_delay: Duration::from_secs_f64(cfg.tap_delay),
        debug_dir: cfg.debug.then(|| common_config::exe_dir().join("debug")),
    };
    let mut bot = forge::Forge::new(game, stop, opts)?;
    let result = bot.run();
    bot.print_result();
    if result.is_err() {
        e7_common::notify::Notifier::from_config(cfg, "Forge Event").job_ended(&result, &bot.summary());
    }
    result
}

pub fn main() {
    app::console_main(|launched_bare| {
        let version = e7_common::app_version!();
        let matches = Cli::command().long_version(e7_common::credit::long_version(version)).get_matches();
        let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
        e7_common::credit::print_run_line("e7-forge-event", version);
        let config_path = cli.config.clone().unwrap_or_else(common_config::default_path);
        let mut cfg: Config = common_config::load(&config_path)?;
        match cli.command.unwrap_or(Command::Run(RunArgs::default())) {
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
                check(&cfg, image.as_deref())
            }
            Command::Run(args) => {
                args.apply(&mut cfg);
                cfg.validate()?;
                if args.save_config || (launched_bare && !config_path.exists()) {
                    common_config::save(&cfg, &config_path)?;
                    say!("Settings saved to {}", config_path.display());
                }
                if !args.yes {
                    app::wait_enter("Open Artena's Idle Forge in game, then press Enter to start.");
                }
                app::run_with_stop_key(&cfg.stop_key.clone(), |stop| forge_job(&cfg, stop))
            }
        }
    });
}
